use std::{collections::BTreeSet, str::FromStr};

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    configuration::Digest,
    host_control::{
        HostControlError, HostControlErrorCode, Id, Journal, JournalEvent, OwnershipProof,
        ProviderDisposition, TerminalDisposition, require_exact_ownership,
    },
};

use super::{
    DurabilityDecision, DurabilityDisposition, DurabilityScope, EnvironmentStateRecord,
    LifecycleState, ResourceActivity, ResourceObservation, current_timestamp,
};

pub const DESTRUCTIVE_PREVIEW_SCHEMA: &str = "spacesuit.destructive-preview/v1";
pub const DESTRUCTIVE_RESULT_SCHEMA: &str = "spacesuit.destructive-result/v1";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DestructiveOperation {
    GarbageCollection,
    Remove,
    Reset,
    Recreate,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum OperationScope {
    Global,
    Project { project_id: Id },
    Environment { project_id: Id, environment_id: Id },
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DestructiveReason {
    Eligible,
    ScopeNotSelected,
    ControllerJournalIsHostOwned,
    DurableGarbage,
    ResourceActive,
    RetainedDependency,
    OwnershipMissing,
    OwnershipMismatch,
    ActivityUnknown,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DestructiveCandidate {
    pub resource_kind: Id,
    pub ownership: OwnershipProof,
    pub durability: DurabilityDecision,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contained_scopes: Vec<DurabilityScope>,
    pub activity: ResourceActivity,
    pub retained_dependency: bool,
    pub estimated_bytes: Option<u64>,
    pub selected: bool,
    pub reason: DestructiveReason,
}

impl DestructiveCandidate {
    #[must_use]
    pub fn is_selected(&self) -> bool {
        self.selected
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DestructivePreview {
    pub schema: String,
    pub operation: DestructiveOperation,
    pub scope: OperationScope,
    pub plan_fingerprint: Option<Digest>,
    pub selected_scopes: Vec<DurabilityScope>,
    pub candidates: Vec<DestructiveCandidate>,
    pub preview_digest: Digest,
    pub destructive_authorization_id: Id,
}

impl DestructivePreview {
    pub fn new(
        operation: DestructiveOperation,
        scope: OperationScope,
        plan_fingerprint: Option<Digest>,
        mut selected_scopes: Vec<DurabilityScope>,
        observations: &[ResourceObservation],
    ) -> Result<Self, HostControlError> {
        if selected_scopes.is_empty() {
            return Err(HostControlError::invalid(
                "a destructive preview must select at least one durability scope",
            ));
        }
        selected_scopes.sort();
        selected_scopes.dedup();
        let mut candidates = observations
            .iter()
            .map(|observation| classify(operation, &selected_scopes, observation))
            .collect::<Result<Vec<_>, _>>()?;
        candidates.sort_by(|left, right| {
            left.ownership
                .owner_id
                .cmp(&right.ownership.owner_id)
                .then_with(|| left.ownership.resource_id.cmp(&right.ownership.resource_id))
        });
        let preview_digest = Digest::of_json(&json!({
            "schema": DESTRUCTIVE_PREVIEW_SCHEMA,
            "operation": operation,
            "scope": scope,
            "planFingerprint": plan_fingerprint,
            "selectedScopes": selected_scopes,
            "candidates": candidates,
        }))
        .map_err(|_| HostControlError::invalid("destructive preview could not be canonicalized"))?;
        let destructive_authorization_id = authorization_id("destructive", &preview_digest)?;
        Ok(Self {
            schema: DESTRUCTIVE_PREVIEW_SCHEMA.to_owned(),
            operation,
            scope,
            plan_fingerprint,
            selected_scopes,
            candidates,
            preview_digest,
            destructive_authorization_id,
        })
    }

    pub fn selected_candidates(&self) -> impl Iterator<Item = &DestructiveCandidate> {
        self.candidates
            .iter()
            .filter(|candidate| candidate.selected)
    }

    fn validate_current(
        &self,
        authorization_id: &Id,
        observations: &[ResourceObservation],
    ) -> Result<Self, HostControlError> {
        let current = Self::new(
            self.operation,
            self.scope.clone(),
            self.plan_fingerprint.clone(),
            self.selected_scopes.clone(),
            observations,
        )?;
        if self.schema != DESTRUCTIVE_PREVIEW_SCHEMA
            || current.preview_digest != self.preview_digest
            || &current.destructive_authorization_id != authorization_id
            || &self.destructive_authorization_id != authorization_id
        {
            return Err(HostControlError::destructive_refused());
        }
        Ok(current)
    }

    /// Recheck the caller's frozen authorization against this exact environment.
    /// Callers retain their existing operation lock until the result is committed.
    pub fn validate_environment(
        &self,
        state: &EnvironmentStateRecord,
        authorization_id: &Id,
    ) -> Result<Self, HostControlError> {
        if state.runtime_owner.is_some() || state.lifecycle != LifecycleState::Stopped {
            return Err(HostControlError::invalid(
                "cleanup requires the selected environment to be stopped",
            ));
        }
        if self.scope
            != (OperationScope::Environment {
                project_id: state.project_id.clone(),
                environment_id: state.environment_id.clone(),
            })
            || (self.operation != DestructiveOperation::GarbageCollection
                && self.plan_fingerprint != state.plan_fingerprint)
        {
            return Err(HostControlError::destructive_refused());
        }
        self.validate_current(authorization_id, &state.resources)
    }

    /// Build the next state only after exact selected ownership is accounted for.
    /// Persistence stays with the lifecycle owner, not the effect executor.
    pub fn complete_environment_cleanup(
        &self,
        state: &EnvironmentStateRecord,
        removed: &[OwnershipProof],
        completed_at: String,
    ) -> Result<EnvironmentStateRecord, HostControlError> {
        let current = self.validate_environment(state, &self.destructive_authorization_id)?;
        let selected = current.selected_candidates().collect::<Vec<_>>();
        let removed_ids = removed
            .iter()
            .map(|item| &item.resource_id)
            .collect::<BTreeSet<_>>();
        if selected.len() != removed.len()
            || removed_ids.len() != removed.len()
            || selected.iter().any(|candidate| {
                !removed.iter().any(|ownership| {
                    require_exact_ownership(&candidate.ownership, ownership).is_ok()
                })
            })
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let scopes = selected
            .iter()
            .flat_map(|candidate| {
                std::iter::once(candidate.durability.scope)
                    .chain(candidate.contained_scopes.iter().copied())
            })
            .collect::<BTreeSet<_>>();
        let mut next = state.clone();
        next.resources
            .retain(|resource| !removed_ids.contains(&resource.recorded_ownership.resource_id));
        let absent = next.resources.is_empty();
        next.lifecycle = if absent {
            LifecycleState::Absent
        } else {
            LifecycleState::Stopped
        };
        if absent || scopes.contains(&DurabilityScope::Compute) {
            next.codex = None;
            next.session = None;
        } else if scopes.contains(&DurabilityScope::CodexSession) {
            next.session = None;
        }
        next.updated_at = completed_at;
        next.validate()?;
        Ok(next)
    }
}

fn classify(
    operation: DestructiveOperation,
    selected_scopes: &[DurabilityScope],
    observation: &ResourceObservation,
) -> Result<DestructiveCandidate, HostControlError> {
    observation.validate()?;
    let reason = if !selected_scopes.contains(&observation.durability.scope)
        || observation
            .contained_scopes
            .iter()
            .any(|scope| !selected_scopes.contains(scope))
    {
        DestructiveReason::ScopeNotSelected
    } else if observation.durability.scope == DurabilityScope::ControllerJournal {
        DestructiveReason::ControllerJournalIsHostOwned
    } else if observation.observed_ownership.is_none() {
        DestructiveReason::OwnershipMissing
    } else if observation
        .observed_ownership
        .as_ref()
        .is_some_and(|observed| {
            require_exact_ownership(&observation.recorded_ownership, observed).is_err()
        })
    {
        DestructiveReason::OwnershipMismatch
    } else if observation.activity == ResourceActivity::Unknown {
        DestructiveReason::ActivityUnknown
    } else if observation.activity == ResourceActivity::Active {
        DestructiveReason::ResourceActive
    } else if observation.retained_dependency {
        DestructiveReason::RetainedDependency
    } else if operation == DestructiveOperation::GarbageCollection
        && (observation.durability.disposition == DurabilityDisposition::Durable
            || !observation.contained_scopes.is_empty())
    {
        DestructiveReason::DurableGarbage
    } else {
        DestructiveReason::Eligible
    };
    Ok(DestructiveCandidate {
        resource_kind: observation.resource_kind.clone(),
        ownership: observation.recorded_ownership.clone(),
        durability: observation.durability.clone(),
        contained_scopes: observation.contained_scopes.clone(),
        activity: observation.activity,
        retained_dependency: observation.retained_dependency,
        estimated_bytes: observation.estimated_bytes,
        selected: reason == DestructiveReason::Eligible,
        reason,
    })
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceMutationReceipt {
    pub resource_kind: Id,
    pub ownership: OwnershipProof,
    pub removed_at: String,
}

impl ResourceMutationReceipt {
    pub fn validate_for(&self, candidate: &DestructiveCandidate) -> Result<(), HostControlError> {
        if self.resource_kind != candidate.resource_kind
            || require_exact_ownership(&candidate.ownership, &self.ownership).is_err()
            || jiff::Timestamp::from_str(&self.removed_at).is_err()
        {
            return Err(HostControlError::invalid(
                "destructive mutation receipt does not match the authorized resource",
            ));
        }
        Ok(())
    }
}

/// Provider adapters implement one atomic compare-and-remove operation. A
/// failure that may have mutated must use `OPS_PARTIAL_STATE`.
pub trait DestructiveExecutor {
    fn remove_if_owned(
        &mut self,
        candidate: &DestructiveCandidate,
    ) -> Result<ResourceMutationReceipt, HostControlError>;
}

pub struct DestructiveExecution<'a> {
    pub preview: &'a DestructivePreview,
    pub authorization_id: &'a Id,
    pub current_observations: &'a [ResourceObservation],
    pub journal: &'a mut Journal,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DestructiveResult {
    pub schema: String,
    pub preview_digest: Digest,
    pub removed: Vec<ResourceMutationReceipt>,
    pub retained: Vec<DestructiveCandidate>,
}

impl DestructiveResult {
    pub fn from_completed_preview(
        preview: &DestructivePreview,
        removed_at: Option<&str>,
    ) -> Result<Self, HostControlError> {
        let result = Self {
            schema: DESTRUCTIVE_RESULT_SCHEMA.into(),
            preview_digest: preview.preview_digest.clone(),
            removed: preview
                .selected_candidates()
                .map(|candidate| {
                    Ok(ResourceMutationReceipt {
                        resource_kind: candidate.resource_kind.clone(),
                        ownership: candidate.ownership.clone(),
                        removed_at: removed_at
                            .ok_or_else(HostControlError::partial_state)?
                            .into(),
                    })
                })
                .collect::<Result<_, HostControlError>>()?,
            retained: preview
                .candidates
                .iter()
                .filter(|candidate| !candidate.selected)
                .cloned()
                .collect(),
        };
        result.validate_for(preview)?;
        Ok(result)
    }

    pub fn validate_for(&self, preview: &DestructivePreview) -> Result<(), HostControlError> {
        let selected = preview.selected_candidates().collect::<Vec<_>>();
        if self.schema != DESTRUCTIVE_RESULT_SCHEMA
            || self.preview_digest != preview.preview_digest
            || self.removed.len() != selected.len()
            || self.retained
                != preview
                    .candidates
                    .iter()
                    .filter(|candidate| !candidate.selected)
                    .cloned()
                    .collect::<Vec<_>>()
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        for (receipt, candidate) in self.removed.iter().zip(selected) {
            receipt.validate_for(candidate)?;
        }
        Ok(())
    }
}

impl<'a> DestructiveExecution<'a> {
    pub fn apply(
        self,
        executor: &mut impl DestructiveExecutor,
    ) -> Result<DestructiveResult, HostControlError> {
        let current = self
            .preview
            .validate_current(self.authorization_id, self.current_observations)?;
        let suffix = &current.preview_digest.as_str()[7..39];
        let operation_id = Id::new(format!("destructive:{suffix}"))?;
        let idempotency_key = Id::new(format!("idempotency:{suffix}"))?;
        self.journal.append(
            current_timestamp(),
            JournalEvent::Intent {
                operation_id: operation_id.clone(),
                idempotency_key,
                intent_digest: current.preview_digest.clone(),
            },
        )?;
        let mut removed = Vec::new();
        for candidate in current.selected_candidates() {
            let receipt = match executor.remove_if_owned(candidate) {
                Ok(receipt) => receipt,
                Err(error) => {
                    let partial = error.code == HostControlErrorCode::PartialState;
                    self.journal.append(
                        current_timestamp(),
                        JournalEvent::ProviderObserved {
                            operation_id: operation_id.clone(),
                            disposition: if partial {
                                ProviderDisposition::Partial
                            } else {
                                ProviderDisposition::Failed
                            },
                            receipt_digest: None,
                        },
                    )?;
                    self.journal.append(
                        current_timestamp(),
                        JournalEvent::Terminal {
                            operation_id,
                            disposition: if partial {
                                TerminalDisposition::Partial
                            } else {
                                TerminalDisposition::Failed
                            },
                        },
                    )?;
                    return Err(error);
                }
            };
            if receipt.validate_for(candidate).is_err() {
                self.journal.append(
                    current_timestamp(),
                    JournalEvent::ProviderObserved {
                        operation_id: operation_id.clone(),
                        disposition: ProviderDisposition::ContractMismatch,
                        receipt_digest: None,
                    },
                )?;
                self.journal.append(
                    current_timestamp(),
                    JournalEvent::Terminal {
                        operation_id,
                        disposition: TerminalDisposition::Partial,
                    },
                )?;
                return Err(HostControlError::partial_state());
            }
            let receipt_digest =
                Digest::of_json(&serde_json::to_value(&receipt).map_err(|_| {
                    HostControlError::invalid("destructive receipt could not be serialized")
                })?)
                .map_err(|_| {
                    HostControlError::invalid("destructive receipt could not be canonicalized")
                })?;
            self.journal.append(
                current_timestamp(),
                JournalEvent::ProviderObserved {
                    operation_id: operation_id.clone(),
                    disposition: ProviderDisposition::Succeeded,
                    receipt_digest: Some(receipt_digest),
                },
            )?;
            removed.push(receipt);
        }
        self.journal.append(
            current_timestamp(),
            JournalEvent::Terminal {
                operation_id,
                disposition: TerminalDisposition::Succeeded,
            },
        )?;
        Ok(DestructiveResult {
            schema: DESTRUCTIVE_RESULT_SCHEMA.to_owned(),
            preview_digest: current.preview_digest,
            removed,
            retained: current
                .candidates
                .into_iter()
                .filter(|candidate| !candidate.selected)
                .collect(),
        })
    }
}

fn authorization_id(prefix: &str, digest: &Digest) -> Result<Id, HostControlError> {
    Id::new(format!("{prefix}:{}", &digest.as_str()[7..]))
}

#[cfg(test)]
mod tests {
    use crate::{
        configuration::Digest,
        host_control::{
            HostControlError, HostControlErrorCode, Id, Journal, JournalEvent, OwnershipProof,
            ProviderDisposition, TerminalDisposition, test_support::TestDirectory,
        },
        operations::{
            DestructiveExecution, DestructiveExecutor, DestructiveOperation, DestructivePreview,
            DurabilityDecision, DurabilityDisposition, DurabilityScope, EnvironmentStateRecord,
            LifecycleState, OperationScope, ResolvedSchemaVersions, ResourceActivity,
            ResourceMutationReceipt, ResourceObservation,
        },
    };

    fn proof(resource: &str, nonce: &str) -> OwnershipProof {
        OwnershipProof {
            owner_id: Id::new("project-1").unwrap(),
            resource_id: Id::new(resource).unwrap(),
            provider_id: Id::new(format!("provider-{resource}")).unwrap(),
            creation_nonce: Id::new(nonce).unwrap(),
            receipt_digest: Digest::of_text(resource),
        }
    }

    fn observation(
        resource: &str,
        scope: DurabilityScope,
        disposition: DurabilityDisposition,
    ) -> ResourceObservation {
        let ownership = proof(resource, "nonce-1");
        ResourceObservation {
            contained_scopes: Vec::new(),
            resource_kind: Id::new("docker-volume").unwrap(),
            recorded_ownership: ownership.clone(),
            observed_ownership: Some(ownership),
            durability: DurabilityDecision::new(scope, disposition, true).unwrap(),
            activity: ResourceActivity::Inactive,
            retained_dependency: false,
            estimated_bytes: Some(10),
        }
    }

    struct RecordingExecutor(Vec<Id>);

    fn cleanup_state() -> (EnvironmentStateRecord, DestructivePreview) {
        let state = EnvironmentStateRecord::new(
            Id::new("project-1").unwrap(),
            Id::new("environment-1").unwrap(),
            LifecycleState::Stopped,
            Some(Digest::of_text("plan")),
            ResolvedSchemaVersions::current(),
            None,
            None,
            None,
            None,
            vec![
                observation(
                    "compute",
                    DurabilityScope::Compute,
                    DurabilityDisposition::Replaceable,
                ),
                observation(
                    "workspace",
                    DurabilityScope::Workspace,
                    DurabilityDisposition::Durable,
                ),
            ],
            "2026-09-26T00:00:00Z",
        )
        .unwrap();
        let preview = DestructivePreview::new(
            DestructiveOperation::Remove,
            OperationScope::Environment {
                project_id: state.project_id.clone(),
                environment_id: state.environment_id.clone(),
            },
            state.plan_fingerprint.clone(),
            vec![DurabilityScope::Compute],
            &state.resources,
        )
        .unwrap();
        (state, preview)
    }

    // TC-INT-HOST-CONTROL-001 I08: shared cleanup state transition only.
    #[test]
    fn environment_cleanup_preserves_unselected_resources_and_original_state() {
        let (state, preview) = cleanup_state();
        let original = state.clone();
        let completed = preview
            .complete_environment_cleanup(
                &state,
                &[state.resources[0].recorded_ownership.clone()],
                "2026-09-26T00:01:00Z".to_owned(),
            )
            .unwrap();
        assert_eq!(state, original);
        assert_eq!(completed.lifecycle, LifecycleState::Stopped);
        assert_eq!(completed.resources, state.resources[1..]);
        assert_eq!(completed.updated_at, "2026-09-26T00:01:00Z");
        let remaining = DestructivePreview::new(
            DestructiveOperation::Remove,
            preview.scope,
            state.plan_fingerprint,
            vec![DurabilityScope::Workspace],
            &completed.resources,
        )
        .unwrap();
        let absent = remaining
            .complete_environment_cleanup(
                &completed,
                &[completed.resources[0].recorded_ownership.clone()],
                "2026-09-26T00:02:00Z".to_owned(),
            )
            .unwrap();
        assert_eq!(absent.lifecycle, LifecycleState::Absent);
        assert!(absent.resources.is_empty());
    }

    // TC-INT-HOST-CONTROL-001 I08: stale or different-environment authority fails.
    #[test]
    fn environment_cleanup_rechecks_scope_plan_activity_and_authorization() {
        let (state, preview) = cleanup_state();
        for variation in 0..6 {
            let mut changed = state.clone();
            let mut authorization = preview.destructive_authorization_id.clone();
            match variation {
                0 => changed.project_id = Id::new("other-project").unwrap(),
                1 => changed.environment_id = Id::new("other-environment").unwrap(),
                2 => changed.plan_fingerprint = Some(Digest::of_text("other-plan")),
                3 => changed.lifecycle = LifecycleState::Ready,
                4 => changed.resources[0].activity = ResourceActivity::Active,
                5 => authorization = Id::new("other-authorization").unwrap(),
                _ => unreachable!(),
            }
            assert!(
                preview
                    .validate_environment(&changed, &authorization)
                    .is_err(),
                "{variation}"
            );
        }
    }

    // TC-SEC-HOST-CONTROL-001 S07: no forged, incomplete or widened completion.
    #[test]
    fn environment_cleanup_requires_exact_complete_ownership_receipts() {
        let (state, preview) = cleanup_state();
        let selected = state.resources[0].recorded_ownership.clone();
        let mut forged = selected.clone();
        forged.creation_nonce = Id::new("other-creation").unwrap();
        for removed in [
            vec![],
            vec![forged],
            vec![selected.clone(), selected.clone()],
            vec![selected, state.resources[1].recorded_ownership.clone()],
        ] {
            assert_eq!(
                preview
                    .complete_environment_cleanup(
                        &state,
                        &removed,
                        "2026-09-26T00:01:00Z".to_owned(),
                    )
                    .unwrap_err()
                    .code,
                HostControlErrorCode::ProviderContractMismatch
            );
        }
    }

    impl DestructiveExecutor for RecordingExecutor {
        fn remove_if_owned(
            &mut self,
            candidate: &super::DestructiveCandidate,
        ) -> Result<ResourceMutationReceipt, HostControlError> {
            self.0.push(candidate.ownership.resource_id.clone());
            Ok(ResourceMutationReceipt {
                resource_kind: candidate.resource_kind.clone(),
                ownership: candidate.ownership.clone(),
                removed_at: "2026-08-22T12:00:00Z".to_owned(),
            })
        }
    }

    struct ForgedReceiptExecutor;

    impl DestructiveExecutor for ForgedReceiptExecutor {
        fn remove_if_owned(
            &mut self,
            candidate: &super::DestructiveCandidate,
        ) -> Result<ResourceMutationReceipt, HostControlError> {
            let mut ownership = candidate.ownership.clone();
            ownership.creation_nonce = Id::new("forged-nonce").unwrap();
            Ok(ResourceMutationReceipt {
                resource_kind: candidate.resource_kind.clone(),
                ownership,
                removed_at: "2026-08-22T12:00:00Z".to_owned(),
            })
        }
    }

    #[test]
    fn garbage_collection_never_selects_durable_or_unowned_resources() {
        let mut unowned = observation(
            "unknown-1",
            DurabilityScope::Caches,
            DurabilityDisposition::Replaceable,
        );
        unowned.observed_ownership.as_mut().unwrap().creation_nonce =
            Id::new("forged-nonce").unwrap();
        let preview = DestructivePreview::new(
            DestructiveOperation::GarbageCollection,
            OperationScope::Global,
            None,
            vec![DurabilityScope::Caches, DurabilityScope::Workspace],
            &[
                observation(
                    "cache-1",
                    DurabilityScope::Caches,
                    DurabilityDisposition::Replaceable,
                ),
                observation(
                    "workspace-1",
                    DurabilityScope::Workspace,
                    DurabilityDisposition::Durable,
                ),
                unowned,
            ],
        )
        .unwrap();
        assert_eq!(preview.selected_candidates().count(), 1);
    }

    #[test]
    fn container_cleanup_requires_every_contained_data_scope() {
        let mut container = observation(
            "primary",
            DurabilityScope::Compute,
            DurabilityDisposition::Replaceable,
        );
        container.resource_kind = Id::new("docker-container").unwrap();
        container.contained_scopes =
            vec![DurabilityScope::Workspace, DurabilityScope::CodexSession];
        for (operation, scopes, selected) in [
            (
                DestructiveOperation::Remove,
                vec![DurabilityScope::Compute],
                false,
            ),
            (
                DestructiveOperation::Remove,
                vec![DurabilityScope::Compute, DurabilityScope::Workspace],
                false,
            ),
            (
                DestructiveOperation::Remove,
                vec![
                    DurabilityScope::Compute,
                    DurabilityScope::Workspace,
                    DurabilityScope::CodexSession,
                ],
                true,
            ),
            (
                DestructiveOperation::GarbageCollection,
                vec![
                    DurabilityScope::Compute,
                    DurabilityScope::Workspace,
                    DurabilityScope::CodexSession,
                ],
                false,
            ),
        ] {
            let preview = DestructivePreview::new(
                operation,
                OperationScope::Global,
                None,
                scopes,
                &[container.clone()],
            )
            .unwrap();
            assert_eq!(preview.selected_candidates().count() == 1, selected);
        }
    }

    #[test]
    fn apply_requires_the_unchanged_exact_preview_and_authorization() {
        let observations = vec![observation(
            "cache-1",
            DurabilityScope::Caches,
            DurabilityDisposition::Replaceable,
        )];
        let preview = DestructivePreview::new(
            DestructiveOperation::GarbageCollection,
            OperationScope::Global,
            None,
            vec![DurabilityScope::Caches],
            &observations,
        )
        .unwrap();
        let directory = TestDirectory::new();
        let mut journal = Journal::open(directory.path().join("journal.jsonl")).unwrap();
        let mut executor = RecordingExecutor(Vec::new());
        let result = DestructiveExecution {
            preview: &preview,
            authorization_id: &preview.destructive_authorization_id,
            current_observations: &observations,
            journal: &mut journal,
        }
        .apply(&mut executor)
        .unwrap();
        assert_eq!(result.removed.len(), 1);
        result.validate_for(&preview).unwrap();
        let encoded = serde_json::to_vec(&result).unwrap();
        let mut reply: super::DestructiveResult = serde_json::from_slice(&encoded).unwrap();
        reply.validate_for(&preview).unwrap();
        reply.removed[0].ownership.creation_nonce = Id::new("foreign-creation").unwrap();
        assert!(reply.validate_for(&preview).is_err());
        assert_eq!(executor.0, vec![Id::new("cache-1").unwrap()]);
        assert_eq!(journal.records().len(), 3);
    }

    #[test]
    fn changed_identity_refuses_before_executor_or_journal() {
        let observations = vec![observation(
            "cache-1",
            DurabilityScope::Caches,
            DurabilityDisposition::Replaceable,
        )];
        let preview = DestructivePreview::new(
            DestructiveOperation::GarbageCollection,
            OperationScope::Global,
            None,
            vec![DurabilityScope::Caches],
            &observations,
        )
        .unwrap();
        let mut changed = observations.clone();
        changed[0]
            .observed_ownership
            .as_mut()
            .unwrap()
            .creation_nonce = Id::new("replacement-nonce").unwrap();
        let directory = TestDirectory::new();
        let mut journal = Journal::open(directory.path().join("journal.jsonl")).unwrap();
        let mut executor = RecordingExecutor(Vec::new());
        let error = DestructiveExecution {
            preview: &preview,
            authorization_id: &preview.destructive_authorization_id,
            current_observations: &changed,
            journal: &mut journal,
        }
        .apply(&mut executor)
        .unwrap_err();
        assert_eq!(
            error.code,
            crate::host_control::HostControlErrorCode::DestructiveRefused
        );
        assert!(executor.0.is_empty());
        assert!(journal.records().is_empty());
    }

    #[test]
    fn malformed_post_mutation_receipt_is_journaled_as_partial() {
        let observations = vec![observation(
            "cache-1",
            DurabilityScope::Caches,
            DurabilityDisposition::Replaceable,
        )];
        let preview = DestructivePreview::new(
            DestructiveOperation::GarbageCollection,
            OperationScope::Global,
            None,
            vec![DurabilityScope::Caches],
            &observations,
        )
        .unwrap();
        let directory = TestDirectory::new();
        let mut journal = Journal::open(directory.path().join("journal.jsonl")).unwrap();
        let error = DestructiveExecution {
            preview: &preview,
            authorization_id: &preview.destructive_authorization_id,
            current_observations: &observations,
            journal: &mut journal,
        }
        .apply(&mut ForgedReceiptExecutor)
        .unwrap_err();
        assert_eq!(error.code, HostControlErrorCode::PartialState);
        assert!(matches!(
            &journal.records()[1].event,
            JournalEvent::ProviderObserved {
                disposition: ProviderDisposition::ContractMismatch,
                ..
            }
        ));
        assert!(matches!(
            &journal.records()[2].event,
            JournalEvent::Terminal {
                disposition: TerminalDisposition::Partial,
                ..
            }
        ));
    }
}
