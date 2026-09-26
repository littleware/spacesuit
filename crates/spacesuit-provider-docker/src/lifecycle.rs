//! Shared Docker lifecycle effects. The caller owns locking and state commits.

use std::collections::BTreeSet;

use spacesuit_core::{
    backend::{Provider, ProviderRequest, ProviderStatus, invoke_recorded_operation},
    host_control::{HostControlError, Id, Journal},
    operations::{
        DestructivePreview, DurabilityDecision, DurabilityDisposition, DurabilityScope,
        EnvironmentStateRecord, ResourceActivity, ResourceObservation,
    },
};

use crate::{
    DockerCleanupReceipt, DockerCleanupScope, DockerEngineDurability, DockerFoundationRequest,
    DockerFoundationResponse, DockerResourceSet, RemoveWorkspaceRequest,
};

/// A frozen, ownership-checked removal. Contains no ambient paths or store access.
pub struct DockerCleanupOperation {
    state: EnvironmentStateRecord,
    preview: DestructivePreview,
    request: RemoveWorkspaceRequest,
}

impl DockerCleanupOperation {
    pub fn prepare(
        state: &EnvironmentStateRecord,
        resources: &DockerResourceSet,
        preview: &DestructivePreview,
        authorization: &Id,
    ) -> Result<Self, HostControlError> {
        let current = preview.validate_environment(state, authorization)?;
        if resources.running
            || resources.owner_id != state.project_id
            || resources.environment_id != state.environment_id
            || state
                .backend
                .as_ref()
                .is_some_and(|backend| backend.target_fingerprint != resources.target_fingerprint)
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        // The immutable ownership ledger can include a component removed earlier.
        // Compare only resources that the current state still records.
        let current_ids = state
            .resources
            .iter()
            .map(|resource| &resource.recorded_ownership.resource_id)
            .collect::<BTreeSet<_>>();
        let recorded_observations = resource_observations(resources)?
            .into_iter()
            .filter(|resource| current_ids.contains(&resource.recorded_ownership.resource_id))
            .collect::<Vec<_>>();
        let recorded = DestructivePreview::new(
            current.operation,
            current.scope.clone(),
            current.plan_fingerprint.clone(),
            current.selected_scopes.clone(),
            &recorded_observations,
        )?;
        if recorded.preview_digest != current.preview_digest
            || recorded.candidates.iter().any(|candidate| {
                current
                    .selected_scopes
                    .contains(&candidate.durability.scope)
                    && !candidate.is_selected()
            })
        {
            return Err(HostControlError::destructive_refused());
        }
        let request = RemoveWorkspaceRequest::new(
            resources.clone(),
            authorization.clone(),
            docker_cleanup_scopes(&current)?,
        )?;
        Ok(Self {
            state: state.clone(),
            preview: current,
            request,
        })
    }

    /// Execute the existing provider effect and return state for its owner to commit.
    pub fn execute(
        self,
        provider: &mut impl Provider<
            Request = DockerFoundationRequest,
            Response = DockerFoundationResponse,
        >,
        journal: &mut Journal,
        operation_id: Id,
        clock: &mut impl FnMut() -> String,
    ) -> Result<(EnvironmentStateRecord, DockerCleanupReceipt), HostControlError> {
        let response = invoke_recorded_operation(
            provider,
            journal,
            ProviderRequest {
                idempotency_key: Id::new(format!("{operation_id}-key"))?,
                operation_id,
                intent_digest: self.preview.preview_digest.clone(),
                payload: DockerFoundationRequest::Remove(self.request.clone()),
            },
            clock,
        )?;
        if let DockerFoundationResponse::Rejected(rejection) = &response.payload {
            return Err(HostControlError::backend_rejected(
                rejection.message.clone(),
            ));
        }
        match response.status {
            ProviderStatus::Succeeded => (),
            ProviderStatus::Unsupported => return Err(HostControlError::backend_unsupported()),
            ProviderStatus::Failed => return Err(HostControlError::backend_failure(false)),
            ProviderStatus::Partial => return Err(HostControlError::partial_state()),
        }
        let DockerFoundationResponse::Cleanup(receipt) = response.payload else {
            return Err(HostControlError::provider_contract_mismatch());
        };
        if receipt.destructive_authorization_id != self.request.destructive_authorization_id
            || receipt.authorized_scopes != self.request.authorized_scopes
            || receipt.target_fingerprint != self.request.resources.target_fingerprint
            || receipt.owner_id != self.state.project_id
            || receipt.environment_id != self.state.environment_id
            || receipt.workspace_id != self.request.resources.workspace_id
            || receipt.creation_nonce != self.request.resources.creation_nonce
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let next = self.preview.complete_environment_cleanup(
            &self.state,
            &receipt.removed_resources,
            clock(),
        )?;
        Ok((next, receipt))
    }
}

