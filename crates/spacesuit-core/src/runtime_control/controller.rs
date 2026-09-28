use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use crate::{
    configuration::Digest,
    host_control::{
        HostControlError, Id, JournalEvent, JournalRecord, ProviderDisposition,
        TerminalDisposition, require_exact_ownership, require_same_ownership_lineage,
    },
};

use super::{
    CancelFreshOperation, CancelFreshRequest, CreateFreshRequest, DeleteClaim, DeleteClaimFence,
    DeleteHostResult, FreshCancelOutcome, FreshCancelReceipt, FreshClaim, FreshClaimFence,
    FreshHostCapability, FreshHostRegistration, FreshOutcome, FreshReceipt, FreshReceiptOperation,
    RegisteredEnvironmentProfile, RuntimeBackend, RuntimeBackendFailure,
    RuntimeControllerCapabilitySnapshot, RuntimeControllerEnvironmentCapability,
    RuntimeControllerError, RuntimeControllerErrorCode, RuntimeControllerOperation,
    RuntimeControllerOutcome, RuntimeControllerQuota, RuntimeControllerReceipt,
    RuntimeControllerRemoteReceipt, RuntimeControllerRemoteRequest, RuntimeControllerRequest,
    RuntimeEnvironmentObservation, RuntimeEnvironmentRecord,
    contract::RUNTIME_CONTROLLER_CONTRACT_VERSION,
    store::{
        DurableControllerState, FreshCreation, MutationJournalProgress, PendingDelete,
        PendingMutation, RuntimeControllerStore, RuntimeDeleteIntent, StoredFreshReceipt,
        StoredReceipt,
    },
};

pub struct RuntimeController {
    pub(super) store: RuntimeControllerStore,
    pub(super) state: DurableControllerState,
    pub(super) publication_recovery_failures: BTreeMap<Id, HostControlError>,
    fresh_wait: Option<(Id, u64, Arc<AtomicBool>, bool)>,
    #[cfg(test)]
    fault_point: Option<RuntimeControllerFaultPoint>,
}

/// Immutable deletion work. The executor has no writable Controller store.
#[derive(Clone, Debug)]
pub struct RuntimeDeleteExecution {
    pub operation_id: Id,
    pub request: RuntimeControllerRequest,
    pub profile: RegisteredEnvironmentProfile,
    pub environment: RuntimeEnvironmentRecord,
    pub resource_set_fingerprint: Digest,
    pub preview: Option<crate::operations::DestructivePreview>,
    pub deadline_ms: u64,
    pub journal: Vec<JournalRecord>,
}

/// Immutable retained lifecycle work; no provider or writable store crosses
/// from the Controller owner to its executor.
#[derive(Clone, Debug, PartialEq)]
pub struct RuntimeRetainedExecution {
    pub request: RuntimeControllerRequest,
    pub profile: RegisteredEnvironmentProfile,
    pub environment: RuntimeEnvironmentRecord,
}

/// One live local waiter. Expiry and disconnect release only this waiter's
/// token, independently of the Controller mutex or any later waiter.
#[must_use = "hold the lease until the local wait finishes"]
pub struct FreshWaitLease(Arc<AtomicBool>);

impl Drop for FreshWaitLease {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum RuntimeControllerFaultPoint {
    PendingSavedBeforeIntent,
    ProviderObservedBeforeFinalState,
    FinalStateSavedBeforeTerminal,
    FreshStateSavedBeforeJournal,
    DeleteCompletionSavedBeforeJournal,
}

impl RuntimeController {
    pub fn open(
        root: impl Into<PathBuf>,
        runtime_id: Id,
        installation_quota: RuntimeControllerQuota,
    ) -> Result<Self, HostControlError> {
        let (store, state) = RuntimeControllerStore::open(root, runtime_id, installation_quota)?;
        let mut controller = Self {
            store,
            state,
            publication_recovery_failures: BTreeMap::new(),
            fresh_wait: None,
            #[cfg(test)]
            fault_point: None,
        };
        controller.recover_publications();
        controller.finish_saved_runtime_delete()?;
        Ok(controller)
    }

    pub fn validate_imported_environment_registration(
        &self,
        profile: &RegisteredEnvironmentProfile,
        environment: &RuntimeEnvironmentRecord,
    ) -> Result<(), HostControlError> {
        if self.state.pending.is_some() || self.state.fresh_pending.is_some() {
            return Err(HostControlError::invalid(
                "a runtime profile cannot change while a mutation is pending",
            ));
        }
        self.validate_registration(profile, environment)
    }

    fn validate_registration(
        &self,
        profile: &RegisteredEnvironmentProfile,
        environment: &RuntimeEnvironmentRecord,
    ) -> Result<(), HostControlError> {
        profile.validate()?;
        environment.validate()?;
        if profile.runtime_id != self.state.runtime_id
            || environment.runtime_id != profile.runtime_id
            || environment.project_id != profile.project_id
            || environment.profile_id != profile.profile_id
            || environment.profile_generation != profile.generation
            || profile.project_quota.max_environments
                > self.state.installation_quota.max_environments
            || profile.project_quota.max_running_environments
                > self.state.installation_quota.max_running_environments
            || !self.state.has_capacity_for_profile(&profile.profile_id)
        {
            return Err(HostControlError::invalid(
                "runtime profile does not fit this controller registration",
            ));
        }
        if self.state.profiles.values().any(|current| {
            current.profile_id != profile.profile_id
                && current.project_id == profile.project_id
                && current.project_quota != profile.project_quota
        }) {
            return Err(HostControlError::invalid(
                "runtime profiles for one project must share one project quota",
            ));
        }
        if let Some(current) = self.state.profiles.get(&profile.profile_id)
            && current != profile
            && (profile.project_id != current.project_id
                || profile.backend_kind != current.backend_kind
                || current
                    .generation
                    .checked_add(1)
                    .is_none_or(|next| next != profile.generation))
        {
            return Err(HostControlError::invalid(
                "runtime profile replacement is stale or changes immutable identity",
            ));
        }
        if self.state.environments.values().any(|current| {
            current.profile_id == profile.profile_id
                && current.environment_id != environment.environment_id
        }) {
            return Err(HostControlError::invalid(
                "runtime profile is already bound to another environment",
            ));
        }
        if let Some(current) = self.state.environments.get(&environment.environment_id) {
            let exact_environment = current.environment_generation
                <= environment.environment_generation
                && require_exact_ownership(&current.ownership, &environment.ownership).is_ok();
            let successor_environment = current
                .environment_generation
                .checked_add(1)
                .is_some_and(|next| next == environment.environment_generation)
                && current
                    .app_server_process_generation
                    .checked_add(1)
                    .is_some_and(|next| next == environment.app_server_process_generation)
                && current
                    .profile_generation
                    .checked_add(1)
                    .is_some_and(|next| next == environment.profile_generation)
                && require_same_ownership_lineage(&current.ownership, &environment.ownership)
                    .is_ok();
            if current.project_id != environment.project_id
                || current.profile_id != environment.profile_id
                || (!exact_environment && !successor_environment)
            {
                return Err(HostControlError::invalid(
                    "imported runtime environment changes its retained identity",
                ));
            }
        } else {
            let project_environments = self
                .state
                .environments
                .values()
                .filter(|current| current.project_id == profile.project_id)
                .count();
            if self.state.environments.len()
                >= self.state.installation_quota.max_environments as usize
                || project_environments >= profile.project_quota.max_environments as usize
            {
                return Err(HostControlError::invalid(
                    "runtime environment does not fit this controller registration",
                ));
            }
        }
        if environment.running {
            let other_running = self.state.environments.values().filter(|current| {
                current.environment_id != environment.environment_id && current.running
            });
            let installation_running = other_running.clone().count();
            let project_running = other_running
                .filter(|current| current.project_id == profile.project_id)
                .count();
            if installation_running
                >= self.state.installation_quota.max_running_environments as usize
                || project_running >= profile.project_quota.max_running_environments as usize
            {
                return Err(HostControlError::invalid(
                    "running runtime environment does not fit this controller registration",
                ));
            }
        }
        Ok(())
    }

    pub fn register_imported_environment(
        &mut self,
        profile: RegisteredEnvironmentProfile,
        environment: RuntimeEnvironmentRecord,
    ) -> Result<(), HostControlError> {
        self.validate_imported_environment_registration(&profile, &environment)?;
        let mut next = self.state.clone();
        next.profiles.insert(profile.profile_id.clone(), profile);
        next.environments
            .insert(environment.environment_id.clone(), environment);
        self.store.save(&next)?;
        self.state = next;
        Ok(())
    }

    /// Validate the exact durable registration that a local runtime adapter
    /// intends to retire. This operation is outside the remotely callable
    /// lifecycle surface and cannot race an in-flight lifecycle mutation.
    pub fn validate_imported_environment_unregistration(
        &self,
        runtime_id: &Id,
        project_id: &Id,
        environment_id: &Id,
        profile_id: &Id,
        profile_generation: u64,
        environment_generation: u64,
    ) -> Result<(), HostControlError> {
        if profile_generation == 0 || environment_generation == 0 {
            return Err(HostControlError::invalid(
                "runtime environment unregistration generations are invalid",
            ));
        }
        if runtime_id != &self.state.runtime_id {
            return Err(HostControlError::invalid(
                "runtime environment unregistration targets another runtime",
            ));
        }
        let matching_delete = self
            .state
            .pending
            .as_ref()
            .and_then(|pending| pending.delete.as_ref())
            .is_some_and(|delete| {
                delete.claimed
                    && &delete.claim.runtime_id == runtime_id
                    && delete.claim.request.project_id.as_ref() == Some(project_id)
                    && &delete.claim.request.environment_id == environment_id
                    && &delete.claim.profile_id == profile_id
                    && delete.claim.request.profile_generation == Some(profile_generation)
                    && delete.claim.request.expected_environment_generation
                        == Some(environment_generation)
            });
        if (self.state.pending.is_some() && !matching_delete) || self.state.fresh_pending.is_some()
        {
            return Err(HostControlError::invalid(
                "a runtime environment cannot be unregistered while a mutation is pending",
            ));
        }
        let Some(environment) = self.state.environments.get(environment_id) else {
            if self.state.profiles.contains_key(profile_id) {
                return Err(HostControlError::invalid(
                    "runtime environment unregistration profile is still registered",
                ));
            }
            return Ok(());
        };
        if environment.runtime_id != *runtime_id
            || environment.project_id != *project_id
            || environment.environment_id != *environment_id
            || environment.profile_id != *profile_id
            || environment.profile_generation != profile_generation
            || environment.environment_generation != environment_generation
        {
            return Err(HostControlError::invalid(
                "runtime environment unregistration does not match its registration",
            ));
        }
        let profile = self.state.profiles.get(profile_id).ok_or_else(|| {
            HostControlError::invalid("runtime environment unregistration profile is missing")
        })?;
        if profile.runtime_id != *runtime_id
            || profile.project_id != *project_id
            || profile.profile_id != *profile_id
            || profile.generation != profile_generation
        {
            return Err(HostControlError::invalid(
                "runtime environment unregistration does not match its profile",
            ));
        }
        Ok(())
    }

    /// Remove one exact local registration and its controller-owned residue.
    /// A repeated request is a successful no-op once every matching record is
    /// absent.
    pub fn unregister_imported_environment(
        &mut self,
        runtime_id: &Id,
        project_id: &Id,
        environment_id: &Id,
        profile_id: &Id,
        profile_generation: u64,
        environment_generation: u64,
    ) -> Result<bool, HostControlError> {
        self.validate_imported_environment_unregistration(
            runtime_id,
            project_id,
            environment_id,
            profile_id,
            profile_generation,
            environment_generation,
        )?;
        let mut next = self.state.clone();
        let environment_removed = next.environments.remove(environment_id).is_some();
        if environment_removed {
            next.retired_profile_generation =
                next.retired_profile_generation.max(profile_generation);
        }
        let profile_removed = environment_removed
            && !next
                .environments
                .values()
                .any(|environment| environment.profile_id == *profile_id)
            && next.profiles.remove(profile_id).is_some();
        let receipt_count = next.receipts.len();
        next.receipts.retain(|_, stored| {
            stored.receipt.environment_id != *environment_id
                || stored.delete_fence.is_some()
                || stored.runtime_delete_fingerprint.is_some()
        });
        if let Some(delete) = next
            .pending
            .as_mut()
            .and_then(|pending| pending.delete.as_mut())
        {
            delete.registration_removed = true;
        }
        let receipts_removed = next.receipts.len() != receipt_count;
        let collecting = if environment_removed {
            super::publication::release_environment_inputs(&mut next, project_id, environment_id)
        } else {
            Vec::new()
        };
        let changed = environment_removed || profile_removed || receipts_removed;
        if changed {
            self.store.save(&next)?;
            self.state = next;
            for id in collecting {
                let _ = self.finish_publication_cleanup_recorded(&id);
            }
        }
        Ok(changed)
    }

    #[must_use]
    pub fn profile(&self, profile_id: &Id) -> Option<&RegisteredEnvironmentProfile> {
        self.state.profiles.get(profile_id)
    }

    /// A new inventory entry must never reuse a retired mutation fence. Keep
    /// one high-water mark, rather than an unbounded set of retired identities.
    pub fn next_profile_generation(&self) -> Result<u64, HostControlError> {
        self.state
            .profiles
            .values()
            .map(|profile| profile.generation)
            .chain(std::iter::once(self.state.retired_profile_generation))
            .max()
            .unwrap_or(0)
            .checked_add(1)
            .ok_or_else(|| HostControlError::invalid("runtime profile generation is exhausted"))
    }

    #[must_use]
    pub fn retired_profile_generation(&self) -> u64 {
        self.state.retired_profile_generation
    }

    #[must_use]
    pub fn environment(&self, environment_id: &Id) -> Option<&RuntimeEnvironmentRecord> {
        self.state.environments.get(environment_id)
    }

    #[must_use]
    pub fn installation_quota(&self) -> RuntimeControllerQuota {
        self.state.installation_quota
    }

    pub fn register_fresh_host(
        &mut self,
        registration: FreshHostRegistration,
    ) -> Result<(), HostControlError> {
        registration.validate()?;
        if registration.runtime_id != self.state.runtime_id
            || registration.templates.iter().any(|template| {
                template.project_quota.max_environments
                    > self.state.installation_quota.max_environments
                    || template.project_quota.max_running_environments
                        > self.state.installation_quota.max_running_environments
                    || self.state.profiles.values().any(|profile| {
                        profile.project_id == template.project_id
                            && profile.project_quota != template.project_quota
                    })
            })
        {
            return Err(HostControlError::invalid(
                "Fresh registration exceeds local authority",
            ));
        }
        if let Some(current) = &self.state.fresh_host {
            if current.runtime_id == registration.runtime_id
                && current.host_id == registration.host_id
                && current.host_generation == registration.host_generation
                && current.target_fingerprint == registration.target_fingerprint
                && current.templates == registration.templates
                && !self.state.fresh_revoked
            {
                return Ok(());
            }
            if registration.host_generation <= current.host_generation {
                return Err(HostControlError::invalid(
                    "Fresh registration generation is stale",
                ));
            }
        }
        let mut next = self.state.clone();
        next.fresh_host = Some(registration);
        next.fresh_revoked = false;
        self.save_fresh_state(next)?;
        Ok(())
    }

    pub fn revoke_fresh_host(
        &mut self,
        runtime: &Id,
        host: &Id,
        generation: u64,
    ) -> Result<(), HostControlError> {
        self.match_fresh_host(runtime, host, generation)?;
        let mut next = self.state.clone();
        next.fresh_revoked = true;
        self.save_fresh_state(next)?;
        Ok(())
    }

    fn match_fresh_host(
        &self,
        runtime: &Id,
        host: &Id,
        generation: u64,
    ) -> Result<(), HostControlError> {
        if runtime != &self.state.runtime_id
            || self.state.fresh_host.as_ref().is_none_or(|registered| {
                registered.host_id != *host || registered.host_generation != generation
            })
        {
            return Err(HostControlError::invalid(
                "Fresh host registration does not match",
            ));
        }
        Ok(())
    }

    pub fn begin_fresh_wait(
        &mut self,
        runtime: &Id,
        host: &Id,
        generation: u64,
    ) -> Result<FreshWaitLease, HostControlError> {
        self.begin_native_wait(runtime, host, generation, false)
    }

    pub fn begin_host_wait(
        &mut self,
        runtime: &Id,
        host: &Id,
        generation: u64,
    ) -> Result<FreshWaitLease, HostControlError> {
        self.begin_native_wait(runtime, host, generation, true)
    }

    fn begin_native_wait(
        &mut self,
        runtime: &Id,
        host: &Id,
        generation: u64,
        allow_delete: bool,
    ) -> Result<FreshWaitLease, HostControlError> {
        let deletion_reconciliation = allow_delete
            && self
                .state
                .pending
                .as_ref()
                .and_then(|pending| pending.delete.as_ref())
                .is_some_and(|delete| {
                    delete.claimed
                        && &delete.claim.runtime_id == runtime
                        && &delete.claim.host_id == host
                        && delete.claim.host_generation == generation
                });
        let reconciliation = deletion_reconciliation
            || self
                .state
                .fresh_pending
                .as_ref()
                .and_then(|key| self.state.fresh_creations.get(key))
                .is_some_and(|creation| {
                    &creation.claim.runtime_id == runtime
                        && &creation.claim.host_id == host
                        && creation.claim.host_generation == generation
                        && creation.claimed_attempts.contains(&creation.claim.attempt)
                });
        if !reconciliation {
            self.match_fresh_host(runtime, host, generation)?;
        }
        if (!reconciliation && self.state.fresh_revoked)
            || self
                .fresh_wait
                .as_ref()
                .is_some_and(|(_, _, live, _)| live.load(Ordering::Acquire))
        {
            return Err(HostControlError::invalid(
                "Fresh waiter is unavailable or already connected",
            ));
        }
        let live = Arc::new(AtomicBool::new(true));
        self.fresh_wait = Some((host.clone(), generation, Arc::clone(&live), allow_delete));
        Ok(FreshWaitLease(live))
    }

    pub fn end_fresh_wait(&mut self) {
        if let Some((_, _, live, _)) = self.fresh_wait.take() {
            live.store(false, Ordering::Release);
        }
    }

    pub(super) fn fresh_wait_matches(&self, host: &Id, generation: u64) -> bool {
        self.fresh_wait
            .as_ref()
            .is_some_and(|(current, current_generation, live, _)| {
                current == host && *current_generation == generation && live.load(Ordering::Acquire)
            })
    }

    fn delete_host_for(&self, project: &Id) -> Option<&FreshHostRegistration> {
        self.state.fresh_host.as_ref().filter(|host| {
            !self.state.fresh_revoked
                && host
                    .templates
                    .iter()
                    .any(|template| &template.project_id == project)
                && self
                    .fresh_wait
                    .as_ref()
                    .is_some_and(|(id, generation, live, delete)| {
                        *delete
                            && id == &host.host_id
                            && *generation == host.host_generation
                            && live.load(Ordering::Acquire)
                    })
        })
    }

    /// Select pending runtime deletion without inspecting Docker or payloads.
    pub fn runtime_deletion_pending(&self, environment: &Id) -> bool {
        self.state.pending.as_ref().is_some_and(|pending| {
            &pending.request.environment_id == environment && pending.runtime_delete.is_some()
        })
    }

    /// Select pending runtime deletion without inspecting Docker or payloads.
    /// Private component removal uses the same owner, journal and worker as
    /// full deletion. Its digest includes the confirmed inventory; a public
    /// whole-environment request cannot replay a partial removal's receipt.
    pub fn admit_runtime_component_removal<B: RuntimeBackend>(
        &mut self,
        request: RuntimeControllerRequest,
        preview: crate::operations::DestructivePreview,
        backend: &mut B,
    ) -> Result<RuntimeControllerReceipt, HostControlError> {
        if !self.runtime_component_removal_recorded(&request, &preview)?
            && !self.runtime_manages_environment(&request.environment_id)
        {
            return Err(HostControlError::destructive_refused());
        }
        self.admit_request(request, backend, false, Some(preview))?
            .ok_or_else(HostControlError::partial_state)
    }

    /// Known requests keep their frozen selection after effects change inventory.
    pub fn runtime_component_removal_recorded(
        &self,
        request: &RuntimeControllerRequest,
        preview: &crate::operations::DestructivePreview,
    ) -> Result<bool, HostControlError> {
        let digest = removal_request_digest(request, Some(preview))?;
        let recorded = self
            .state
            .receipts
            .get(&request.idempotency_key)
            .map(|stored| &stored.request_digest)
            .or_else(|| {
                self.state
                    .pending
                    .as_ref()
                    .filter(|pending| pending.request.idempotency_key == request.idempotency_key)
                    .map(|pending| &pending.request_digest)
            });
        match recorded {
            Some(recorded) if recorded != &digest => Err(HostControlError::destructive_refused()),
            Some(_) => Ok(true),
            None => Ok(false),
        }
    }

    /// Render the existing cleanup result from the immutable acknowledgement
    /// and physical-removal journal; no second result record is retained.
    pub fn runtime_component_removal_result(
        &self,
        request: &RuntimeControllerRequest,
        preview: &crate::operations::DestructivePreview,
    ) -> Result<Option<crate::operations::DestructiveResult>, HostControlError> {
        let digest = removal_request_digest(request, Some(preview))?;
        let Some(stored) = self
            .state
            .receipts
            .get(&request.idempotency_key)
            .filter(|stored| {
                stored.request_digest == digest
                    && stored.receipt.outcome == RuntimeControllerOutcome::Observed
            })
        else {
            return Ok(None);
        };
        let effect = format!("{}-remove", operation_id(&stored.request_digest)?);
        let completed = self
            .store
            .journal_records()
            .iter()
            .rev()
            .find(|record| {
                matches!(&record.event, JournalEvent::Terminal { operation_id, disposition }
                if operation_id.as_str() == effect
                    && *disposition == TerminalDisposition::Succeeded)
            })
            .ok_or_else(HostControlError::partial_state)?;
        crate::operations::DestructiveResult::from_completed_preview(
            preview,
            Some(&completed.timestamp),
        )
        .map(Some)
    }

