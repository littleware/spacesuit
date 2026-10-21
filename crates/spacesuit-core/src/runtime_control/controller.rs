use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use crate::{
    configuration::Digest,
    host_control::{
        HostControlError, Id, JournalEvent, ProviderDisposition, TerminalDisposition,
        require_exact_ownership, require_same_ownership_lineage,
    },
};

use super::{
    CreateFreshRequest, DeleteClaim, DeleteClaimFence, DeleteHostResult, FreshClaim,
    FreshClaimFence, FreshHostRegistration, FreshOutcome, FreshReceipt, FreshReceiptOperation,
    RegisteredEnvironmentProfile, RuntimeBackend, RuntimeBackendFailure, RuntimeConnectionFacts,
    RuntimeControllerCapabilitySnapshot, RuntimeControllerEnvironmentCapability,
    RuntimeControllerError, RuntimeControllerErrorCode, RuntimeControllerOperation,
    RuntimeControllerOutcome, RuntimeControllerQuota, RuntimeControllerReceipt,
    RuntimeControllerRemoteReceipt, RuntimeControllerRemoteRequest, RuntimeControllerRequest,
    RuntimeEnvironmentObservation, RuntimeEnvironmentRecord, RuntimeProjectLaunchMode,
    contract::RUNTIME_CONTROLLER_CONTRACT_VERSION,
    store::{
        DurableControllerState, FreshCreation, MutationJournalProgress, PendingDelete,
        PendingMutation, RuntimeControllerStore, StoredFreshReceipt, StoredReceipt,
    },
};

