use std::path::PathBuf;

use crate::{
    configuration::Digest,
    host_control::{
        HostControlError, Id, JournalEvent, ProviderDisposition, TerminalDisposition,
        require_exact_ownership,
    },
};

use super::{
    RegisteredEnvironmentProfile, RuntimeBackend, RuntimeBackendFailure, RuntimeControllerError,
    RuntimeControllerErrorCode, RuntimeControllerOperation, RuntimeControllerOutcome,
    RuntimeControllerQuota, RuntimeControllerReceipt, RuntimeControllerRequest,
    RuntimeEnvironmentObservation, RuntimeEnvironmentRecord,
    contract::RUNTIME_CONTROLLER_CONTRACT_VERSION,
    store::{DurableControllerState, PendingMutation, RuntimeControllerStore, StoredReceipt},
};

pub struct RuntimeController {
    store: RuntimeControllerStore,
    state: DurableControllerState,
}

impl RuntimeController {
    pub fn open(
        root: impl Into<PathBuf>,
        runtime_id: Id,
        installation_quota: RuntimeControllerQuota,
    ) -> Result<Self, HostControlError> {
        let (store, state) = RuntimeControllerStore::open(root, runtime_id, installation_quota)?;
        Ok(Self { store, state })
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
            if current.project_id != environment.project_id
                || current.profile_id != environment.profile_id
                || current.environment_generation != environment.environment_generation
                || require_exact_ownership(&current.ownership, &environment.ownership).is_err()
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
            creation_nonce: None,
        };
        let mut intended = self.state.clone();
        intended.pending = Some(pending);
        self.store.save(&intended)?;
        self.state = intended;
        self.store.append(JournalEvent::Intent {
            operation_id,
            idempotency_key: request.idempotency_key.clone(),
            intent_digest: request_digest,
        })?;

