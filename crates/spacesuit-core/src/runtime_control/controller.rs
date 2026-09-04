use std::path::PathBuf;

use crate::{
    configuration::Digest,
    host_control::{
        HostControlError, Id, JournalEvent, ProviderDisposition, TerminalDisposition,
        require_exact_ownership, require_same_ownership_lineage,
    },
};

use super::{
    RegisteredEnvironmentProfile, RuntimeBackend, RuntimeBackendFailure,
    RuntimeControllerCapabilitySnapshot, RuntimeControllerEnvironmentCapability,
    RuntimeControllerError, RuntimeControllerErrorCode, RuntimeControllerOperation,
    RuntimeControllerOutcome, RuntimeControllerQuota, RuntimeControllerReceipt,
    RuntimeControllerRequest, RuntimeEnvironmentObservation, RuntimeEnvironmentRecord,
    contract::RUNTIME_CONTROLLER_CONTRACT_VERSION,
    store::{
        DurableControllerState, MutationJournalProgress, PendingMutation, RuntimeControllerStore,
        StoredReceipt,
    },
};

pub struct RuntimeController {
    store: RuntimeControllerStore,
    state: DurableControllerState,
    #[cfg(test)]
    fault_point: Option<RuntimeControllerFaultPoint>,
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum RuntimeControllerFaultPoint {
    PendingSavedBeforeIntent,
    ProviderObservedBeforeFinalState,
    FinalStateSavedBeforeTerminal,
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
            #[cfg(test)]
            fault_point: None,
        })
    }

    pub fn validate_imported_environment_registration(
        &self,
        profile: &RegisteredEnvironmentProfile,
        environment: &RuntimeEnvironmentRecord,
    ) -> Result<(), HostControlError> {
        profile.validate()?;
        environment.validate()?;
        if self.state.pending.is_some() {
            return Err(HostControlError::invalid(
                "a runtime profile cannot change while a mutation is pending",
            ));
        }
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
                == environment.environment_generation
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
        if self.state.pending.is_some() {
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
        let profile_removed = environment_removed
            && !next
                .environments
                .values()
                .any(|environment| environment.profile_id == *profile_id)
            && next.profiles.remove(profile_id).is_some();
        let receipt_count = next.receipts.len();
        next.receipts
            .retain(|_, stored| stored.receipt.environment_id != *environment_id);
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

    #[must_use]
    pub fn environment(&self, environment_id: &Id) -> Option<&RuntimeEnvironmentRecord> {
        self.state.environments.get(environment_id)
    }

    #[must_use]
    pub fn installation_quota(&self) -> RuntimeControllerQuota {
        self.state.installation_quota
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
            });
        }
        let snapshot = RuntimeControllerCapabilitySnapshot {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            runtime_id: self.state.runtime_id.clone(),
            installation_quota: self.state.installation_quota,
            environments,
        };
        snapshot.validate()?;
        Ok(snapshot)
    }

    pub fn handle<B: RuntimeBackend>(
        &mut self,
        request: RuntimeControllerRequest,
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
        if !request.is_mutation() {
            if self.state.pending.is_some() {
                let _ = self.reconcile_pending(backend)?;
            }
            return self.observe(&request, backend);
        }

        let request_digest = request.digest()?;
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
        let (profile, recorded) = match self.admit_mutation(&request) {
            Ok(value) => value,
            Err(error) => return validated_failure(&request, error),
        };
        self.store.ensure_append_capacity(3)?;
        let operation_id = operation_id(&request_digest)?;
        let pending = PendingMutation {
            operation_id: operation_id.clone(),
            request_digest: request_digest.clone(),
            request: request.clone(),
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

        let result = match request.operation {
            RuntimeControllerOperation::StopEnvironment => backend.stop_retained(
                &profile,
                recorded
                    .as_ref()
                    .expect("admission requires a recorded stop target"),
                &request,
            ),
            RuntimeControllerOperation::RestartEnvironment => backend.restart(
                &profile,
                recorded
                    .as_ref()
                    .expect("admission requires a recorded restart target"),
                &request,
            ),
            RuntimeControllerOperation::ObserveEnvironment => {
                unreachable!("observations return before mutation admission")
            }
        };
        match result {
            Ok(observation) => {
                let evaluated =
                    evaluate_mutation(&request, &profile, recorded.as_ref(), observation);
                match evaluated {
                    Ok((receipt, environment)) => self.finalize(
                        receipt,
                        Some(environment),
                        ProviderDisposition::Succeeded,
                        TerminalDisposition::Succeeded,
                    ),
                    Err(error) => {
                        let receipt = RuntimeControllerReceipt::failed(&request, error);
                        self.finalize(
                            receipt,
                            None,
                            ProviderDisposition::ContractMismatch,
                            TerminalDisposition::Failed,
                        )
                    }
                }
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
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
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
            RuntimeControllerOperation::StopEnvironment
            | RuntimeControllerOperation::RestartEnvironment => {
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

    fn reconcile_pending<B: RuntimeBackend>(
        &mut self,
        backend: &mut B,
    ) -> Result<Option<RuntimeControllerReceipt>, HostControlError> {
        let Some(pending) = self.state.pending.clone() else {
            return Ok(None);
        };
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
        contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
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

fn operation_id(request_digest: &Digest) -> Result<Id, HostControlError> {
    Id::new(format!(
        "rtc-{}",
        &request_digest.as_str().trim_start_matches("sha256:")[..24]
    ))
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