    pub fn next_runtime_delete_execution(
        &self,
    ) -> Result<Option<RuntimeDeleteExecution>, HostControlError> {
        let Some(pending) = &self.state.pending else {
            return Ok(None);
        };
        let Some(delete) = &pending.runtime_delete else {
            return Ok(None);
        };
        if delete.deferred || delete.completed {
            return Ok(None);
        }
        self.runtime_delete_snapshot().map(Some)
    }

    fn runtime_delete_snapshot(&self) -> Result<RuntimeDeleteExecution, HostControlError> {
        let pending = self
            .state
            .pending
            .as_ref()
            .ok_or_else(HostControlError::partial_state)?;
        let delete = pending
            .runtime_delete
            .as_ref()
            .ok_or_else(HostControlError::partial_state)?;
        let environment = self
            .state
            .environments
            .get(&pending.request.environment_id)
            .ok_or_else(HostControlError::partial_state)?
            .clone();
        let profile = self
            .state
            .profiles
            .get(&environment.profile_id)
            .ok_or_else(HostControlError::partial_state)?
            .clone();
        let stop = format!("{}-stop", pending.operation_id);
        let remove = format!("{}-remove", pending.operation_id);
        Ok(RuntimeDeleteExecution {
            operation_id: pending.operation_id.clone(),
            request: pending.request.clone(),
            environment,
            profile,
            resource_set_fingerprint: delete.resource_set_fingerprint.clone(),
            preview: delete.preview.clone(),
            deadline_ms: delete.deadline_ms,
            journal: self
                .store
                .journal_records()
                .iter()
                .filter(|record| {
                    let operation = super::launch::event_operation(&record.event).as_str();
                    operation == stop || operation == remove
                })
                .cloned()
                .collect(),
        })
    }

    /// Only the state owner acknowledges effects on this exact deletion.
    pub fn append_runtime_delete_event(
        &mut self,
        operation: &Id,
        event: JournalEvent,
        now_ms: u64,
    ) -> Result<JournalRecord, HostControlError> {
        let job = self
            .next_runtime_delete_execution()?
            .ok_or_else(HostControlError::partial_state)?;
        let effect = super::launch::event_operation(&event);
        let effect_ids = [format!("{operation}-stop"), format!("{operation}-remove")];
        if &job.operation_id != operation
            || !effect_ids.iter().any(|id| id == effect.as_str())
            || matches!(event, JournalEvent::AdmissionNonceConsumed { .. })
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let prior = job
            .journal
            .iter()
            .rev()
            .find(|record| super::launch::event_operation(&record.event) == effect);
        if let JournalEvent::Intent {
            idempotency_key,
            intent_digest,
            ..
        } = &event
        {
            if now_ms >= job.deadline_ms
                || idempotency_key.as_str() != format!("{effect}-key")
                || job.journal.iter().any(|record| {
                    matches!(&record.event, JournalEvent::Intent {
                    operation_id, idempotency_key: key, intent_digest: digest,
                } if operation_id == effect && (key != idempotency_key || digest != intent_digest))
                })
            {
                return Err(HostControlError::invalid(
                    "runtime deletion intent is expired or changed",
                ));
            }
            for other in effect_ids.iter().filter(|id| *id != effect.as_str()) {
                if job
                    .journal
                    .iter()
                    .rev()
                    .find(|record| super::launch::event_operation(&record.event).as_str() == other)
                    .is_some_and(|record| {
                        !matches!(
                            record.event,
                            JournalEvent::Terminal {
                                disposition: TerminalDisposition::Succeeded
                                    | TerminalDisposition::Failed,
                                ..
                            }
                        )
                    })
                {
                    return Err(HostControlError::partial_state());
                }
            }
        } else {
            if let Some(prior) = prior.filter(|record| record.event == event) {
                return Ok(prior.clone());
            }
            if !matches!(
                (&event, prior.map(|record| &record.event)),
                (
                    JournalEvent::ProviderObserved { .. },
                    Some(JournalEvent::Intent { .. })
                ) | (
                    JournalEvent::Terminal { .. },
                    Some(JournalEvent::Intent { .. } | JournalEvent::ProviderObserved { .. })
                )
            ) {
                return Err(HostControlError::partial_state());
            }
        }
        self.store.append_record(event)
    }

    pub fn defer_runtime_delete(
        &mut self,
        operation: &Id,
        now_ms: u64,
    ) -> Result<(), HostControlError> {
        let mut next = self.state.clone();
        let pending = next
            .pending
            .as_mut()
            .filter(|pending| &pending.operation_id == operation)
            .ok_or_else(HostControlError::partial_state)?;
        let delete = pending
            .runtime_delete
            .as_mut()
            .filter(|delete| !delete.completed)
            .ok_or_else(HostControlError::partial_state)?;
        if now_ms >= delete.deadline_ms {
            // Close this bounded attempt with an immutable uncertain receipt.
            // Keep the registered resource ledger and occupied quota, allowing
            // a newly confirmed request to inspect and remove what remains.
            let receipt = RuntimeControllerReceipt::failed(
                &pending.request,
                RuntimeControllerError::new(RuntimeControllerErrorCode::Uncertain, true),
            );
            return self
                .finalize(
                    receipt,
                    None,
                    ProviderDisposition::Partial,
                    TerminalDisposition::Partial,
                )
                .map(|_| ());
        }
        delete.deferred = true;
        self.store.save(&next)?;
        self.state = next;
        Ok(())
    }

    /// Persist the observed complete removal before changing logical ownership.
    pub fn complete_runtime_delete(
        &mut self,
        job: &RuntimeDeleteExecution,
        provider_receipt: &Digest,
    ) -> Result<RuntimeControllerReceipt, HostControlError> {
        let current = self.runtime_delete_snapshot()?;
        if current.operation_id != job.operation_id
            || current.request != job.request
            || current.profile != job.profile
            || current.environment != job.environment
            || current.resource_set_fingerprint != job.resource_set_fingerprint
            || current.preview != job.preview
            || current.deadline_ms != job.deadline_ms
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let effect = format!("{}-remove", job.operation_id);
        let mut events = current
            .journal
            .iter()
            .rev()
            .filter(|record| super::launch::event_operation(&record.event).as_str() == effect);
        if !matches!(
            events.next().map(|record| &record.event),
            Some(JournalEvent::Terminal {
                disposition: TerminalDisposition::Succeeded,
                ..
            })
        ) || !matches!(events.next().map(|record| &record.event), Some(JournalEvent::ProviderObserved { disposition: ProviderDisposition::Succeeded, receipt_digest: Some(digest), .. }) if digest == provider_receipt)
        {
            return Err(HostControlError::partial_state());
        }
        let mut next = self.state.clone();
        let delete = next
            .pending
            .as_mut()
            .and_then(|pending| pending.runtime_delete.as_mut())
            .ok_or_else(HostControlError::partial_state)?;
        delete.completed = true;
        delete.deferred = false;
        self.store.save(&next)?;
        self.state = next;
        #[cfg(test)]
        self.trip_fault(RuntimeControllerFaultPoint::DeleteCompletionSavedBeforeJournal)?;
        self.finish_saved_runtime_delete()?
            .ok_or_else(HostControlError::partial_state)
    }

    fn finish_saved_runtime_delete(
        &mut self,
    ) -> Result<Option<RuntimeControllerReceipt>, HostControlError> {
        let Some(pending) = self.state.pending.as_ref().filter(|pending| {
            pending
                .runtime_delete
                .as_ref()
                .is_some_and(|delete| delete.completed)
        }) else {
            return Ok(None);
        };
        let mut receipt = delete_pending_receipt(pending)?;
        let retained = if let Some(preview) = pending
            .runtime_delete
            .as_ref()
            .and_then(|delete| delete.preview.as_ref())
        {
            use crate::operations::DurabilityScope;
            let mut environment = self.state.environments[&pending.request.environment_id].clone();
            environment.running = false;
            // A scoped removal keeps logical ownership, including when all
            // selected storage is gone. Only full removal unregisters it.
            environment.restart_supported = false;
            for candidate in preview.selected_candidates() {
                for scope in std::iter::once(candidate.durability.scope)
                    .chain(candidate.contained_scopes.iter().copied())
                {
                    match scope {
                        DurabilityScope::Workspace => environment.retained_workspace = false,
                        DurabilityScope::CodexSession => environment.retained_codex_home = false,
                        _ => {}
                    }
                }
            }
            receipt.outcome = RuntimeControllerOutcome::Observed;
            receipt.app_server_process_generation = Some(environment.app_server_process_generation);
            receipt.ownership_fingerprint = Some(environment.ownership_fingerprint()?);
            receipt.running = Some(false);
            receipt.retained_workspace = Some(environment.retained_workspace);
            receipt.retained_codex_home = Some(environment.retained_codex_home);
            Some(environment)
        } else {
            receipt.outcome = RuntimeControllerOutcome::Deleted;
            receipt.running = Some(false);
            receipt.retained_workspace = Some(false);
            receipt.retained_codex_home = Some(false);
            None
        };
        self.finalize(
            receipt,
            retained,
            ProviderDisposition::Succeeded,
            TerminalDisposition::Succeeded,
        )
        .map(Some)
    }

    /// Allows the backend owner to finish a metadata-only removal after a crash.
    pub fn completed_runtime_deletion(
        &self,
        environment: &Id,
    ) -> Option<(&RuntimeControllerReceipt, &Digest)> {
        self.state.receipts.values().find_map(|stored| {
            (&stored.receipt.environment_id == environment
                && stored.receipt.outcome == RuntimeControllerOutcome::Deleted)
                .then_some(())?;
            stored
                .runtime_delete_fingerprint
                .as_ref()
                .map(|fingerprint| (&stored.receipt, fingerprint))
        })
    }

    /// Claim only the original deletion on the matching v3 native wait.
    pub fn claim_delete(
        &mut self,
        runtime: &Id,
        host: &Id,
        generation: u64,
    ) -> Result<Option<DeleteClaim>, HostControlError> {
        let Some(pending) = self
            .state
            .pending
            .as_ref()
            .filter(|pending| pending.delete.is_some())
        else {
            return Ok(None);
        };
        let delete = pending.delete.as_ref().expect("matched Delete intent");
        if &delete.claim.runtime_id != runtime
            || &delete.claim.host_id != host
            || delete.claim.host_generation != generation
            || !self.fresh_wait_matches(host, generation)
            || self
                .fresh_wait
                .as_ref()
                .is_none_or(|(_, _, _, delete)| !delete)
        {
            return Err(HostControlError::invalid(
                "Delete claim crosses its original host",
            ));
        }
        if !delete.claimed
            && self
                .delete_host_for(
                    delete
                        .claim
                        .request
                        .project_id
                        .as_ref()
                        .expect("validated Delete project"),
                )
                .is_none()
        {
            return Ok(None);
        }
        if self.finish_saved_delete()?.is_some() {
            return Ok(None);
        }
        let mut next = self.state.clone();
        let delete = next
            .pending
            .as_mut()
            .and_then(|pending| pending.delete.as_mut())
            .expect("unfinished Delete intent");
        delete.claimed = true;
        let claim = delete.claim.clone();
        self.store.save(&next)?;
        self.state = next;
        Ok(Some(claim))
    }

    pub fn pending_delete_claim(&self, fence: &DeleteClaimFence) -> Option<&DeleteClaim> {
        self.state
            .pending
            .as_ref()
            .and_then(|pending| pending.delete.as_ref())
            .filter(|delete| delete.claimed && delete.claim.fence() == *fence)
            .map(|delete| &delete.claim)
    }

    pub fn claimed_delete_for_environment(&self, environment: &Id) -> Option<&DeleteClaim> {
        self.state
            .pending
            .as_ref()
            .and_then(|pending| pending.delete.as_ref())
            .filter(|delete| delete.claimed && delete.claim.request.environment_id == *environment)
            .map(|delete| &delete.claim)
    }

    /// An authenticated native completion cannot replace its frozen claim.
    pub fn complete_delete(
        &mut self,
        fence: &DeleteClaimFence,
        result: DeleteHostResult,
    ) -> Result<RuntimeControllerReceipt, HostControlError> {
        fence.validate()?;
        if let Some(stored) = self
            .state
            .receipts
            .values()
            .find(|stored| stored.delete_fence.as_ref() == Some(fence))
        {
            let matches = match result {
                DeleteHostResult::Deleted => {
                    stored.receipt.outcome == RuntimeControllerOutcome::Deleted
                }
                DeleteHostResult::NoEffect { error_code } => {
                    stored.receipt.outcome == RuntimeControllerOutcome::Failed
                        && stored.receipt.error_code == Some(error_code)
                }
                DeleteHostResult::Uncertain => false,
            };
            return if matches {
                Ok(stored.receipt.clone())
            } else {
                Err(HostControlError::invalid(
                    "Delete completion conflicts with its terminal receipt",
                ))
            };
        }
        let pending =
            self.state.pending.as_ref().ok_or_else(|| {
                HostControlError::invalid("Delete completion has no pending claim")
            })?;
        let delete = pending
            .delete
            .as_ref()
            .filter(|delete| delete.claimed && delete.claim.fence() == *fence)
            .ok_or_else(|| {
                HostControlError::invalid("Delete completion crosses its original claim")
            })?;
        if delete
            .completion
            .is_some_and(|saved| saved != DeleteHostResult::Uncertain && saved != result)
            || matches!(result, DeleteHostResult::Deleted)
                && (!delete.registration_removed
                    || self
                        .state
                        .environments
                        .contains_key(&delete.claim.request.environment_id)
                    || self.state.profiles.contains_key(&delete.claim.profile_id))
            || matches!(result, DeleteHostResult::NoEffect { error_code } if error_code == RuntimeControllerErrorCode::Uncertain
                || delete.registration_removed || delete.completion == Some(DeleteHostResult::Uncertain))
        {
            return Err(HostControlError::invalid(
                "Delete completion lacks its exact cleanup proof",
            ));
        }
        let mut next = self.state.clone();
        next.pending
            .as_mut()
            .and_then(|pending| pending.delete.as_mut())
            .expect("validated Delete claim")
            .completion = Some(result);
        self.store.save(&next)?;
        self.state = next;
        #[cfg(test)]
        self.trip_fault(RuntimeControllerFaultPoint::DeleteCompletionSavedBeforeJournal)?;
        if let Some(receipt) = self.finish_saved_delete()? {
            return Ok(receipt);
        }
        delete_pending_receipt(
            self.state
                .pending
                .as_ref()
                .expect("uncertain Delete remains pending"),
        )
    }

    fn finish_saved_delete(
        &mut self,
    ) -> Result<Option<RuntimeControllerReceipt>, HostControlError> {
        let Some(pending) = self.state.pending.as_ref() else {
            return Ok(None);
        };
        let Some(delete) = pending.delete.as_ref() else {
            return Ok(None);
        };
        let Some(result) = delete.completion else {
            return Ok(None);
        };
        let (receipt, provider, terminal) = match result {
            DeleteHostResult::Deleted => {
                let mut receipt = delete_pending_receipt(pending)?;
                receipt.outcome = RuntimeControllerOutcome::Deleted;
                receipt.running = Some(false);
                receipt.retained_workspace = Some(false);
                receipt.retained_codex_home = Some(false);
                (
                    receipt,
                    ProviderDisposition::Succeeded,
                    TerminalDisposition::Succeeded,
                )
            }
            DeleteHostResult::NoEffect { error_code } => (
                RuntimeControllerReceipt::failed(
                    &pending.request,
                    RuntimeControllerError::new(error_code, false),
                ),
                ProviderDisposition::Failed,
                TerminalDisposition::Failed,
            ),
            DeleteHostResult::Uncertain => return Ok(None),
        };
        self.finalize(receipt, None, provider, terminal).map(Some)
    }

    fn admit_fresh(
        &self,
        request: &CreateFreshRequest,
        reserved: bool,
    ) -> Result<RuntimeControllerQuota, RuntimeControllerErrorCode> {
        let host = self
            .state
            .fresh_host
            .as_ref()
            .filter(|host| {
                !self.state.fresh_revoked
                    && host.host_id == request.host_id
                    && host.host_generation == request.host_generation
                    && self.fresh_wait_matches(&host.host_id, host.host_generation)
            })
            .ok_or(RuntimeControllerErrorCode::Registration)?;
        let template = host
            .templates
            .iter()
            .find(|template| {
                template.project_id == request.project_id
                    && template.template_id == request.template_id
                    && template.template_revision == request.template_revision
            })
            .ok_or(RuntimeControllerErrorCode::Registration)?;
        if self.state.pending.is_some() || (!reserved && self.state.fresh_pending.is_some()) {
            return Err(RuntimeControllerErrorCode::Conflict);
        }
        let runtime_reserved = self.state.reserved_runtime_environments(None);
        let project_reserved = self
            .state
            .reserved_runtime_environments(Some(&request.project_id));
        if !reserved
            && (self.state.environments.len() + runtime_reserved
                >= self.state.installation_quota.max_environments as usize
                || self
                    .state
                    .environments
                    .values()
                    .filter(|env| env.running)
                    .count()
                    + self.state.reserved_runtime_running(None)
                    >= self.state.installation_quota.max_running_environments as usize
                || self
                    .state
                    .environments
                    .values()
                    .filter(|env| env.project_id == request.project_id)
                    .count()
                    + project_reserved
                    >= template.project_quota.max_environments as usize
                || self
                    .state
                    .environments
                    .values()
                    .filter(|env| env.project_id == request.project_id && env.running)
                    .count()
                    + self
                        .state
                        .reserved_runtime_running(Some(&request.project_id))
                    >= template.project_quota.max_running_environments as usize)
        {
            return Err(RuntimeControllerErrorCode::Quota);
        }
        Ok(template.project_quota)
    }

    pub fn handle_remote<B: RuntimeBackend>(
        &mut self,
        request: RuntimeControllerRemoteRequest,
        backend: &mut B,
    ) -> Result<RuntimeControllerRemoteReceipt, HostControlError> {
        request.validate()?;
        if matches!(
            request,
            RuntimeControllerRemoteRequest::CreateRuntime(_)
                | RuntimeControllerRemoteRequest::RuntimeOperation(_)
        ) {
            return Err(HostControlError::invalid(
                "runtime launch requires owner dispatch with an explicit clock",
            ));
        }
        if let RuntimeControllerRemoteRequest::Retained(request) = request {
            return self
                .handle(request, backend)
                .map(RuntimeControllerRemoteReceipt::Retained);
        }
        if request.runtime_id() != &self.state.runtime_id {
            return Err(HostControlError::invalid(
                "Fresh request targets another runtime",
            ));
        }
        let digest = request.digest()?;
        if let Some(stored) = self.state.fresh_receipts.get(request.idempotency_key()) {
            return if stored.request_digest == digest {
                Ok(stored.receipt.clone())
            } else {
                self.fresh_rejection(&request, RuntimeControllerErrorCode::Conflict)
            };
        }
        if self.state.receipts.contains_key(request.idempotency_key())
            || super::launch::key_used(&self.state, request.idempotency_key())
        {
            return self.fresh_rejection(&request, RuntimeControllerErrorCode::Conflict);
        }
        if !self
            .state
            .has_capacity_for_receipt(request.idempotency_key())
        {
            return self.fresh_rejection(&request, RuntimeControllerErrorCode::Quota);
        }
        if let RuntimeControllerRemoteRequest::CancelFresh(cancel) = &request {
            return self.cancel_fresh(cancel, digest);
        }
        if self.state.pending.is_some() {
            let create = match &request {
                RuntimeControllerRemoteRequest::CreateFresh(create) => create,
                RuntimeControllerRemoteRequest::RetryFresh(retry) => {
                    &self
                        .state
                        .fresh_creations
                        .get(&retry.creation_idempotency_key)
                        .ok_or_else(|| {
                            HostControlError::invalid("Fresh retry creation is unknown")
                        })?
                        .request
                }
                _ => unreachable!(),
            };
            if self.admit_fresh(create, false) == Err(RuntimeControllerErrorCode::Registration) {
                let receipt =
                    self.fresh_rejection(&request, RuntimeControllerErrorCode::Registration)?;
                return self.store_fresh_reply(self.state.clone(), digest, receipt);
            }
            let _ = self.reconcile_pending(backend)?;
        }
        let mut next = self.state.clone();
        let admission = match &request {
            RuntimeControllerRemoteRequest::CreateFresh(create) => self
                .admit_fresh(create, false)
                .map(|quota| (create.clone(), quota, None)),
            RuntimeControllerRemoteRequest::RetryFresh(retry) => {
                let creation = self
                    .state
                    .fresh_creations
                    .get(&retry.creation_idempotency_key)
                    .ok_or_else(|| HostControlError::invalid("Fresh retry creation is unknown"))?;
                let previous =
                    self.fresh_attempt_receipt(&creation.claim.attempt_idempotency_key)?;
                if previous.outcome == FreshOutcome::Created {
                    let mut receipt = previous.clone();
                    receipt.contract_version = retry.contract_version.clone();
                    receipt.operation = FreshReceiptOperation::Retry;
                    receipt.idempotency_key = retry.idempotency_key.clone();
                    return self.store_fresh_reply(
                        next,
                        digest,
                        RuntimeControllerRemoteReceipt::Fresh(receipt),
                    );
                }
                if creation.cancelled
                    || creation.claim.attempt >= 3
                    || !matches!(
                        previous.outcome,
                        FreshOutcome::Failed | FreshOutcome::Uncertain
                    )
                {
                    Err(RuntimeControllerErrorCode::Conflict)
                } else {
                    self.admit_fresh(
                        &creation.request,
                        previous.outcome == FreshOutcome::Uncertain,
                    )
                    .map(|quota| (creation.request.clone(), quota, Some(creation.clone())))
                }
            }
            _ => unreachable!(),
        };
        let (create, quota, previous) = match admission {
            Ok(value) => value,
            Err(error) => {
                let receipt = self.fresh_rejection(&request, error)?;
                return self.store_fresh_reply(next, digest, receipt);
            }
        };
        self.store.ensure_append_capacity(6)?;
        let mut creation = if let Some(mut creation) = previous {
            creation.claim.attempt += 1;
            creation.claim.attempt_idempotency_key = request.idempotency_key().clone();
            creation
                .attempt_keys
                .push(request.idempotency_key().clone());
            creation.project_quota = quota;
            creation
        } else {
            let environment_instance_id = crate::environment::EnvironmentInstanceId::new(format!(
                "fresh-{}",
                &digest.as_str()[7..39]
            ))
            .map_err(|_| HostControlError::invalid("Fresh instance identity cannot be derived"))?;
            let environment_id = Id::new(
                crate::environment::derive_environment_id(
                    create.project_id.as_str(),
                    &environment_instance_id,
                )
                .map_err(|_| {
                    HostControlError::invalid("Fresh environment identity cannot be derived")
                })?,
            )?;
            FreshCreation {
                request: create.clone(),
                claim: FreshClaim {
                    operation_id: operation_id(&digest)?,
                    request_digest: digest.clone(),
                    runtime_id: create.runtime_id.clone(),
                    host_id: create.host_id.clone(),
                    host_generation: create.host_generation,
                    creation_idempotency_key: create.idempotency_key.clone(),
                    project_id: create.project_id.clone(),
                    template_id: create.template_id.clone(),
                    template_revision: create.template_revision.clone(),
                    environment_instance_id,
                    environment_id,
                    cancellation_requested: false,
                    attempt: 1,
                    attempt_idempotency_key: create.idempotency_key.clone(),
                    source_ref: create.source_ref.clone(),
                },
                project_quota: quota,
                claimed_attempts: Default::default(),
                attempt_keys: vec![create.idempotency_key.clone()],
                cancelled: false,
            }
        };
        // A retry of uncertain work is reconciliation of the same resources.
        if creation.claim.attempt > 1 && self.state.fresh_pending.is_some() {
            creation.claimed_attempts.insert(creation.claim.attempt);
        }
        let receipt = fresh_snapshot(&creation.claim, request.contract_version());
        next.fresh_pending = Some(create.idempotency_key.clone());
        next.fresh_creations
            .insert(create.idempotency_key, creation);
        self.store_fresh_reply(next, digest, RuntimeControllerRemoteReceipt::Fresh(receipt))
    }