/// Map an already verified resource record; this does not inspect the engine.
pub fn resource_observations(
    resources: &DockerResourceSet,
) -> Result<Vec<ResourceObservation>, HostControlError> {
    let mut primary = resource_observation(
        "primary-container",
        &resources.container_ownership,
        DurabilityScope::Compute,
        DurabilityDisposition::Replaceable,
        resources.running,
    )?;
    let mut observations = Vec::new();
    for (kind, ownership, scope) in [
        (
            "workspace-volume",
            resources.volume_ownership.as_ref(),
            DurabilityScope::Workspace,
        ),
        (
            "codex-session-volume",
            resources.codex_session_volume_ownership.as_ref(),
            DurabilityScope::CodexSession,
        ),
    ] {
        if let Some(ownership) = ownership {
            observations.push(resource_observation(
                kind,
                ownership,
                scope,
                DurabilityDisposition::Durable,
                resources.running,
            )?);
        } else {
            primary.contained_scopes.push(scope);
        }
    }
    observations.insert(0, primary);
    if let Some(ownership) = &resources.network_ownership {
        observations.push(resource_observation(
            "environment-network",
            ownership,
            DurabilityScope::Compute,
            DurabilityDisposition::Replaceable,
            resources.running,
        )?);
    }
    if let Some(engine) = &resources.private_engine {
        let disposition = match resources.engine_authority.private().durability() {
            DockerEngineDurability::Durable => DurabilityDisposition::Durable,
            DockerEngineDurability::Replaceable => DurabilityDisposition::Replaceable,
            DockerEngineDurability::Ephemeral => DurabilityDisposition::Ephemeral,
            DockerEngineDurability::NotApplicable => {
                return Err(HostControlError::provider_contract_mismatch());
            }
        };
        for (kind, ownership) in [
            ("private-engine-container", &engine.container_ownership),
            (
                "private-engine-state-volume",
                &engine.state_volume_ownership,
            ),
            (
                "private-engine-socket-volume",
                &engine.socket_volume_ownership,
            ),
        ] {
            observations.push(resource_observation(
                kind,
                ownership,
                DurabilityScope::Engine,
                disposition,
                engine.running,
            )?);
        }
    }
    Ok(observations)
}

fn resource_observation(
    resource_kind: &str,
    ownership: &spacesuit_core::host_control::OwnershipProof,
    scope: DurabilityScope,
    disposition: DurabilityDisposition,
    active: bool,
) -> Result<ResourceObservation, HostControlError> {
    Ok(ResourceObservation {
        contained_scopes: Vec::new(),
        resource_kind: Id::new(resource_kind)?,
        recorded_ownership: ownership.clone(),
        observed_ownership: Some(ownership.clone()),
        durability: DurabilityDecision::new(scope, disposition, true)?,
        activity: if active {
            ResourceActivity::Active
        } else {
            ResourceActivity::Inactive
        },
        retained_dependency: false,
        estimated_bytes: None,
    })
}

