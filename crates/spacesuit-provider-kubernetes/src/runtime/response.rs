//! Physical results use the shared operation envelope and exact owned receipts.
use super::*;
use spacesuit_core::backend::{
    DeletionOutcome, ProviderResponse, ProviderResponseEnvelope, ProviderStatus, ResourceReceipt,
    RuntimeEffectResponse,
};

impl KubernetesRuntimeProvider {
    pub(super) fn effect_response<T>(
        &self,
        request: &ProviderRequestEnvelope,
        resources: &KubernetesResourceSet,
        payload: T,
        deletions: Vec<KubernetesDeletionObservation>,
    ) -> Result<RuntimeEffectResponse<KubernetesResourceSet, T>, KubernetesError> {
        let invalid = || {
            failure(
                KubernetesReason::StateIncompatible,
                "physical result does not match its provider envelope",
            )
        };
        (|| {
            let now = timestamp()?;
            let mut receipts = Vec::new();
            for resource in resources.owned_handles().filter(|resource| {
                !deletions.iter().any(|entry| {
                    entry.resource.uid == resource.uid
                        && matches!(
                            entry.outcome,
                            DeletionOutcome::Absent | DeletionOutcome::Deleted
                        )
                })
            }) {
                let ownership = resource.ownership_proof(resources.creation_nonce())?;
                let facts_digest = Digest::of_json(&serde_json::json!({"resource":resource}))
                    .map_err(|_| invalid())?;
                let receipt = Digest::of_json(&serde_json::json!({
                "request":request.request_fingerprint,"resource":resource.uid,"facts":facts_digest
            }))
            .map_err(|_| invalid())?;
                receipts.push(ResourceReceipt {
                    receipt_id: Id::new(format!("receipt-{}", &receipt.as_str()[7..39]))
                        .map_err(|_| invalid())?,
                    operation_id: request.operation_id.clone(),
                    resource_kind: Id::new(format!("{:?}", resource.kind))
                        .map_err(|_| invalid())?,
                    resource_id: ownership.resource_id.clone(),
                    provider_id: ownership.provider_id.clone(),
                    observed_at: now.clone(),
                    ownership,
                    facts_digest,
                });
            }
            let extension = KubernetesProviderResponseExtension {
                kind: ProviderResponseKind::KubernetesResponse,
                runtime_id: self.deployment.runtime_id.clone(),
                namespace: self.deployment.workload_namespace.clone(),
                observation: if deletions
                    .iter()
                    .any(|entry| entry.outcome == DeletionOutcome::Pending)
                {
                    ObservationState::Pending
                } else if receipts.is_empty() {
                    ObservationState::Absent
                } else {
                    ObservationState::Present
                },
                resources: resources.owned_handles().cloned().collect(),
                application_ready: resources.application_ready(),
                reason: None,
                physical: resources.physical().cloned(),
                deletions,
            };
            extension.validate_for(&self.deployment)?;
            let envelope = ProviderResponseEnvelope::new(
                request,
                ProviderStatus::Succeeded,
                receipts,
                now,
                None,
                &extension,
            )
            .map_err(|_| invalid())?;
            envelope
                .validate_for(request, &extension)
                .map_err(|_| invalid())?;
            Ok(ProviderResponse {
                envelope,
                extension,
                payload: Some(payload),
            })
        })()
        .map_err(|error| match request.kind {
            ProviderOperation::Discover | ProviderOperation::Inspect => error,
            _ => after_mutation(error),
        })
    }
}