    fn fresh_rejection(
        &self,
        request: &RuntimeControllerRemoteRequest,
        code: RuntimeControllerErrorCode,
    ) -> Result<RuntimeControllerRemoteReceipt, HostControlError> {
        if let RuntimeControllerRemoteRequest::CancelFresh(request) = request {
            return Ok(RuntimeControllerRemoteReceipt::FreshCancel(
                FreshCancelReceipt {
                    contract_version: request.contract_version.clone(),
                    operation: CancelFreshOperation::CancelFreshEnvironment,
                    idempotency_key: request.idempotency_key.clone(),
                    creation_idempotency_key: request.creation_idempotency_key.clone(),
                    runtime_id: request.runtime_id.clone(),
                    outcome: FreshCancelOutcome::Failed,
                    operation_id: None,
                    error_code: Some(code),
                    retryable: Some(code == RuntimeControllerErrorCode::Quota),
                },
            ));
        }
        let (project, creation, operation) = match request {
            RuntimeControllerRemoteRequest::CreateFresh(v) => (
                v.project_id.clone(),
                v.idempotency_key.clone(),
                FreshReceiptOperation::Create,
            ),
            RuntimeControllerRemoteRequest::RetryFresh(v) => (
                self.state
                    .fresh_creations
                    .get(&v.creation_idempotency_key)
                    .ok_or_else(|| HostControlError::invalid("Fresh retry creation is unknown"))?
                    .claim
                    .project_id
                    .clone(),
                v.creation_idempotency_key.clone(),
                FreshReceiptOperation::Retry,
            ),
            _ => unreachable!(),
        };
        Ok(RuntimeControllerRemoteReceipt::Fresh(FreshReceipt {
            contract_version: request.contract_version().to_owned(),
            operation,
            idempotency_key: request.idempotency_key().clone(),
            runtime_id: request.runtime_id().clone(),
            project_id: project,
            outcome: FreshOutcome::Failed,
            creation_idempotency_key: creation,
            operation_id: None,
            environment_id: None,
            profile_id: None,
            profile_generation: None,
            environment_generation: None,
            app_server_process_generation: None,
            ownership_fingerprint: None,
            cancellation_requested: None,
            error_code: Some(code),
            retryable: Some(code == RuntimeControllerErrorCode::Quota),
            attempt: None,
        }))
    }

    fn save_fresh_state(
        &mut self,
        mut next: DurableControllerState,
    ) -> Result<(), HostControlError> {
        next.contract_version = RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned();
        self.store.save(&next)?;
        self.state = next;
        #[cfg(test)]
        self.trip_fault(RuntimeControllerFaultPoint::FreshStateSavedBeforeJournal)?;
        self.store.reconcile_journal(&self.state)
    }

    fn store_fresh_reply(
        &mut self,
        mut next: DurableControllerState,
        digest: Digest,
        receipt: RuntimeControllerRemoteReceipt,
    ) -> Result<RuntimeControllerRemoteReceipt, HostControlError> {
        receipt.validate()?;
        next.fresh_receipts.insert(
            receipt.idempotency_key().clone(),
            StoredFreshReceipt {
                request_digest: digest,
                receipt: receipt.clone(),
            },
        );
        self.save_fresh_state(next)?;
        Ok(receipt)
    }

    fn fresh_attempt_receipt(&self, key: &Id) -> Result<&FreshReceipt, HostControlError> {
        match self
            .state
            .fresh_receipts
            .get(key)
            .map(|stored| &stored.receipt)
        {
            Some(RuntimeControllerRemoteReceipt::Fresh(receipt)) => Ok(receipt),
            _ => Err(HostControlError::invalid(
                "Fresh attempt receipt is missing",
            )),
        }
    }

    pub fn claim_fresh_launch(
        &mut self,
        runtime: &Id,
        host: &Id,
        generation: u64,
    ) -> Result<Option<FreshClaim>, HostControlError> {
        let Some(key) = &self.state.fresh_pending else {
            self.match_fresh_host(runtime, host, generation)?;
            return Ok(None);
        };
        let creation = self
            .state
            .fresh_creations
            .get(key)
            .ok_or_else(|| HostControlError::invalid("Fresh pending creation is missing"))?;
        let claim = &creation.claim;
        if &claim.runtime_id != runtime
            || &claim.host_id != host
            || claim.host_generation != generation
        {
            return Err(HostControlError::invalid(
                "Fresh claim targets another worker",
            ));
        }
        if self
            .fresh_attempt_receipt(&claim.attempt_idempotency_key)?
            .outcome
            == FreshOutcome::Uncertain
        {
            return Ok(None);
        }
        if !creation.claimed_attempts.contains(&claim.attempt) {
            self.match_fresh_host(runtime, host, generation)?;
            if self.state.fresh_revoked {
                return Ok(None);
            }
        }
        let claim = claim.clone();
        let mut next = self.state.clone();
        next.fresh_creations
            .get_mut(key)
            .expect("validated creation")
            .claimed_attempts
            .insert(claim.attempt);
        self.save_fresh_state(next)?;
        Ok(Some(claim))
    }

    pub fn fresh_claim_for_completion(
        &self,
        fence: &FreshClaimFence,
    ) -> Result<FreshClaim, HostControlError> {
        let creation = self
            .state
            .fresh_creations
            .values()
            .find(|creation| creation.claim.operation_id == fence.operation_id)
            .ok_or_else(|| HostControlError::invalid("Fresh completion operation is unknown"))?;
        let mut claim = creation.claim.clone();
        claim.attempt = fence.attempt;
        if claim.fence() != *fence || !creation.claimed_attempts.contains(&fence.attempt) {
            return Err(HostControlError::invalid(
                "Fresh completion fence does not match",
            ));
        }
        claim.attempt_idempotency_key = creation
            .attempt_keys
            .get(usize::from(fence.attempt) - 1)
            .ok_or_else(|| HostControlError::invalid("Fresh completion attempt is unknown"))?
            .clone();
        Ok(claim)
    }

    pub fn prepare_fresh_completion(
        &self,
        fence: &FreshClaimFence,
    ) -> Result<Option<FreshReceipt>, HostControlError> {
        let claim = self.fresh_claim_for_completion(fence)?;
        let receipt = self.fresh_attempt_receipt(&claim.attempt_idempotency_key)?;
        let current = self
            .state
            .fresh_creations
            .get(&claim.creation_idempotency_key)
            .expect("validated creation");
        if current.claim.attempt != claim.attempt
            || !matches!(
                receipt.outcome,
                FreshOutcome::Pending | FreshOutcome::Uncertain
            )
        {
            return Ok(Some(receipt.clone()));
        }
        if self.state.fresh_pending.as_ref() != Some(&claim.creation_idempotency_key) {
            return Err(HostControlError::invalid(
                "Fresh completion has no reservation",
            ));
        }
        Ok(None)
    }

    pub fn validate_fresh_import(
        &self,
        fence: &FreshClaimFence,
        profile: &RegisteredEnvironmentProfile,
        environment: &RuntimeEnvironmentRecord,
    ) -> Result<Option<FreshReceipt>, HostControlError> {
        let claim = self.fresh_claim_for_completion(fence)?;
        profile.validate()?;
        environment.validate()?;
        if profile.runtime_id != claim.runtime_id
            || profile.project_id != claim.project_id
            || environment.environment_id != claim.environment_id
            || environment.runtime_id != claim.runtime_id
            || environment.project_id != claim.project_id
            || environment.profile_id != profile.profile_id
            || environment.profile_generation != profile.generation
            || !environment.running
            || profile.project_quota
                != self.state.fresh_creations[&claim.creation_idempotency_key].project_quota
        {
            return Err(HostControlError::invalid(
                "Fresh import crosses its reserved identity",
            ));
        }
        if let Some(receipt) = self.prepare_fresh_completion(fence)? {
            if receipt.outcome == FreshOutcome::Created
                && (receipt.profile_id.as_ref() != Some(&profile.profile_id)
                    || receipt.profile_generation != Some(profile.generation)
                    || receipt.environment_generation != Some(environment.environment_generation)
                    || receipt.app_server_process_generation
                        != Some(environment.app_server_process_generation)
                    || receipt.ownership_fingerprint.as_ref()
                        != Some(&environment.ownership_fingerprint()?))
            {
                return Err(HostControlError::invalid(
                    "Fresh repeated import changed its receipt",
                ));
            }
            return Ok(Some(receipt));
        }
        self.validate_registration(profile, environment)?;
        Ok(None)
    }

    pub fn finish_fresh_created(
        &mut self,
        fence: &FreshClaimFence,
        profile: RegisteredEnvironmentProfile,
        environment: RuntimeEnvironmentRecord,
    ) -> Result<FreshReceipt, HostControlError> {
        if let Some(receipt) = self.validate_fresh_import(fence, &profile, &environment)? {
            return Ok(receipt);
        }
        let claim = self.fresh_claim_for_completion(fence)?;
        let mut receipt = fresh_snapshot(
            &claim,
            &self
                .fresh_attempt_receipt(&claim.attempt_idempotency_key)?
                .contract_version,
        );
        receipt.outcome = FreshOutcome::Created;
        receipt.profile_id = Some(profile.profile_id.clone());
        receipt.profile_generation = Some(profile.generation);
        receipt.environment_generation = Some(environment.environment_generation);
        receipt.app_server_process_generation = Some(environment.app_server_process_generation);
        receipt.ownership_fingerprint = Some(environment.ownership_fingerprint()?);
        let mut next = self.state.clone();
        next.profiles.insert(profile.profile_id.clone(), profile);
        next.environments
            .insert(environment.environment_id.clone(), environment);
        self.settle_fresh(next, receipt)
    }

    pub fn finish_fresh_no_effect(
        &mut self,
        fence: &FreshClaimFence,
        code: RuntimeControllerErrorCode,
    ) -> Result<FreshReceipt, HostControlError> {
        if code == RuntimeControllerErrorCode::Uncertain {
            return Err(HostControlError::invalid(
                "Fresh no-effect cannot assert uncertainty",
            ));
        }
        if let Some(receipt) = self.prepare_fresh_completion(fence)? {
            return Ok(receipt);
        }
        let claim = self.fresh_claim_for_completion(fence)?;
        let mut receipt = fresh_snapshot(
            &claim,
            &self
                .fresh_attempt_receipt(&claim.attempt_idempotency_key)?
                .contract_version,
        );
        receipt.outcome = if claim.cancellation_requested {
            FreshOutcome::Cancelled
        } else {
            FreshOutcome::Failed
        };
        if receipt.outcome == FreshOutcome::Failed {
            receipt.error_code = Some(code);
            receipt.retryable = Some(claim.attempt < 3);
        }
        self.settle_fresh(self.state.clone(), receipt)
    }

    pub fn finish_fresh_uncertain(
        &mut self,
        fence: &FreshClaimFence,
    ) -> Result<FreshReceipt, HostControlError> {
        if let Some(receipt) = self.prepare_fresh_completion(fence)? {
            return Ok(receipt);
        }
        let claim = self.fresh_claim_for_completion(fence)?;
        let mut receipt = fresh_snapshot(
            &claim,
            &self
                .fresh_attempt_receipt(&claim.attempt_idempotency_key)?
                .contract_version,
        );
        receipt.outcome = FreshOutcome::Uncertain;
        receipt.error_code = Some(RuntimeControllerErrorCode::Uncertain);
        receipt.retryable = Some(claim.attempt < 3);
        let digest = self.state.fresh_receipts[&claim.attempt_idempotency_key]
            .request_digest
            .clone();
        self.store_fresh_reply(
            self.state.clone(),
            digest,
            RuntimeControllerRemoteReceipt::Fresh(receipt.clone()),
        )?;
        Ok(receipt)
    }

    fn settle_fresh(
        &mut self,
        mut next: DurableControllerState,
        receipt: FreshReceipt,
    ) -> Result<FreshReceipt, HostControlError> {
        let stored = self
            .state
            .fresh_receipts
            .get(&receipt.idempotency_key)
            .ok_or_else(|| HostControlError::invalid("Fresh settlement attempt is missing"))?;
        let digest = stored.request_digest.clone();
        let reply = RuntimeControllerRemoteReceipt::Fresh(receipt.clone());
        next.fresh_pending = None;
        if receipt.outcome == FreshOutcome::Cancelled {
            next.fresh_creations
                .get_mut(&receipt.creation_idempotency_key)
                .expect("validated creation")
                .cancelled = true;
        }
        self.store_fresh_reply(next, digest, reply)?;
        Ok(receipt)
    }

    fn cancel_fresh(
        &mut self,
        request: &CancelFreshRequest,
        digest: Digest,
    ) -> Result<RuntimeControllerRemoteReceipt, HostControlError> {
        let Some(creation) = self
            .state
            .fresh_creations
            .get(&request.creation_idempotency_key)
        else {
            let receipt = self.fresh_rejection(
                &RuntimeControllerRemoteRequest::CancelFresh(request.clone()),
                RuntimeControllerErrorCode::Registration,
            )?;
            return self.store_fresh_reply(self.state.clone(), digest, receipt);
        };
        let claim = creation.claim.clone();
        let mut next = self.state.clone();
        let current = self
            .fresh_attempt_receipt(&claim.attempt_idempotency_key)?
            .clone();
        let outcome = if matches!(
            current.outcome,
            FreshOutcome::Created | FreshOutcome::Failed | FreshOutcome::Cancelled
        ) {
            next.fresh_creations
                .get_mut(&request.creation_idempotency_key)
                .expect("validated creation")
                .cancelled = true;
            FreshCancelOutcome::AlreadyTerminal
        } else if creation.claimed_attempts.contains(&claim.attempt) {
            next.fresh_creations
                .get_mut(&request.creation_idempotency_key)
                .expect("validated creation")
                .claim
                .cancellation_requested = true;
            let mut updated = current;
            updated.cancellation_requested = Some(true);
            next.fresh_receipts
                .get_mut(&claim.attempt_idempotency_key)
                .expect("validated attempt")
                .receipt = RuntimeControllerRemoteReceipt::Fresh(updated);
            FreshCancelOutcome::ReconciliationRequired
        } else {
            let mut cancelled = fresh_snapshot(&claim, &current.contract_version);
            cancelled.outcome = FreshOutcome::Cancelled;
            cancelled.cancellation_requested = Some(true);
            next.fresh_creations
                .get_mut(&request.creation_idempotency_key)
                .expect("validated creation")
                .claim
                .cancellation_requested = true;
            self.settle_fresh(next, cancelled)?;
            next = self.state.clone();
            FreshCancelOutcome::Cancelled
        };
        self.store_fresh_reply(
            next,
            digest,
            RuntimeControllerRemoteReceipt::FreshCancel(FreshCancelReceipt {
                contract_version: request.contract_version.clone(),
                operation: CancelFreshOperation::CancelFreshEnvironment,
                idempotency_key: request.idempotency_key.clone(),
                creation_idempotency_key: request.creation_idempotency_key.clone(),
                runtime_id: request.runtime_id.clone(),
                outcome,
                operation_id: Some(claim.operation_id),
                error_code: None,
                retryable: None,
            }),
        )
    }

    /// Returns the exact bounded lifecycle authority currently registered in
    /// durable Controller state. Every entry is re-bound to its profile before
    /// publication so corrupted or crossed state fails closed.
    pub fn capability_snapshot(
        &self,
    ) -> Result<RuntimeControllerCapabilitySnapshot, HostControlError> {
        self.state.validate()?;
        let mut environments = Vec::with_capacity(self.state.environments.len());
        for environment in self.state.environments.values() {
            let profile = self
                .state
                .profiles
                .get(&environment.profile_id)
                .ok_or_else(|| {
                    HostControlError::invalid(
                        "runtime-controller capability has no registered profile",
                    )
                })?;
            if profile.runtime_id != environment.runtime_id
                || profile.project_id != environment.project_id
                || profile.profile_id != environment.profile_id
                || profile.generation != environment.profile_generation
            {
                return Err(HostControlError::invalid(
                    "runtime-controller capability crosses its registered profile",
                ));
            }
            environments.push(RuntimeControllerEnvironmentCapability {
                runtime_id: environment.runtime_id.clone(),
                project_id: environment.project_id.clone(),
                environment_id: environment.environment_id.clone(),
                profile_id: environment.profile_id.clone(),
                profile_generation: environment.profile_generation,
                environment_generation: environment.environment_generation,
                app_server_process_generation: environment.app_server_process_generation,
                running: environment.running,
                restart_supported: environment.restart_supported,
                delete_supported: runtime_owns_environment(
                    &self.state,
                    &environment.environment_id,
                ) || self.delete_host_for(&environment.project_id).is_some(),
            });
        }
        let snapshot = RuntimeControllerCapabilitySnapshot {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            runtime_id: self.state.runtime_id.clone(),
            installation_quota: self.state.installation_quota,
            environments,
            projects: self.project_capabilities(),
            fresh_host: self
                .state
                .fresh_host
                .as_ref()
                .filter(|_| !self.state.fresh_revoked)
                .map(|host| FreshHostCapability {
                    host_id: host.host_id.clone(),
                    host_generation: host.host_generation,
                    available: self.fresh_wait_matches(&host.host_id, host.host_generation),
                    templates: host.templates.clone(),
                }),
        };
        snapshot.validate()?;
        Ok(snapshot)
    }

    /// Used to fence native-worker capabilities without hiding Controller-owned
    /// lifecycle operations when no native worker is connected.
    pub fn runtime_owns_environment(&self, environment: &Id) -> bool {
        runtime_owns_environment(&self.state, environment)
    }

    pub fn handle<B: RuntimeBackend>(
        &mut self,
        request: RuntimeControllerRequest,
        backend: &mut B,
    ) -> Result<RuntimeControllerReceipt, HostControlError> {
        if let Some(receipt) = self.admit_request(request, backend, true, None)? {
            return Ok(receipt);
        }
        self.execute_pending_retained(backend)
    }

    /// Inline placement of already-admitted work, sharing completion and
    /// uncertain-effect reconciliation with the ordinary synchronous caller.
    pub fn execute_pending_retained<B: RuntimeBackend>(
        &mut self,
        backend: &mut B,
    ) -> Result<RuntimeControllerReceipt, HostControlError> {
        let job = self
            .pending_retained_execution()?
            .ok_or_else(HostControlError::partial_state)?;
        let result = match job.request.operation {
            RuntimeControllerOperation::StopEnvironment => {
                backend.stop_retained(&job.profile, &job.environment, &job.request)
            }
            RuntimeControllerOperation::RestartEnvironment => {
                backend.restart(&job.profile, &job.environment, &job.request)
            }
            _ => unreachable!("only retained operations have inline effects"),
        };
        if result
            .as_ref()
            .is_err_and(|failure| failure.may_have_mutated)
            && let Some(receipt) = self.reconcile_pending(backend)?
        {
            return Ok(receipt);
        }
        self.complete_retained_execution(&job, result)
    }

    /// Admit the same retained request without executing or reconciling provider
    /// calls. None means its durable intent awaits the existing lifecycle worker.
    pub fn admit_retained_execution<B: RuntimeBackend>(
        &mut self,
        request: RuntimeControllerRequest,
        backend: &mut B,
    ) -> Result<Option<RuntimeControllerReceipt>, HostControlError> {
        if !matches!(
            request.operation,
            RuntimeControllerOperation::StopEnvironment
                | RuntimeControllerOperation::RestartEnvironment
        ) {
            return Err(HostControlError::invalid(
                "only retained stop/restart can be deferred",
            ));
        }
        self.admit_request(request, backend, false, None)
    }