        let result = match request.operation {
            RuntimeControllerOperation::LaunchRegisteredEnvironment => backend.launch_registered(
                &profile,
                recorded
                    .as_ref()
                    .expect("admission requires a recorded launch target"),
                &request,
            ),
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
            let receipt = RuntimeControllerReceipt {
                contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
                idempotency_key: request.idempotency_key.clone(),
                outcome: RuntimeControllerOutcome::Observed,
                runtime_id: request.runtime_id.clone(),
                project_id: None,
                environment_id: request.environment_id.clone(),
                environment_generation: None,
                app_server_process_generation: None,
                running: Some(false),
                retained_workspace: None,
                retained_codex_home: None,
                ownership_fingerprint: None,
                error_code: None,
                retryable: None,
            };
            receipt.validate()?;
            return Ok(receipt);
        };
        let Some(profile) = self.state.profiles.get(&recorded.profile_id).cloned() else {
            return validated_failure(
                request,
                RuntimeControllerError::new(RuntimeControllerErrorCode::Profile, false),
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
            || require_exact_ownership(&recorded.ownership, &ownership).is_err()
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
        let profile = if let Some(environment) = &recorded {
            self.state.profiles.get(&environment.profile_id).cloned()
        } else {
            None
        };
        let Some(profile) = profile else {
            let code = if self
                .state
                .profiles
                .values()
                .any(|profile| &profile.project_id == project_id)
            {
                RuntimeControllerErrorCode::Ownership
            } else {
                RuntimeControllerErrorCode::Profile
            };
            return Err(RuntimeControllerError::new(code, false));
        };
        if request.profile_generation != Some(profile.generation) {
            return Err(RuntimeControllerError::new(
                RuntimeControllerErrorCode::Profile,
                false,
            ));
        }
        if request
            .approved_ref
            .as_ref()
            .is_some_and(|value| !profile.allowed_refs.contains(value))
        {
            return Err(RuntimeControllerError::new(
                RuntimeControllerErrorCode::Forbidden,
                false,
            ));
        }
        if !profile.resource_ceiling.permits(request.resources.as_ref()) {
            return Err(RuntimeControllerError::new(
                RuntimeControllerErrorCode::Quota,
                true,
            ));
        }
        match request.operation {
            RuntimeControllerOperation::LaunchRegisteredEnvironment => {
                let environment = recorded.as_ref().ok_or_else(|| {
                    RuntimeControllerError::new(RuntimeControllerErrorCode::Ownership, false)
                })?;
                if &environment.project_id != project_id
                    || environment.runtime_id != request.runtime_id
                    || environment.profile_id != profile.profile_id
                    || environment.profile_generation != profile.generation
                {
                    return Err(RuntimeControllerError::new(
                        RuntimeControllerErrorCode::Conflict,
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
                {
                    return Err(RuntimeControllerError::new(
                        RuntimeControllerErrorCode::Conflict,
                        false,
                    ));
                }
                if request.operation == RuntimeControllerOperation::RestartEnvironment
                    && !environment.running
                    && !self.running_capacity_available(&profile)
                {
                    return Err(RuntimeControllerError::new(
                        RuntimeControllerErrorCode::Quota,
                        true,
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
        let Some(profile) = recorded
            .as_ref()
            .and_then(|environment| self.state.profiles.get(&environment.profile_id))
            .cloned()
        else {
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
        self.store.append(JournalEvent::ProviderObserved {
            operation_id: pending.operation_id.clone(),
            disposition: provider_disposition,
            receipt_digest: Some(receipt_digest),
        })?;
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
        self.store.append(JournalEvent::Terminal {
            operation_id: pending.operation_id.clone(),
            disposition: terminal_disposition,
        })?;
        Ok(receipt)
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
        RuntimeControllerOperation::LaunchRegisteredEnvironment
        | RuntimeControllerOperation::StopEnvironment
        | RuntimeControllerOperation::RestartEnvironment
            if recorded.is_none_or(|recorded| {
                environment_generation != recorded.environment_generation
                    || require_exact_ownership(&recorded.ownership, &ownership).is_err()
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
        RuntimeControllerOperation::LaunchRegisteredEnvironment
            if app_server_process_generation > 0
                && running
                && retained_workspace
                && retained_codex_home =>
        {
            RuntimeControllerOutcome::Launched
        }
        RuntimeControllerOperation::StopEnvironment
            if environment_generation == request.expected_environment_generation.unwrap_or(0)
                && !running
                && retained_workspace
                && retained_codex_home =>
        {
            RuntimeControllerOutcome::StoppedRetained
        }
        RuntimeControllerOperation::RestartEnvironment
            if request.expected_environment_generation == Some(environment_generation)
                && app_server_process_generation > 0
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
        retained_workspace,
        retained_codex_home,
        ownership,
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
    use std::{collections::BTreeSet, fs};

    use super::*;
    use crate::{
        configuration::Digest,
        host_control::{OwnershipProof, test_support::TestDirectory},
        runtime_control::RuntimeResourceCeiling,
    };

    #[derive(Default)]
    struct FakeBackend {
        observation: Option<RuntimeEnvironmentObservation>,
        launches: usize,
        stops: usize,
        restarts: usize,
        uncertain_launch: bool,
        observe_unavailable: bool,
    }

    impl RuntimeBackend for FakeBackend {
        fn observe(
            &mut self,
            _profile: &RegisteredEnvironmentProfile,
            _environment_id: &Id,
            _recorded: Option<&RuntimeEnvironmentRecord>,
        ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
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

        fn launch_registered(
            &mut self,
            _profile: &RegisteredEnvironmentProfile,
            recorded: &RuntimeEnvironmentRecord,
            _request: &RuntimeControllerRequest,
        ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
            self.launches += 1;
            self.observation = Some(RuntimeEnvironmentObservation::Present {
                environment_generation: recorded.environment_generation,
                app_server_process_generation: 1,
                running: true,
                retained_workspace: true,
                retained_codex_home: true,
                ownership: recorded.ownership.clone(),
            });
            if self.uncertain_launch {
                Err(RuntimeBackendFailure {
                    retryable: false,
                    may_have_mutated: true,
                })
            } else {
                Ok(self.observation.clone().unwrap())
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
                ownership: recorded.ownership.clone(),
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
            self.observation = Some(RuntimeEnvironmentObservation::Present {
                environment_generation: recorded.environment_generation,
                app_server_process_generation: recorded.app_server_process_generation,
                running: true,
                retained_workspace: true,
                retained_codex_home: true,
                ownership: recorded.ownership.clone(),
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
            ownership: OwnershipProof {
                creation_nonce: creation_nonce.clone(),
                ..ownership(resource)
            },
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
            allowed_refs: BTreeSet::from(["refs/heads/main".to_owned()]),
            resource_ceiling: RuntimeResourceCeiling {
                cpus: Some(4.0),
                memory_bytes: Some(8 * 1024 * 1024 * 1024),
                gpu_enabled: false,
            },
            project_quota: quota(),
        }
    }

    fn launch(key: &str) -> RuntimeControllerRequest {
        RuntimeControllerRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            operation: RuntimeControllerOperation::LaunchRegisteredEnvironment,
            runtime_id: id("runtime-1"),
            project_id: Some(id("project-1")),
            environment_id: id("env-project-1"),
            profile_generation: Some(1),
            expected_environment_generation: None,
            idempotency_key: id(key),
            approved_ref: None,
            resources: None,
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
                    running: false,
                    retained_workspace: true,
                    retained_codex_home: true,
                    ownership: ownership("env-project-1"),
                },
            )
            .unwrap();
        controller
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
            running: false,
            retained_workspace: true,
            retained_codex_home: true,
            ownership: ownership(environment_id),
        }
    }

    fn launch_environment(environment_id: &str, key: &str) -> RuntimeControllerRequest {
        let mut request = launch(key);
        request.environment_id = id(environment_id);
        request
    }

    #[test]
    fn strict_request_shape_rejects_unknown_and_cross_operation_fields() {
        let mut value = serde_json::to_value(launch("key-1")).unwrap();
        value["command"] = serde_json::json!(["sh"]);
        assert!(serde_json::from_value::<RuntimeControllerRequest>(value).is_err());

        let mut invalid = launch("key-2");
        invalid.retain_state = Some(true);
        assert_eq!(
            invalid.validate().unwrap_err().code,
            RuntimeControllerErrorCode::Forbidden
        );
    }

    #[test]
    fn unregistered_environment_cannot_launch_or_create_compute() {
        let directory = TestDirectory::new();
        let mut controller = RuntimeController::open(
            directory.path().join("controller"),
            id("runtime-1"),
            quota(),
        )
        .unwrap();
        let mut backend = FakeBackend::default();
        let receipt = controller
            .handle(launch("unregistered"), &mut backend)
            .unwrap();
        assert_eq!(
            receipt.error_code,
            Some(RuntimeControllerErrorCode::Profile)
        );
        assert_eq!(backend.launches, 0);
    }

    #[test]
    fn duplicate_mutation_is_stable_and_changed_reuse_conflicts() {
        let directory = TestDirectory::new();
        let mut controller = controller(&directory);
        let mut backend = FakeBackend::default();
        let request = launch("key-1");
        let first = controller.handle(request.clone(), &mut backend).unwrap();
        let repeated = controller.handle(request, &mut backend).unwrap();
        assert_eq!(first, repeated);
        assert_eq!(backend.launches, 1);

        let mut changed = launch("key-1");
        changed.profile_generation = Some(2);
        let conflict = controller.handle(changed, &mut backend).unwrap();
        assert_eq!(
            conflict.error_code,
            Some(RuntimeControllerErrorCode::Conflict)
        );
        assert_eq!(backend.launches, 1);
    }

    #[test]
    fn only_the_exact_imported_environment_can_launch() {
        let directory = TestDirectory::new();
        let mut controller = controller(&directory);
        let mut backend = FakeBackend::default();

        let mut stale = launch("stale-profile");
        stale.profile_generation = Some(2);
        assert_eq!(
            controller.handle(stale, &mut backend).unwrap().error_code,
            Some(RuntimeControllerErrorCode::Profile)
        );

        let mut forbidden_ref = launch("forbidden-ref");
        forbidden_ref.approved_ref = Some("refs/heads/main".to_owned());
        assert_eq!(
            forbidden_ref.validate().unwrap_err().code,
            RuntimeControllerErrorCode::Forbidden
        );
        let mut another = launch("another-environment");
        another.environment_id = id("environment-2");
        assert!(another.validate().is_ok());
        assert_eq!(
            controller.handle(another, &mut backend).unwrap().error_code,
            Some(RuntimeControllerErrorCode::Ownership)
        );
        assert_eq!(backend.launches, 0);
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
                    launch_environment("environment-1", "launch-environment-1"),
                    &mut backend,
                )
                .unwrap()
                .outcome,
            RuntimeControllerOutcome::Launched
        );
        assert_eq!(
            controller
                .handle(
                    launch_environment("environment-2", "launch-environment-2"),
                    &mut backend,
                )
                .unwrap()
                .outcome,
            RuntimeControllerOutcome::Launched
        );
        assert_eq!(backend.launches, 2);
    }

    #[test]
    fn retained_stop_and_restart_are_generation_fenced() {
        let directory = TestDirectory::new();
        let mut controller = controller(&directory);
        let mut backend = FakeBackend::default();
        controller.handle(launch("launch-1"), &mut backend).unwrap();

        let stop = RuntimeControllerRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            operation: RuntimeControllerOperation::StopEnvironment,
            runtime_id: id("runtime-1"),
            project_id: Some(id("project-1")),
            environment_id: id("env-project-1"),
            profile_generation: Some(1),
            expected_environment_generation: Some(1),
            idempotency_key: id("stop-1"),
            approved_ref: None,
            resources: None,
            retain_state: Some(true),
        };
        let stopped = controller.handle(stop, &mut backend).unwrap();
        assert_eq!(stopped.outcome, RuntimeControllerOutcome::StoppedRetained);

        let restart = RuntimeControllerRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            operation: RuntimeControllerOperation::RestartEnvironment,
            runtime_id: id("runtime-1"),
            project_id: Some(id("project-1")),
            environment_id: id("env-project-1"),
            profile_generation: Some(1),
            expected_environment_generation: Some(1),
            idempotency_key: id("restart-1"),
            approved_ref: None,
            resources: None,
            retain_state: None,
        };
        let restarted = controller.handle(restart, &mut backend).unwrap();
        assert_eq!(restarted.outcome, RuntimeControllerOutcome::Restarted);
        assert_eq!(restarted.environment_generation, Some(1));
    }

    #[test]
    fn uncertain_launch_reconciles_after_restart_without_replay() {
        let directory = TestDirectory::new();
        let root = directory.path().join("controller");
        let mut controller = controller(&directory);
        let mut backend = FakeBackend {
            uncertain_launch: true,
            observe_unavailable: true,
            ..FakeBackend::default()
        };
        let request = launch("uncertain-1");
        let uncertain = controller.handle(request.clone(), &mut backend).unwrap();
        assert_eq!(
            uncertain.error_code,
            Some(RuntimeControllerErrorCode::Uncertain)
        );
        assert_eq!(backend.launches, 1);
        drop(controller);

        backend.observe_unavailable = false;
        let mut recovered = RuntimeController::open(root, id("runtime-1"), quota()).unwrap();
        let receipt = recovered.handle(request, &mut backend).unwrap();
        assert_eq!(receipt.outcome, RuntimeControllerOutcome::Launched);
        assert_eq!(backend.launches, 1);
    }

    #[test]
    fn foreign_observation_never_resolves_a_pending_launch() {
        let directory = TestDirectory::new();
        let mut controller = controller(&directory);
        let mut backend = FakeBackend {
            uncertain_launch: true,
            observe_unavailable: true,
            ..FakeBackend::default()
        };
        let request = launch("foreign-1");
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
        assert_eq!(backend.launches, 1);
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

    #[test]
    fn existing_project_keyed_profile_state_is_normalized_without_data_loss() {
        let directory = TestDirectory::new();
        let root = directory.path().join("controller");
        let controller = controller(&directory);
        drop(controller);

        let state_path = root.join("controller-state.json");
        let mut state: serde_json::Value =
            serde_json::from_slice(&fs::read(&state_path).unwrap()).unwrap();
        let profiles = state["profiles"].as_object_mut().unwrap();
        let stored = profiles.remove("profile-1").unwrap();
        profiles.insert("project-1".to_owned(), stored);
        fs::write(&state_path, serde_json::to_vec(&state).unwrap()).unwrap();

        let recovered = RuntimeController::open(root, id("runtime-1"), quota()).unwrap();
        assert!(recovered.profile(&id("profile-1")).is_some());
        drop(recovered);
        let normalized: serde_json::Value =
            serde_json::from_slice(&fs::read(&state_path).unwrap()).unwrap();
        assert!(normalized["profiles"].get("profile-1").is_some());
    }
}
