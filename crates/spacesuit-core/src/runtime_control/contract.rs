use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{
    configuration::Digest,
    host_control::{HostControlError, Id, OwnershipProof},
};

pub const RUNTIME_CONTROLLER_CONTRACT_VERSION: &str = "5.0.0";
pub(crate) fn current_version(version: &str) -> bool {
    version == RUNTIME_CONTROLLER_CONTRACT_VERSION
}
pub(crate) const MAX_RUNTIME_CONTROLLER_ENVIRONMENTS: usize = 4_096;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(untagged)]
pub enum RuntimeControllerRemoteRequest {
    Retained(RuntimeControllerRequest),
    CreateFresh(CreateFreshRequest),
}

impl RuntimeControllerRemoteRequest {
    #[must_use]
    pub fn contract_version(&self) -> &str {
        match self {
            Self::Retained(value) => &value.contract_version,
            Self::CreateFresh(value) => &value.contract_version,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(untagged)]
pub enum RuntimeControllerRemoteReceipt {
    Retained(RuntimeControllerReceipt),
    Fresh(Box<FreshReceipt>),
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum CreateFreshOperation {
    #[serde(rename = "create-fresh-environment")]
    CreateFreshEnvironment,
}
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum FreshReceiptOperation {
    #[serde(rename = "create-fresh-environment")]
    Create,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateFreshRequest {
    pub contract_version: String,
    pub operation: CreateFreshOperation,
    pub runtime_id: Id,
    pub project_id: Id,
    pub template_id: Id,
    pub template_revision: Digest,
    pub idempotency_key: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_name: Option<crate::environment::EnvironmentInstanceId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ref: Option<crate::workspace::WorkspaceRef>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FreshTemplateCapability {
    pub project_id: Id,
    pub template_id: Id,
    pub template_revision: Digest,
    pub project_quota: RuntimeControllerQuota,
    #[serde(deserialize_with = "required_nullable")]
    pub configured_ref: Option<crate::workspace::WorkspaceRef>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FreshHostRegistration {
    pub contract_version: String,
    pub runtime_id: Id,
    pub host_id: Id,
    pub host_generation: u64,
    pub target_fingerprint: Digest,
    pub templates: Vec<FreshTemplateCapability>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FreshClaimFence {
    pub operation_id: Id,
    pub request_digest: Digest,
    pub runtime_id: Id,
    pub host_id: Id,
    pub host_generation: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FreshClaim {
    pub operation_id: Id,
    pub request_digest: Digest,
    pub runtime_id: Id,
    pub host_id: Id,
    pub host_generation: u64,
    pub creation_idempotency_key: Id,
    pub project_id: Id,
    pub template_id: Id,
    pub template_revision: Digest,
    pub environment_instance_id: crate::environment::EnvironmentInstanceId,
    pub environment_id: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ref: Option<crate::workspace::WorkspaceRef>,
}

impl FreshClaim {
    #[must_use]
    pub fn fence(&self) -> FreshClaimFence {
        FreshClaimFence {
            operation_id: self.operation_id.clone(),
            request_digest: self.request_digest.clone(),
            runtime_id: self.runtime_id.clone(),
            host_id: self.host_id.clone(),
            host_generation: self.host_generation,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeleteClaimFence {
    pub operation_id: Id,
    pub request_digest: Digest,
    pub runtime_id: Id,
    pub host_id: Id,
    pub host_generation: u64,
}

impl DeleteClaimFence {
    pub fn validate(&self) -> Result<(), HostControlError> {
        if self.host_generation == 0 {
            return Err(HostControlError::invalid(
                "Delete host generation is invalid",
            ));
        }
        fresh_bound(self, 1024)
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeleteClaim {
    pub operation_id: Id,
    pub request_digest: Digest,
    pub runtime_id: Id,
    pub host_id: Id,
    pub host_generation: u64,
    pub request: RuntimeControllerRequest,
    pub profile_id: Id,
    pub resource_set_fingerprint: Digest,
}

impl DeleteClaim {
    #[must_use]
    pub fn fence(&self) -> DeleteClaimFence {
        DeleteClaimFence {
            operation_id: self.operation_id.clone(),
            request_digest: self.request_digest.clone(),
            runtime_id: self.runtime_id.clone(),
            host_id: self.host_id.clone(),
            host_generation: self.host_generation,
        }
    }

    pub fn validate(&self) -> Result<(), HostControlError> {
        self.fence().validate()?;
        if self.request.operation != RuntimeControllerOperation::DeleteEnvironment
            || self.request.creation_idempotency_key.is_some()
            || self.request.runtime_id != self.runtime_id
            || self.request.digest()? != self.request_digest
        {
            return Err(HostControlError::invalid(
                "Delete claim crosses its request",
            ));
        }
        fresh_bound(self, 4096)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum DeleteHostResult {
    Deleted,
    NoEffect {
        #[serde(rename = "errorCode", deserialize_with = "delete_no_effect_code")]
        error_code: RuntimeControllerErrorCode,
    },
    Uncertain,
}

fn delete_no_effect_code<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<RuntimeControllerErrorCode, D::Error> {
    let code = RuntimeControllerErrorCode::deserialize(deserializer)?;
    if code == RuntimeControllerErrorCode::Uncertain {
        return Err(serde::de::Error::custom("no-effect excludes uncertainty"));
    }
    Ok(code)
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum FreshOutcome {
    Pending,
    Created,
    Failed,
    Uncertain,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FreshReceipt {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagnostic: Option<String>,
    pub contract_version: String,
    pub operation: FreshReceiptOperation,
    pub idempotency_key: Id,
    pub runtime_id: Id,
    pub project_id: Id,
    pub outcome: FreshOutcome,
    pub creation_idempotency_key: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_generation: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment_generation: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_server_process_generation: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ownership_fingerprint: Option<Digest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<RuntimeControllerErrorCode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retryable: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection: Option<RuntimeConnectionFacts>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeConnectionFacts {
    pub ssh_host: String,
    pub ssh_port: u16,
    pub ssh_user: Id,
    pub ssh_host_public_key: String,
    #[serde(deserialize_with = "required_nullable")]
    pub session_public_key: Option<String>,
    pub plan_fingerprint: Digest,
    pub architecture: crate::operations::TargetArchitecture,
    pub codex_release: String,
    pub codex_digest: Digest,
}

impl RuntimeConnectionFacts {
    pub fn validate(&self) -> Result<(), HostControlError> {
        fn bounded(value: &str, max: usize) -> bool {
            !value.is_empty() && value.len() <= max && !value.chars().any(char::is_control)
        }
        if !bounded(&self.ssh_host, 253)
            || self.ssh_port == 0
            || !bounded(&self.ssh_host_public_key, 1024)
            || self
                .session_public_key
                .as_ref()
                .is_some_and(|key| !bounded(key, 1024))
            || !bounded(&self.codex_release, 128)
        {
            return Err(HostControlError::invalid(
                "runtime connection facts are invalid",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuntimeProjectLaunchMode {
    Runtime,
    NativeStrong,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeProjectCapability {
    pub project_id: Id,
    pub template_id: Id,
    pub template_revision: Digest,
    pub project_quota: RuntimeControllerQuota,
    #[serde(deserialize_with = "required_nullable")]
    pub configured_ref: Option<crate::workspace::WorkspaceRef>,
    pub launch_mode: RuntimeProjectLaunchMode,
    pub available: bool,
}

impl RuntimeProjectCapability {
    pub fn validate(&self) -> Result<(), HostControlError> {
        self.project_quota.validate()?;
        if let Some(reference) = &self.configured_ref {
            reference
                .validate()
                .map_err(|_| HostControlError::invalid("project source ref is invalid"))?;
        }
        fresh_bound(self, 4096)
    }
}

pub(crate) fn fresh_bound(
    value: &impl Serialize,
    max_bytes: usize,
) -> Result<(), HostControlError> {
    if serde_json::to_vec(value)
        .map_err(|_| HostControlError::invalid("Fresh metadata cannot serialize"))?
        .len()
        > max_bytes
    {
        return Err(HostControlError::invalid(
            "Fresh metadata exceeds its byte bound",
        ));
    }
    Ok(())
}

fn validate_fresh_templates(
    generation: u64,
    templates: &[FreshTemplateCapability],
) -> Result<(), HostControlError> {
    let mut pairs = BTreeSet::new();
    let mut quotas = std::collections::BTreeMap::new();
    if generation == 0 || templates.is_empty() || templates.len() > 64 {
        return Err(HostControlError::invalid(
            "Fresh host registration is invalid",
        ));
    }
    for template in templates {
        template.project_quota.validate()?;
        if !pairs.insert((&template.project_id, &template.template_id))
            || quotas
                .insert(&template.project_id, template.project_quota)
                .is_some_and(|quota| quota != template.project_quota)
        {
            return Err(HostControlError::invalid("Fresh templates conflict"));
        }
        if let Some(source) = &template.configured_ref {
            source
                .validate()
                .map_err(|_| HostControlError::invalid("Fresh configured ref is invalid"))?;
        }
    }
    Ok(())
}

impl FreshHostRegistration {
    pub fn validate(&self) -> Result<(), HostControlError> {
        if !current_version(&self.contract_version) {
            return Err(HostControlError::invalid(
                "runtime request requires the current contract",
            ));
        }
        fresh_bound(self, 64 * 1024)?;
        validate_fresh_templates(self.host_generation, &self.templates)
    }
}

impl FreshReceipt {
    pub fn for_recreation(
        &self,
        request: &RuntimeControllerRequest,
    ) -> Result<RuntimeControllerReceipt, HostControlError> {
        self.validate()?;
        if request.operation != RuntimeControllerOperation::RecreateEnvironment
            || self.idempotency_key != request.idempotency_key
            || self.runtime_id != request.runtime_id
            || Some(&self.project_id) != request.project_id.as_ref()
            || self
                .environment_id
                .as_ref()
                .is_some_and(|id| id != &request.environment_id)
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let ready = self.outcome == FreshOutcome::Created;
        let receipt = RuntimeControllerReceipt {
            contract_version: request.contract_version.clone(),
            idempotency_key: request.idempotency_key.clone(),
            runtime_id: request.runtime_id.clone(),
            project_id: request.project_id.clone(),
            environment_id: request.environment_id.clone(),
            outcome: match self.outcome {
                FreshOutcome::Pending => RuntimeControllerOutcome::Pending,
                FreshOutcome::Created => RuntimeControllerOutcome::Recreated,
                FreshOutcome::Failed => RuntimeControllerOutcome::Failed,
                FreshOutcome::Uncertain => RuntimeControllerOutcome::Uncertain,
            },
            environment_generation: if ready {
                self.environment_generation
            } else {
                request.expected_environment_generation
            },
            app_server_process_generation: self.app_server_process_generation.filter(|_| ready),
            running: ready.then_some(true),
            retained_workspace: ready.then_some(true),
            retained_codex_home: ready.then_some(true),
            ownership_fingerprint: self.ownership_fingerprint.clone().filter(|_| ready),
            error_code: self.error_code,
            retryable: self.retryable,
        };
        receipt.validate_for_request(request)?;
        Ok(receipt)
    }

    pub fn validate(&self) -> Result<(), HostControlError> {
        fresh_bound(self, 8192)?;
        if let Some(diagnostic) = &self.diagnostic
            && (!matches!(self.outcome, FreshOutcome::Failed | FreshOutcome::Uncertain)
                || diagnostic.is_empty()
                || diagnostic.len() > 512
                || !diagnostic.bytes().all(|byte| (b' '..=b'~').contains(&byte)))
        {
            return Err(HostControlError::invalid("launch diagnostic is invalid"));
        }
        let admitted = self.operation_id.is_some() && self.environment_id.is_some();
        if let Some(connection) = &self.connection {
            connection.validate()?;
        }
        let created = self.profile_id.is_some()
            && self.profile_generation.is_some_and(|v| v > 0)
            && self.environment_generation.is_some_and(|v| v > 0)
            && self.app_server_process_generation.is_some_and(|v| v > 0)
            && self.ownership_fingerprint.is_some()
            && self.connection.is_some();
        let error = match self.outcome {
            FreshOutcome::Failed => {
                self.error_code
                    .is_some_and(|code| code != RuntimeControllerErrorCode::Uncertain)
                    && self.retryable.is_some()
            }
            FreshOutcome::Uncertain => {
                self.error_code == Some(RuntimeControllerErrorCode::Uncertain)
                    && self.retryable.is_some()
            }
            _ => self.error_code.is_none() && self.retryable.is_none(),
        };
        if !current_version(&self.contract_version)
            || !error
            || (self.outcome != FreshOutcome::Failed && !admitted)
            || (self.operation_id.is_some() && !admitted)
            || (self.outcome == FreshOutcome::Created && !created)
        {
            return Err(HostControlError::invalid("Fresh receipt is inconsistent"));
        }
        Ok(())
    }
}

impl RuntimeControllerRemoteRequest {
    pub fn idempotency_key(&self) -> &Id {
        match self {
            Self::Retained(v) => &v.idempotency_key,
            Self::CreateFresh(v) => &v.idempotency_key,
        }
    }
    pub fn runtime_id(&self) -> &Id {
        match self {
            Self::Retained(v) => &v.runtime_id,
            Self::CreateFresh(v) => &v.runtime_id,
        }
    }
    pub fn validate(&self) -> Result<(), HostControlError> {
        let version = match self {
            Self::Retained(request) => {
                if request.operation == RuntimeControllerOperation::SyncGenerated {
                    return Err(HostControlError::invalid(
                        "generated sync requires private administration",
                    ));
                }
                return request
                    .validate()
                    .map_err(|_| HostControlError::invalid("retained request is invalid"));
            }
            Self::CreateFresh(request) => {
                if let Some(source) = &request.source_ref {
                    source
                        .validate()
                        .map_err(|_| HostControlError::invalid("Fresh source ref is invalid"))?;
                }
                &request.contract_version
            }
        };
        if !current_version(version) {
            return Err(HostControlError::invalid(
                "runtime request requires the current contract",
            ));
        }
        fresh_bound(self, 4096)
    }

    pub fn digest(&self) -> Result<Digest, HostControlError> {
        self.validate()?;
        Digest::of_json(
            &serde_json::to_value(self)
                .map_err(|_| HostControlError::invalid("remote request cannot serialize"))?,
        )
        .map_err(|_| HostControlError::invalid("remote request is not canonical"))
    }
}

impl RuntimeControllerRemoteReceipt {
    pub fn idempotency_key(&self) -> &Id {
        match self {
            Self::Retained(v) => &v.idempotency_key,
            Self::Fresh(v) => &v.idempotency_key,
        }
    }
    pub fn runtime_id(&self) -> &Id {
        match self {
            Self::Retained(v) => &v.runtime_id,
            Self::Fresh(v) => &v.runtime_id,
        }
    }
    pub fn validate(&self) -> Result<(), HostControlError> {
        match self {
            Self::Retained(v) => v.validate(),
            Self::Fresh(v) => v.validate(),
        }
    }
    pub fn digest(&self) -> Result<Digest, HostControlError> {
        self.validate()?;
        Digest::of_json(
            &serde_json::to_value(self)
                .map_err(|_| HostControlError::invalid("remote receipt cannot serialize"))?,
        )
        .map_err(|_| HostControlError::invalid("remote receipt is not canonical"))
    }
    pub fn validate_for_request(
        &self,
        request: &RuntimeControllerRemoteRequest,
    ) -> Result<(), HostControlError> {
        request.validate()?;
        self.validate()?;
        let matches = match (self, request) {
            (Self::Retained(receipt), RuntimeControllerRemoteRequest::Retained(request)) => {
                return receipt.validate_for_request(request);
            }
            (Self::Fresh(receipt), RuntimeControllerRemoteRequest::CreateFresh(request)) => {
                receipt.operation == FreshReceiptOperation::Create
                    && receipt.creation_idempotency_key == request.idempotency_key
                    && receipt.project_id == request.project_id
            }
            _ => false,
        };
        if !matches
            || self.runtime_id() != request.runtime_id()
            || self.idempotency_key() != request.idempotency_key()
        {
            return Err(HostControlError::invalid(
                "remote receipt does not match request",
            ));
        }
        Ok(())
    }
}

/// Provider-neutral wire request accepted by a Runtime Controller's private
/// control endpoint. Provider-specific registration remains on its separate
/// local admin endpoint.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum RuntimeControllerControlRequest {
    Health,
    Runtime {
        request: Box<RuntimeControllerRemoteRequest>,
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
        receipt: Box<RuntimeControllerRemoteReceipt>,
    },
    Failed {
        failure: RuntimeControllerControlFailure,
    },
}

/// The exact locally registered lifecycle authority advertised by a healthy
/// Runtime Controller. Unfinished creation exposes only its existing receipt;
/// provider realization and host inputs remain private.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeControllerCapabilitySnapshot {
    pub contract_version: String,
    pub runtime_id: Id,
    pub installation_quota: RuntimeControllerQuota,
    pub environments: Vec<RuntimeControllerEnvironmentCapability>,
    pub projects: Vec<RuntimeProjectCapability>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unfinished_launch: Option<FreshReceipt>,
}

impl RuntimeControllerCapabilitySnapshot {
    pub fn validate(&self) -> Result<(), HostControlError> {
        self.installation_quota.validate()?;
        if let Some(launch) = &self.unfinished_launch {
            launch.validate()?;
            if launch.runtime_id != self.runtime_id
                || launch.environment_id.is_none()
                || launch.outcome == FreshOutcome::Created
                || self.environments.iter().any(|environment| {
                    Some(&environment.environment_id) == launch.environment_id.as_ref()
                })
            {
                return Err(HostControlError::invalid(
                    "unfinished launch capability is crossed",
                ));
            }
        }

        let mut project_ids = BTreeSet::new();
        for project in &self.projects {
            project.validate()?;
            if !project_ids.insert(&project.project_id)
                || project.project_quota.max_environments > self.installation_quota.max_environments
                || project.project_quota.max_running_environments
                    > self.installation_quota.max_running_environments
            {
                return Err(HostControlError::invalid(
                    "project capability exceeds installation authority",
                ));
            }
        }
        if !current_version(&self.contract_version)
            || self.projects.len() > 64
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

fn required_nullable<'de, T: Deserialize<'de>, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    Option::<T>::deserialize(deserializer)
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
    #[serde(default, skip_serializing_if = "absent_delete_support")]
    pub delete_supported: bool,
}

fn absent_delete_support(value: &bool) -> bool {
    !value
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
    StartEnvironment,
    StopEnvironment,
    RestartEnvironment,
    RecreateEnvironment,
    RefreshAuthentication,
    UpdateCodex,
    /// Captured generated files are accepted only through private administration.
    SyncGenerated,
    DeleteEnvironment,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creation_idempotency_key: Option<Id>,
    pub idempotency_key: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retain_state: Option<bool>,
}

impl RuntimeControllerRequest {
    pub fn validate(&self) -> Result<(), RuntimeControllerError> {
        if !current_version(&self.contract_version)
            || self.profile_generation == Some(0)
            || self.expected_environment_generation == Some(0)
            || (self.creation_idempotency_key.is_some()
                && self.operation != RuntimeControllerOperation::DeleteEnvironment)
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
            RuntimeControllerOperation::StartEnvironment
            | RuntimeControllerOperation::RestartEnvironment
            | RuntimeControllerOperation::RecreateEnvironment
            | RuntimeControllerOperation::RefreshAuthentication
            | RuntimeControllerOperation::UpdateCodex
            | RuntimeControllerOperation::SyncGenerated => {
                self.project_id.is_some()
                    && self.profile_generation.is_some()
                    && self.expected_environment_generation.is_some()
                    && self.retain_state.is_none()
            }
            RuntimeControllerOperation::DeleteEnvironment => {
                self.project_id.is_some()
                    && self.retain_state == Some(false)
                    && match &self.creation_idempotency_key {
                        Some(_) => {
                            self.profile_generation.is_none()
                                && self.expected_environment_generation.is_none()
                        }
                        None => {
                            self.profile_generation.is_some()
                                && self.expected_environment_generation.is_some()
                        }
                    }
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
    Started,
    StoppedRetained,
    Restarted,
    Recreated,
    Pending,
    Deleted,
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
            RuntimeControllerOutcome::Started
            | RuntimeControllerOutcome::Restarted
            | RuntimeControllerOutcome::Recreated => {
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
            RuntimeControllerOutcome::Pending | RuntimeControllerOutcome::Deleted => {
                let deleted = self.outcome == RuntimeControllerOutcome::Deleted;
                current_version(&self.contract_version)
                    && no_error
                    && self.project_id.is_some()
                    && self.app_server_process_generation.is_none()
                    && self.ownership_fingerprint.is_none()
                    && self.running == deleted.then_some(false)
                    && self.retained_workspace == deleted.then_some(false)
                    && self.retained_codex_home == deleted.then_some(false)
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
        if current_version(&self.contract_version)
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
        self.validate_removal_or_request(request, false)
    }

    /// The private component-removal operation returns the retained inventory,
    /// while the public Delete operation requires complete removal.
    pub fn validate_for_component_removal(
        &self,
        request: &RuntimeControllerRequest,
    ) -> Result<(), HostControlError> {
        if request.operation != RuntimeControllerOperation::DeleteEnvironment {
            return Err(HostControlError::destructive_refused());
        }
        self.validate_removal_or_request(request, true)
    }

    fn validate_removal_or_request(
        &self,
        request: &RuntimeControllerRequest,
        component_removal: bool,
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
            RuntimeControllerOutcome::Started
            | RuntimeControllerOutcome::StoppedRetained
            | RuntimeControllerOutcome::Pending
            | RuntimeControllerOutcome::Deleted => {
                self.environment_generation == request.expected_environment_generation
            }
            RuntimeControllerOutcome::Restarted | RuntimeControllerOutcome::Recreated => {
                self.environment_generation
                    == request
                        .expected_environment_generation
                        .and_then(|generation| generation.checked_add(1))
            }
            RuntimeControllerOutcome::Failed | RuntimeControllerOutcome::Uncertain => {
                self.environment_generation == request.expected_environment_generation
            }
            RuntimeControllerOutcome::Observed => {
                (!component_removal
                    && !matches!(
                        request.operation,
                        RuntimeControllerOperation::RefreshAuthentication
                            | RuntimeControllerOperation::UpdateCodex
                            | RuntimeControllerOperation::SyncGenerated
                    ))
                    || self.environment_generation == request.expected_environment_generation
            }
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
                RuntimeControllerOperation::RefreshAuthentication
                    | RuntimeControllerOperation::UpdateCodex
                    | RuntimeControllerOperation::SyncGenerated,
                RuntimeControllerOutcome::Observed
            ) | (
                RuntimeControllerOperation::StartEnvironment,
                RuntimeControllerOutcome::Started
            ) | (
                RuntimeControllerOperation::StopEnvironment,
                RuntimeControllerOutcome::StoppedRetained
            ) | (
                RuntimeControllerOperation::RestartEnvironment,
                RuntimeControllerOutcome::Restarted
            ) | (
                RuntimeControllerOperation::RecreateEnvironment,
                RuntimeControllerOutcome::Recreated | RuntimeControllerOutcome::Pending
            ) | (
                RuntimeControllerOperation::DeleteEnvironment,
                RuntimeControllerOutcome::Pending | RuntimeControllerOutcome::Deleted
            ) | (
                _,
                RuntimeControllerOutcome::Failed | RuntimeControllerOutcome::Uncertain
            )
        );
        let outcome_matches = if component_removal {
            self.outcome == RuntimeControllerOutcome::Observed || is_failure
        } else {
            outcome_matches
        };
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
            contract_version: request.contract_version.clone(),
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
        if !current_version(&self.contract_version) || self.generation == 0 {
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
            || self.running && (!self.retained_workspace || !self.retained_codex_home)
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
/// provider payload crosses the Runtime Controller request. The Controller journals
/// intent before invoking effects. Backends preserve exact resource facts so the
/// same durable request can inspect and reconcile an interrupted operation.
pub trait RuntimeBackend {
    fn registered_project(
        &self,
        runtime_id: &Id,
        project_id: &Id,
    ) -> Result<RuntimeProjectCapability, HostControlError>;

    /// The immutable locally imported set, not caller-selected resource handles.
    fn registered_resource_set_fingerprint(
        &self,
        profile: &RegisteredEnvironmentProfile,
        recorded: &RuntimeEnvironmentRecord,
    ) -> Result<Digest, RuntimeBackendFailure>;

    fn observe(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
        environment_id: &Id,
        recorded: Option<&RuntimeEnvironmentRecord>,
    ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure>;

    fn requires_native_delete(
        &self,
        profile: &RegisteredEnvironmentProfile,
        recorded: &RuntimeEnvironmentRecord,
    ) -> Result<bool, RuntimeBackendFailure>;

    /// Idempotent selected cleanup; None selects complete removal. Resource
    /// facts remain until cleanup finishes. Some returns the retained inventory.
    fn remove(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
        recorded: &RuntimeEnvironmentRecord,
        request: &RuntimeControllerRequest,
        selection: Option<&crate::operations::DestructivePreview>,
    ) -> Result<Option<RuntimeEnvironmentRecord>, RuntimeBackendFailure>;

    /// Remove resources belonging to admitted attempts at one unfinished environment.
    /// The Controller supplies these requests from its journal, never from the caller.
    fn remove_creation(
        &mut self,
        request: &RuntimeControllerRequest,
        instance: &crate::environment::EnvironmentInstanceId,
        attempts: &[CreateFreshRequest],
    ) -> Result<(), RuntimeBackendFailure>;

    fn stop_retained(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
        recorded: &RuntimeEnvironmentRecord,
        request: &RuntimeControllerRequest,
    ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure>;

    fn start(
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

    fn maintain(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
        recorded: &RuntimeEnvironmentRecord,
        request: &RuntimeControllerRequest,
        prepared_input_digest: Option<&Digest>,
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
            creation_idempotency_key: None,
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
            delete_supported: false,
        }
    }

    fn capability_snapshot() -> RuntimeControllerCapabilitySnapshot {
        RuntimeControllerCapabilitySnapshot {
            unfinished_launch: None,
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            runtime_id: id("runtime-1"),
            installation_quota: RuntimeControllerQuota {
                max_environments: 2,
                max_running_environments: 2,
            },
            environments: vec![capability("environment-1", "profile-1")],
            projects: Vec::new(),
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
        incompatible.contract_version = "4.0.0".to_owned();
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