    pub fn pending_retained_execution(
        &self,
    ) -> Result<Option<RuntimeRetainedExecution>, HostControlError> {
        self.store.ensure_writable()?;
        let Some(pending) = self.state.pending.as_ref().filter(|pending| {
            matches!(
                pending.request.operation,
                RuntimeControllerOperation::StopEnvironment
                    | RuntimeControllerOperation::RestartEnvironment
            )
        }) else {
            return Ok(None);
        };
        let environment = self
            .state
            .environments
            .get(&pending.request.environment_id)
            .ok_or_else(HostControlError::partial_state)?
            .clone();
        let profile = self
            .state
            .profiles
            .get(&environment.profile_id)
            .ok_or_else(HostControlError::partial_state)?
            .clone();
        Ok(Some(RuntimeRetainedExecution {
            request: pending.request.clone(),
            profile,
            environment,
        }))
    }

    /// Commit executor-observed facts using the same evaluation and journal as
    /// inline execution. An uncertain effect keeps its original pending intent.
    pub fn complete_retained_execution(
        &mut self,
        job: &RuntimeRetainedExecution,
        result: Result<RuntimeEnvironmentObservation, RuntimeBackendFailure>,
    ) -> Result<RuntimeControllerReceipt, HostControlError> {
        if self.pending_retained_execution()?.as_ref() != Some(job) {
            return Err(HostControlError::provider_contract_mismatch());
        }
        match result {
            Ok(observation) => match evaluate_mutation(
                &job.request,
                &job.profile,
                Some(&job.environment),
                observation,
            ) {
                Ok((receipt, environment)) => self.finalize(
                    receipt,
                    Some(environment),
                    ProviderDisposition::Succeeded,
                    TerminalDisposition::Succeeded,
                ),
                Err(error) => self.finalize(
                    RuntimeControllerReceipt::failed(&job.request, error),
                    None,
                    ProviderDisposition::ContractMismatch,
                    TerminalDisposition::Failed,
                ),
            },
            Err(failure) if failure.may_have_mutated => validated_failure(
                &job.request,
                RuntimeControllerError::new(RuntimeControllerErrorCode::Uncertain, true),
            ),
            Err(RuntimeBackendFailure { retryable, .. }) => self.finalize(
                RuntimeControllerReceipt::failed(
                    &job.request,
                    RuntimeControllerError::new(RuntimeControllerErrorCode::Runtime, retryable),
                ),
                None,
                ProviderDisposition::Failed,
                TerminalDisposition::Failed,
            ),
        }
    }

    fn admit_request<B: RuntimeBackend>(
        &mut self,
        request: RuntimeControllerRequest,
        backend: &mut B,
        reconcile: bool,
        preview: Option<crate::operations::DestructivePreview>,
    ) -> Result<Option<RuntimeControllerReceipt>, HostControlError> {
        if let Err(error) = request.validate() {
            return admission_failure(&request, error);
        }
        if request.runtime_id != self.state.runtime_id {
            return admission_failure(
                &request,
                RuntimeControllerError::new(RuntimeControllerErrorCode::Auth, false),
            );
        }
        if !request.is_mutation() {
            if self.state.pending.is_some() {
                let _ = self.reconcile_pending(backend)?;
            }
            return self.observe(&request, backend).map(Some);
        }

        let request_digest = removal_request_digest(&request, preview.as_ref())?;
        if let Some(stored) = self.state.receipts.get(&request.idempotency_key) {
            return if stored.request_digest == request_digest {
                Ok(Some(stored.receipt.clone()))
            } else {
                admission_failure(
                    &request,
                    RuntimeControllerError::new(RuntimeControllerErrorCode::Conflict, false),
                )
            };
        }

        if self.state.fresh_pending.is_some()
            || super::launch::key_used(&self.state, &request.idempotency_key)
            || self
                .state
                .fresh_receipts
                .contains_key(&request.idempotency_key)
        {
            return admission_failure(
                &request,
                RuntimeControllerError::new(RuntimeControllerErrorCode::Conflict, false),
            );
        }

        if self.state.pending.is_some() {
            if reconcile {
                let _ = self.reconcile_pending(backend)?;
            }
            if let Some(stored) = self.state.receipts.get(&request.idempotency_key) {
                return if stored.request_digest == request_digest {
                    Ok(Some(stored.receipt.clone()))
                } else {
                    admission_failure(
                        &request,
                        RuntimeControllerError::new(RuntimeControllerErrorCode::Conflict, false),
                    )
                };
            }
            if let Some(pending) = &self.state.pending {
                if !reconcile
                    && pending.request_digest == request_digest
                    && matches!(
                        request.operation,
                        RuntimeControllerOperation::StopEnvironment
                            | RuntimeControllerOperation::RestartEnvironment
                    )
                {
                    return Ok(None);
                }
                if pending.runtime_delete.is_some() && pending.request_digest == request_digest {
                    let receipt = delete_pending_receipt(pending)?;
                    if pending
                        .runtime_delete
                        .as_ref()
                        .is_some_and(|delete| delete.deferred)
                    {
                        // An explicit repeat retries the original frozen intent;
                        // report its uncertainty before the worker observes again.
                        let mut next = self.state.clone();
                        next.pending
                            .as_mut()
                            .expect("selected deletion")
                            .runtime_delete
                            .as_mut()
                            .expect("runtime deletion")
                            .deferred = false;
                        self.store.save(&next)?;
                        self.state = next;
                    }
                    return Ok(Some(receipt));
                }
                if pending.delete.is_some() && pending.request_digest == request_digest {
                    return delete_pending_receipt(pending).map(Some);
                }
                return admission_failure(
                    &request,
                    RuntimeControllerError::new(
                        if pending.request.idempotency_key == request.idempotency_key
                            && pending.request_digest != request_digest
                        {
                            RuntimeControllerErrorCode::Conflict
                        } else {
                            RuntimeControllerErrorCode::Uncertain
                        },
                        pending.request_digest == request_digest,
                    ),
                );
            }
        }

        if !self
            .state
            .has_capacity_for_receipt(&request.idempotency_key)
        {
            return admission_failure(
                &request,
                RuntimeControllerError::new(RuntimeControllerErrorCode::Quota, true),
            );
        }
        let (profile, recorded) = match self.admit_mutation(&request) {
            Ok(value) => value,
            Err(error) => return admission_failure(&request, error),
        };
        self.store.ensure_append_capacity(3)?;
        let operation_id = operation_id(&request_digest)?;
        let runtime_delete = if request.operation == RuntimeControllerOperation::DeleteEnvironment
            && runtime_owns_environment(&self.state, &request.environment_id)
        {
            let resource_set_fingerprint = match backend.registered_resource_set_fingerprint(
                &profile,
                recorded.as_ref().expect("admitted target"),
            ) {
                Ok(fingerprint) => fingerprint,
                Err(_) => {
                    return admission_failure(
                        &request,
                        RuntimeControllerError::new(RuntimeControllerErrorCode::Ownership, false),
                    );
                }
            };
            Some(RuntimeDeleteIntent {
                resource_set_fingerprint,
                preview,
                deadline_ms: u64::try_from(jiff::Timestamp::now().as_millisecond())
                    .ok()
                    .and_then(|now| now.checked_add(30 * 60 * 1000))
                    .ok_or_else(HostControlError::partial_state)?,
                deferred: false,
                completed: false,
            })
        } else {
            None
        };
        let delete = if request.operation == RuntimeControllerOperation::DeleteEnvironment
            && runtime_delete.is_none()
        {
            let host = self
                .delete_host_for(&profile.project_id)
                .expect("admitted Delete host");
            let fingerprint = match backend.registered_resource_set_fingerprint(
                &profile,
                recorded.as_ref().expect("admitted Delete target"),
            ) {
                Ok(value) => value,
                Err(_) => {
                    return admission_failure(
                        &request,
                        RuntimeControllerError::new(RuntimeControllerErrorCode::Ownership, false),
                    );
                }
            };
            Some(PendingDelete {
                claim: DeleteClaim {
                    operation_id: operation_id.clone(),
                    request_digest: request_digest.clone(),
                    runtime_id: request.runtime_id.clone(),
                    host_id: host.host_id.clone(),
                    host_generation: host.host_generation,
                    request: request.clone(),
                    profile_id: profile.profile_id.clone(),
                    resource_set_fingerprint: fingerprint,
                },
                claimed: false,
                registration_removed: false,
                completion: None,
            })
        } else {
            None
        };
        let pending = PendingMutation {
            operation_id: operation_id.clone(),
            request_digest: request_digest.clone(),
            request: request.clone(),
            delete,
            runtime_delete,
        };
        let mut intended = self.state.clone();
        intended.pending = Some(pending);
        self.store.save(&intended)?;
        self.state = intended;
        #[cfg(test)]
        self.trip_fault(RuntimeControllerFaultPoint::PendingSavedBeforeIntent)?;
        self.store.append(JournalEvent::Intent {
            operation_id,
            idempotency_key: request.idempotency_key.clone(),
            intent_digest: request_digest,
        })?;

        if request.operation == RuntimeControllerOperation::DeleteEnvironment {
            return delete_pending_receipt(
                self.state.pending.as_ref().expect("admitted Delete intent"),
            )
            .map(Some);
        }

        Ok(None)
    }

    /// Capture the authority and record for a read-only observation without
    /// invoking the backend. Lifecycle recovery runs before taking this snapshot.
    pub fn prepare_environment_observation(
        &self,
        request: &RuntimeControllerRequest,
    ) -> Result<RuntimeRetainedExecution, RuntimeControllerError> {
        request.validate()?;
        if request.operation != RuntimeControllerOperation::ObserveEnvironment {
            return Err(RuntimeControllerError::new(
                RuntimeControllerErrorCode::Forbidden,
                false,
            ));
        }
        if request.runtime_id != self.state.runtime_id {
            return Err(RuntimeControllerError::new(
                RuntimeControllerErrorCode::Auth,
                false,
            ));
        }
        let registration =
            || RuntimeControllerError::new(RuntimeControllerErrorCode::Registration, false);
        let environment = self
            .state
            .environments
            .get(&request.environment_id)
            .ok_or_else(registration)?;
        let profile = self
            .state
            .profiles
            .get(&environment.profile_id)
            .ok_or_else(registration)?;
        Ok(RuntimeRetainedExecution {
            request: request.clone(),
            profile: profile.clone(),
            environment: environment.clone(),
        })
    }

    fn observe<B: RuntimeBackend>(
        &mut self,
        request: &RuntimeControllerRequest,
        backend: &mut B,
    ) -> Result<RuntimeControllerReceipt, HostControlError> {
        let job = match self.prepare_environment_observation(request) {
            Ok(job) => job,
            Err(error) => return validated_failure(request, error),
        };
        let observation = match backend.observe(
            &job.profile,
            &request.environment_id,
            Some(&job.environment),
        ) {
            Ok(observation) => observation,
            Err(failure) => {
                return validated_failure(
                    request,
                    RuntimeControllerError::new(
                        if failure.may_have_mutated {
                            RuntimeControllerErrorCode::Uncertain
                        } else {
                            RuntimeControllerErrorCode::Runtime
                        },
                        failure.retryable,
                    ),
                );
            }
        };
        self.complete_environment_observation(request, &job.environment, observation)
    }

    /// Commit a read-only executor's observation only while its selected record
    /// still belongs to this request. Process observations may advance or decrease;
    /// an inspection must never overwrite a subsequent lifecycle result.
    pub fn complete_environment_observation(
        &mut self,
        request: &RuntimeControllerRequest,
        recorded: &RuntimeEnvironmentRecord,
        observation: RuntimeEnvironmentObservation,
    ) -> Result<RuntimeControllerReceipt, HostControlError> {
        request
            .validate()
            .map_err(|_| HostControlError::provider_contract_mismatch())?;
        if request.operation != RuntimeControllerOperation::ObserveEnvironment
            || request.runtime_id != self.state.runtime_id
            || request.environment_id != recorded.environment_id
            || self.state.environments.get(&request.environment_id) != Some(recorded)
            || request
                .project_id
                .as_ref()
                .is_some_and(|project| project != &recorded.project_id)
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        if matches!(request.contract_version.as_str(), "3.0.0" | "5.0.0")
            && observation == RuntimeEnvironmentObservation::Absent
        {
            let mut receipt = RuntimeControllerReceipt::failed(
                request,
                RuntimeControllerError::new(RuntimeControllerErrorCode::Ownership, false),
            );
            receipt.outcome = RuntimeControllerOutcome::Observed;
            receipt.running = Some(false);
            receipt.error_code = None;
            receipt.retryable = None;
            receipt.validate_for_request(request)?;
            return Ok(receipt);
        }
        let RuntimeEnvironmentObservation::Present {
            environment_generation,
            app_server_process_generation,
            running,
            retained_workspace,
            retained_codex_home,
            ownership,
        } = observation
        else {
            return validated_failure(
                request,
                RuntimeControllerError::new(RuntimeControllerErrorCode::Ownership, false),
            );
        };
        if environment_generation != recorded.environment_generation
            || require_exact_ownership(&recorded.ownership, ownership.as_ref()).is_err()
        {
            return validated_failure(
                request,
                RuntimeControllerError::new(RuntimeControllerErrorCode::Ownership, false),
            );
        }
        let mut observed = recorded.clone();
        observed.app_server_process_generation = app_server_process_generation;
        observed.running = running;
        observed.retained_workspace = retained_workspace;
        observed.retained_codex_home = retained_codex_home;
        if observed.validate().is_err() {
            return validated_failure(
                request,
                RuntimeControllerError::new(RuntimeControllerErrorCode::Runtime, false),
            );
        }
        let fingerprint = observed.ownership_fingerprint()?;
        let mut next = self.state.clone();
        next.environments
            .insert(observed.environment_id.clone(), observed.clone());
        self.store.save(&next)?;
        self.state = next;
        let receipt = RuntimeControllerReceipt {
            contract_version: request.contract_version.clone(),
            idempotency_key: request.idempotency_key.clone(),
            outcome: RuntimeControllerOutcome::Observed,
            runtime_id: request.runtime_id.clone(),
            project_id: Some(observed.project_id),
            environment_id: request.environment_id.clone(),
            environment_generation: Some(environment_generation),
            app_server_process_generation: Some(app_server_process_generation),
            running: Some(running),
            retained_workspace: Some(retained_workspace),
            retained_codex_home: Some(retained_codex_home),
            ownership_fingerprint: Some(fingerprint),
            error_code: None,
            retryable: None,
        };
        receipt.validate()?;
        Ok(receipt)
    }

    fn admit_mutation(
        &self,
        request: &RuntimeControllerRequest,
    ) -> Result<
        (
            RegisteredEnvironmentProfile,
            Option<RuntimeEnvironmentRecord>,
        ),
        RuntimeControllerError,
    > {
        if self.state.runtime_launches.values().any(|launch| {
            launch.receipt.environment_id == request.environment_id && launch.requires_executor()
        }) {
            return Err(RuntimeControllerError::new(
                RuntimeControllerErrorCode::Conflict,
                true,
            ));
        }
        let project_id = request.project_id.as_ref().ok_or_else(|| {
            RuntimeControllerError::new(RuntimeControllerErrorCode::Forbidden, false)
        })?;
        let recorded = self
            .state
            .environments
            .get(&request.environment_id)
            .cloned();
        let profile = recorded
            .as_ref()
            .and_then(|environment| self.state.profiles.get(&environment.profile_id))
            .cloned();
        let Some(profile) = profile else {
            let code = if self
                .state
                .profiles
                .values()
                .any(|profile| &profile.project_id == project_id)
            {
                RuntimeControllerErrorCode::Ownership
            } else {
                RuntimeControllerErrorCode::Registration
            };
            return Err(RuntimeControllerError::new(code, false));
        };
        if request.profile_generation != Some(profile.generation) {
            return Err(RuntimeControllerError::new(
                RuntimeControllerErrorCode::Registration,
                false,
            ));
        }
        match request.operation {
            RuntimeControllerOperation::StopEnvironment
            | RuntimeControllerOperation::RestartEnvironment
            | RuntimeControllerOperation::DeleteEnvironment => {
                let environment = recorded.as_ref().ok_or_else(|| {
                    RuntimeControllerError::new(RuntimeControllerErrorCode::Ownership, false)
                })?;
                if &environment.project_id != project_id
                    || environment.runtime_id != request.runtime_id
                    || environment.profile_id != profile.profile_id
                    || environment.profile_generation != profile.generation
                    || request.expected_environment_generation
                        != Some(environment.environment_generation)
                    || (request.operation == RuntimeControllerOperation::RestartEnvironment
                        && (environment.environment_generation.checked_add(1).is_none()
                            || environment
                                .app_server_process_generation
                                .checked_add(1)
                                .is_none()))
                {
                    return Err(RuntimeControllerError::new(
                        RuntimeControllerErrorCode::Conflict,
                        false,
                    ));
                }
                if request.operation == RuntimeControllerOperation::RestartEnvironment {
                    if !environment.restart_supported {
                        return Err(RuntimeControllerError::new(
                            RuntimeControllerErrorCode::Forbidden,
                            false,
                        ));
                    }
                    if !environment.running && !self.running_capacity_available(&profile) {
                        return Err(RuntimeControllerError::new(
                            RuntimeControllerErrorCode::Quota,
                            true,
                        ));
                    }
                }
                if request.operation == RuntimeControllerOperation::DeleteEnvironment
                    && self.delete_host_for(project_id).is_none()
                    && !runtime_owns_environment(&self.state, &request.environment_id)
                {
                    return Err(RuntimeControllerError::new(
                        RuntimeControllerErrorCode::Forbidden,
                        false,
                    ));
                }
            }
            RuntimeControllerOperation::ObserveEnvironment => unreachable!(),
        }
        Ok((profile, recorded))
    }

    fn running_capacity_available(&self, profile: &RegisteredEnvironmentProfile) -> bool {
        let installation_running = self
            .state
            .environments
            .values()
            .filter(|environment| environment.running)
            .count()
            + self.state.reserved_runtime_running(None);
        let project_running = self
            .state
            .environments
            .values()
            .filter(|environment| {
                environment.running && environment.project_id == profile.project_id
            })
            .count()
            + self
                .state
                .reserved_runtime_running(Some(&profile.project_id));
        installation_running.saturating_add(1)
            <= self.state.installation_quota.max_running_environments as usize
            && project_running.saturating_add(1)
                <= profile.project_quota.max_running_environments as usize
    }

    fn reconcile_pending<B: RuntimeBackend>(
        &mut self,
        backend: &mut B,
    ) -> Result<Option<RuntimeControllerReceipt>, HostControlError> {
        let Some(pending) = self.state.pending.clone() else {
            return Ok(None);
        };
        if pending.runtime_delete.is_some() {
            let now_ms = u64::try_from(jiff::Timestamp::now().as_millisecond())
                .map_err(|_| HostControlError::partial_state())?;
            if pending
                .runtime_delete
                .as_ref()
                .is_some_and(|delete| delete.deferred && now_ms >= delete.deadline_ms)
            {
                self.defer_runtime_delete(&pending.operation_id, now_ms)?;
                return Ok(self
                    .state
                    .receipts
                    .get(&pending.request.idempotency_key)
                    .map(|stored| stored.receipt.clone()));
            }
            return self.finish_saved_runtime_delete();
        }
        if pending.delete.is_some() {
            return self.finish_saved_delete();
        }
        let project_id = pending.request.project_id.as_ref().ok_or_else(|| {
            HostControlError::invalid("pending runtime mutation has no project identity")
        })?;
        let recorded = self
            .state
            .environments
            .get(&pending.request.environment_id)
            .cloned();
        let profile = recorded
            .as_ref()
            .and_then(|environment| self.state.profiles.get(&environment.profile_id))
            .cloned();
        let Some(profile) = profile else {
            return Ok(None);
        };
        if &profile.project_id != project_id {
            return Ok(None);
        }
        let observation =
            match backend.observe(&profile, &pending.request.environment_id, recorded.as_ref()) {
                Ok(observation) => observation,
                Err(_) => return Ok(None),
            };
        let journal_progress = self.store.mutation_progress(&pending)?;
        // Backends durably record their own mutation intent before reporting a
        // possibly-mutated failure. An exact pre-mutation observation therefore
        // means the controller intent survived but no backend intent or effect
        // did, so replaying this same durable request/idempotency identity is the
        // only safe way to cross that crash boundary.
        let observation = if pending.request.operation
            == RuntimeControllerOperation::RestartEnvironment
            && journal_progress == MutationJournalProgress::Intent
            && recorded
                .as_ref()
                .is_some_and(|recorded| observation_matches_recorded(recorded, &observation))
        {
            let replayed = backend.restart(
                &profile,
                recorded
                    .as_ref()
                    .expect("matched restart observation has a recorded environment"),
                &pending.request,
            );
            match replayed {
                Ok(observation) => observation,
                Err(failure) if failure.may_have_mutated => return Ok(None),
                Err(RuntimeBackendFailure { retryable, .. }) => {
                    let receipt = RuntimeControllerReceipt::failed(
                        &pending.request,
                        RuntimeControllerError::new(RuntimeControllerErrorCode::Runtime, retryable),
                    );
                    return self
                        .finalize(
                            receipt,
                            None,
                            ProviderDisposition::Failed,
                            TerminalDisposition::Failed,
                        )
                        .map(Some);
                }
            }
        } else {
            observation
        };
        match evaluate_mutation(&pending.request, &profile, recorded.as_ref(), observation) {
            Ok((receipt, environment)) => self
                .finalize(
                    receipt,
                    Some(environment),
                    ProviderDisposition::Succeeded,
                    TerminalDisposition::Succeeded,
                )
                .map(Some),
            Err(error) => {
                let receipt = RuntimeControllerReceipt::failed(&pending.request, error);
                self.finalize(
                    receipt,
                    None,
                    ProviderDisposition::Failed,
                    TerminalDisposition::Failed,
                )
                .map(Some)
            }
        }
    }