fn docker_cleanup_scopes(
    preview: &DestructivePreview,
) -> Result<BTreeSet<DockerCleanupScope>, HostControlError> {
    preview
        .selected_candidates()
        .flat_map(|candidate| {
            std::iter::once(candidate.durability.scope)
                .chain(candidate.contained_scopes.iter().copied())
        })
        .map(|scope| match scope {
            DurabilityScope::Compute => Ok(DockerCleanupScope::Compute),
            DurabilityScope::Workspace => Ok(DockerCleanupScope::Workspace),
            DurabilityScope::CodexSession => Ok(DockerCleanupScope::CodexSession),
            DurabilityScope::Engine => Ok(DockerCleanupScope::Engine),
            _ => Err(HostControlError::backend_unsupported()),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use spacesuit_core::{
        configuration::Digest,
        host_control::OwnershipProof,
        operations::{DestructiveOperation, OperationScope},
    };

    fn cleanup_observation(kind: &str, scope: DurabilityScope) -> ResourceObservation {
        let ownership = OwnershipProof {
            owner_id: Id::new("project-1").unwrap(),
            resource_id: Id::new(format!("{kind}-1")).unwrap(),
            provider_id: Id::new("docker-1").unwrap(),
            creation_nonce: Id::new("nonce-1").unwrap(),
            receipt_digest: Digest::of_text(kind),
        };
        ResourceObservation {
            contained_scopes: Vec::new(),
            resource_kind: Id::new(kind).unwrap(),
            recorded_ownership: ownership.clone(),
            observed_ownership: Some(ownership),
            durability: DurabilityDecision::new(
                scope,
                if scope == DurabilityScope::Credentials {
                    DurabilityDisposition::Refreshable
                } else {
                    DurabilityDisposition::Replaceable
                },
                true,
            )
            .unwrap(),
            activity: ResourceActivity::Inactive,
            retained_dependency: false,
            estimated_bytes: None,
        }
    }

    #[test]
    fn docker_cleanup_ignores_selected_scopes_without_provider_resources() {
        let preview = DestructivePreview::new(
            DestructiveOperation::Remove,
            OperationScope::Global,
            None,
            [
                DurabilityScope::Compute,
                DurabilityScope::Credentials,
                DurabilityScope::ControllerJournal,
            ]
            .to_vec(),
            &[cleanup_observation("compute", DurabilityScope::Compute)],
        )
        .unwrap();

        assert_eq!(
            docker_cleanup_scopes(&preview).unwrap(),
            [DockerCleanupScope::Compute].into_iter().collect()
        );
    }

    #[test]
    fn docker_cleanup_carries_authorized_container_data_scopes_to_the_provider() {
        let mut container = cleanup_observation("compute", DurabilityScope::Compute);
        container.contained_scopes =
            vec![DurabilityScope::Workspace, DurabilityScope::CodexSession];
        let preview = DestructivePreview::new(
            DestructiveOperation::Remove,
            OperationScope::Global,
            None,
            vec![
                DurabilityScope::Compute,
                DurabilityScope::Workspace,
                DurabilityScope::CodexSession,
            ],
            &[container],
        )
        .unwrap();
        assert_eq!(
            docker_cleanup_scopes(&preview).unwrap(),
            [
                DockerCleanupScope::Compute,
                DockerCleanupScope::Workspace,
                DockerCleanupScope::CodexSession
            ]
            .into_iter()
            .collect()
        );
    }

    #[test]
    fn docker_cleanup_rejects_an_actual_non_docker_candidate_before_mutation() {
        let preview = DestructivePreview::new(
            DestructiveOperation::Remove,
            OperationScope::Global,
            None,
            [DurabilityScope::Compute, DurabilityScope::Credentials].to_vec(),
            &[
                cleanup_observation("compute", DurabilityScope::Compute),
                cleanup_observation("credential", DurabilityScope::Credentials),
            ],
        )
        .unwrap();

        assert!(docker_cleanup_scopes(&preview).is_err());
    }
}
