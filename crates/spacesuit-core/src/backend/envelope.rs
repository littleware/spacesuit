use serde::{Deserialize, Serialize};

use crate::{
    configuration::{ComponentKind, ComponentPlan, Digest, ResolvedPlan},
    host_control::{HostControlError, Id, OwnershipProof},
    network_control::Timestamp,
};

use super::ProviderStatus;

pub const PROVIDER_ENVELOPE_VERSION: &str = "2.0.0";
pub const PROVIDER_ENVELOPE_CONFORMANCE_FINGERPRINT: &str =
    "sha256:5318f8283f58262988c4d875f4ff006b456a4888b0f7f8016149ad19e140fda4";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderKind {
    Docker,
    Kubernetes,
}

impl ProviderKind {
    #[must_use]
    pub const fn contract_id(self) -> &'static str {
        match self {
            Self::Docker => "IFC-BACKEND-DOCKER-PROVIDER-001",
            Self::Kubernetes => "IFC-BACKEND-KUBERNETES-PROVIDER-001",
        }
    }

    #[must_use]
    pub const fn contract_version(self) -> &'static str {
        match self {
            Self::Docker => "5.0.0",
            Self::Kubernetes => "1.0.0",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderOperation {
    Discover,
    Create,
    Reconcile,
    Inspect,
    Start,
    Stop,
    Pause,
    Resume,
    Remove,
    Transport,
    Verify,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderComponentPlanBinding {
    pub component: ComponentKind,
    pub interface_id: Id,
    pub contract_version: String,
    pub plan_digest: Digest,
}

impl TryFrom<&ComponentPlan> for ProviderComponentPlanBinding {
    type Error = HostControlError;

    fn try_from(plan: &ComponentPlan) -> Result<Self, Self::Error> {
        Ok(Self {
            component: serde_json::from_value(serde_json::json!(plan.component()))
                .map_err(|_| HostControlError::provider_contract_mismatch())?,
            interface_id: Id::new(plan.interface_id())?,
            contract_version: plan.contract_version().to_owned(),
            plan_digest: plan.plan_digest().clone(),
        })
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderErrorCategory {
    Prerequisite,
    Policy,
    Backend,
    Timeout,
    Cancellation,
    Internal,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderError {
    pub code: Id,
    pub category: ProviderErrorCategory,
    pub message: String,
    pub retryable: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub safe_actions: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResourceReceipt {
    pub receipt_id: Id,
    pub operation_id: Id,
    pub resource_kind: Id,
    pub resource_id: Id,
    pub provider_id: Id,
    pub observed_at: Timestamp,
    pub ownership: OwnershipProof,
    pub facts_digest: Digest,
}

/// The common operation authority. Provider extensions contain only the selected
/// physical inputs; they cannot replace any of these identities or grants.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderRequestEnvelope {
    pub schema: String,
    pub contract_version: String,
    pub conformance_fingerprint: Digest,
    pub request_id: Id,
    pub operation_id: Id,
    pub project_id: Id,
    pub environment_id: Id,
    pub provider: ProviderKind,
    pub provider_contract_version: String,
    pub kind: ProviderOperation,
    pub target_fingerprint: Digest,
    #[serde(deserialize_with = "Option::deserialize")]
    pub plan_fingerprint: Option<Digest>,
    pub idempotency_key: Id,
    pub extension_digest: Digest,
    pub request_fingerprint: Digest,
    pub component_plans: Vec<ProviderComponentPlanBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destructive_authorization_id: Option<Id>,
}

impl ProviderRequestEnvelope {
    #[allow(clippy::too_many_arguments)] // The closed envelope's independent identity fields.
    pub fn new(
        provider: ProviderKind,
        kind: ProviderOperation,
        operation_id: Id,
        idempotency_key: Id,
        project_id: Id,
        environment_id: Id,
        target_fingerprint: Digest,
        plan: Option<&ResolvedPlan>,
        destructive_authorization_id: Option<Id>,
    ) -> Result<Self, HostControlError> {
        if let Some(plan) = plan
            && !plan.binds_environment(project_id.as_str(), environment_id.as_str())
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let envelope = Self {
            schema: "spacesuit.provider-request/v2".to_owned(),
            contract_version: PROVIDER_ENVELOPE_VERSION.to_owned(),
            conformance_fingerprint: PROVIDER_ENVELOPE_CONFORMANCE_FINGERPRINT
                .to_owned()
                .try_into()
                .expect("the conformance fingerprint is a digest"),
            request_id: operation_id.clone(),
            operation_id,
            project_id,
            environment_id,
            provider,
            provider_contract_version: provider.contract_version().to_owned(),
            kind,
            target_fingerprint,
            plan_fingerprint: plan.map(|plan| plan.fingerprint().clone()),
            idempotency_key,
            extension_digest: Digest::of_bytes(&[]),
            request_fingerprint: Digest::of_bytes(&[]),
            component_plans: plan
                .map(|plan| {
                    plan.component_plans()
                        .into_iter()
                        .map(ProviderComponentPlanBinding::try_from)
                        .collect()
                })
                .transpose()?
                .unwrap_or_default(),
            destructive_authorization_id,
        };
        envelope.validate_fields()?;
        Ok(envelope)
    }

    /// Bind a typed extension after constructing the operation's complete fields.
    /// Only the two digest fields are replaced; invalid authority is never repaired.
    pub fn seal<T: Serialize>(&mut self, extension: &T) -> Result<(), HostControlError> {
        self.validate_fields()?;
        self.extension_digest = digest(extension)?;
        self.request_fingerprint =
            wrapper_digest(self, extension, &["requestId", "requestFingerprint"])?;
        Ok(())
    }

    pub fn validate<T: Serialize>(&self, extension: &T) -> Result<(), HostControlError> {
        self.validate_fields()?;
        if self.extension_digest != digest(extension)?
            || self.request_fingerprint
                != wrapper_digest(self, extension, &["requestId", "requestFingerprint"])?
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        Ok(())
    }

    fn validate_fields(&self) -> Result<(), HostControlError> {
        validate_version(
            &self.schema,
            "spacesuit.provider-request/v2",
            &self.contract_version,
            &self.conformance_fingerprint,
            self.provider,
            &self.provider_contract_version,
        )?;
        validate_ids([
            &self.request_id,
            &self.operation_id,
            &self.project_id,
            &self.environment_id,
            &self.idempotency_key,
        ])?;
        let discovery = self.kind == ProviderOperation::Discover;
        if discovery != self.plan_fingerprint.is_none()
            || discovery != self.component_plans.is_empty()
            || (self.kind == ProviderOperation::Remove)
                != self.destructive_authorization_id.is_some()
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        if let Some(id) = &self.destructive_authorization_id {
            validate_ids([id])?;
        }
        for (index, binding) in self.component_plans.iter().enumerate() {
            validate_ids([&binding.interface_id])?;
            if binding.contract_version != "1.0.0"
                || self.component_plans[..index].contains(binding)
            {
                return Err(HostControlError::provider_contract_mismatch());
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderResponseEnvelope {
    pub schema: String,
    pub contract_version: String,
    pub conformance_fingerprint: Digest,
    pub request_id: Id,
    pub operation_id: Id,
    pub project_id: Id,
    pub environment_id: Id,
    pub provider: ProviderKind,
    pub provider_contract_version: String,
    pub kind: ProviderOperation,
    pub target_fingerprint: Digest,
    #[serde(deserialize_with = "Option::deserialize")]
    pub plan_fingerprint: Option<Digest>,
    pub idempotency_key: Id,
    pub request_fingerprint: Digest,
    pub extension_digest: Digest,
    pub response_fingerprint: Digest,
    pub status: ProviderStatus,
    pub receipts: Vec<ResourceReceipt>,
    pub observed_at: Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ProviderError>,
}

impl ProviderResponseEnvelope {
    pub fn new<T: Serialize>(
        request: &ProviderRequestEnvelope,
        status: ProviderStatus,
        receipts: Vec<ResourceReceipt>,
        observed_at: Timestamp,
        error: Option<ProviderError>,
        extension: &T,
    ) -> Result<Self, HostControlError> {
        request.validate_fields()?;
        let mut response = Self {
            schema: "spacesuit.provider-response/v2".to_owned(),
            contract_version: request.contract_version.clone(),
            conformance_fingerprint: request.conformance_fingerprint.clone(),
            request_id: request.request_id.clone(),
            operation_id: request.operation_id.clone(),
            project_id: request.project_id.clone(),
            environment_id: request.environment_id.clone(),
            provider: request.provider,
            provider_contract_version: request.provider_contract_version.clone(),
            kind: request.kind,
            target_fingerprint: request.target_fingerprint.clone(),
            plan_fingerprint: request.plan_fingerprint.clone(),
            idempotency_key: request.idempotency_key.clone(),
            request_fingerprint: request.request_fingerprint.clone(),
            extension_digest: digest(extension)?,
            response_fingerprint: Digest::of_bytes(&[]),
            status,
            receipts,
            observed_at,
            error,
        };
        response.validate_fields()?;
        response.response_fingerprint =
            wrapper_digest(&response, extension, &["responseFingerprint"])?;
        Ok(response)
    }

    /// Verify correlation and the complete response before accepting any receipt.
    pub fn validate_for<T: Serialize>(
        &self,
        request: &ProviderRequestEnvelope,
        extension: &T,
    ) -> Result<(), HostControlError> {
        self.validate_integrity(extension)?;
        if self.contract_version != request.contract_version
            || self.conformance_fingerprint != request.conformance_fingerprint
            || self.request_id != request.request_id
            || self.operation_id != request.operation_id
            || self.project_id != request.project_id
            || self.environment_id != request.environment_id
            || self.provider != request.provider
            || self.provider_contract_version != request.provider_contract_version
            || self.kind != request.kind
            || self.target_fingerprint != request.target_fingerprint
            || self.plan_fingerprint != request.plan_fingerprint
            || self.idempotency_key != request.idempotency_key
            || self.request_fingerprint != request.request_fingerprint
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        Ok(())
    }

    pub fn validate_integrity<T: Serialize>(&self, extension: &T) -> Result<(), HostControlError> {
        self.validate_fields()?;
        if self.extension_digest != digest(extension)?
            || self.response_fingerprint
                != wrapper_digest(self, extension, &["responseFingerprint"])?
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        Ok(())
    }

    fn validate_fields(&self) -> Result<(), HostControlError> {
        validate_version(
            &self.schema,
            "spacesuit.provider-response/v2",
            &self.contract_version,
            &self.conformance_fingerprint,
            self.provider,
            &self.provider_contract_version,
        )?;
        validate_ids([
            &self.request_id,
            &self.operation_id,
            &self.project_id,
            &self.environment_id,
            &self.idempotency_key,
        ])?;
        if (self.kind == ProviderOperation::Discover) != self.plan_fingerprint.is_none()
            || (self.status == ProviderStatus::Succeeded) != self.error.is_none()
            || (matches!(
                self.status,
                ProviderStatus::Failed | ProviderStatus::Unsupported
            ) && !self.receipts.is_empty())
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        if let Some(error) = &self.error {
            validate_ids([&error.code])?;
            if error.message.is_empty()
                || error
                    .safe_actions
                    .iter()
                    .enumerate()
                    .any(|(index, action)| {
                        action.is_empty() || error.safe_actions[..index].contains(action)
                    })
            {
                return Err(HostControlError::provider_contract_mismatch());
            }
        }
        for receipt in &self.receipts {
            validate_ids([
                &receipt.receipt_id,
                &receipt.operation_id,
                &receipt.resource_kind,
                &receipt.resource_id,
                &receipt.provider_id,
                &receipt.ownership.owner_id,
                &receipt.ownership.resource_id,
                &receipt.ownership.provider_id,
                &receipt.ownership.creation_nonce,
            ])?;
            if receipt.operation_id != self.operation_id
                || receipt.resource_id != receipt.ownership.resource_id
                || receipt.provider_id != receipt.ownership.provider_id
                || receipt.ownership.owner_id != self.project_id
            {
                return Err(HostControlError::provider_contract_mismatch());
            }
        }
        Ok(())
    }
}

fn validate_version(
    schema: &str,
    expected_schema: &str,
    contract_version: &str,
    conformance_fingerprint: &Digest,
    provider: ProviderKind,
    provider_contract_version: &str,
) -> Result<(), HostControlError> {
    if schema != expected_schema
        || contract_version != PROVIDER_ENVELOPE_VERSION
        || conformance_fingerprint.as_str() != PROVIDER_ENVELOPE_CONFORMANCE_FINGERPRINT
        || provider_contract_version != provider.contract_version()
    {
        return Err(HostControlError::provider_contract_mismatch());
    }
    Ok(())
}

fn validate_ids<'a>(ids: impl IntoIterator<Item = &'a Id>) -> Result<(), HostControlError> {
    for id in ids {
        Id::new(id.as_str()).map_err(|_| HostControlError::provider_contract_mismatch())?;
    }
    Ok(())
}

fn digest<T: Serialize>(value: &T) -> Result<Digest, HostControlError> {
    Digest::of_json(
        &serde_json::to_value(value).map_err(|_| HostControlError::provider_contract_mismatch())?,
    )
    .map_err(|_| HostControlError::provider_contract_mismatch())
}

fn wrapper_digest<E: Serialize, T: Serialize>(
    envelope: &E,
    extension: &T,
    omitted_envelope_fields: &[&str],
) -> Result<Digest, HostControlError> {
    let mut envelope = serde_json::to_value(envelope)
        .map_err(|_| HostControlError::provider_contract_mismatch())?;
    let fields = envelope
        .as_object_mut()
        .ok_or_else(HostControlError::provider_contract_mismatch)?;
    for field in omitted_envelope_fields {
        fields.remove(*field);
    }
    digest(&serde_json::json!({ "envelope": envelope, "extension": extension }))
}

#[cfg(test)]
#[path = "envelope_tests.rs"]
mod tests;