    fn finalize(
        &mut self,
        receipt: RuntimeControllerReceipt,
        environment: Option<RuntimeEnvironmentRecord>,
        provider_disposition: ProviderDisposition,
        terminal_disposition: TerminalDisposition,
    ) -> Result<RuntimeControllerReceipt, HostControlError> {
        receipt.validate()?;
        let pending = self.state.pending.clone().ok_or_else(|| {
            HostControlError::invalid("runtime-controller mutation has no durable intent")
        })?;
        if receipt.idempotency_key != pending.request.idempotency_key {
            return Err(HostControlError::invalid(
                "runtime-controller receipt does not match its pending intent",
            ));
        }
        let receipt_digest = receipt.digest()?;
        match self.store.mutation_progress(&pending)? {
            MutationJournalProgress::Intent => {
                self.store.append(JournalEvent::ProviderObserved {
                    operation_id: pending.operation_id.clone(),
                    disposition: provider_disposition,
                    receipt_digest: Some(receipt_digest.clone()),
                })?;
                #[cfg(test)]
                self.trip_fault(RuntimeControllerFaultPoint::ProviderObservedBeforeFinalState)?;
            }
            MutationJournalProgress::ProviderObserved {
                disposition,
                receipt_digest: observed_receipt_digest,
            } if disposition == provider_disposition
                && observed_receipt_digest.as_ref() == Some(&receipt_digest) => {}
            _ => {
                return Err(HostControlError::new(
                    crate::host_control::HostControlErrorCode::PartialState,
                    crate::host_control::ErrorCategory::Internal,
                    "runtime-controller state and journal disagree",
                    false,
                ));
            }
        }
        let mut next = self.state.clone();
        if receipt.outcome == RuntimeControllerOutcome::Deleted && pending.runtime_delete.is_some()
        {
            let removed = next
                .environments
                .remove(&pending.request.environment_id)
                .ok_or_else(HostControlError::partial_state)?;
            next.retired_profile_generation = next
                .retired_profile_generation
                .max(removed.profile_generation);
            if !next
                .environments
                .values()
                .any(|environment| environment.profile_id == removed.profile_id)
            {
                next.profiles.remove(&removed.profile_id);
            }
            super::publication::release_environment_inputs(
                &mut next,
                &removed.project_id,
                &removed.environment_id,
            );
        }
        if let Some(environment) = environment {
            environment.validate()?;
            next.environments
                .insert(environment.environment_id.clone(), environment);
        }
        next.receipts.insert(
            receipt.idempotency_key.clone(),
            StoredReceipt {
                request_digest: pending.request_digest.clone(),
                receipt: receipt.clone(),
                delete_fence: pending.delete.as_ref().map(|delete| delete.claim.fence()),
                runtime_delete_fingerprint: pending
                    .runtime_delete
                    .as_ref()
                    .map(|delete| delete.resource_set_fingerprint.clone()),
            },
        );
        next.pending = None;
        self.store.save(&next)?;
        self.state = next;
        #[cfg(test)]
        self.trip_fault(RuntimeControllerFaultPoint::FinalStateSavedBeforeTerminal)?;
        self.store.append(JournalEvent::Terminal {
            operation_id: pending.operation_id.clone(),
            disposition: terminal_disposition,
        })?;
        Ok(receipt)
    }

    #[cfg(test)]
    fn trip_fault(
        &mut self,
        fault_point: RuntimeControllerFaultPoint,
    ) -> Result<(), HostControlError> {
        if self.fault_point == Some(fault_point) {
            self.fault_point = None;
            Err(HostControlError::invalid(
                "simulated runtime-controller crash boundary",
            ))
        } else {
            Ok(())
        }
    }
}

pub(crate) fn removal_request_digest(
    request: &RuntimeControllerRequest,
    preview: Option<&crate::operations::DestructivePreview>,
) -> Result<Digest, HostControlError> {
    let request_digest = request.digest()?;
    let Some(preview) = preview else {
        return Ok(request_digest);
    };
    use crate::operations::{DestructiveOperation, DurabilityScope, OperationScope};
    if request.operation != RuntimeControllerOperation::DeleteEnvironment
        || request.contract_version != RUNTIME_CONTROLLER_CONTRACT_VERSION
        || preview.scope
            != (OperationScope::Environment {
                project_id: request
                    .project_id
                    .clone()
                    .ok_or_else(HostControlError::destructive_refused)?,
                environment_id: request.environment_id.clone(),
            })
        || preview.selected_scopes.is_empty()
        || preview.selected_scopes.len() > 13
        || (preview.operation == DestructiveOperation::Remove
            && preview.selected_scopes.iter().any(|scope| {
                !matches!(
                    scope,
                    DurabilityScope::Compute
                        | DurabilityScope::Workspace
                        | DurabilityScope::CodexSession
                        | DurabilityScope::Engine
                )
            }))
    {
        return Err(HostControlError::destructive_refused());
    }
    Digest::of_json(&serde_json::json!({"request": request_digest, "preview": preview}))
        .map_err(|_| HostControlError::destructive_refused())
}

fn observation_matches_recorded(
    recorded: &RuntimeEnvironmentRecord,
    observation: &RuntimeEnvironmentObservation,
) -> bool {
    match observation {
        RuntimeEnvironmentObservation::Present {
            environment_generation,
            app_server_process_generation,
            running,
            retained_workspace,
            retained_codex_home,
            ownership,
            ..
        } => {
            *environment_generation == recorded.environment_generation
                && *app_server_process_generation == recorded.app_server_process_generation
                && *running == recorded.running
                && *retained_workspace == recorded.retained_workspace
                && *retained_codex_home == recorded.retained_codex_home
                && ownership.as_ref() == &recorded.ownership
        }
        RuntimeEnvironmentObservation::Absent => false,
    }
}

fn evaluate_mutation(
    request: &RuntimeControllerRequest,
    profile: &RegisteredEnvironmentProfile,
    recorded: Option<&RuntimeEnvironmentRecord>,
    observation: RuntimeEnvironmentObservation,
) -> Result<(RuntimeControllerReceipt, RuntimeEnvironmentRecord), RuntimeControllerError> {
    let RuntimeEnvironmentObservation::Present {
        environment_generation,
        app_server_process_generation,
        running,
        retained_workspace,
        retained_codex_home,
        ownership,
    } = observation
    else {
        return Err(RuntimeControllerError::new(
            RuntimeControllerErrorCode::Runtime,
            true,
        ));
    };
    let project_id = request
        .project_id
        .as_ref()
        .ok_or_else(|| RuntimeControllerError::new(RuntimeControllerErrorCode::Forbidden, false))?;
    if ownership.owner_id != *project_id {
        return Err(RuntimeControllerError::new(
            RuntimeControllerErrorCode::Ownership,
            false,
        ));
    }
    match request.operation {
        RuntimeControllerOperation::StopEnvironment
            if recorded.is_none_or(|recorded| {
                environment_generation != recorded.environment_generation
                    || app_server_process_generation != recorded.app_server_process_generation
                    || require_exact_ownership(&recorded.ownership, ownership.as_ref()).is_err()
            }) =>
        {
            return Err(RuntimeControllerError::new(
                RuntimeControllerErrorCode::Ownership,
                false,
            ));
        }
        RuntimeControllerOperation::RestartEnvironment
            if recorded.is_none_or(|recorded| {
                recorded.environment_generation.checked_add(1) != Some(environment_generation)
                    || recorded.app_server_process_generation.checked_add(1)
                        != Some(app_server_process_generation)
                    || !restart_successor_ownership_matches(&recorded.ownership, ownership.as_ref())
            }) =>
        {
            return Err(RuntimeControllerError::new(
                RuntimeControllerErrorCode::Ownership,
                false,
            ));
        }
        _ => {}
    }
    let outcome = match request.operation {
        RuntimeControllerOperation::StopEnvironment
            if environment_generation == request.expected_environment_generation.unwrap_or(0)
                && recorded.is_some_and(|recorded| {
                    app_server_process_generation == recorded.app_server_process_generation
                })
                && !running
                && retained_workspace
                && retained_codex_home =>
        {
            RuntimeControllerOutcome::StoppedRetained
        }
        RuntimeControllerOperation::RestartEnvironment
            if request
                .expected_environment_generation
                .and_then(|generation| generation.checked_add(1))
                == Some(environment_generation)
                && recorded.is_some_and(|recorded| {
                    recorded.app_server_process_generation.checked_add(1)
                        == Some(app_server_process_generation)
                })
                && running
                && retained_workspace
                && retained_codex_home =>
        {
            RuntimeControllerOutcome::Restarted
        }
        _ => {
            return Err(RuntimeControllerError::new(
                RuntimeControllerErrorCode::Runtime,
                false,
            ));
        }
    };
    let environment = RuntimeEnvironmentRecord {
        runtime_id: request.runtime_id.clone(),
        project_id: project_id.clone(),
        environment_id: request.environment_id.clone(),
        profile_id: profile.profile_id.clone(),
        profile_generation: profile.generation,
        environment_generation,
        app_server_process_generation,
        running,
        restart_supported: recorded.is_some_and(|environment| environment.restart_supported),
        retained_workspace,
        retained_codex_home,
        ownership: *ownership,
    };
    environment
        .validate()
        .map_err(|_| RuntimeControllerError::new(RuntimeControllerErrorCode::Ownership, false))?;
    let receipt = RuntimeControllerReceipt {
        contract_version: request.contract_version.clone(),
        idempotency_key: request.idempotency_key.clone(),
        outcome,
        runtime_id: request.runtime_id.clone(),
        project_id: request.project_id.clone(),
        environment_id: request.environment_id.clone(),
        environment_generation: Some(environment_generation),
        app_server_process_generation: Some(app_server_process_generation),
        running: Some(running),
        retained_workspace: Some(retained_workspace),
        retained_codex_home: Some(retained_codex_home),
        ownership_fingerprint: Some(environment.ownership_fingerprint().map_err(|_| {
            RuntimeControllerError::new(RuntimeControllerErrorCode::Ownership, false)
        })?),
        error_code: None,
        retryable: None,
    };
    Ok((receipt, environment))
}

fn restart_successor_ownership_matches(
    recorded: &crate::host_control::OwnershipProof,
    observed: &crate::host_control::OwnershipProof,
) -> bool {
    recorded == observed
}

fn fresh_snapshot(claim: &FreshClaim, version: &str) -> FreshReceipt {
    FreshReceipt {
        contract_version: version.to_owned(),
        operation: if claim.attempt == 1 {
            FreshReceiptOperation::Create
        } else {
            FreshReceiptOperation::Retry
        },
        idempotency_key: claim.attempt_idempotency_key.clone(),
        runtime_id: claim.runtime_id.clone(),
        project_id: claim.project_id.clone(),
        outcome: FreshOutcome::Pending,
        creation_idempotency_key: claim.creation_idempotency_key.clone(),
        operation_id: Some(claim.operation_id.clone()),
        environment_id: Some(claim.environment_id.clone()),
        profile_id: None,
        profile_generation: None,
        environment_generation: None,
        app_server_process_generation: None,
        ownership_fingerprint: None,
        cancellation_requested: Some(claim.cancellation_requested),
        error_code: None,
        retryable: None,
        attempt: Some(claim.attempt),
    }
}

pub(crate) fn operation_id(request_digest: &Digest) -> Result<Id, HostControlError> {
    Id::new(format!(
        "rtc-{}",
        &request_digest.as_str().trim_start_matches("sha256:")[..24]
    ))
}

fn delete_pending_receipt(
    pending: &PendingMutation,
) -> Result<RuntimeControllerReceipt, HostControlError> {
    let uncertain = if let Some(delete) = &pending.runtime_delete {
        delete.deferred
    } else {
        pending
            .delete
            .as_ref()
            .ok_or_else(|| HostControlError::invalid("Delete intent is missing"))?
            .completion
            == Some(DeleteHostResult::Uncertain)
    };
    let mut receipt = RuntimeControllerReceipt::failed(
        &pending.request,
        RuntimeControllerError::new(RuntimeControllerErrorCode::Uncertain, true),
    );
    if !uncertain {
        receipt.outcome = RuntimeControllerOutcome::Pending;
        receipt.error_code = None;
        receipt.retryable = None;
    }
    receipt.validate_for_request(&pending.request)?;
    Ok(receipt)
}

pub(super) fn runtime_owns_environment(state: &DurableControllerState, environment: &Id) -> bool {
    state.environments.contains_key(environment)
        && state.publications.values().any(|publication| {
            publication
                .applied
                .contains(&super::AppliedDefinitionOwner::Environment(
                    environment.clone(),
                ))
        })
}

fn admission_failure(
    request: &RuntimeControllerRequest,
    error: RuntimeControllerError,
) -> Result<Option<RuntimeControllerReceipt>, HostControlError> {
    validated_failure(request, error).map(Some)
}

fn validated_failure(
    request: &RuntimeControllerRequest,
    error: RuntimeControllerError,
) -> Result<RuntimeControllerReceipt, HostControlError> {
    let receipt = RuntimeControllerReceipt::failed(request, error);
    receipt.validate()?;
    Ok(receipt)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::{
        configuration::Digest,
        host_control::{Journal, OwnershipProof, test_support::TestDirectory},
    };

    #[derive(Default)]
    struct FakeBackend {
        observation: Option<RuntimeEnvironmentObservation>,
        observes: usize,
        stops: usize,
        restarts: usize,
        definite_restart_failure: bool,
        uncertain_restart_without_mutation: bool,
        observe_unavailable: bool,
    }

    impl RuntimeBackend for FakeBackend {
        fn registered_resource_set_fingerprint(
            &self,
            profile: &RegisteredEnvironmentProfile,
            recorded: &RuntimeEnvironmentRecord,
        ) -> Result<Digest, RuntimeBackendFailure> {
            assert_eq!(profile.profile_id, recorded.profile_id);
            Ok(Digest::of_json(&serde_json::json!([
                profile.profile_id,
                recorded.environment_id
            ]))
            .unwrap())
        }
        fn observe(
            &mut self,
            _profile: &RegisteredEnvironmentProfile,
            _environment_id: &Id,
            _recorded: Option<&RuntimeEnvironmentRecord>,
        ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
            self.observes += 1;
            if self.observe_unavailable {
                Err(RuntimeBackendFailure {
                    retryable: true,
                    may_have_mutated: false,
                })
            } else {
                Ok(self
                    .observation
                    .clone()
                    .unwrap_or(RuntimeEnvironmentObservation::Absent))
            }
        }

        fn stop_retained(
            &mut self,
            _profile: &RegisteredEnvironmentProfile,
            recorded: &RuntimeEnvironmentRecord,
            _request: &RuntimeControllerRequest,
        ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
            self.stops += 1;
            self.observation = Some(RuntimeEnvironmentObservation::Present {
                environment_generation: recorded.environment_generation,
                app_server_process_generation: recorded.app_server_process_generation,
                running: false,
                retained_workspace: true,
                retained_codex_home: true,
                ownership: Box::new(recorded.ownership.clone()),
            });
            Ok(self.observation.clone().unwrap())
        }

        fn restart(
            &mut self,
            _profile: &RegisteredEnvironmentProfile,
            recorded: &RuntimeEnvironmentRecord,
            _request: &RuntimeControllerRequest,
        ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
            self.restarts += 1;
            if self.definite_restart_failure {
                return Err(RuntimeBackendFailure {
                    retryable: false,
                    may_have_mutated: false,
                });
            }
            if self.uncertain_restart_without_mutation {
                return Err(RuntimeBackendFailure {
                    retryable: true,
                    may_have_mutated: true,
                });
            }
            self.observation = Some(RuntimeEnvironmentObservation::Present {
                environment_generation: recorded.environment_generation.checked_add(1).unwrap(),
                app_server_process_generation: recorded
                    .app_server_process_generation
                    .checked_add(1)
                    .unwrap(),
                running: true,
                retained_workspace: true,
                retained_codex_home: true,
                ownership: Box::new(recorded.ownership.clone()),
            });
            Ok(self.observation.clone().unwrap())
        }
    }

    fn id(value: &str) -> Id {
        Id::new(value).unwrap()
    }

    fn ownership(resource: &str) -> OwnershipProof {
        OwnershipProof {
            owner_id: id("project-1"),
            resource_id: id(resource),
            provider_id: id("fake-runtime"),
            creation_nonce: id("nonce-1"),
            receipt_digest: Digest::of_text(resource),
        }
    }

    fn present(generation: u64, running: bool, resource: &str) -> RuntimeEnvironmentObservation {
        present_with_nonce(generation, running, resource, &id("nonce-1"))
    }

    fn present_with_nonce(
        generation: u64,
        running: bool,
        resource: &str,
        creation_nonce: &Id,
    ) -> RuntimeEnvironmentObservation {
        RuntimeEnvironmentObservation::Present {
            environment_generation: generation,
            app_server_process_generation: 1,
            running,
            retained_workspace: true,
            retained_codex_home: true,
            ownership: Box::new(OwnershipProof {
                creation_nonce: creation_nonce.clone(),
                ..ownership(resource)
            }),
        }
    }

    fn quota() -> RuntimeControllerQuota {
        RuntimeControllerQuota {
            max_environments: 4,
            max_running_environments: 2,
        }
    }

    fn profile() -> RegisteredEnvironmentProfile {
        RegisteredEnvironmentProfile {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            profile_id: id("profile-1"),
            runtime_id: id("runtime-1"),
            project_id: id("project-1"),
            generation: 1,
            backend_kind: id("fake"),
            realization_digest: Digest::of_text("realization"),
            project_quota: quota(),
        }
    }

    fn restart(key: &str) -> RuntimeControllerRequest {
        RuntimeControllerRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            operation: RuntimeControllerOperation::RestartEnvironment,
            runtime_id: id("runtime-1"),
            project_id: Some(id("project-1")),
            environment_id: id("env-project-1"),
            profile_generation: Some(1),
            expected_environment_generation: Some(1),
            idempotency_key: id(key),
            retain_state: None,
        }
    }

    fn controller(directory: &TestDirectory) -> RuntimeController {
        let mut controller = RuntimeController::open(
            directory.path().join("controller"),
            id("runtime-1"),
            quota(),
        )
        .unwrap();
        let profile = profile();
        controller
            .register_imported_environment(
                profile.clone(),
                RuntimeEnvironmentRecord {
                    runtime_id: profile.runtime_id.clone(),
                    project_id: profile.project_id.clone(),
                    environment_id: id("env-project-1"),
                    profile_id: profile.profile_id.clone(),
                    profile_generation: profile.generation,
                    environment_generation: 1,
                    app_server_process_generation: 1,
                    running: true,
                    restart_supported: true,
                    retained_workspace: true,
                    retained_codex_home: true,
                    ownership: ownership("env-project-1"),
                },
            )
            .unwrap();
        controller
    }

    fn journal_events(root: &std::path::Path) -> Vec<JournalEvent> {
        Journal::open(root.join("controller-journal.jsonl"))
            .unwrap()
            .records()
            .iter()
            .map(|record| record.event.clone())
            .collect()
    }

    fn assert_one_complete_mutation_journal(root: &std::path::Path) {
        let events = journal_events(root);
        assert_eq!(events.len(), 3);
        assert!(matches!(events[0], JournalEvent::Intent { .. }));
        assert!(matches!(events[1], JournalEvent::ProviderObserved { .. }));
        assert!(matches!(events[2], JournalEvent::Terminal { .. }));
    }

    fn fresh_controller(directory: &TestDirectory) -> (RuntimeController, FreshWaitLease) {
        let mut controller =
            RuntimeController::open(directory.path().join("fresh"), id("runtime-1"), quota())
                .unwrap();
        controller
            .register_fresh_host(FreshHostRegistration {
                contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
                runtime_id: id("runtime-1"),
                host_id: id("host-1"),
                host_generation: 1,
                target_fingerprint: Digest::of_text("target"),
                templates: vec![super::super::FreshTemplateCapability {
                    project_id: id("project-1"),
                    template_id: id("template-1"),
                    template_revision: Digest::of_text("template"),
                    project_quota: quota(),
                    configured_ref: None,
                }],
            })
            .unwrap();
        let lease = controller
            .begin_fresh_wait(&id("runtime-1"), &id("host-1"), 1)
            .unwrap();
        (controller, lease)
    }