pub struct RuntimeController {
    store: RuntimeControllerStore,
    state: DurableControllerState,
    fresh_wait: Option<(Id, u64, Arc<AtomicBool>, bool)>,
    #[cfg(test)]
    fault_point: Option<RuntimeControllerFaultPoint>,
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
        Ok(Self {
            store,
            state,
            fresh_wait: None,
            #[cfg(test)]
            fault_point: None,
        })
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
        self.save_registration(profile, environment)
    }

    /// Complete provider facts already committed for this admitted launch.
    /// Registration does not settle the launch or assert client readiness.
    pub fn reconcile_runtime_launch_registration(
        &mut self,
        key: &Id,
        profile: RegisteredEnvironmentProfile,
        environment: RuntimeEnvironmentRecord,
    ) -> Result<(), HostControlError> {
        let creation = self
            .state
            .fresh_pending
            .as_ref()
            .filter(|pending| *pending == key)
            .and_then(|key| self.state.fresh_creations.get(key))
            .filter(|creation| creation.native_claim.is_none())
            .ok_or_else(|| {
                HostControlError::invalid("runtime launch has no matching reservation")
            })?;
        if environment.environment_id != creation.environment_id()?
            || profile.project_id != creation.request.project_id
        {
            return Err(HostControlError::invalid(
                "runtime launch registration crosses its reservation",
            ));
        }
        self.validate_registration(&profile, &environment)?;
        self.save_registration(profile, environment)
    }

    fn save_registration(
        &mut self,
        profile: RegisteredEnvironmentProfile,
        environment: RuntimeEnvironmentRecord,
    ) -> Result<(), HostControlError> {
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
            stored.receipt.environment_id != *environment_id || stored.delete_fence.is_some()
        });
        if let Some(delete) = next
            .pending
            .as_mut()
            .and_then(|pending| pending.delete.as_mut())
        {
            delete.registration_removed = true;
        }
        let receipts_removed = next.receipts.len() != receipt_count;
        let changed = environment_removed || profile_removed || receipts_removed;
        if changed {
            self.store.save(&next)?;
            self.state = next;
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
                    creation.claimed
                        && creation.native_claim.as_ref().is_some_and(|claim| {
                            &claim.runtime_id == runtime
                                && &claim.host_id == host
                                && claim.host_generation == generation
                        })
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

    fn fresh_wait_matches(&self, host: &Id, generation: u64) -> bool {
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
        environment_id: &Id,
        project: &super::RuntimeProjectCapability,
        occupied: bool,
    ) -> Result<(RuntimeControllerQuota, Option<(Id, u64)>), RuntimeControllerErrorCode> {
        if project.validate().is_err()
            || project.project_id != request.project_id
            || project.template_id != request.template_id
            || project.template_revision != request.template_revision
            || project.project_quota.max_environments
                > self.state.installation_quota.max_environments
            || project.project_quota.max_running_environments
                > self.state.installation_quota.max_running_environments
        {
            return Err(RuntimeControllerErrorCode::Registration);
        }
        let native_host = match project.launch_mode {
            RuntimeProjectLaunchMode::Runtime if project.available => None,
            RuntimeProjectLaunchMode::Runtime => {
                return Err(RuntimeControllerErrorCode::Registration);
            }
            RuntimeProjectLaunchMode::NativeStrong => {
                let host = self
                    .state
                    .fresh_host
                    .as_ref()
                    .filter(|host| {
                        !self.state.fresh_revoked
                            && self.fresh_wait_matches(&host.host_id, host.host_generation)
                            && host.templates.iter().any(|template| {
                                template.project_id == request.project_id
                                    && template.template_id == request.template_id
                                    && template.template_revision == request.template_revision
                            })
                    })
                    .ok_or(RuntimeControllerErrorCode::Registration)?;
                Some((host.host_id.clone(), host.host_generation))
            }
        };
        if occupied || self.state.pending.is_some() {
            return Err(RuntimeControllerErrorCode::Conflict);
        }
        if let Some(key) = &self.state.fresh_pending {
            let pending = &self.state.fresh_creations[key];
            if project.launch_mode != RuntimeProjectLaunchMode::Runtime
                || pending.native_claim.is_some()
                || pending.request.project_id != request.project_id
                || pending.environment_id().ok().as_ref() != Some(environment_id)
                || !self
                    .fresh_receipt(key)
                    .is_ok_and(|receipt| receipt.outcome == FreshOutcome::Uncertain)
            {
                return Err(RuntimeControllerErrorCode::Conflict);
            }
        }
        if self
            .state
            .environments
            .get(environment_id)
            .is_some_and(|environment| environment.project_id != request.project_id)
        {
            return Err(RuntimeControllerErrorCode::Ownership);
        }
        let other_environments = || {
            self.state
                .environments
                .values()
                .filter(|environment| &environment.environment_id != environment_id)
        };
        if other_environments().count() >= self.state.installation_quota.max_environments as usize
            || other_environments().filter(|env| env.running).count()
                >= self.state.installation_quota.max_running_environments as usize
            || other_environments()
                .filter(|env| env.project_id == request.project_id)
                .count()
                >= project.project_quota.max_environments as usize
            || other_environments()
                .filter(|env| env.project_id == request.project_id && env.running)
                .count()
                >= project.project_quota.max_running_environments as usize
        {
            return Err(RuntimeControllerErrorCode::Quota);
        }
        Ok((project.project_quota, native_host))
    }

    pub fn handle_remote<B: RuntimeBackend>(
        &mut self,
        request: RuntimeControllerRemoteRequest,
        backend: &mut B,
    ) -> Result<RuntimeControllerRemoteReceipt, HostControlError> {
        request.validate()?;
        let create = match request {
            RuntimeControllerRemoteRequest::Retained(request) => {
                return self
                    .handle(request, backend)
                    .map(RuntimeControllerRemoteReceipt::Retained);
            }
            RuntimeControllerRemoteRequest::CreateFresh(create) => create,
        };
        let instance = create.session_name.clone().unwrap_or_default();
        let project = backend.registered_project(&create.runtime_id, &create.project_id);
        self.admit_creation(create, instance, None, None, project, backend)
    }

    /// Private administration has already validated and captured these inputs.
    /// Native and remote requests share the same admission and launch machinery.
    pub fn handle_prepared_launch<B: RuntimeBackend>(
        &mut self,
        request: CreateFreshRequest,
        instance: crate::environment::EnvironmentInstanceId,
        input_digest: Digest,
        recreate_request: Option<RuntimeControllerRequest>,
        project: super::RuntimeProjectCapability,
        backend: &mut B,
    ) -> Result<RuntimeControllerRemoteReceipt, HostControlError> {
        RuntimeControllerRemoteRequest::CreateFresh(request.clone()).validate()?;
        if project.launch_mode != RuntimeProjectLaunchMode::Runtime {
            return Err(HostControlError::invalid(
                "prepared launch requires runtime-owned networking",
            ));
        }
        self.admit_creation(
            request,
            instance,
            Some(input_digest),
            recreate_request,
            Ok(project),
            backend,
        )
    }

    fn admit_creation<B: RuntimeBackend>(
        &mut self,
        create: CreateFreshRequest,
        environment_instance: crate::environment::EnvironmentInstanceId,
        prepared_input_digest: Option<Digest>,
        recreate_request: Option<RuntimeControllerRequest>,
        project: Result<super::RuntimeProjectCapability, HostControlError>,
        backend: &mut B,
    ) -> Result<RuntimeControllerRemoteReceipt, HostControlError> {
        if create.runtime_id != self.state.runtime_id {
            return Err(HostControlError::invalid(
                "Fresh request targets another runtime",
            ));
        }
        let mut creation = FreshCreation {
            request: create.clone(),
            recreate_request,
            environment_instance,
            prepared_input_digest,
            project_quota: self.state.installation_quota,
            native_claim: None,
            claimed: false,
        };
        let digest = creation.digest()?;
        if let Some(stored) = self.state.fresh_receipts.get(&create.idempotency_key) {
            return if stored.request_digest == digest {
                Ok(stored.receipt.clone())
            } else {
                Ok(Self::fresh_rejection(
                    &create,
                    RuntimeControllerErrorCode::Conflict,
                ))
            };
        }
        if self.state.receipts.contains_key(&create.idempotency_key) {
            return Ok(Self::fresh_rejection(
                &create,
                RuntimeControllerErrorCode::Conflict,
            ));
        }
        if !self.state.has_capacity_for_receipt(&create.idempotency_key) {
            return Ok(Self::fresh_rejection(
                &create,
                RuntimeControllerErrorCode::Quota,
            ));
        }
        let environment_id = creation.environment_id()?;
        let occupied = creation.prepared_input_digest.is_none()
            && (self.state.environments.contains_key(&environment_id)
                || self
                    .state
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.request.environment_id == environment_id)
                || self.state.fresh_pending.as_ref().is_some_and(|key| {
                    self.state.fresh_creations[key]
                        .environment_id()
                        .ok()
                        .as_ref()
                        == Some(&environment_id)
                }));
        if self.state.pending.is_some() && !occupied {
            let _ = self.reconcile_pending(backend)?;
        }
        let admission = project
            .map_err(|_| RuntimeControllerErrorCode::Registration)
            .and_then(|project| {
                if let Some(request) = &creation.recreate_request {
                    request.validate().map_err(|error| error.code)?;
                    if request.operation != RuntimeControllerOperation::RecreateEnvironment
                        || request.runtime_id != create.runtime_id
                        || request.project_id.as_ref() != Some(&create.project_id)
                        || request.idempotency_key != create.idempotency_key
                        || creation
                            .environment_id()
                            .map_err(|_| RuntimeControllerErrorCode::Ownership)?
                            != request.environment_id
                    {
                        return Err(RuntimeControllerErrorCode::Forbidden);
                    }
                    self.admit_mutation(request).map_err(|error| error.code)?;
                }
                self.admit_fresh(&create, &environment_id, &project, occupied)
            });
        let (project_quota, native_host) = match admission {
            Ok(admission) => admission,
            Err(error) => {
                let mut rejection = Self::fresh_rejection(&create, error);
                if occupied
                    && error == RuntimeControllerErrorCode::Conflict
                    && let RuntimeControllerRemoteReceipt::Fresh(receipt) = &mut rejection
                {
                    receipt.diagnostic = Some(format!(
                        "Session '{}' already exists.",
                        creation.environment_instance.as_str()
                    ));
                }
                return self.store_fresh_reply(self.state.clone(), digest, rejection);
            }
        };
        // Save the new reservation atomically before closing the old uncertain
        // operation. The same environment remains charged throughout recovery.
        self.store
            .ensure_append_capacity(if self.state.fresh_pending.is_some() {
                5
            } else {
                3
            })?;
        creation.project_quota = project_quota;
        if let Some((host_id, host_generation)) = native_host {
            creation.native_claim = Some(FreshClaim {
                operation_id: creation.operation_id()?,
                request_digest: digest.clone(),
                runtime_id: create.runtime_id.clone(),
                host_id,
                host_generation,
                creation_idempotency_key: create.idempotency_key.clone(),
                project_id: create.project_id.clone(),
                template_id: create.template_id.clone(),
                template_revision: create.template_revision.clone(),
                environment_instance_id: creation.environment_instance.clone(),
                environment_id: creation.environment_id()?,
                source_ref: create.source_ref.clone(),
            });
        }
        let receipt = fresh_snapshot(&creation)?;
        let mut next = self.state.clone();
        next.fresh_pending = Some(create.idempotency_key.clone());
        next.fresh_creations
            .insert(create.idempotency_key, creation);
        self.store_fresh_reply(
            next,
            digest,
            RuntimeControllerRemoteReceipt::Fresh(Box::new(receipt)),
        )
    }

    fn fresh_rejection(
        request: &CreateFreshRequest,
        code: RuntimeControllerErrorCode,
    ) -> RuntimeControllerRemoteReceipt {
        RuntimeControllerRemoteReceipt::Fresh(Box::new(FreshReceipt {
            diagnostic: None,
            contract_version: request.contract_version.clone(),
            operation: FreshReceiptOperation::Create,
            idempotency_key: request.idempotency_key.clone(),
            runtime_id: request.runtime_id.clone(),
            project_id: request.project_id.clone(),
            outcome: FreshOutcome::Failed,
            creation_idempotency_key: request.idempotency_key.clone(),
            operation_id: None,
            environment_id: None,
            profile_id: None,
            profile_generation: None,
            environment_generation: None,
            app_server_process_generation: None,
            ownership_fingerprint: None,
            connection: None,
            error_code: Some(code),
            retryable: Some(code == RuntimeControllerErrorCode::Quota),
        }))
    }

    fn save_fresh_state(&mut self, next: DurableControllerState) -> Result<(), HostControlError> {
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

    pub fn fresh_receipt(&self, key: &Id) -> Result<&FreshReceipt, HostControlError> {
        match self
            .state
            .fresh_receipts
            .get(key)
            .map(|stored| &stored.receipt)
        {
            Some(RuntimeControllerRemoteReceipt::Fresh(receipt)) => Ok(receipt),
            _ => Err(HostControlError::invalid(
                "Fresh operation receipt is missing",
            )),
        }
    }

    /// Read the original recreate result before looking at mutable environment inputs.
    pub fn recreation_receipt(
        &self,
        request: &RuntimeControllerRequest,
    ) -> Result<Option<RuntimeControllerReceipt>, HostControlError> {
        let Some(creation) = self.state.fresh_creations.get(&request.idempotency_key) else {
            return Ok(None);
        };
        if creation.recreate_request.as_ref() != Some(request) {
            return validated_failure(
                request,
                RuntimeControllerError::new(RuntimeControllerErrorCode::Conflict, false),
            )
            .map(Some);
        }
        self.fresh_receipt(&request.idempotency_key)?
            .for_recreation(request)
            .map(Some)
    }

    /// A committed status view; reading it never performs provider work.
    pub fn pending_launch_receipt(&self) -> Option<&FreshReceipt> {
        self.state
            .fresh_pending
            .as_ref()
            .and_then(|key| self.fresh_receipt(key).ok())
    }

    /// The unfinished environment remains selectable while its Delete is pending.
    pub fn unfinished_runtime_launch(
        &self,
    ) -> Option<(FreshReceipt, crate::environment::EnvironmentInstanceId)> {
        let key = self.state.fresh_pending.as_ref().or_else(|| {
            self.state
                .pending
                .as_ref()?
                .request
                .creation_idempotency_key
                .as_ref()
        })?;
        let creation = self.state.fresh_creations.get(key)?;
        if creation.native_claim.is_some() {
            return None;
        }
        Some((
            self.fresh_receipt(key).ok()?.clone(),
            creation.environment_instance.clone(),
        ))
    }

    pub fn pending_creation_removal(&self) -> Option<&RuntimeControllerRequest> {
        self.state
            .pending
            .as_ref()
            .map(|pending| &pending.request)
            .filter(|request| request.creation_idempotency_key.is_some())
    }

    pub fn runtime_launch_attempts(
        &self,
        project: &Id,
        instance: &crate::environment::EnvironmentInstanceId,
    ) -> Vec<CreateFreshRequest> {
        self.state
            .fresh_creations
            .values()
            .filter(|attempt| {
                attempt.native_claim.is_none()
                    && &attempt.request.project_id == project
                    && &attempt.environment_instance == instance
            })
            .map(|attempt| attempt.request.clone())
            .collect()
    }

    /// Default-allow creation runs in this Controller's existing execution loop.
    /// Native claims are reserved for the strong-network worker.
    pub fn pending_runtime_launch(
        &self,
    ) -> Result<
        Option<(
            CreateFreshRequest,
            crate::environment::EnvironmentInstanceId,
            Option<Digest>,
        )>,
        HostControlError,
    > {
        let Some(key) = &self.state.fresh_pending else {
            return Ok(None);
        };
        let creation = &self.state.fresh_creations[key];
        if creation.native_claim.is_some()
            || self.fresh_receipt(key)?.outcome != FreshOutcome::Pending
        {
            return Ok(None);
        }
        Ok(Some((
            creation.request.clone(),
            creation.environment_instance.clone(),
            creation.prepared_input_digest.clone(),
        )))
    }

    pub fn native_host_available(&self, runtime: &Id, host: &Id, generation: u64) -> bool {
        self.match_fresh_host(runtime, host, generation).is_ok()
            && !self.state.fresh_revoked
            && self.fresh_wait_matches(host, generation)
    }

    pub fn project_native_host_available(&self, project: &Id) -> bool {
        self.state.fresh_host.as_ref().is_some_and(|host| {
            host.templates
                .iter()
                .any(|template| &template.project_id == project)
                && self.native_host_available(&host.runtime_id, &host.host_id, host.host_generation)
        })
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
        let creation = &self.state.fresh_creations[key];
        let Some(claim) = &creation.native_claim else {
            return Ok(None);
        };
        if &claim.runtime_id != runtime
            || &claim.host_id != host
            || claim.host_generation != generation
        {
            return Err(HostControlError::invalid(
                "Fresh claim targets another worker",
            ));
        }
        if self.fresh_receipt(key)?.outcome == FreshOutcome::Uncertain {
            return Ok(None);
        }
        if !creation.claimed && !self.native_host_available(runtime, host, generation) {
            return Ok(None);
        }
        let claim = claim.clone();
        let mut next = self.state.clone();
        next.fresh_creations
            .get_mut(key)
            .expect("pending creation")
            .claimed = true;
        self.save_fresh_state(next)?;
        Ok(Some(claim))
    }

    pub fn fresh_claim_for_completion(
        &self,
        fence: &FreshClaimFence,
    ) -> Result<FreshClaim, HostControlError> {
        self.state
            .fresh_creations
            .values()
            .filter(|creation| creation.claimed)
            .filter_map(|creation| creation.native_claim.as_ref())
            .find(|claim| claim.fence() == *fence)
            .cloned()
            .ok_or_else(|| HostControlError::invalid("Fresh completion fence does not match"))
    }

    fn prepare_launch_completion(
        &self,
        key: &Id,
    ) -> Result<Option<FreshReceipt>, HostControlError> {
        let receipt = self.fresh_receipt(key)?;
        if !matches!(
            receipt.outcome,
            FreshOutcome::Pending | FreshOutcome::Uncertain
        ) {
            return Ok(Some(receipt.clone()));
        }
        if self.state.fresh_pending.as_ref() != Some(key) {
            return Err(HostControlError::invalid(
                "Fresh completion has no reservation",
            ));
        }
        Ok(None)
    }

    pub fn prepare_fresh_completion(
        &self,
        fence: &FreshClaimFence,
    ) -> Result<Option<FreshReceipt>, HostControlError> {
        self.prepare_launch_completion(
            &self
                .fresh_claim_for_completion(fence)?
                .creation_idempotency_key,
        )
    }

    fn validate_launch_result(
        &self,
        key: &Id,
        profile: &RegisteredEnvironmentProfile,
        environment: &RuntimeEnvironmentRecord,
    ) -> Result<Option<FreshReceipt>, HostControlError> {
        let creation = self
            .state
            .fresh_creations
            .get(key)
            .ok_or_else(|| HostControlError::invalid("Fresh operation is unknown"))?;
        profile.validate()?;
        environment.validate()?;
        if profile.runtime_id != creation.request.runtime_id
            || profile.project_id != creation.request.project_id
            || environment.environment_id != creation.environment_id()?
            || environment.runtime_id != profile.runtime_id
            || environment.project_id != profile.project_id
            || environment.profile_id != profile.profile_id
            || environment.profile_generation != profile.generation
            || !environment.running
            || profile.project_quota != creation.project_quota
        {
            return Err(HostControlError::invalid(
                "Fresh result crosses its reserved identity",
            ));
        }
        if let Some(receipt) = self.prepare_launch_completion(key)? {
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
                    "Fresh repeated completion changed its result",
                ));
            }
            return Ok(Some(receipt));
        }
        self.validate_registration(profile, environment)?;
        Ok(None)
    }

    pub fn validate_fresh_import(
        &self,
        fence: &FreshClaimFence,
        profile: &RegisteredEnvironmentProfile,
        environment: &RuntimeEnvironmentRecord,
    ) -> Result<Option<FreshReceipt>, HostControlError> {
        self.validate_launch_result(
            &self
                .fresh_claim_for_completion(fence)?
                .creation_idempotency_key,
            profile,
            environment,
        )
    }

    pub fn runtime_launch_receipt(
        &self,
        key: &Id,
        profile: &RegisteredEnvironmentProfile,
        environment: &RuntimeEnvironmentRecord,
        connection: RuntimeConnectionFacts,
    ) -> Result<FreshReceipt, HostControlError> {
        if let Some(receipt) = self.validate_launch_result(key, profile, environment)? {
            return Ok(receipt);
        }
        connection.validate()?;
        let mut receipt = fresh_snapshot(&self.state.fresh_creations[key])?;
        receipt.outcome = FreshOutcome::Created;
        receipt.profile_id = Some(profile.profile_id.clone());
        receipt.profile_generation = Some(profile.generation);
        receipt.environment_generation = Some(environment.environment_generation);
        receipt.app_server_process_generation = Some(environment.app_server_process_generation);
        receipt.ownership_fingerprint = Some(environment.ownership_fingerprint()?);
        receipt.connection = Some(connection);
        Ok(receipt)
    }

    pub fn finish_runtime_launch(
        &mut self,
        key: &Id,
        profile: RegisteredEnvironmentProfile,
        environment: RuntimeEnvironmentRecord,
        connection: RuntimeConnectionFacts,
    ) -> Result<FreshReceipt, HostControlError> {
        if let Some(receipt) = self.validate_launch_result(key, &profile, &environment)? {
            return Ok(receipt);
        }
        let receipt = self.runtime_launch_receipt(key, &profile, &environment, connection)?;
        let mut next = self.state.clone();
        next.profiles.insert(profile.profile_id.clone(), profile);
        next.environments
            .insert(environment.environment_id.clone(), environment);
        self.settle_fresh(next, receipt)
    }

    pub fn finish_fresh_created(
        &mut self,
        fence: &FreshClaimFence,
        profile: RegisteredEnvironmentProfile,
        environment: RuntimeEnvironmentRecord,
        connection: RuntimeConnectionFacts,
    ) -> Result<FreshReceipt, HostControlError> {
        let claim = self.fresh_claim_for_completion(fence)?;
        self.finish_runtime_launch(
            &claim.creation_idempotency_key,
            profile,
            environment,
            connection,
        )
    }

    pub fn finish_runtime_launch_failure(
        &mut self,
        key: &Id,
        code: RuntimeControllerErrorCode,
        uncertain: bool,
        diagnostic: Option<String>,
    ) -> Result<FreshReceipt, HostControlError> {
        if let Some(receipt) = self.prepare_launch_completion(key)? {
            return Ok(receipt);
        }
        if !uncertain && code == RuntimeControllerErrorCode::Uncertain {
            return Err(HostControlError::invalid(
                "no-effect cannot assert uncertainty",
            ));
        }
        let creation = &self.state.fresh_creations[key];
        let mut receipt = fresh_snapshot(creation)?;
        receipt.outcome = if uncertain {
            FreshOutcome::Uncertain
        } else {
            FreshOutcome::Failed
        };
        receipt.error_code = Some(if uncertain {
            RuntimeControllerErrorCode::Uncertain
        } else {
            code
        });
        receipt.retryable = Some(true);
        receipt.diagnostic = diagnostic;
        if uncertain {
            self.store_fresh_reply(
                self.state.clone(),
                creation.digest()?,
                RuntimeControllerRemoteReceipt::Fresh(Box::new(receipt.clone())),
            )?;
            Ok(receipt)
        } else {
            self.settle_fresh(self.state.clone(), receipt)
        }
    }

    pub fn finish_fresh_no_effect(
        &mut self,
        fence: &FreshClaimFence,
        code: RuntimeControllerErrorCode,
    ) -> Result<FreshReceipt, HostControlError> {
        let key = self
            .fresh_claim_for_completion(fence)?
            .creation_idempotency_key;
        self.finish_runtime_launch_failure(&key, code, false, None)
    }

    pub fn finish_fresh_uncertain(
        &mut self,
        fence: &FreshClaimFence,
    ) -> Result<FreshReceipt, HostControlError> {
        let key = self
            .fresh_claim_for_completion(fence)?
            .creation_idempotency_key;
        self.finish_runtime_launch_failure(&key, RuntimeControllerErrorCode::Uncertain, true, None)
    }

    fn settle_fresh(
        &mut self,
        mut next: DurableControllerState,
        receipt: FreshReceipt,
    ) -> Result<FreshReceipt, HostControlError> {
        let digest = self.state.fresh_receipts[&receipt.idempotency_key]
            .request_digest
            .clone();
        next.fresh_pending = None;
        self.store_fresh_reply(
            next,
            digest,
            RuntimeControllerRemoteReceipt::Fresh(Box::new(receipt.clone())),
        )?;
        Ok(receipt)
    }

    /// Returns the exact bounded lifecycle authority currently registered in
    /// durable Controller state. Every entry is re-bound to its profile before
    /// publication so corrupted or crossed state fails closed.
    pub fn capability_snapshot(
        &self,
    ) -> Result<RuntimeControllerCapabilitySnapshot, HostControlError> {
        self.state.validate()?;
        let unfinished_launch = self
            .unfinished_runtime_launch()
            .map(|(receipt, _)| receipt)
            .filter(|receipt| receipt.outcome != FreshOutcome::Created);
        let mut environments = Vec::with_capacity(self.state.environments.len());
        for environment in self.state.environments.values() {
            // The unfinished launch owns cleanup even when an earlier registration remains.
            if unfinished_launch.as_ref().is_some_and(|receipt| {
                receipt.environment_id.as_ref() == Some(&environment.environment_id)
            }) {
                continue;
            }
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
                delete_supported: self.delete_host_for(&environment.project_id).is_some(),
            });
        }
        let snapshot = RuntimeControllerCapabilitySnapshot {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            runtime_id: self.state.runtime_id.clone(),
            installation_quota: self.state.installation_quota,
            unfinished_launch,
            environments,
            projects: Vec::new(),
        };
        snapshot.validate()?;
        Ok(snapshot)
    }

    pub fn handle<B: RuntimeBackend>(
        &mut self,
        request: RuntimeControllerRequest,
        backend: &mut B,
    ) -> Result<RuntimeControllerReceipt, HostControlError> {
        self.handle_request(request, None, None, backend)
    }

    /// Resume an admitted normal stop after a crash or uncertain reply.
    pub fn pending_stop(&self) -> Option<&RuntimeControllerRequest> {
        self.state
            .pending
            .as_ref()
            .filter(|pending| {
                pending.request.operation == RuntimeControllerOperation::StopEnvironment
            })
            .map(|pending| &pending.request)
    }

    /// Existing attachments cannot cross an unfinished lifecycle operation.
    pub fn environment_has_pending_operation(&self, environment: &Id) -> bool {
        self.state
            .pending
            .as_ref()
            .is_some_and(|pending| &pending.request.environment_id == environment)
            || self
                .pending_launch_receipt()
                .is_some_and(|receipt| receipt.environment_id.as_ref() == Some(environment))
    }

    /// Private administration carries a confirmed, exact component selection.
    /// It shares mutation admission, resource checks and the existing journal.
    pub fn remove_components<B: RuntimeBackend>(
        &mut self,
        request: RuntimeControllerRequest,
        selection: crate::operations::DestructivePreview,
        backend: &mut B,
    ) -> Result<RuntimeControllerReceipt, HostControlError> {
        PendingMutation::digest_for(&request, Some(&selection), None)?;
        self.handle_request(request, Some(selection), None, backend)
    }

    pub fn pending_maintenance_input(&self) -> Option<&Id> {
        self.state
            .pending
            .as_ref()
            .filter(|pending| pending.prepared_input_digest.is_some())
            .map(|pending| &pending.request.idempotency_key)
    }

    pub fn completed_codex_update(
        &self,
        request: &RuntimeControllerRequest,
    ) -> Result<Option<RuntimeControllerReceipt>, HostControlError> {
        if request.operation != RuntimeControllerOperation::UpdateCodex {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let Some(stored) = self.state.receipts.get(&request.idempotency_key) else {
            return Ok(None);
        };
        if stored.request_digest != request.digest()? {
            return Err(HostControlError::provider_contract_mismatch());
        }
        Ok(Some(stored.receipt.clone()))
    }

    /// Bind privately captured maintenance input to the ordinary mutation journal.
    pub fn maintain<B: RuntimeBackend>(
        &mut self,
        request: RuntimeControllerRequest,
        input_digest: Digest,
        backend: &mut B,
    ) -> Result<RuntimeControllerReceipt, HostControlError> {
        self.handle_request(request, None, Some(input_digest), backend)
    }

    fn handle_request<B: RuntimeBackend>(
        &mut self,
        request: RuntimeControllerRequest,
        removal: Option<crate::operations::DestructivePreview>,
        prepared_input_digest: Option<Digest>,
        backend: &mut B,
    ) -> Result<RuntimeControllerReceipt, HostControlError> {
        if let Err(error) = request.validate() {
            return validated_failure(&request, error);
        }
        if request.runtime_id != self.state.runtime_id {
            return validated_failure(
                &request,
                RuntimeControllerError::new(RuntimeControllerErrorCode::Auth, false),
            );
        }
        if request.operation == RuntimeControllerOperation::RecreateEnvironment {
            return validated_failure(
                &request,
                RuntimeControllerError::new(RuntimeControllerErrorCode::Forbidden, false),
            );
        }
        if !request.is_mutation() {
            if self.state.pending.is_some() {
                let _ = self.reconcile_pending(backend)?;
            }
            return self.observe(&request, backend);
        }

        let request_digest = PendingMutation::digest_for(
            &request,
            removal.as_ref(),
            prepared_input_digest.as_ref(),
        )?;
        if let Some(stored) = self.state.receipts.get(&request.idempotency_key) {
            return if stored.request_digest == request_digest {
                Ok(stored.receipt.clone())
            } else {
                validated_failure(
                    &request,
                    RuntimeControllerError::new(RuntimeControllerErrorCode::Conflict, false),
                )
            };
        }

        if request.operation == RuntimeControllerOperation::UpdateCodex
            && prepared_input_digest.is_none()
        {
            return validated_failure(
                &request,
                RuntimeControllerError::new(RuntimeControllerErrorCode::Forbidden, false),
            );
        }

        if self
            .state
            .fresh_pending
            .as_ref()
            .is_some_and(|key| Some(key) != request.creation_idempotency_key.as_ref())
            || self
                .state
                .fresh_receipts
                .contains_key(&request.idempotency_key)
        {
            return validated_failure(
                &request,
                RuntimeControllerError::new(RuntimeControllerErrorCode::Conflict, false),
            );
        }

        if self.state.pending.is_some() {
            let _ = self.reconcile_pending(backend)?;
            if let Some(stored) = self.state.receipts.get(&request.idempotency_key) {
                return if stored.request_digest == request_digest {
                    Ok(stored.receipt.clone())
                } else {
                    validated_failure(
                        &request,
                        RuntimeControllerError::new(RuntimeControllerErrorCode::Conflict, false),
                    )
                };
            }
            if let Some(pending) = &self.state.pending {
                if pending.delete.is_some() && pending.request_digest == request_digest {
                    return delete_pending_receipt(pending);
                }
                return validated_failure(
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
            return validated_failure(
                &request,
                RuntimeControllerError::new(RuntimeControllerErrorCode::Quota, true),
            );
        }
        if let Some(key) = &request.creation_idempotency_key {
            if self.state.fresh_pending.as_ref() != Some(key)
                || removal.is_some()
                || prepared_input_digest.is_some()
                || self.state.creation_for_deletion(&request).is_err()
            {
                return validated_failure(
                    &request,
                    RuntimeControllerError::new(RuntimeControllerErrorCode::Conflict, false),
                );
            }
            self.record_mutation(PendingMutation {
                operation_id: operation_id(&request.digest()?)?,
                request_digest,
                request: request.clone(),
                removal: None,
                prepared_input_digest: None,
                delete: None,
            })?;
            return self.execute_creation_delete(&request, backend);
        }
        let (profile, recorded) = match self.admit_mutation(&request) {
            Ok(value) => value,
            Err(error) => return validated_failure(&request, error),
        };
        // Public operation IDs must not expose a digest of credential bytes.
        let operation_id = operation_id(&request.digest()?)?;
        let native_delete = request.operation == RuntimeControllerOperation::DeleteEnvironment
            && match backend.requires_native_delete(
                &profile,
                recorded.as_ref().expect("admitted Delete target"),
            ) {
                Ok(required) => required,
                Err(_) => {
                    return validated_failure(
                        &request,
                        RuntimeControllerError::new(RuntimeControllerErrorCode::Ownership, false),
                    );
                }
            };
        if native_delete && removal.is_some() {
            return validated_failure(
                &request,
                RuntimeControllerError::new(RuntimeControllerErrorCode::Forbidden, false),
            );
        }
        let delete = if native_delete {
            let Some(host) = self.delete_host_for(&profile.project_id) else {
                return validated_failure(
                    &request,
                    RuntimeControllerError::new(RuntimeControllerErrorCode::Forbidden, false),
                );
            };
            let fingerprint = match backend.registered_resource_set_fingerprint(
                &profile,
                recorded.as_ref().expect("admitted Delete target"),
            ) {
                Ok(value) => value,
                Err(_) => {
                    return validated_failure(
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
            removal,
            prepared_input_digest: prepared_input_digest.clone(),
            delete,
        };
        self.record_mutation(pending)?;

        if request.operation == RuntimeControllerOperation::DeleteEnvironment {
            if native_delete {
                return delete_pending_receipt(
                    self.state.pending.as_ref().expect("admitted Delete intent"),
                );
            }
            return self.execute_runtime_delete(
                &profile,
                recorded.as_ref().expect("admitted Delete target"),
                &request,
                backend,
            );
        }

        let result = match request.operation {
            RuntimeControllerOperation::StopEnvironment => backend.stop_retained(
                &profile,
                recorded
                    .as_ref()
                    .expect("admission requires a recorded stop target"),
                &request,
            ),
            RuntimeControllerOperation::StartEnvironment => backend.start(
                &profile,
                recorded
                    .as_ref()
                    .expect("admission requires a recorded start target"),
                &request,
            ),
            RuntimeControllerOperation::RestartEnvironment => backend.restart(
                &profile,
                recorded
                    .as_ref()
                    .expect("admission requires a recorded restart target"),
                &request,
            ),
            RuntimeControllerOperation::RefreshAuthentication
            | RuntimeControllerOperation::UpdateCodex
            | RuntimeControllerOperation::SyncGenerated => backend.maintain(
                &profile,
                recorded
                    .as_ref()
                    .expect("admission requires a maintenance target"),
                &request,
                prepared_input_digest.as_ref(),
            ),
            RuntimeControllerOperation::ObserveEnvironment
            | RuntimeControllerOperation::RecreateEnvironment
            | RuntimeControllerOperation::DeleteEnvironment => {
                unreachable!("observations return before mutation admission")
            }
        };
        match result {
            Ok(observation) => {
                self.finalize_observation(&request, &profile, recorded.as_ref(), observation)
            }
            Err(failure) if failure.may_have_mutated => {
                if let Some(receipt) = self.reconcile_pending(backend)? {
                    Ok(receipt)
                } else {
                    validated_failure(
                        &request,
                        RuntimeControllerError::new(RuntimeControllerErrorCode::Uncertain, true),
                    )
                }
            }
            Err(RuntimeBackendFailure { retryable, .. }) => {
                let receipt = RuntimeControllerReceipt::failed(
                    &request,
                    RuntimeControllerError::new(RuntimeControllerErrorCode::Runtime, retryable),
                );
                self.finalize(
                    receipt,
                    None,
                    ProviderDisposition::Failed,
                    TerminalDisposition::Failed,
                )
            }
        }
    }

    fn record_mutation(&mut self, pending: PendingMutation) -> Result<(), HostControlError> {
        self.store.ensure_append_capacity(
            if pending.request.creation_idempotency_key.is_some() {
                5
            } else {
                3
            },
        )?;
        let mut intended = self.state.clone();
        if let Some(key) = &pending.request.creation_idempotency_key {
            let stored = intended
                .fresh_receipts
                .get_mut(key)
                .ok_or_else(HostControlError::destructive_refused)?;
            let RuntimeControllerRemoteReceipt::Fresh(receipt) = &mut stored.receipt else {
                return Err(HostControlError::destructive_refused());
            };
            receipt.outcome = FreshOutcome::Uncertain;
            receipt.error_code = Some(RuntimeControllerErrorCode::Uncertain);
            receipt.retryable = Some(true);
            intended.fresh_pending = None;
        }
        intended.pending = Some(pending);
        self.store.save(&intended)?;
        self.state = intended;
        #[cfg(test)]
        self.trip_fault(RuntimeControllerFaultPoint::PendingSavedBeforeIntent)?;
        self.store.reconcile_journal(&self.state)
    }

    fn execute_creation_delete<B: RuntimeBackend>(
        &mut self,
        request: &RuntimeControllerRequest,
        backend: &mut B,
    ) -> Result<RuntimeControllerReceipt, HostControlError> {
        let creation = self.state.creation_for_deletion(request)?.clone();
        let attempts = self
            .runtime_launch_attempts(&creation.request.project_id, &creation.environment_instance);
        if let Err(failure) =
            backend.remove_creation(request, &creation.environment_instance, &attempts)
        {
            // Keep the admitted cleanup and ownership until absence is proven.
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
        let mut receipt = RuntimeControllerReceipt::failed(
            request,
            RuntimeControllerError::new(RuntimeControllerErrorCode::Uncertain, true),
        );
        receipt.outcome = RuntimeControllerOutcome::Deleted;
        receipt.error_code = None;
        receipt.retryable = None;
        receipt.running = Some(false);
        receipt.retained_workspace = Some(false);
        receipt.retained_codex_home = Some(false);
        receipt.validate_for_request(request)?;
        self.finalize(
            receipt,
            None,
            ProviderDisposition::Succeeded,
            TerminalDisposition::Succeeded,
        )
    }

    fn observe<B: RuntimeBackend>(
        &mut self,
        request: &RuntimeControllerRequest,
        backend: &mut B,
    ) -> Result<RuntimeControllerReceipt, HostControlError> {
        let Some(recorded) = self
            .state
            .environments
            .get(&request.environment_id)
            .cloned()
        else {
            return validated_failure(
                request,
                RuntimeControllerError::new(RuntimeControllerErrorCode::Registration, false),
            );
        };
        let Some(profile) = self.state.profiles.get(&recorded.profile_id).cloned() else {
            return validated_failure(
                request,
                RuntimeControllerError::new(RuntimeControllerErrorCode::Registration, false),
            );
        };
        let observation = match backend.observe(&profile, &request.environment_id, Some(&recorded))
        {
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
        self.accept_environment_observation(request, recorded, observation)
    }

    /// Accept the caller's provider result from this same operation. The caller
    /// binds it to the retained profile and environment before invoking this path.
    /// Pending lifecycle work still requires ordinary backend reconciliation.
    pub fn accept_observation(
        &mut self,
        request: &RuntimeControllerRequest,
        observation: RuntimeEnvironmentObservation,
    ) -> Result<RuntimeControllerReceipt, HostControlError> {
        if let Err(error) = request.validate() {
            return validated_failure(request, error);
        }
        if request.operation != RuntimeControllerOperation::ObserveEnvironment {
            return validated_failure(
                request,
                RuntimeControllerError::new(RuntimeControllerErrorCode::Forbidden, false),
            );
        }
        if request.runtime_id != self.state.runtime_id {
            return validated_failure(
                request,
                RuntimeControllerError::new(RuntimeControllerErrorCode::Auth, false),
            );
        }
        if self.environment_has_pending_operation(&request.environment_id) {
            return validated_failure(
                request,
                RuntimeControllerError::new(RuntimeControllerErrorCode::Conflict, false),
            );
        }
        let Some(recorded) = self
            .state
            .environments
            .get(&request.environment_id)
            .filter(|recorded| self.state.profiles.contains_key(&recorded.profile_id))
            .cloned()
        else {
            return validated_failure(
                request,
                RuntimeControllerError::new(RuntimeControllerErrorCode::Registration, false),
            );
        };
        self.accept_environment_observation(request, recorded, observation)
    }

    fn accept_environment_observation(
        &mut self,
        request: &RuntimeControllerRequest,
        recorded: RuntimeEnvironmentRecord,
        observation: RuntimeEnvironmentObservation,
    ) -> Result<RuntimeControllerReceipt, HostControlError> {
        if observation == RuntimeEnvironmentObservation::Absent {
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
        let mut observed = recorded;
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
            RuntimeControllerOperation::StartEnvironment
            | RuntimeControllerOperation::StopEnvironment
            | RuntimeControllerOperation::RestartEnvironment
            | RuntimeControllerOperation::RecreateEnvironment
            | RuntimeControllerOperation::RefreshAuthentication
            | RuntimeControllerOperation::UpdateCodex
            | RuntimeControllerOperation::SyncGenerated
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
                    || (matches!(
                        request.operation,
                        RuntimeControllerOperation::RestartEnvironment
                            | RuntimeControllerOperation::RecreateEnvironment
                    ) && (environment.environment_generation.checked_add(1).is_none()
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
                if matches!(
                    request.operation,
                    RuntimeControllerOperation::RefreshAuthentication
                        | RuntimeControllerOperation::UpdateCodex
                        | RuntimeControllerOperation::SyncGenerated
                ) && (!environment.running || !environment.restart_supported)
                {
                    return Err(RuntimeControllerError::new(
                        RuntimeControllerErrorCode::Forbidden,
                        false,
                    ));
                }
                if matches!(
                    request.operation,
                    RuntimeControllerOperation::StartEnvironment
                        | RuntimeControllerOperation::RestartEnvironment
                        | RuntimeControllerOperation::RecreateEnvironment
                ) {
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
            .count();
        let project_running = self
            .state
            .environments
            .values()
            .filter(|environment| {
                environment.running && environment.project_id == profile.project_id
            })
            .count();
        installation_running.saturating_add(1)
            <= self.state.installation_quota.max_running_environments as usize
            && project_running.saturating_add(1)
                <= profile.project_quota.max_running_environments as usize
    }

    fn execute_runtime_delete<B: RuntimeBackend>(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
        recorded: &RuntimeEnvironmentRecord,
        request: &RuntimeControllerRequest,
        backend: &mut B,
    ) -> Result<RuntimeControllerReceipt, HostControlError> {
        let selection = self
            .state
            .pending
            .as_ref()
            .and_then(|pending| pending.removal.clone());
        match backend.remove(profile, recorded, request, selection.as_ref()) {
            Ok(Some(environment)) if selection.is_some() => {
                let mut expected = recorded.clone();
                expected.running = environment.running;
                expected.retained_workspace = environment.retained_workspace;
                expected.retained_codex_home = environment.retained_codex_home;
                if expected != environment
                    || environment.retained_workspace && !recorded.retained_workspace
                    || environment.retained_codex_home && !recorded.retained_codex_home
                {
                    return Err(HostControlError::provider_contract_mismatch());
                }
                let receipt = RuntimeControllerReceipt {
                    contract_version: request.contract_version.clone(),
                    idempotency_key: request.idempotency_key.clone(),
                    outcome: RuntimeControllerOutcome::Observed,
                    runtime_id: request.runtime_id.clone(),
                    project_id: request.project_id.clone(),
                    environment_id: request.environment_id.clone(),
                    environment_generation: Some(environment.environment_generation),
                    app_server_process_generation: Some(environment.app_server_process_generation),
                    running: Some(environment.running),
                    retained_workspace: Some(environment.retained_workspace),
                    retained_codex_home: Some(environment.retained_codex_home),
                    ownership_fingerprint: Some(environment.ownership_fingerprint()?),
                    error_code: None,
                    retryable: None,
                };
                receipt.validate_for_component_removal(request)?;
                self.finalize(
                    receipt,
                    Some(environment),
                    ProviderDisposition::Succeeded,
                    TerminalDisposition::Succeeded,
                )
            }
            Ok(None) if selection.is_none() => {
                let mut receipt = RuntimeControllerReceipt::failed(
                    request,
                    RuntimeControllerError::new(RuntimeControllerErrorCode::Uncertain, true),
                );
                receipt.outcome = RuntimeControllerOutcome::Deleted;
                receipt.error_code = None;
                receipt.retryable = None;
                receipt.running = Some(false);
                receipt.retained_workspace = Some(false);
                receipt.retained_codex_home = Some(false);
                self.finalize(
                    receipt,
                    None,
                    ProviderDisposition::Succeeded,
                    TerminalDisposition::Succeeded,
                )
            }
            Ok(_) => Err(HostControlError::provider_contract_mismatch()),
            Err(failure) if failure.may_have_mutated => validated_failure(
                request,
                RuntimeControllerError::new(RuntimeControllerErrorCode::Uncertain, true),
            ),
            Err(failure) => self.finalize(
                RuntimeControllerReceipt::failed(
                    request,
                    RuntimeControllerError::new(
                        RuntimeControllerErrorCode::Runtime,
                        failure.retryable,
                    ),
                ),
                None,
                ProviderDisposition::Failed,
                TerminalDisposition::Failed,
            ),
        }
    }

    fn reconcile_pending<B: RuntimeBackend>(
        &mut self,
        backend: &mut B,
    ) -> Result<Option<RuntimeControllerReceipt>, HostControlError> {
        let Some(pending) = self.state.pending.clone() else {
            return Ok(None);
        };
        if pending.delete.is_some() {
            return self.finish_saved_delete();
        }
        if pending.request.creation_idempotency_key.is_some() {
            return self
                .execute_creation_delete(&pending.request, backend)
                .map(Some);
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
        if pending.request.operation == RuntimeControllerOperation::DeleteEnvironment {
            return self
                .execute_runtime_delete(
                    &profile,
                    recorded.as_ref().expect("registered Delete target"),
                    &pending.request,
                    backend,
                )
                .map(Some);
        }
        if matches!(
            pending.request.operation,
            RuntimeControllerOperation::RefreshAuthentication
                | RuntimeControllerOperation::UpdateCodex
                | RuntimeControllerOperation::SyncGenerated
        ) {
            let result = backend.maintain(
                &profile,
                recorded.as_ref().expect("registered maintenance target"),
                &pending.request,
                pending.prepared_input_digest.as_ref(),
            );
            return match result {
                Ok(observation) => self
                    .finalize_observation(
                        &pending.request,
                        &profile,
                        recorded.as_ref(),
                        observation,
                    )
                    .map(Some),
                Err(failure) if failure.may_have_mutated => Ok(None),
                Err(failure) => self
                    .finalize(
                        RuntimeControllerReceipt::failed(
                            &pending.request,
                            RuntimeControllerError::new(
                                RuntimeControllerErrorCode::Runtime,
                                failure.retryable,
                            ),
                        ),
                        None,
                        ProviderDisposition::Failed,
                        TerminalDisposition::Failed,
                    )
                    .map(Some),
            };
        }
        let journal_progress = self.store.mutation_progress(&pending)?;
        let mut replayed_mutation = false;
        let observation =
            match backend.observe(&profile, &pending.request.environment_id, recorded.as_ref()) {
                Ok(observation) => observation,
                Err(_)
                    if journal_progress == MutationJournalProgress::Intent
                        && matches!(
                            pending.request.operation,
                            RuntimeControllerOperation::StartEnvironment
                                | RuntimeControllerOperation::StopEnvironment
                        ) =>
                {
                    // A Controller crash can precede the backend's durable
                    // lifecycle intent. Replay only this already admitted request;
                    // the provider still proves exact ownership before effects.
                    let Some(recorded) = recorded.as_ref() else {
                        return Ok(None);
                    };
                    let result = if pending.request.operation
                        == RuntimeControllerOperation::StopEnvironment
                    {
                        backend.stop_retained(&profile, recorded, &pending.request)
                    } else {
                        backend.start(&profile, recorded, &pending.request)
                    };
                    match result {
                        Ok(observation) => {
                            replayed_mutation = true;
                            observation
                        }
                        Err(_) => return Ok(None),
                    }
                }
                Err(_) => return Ok(None),
            };
        // Backends durably record their own mutation intent before reporting a
        // possibly-mutated failure. An exact pre-mutation observation therefore
        // means the controller intent survived but no backend intent or effect
        // did, so replaying this same durable request/idempotency identity is the
        // only safe way to cross that crash boundary. Start also repeats the
        // idempotent readiness check: observing running compute alone does not
        // prove its app-server and SSH services are ready.
        let observation = if !replayed_mutation
            && journal_progress == MutationJournalProgress::Intent
            && (matches!(
                pending.request.operation,
                RuntimeControllerOperation::StartEnvironment
                    | RuntimeControllerOperation::StopEnvironment
            ) || pending.request.operation == RuntimeControllerOperation::RestartEnvironment
                && recorded
                    .as_ref()
                    .is_some_and(|recorded| observation_matches_recorded(recorded, &observation)))
        {
            let recorded = recorded
                .as_ref()
                .expect("matched observation has a recorded environment");
            let replayed = match pending.request.operation {
                RuntimeControllerOperation::StartEnvironment => {
                    backend.start(&profile, recorded, &pending.request)
                }
                RuntimeControllerOperation::RestartEnvironment => {
                    backend.restart(&profile, recorded, &pending.request)
                }
                RuntimeControllerOperation::StopEnvironment => {
                    backend.stop_retained(&profile, recorded, &pending.request)
                }
                _ => unreachable!("only lifecycle mutations are replayed here"),
            };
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

    fn finalize_observation(
        &mut self,
        request: &RuntimeControllerRequest,
        profile: &RegisteredEnvironmentProfile,
        recorded: Option<&RuntimeEnvironmentRecord>,
        observation: RuntimeEnvironmentObservation,
    ) -> Result<RuntimeControllerReceipt, HostControlError> {
        match evaluate_mutation(request, profile, recorded, observation) {
            Ok((receipt, environment)) => self.finalize(
                receipt,
                Some(environment),
                ProviderDisposition::Succeeded,
                TerminalDisposition::Succeeded,
            ),
            Err(error) => self.finalize(
                RuntimeControllerReceipt::failed(request, error),
                None,
                ProviderDisposition::ContractMismatch,
                TerminalDisposition::Failed,
            ),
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
        if let Some(environment) = environment {
            environment.validate()?;
            next.environments
                .insert(environment.environment_id.clone(), environment);
        }
        if receipt.outcome == RuntimeControllerOutcome::Deleted
            && let Some(removed) = next.environments.remove(&receipt.environment_id)
        {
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
        }
        next.receipts.insert(
            receipt.idempotency_key.clone(),
            StoredReceipt {
                request_digest: pending.request_digest.clone(),
                receipt: receipt.clone(),
                delete_fence: pending.delete.as_ref().map(|delete| delete.claim.fence()),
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
        RuntimeControllerOperation::StartEnvironment
        | RuntimeControllerOperation::RefreshAuthentication
        | RuntimeControllerOperation::UpdateCodex
        | RuntimeControllerOperation::SyncGenerated
            if recorded.is_none_or(|recorded| {
                environment_generation != recorded.environment_generation
                    || app_server_process_generation < recorded.app_server_process_generation
                    || require_exact_ownership(&recorded.ownership, ownership.as_ref()).is_err()
            }) =>
        {
            return Err(RuntimeControllerError::new(
                RuntimeControllerErrorCode::Ownership,
                false,
            ));
        }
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
        RuntimeControllerOperation::RefreshAuthentication
        | RuntimeControllerOperation::UpdateCodex
        | RuntimeControllerOperation::SyncGenerated
            if running && retained_workspace && retained_codex_home =>
        {
            RuntimeControllerOutcome::Observed
        }
        RuntimeControllerOperation::StartEnvironment
            if running && retained_workspace && retained_codex_home =>
        {
            RuntimeControllerOutcome::Started
        }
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

fn fresh_snapshot(creation: &FreshCreation) -> Result<FreshReceipt, HostControlError> {
    Ok(FreshReceipt {
        diagnostic: None,
        contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
        operation: FreshReceiptOperation::Create,
        idempotency_key: creation.request.idempotency_key.clone(),
        runtime_id: creation.request.runtime_id.clone(),
        project_id: creation.request.project_id.clone(),
        outcome: FreshOutcome::Pending,
        creation_idempotency_key: creation.request.idempotency_key.clone(),
        operation_id: Some(creation.operation_id()?),
        environment_id: Some(creation.environment_id()?),
        profile_id: None,
        profile_generation: None,
        environment_generation: None,
        app_server_process_generation: None,
        ownership_fingerprint: None,
        connection: None,
        error_code: None,
        retryable: None,
    })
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
    let delete = pending
        .delete
        .as_ref()
        .ok_or_else(|| HostControlError::invalid("Delete intent is missing"))?;
    let mut receipt = RuntimeControllerReceipt::failed(
        &pending.request,
        RuntimeControllerError::new(RuntimeControllerErrorCode::Uncertain, true),
    );
    if delete.completion != Some(DeleteHostResult::Uncertain) {
        receipt.outcome = RuntimeControllerOutcome::Pending;
        receipt.error_code = None;
        receipt.retryable = None;
    }
    receipt.validate_for_request(&pending.request)?;
    Ok(receipt)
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
        project: Option<super::super::RuntimeProjectCapability>,
        native_delete: bool,
        observation: Option<RuntimeEnvironmentObservation>,
        observes: usize,
        stops: usize,
        restarts: usize,
        definite_restart_failure: bool,
        uncertain_restart_without_mutation: bool,
        observe_unavailable: bool,
    }

    impl RuntimeBackend for FakeBackend {
        fn registered_project(
            &self,
            runtime: &Id,
            project: &Id,
        ) -> Result<super::super::RuntimeProjectCapability, HostControlError> {
            self.project
                .clone()
                .filter(|entry| runtime == &id("runtime-1") && &entry.project_id == project)
                .ok_or_else(|| HostControlError::invalid("project is not registered"))
        }
        fn requires_native_delete(
            &self,
            _: &RegisteredEnvironmentProfile,
            _: &RuntimeEnvironmentRecord,
        ) -> Result<bool, RuntimeBackendFailure> {
            Ok(self.native_delete)
        }
        fn remove(
            &mut self,
            _: &RegisteredEnvironmentProfile,
            _: &RuntimeEnvironmentRecord,
            _: &RuntimeControllerRequest,
            selection: Option<&crate::operations::DestructivePreview>,
        ) -> Result<Option<RuntimeEnvironmentRecord>, RuntimeBackendFailure> {
            assert!(!self.native_delete);
            assert!(selection.is_none(), "fixture expects full removal");
            self.observation = Some(RuntimeEnvironmentObservation::Absent);
            Ok(None)
        }
        fn remove_creation(
            &mut self,
            _: &RuntimeControllerRequest,
            _: &crate::environment::EnvironmentInstanceId,
            _: &[CreateFreshRequest],
        ) -> Result<(), RuntimeBackendFailure> {
            panic!("unexpected unfinished-creation cleanup in this fixture")
        }
        fn start(
            &mut self,
            _: &RegisteredEnvironmentProfile,
            recorded: &RuntimeEnvironmentRecord,
            _: &RuntimeControllerRequest,
        ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
            self.observation = Some(RuntimeEnvironmentObservation::Present {
                environment_generation: recorded.environment_generation,
                app_server_process_generation: recorded.app_server_process_generation + 1,
                running: true,
                retained_workspace: true,
                retained_codex_home: true,
                ownership: Box::new(recorded.ownership.clone()),
            });
            Ok(self.observation.clone().unwrap())
        }
        fn maintain(
            &mut self,
            _: &RegisteredEnvironmentProfile,
            _: &RuntimeEnvironmentRecord,
            _: &RuntimeControllerRequest,
            _: Option<&Digest>,
        ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
            panic!("unexpected maintenance in this lifecycle fixture")
        }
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
            creation_idempotency_key: None,
            idempotency_key: id(key),
            retain_state: None,
        }
    }

    fn observe_request(key: &str) -> RuntimeControllerRequest {
        RuntimeControllerRequest {
            operation: RuntimeControllerOperation::ObserveEnvironment,
            project_id: None,
            profile_generation: None,
            expected_environment_generation: None,
            ..restart(key)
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

    fn fresh_create(key: &str) -> RuntimeControllerRemoteRequest {
        RuntimeControllerRemoteRequest::CreateFresh(CreateFreshRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            operation: super::super::CreateFreshOperation::CreateFreshEnvironment,
            runtime_id: id("runtime-1"),
            project_id: id("project-1"),
            template_id: id("template-1"),
            template_revision: Digest::of_text("template"),
            idempotency_key: id(key),
            session_name: None,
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

    // TC-CON-HOST-CONTROL-002: Strong-mode deletion requires its live native enforcement host.
    #[test]
    fn delete_requires_current_native_capability_and_non_retention() {
        let directory = TestDirectory::new();
        let (mut controller, lease) = delete_controller(&directory);
        let mut backend = FakeBackend {
            native_delete: true,
            ..Default::default()
        };
        let request = delete_request("delete-1");
        assert!(controller.capability_snapshot().unwrap().environments[0].delete_supported);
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
        let launch_only_wait = controller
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
        drop(launch_only_wait);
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
        let mut backend = FakeBackend {
            native_delete: true,
            ..Default::default()
        };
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
            let mut backend = FakeBackend {
                native_delete: true,
                ..Default::default()
            };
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
        let mut backend = FakeBackend {
            native_delete: true,
            ..Default::default()
        };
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

    fn run_fresh(
        controller: &mut RuntimeController,
        request: RuntimeControllerRemoteRequest,
    ) -> FreshReceipt {
        let template = &controller.state.fresh_host.as_ref().unwrap().templates[0];
        let mut backend = FakeBackend {
            project: Some(super::super::RuntimeProjectCapability {
                project_id: template.project_id.clone(),
                template_id: template.template_id.clone(),
                template_revision: template.template_revision.clone(),
                project_quota: template.project_quota,
                configured_ref: template.configured_ref.clone(),
                launch_mode: RuntimeProjectLaunchMode::NativeStrong,
                available: true,
            }),
            ..Default::default()
        };
        match controller
            .handle_remote(request.clone(), &mut backend)
            .unwrap()
        {
            RuntimeControllerRemoteReceipt::Fresh(receipt) => {
                RuntimeControllerRemoteReceipt::Fresh(receipt.clone())
                    .validate_for_request(&request)
                    .unwrap();
                *receipt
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

    fn connection() -> RuntimeConnectionFacts {
        RuntimeConnectionFacts {
            ssh_host: "environment-project-1".to_owned(),
            ssh_port: 22,
            ssh_user: id("spacesuit"),
            ssh_host_public_key: "test-host-key".to_owned(),
            session_public_key: None,
            plan_fingerprint: Digest::of_text("plan"),
            architecture: crate::operations::TargetArchitecture::Amd64,
            codex_release: "1.0.0".to_owned(),
            codex_digest: Digest::of_text("codex"),
        }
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
    fn fresh_launch_preserves_source_selection_after_a_failed_attempt() {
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
            let mut next = fresh_create("next-create");
            if let RuntimeControllerRemoteRequest::CreateFresh(create) = &mut next {
                create.source_ref = explicit.clone();
            }
            run_fresh(&mut controller, next);
            assert_eq!(fresh_claim(&mut controller).source_ref, explicit);
        }
    }

    #[test]
    fn launch_failure_diagnostic_is_bounded_and_survives_restart_and_replay() {
        for uncertain in [false, true] {
            let directory = TestDirectory::new();
            let (mut controller, _lease) = fresh_controller(&directory);
            let request = fresh_create("failed-launch");
            let pending = run_fresh(&mut controller, request.clone());
            let diagnostic = "ensure-workspace: selected image is unavailable";
            let failed = controller
                .finish_runtime_launch_failure(
                    request.idempotency_key(),
                    RuntimeControllerErrorCode::Runtime,
                    uncertain,
                    Some(diagnostic.to_owned()),
                )
                .unwrap();
            assert_eq!(failed.diagnostic.as_deref(), Some(diagnostic));
            for invalid in [
                String::new(),
                "x".repeat(513),
                "line\nbreak".to_owned(),
                "\u{7f}".to_owned(),
            ] {
                let mut receipt = failed.clone();
                receipt.diagnostic = Some(invalid);
                assert!(receipt.validate().is_err());
            }
            let mut wrong_outcome = pending;
            wrong_outcome.diagnostic = failed.diagnostic.clone();
            assert!(wrong_outcome.validate().is_err());
            let mut boundary = failed.clone();
            boundary.diagnostic = Some("x".repeat(512));
            boundary.validate().unwrap();
            drop(controller);
            let mut controller =
                RuntimeController::open(directory.path().join("fresh"), id("runtime-1"), quota())
                    .unwrap();
            assert_eq!(
                controller.fresh_receipt(request.idempotency_key()).unwrap(),
                &failed
            );
            assert_eq!(run_fresh(&mut controller, request), failed);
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
        assert!(!controller.project_native_host_available(&id("project-1")));
        assert_eq!(fresh_claim(&mut controller), claim);
        let created = controller
            .finish_fresh_created(
                &claim.fence(),
                profile.clone(),
                environment.clone(),
                connection(),
            )
            .unwrap();
        assert_eq!(created.outcome, FreshOutcome::Created);
        assert_eq!(
            controller
                .finish_fresh_created(&claim.fence(), profile, environment, connection())
                .unwrap(),
            created
        );
        assert_eq!(run_fresh(&mut controller, request), created);
        assert_eq!(
            controller.prepare_fresh_completion(&claim.fence()).unwrap(),
            Some(created)
        );
        assert_one_complete_mutation_journal(&directory.path().join("fresh"));
    }

    #[test]
    fn unfinished_launch_owns_capability_when_an_environment_registration_remains() {
        let directory = TestDirectory::new();
        let (mut controller, _lease) = fresh_controller(&directory);
        let quota = RuntimeControllerQuota {
            max_environments: 1,
            max_running_environments: 1,
        };
        controller.state.installation_quota = quota;
        controller.state.fresh_host.as_mut().unwrap().templates[0].project_quota = quota;
        run_fresh(&mut controller, fresh_create("initial-launch"));
        let claim = fresh_claim(&mut controller);
        let (mut profile, environment) = fresh_import(&claim);
        profile.project_quota = quota;
        controller
            .finish_fresh_created(&claim.fence(), profile, environment.clone(), connection())
            .unwrap();
        assert_eq!(
            controller.capability_snapshot().unwrap().environments.len(),
            1
        );
        let RuntimeControllerRemoteRequest::CreateFresh(request) = fresh_create("next-launch")
        else {
            unreachable!()
        };
        let template = &controller.state.fresh_host.as_ref().unwrap().templates[0];
        let project = super::super::RuntimeProjectCapability {
            project_id: template.project_id.clone(),
            template_id: template.template_id.clone(),
            template_revision: template.template_revision.clone(),
            project_quota: template.project_quota,
            configured_ref: template.configured_ref.clone(),
            launch_mode: RuntimeProjectLaunchMode::Runtime,
            available: true,
        };
        let RuntimeControllerRemoteReceipt::Fresh(pending) = controller
            .handle_prepared_launch(
                request.clone(),
                claim.environment_instance_id,
                Digest::of_text("prepared-inputs"),
                None,
                project,
                &mut FakeBackend::default(),
            )
            .unwrap()
        else {
            unreachable!()
        };
        assert_eq!(pending.outcome, FreshOutcome::Pending);
        let uncertain = controller
            .finish_runtime_launch_failure(
                &request.idempotency_key,
                RuntimeControllerErrorCode::Runtime,
                true,
                Some("workspace preparation failed".to_owned()),
            )
            .unwrap();
        assert_eq!(uncertain.outcome, FreshOutcome::Uncertain);
        assert_eq!(uncertain.operation_id, pending.operation_id);
        drop(controller);
        let controller =
            RuntimeController::open(directory.path().join("fresh"), id("runtime-1"), quota)
                .unwrap();
        assert_eq!(controller.pending_launch_receipt(), Some(&uncertain));
        let capability = controller.capability_snapshot().unwrap();
        assert!(capability.environments.is_empty());
        let unfinished = capability.unfinished_launch.unwrap();
        assert_eq!(unfinished.environment_id, Some(environment.environment_id));
        assert_eq!(unfinished.creation_idempotency_key, request.idempotency_key);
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
        assert!(!controller.project_native_host_available(&id("project-1")));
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
        assert!(controller.project_native_host_available(&id("project-1")));
        let owner = std::sync::Mutex::new(controller);
        let held = owner.lock().unwrap();
        drop(second);
        assert!(!held.project_native_host_available(&id("project-1")));
    }

    #[test]
    fn inventory_revision_allocation_is_durable_and_rejects_exhaustion() {
        let directory = TestDirectory::new();
        let original = controller(&directory);
        let root = directory.path().join("controller");
        drop(original);
        let path = root.join("controller-state.json");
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
    fn remote_session_selection_survives_replay_and_rejects_occupied_names() {
        use crate::environment::EnvironmentInstanceId;
        for selected in [None, Some("review")] {
            let directory = TestDirectory::new();
            let root = directory.path().join("sessions");
            let mut controller = RuntimeController::open(&root, id("runtime-1"), quota()).unwrap();
            let RuntimeControllerRemoteRequest::CreateFresh(mut request) = fresh_create("create-1")
            else {
                unreachable!()
            };
            request.session_name = selected.map(|name| EnvironmentInstanceId::new(name).unwrap());
            let instance = request.session_name.clone().unwrap_or_default();
            let environment_id =
                id(&crate::environment::derive_environment_id("project-1", &instance).unwrap());
            let project = super::super::RuntimeProjectCapability {
                project_id: request.project_id.clone(),
                template_id: request.template_id.clone(),
                template_revision: request.template_revision.clone(),
                project_quota: quota(),
                configured_ref: None,
                launch_mode: RuntimeProjectLaunchMode::Runtime,
                available: true,
            };
            let mut backend = FakeBackend {
                project: Some(project.clone()),
                ..Default::default()
            };
            let remote = RuntimeControllerRemoteRequest::CreateFresh(request.clone());
            let pending = controller
                .handle_remote(remote.clone(), &mut backend)
                .unwrap();
            let RuntimeControllerRemoteReceipt::Fresh(receipt) = &pending else {
                unreachable!()
            };
            assert_eq!(receipt.outcome, FreshOutcome::Pending);
            assert_eq!(receipt.environment_id.as_ref(), Some(&environment_id));
            assert_eq!(
                controller.pending_runtime_launch().unwrap().unwrap().1,
                instance
            );
            assert_eq!(instance.as_str(), selected.unwrap_or("default"));
            drop(controller);
            let mut controller = RuntimeController::open(&root, id("runtime-1"), quota()).unwrap();
            assert_eq!(
                controller
                    .handle_remote(remote.clone(), &mut backend)
                    .unwrap(),
                pending
            );
            assert_eq!(
                controller.pending_runtime_launch().unwrap().unwrap().1,
                instance
            );
            let occupied =
                |key: &str, controller: &mut RuntimeController, backend: &mut FakeBackend| {
                    let mut other = request.clone();
                    other.idempotency_key = id(key);
                    let RuntimeControllerRemoteReceipt::Fresh(rejected) = controller
                        .handle_remote(RuntimeControllerRemoteRequest::CreateFresh(other), backend)
                        .unwrap()
                    else {
                        unreachable!()
                    };
                    assert_eq!(
                        rejected.error_code,
                        Some(RuntimeControllerErrorCode::Conflict)
                    );
                    assert_eq!(
                        rejected.diagnostic,
                        Some(format!("Session '{}' already exists.", instance.as_str()))
                    );
                    assert!(rejected.operation_id.is_none());
                };
            occupied("while-pending", &mut controller, &mut backend);
            let mut changed = request.clone();
            changed.session_name = Some(EnvironmentInstanceId::new("different").unwrap());
            let RuntimeControllerRemoteReceipt::Fresh(rejected) = controller
                .handle_remote(
                    RuntimeControllerRemoteRequest::CreateFresh(changed),
                    &mut backend,
                )
                .unwrap()
            else {
                unreachable!()
            };
            assert_eq!(
                rejected.error_code,
                Some(RuntimeControllerErrorCode::Conflict)
            );
            let profile = profile();
            let environment = RuntimeEnvironmentRecord {
                runtime_id: profile.runtime_id.clone(),
                project_id: profile.project_id.clone(),
                environment_id: environment_id.clone(),
                profile_id: profile.profile_id.clone(),
                profile_generation: profile.generation,
                environment_generation: 1,
                app_server_process_generation: 1,
                running: true,
                restart_supported: true,
                retained_workspace: true,
                retained_codex_home: true,
                ownership: ownership(environment_id.as_str()),
            };
            let created = controller
                .finish_runtime_launch(&request.idempotency_key, profile, environment, connection())
                .unwrap();
            drop(controller);
            let mut controller = RuntimeController::open(&root, id("runtime-1"), quota()).unwrap();
            assert_eq!(
                controller.handle_remote(remote, &mut backend).unwrap(),
                RuntimeControllerRemoteReceipt::Fresh(Box::new(created))
            );
            occupied("after-created", &mut controller, &mut backend);
            assert_eq!(controller.state.environments.len(), 1);
            assert_eq!(controller.state.fresh_creations.len(), 1);
            assert_eq!(backend.observes, 0);
            let mut restart_request = restart("pending-restart");
            restart_request.environment_id = environment_id.clone();
            backend.uncertain_restart_without_mutation = true;
            backend.observe_unavailable = true;
            assert_eq!(
                controller
                    .handle(restart_request.clone(), &mut backend)
                    .unwrap()
                    .error_code,
                Some(RuntimeControllerErrorCode::Uncertain)
            );
            backend.uncertain_restart_without_mutation = false;
            backend.observe_unavailable = false;
            backend.observation = Some(present(1, true, environment_id.as_str()));
            let effects = (backend.observes, backend.restarts);
            occupied("while-restarting", &mut controller, &mut backend);
            assert_eq!((backend.observes, backend.restarts), effects);
            assert_eq!(
                controller
                    .handle(restart_request, &mut backend)
                    .unwrap()
                    .outcome,
                RuntimeControllerOutcome::Restarted
            );
            // Native create-or-reuse uses this same admitted session.
            let mut native = request;
            native.idempotency_key = id("native-reuse");
            native.session_name = None;
            let RuntimeControllerRemoteReceipt::Fresh(reused) = controller
                .handle_prepared_launch(
                    native,
                    instance.clone(),
                    Digest::of_text("inputs"),
                    None,
                    project,
                    &mut backend,
                )
                .unwrap()
            else {
                unreachable!()
            };
            assert_eq!(reused.outcome, FreshOutcome::Pending);
            assert_eq!(reused.environment_id, Some(environment_id));
            assert_eq!(
                controller.pending_runtime_launch().unwrap().unwrap().1,
                instance
            );
        }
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
            create.template_revision = Digest::of_text("unregistered-template");
        }
        assert_eq!(
            run_fresh(&mut controller, invalid).error_code,
            Some(RuntimeControllerErrorCode::Registration)
        );
        assert!(journal_events(&directory.path().join("fresh")).is_empty());
        let request = fresh_create("create-1");
        let pending = run_fresh(&mut controller, request.clone());
        let claim = fresh_claim(&mut controller);
        for (key, outcome) in [
            ("while-pending", FreshOutcome::Pending),
            ("while-uncertain", FreshOutcome::Uncertain),
        ] {
            let original = if outcome == FreshOutcome::Uncertain {
                controller.finish_fresh_uncertain(&claim.fence()).unwrap()
            } else {
                pending.clone()
            };
            assert_eq!(original.outcome, outcome);
            assert_eq!(original.operation_id, pending.operation_id);
            assert!(controller.project_native_host_available(&id("project-1")));
            let mut competing = fresh_create(key);
            if let RuntimeControllerRemoteRequest::CreateFresh(create) = &mut competing {
                create.session_name =
                    Some(crate::environment::EnvironmentInstanceId::new("second").unwrap());
            }
            let rejected = run_fresh(&mut controller, competing);
            assert_eq!(rejected.outcome, FreshOutcome::Failed);
            assert_ne!(
                rejected.error_code,
                Some(RuntimeControllerErrorCode::Registration)
            );
            assert!(rejected.operation_id.is_none());
            assert_eq!(controller.pending_launch_receipt(), Some(&original));
            assert_eq!(run_fresh(&mut controller, request.clone()), original);
            assert_eq!(controller.state.fresh_creations.len(), 1);
            assert_eq!(journal_events(&directory.path().join("fresh")).len(), 1);
        }
        let (mut profile, environment) = fresh_import(&claim);
        profile.project_quota = controller.state.installation_quota;
        let created = controller
            .finish_fresh_created(
                &claim.fence(),
                profile.clone(),
                environment.clone(),
                connection(),
            )
            .unwrap();
        assert_eq!(created.outcome, FreshOutcome::Created);
        assert_eq!(created.operation_id, pending.operation_id);
        let mut rejected_request = fresh_create("create-2");
        if let RuntimeControllerRemoteRequest::CreateFresh(create) = &mut rejected_request {
            create.session_name =
                Some(crate::environment::EnvironmentInstanceId::new("second").unwrap());
        }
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
            removal: None,
            prepared_input_digest: None,
            delete: None,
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
            creation_idempotency_key: None,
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
    fn captured_observation_persists_and_ordinary_observation_stays_fresh() {
        let directory = TestDirectory::new();
        let mut controller = controller(&directory);
        let request = observe_request("observe-captured");
        let mut captured = present(1, false, "env-project-1");
        if let RuntimeEnvironmentObservation::Present {
            app_server_process_generation,
            ..
        } = &mut captured
        {
            *app_server_process_generation = 3;
        }
        let mut expected = controller
            .environment(&request.environment_id)
            .unwrap()
            .clone();
        expected.app_server_process_generation = 3;
        expected.running = false;

        let receipt = controller
            .accept_observation(&request, captured.clone())
            .unwrap();
        assert_eq!(receipt.outcome, RuntimeControllerOutcome::Observed);
        assert_eq!(receipt.app_server_process_generation, Some(3));
        assert_eq!(receipt.running, Some(false));
        drop(controller);
        let mut controller = RuntimeController::open(
            directory.path().join("controller"),
            id("runtime-1"),
            quota(),
        )
        .unwrap();
        assert_eq!(
            controller.environment(&request.environment_id),
            Some(&expected)
        );

        let mut backend = FakeBackend::default();
        for (index, running) in [true, false].into_iter().enumerate() {
            let mut current = captured.clone();
            if let RuntimeEnvironmentObservation::Present {
                running: observed_running,
                ..
            } = &mut current
            {
                *observed_running = running;
            }
            backend.observation = Some(current);
            let receipt = controller.handle(request.clone(), &mut backend).unwrap();
            assert_eq!(receipt.running, Some(running));
            assert_eq!(backend.observes, index + 1);
        }
    }

    #[test]
    fn captured_observation_preserves_absence_and_rejects_mismatched_facts() {
        let mut invalid_process = present(1, true, "env-project-1");
        if let RuntimeEnvironmentObservation::Present {
            app_server_process_generation,
            ..
        } = &mut invalid_process
        {
            *app_server_process_generation = 0;
        }
        for (observation, error) in [
            (RuntimeEnvironmentObservation::Absent, None),
            (
                present(2, false, "env-project-1"),
                Some(RuntimeControllerErrorCode::Ownership),
            ),
            (
                present(1, false, "foreign-compute"),
                Some(RuntimeControllerErrorCode::Ownership),
            ),
            (invalid_process, Some(RuntimeControllerErrorCode::Runtime)),
        ] {
            let directory = TestDirectory::new();
            let mut controller = controller(&directory);
            let before = controller.state.clone();
            let receipt = controller
                .accept_observation(&observe_request("observe-facts"), observation)
                .unwrap();
            assert_eq!(receipt.error_code, error);
            assert_eq!(
                receipt.outcome,
                if error.is_some() {
                    RuntimeControllerOutcome::Failed
                } else {
                    RuntimeControllerOutcome::Observed
                }
            );
            if error.is_none() {
                assert_eq!(receipt.running, Some(false));
            }
            assert_eq!(controller.state, before);
        }
    }

    #[test]
    fn captured_observation_requires_a_valid_observe_request_and_registration() {
        for (fault, error) in [
            ("request", RuntimeControllerErrorCode::Forbidden),
            ("mutation", RuntimeControllerErrorCode::Forbidden),
            ("runtime", RuntimeControllerErrorCode::Auth),
            ("environment", RuntimeControllerErrorCode::Registration),
            ("profile", RuntimeControllerErrorCode::Registration),
        ] {
            let directory = TestDirectory::new();
            let mut controller = controller(&directory);
            let mut request = observe_request("observe-rejected");
            match fault {
                "request" => request.project_id = Some(id("project-1")),
                "mutation" => request = restart("observe-rejected"),
                "runtime" => request.runtime_id = id("other-runtime"),
                "environment" => request.environment_id = id("unregistered"),
                "profile" => controller.state.profiles.clear(),
                _ => unreachable!(),
            }
            let before = controller.state.clone();
            let receipt = controller
                .accept_observation(&request, present(1, false, "env-project-1"))
                .unwrap();
            assert_eq!(receipt.error_code, Some(error), "{fault}");
            assert_eq!(controller.state, before, "{fault}");
        }
    }

    #[test]
    fn captured_observation_cannot_reconcile_pending_mutation_or_launch() {
        let directory = TestDirectory::new();
        let mut controller = controller(&directory);
        controller.fault_point = Some(RuntimeControllerFaultPoint::PendingSavedBeforeIntent);
        let mut backend = FakeBackend::default();
        assert!(
            controller
                .handle(restart("pending-restart"), &mut backend)
                .is_err()
        );
        let before = controller.state.clone();
        let receipt = controller
            .accept_observation(
                &observe_request("observe-pending"),
                present(1, false, "env-project-1"),
            )
            .unwrap();
        assert_eq!(
            receipt.error_code,
            Some(RuntimeControllerErrorCode::Conflict)
        );
        assert_eq!(controller.state, before);
        assert_eq!((backend.observes, backend.restarts), (0, 0));

        let directory = TestDirectory::new();
        let (mut controller, _lease) = fresh_controller(&directory);
        let pending = run_fresh(&mut controller, fresh_create("pending-launch"));
        let mut request = observe_request("observe-pending-launch");
        request.environment_id = pending.environment_id.unwrap();
        let before = controller.state.clone();
        let receipt = controller
            .accept_observation(&request, RuntimeEnvironmentObservation::Absent)
            .unwrap();
        assert_eq!(
            receipt.error_code,
            Some(RuntimeControllerErrorCode::Conflict)
        );
        assert_eq!(controller.state, before);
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
    fn admitted_stop_resumes_after_crash_with_unavailable_observation() {
        let directory = TestDirectory::new();
        let root = directory.path().join("controller");
        let mut controller = controller(&directory);
        let request = RuntimeControllerRequest {
            operation: RuntimeControllerOperation::StopEnvironment,
            retain_state: Some(true),
            ..restart("protection-stop-crash")
        };
        controller.fault_point = Some(RuntimeControllerFaultPoint::PendingSavedBeforeIntent);
        let mut backend = FakeBackend {
            observe_unavailable: true,
            ..FakeBackend::default()
        };
        assert!(controller.handle(request.clone(), &mut backend).is_err());
        assert_eq!(backend.stops, 0);
        drop(controller);

        let mut recovered = RuntimeController::open(&root, id("runtime-1"), quota()).unwrap();
        assert_eq!(recovered.pending_stop(), Some(&request));
        let receipt = recovered.handle(request.clone(), &mut backend).unwrap();
        assert_eq!(receipt.outcome, RuntimeControllerOutcome::StoppedRetained);
        assert_eq!(backend.stops, 1);
        assert!(recovered.pending_stop().is_none());
        assert_eq!(recovered.handle(request, &mut backend).unwrap(), receipt);
        assert_eq!(backend.stops, 1);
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
            creation_idempotency_key: None,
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