    // TC-CON-HOST-CONTROL-003 C08: both execution placements reserve from
    // the same installation/project capacity before any provider effect.
    #[test]
    fn runtime_reservations_fence_native_creation_and_retained_restart_capacity() {
        use crate::{
            configuration::ConfigurationDocument,
            environment::Platform,
            projections::{compile_recorded_projection_manifest, prepare_projection_set},
            runtime_control::{
                CreateRuntimeOperation, CreateRuntimeRequest, PreparedProjectPublication,
                PublicationMode,
            },
        };
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        let directory = TestDirectory::new();
        let (mut controller, _lease) = fresh_controller(&directory);
        let configuration = ConfigurationDocument::from_yaml_bytes(
            br#"{
            "schema_version":"1", "project":{"name":"project-1"},
            "workspace":{"mode":"local-only"}
        }"#,
        )
        .unwrap();
        let manifest = compile_recorded_projection_manifest(
            &configuration,
            Digest::of_text("plan"),
            configuration.configuration_digest(),
        )
        .unwrap();
        let inputs = prepare_projection_set(manifest, directory.path()).unwrap();
        let captured = PreparedProjectPublication::capture(
            id("runtime-1"),
            &configuration,
            Digest::of_text("image"),
            Platform::LinuxAmd64,
            quota(),
            &inputs,
            None,
        )
        .unwrap();
        let staged = controller
            .begin_project_publication(captured.begin_request(id("publish"), None).unwrap())
            .unwrap();
        captured
            .write_chunks(&staged, |chunk| {
                controller.write_project_publication(&chunk)
            })
            .unwrap();
        controller
            .commit_project_publication(
                &captured
                    .commit_request(&staged, id("commit"), None, PublicationMode::PublishLatest)
                    .unwrap(),
            )
            .unwrap();
        for index in 0..quota().max_running_environments {
            let mut bytes = b"\0\0\0\x0bssh-ed25519\0\0\0\x20".to_vec();
            bytes.extend_from_slice(&[index as u8; 32]);
            controller
                .admit_runtime_launch(
                    CreateRuntimeRequest {
                        contract_version: "5.0.0".into(),
                        operation: CreateRuntimeOperation::Create,
                        runtime_id: id("runtime-1"),
                        project_id: id("project-1"),
                        definition_revision: 1,
                        idempotency_key: id(&format!("runtime-{index}")),
                        source_ref: None,
                        session_public_key: format!("ssh-ed25519 {}", STANDARD.encode(bytes)),
                    },
                    1_000,
                )
                .unwrap();
        }
        let RuntimeControllerRemoteRequest::CreateFresh(request) = fresh_create("native") else {
            unreachable!()
        };
        assert_eq!(
            controller.admit_fresh(&request, false),
            Err(RuntimeControllerErrorCode::Quota)
        );
        assert!(!controller.running_capacity_available(&profile()));
        assert!(controller.state.environments.is_empty());
        assert!(controller.state.pending.is_none());
        assert!(controller.state.fresh_pending.is_none());
    }

    fn fresh_create(key: &str) -> RuntimeControllerRemoteRequest {
        RuntimeControllerRemoteRequest::CreateFresh(CreateFreshRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            operation: super::super::CreateFreshOperation::CreateFreshEnvironment,
            runtime_id: id("runtime-1"),
            host_id: id("host-1"),
            host_generation: 1,
            project_id: id("project-1"),
            template_id: id("template-1"),
            template_revision: Digest::of_text("template"),
            idempotency_key: id(key),
            source_ref: None,
        })
    }

    fn delete_request(key: &str) -> RuntimeControllerRequest {
        RuntimeControllerRequest {
            operation: RuntimeControllerOperation::DeleteEnvironment,
            retain_state: Some(false),
            ..restart(key)
        }
    }

    fn delete_controller(directory: &TestDirectory) -> (RuntimeController, FreshWaitLease) {
        let (mut controller, lease) = fresh_controller(directory);
        drop(lease);
        controller
            .register_imported_environment(
                profile(),
                imported_environment(&profile(), "env-project-1"),
            )
            .unwrap();
        let lease = controller
            .begin_host_wait(&id("runtime-1"), &id("host-1"), 1)
            .unwrap();
        (controller, lease)
    }

    // TC-CON-HOST-CONTROL-002: Delete is an exact v3 operation on a live native host.
    #[test]
    fn delete_requires_current_native_capability_and_non_retention() {
        let directory = TestDirectory::new();
        let (mut controller, lease) = delete_controller(&directory);
        let mut backend = FakeBackend::default();
        let request = delete_request("delete-1");
        assert!(controller.capability_snapshot().unwrap().environments[0].delete_supported);
        for version in ["1.0.0", "2.0.0"] {
            let mut rejected = request.clone();
            rejected.contract_version = version.to_owned();
            assert_eq!(
                controller.handle(rejected, &mut backend).unwrap().outcome,
                RuntimeControllerOutcome::Failed
            );
        }
        let mut retaining = request.clone();
        retaining.retain_state = Some(true);
        assert_eq!(
            controller.handle(retaining, &mut backend).unwrap().outcome,
            RuntimeControllerOutcome::Failed
        );
        let mut crossed = request.clone();
        crossed.expected_environment_generation = Some(2);
        assert_eq!(
            controller.handle(crossed, &mut backend).unwrap().outcome,
            RuntimeControllerOutcome::Failed
        );
        drop(lease);
        let legacy_wait = controller
            .begin_fresh_wait(&id("runtime-1"), &id("host-1"), 1)
            .unwrap();
        assert!(!controller.capability_snapshot().unwrap().environments[0].delete_supported);
        assert_eq!(
            controller
                .handle(request.clone(), &mut backend)
                .unwrap()
                .outcome,
            RuntimeControllerOutcome::Failed
        );
        drop(legacy_wait);
        let _lease = controller
            .begin_host_wait(&id("runtime-1"), &id("host-1"), 1)
            .unwrap();
        let pending = controller.handle(request.clone(), &mut backend).unwrap();
        assert_eq!(pending.outcome, RuntimeControllerOutcome::Pending);
        assert_eq!(pending.running, None);
        assert_eq!(pending.retained_workspace, None);
        assert_eq!(controller.handle(request, &mut backend).unwrap(), pending);
        assert_eq!(
            controller
                .handle(delete_request("competing-delete"), &mut backend)
                .unwrap()
                .outcome,
            RuntimeControllerOutcome::Uncertain
        );
        assert_eq!(
            (backend.observes, backend.stops, backend.restarts),
            (0, 0, 0)
        );
    }

    // TC-CON-HOST-CONTROL-002 / TC-SEC-RADIO-004: cleanup never loses its claim.
    #[test]
    fn delete_no_effect_keeps_the_registered_environment_and_allows_a_new_owner_attempt() {
        let directory = TestDirectory::new();
        let (mut controller, _lease) = delete_controller(&directory);
        let before = controller.state.environments.clone();
        let mut backend = FakeBackend::default();
        let request = delete_request("delete-no-effect");
        controller.handle(request.clone(), &mut backend).unwrap();
        let claim = controller
            .claim_delete(&id("runtime-1"), &id("host-1"), 1)
            .unwrap()
            .unwrap();
        let completion = DeleteHostResult::NoEffect {
            error_code: RuntimeControllerErrorCode::Runtime,
        };
        let failed = controller
            .complete_delete(&claim.fence(), completion)
            .unwrap();
        assert_eq!(failed.outcome, RuntimeControllerOutcome::Failed);
        assert_eq!(
            controller
                .complete_delete(&claim.fence(), completion)
                .unwrap(),
            failed
        );
        assert_eq!(controller.handle(request, &mut backend).unwrap(), failed);
        assert_eq!(controller.state.environments, before);
        assert_eq!((backend.stops, backend.restarts), (0, 0));
        assert_eq!(
            controller
                .handle(delete_request("new-owner-delete"), &mut backend)
                .unwrap()
                .outcome,
            RuntimeControllerOutcome::Pending
        );
    }

    #[test]
    fn delete_completion_survives_each_durable_cleanup_boundary() {
        for fault in [
            RuntimeControllerFaultPoint::PendingSavedBeforeIntent,
            RuntimeControllerFaultPoint::DeleteCompletionSavedBeforeJournal,
            RuntimeControllerFaultPoint::ProviderObservedBeforeFinalState,
            RuntimeControllerFaultPoint::FinalStateSavedBeforeTerminal,
        ] {
            let directory = TestDirectory::new();
            let (mut controller, mut lease) = delete_controller(&directory);
            let mut backend = FakeBackend::default();
            let request = delete_request("delete-durable");
            if fault == RuntimeControllerFaultPoint::PendingSavedBeforeIntent {
                controller.fault_point = Some(fault);
                assert!(controller.handle(request.clone(), &mut backend).is_err());
                drop(lease);
                drop(controller);
                controller = RuntimeController::open(
                    directory.path().join("fresh"),
                    id("runtime-1"),
                    quota(),
                )
                .unwrap();
                lease = controller
                    .begin_host_wait(&id("runtime-1"), &id("host-1"), 1)
                    .unwrap();
            }
            assert_eq!(
                controller
                    .handle(request.clone(), &mut backend)
                    .unwrap()
                    .outcome,
                RuntimeControllerOutcome::Pending
            );
            assert!(
                controller
                    .claim_delete(&id("runtime-1"), &id("host-2"), 1)
                    .is_err()
            );
            let claim = controller
                .claim_delete(&id("runtime-1"), &id("host-1"), 1)
                .unwrap()
                .unwrap();
            assert_eq!(claim.request, request);
            assert!(
                controller
                    .complete_delete(&claim.fence(), DeleteHostResult::Deleted)
                    .is_err()
            );
            assert!(
                controller
                    .unregister_imported_environment(
                        &id("runtime-1"),
                        &id("project-1"),
                        &id("another-environment"),
                        &id("profile-1"),
                        1,
                        1
                    )
                    .is_err()
            );
            controller
                .revoke_fresh_host(&id("runtime-1"), &id("host-1"), 1)
                .unwrap();
            drop(lease);
            drop(controller);
            controller =
                RuntimeController::open(directory.path().join("fresh"), id("runtime-1"), quota())
                    .unwrap();
            lease = controller
                .begin_host_wait(&id("runtime-1"), &id("host-1"), 1)
                .unwrap();
            assert_eq!(
                controller
                    .claim_delete(&id("runtime-1"), &id("host-1"), 1)
                    .unwrap(),
                Some(claim.clone())
            );
            // The adapter has separately established provider absence.
            controller
                .unregister_imported_environment(
                    &id("runtime-1"),
                    &id("project-1"),
                    &id("env-project-1"),
                    &id("profile-1"),
                    1,
                    1,
                )
                .unwrap();
            if fault != RuntimeControllerFaultPoint::PendingSavedBeforeIntent {
                controller.fault_point = Some(fault);
                assert!(
                    controller
                        .complete_delete(&claim.fence(), DeleteHostResult::Deleted)
                        .is_err()
                );
            } else {
                controller
                    .complete_delete(&claim.fence(), DeleteHostResult::Deleted)
                    .unwrap();
            }
            drop(lease);
            drop(controller);
            let mut controller =
                RuntimeController::open(directory.path().join("fresh"), id("runtime-1"), quota())
                    .unwrap();
            let receipt = controller.handle(request.clone(), &mut backend).unwrap();
            receipt.validate_for_request(&request).unwrap();
            assert_eq!(receipt.outcome, RuntimeControllerOutcome::Deleted);
            assert_eq!(
                (
                    receipt.running,
                    receipt.retained_workspace,
                    receipt.retained_codex_home
                ),
                (Some(false), Some(false), Some(false))
            );
            assert_eq!(
                controller
                    .complete_delete(&claim.fence(), DeleteHostResult::Deleted)
                    .unwrap(),
                receipt
            );
            assert!(
                controller
                    .complete_delete(
                        &claim.fence(),
                        DeleteHostResult::NoEffect {
                            error_code: RuntimeControllerErrorCode::Runtime
                        }
                    )
                    .is_err()
            );
            assert!(controller.environment(&id("env-project-1")).is_none());
            assert!(controller.profile(&id("profile-1")).is_none());
            assert!(controller.state.pending.is_none());
            assert_eq!(controller.state.receipts.len(), 1);
            assert_eq!(
                (backend.observes, backend.stops, backend.restarts),
                (0, 0, 0)
            );
        }
    }

    #[test]
    fn delete_uncertainty_preserves_the_original_claim_until_exact_cleanup() {
        let directory = TestDirectory::new();
        let (mut controller, lease) = delete_controller(&directory);
        let request = delete_request("delete-uncertain");
        let mut backend = FakeBackend::default();
        controller.handle(request.clone(), &mut backend).unwrap();
        let claim = controller
            .claim_delete(&id("runtime-1"), &id("host-1"), 1)
            .unwrap()
            .unwrap();
        let uncertain = controller
            .complete_delete(&claim.fence(), DeleteHostResult::Uncertain)
            .unwrap();
        assert_eq!(uncertain.outcome, RuntimeControllerOutcome::Uncertain);
        drop(lease);
        drop(controller);
        let mut controller =
            RuntimeController::open(directory.path().join("fresh"), id("runtime-1"), quota())
                .unwrap();
        let _lease = controller
            .begin_host_wait(&id("runtime-1"), &id("host-1"), 1)
            .unwrap();
        assert_eq!(
            controller
                .claim_delete(&id("runtime-1"), &id("host-1"), 1)
                .unwrap(),
            Some(claim.clone())
        );
        assert_eq!(controller.handle(request, &mut backend).unwrap(), uncertain);
        assert!(
            controller
                .complete_delete(
                    &claim.fence(),
                    DeleteHostResult::NoEffect {
                        error_code: RuntimeControllerErrorCode::Ownership
                    }
                )
                .is_err()
        );
        let mut crossed = claim.fence();
        crossed.host_generation = 2;
        assert!(
            controller
                .complete_delete(&crossed, DeleteHostResult::Deleted)
                .is_err()
        );
        controller
            .unregister_imported_environment(
                &id("runtime-1"),
                &id("project-1"),
                &id("env-project-1"),
                &id("profile-1"),
                1,
                1,
            )
            .unwrap();
        assert_eq!(
            controller
                .complete_delete(&claim.fence(), DeleteHostResult::Deleted)
                .unwrap()
                .outcome,
            RuntimeControllerOutcome::Deleted
        );
    }

    fn fresh_retry(creation: &str, key: &str) -> RuntimeControllerRemoteRequest {
        RuntimeControllerRemoteRequest::RetryFresh(super::super::RetryFreshRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            operation: super::super::RetryFreshOperation::RetryFreshEnvironment,
            runtime_id: id("runtime-1"),
            creation_idempotency_key: id(creation),
            idempotency_key: id(key),
        })
    }

    fn fresh_cancel(creation: &str, key: &str) -> RuntimeControllerRemoteRequest {
        RuntimeControllerRemoteRequest::CancelFresh(CancelFreshRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            operation: CancelFreshOperation::CancelFreshEnvironment,
            runtime_id: id("runtime-1"),
            creation_idempotency_key: id(creation),
            idempotency_key: id(key),
        })
    }

    fn run_fresh(
        controller: &mut RuntimeController,
        request: RuntimeControllerRemoteRequest,
    ) -> FreshReceipt {
        match controller
            .handle_remote(request.clone(), &mut FakeBackend::default())
            .unwrap()
        {
            RuntimeControllerRemoteReceipt::Fresh(receipt) => {
                RuntimeControllerRemoteReceipt::Fresh(receipt.clone())
                    .validate_for_request(&request)
                    .unwrap();
                receipt
            }
            _ => panic!("expected Fresh receipt"),
        }
    }

    fn fresh_claim(controller: &mut RuntimeController) -> FreshClaim {
        controller
            .claim_fresh_launch(&id("runtime-1"), &id("host-1"), 1)
            .unwrap()
            .unwrap()
    }

    fn fresh_import(
        claim: &FreshClaim,
    ) -> (RegisteredEnvironmentProfile, RuntimeEnvironmentRecord) {
        let profile = profile();
        let environment = RuntimeEnvironmentRecord {
            runtime_id: claim.runtime_id.clone(),
            project_id: claim.project_id.clone(),
            environment_id: claim.environment_id.clone(),
            profile_id: profile.profile_id.clone(),
            profile_generation: 1,
            environment_generation: 1,
            app_server_process_generation: 1,
            running: true,
            restart_supported: true,
            retained_workspace: true,
            retained_codex_home: true,
            ownership: ownership(claim.environment_id.as_str()),
        };
        (profile, environment)
    }

    #[test]
    fn v3_host_upgrade_preserves_v2_fresh_requests_and_receipts() {
        let directory = TestDirectory::new();
        let (mut controller, _lease) = fresh_controller(&directory);
        controller
            .state
            .fresh_host
            .as_mut()
            .unwrap()
            .contract_version = "2.0.0".to_owned();
        controller.store.save(&controller.state).unwrap();
        let original_host = controller.state.fresh_host.clone().unwrap();
        let mut upgraded = original_host.clone();
        upgraded.contract_version = RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned();
        controller.register_fresh_host(upgraded.clone()).unwrap();
        assert_eq!(controller.state.fresh_host.as_ref(), Some(&original_host));
        upgraded.target_fingerprint = Digest::of_text("different-host-target");
        assert!(controller.register_fresh_host(upgraded).is_err());
        let mut create = fresh_create("v2-create");
        if let RuntimeControllerRemoteRequest::CreateFresh(request) = &mut create {
            request.contract_version = "2.0.0".to_owned();
        }
        assert_eq!(
            run_fresh(&mut controller, create.clone()).contract_version,
            "2.0.0"
        );
        let first = fresh_claim(&mut controller);
        let failed = controller
            .finish_fresh_no_effect(&first.fence(), RuntimeControllerErrorCode::Runtime)
            .unwrap();
        assert_eq!(failed.contract_version, "2.0.0");
        let retry = fresh_retry("v2-create", "v3-retry");
        assert_eq!(
            run_fresh(&mut controller, retry.clone()).contract_version,
            RUNTIME_CONTROLLER_CONTRACT_VERSION
        );
        let second = fresh_claim(&mut controller);
        let (profile, environment) = fresh_import(&second);
        let created = controller
            .finish_fresh_created(&second.fence(), profile, environment)
            .unwrap();
        assert_eq!(
            created.contract_version,
            RUNTIME_CONTROLLER_CONTRACT_VERSION
        );
        assert_eq!(run_fresh(&mut controller, retry), created);
        assert_eq!(run_fresh(&mut controller, create), failed);
    }

    #[test]
    fn fresh_default_and_explicit_source_authority_survive_retry() {
        for explicit in [
            None,
            Some(
                super::super::super::workspace::WorkspaceRef::new(
                    super::super::super::workspace::WorkspaceRefKind::Branch,
                    "selected-source",
                )
                .unwrap(),
            ),
        ] {
            let directory = TestDirectory::new();
            let (mut controller, _lease) = fresh_controller(&directory);
            controller.state.fresh_host.as_mut().unwrap().templates[0].configured_ref = Some(
                super::super::super::workspace::WorkspaceRef::new(
                    super::super::super::workspace::WorkspaceRefKind::Branch,
                    "registered-preview",
                )
                .unwrap(),
            );
            let mut request = fresh_create("current-config-create");
            if let RuntimeControllerRemoteRequest::CreateFresh(create) = &mut request {
                create.source_ref = explicit.clone();
            }
            run_fresh(&mut controller, request);
            let first = fresh_claim(&mut controller);
            assert_eq!(first.source_ref, explicit);
            controller
                .finish_fresh_no_effect(&first.fence(), RuntimeControllerErrorCode::Runtime)
                .unwrap();
            run_fresh(
                &mut controller,
                fresh_retry("current-config-create", "current-config-retry"),
            );
            assert_eq!(fresh_claim(&mut controller).source_ref, explicit);
        }
    }

    #[test]
    fn fresh_claim_is_durable_and_only_exact_completion_imports() {
        let directory = TestDirectory::new();
        let (mut controller, _lease) = fresh_controller(&directory);
        let request = fresh_create("create-1");
        let pending = run_fresh(&mut controller, request.clone());
        assert_eq!(pending.outcome, FreshOutcome::Pending);
        assert_eq!(run_fresh(&mut controller, request.clone()), pending);
        let claim = fresh_claim(&mut controller);
        let (profile, environment) = fresh_import(&claim);
        assert!(
            controller
                .register_imported_environment(profile.clone(), environment.clone())
                .is_err()
        );
        let mut crossed = environment.clone();
        crossed.environment_id = id("other-environment");
        assert!(
            controller
                .validate_fresh_import(&claim.fence(), &profile, &crossed)
                .is_err()
        );
        drop(controller);
        let mut controller =
            RuntimeController::open(directory.path().join("fresh"), id("runtime-1"), quota())
                .unwrap();
        assert!(
            !controller
                .capability_snapshot()
                .unwrap()
                .fresh_host
                .unwrap()
                .available
        );
        assert_eq!(fresh_claim(&mut controller), claim);
        let created = controller
            .finish_fresh_created(&claim.fence(), profile.clone(), environment.clone())
            .unwrap();
        assert_eq!(created.outcome, FreshOutcome::Created);
        assert_eq!(
            controller
                .finish_fresh_created(&claim.fence(), profile, environment)
                .unwrap(),
            created
        );
        assert_eq!(run_fresh(&mut controller, request), created);
        let alias = run_fresh(&mut controller, fresh_retry("create-1", "a-created-retry"));
        assert_eq!(alias.outcome, FreshOutcome::Created);
        assert_eq!(
            controller.prepare_fresh_completion(&claim.fence()).unwrap(),
            Some(created)
        );
        assert_one_complete_mutation_journal(&directory.path().join("fresh"));
    }

    #[test]
    fn fresh_retry_preserves_identity_and_prior_attempt_receipts() {
        let directory = TestDirectory::new();
        let (mut controller, _lease) = fresh_controller(&directory);
        let create = fresh_create("create-1");
        run_fresh(&mut controller, create.clone());
        let first = fresh_claim(&mut controller);
        let failed = controller
            .finish_fresh_no_effect(&first.fence(), RuntimeControllerErrorCode::Runtime)
            .unwrap();
        assert_eq!(run_fresh(&mut controller, create), failed);
        let retry = fresh_retry("create-1", "retry-2");
        let pending = run_fresh(&mut controller, retry.clone());
        let second = fresh_claim(&mut controller);
        assert_eq!(second.attempt, 2);
        assert_eq!(second.environment_id, first.environment_id);
        assert_eq!(
            second.environment_instance_id,
            first.environment_instance_id
        );
        assert_eq!(second.request_digest, first.request_digest);
        assert_eq!(
            controller
                .finish_fresh_no_effect(&first.fence(), RuntimeControllerErrorCode::Runtime)
                .unwrap(),
            failed
        );
        assert_eq!(run_fresh(&mut controller, retry.clone()), pending);
        controller
            .finish_fresh_no_effect(&second.fence(), RuntimeControllerErrorCode::Runtime)
            .unwrap();
        run_fresh(&mut controller, fresh_retry("create-1", "retry-3"));
        let third = fresh_claim(&mut controller);
        controller
            .finish_fresh_no_effect(&third.fence(), RuntimeControllerErrorCode::Runtime)
            .unwrap();
        assert_eq!(
            run_fresh(&mut controller, fresh_retry("create-1", "retry-4")).error_code,
            Some(RuntimeControllerErrorCode::Conflict)
        );
        assert_eq!(journal_events(&directory.path().join("fresh")).len(), 9);
    }

    #[test]
    fn fresh_uncertainty_reserves_quota_and_requires_explicit_retry() {
        let directory = TestDirectory::new();
        let (mut controller, _lease) = fresh_controller(&directory);
        run_fresh(&mut controller, fresh_create("create-1"));
        let first = fresh_claim(&mut controller);
        let uncertain = controller.finish_fresh_uncertain(&first.fence()).unwrap();
        assert!(
            controller
                .claim_fresh_launch(&id("runtime-1"), &id("host-1"), 1)
                .unwrap()
                .is_none()
        );
        assert_eq!(
            run_fresh(&mut controller, fresh_create("create-2")).error_code,
            Some(RuntimeControllerErrorCode::Conflict)
        );
        assert!(controller.state.fresh_pending.is_some());
        run_fresh(&mut controller, fresh_retry("create-1", "retry-2"));
        let second = fresh_claim(&mut controller);
        assert_eq!(
            controller.prepare_fresh_completion(&first.fence()).unwrap(),
            Some(uncertain)
        );
        assert_eq!(controller.state.fresh_pending, Some(id("create-1")));
        assert_eq!(second.environment_id, first.environment_id);
        let (profile, environment) = fresh_import(&second);
        controller
            .finish_fresh_created(&second.fence(), profile, environment)
            .unwrap();
        assert!(controller.state.fresh_pending.is_none());
        assert_eq!(controller.state.environments.len(), 1);
        assert_eq!(journal_events(&directory.path().join("fresh")).len(), 6);
    }

    #[test]
    fn fresh_cancel_before_claim_releases_and_after_claim_requires_reconciliation() {
        let directory = TestDirectory::new();
        let (mut controller, _lease) = fresh_controller(&directory);
        run_fresh(&mut controller, fresh_create("create-1"));
        let cancel = fresh_cancel("create-1", "cancel-1");
        let cancelled = controller
            .handle_remote(cancel.clone(), &mut FakeBackend::default())
            .unwrap();
        assert!(matches!(
            cancelled,
            RuntimeControllerRemoteReceipt::FreshCancel(FreshCancelReceipt {
                outcome: FreshCancelOutcome::Cancelled,
                ..
            })
        ));
        assert_eq!(
            controller
                .handle_remote(cancel, &mut FakeBackend::default())
                .unwrap(),
            cancelled
        );
        assert!(controller.state.fresh_pending.is_none());
        assert_eq!(
            run_fresh(&mut controller, fresh_retry("create-1", "retry-1")).error_code,
            Some(RuntimeControllerErrorCode::Conflict)
        );
        run_fresh(&mut controller, fresh_create("create-2"));
        let claim = fresh_claim(&mut controller);
        let cancel = controller
            .handle_remote(
                fresh_cancel("create-2", "cancel-2"),
                &mut FakeBackend::default(),
            )
            .unwrap();
        assert!(matches!(
            cancel,
            RuntimeControllerRemoteReceipt::FreshCancel(FreshCancelReceipt {
                outcome: FreshCancelOutcome::ReconciliationRequired,
                ..
            })
        ));
        assert!(controller.state.fresh_pending.is_some());
        let (profile, environment) = fresh_import(&claim);
        let created = controller
            .finish_fresh_created(&claim.fence(), profile, environment)
            .unwrap();
        assert_eq!(created.outcome, FreshOutcome::Created);
        assert_eq!(created.cancellation_requested, Some(true));
        assert_eq!(controller.state.environments.len(), 1);
    }

    // TC-INT-HOST-CONTROL-001 I16: unregister never purges active work, while
    // historical terminal receipts do not prevent removing a project definition.
    #[test]
    fn project_unregister_requires_released_environments_and_pending_operations() {
        let directory = TestDirectory::new();
        let request = super::super::UnregisterProjectRequest {
            contract_version: "5.0.0".into(),
            operation: super::super::UnregisterProjectOperation::Unregister,
            runtime_id: id("runtime-1"),
            project_id: id("project-1"),
            idempotency_key: id("unregister-project"),
        };
        let mut with_environment = controller(&directory);
        let state = with_environment.state.clone();
        assert!(with_environment.unregister_project(&request).is_err());
        assert_eq!(with_environment.state, state);
        drop(with_environment);
        let (mut pending, _lease) = fresh_controller(&directory);
        run_fresh(&mut pending, fresh_create("pending-create"));
        let state = pending.state.clone();
        assert!(pending.unregister_project(&request).is_err());
        assert_eq!(pending.state, state);
        pending
            .handle_remote(
                fresh_cancel("pending-create", "cancel-create"),
                &mut FakeBackend::default(),
            )
            .unwrap();
        assert!(pending.state.fresh_pending.is_none());
        let receipts = pending.state.fresh_receipts.clone();
        pending.unregister_project(&request).unwrap();
        assert_eq!(pending.state.fresh_receipts, receipts);
    }

    // TC-CON-HOST-CONTROL-003 C06: private input administration cannot take
    // the last receipt slot already reserved for an admitted lifecycle effect.
    #[test]
    fn project_unregister_preserves_pending_mutations_terminal_receipt_capacity() {
        let directory = TestDirectory::new();
        let mut controller = controller(&directory);
        for index in 0..16_383 {
            let key = id(&format!("historical-{index}"));
            let receipt = serde_json::from_value(serde_json::json!({
                "contractVersion": RUNTIME_CONTROLLER_CONTRACT_VERSION,
                "idempotencyKey": key, "outcome": "observed", "runtimeId": "runtime-1",
                "environmentId": "already-absent", "running": false
            }))
            .unwrap();
            controller.state.receipts.insert(
                key.clone(),
                StoredReceipt {
                    request_digest: Digest::of_text(key.as_str()),
                    receipt,
                    delete_fence: None,
                    runtime_delete_fingerprint: None,
                },
            );
        }
        controller.store.save(&controller.state).unwrap();
        controller.fault_point = Some(RuntimeControllerFaultPoint::PendingSavedBeforeIntent);
        let request = restart("reserved-terminal");
        let mut backend = FakeBackend::default();
        assert!(controller.handle(request.clone(), &mut backend).is_err());
        assert!(controller.state.pending.is_some());
        let before =
            std::fs::read(directory.path().join("controller/controller-state.json")).unwrap();
        assert!(
            controller
                .unregister_project(&super::super::UnregisterProjectRequest {
                    contract_version: "5.0.0".into(),
                    operation: super::super::UnregisterProjectOperation::Unregister,
                    runtime_id: id("runtime-1"),
                    project_id: id("other-project"),
                    idempotency_key: id("unregister-other"),
                })
                .is_err()
        );
        assert_eq!(
            std::fs::read(directory.path().join("controller/controller-state.json")).unwrap(),
            before
        );
        drop(controller);
        let mut controller = RuntimeController::open(
            directory.path().join("controller"),
            id("runtime-1"),
            quota(),
        )
        .unwrap();
        let receipt = controller.handle(request.clone(), &mut backend).unwrap();
        assert_eq!(receipt.outcome, RuntimeControllerOutcome::Failed);
        assert!(controller.state.pending.is_none());
        assert_eq!(controller.state.receipts.len(), 16_384);
        assert_eq!(controller.handle(request, &mut backend).unwrap(), receipt);
        assert_eq!(backend.restarts, 0);
    }

    #[test]
    fn fresh_revocation_and_restart_remove_admission_without_losing_claims() {
        let directory = TestDirectory::new();
        let (mut controller, _lease) = fresh_controller(&directory);
        run_fresh(&mut controller, fresh_create("create-1"));
        let claim = fresh_claim(&mut controller);
        controller
            .revoke_fresh_host(&id("runtime-1"), &id("host-1"), 1)
            .unwrap();
        assert!(
            controller
                .capability_snapshot()
                .unwrap()
                .fresh_host
                .is_none()
        );
        assert_eq!(
            run_fresh(&mut controller, fresh_create("create-2")).error_code,
            Some(RuntimeControllerErrorCode::Registration)
        );
        controller.end_fresh_wait();
        let _reconnected = controller
            .begin_fresh_wait(&id("runtime-1"), &id("host-1"), 1)
            .unwrap();
        assert_eq!(fresh_claim(&mut controller), claim);
        controller
            .finish_fresh_no_effect(&claim.fence(), RuntimeControllerErrorCode::Runtime)
            .unwrap();
        controller.end_fresh_wait();
        assert!(
            controller
                .begin_fresh_wait(&id("runtime-1"), &id("host-1"), 1)
                .is_err()
        );
    }

    #[test]
    fn fresh_wait_lease_expires_without_locking_or_clearing_another_waiter() {
        let directory = TestDirectory::new();
        let (mut controller, first) = fresh_controller(&directory);
        let mut replacement = controller.state.fresh_host.clone().unwrap();
        replacement.host_generation = 2;
        controller.register_fresh_host(replacement).unwrap();
        assert!(
            controller
                .begin_fresh_wait(&id("runtime-1"), &id("host-1"), 2)
                .is_err()
        );
        controller.end_fresh_wait();
        let second = controller
            .begin_fresh_wait(&id("runtime-1"), &id("host-1"), 2)
            .unwrap();
        drop(first);
        assert!(
            controller
                .capability_snapshot()
                .unwrap()
                .fresh_host
                .unwrap()
                .available
        );
        let owner = std::sync::Mutex::new(controller);
        let held = owner.lock().unwrap();
        drop(second);
        assert!(
            !held
                .capability_snapshot()
                .unwrap()
                .fresh_host
                .unwrap()
                .available
        );
    }

    #[test]
    fn inventory_revision_allocation_reads_legacy_state_and_fails_closed_on_exhaustion() {
        let directory = TestDirectory::new();
        let original = controller(&directory);
        let root = directory.path().join("controller");
        drop(original);
        let path = root.join("controller-state.json");
        let mut legacy: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        legacy
            .as_object_mut()
            .unwrap()
            .remove("retiredProfileGeneration");
        std::fs::write(&path, serde_json::to_vec(&legacy).unwrap()).unwrap();
        let mut restored = RuntimeController::open(root.clone(), id("runtime-1"), quota()).unwrap();
        assert_eq!(restored.next_profile_generation().unwrap(), 2);
        restored.state.retired_profile_generation = u64::MAX;
        restored.store.save(&restored.state).unwrap();
        drop(restored);
        let restored = RuntimeController::open(root, id("runtime-1"), quota()).unwrap();
        let before = std::fs::read(&path).unwrap();
        assert!(restored.next_profile_generation().is_err());
        assert_eq!(std::fs::read(path).unwrap(), before);
    }

    #[test]
    fn v1_durable_replay_keeps_nested_versions_and_digests() {
        let directory = TestDirectory::new();
        let mut controller = controller(&directory);
        let mut request = restart("v1-restart");
        request.contract_version = "1.0.0".to_owned();
        controller.state.contract_version = "1.0.0".to_owned();
        controller
            .state
            .profiles
            .get_mut(&id("profile-1"))
            .unwrap()
            .contract_version = "1.0.0".to_owned();
        controller.store.save(&controller.state).unwrap();
        let receipt = controller
            .handle(request.clone(), &mut FakeBackend::default())
            .unwrap();
        let receipt_digest = receipt.digest().unwrap();
        assert_eq!(receipt.contract_version, "1.0.0");
        drop(controller);
        let mut controller = RuntimeController::open(
            directory.path().join("controller"),
            id("runtime-1"),
            quota(),
        )
        .unwrap();
        let replay = controller
            .handle(request.clone(), &mut FakeBackend::default())
            .unwrap();
        assert_eq!(replay.digest().unwrap(), receipt_digest);
        assert_eq!(
            controller
                .profile(&id("profile-1"))
                .unwrap()
                .contract_version,
            "1.0.0"
        );
        request.contract_version = "2.0.0".to_owned();
        assert_eq!(
            controller
                .handle(request, &mut FakeBackend::default())
                .unwrap()
                .error_code,
            Some(RuntimeControllerErrorCode::Conflict)
        );
    }

    #[test]
    fn fresh_reopen_repairs_intent_retry_and_completion_journal_boundaries() {
        let directory = TestDirectory::new();
        let root = directory.path().join("fresh");
        let (mut controller, _lease) = fresh_controller(&directory);
        controller.fault_point = Some(RuntimeControllerFaultPoint::FreshStateSavedBeforeJournal);
        assert!(
            controller
                .handle_remote(fresh_create("create-1"), &mut FakeBackend::default())
                .is_err()
        );
        drop(controller);
        let mut controller =
            RuntimeController::open(root.clone(), id("runtime-1"), quota()).unwrap();
        assert_eq!(journal_events(&root).len(), 1);
        let first = fresh_claim(&mut controller);
        controller.finish_fresh_uncertain(&first.fence()).unwrap();
        let _reconnected = controller
            .begin_fresh_wait(&id("runtime-1"), &id("host-1"), 1)
            .unwrap();
        controller.fault_point = Some(RuntimeControllerFaultPoint::FreshStateSavedBeforeJournal);
        assert!(
            controller
                .handle_remote(
                    fresh_retry("create-1", "retry-2"),
                    &mut FakeBackend::default()
                )
                .is_err()
        );
        drop(controller);
        let mut controller =
            RuntimeController::open(root.clone(), id("runtime-1"), quota()).unwrap();
        assert_eq!(journal_events(&root).len(), 4);
        let second = fresh_claim(&mut controller);
        assert_eq!(second.attempt, 2);
        assert_eq!(
            second.environment_instance_id,
            first.environment_instance_id
        );
        let (profile, environment) = fresh_import(&second);
        controller.fault_point = Some(RuntimeControllerFaultPoint::FreshStateSavedBeforeJournal);
        assert!(
            controller
                .finish_fresh_created(&second.fence(), profile, environment)
                .is_err()
        );
        drop(controller);
        let controller = RuntimeController::open(root.clone(), id("runtime-1"), quota()).unwrap();
        assert_eq!(journal_events(&root).len(), 6);
        let receipt = controller
            .prepare_fresh_completion(&second.fence())
            .unwrap()
            .unwrap();
        assert_eq!(receipt.outcome, FreshOutcome::Created);
        assert!(controller.environment(&second.environment_id).is_some());
        assert!(controller.state.fresh_pending.is_none());
    }

    #[test]
    fn fresh_quota_and_registration_denials_never_dispatch() {
        let directory = TestDirectory::new();
        let (mut controller, _lease) = fresh_controller(&directory);
        controller.state.installation_quota = RuntimeControllerQuota {
            max_environments: 1,
            max_running_environments: 1,
        };
        controller.state.fresh_host.as_mut().unwrap().templates[0].project_quota =
            controller.state.installation_quota;
        let mut invalid = fresh_create("invalid");
        if let RuntimeControllerRemoteRequest::CreateFresh(create) = &mut invalid {
            create.host_generation = 2;
        }
        assert_eq!(
            run_fresh(&mut controller, invalid).error_code,
            Some(RuntimeControllerErrorCode::Registration)
        );
        assert!(journal_events(&directory.path().join("fresh")).is_empty());
        run_fresh(&mut controller, fresh_create("create-1"));
        let claim = fresh_claim(&mut controller);
        let (mut profile, environment) = fresh_import(&claim);
        profile.project_quota = controller.state.installation_quota;
        controller
            .finish_fresh_created(&claim.fence(), profile.clone(), environment.clone())
            .unwrap();
        let rejected_request = fresh_create("create-2");
        let rejected = run_fresh(&mut controller, rejected_request.clone());
        assert_eq!(rejected.error_code, Some(RuntimeControllerErrorCode::Quota));
        assert!(rejected.operation_id.is_none());
        assert!(
            !controller
                .state
                .fresh_creations
                .contains_key(&id("create-2"))
        );
        assert!(controller.state.fresh_pending.is_none());
        assert_eq!(controller.state.environments.len(), 1);
        assert_eq!(journal_events(&directory.path().join("fresh")).len(), 3);
        controller
            .unregister_imported_environment(
                &environment.runtime_id,
                &environment.project_id,
                &environment.environment_id,
                &profile.profile_id,
                profile.generation,
                environment.environment_generation,
            )
            .unwrap();
        // TC-CON-HOST-CONTROL-002: freeing capacity cannot turn a repeated
        // rejected intent into an admitted creation; the owner opens a new form.
        assert_eq!(run_fresh(&mut controller, rejected_request), rejected);
        assert!(controller.state.fresh_pending.is_none());
        assert_eq!(
            run_fresh(&mut controller, fresh_create("create-3")).outcome,
            FreshOutcome::Pending
        );
    }

    #[test]
    fn installation_quota_is_read_from_the_durable_controller_state() {
        let directory = TestDirectory::new();
        let root = directory.path().join("controller-quota");
        let configured = RuntimeControllerQuota {
            max_environments: 7,
            max_running_environments: 3,
        };
        let controller = RuntimeController::open(&root, id("runtime-quota"), configured).unwrap();
        assert_eq!(controller.installation_quota(), configured);
        drop(controller);

        let recovered = RuntimeController::open(root, id("runtime-quota"), configured).unwrap();
        assert_eq!(recovered.installation_quota(), configured);
    }

    #[test]
    fn capability_snapshot_is_derived_from_exact_durable_registration() {
        let directory = TestDirectory::new();
        let controller = controller(&directory);

        let snapshot = controller.capability_snapshot().unwrap();

        assert_eq!(snapshot.runtime_id, id("runtime-1"));
        assert_eq!(snapshot.installation_quota, quota());
        assert_eq!(snapshot.environments.len(), 1);
        assert_eq!(
            snapshot.environments[0],
            RuntimeControllerEnvironmentCapability {
                runtime_id: id("runtime-1"),
                project_id: id("project-1"),
                environment_id: id("env-project-1"),
                profile_id: id("profile-1"),
                profile_generation: 1,
                environment_generation: 1,
                app_server_process_generation: 1,
                running: true,
                restart_supported: true,
                delete_supported: false,
            }
        );
        assert!(snapshot.validate().is_ok());
    }

    #[test]
    fn stop_only_capability_survives_reopen_and_retained_stop() {
        let directory = TestDirectory::new();
        let root = directory.path().join("controller-stop-only");
        let profile = profile();
        let mut controller = RuntimeController::open(&root, id("runtime-1"), quota()).unwrap();
        controller
            .register_imported_environment(
                profile.clone(),
                RuntimeEnvironmentRecord {
                    runtime_id: profile.runtime_id.clone(),
                    project_id: profile.project_id.clone(),
                    environment_id: id("env-project-1"),
                    profile_id: profile.profile_id.clone(),
                    profile_generation: profile.generation,
                    environment_generation: 1,
                    app_server_process_generation: 1,
                    running: true,
                    restart_supported: false,
                    retained_workspace: true,
                    retained_codex_home: true,
                    ownership: ownership("env-project-1"),
                },
            )
            .unwrap();
        drop(controller);

        let mut reopened = RuntimeController::open(root, id("runtime-1"), quota()).unwrap();
        let capability = reopened.capability_snapshot().unwrap();
        assert_eq!(capability.environments.len(), 1);
        assert!(!capability.environments[0].restart_supported);

        let mut stop = restart("stop-only-retained-stop");
        stop.operation = RuntimeControllerOperation::StopEnvironment;
        stop.retain_state = Some(true);
        let mut backend = FakeBackend::default();
        let receipt = reopened.handle(stop, &mut backend).unwrap();
        assert_eq!(receipt.outcome, RuntimeControllerOutcome::StoppedRetained);
        assert_eq!(backend.stops, 1);
        assert_eq!(backend.restarts, 0);
        assert!(!reopened.capability_snapshot().unwrap().environments[0].restart_supported);
    }

    #[test]
    fn exact_unregistration_removes_only_environment_owned_controller_state() {
        let directory = TestDirectory::new();
        let mut controller = controller(&directory);
        let mut other_profile = profile();
        other_profile.profile_id = id("profile-2");
        other_profile.realization_digest = Digest::of_text("realization-2");
        controller
            .register_imported_environment(
                other_profile.clone(),
                imported_environment(&other_profile, "env-project-2"),
            )
            .unwrap();

        let mut request = restart("stop-before-unregister");
        request.operation = RuntimeControllerOperation::StopEnvironment;
        request.retain_state = Some(true);
        let mut backend = FakeBackend::default();
        controller.handle(request, &mut backend).unwrap();
        assert_eq!(controller.state.receipts.len(), 1);

        assert!(
            controller
                .unregister_imported_environment(
                    &id("runtime-1"),
                    &id("project-1"),
                    &id("env-project-1"),
                    &id("profile-1"),
                    1,
                    1,
                )
                .unwrap()
        );
        assert!(controller.environment(&id("env-project-1")).is_none());
        assert!(controller.profile(&id("profile-1")).is_none());
        assert!(controller.state.receipts.is_empty());
        assert!(controller.environment(&id("env-project-2")).is_some());
        assert_eq!(controller.profile(&id("profile-2")), Some(&other_profile));
        assert_eq!(controller.installation_quota(), quota());

        assert!(
            !controller
                .unregister_imported_environment(
                    &id("runtime-1"),
                    &id("project-1"),
                    &id("env-project-1"),
                    &id("profile-1"),
                    1,
                    1,
                )
                .unwrap()
        );
    }

    #[test]
    fn unregistration_rejects_stale_generation_and_pending_mutation() {
        let directory = TestDirectory::new();
        let mut controller = controller(&directory);
        assert!(
            controller
                .unregister_imported_environment(
                    &id("runtime-1"),
                    &id("project-1"),
                    &id("env-project-1"),
                    &id("profile-1"),
                    1,
                    2,
                )
                .is_err()
        );
        assert!(controller.environment(&id("env-project-1")).is_some());

        assert!(
            controller
                .unregister_imported_environment(
                    &id("runtime-1"),
                    &id("project-1"),
                    &id("env-project-1"),
                    &id("profile-1"),
                    2,
                    1,
                )
                .is_err()
        );
        assert!(controller.environment(&id("env-project-1")).is_some());

        assert!(
            controller
                .unregister_imported_environment(
                    &id("runtime-1"),
                    &id("project-1"),
                    &id("env-project-1"),
                    &id("profile-2"),
                    1,
                    1,
                )
                .is_err()
        );
        assert!(controller.environment(&id("env-project-1")).is_some());

        let request = restart("pending-unregister");
        controller.state.pending = Some(PendingMutation {
            operation_id: id("pending-unregister-operation"),
            request_digest: request.digest().unwrap(),
            request,
            delete: None,
            runtime_delete: None,
        });
        assert!(
            controller
                .unregister_imported_environment(
                    &id("runtime-1"),
                    &id("project-1"),
                    &id("env-project-1"),
                    &id("profile-1"),
                    1,
                    1,
                )
                .is_err()
        );
        assert!(controller.environment(&id("env-project-1")).is_some());
    }

    fn imported_environment(
        profile: &RegisteredEnvironmentProfile,
        environment_id: &str,
    ) -> RuntimeEnvironmentRecord {
        RuntimeEnvironmentRecord {
            runtime_id: profile.runtime_id.clone(),
            project_id: profile.project_id.clone(),
            environment_id: id(environment_id),
            profile_id: profile.profile_id.clone(),
            profile_generation: profile.generation,
            environment_generation: 1,
            app_server_process_generation: 1,
            running: true,
            restart_supported: true,
            retained_workspace: true,
            retained_codex_home: true,
            ownership: ownership(environment_id),
        }
    }

    fn restart_environment(environment_id: &str, key: &str) -> RuntimeControllerRequest {
        let mut request = restart(key);
        request.environment_id = id(environment_id);
        request
    }

    #[test]
    fn strict_request_shape_rejects_unknown_and_cross_operation_fields() {
        for field in [
            "projectLaunchProfile",
            "environmentInstance",
            "refOverride",
            "resourceOverride",
            "image",
            "mount",
            "sessionAuthorization",
            "creationNonce",
            "privateClientKey",
            "privateHostKey",
            "publicKeyOptions",
            "publicKeyComment",
            "command",
            "network",
            "device",
            "privilege",
            "manifest",
            "engineFlag",
            "purge",
        ] {
            let mut value = serde_json::to_value(restart("key-1")).unwrap();
            value[field] = serde_json::json!("must-not-cross");
            assert!(
                serde_json::from_value::<RuntimeControllerRequest>(value).is_err(),
                "forbidden field {field} entered the closed request"
            );
        }

        let mut invalid = restart("key-2");
        invalid.retain_state = Some(true);
        assert_eq!(
            invalid.validate().unwrap_err().code,
            RuntimeControllerErrorCode::Forbidden
        );
    }

    #[test]
    fn absent_environment_restart_fails_closed_without_backend_mutation() {
        let directory = TestDirectory::new();
        let mut controller = RuntimeController::open(
            directory.path().join("controller"),
            id("runtime-1"),
            quota(),
        )
        .unwrap();
        let mut backend = FakeBackend::default();
        let receipt = controller
            .handle(restart("unregistered"), &mut backend)
            .unwrap();
        assert_eq!(
            receipt.error_code,
            Some(RuntimeControllerErrorCode::Registration)
        );
        assert_eq!(backend.restarts, 0);
    }

    #[test]
    fn unsupported_restart_fails_forbidden_without_backend_mutation() {
        let directory = TestDirectory::new();
        let mut controller = controller(&directory);
        controller
            .state
            .environments
            .get_mut(&id("env-project-1"))
            .unwrap()
            .restart_supported = false;
        let mut backend = FakeBackend::default();

        let receipt = controller
            .handle(restart("restart-not-supported"), &mut backend)
            .unwrap();

        assert_eq!(receipt.outcome, RuntimeControllerOutcome::Failed);
        assert_eq!(
            receipt.error_code,
            Some(RuntimeControllerErrorCode::Forbidden)
        );
        assert_eq!(backend.restarts, 0);
    }

    #[test]
    fn absent_environment_observation_fails_closed_without_backend_access() {
        let directory = TestDirectory::new();
        let mut controller = RuntimeController::open(
            directory.path().join("controller"),
            id("runtime-1"),
            quota(),
        )
        .unwrap();
        let request = RuntimeControllerRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            operation: RuntimeControllerOperation::ObserveEnvironment,
            runtime_id: id("runtime-1"),
            project_id: None,
            environment_id: id("unregistered-environment"),
            profile_generation: None,
            expected_environment_generation: None,
            idempotency_key: id("observe-unregistered"),
            retain_state: None,
        };
        let mut backend = FakeBackend::default();

        let receipt = controller.handle(request, &mut backend).unwrap();

        assert_eq!(receipt.outcome, RuntimeControllerOutcome::Failed);
        assert_eq!(
            receipt.error_code,
            Some(RuntimeControllerErrorCode::Registration)
        );
        assert_eq!(backend.observes, 0);
    }

    #[test]
    fn duplicate_mutation_is_stable_and_changed_reuse_conflicts() {
        let directory = TestDirectory::new();
        let mut controller = controller(&directory);
        let mut backend = FakeBackend::default();
        let request = restart("key-1");
        let first = controller.handle(request.clone(), &mut backend).unwrap();
        let repeated = controller.handle(request, &mut backend).unwrap();
        assert_eq!(first, repeated);
        assert_eq!(backend.restarts, 1);

        let mut changed = restart("key-1");
        changed.profile_generation = Some(2);
        let conflict = controller.handle(changed, &mut backend).unwrap();
        assert_eq!(
            conflict.error_code,
            Some(RuntimeControllerErrorCode::Conflict)
        );
        assert_eq!(backend.restarts, 1);
    }

    #[test]
    fn only_the_exact_imported_environment_can_restart() {
        let directory = TestDirectory::new();
        let mut controller = controller(&directory);
        let mut backend = FakeBackend::default();

        let mut stale = restart("stale-profile");
        stale.profile_generation = Some(2);
        assert_eq!(
            controller.handle(stale, &mut backend).unwrap().error_code,
            Some(RuntimeControllerErrorCode::Registration)
        );

        let mut another = restart("another-environment");
        another.environment_id = id("environment-2");
        assert!(another.validate().is_ok());
        assert_eq!(
            controller.handle(another, &mut backend).unwrap().error_code,
            Some(RuntimeControllerErrorCode::Ownership)
        );
        assert_eq!(backend.restarts, 0);
    }

    #[test]
    fn local_import_accepts_only_an_exact_compute_successor() {
        let directory = TestDirectory::new();
        let mut controller = controller(&directory);
        let mut successor_profile = profile();
        successor_profile.generation = 2;
        successor_profile.realization_digest = Digest::of_text("replacement-realization");
        let mut successor = imported_environment(&successor_profile, "env-project-1");
        successor.environment_generation = 2;
        successor.app_server_process_generation = 2;
        successor.ownership = ownership("replacement-compute");

        assert!(
            controller
                .validate_imported_environment_registration(&successor_profile, &successor)
                .is_ok()
        );

        let mut jumped_process = successor.clone();
        jumped_process.app_server_process_generation = 3;
        assert!(
            controller
                .validate_imported_environment_registration(&successor_profile, &jumped_process,)
                .is_err()
        );

        let mut crossed_lineage = successor.clone();
        crossed_lineage.ownership.creation_nonce = id("other-nonce");
        assert!(
            controller
                .validate_imported_environment_registration(&successor_profile, &crossed_lineage,)
                .is_err()
        );

        controller
            .register_imported_environment(successor_profile, successor)
            .unwrap();
        let registered = controller.environment(&id("env-project-1")).unwrap();
        assert_eq!(registered.profile_generation, 2);
        assert_eq!(registered.environment_generation, 2);
        assert_eq!(registered.app_server_process_generation, 2);
    }

    #[test]
    fn same_project_environments_use_distinct_profiles_and_enforce_project_quota() {
        let directory = TestDirectory::new();
        let mut controller = RuntimeController::open(
            directory.path().join("controller"),
            id("runtime-1"),
            quota(),
        )
        .unwrap();
        let mut first_profile = profile();
        first_profile.project_quota = RuntimeControllerQuota {
            max_environments: 2,
            max_running_environments: 2,
        };
        let mut second_profile = first_profile.clone();
        second_profile.profile_id = id("profile-2");
        second_profile.realization_digest = Digest::of_text("realization-2");

        controller
            .register_imported_environment(
                first_profile.clone(),
                imported_environment(&first_profile, "environment-1"),
            )
            .unwrap();
        controller
            .register_imported_environment(
                second_profile.clone(),
                imported_environment(&second_profile, "environment-2"),
            )
            .unwrap();
        assert_eq!(
            controller
                .environment(&id("environment-1"))
                .unwrap()
                .profile_id,
            first_profile.profile_id
        );
        assert_eq!(
            controller
                .environment(&id("environment-2"))
                .unwrap()
                .profile_id,
            second_profile.profile_id
        );

        let mut third_profile = first_profile.clone();
        third_profile.profile_id = id("profile-3");
        third_profile.realization_digest = Digest::of_text("realization-3");
        assert!(
            controller
                .register_imported_environment(
                    third_profile.clone(),
                    imported_environment(&third_profile, "environment-3"),
                )
                .is_err()
        );

        let mut backend = FakeBackend::default();
        assert_eq!(
            controller
                .handle(
                    restart_environment("environment-1", "restart-environment-1"),
                    &mut backend,
                )
                .unwrap()
                .outcome,
            RuntimeControllerOutcome::Restarted
        );
        assert_eq!(
            controller
                .handle(
                    restart_environment("environment-2", "restart-environment-2"),
                    &mut backend,
                )
                .unwrap()
                .outcome,
            RuntimeControllerOutcome::Restarted
        );
        assert_eq!(backend.restarts, 2);
    }

    #[test]
    fn deferred_retained_admission_and_completion_preserve_replay_without_provider_calls() {
        for stop in [false, true] {
            let directory = TestDirectory::new();
            let mut controller = controller(&directory);
            let mut backend = FakeBackend::default();
            let mut request = restart("deferred-retained");
            if stop {
                request.operation = RuntimeControllerOperation::StopEnvironment;
                request.retain_state = Some(true);
            }
            for _ in 0..2 {
                assert!(
                    controller
                        .admit_retained_execution(request.clone(), &mut backend)
                        .unwrap()
                        .is_none()
                );
                assert_eq!(
                    (backend.observes, backend.stops, backend.restarts),
                    (0, 0, 0)
                );
            }
            let job = controller.pending_retained_execution().unwrap().unwrap();
            let mut crossed = job.clone();
            crossed.environment.ownership.creation_nonce = id("other-nonce");
            assert!(
                controller
                    .complete_retained_execution(
                        &crossed,
                        Err(RuntimeBackendFailure {
                            retryable: false,
                            may_have_mutated: false,
                        })
                    )
                    .is_err()
            );
            assert_eq!(
                controller.pending_retained_execution().unwrap(),
                Some(job.clone())
            );
            drop(controller);
            let mut controller = RuntimeController::open(
                directory.path().join("controller"),
                id("runtime-1"),
                quota(),
            )
            .unwrap();
            assert_eq!(
                controller.pending_retained_execution().unwrap(),
                Some(job.clone())
            );
            let observation = if stop {
                backend.stop_retained(&job.profile, &job.environment, &job.request)
            } else {
                backend.restart(&job.profile, &job.environment, &job.request)
            };
            let receipt = controller
                .complete_retained_execution(&job, observation)
                .unwrap();
            assert_eq!(
                receipt.outcome,
                if stop {
                    RuntimeControllerOutcome::StoppedRetained
                } else {
                    RuntimeControllerOutcome::Restarted
                }
            );
            assert!(controller.pending_retained_execution().unwrap().is_none());
            assert_eq!(
                controller
                    .admit_retained_execution(request, &mut backend)
                    .unwrap(),
                Some(receipt)
            );
            assert_eq!(backend.observes, 0);
            assert_eq!(backend.stops + backend.restarts, 1);
        }
    }

    #[test]
    fn deferred_retained_uncertainty_preserves_the_original_intent() {
        let directory = TestDirectory::new();
        let mut controller = controller(&directory);
        let mut backend = FakeBackend::default();
        let request = restart("deferred-uncertain");
        assert!(
            controller
                .admit_retained_execution(request.clone(), &mut backend)
                .unwrap()
                .is_none()
        );
        let job = controller.pending_retained_execution().unwrap().unwrap();
        let receipt = controller
            .complete_retained_execution(
                &job,
                Err(RuntimeBackendFailure {
                    retryable: true,
                    may_have_mutated: true,
                }),
            )
            .unwrap();
        assert_eq!(receipt.outcome, RuntimeControllerOutcome::Uncertain);
        assert_eq!(
            controller.pending_retained_execution().unwrap(),
            Some(job.clone())
        );
        let mut crossed = request.clone();
        crossed.environment_id = id("different-environment");
        assert_eq!(
            controller
                .admit_retained_execution(crossed, &mut backend)
                .unwrap()
                .unwrap()
                .error_code,
            Some(RuntimeControllerErrorCode::Conflict)
        );
        assert!(
            controller
                .admit_retained_execution(request, &mut backend)
                .unwrap()
                .is_none()
        );
        assert_eq!(
            (backend.observes, backend.stops, backend.restarts),
            (0, 0, 0)
        );
        let result = backend.restart(&job.profile, &job.environment, &job.request);
        assert_eq!(
            controller
                .complete_retained_execution(&job, result)
                .unwrap()
                .outcome,
            RuntimeControllerOutcome::Restarted
        );
    }

    #[test]
    fn retained_stop_and_restart_have_exact_generation_transitions() {
        let directory = TestDirectory::new();
        let mut controller = controller(&directory);
        let mut backend = FakeBackend::default();

        let stop = RuntimeControllerRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            operation: RuntimeControllerOperation::StopEnvironment,
            runtime_id: id("runtime-1"),
            project_id: Some(id("project-1")),
            environment_id: id("env-project-1"),
            profile_generation: Some(1),
            expected_environment_generation: Some(1),
            idempotency_key: id("stop-1"),
            retain_state: Some(true),
        };
        let stopped = controller.handle(stop, &mut backend).unwrap();
        assert_eq!(stopped.outcome, RuntimeControllerOutcome::StoppedRetained);
        assert_eq!(stopped.environment_generation, Some(1));
        assert_eq!(stopped.app_server_process_generation, Some(1));

        let restarted = controller
            .handle(restart("restart-1"), &mut backend)
            .unwrap();
        assert_eq!(restarted.outcome, RuntimeControllerOutcome::Restarted);
        assert_eq!(restarted.environment_generation, Some(2));
        assert_eq!(restarted.app_server_process_generation, Some(2));
    }

    #[test]
    fn restart_reconciliation_replays_only_an_unchanged_pre_intent_state() {
        let directory = TestDirectory::new();
        let root = directory.path().join("controller");
        let mut controller = controller(&directory);
        let mut backend = FakeBackend::default();
        let restart = restart("restart-unchanged");
        backend.uncertain_restart_without_mutation = true;
        backend.observe_unavailable = true;
        let uncertain = controller.handle(restart.clone(), &mut backend).unwrap();
        assert_eq!(
            uncertain.error_code,
            Some(RuntimeControllerErrorCode::Uncertain)
        );
        assert_eq!(backend.restarts, 1);
        drop(controller);

        backend.observe_unavailable = false;
        backend.uncertain_restart_without_mutation = false;
        backend.observation = Some(present(1, true, "env-project-1"));
        let mut recovered = RuntimeController::open(root, id("runtime-1"), quota()).unwrap();
        let restarted = recovered.handle(restart.clone(), &mut backend).unwrap();
        assert_eq!(restarted.outcome, RuntimeControllerOutcome::Restarted);
        assert_eq!(restarted.environment_generation, Some(2));
        assert_eq!(backend.restarts, 2);
        assert_eq!(recovered.handle(restart, &mut backend).unwrap(), restarted);
        assert_eq!(backend.restarts, 2);
        assert_eq!(
            recovered
                .environment(&id("env-project-1"))
                .unwrap()
                .environment_generation,
            2
        );
    }

    #[test]
    fn reopen_repairs_intent_missing_after_pending_state_publish() {
        let directory = TestDirectory::new();
        let root = directory.path().join("controller");
        let mut controller = controller(&directory);
        controller.fault_point = Some(RuntimeControllerFaultPoint::PendingSavedBeforeIntent);
        let request = restart("crash-before-intent");
        let mut backend = FakeBackend::default();

        assert!(controller.handle(request.clone(), &mut backend).is_err());
        assert_eq!(backend.restarts, 0);
        drop(controller);

        let mut recovered = RuntimeController::open(&root, id("runtime-1"), quota()).unwrap();
        let receipt = recovered.handle(request.clone(), &mut backend).unwrap();
        assert_eq!(receipt.outcome, RuntimeControllerOutcome::Failed);
        assert_eq!(backend.restarts, 0);
        assert_eq!(recovered.handle(request, &mut backend).unwrap(), receipt);
        drop(recovered);

        assert_one_complete_mutation_journal(&root);
    }

    #[test]
    fn reopen_does_not_duplicate_or_replay_a_durable_provider_observation() {
        let directory = TestDirectory::new();
        let root = directory.path().join("controller");
        let mut controller = controller(&directory);
        controller.fault_point =
            Some(RuntimeControllerFaultPoint::ProviderObservedBeforeFinalState);
        let request = restart("crash-after-provider-observed");
        let mut backend = FakeBackend::default();

        assert!(controller.handle(request.clone(), &mut backend).is_err());
        assert_eq!(backend.restarts, 1);
        drop(controller);

        let mut recovered = RuntimeController::open(&root, id("runtime-1"), quota()).unwrap();
        let receipt = recovered.handle(request.clone(), &mut backend).unwrap();
        assert_eq!(receipt.outcome, RuntimeControllerOutcome::Restarted);
        assert_eq!(backend.restarts, 1);
        assert_eq!(recovered.handle(request, &mut backend).unwrap(), receipt);
        drop(recovered);

        assert_one_complete_mutation_journal(&root);
    }

    #[test]
    fn unreconstructable_provider_receipt_fails_closed_after_reopen() {
        let directory = TestDirectory::new();
        let root = directory.path().join("controller");
        let mut controller = controller(&directory);
        controller.fault_point =
            Some(RuntimeControllerFaultPoint::ProviderObservedBeforeFinalState);
        let request = restart("crash-after-failed-provider-observation");
        let mut backend = FakeBackend {
            definite_restart_failure: true,
            ..FakeBackend::default()
        };

        assert!(controller.handle(request.clone(), &mut backend).is_err());
        assert_eq!(backend.restarts, 1);
        drop(controller);

        backend.definite_restart_failure = false;
        let mut recovered = RuntimeController::open(&root, id("runtime-1"), quota()).unwrap();
        let error = recovered.handle(request, &mut backend).unwrap_err();
        assert_eq!(
            error.code,
            crate::host_control::HostControlErrorCode::PartialState
        );
        assert_eq!(backend.restarts, 1);
        drop(recovered);

        let events = journal_events(&root);
        assert_eq!(events.len(), 2);
        assert!(matches!(events[0], JournalEvent::Intent { .. }));
        assert!(matches!(events[1], JournalEvent::ProviderObserved { .. }));
    }

    #[test]
    fn reopen_repairs_terminal_missing_after_final_state_publish() {
        let directory = TestDirectory::new();
        let root = directory.path().join("controller");
        let mut controller = controller(&directory);
        controller.fault_point = Some(RuntimeControllerFaultPoint::FinalStateSavedBeforeTerminal);
        let request = restart("crash-before-terminal");
        let mut backend = FakeBackend::default();

        assert!(controller.handle(request.clone(), &mut backend).is_err());
        assert_eq!(backend.restarts, 1);
        drop(controller);

        let mut recovered = RuntimeController::open(&root, id("runtime-1"), quota()).unwrap();
        let receipt = recovered.handle(request.clone(), &mut backend).unwrap();
        assert_eq!(receipt.outcome, RuntimeControllerOutcome::Restarted);
        assert_eq!(backend.restarts, 1);
        assert_eq!(recovered.handle(request, &mut backend).unwrap(), receipt);
        drop(recovered);

        assert_one_complete_mutation_journal(&root);
    }

    #[test]
    fn uncertain_restart_reconciles_after_reopen_without_duplicate_effect() {
        let directory = TestDirectory::new();
        let root = directory.path().join("controller");
        let mut controller = controller(&directory);
        let mut backend = FakeBackend {
            uncertain_restart_without_mutation: true,
            observe_unavailable: true,
            ..FakeBackend::default()
        };
        let request = restart("uncertain-1");
        let uncertain = controller.handle(request.clone(), &mut backend).unwrap();
        assert_eq!(
            uncertain.error_code,
            Some(RuntimeControllerErrorCode::Uncertain)
        );
        assert_eq!(backend.restarts, 1);
        drop(controller);

        backend.observe_unavailable = false;
        backend.uncertain_restart_without_mutation = false;
        backend.observation = Some(present(1, true, "env-project-1"));
        let mut recovered = RuntimeController::open(root, id("runtime-1"), quota()).unwrap();
        let receipt = recovered.handle(request, &mut backend).unwrap();
        assert_eq!(receipt.outcome, RuntimeControllerOutcome::Restarted);
        assert_eq!(backend.restarts, 2);
    }

    #[test]
    fn foreign_observation_never_resolves_a_pending_restart() {
        let directory = TestDirectory::new();
        let mut controller = controller(&directory);
        let mut backend = FakeBackend {
            uncertain_restart_without_mutation: true,
            observe_unavailable: true,
            ..FakeBackend::default()
        };
        let request = restart("foreign-1");
        controller.handle(request.clone(), &mut backend).unwrap();
        backend.observe_unavailable = false;
        backend.observation = Some(present(1, true, "foreign-compute"));

        let rejected = controller.handle(request, &mut backend).unwrap();
        assert_eq!(
            rejected.error_code,
            Some(RuntimeControllerErrorCode::Ownership)
        );
        assert_eq!(
            controller
                .environment(&id("env-project-1"))
                .unwrap()
                .ownership,
            ownership("env-project-1")
        );
        assert_eq!(backend.restarts, 1);
    }

    #[test]
    fn interrupted_state_replace_restores_the_last_complete_snapshot() {
        let directory = TestDirectory::new();
        let root = directory.path().join("controller");
        let controller = controller(&directory);
        drop(controller);
        let state = root.join("controller-state.json");
        fs::rename(&state, root.join("controller-state.json.previous")).unwrap();
        fs::write(root.join("controller-state.json.new"), b"partial").unwrap();
        let recovered = RuntimeController::open(root, id("runtime-1"), quota()).unwrap();
        assert!(recovered.profile(&id("profile-1")).is_some());
    }
}
