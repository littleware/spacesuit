use std::{
    cell::Cell,
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{
    configuration::Digest,
    host_control::{
        ErrorCategory, HostControlError, HostControlErrorCode, Id, Journal, JournalEvent,
        JournalRecord, ProviderDisposition, TerminalDisposition,
    },
};

use super::{
    CreateFreshRequest, DeleteClaim, DeleteClaimFence, DeleteHostResult, FreshClaim,
    FreshHostRegistration, FreshOutcome, RegisteredEnvironmentProfile, RuntimeControllerOutcome,
    RuntimeControllerQuota, RuntimeControllerReceipt, RuntimeControllerRemoteReceipt,
    RuntimeControllerRequest, RuntimeEnvironmentRecord,
    contract::{
        MAX_RUNTIME_CONTROLLER_ENVIRONMENTS, RUNTIME_CONTROLLER_CONTRACT_VERSION, fresh_bound,
        retained_version,
    },
};

const MAX_STATE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_JOURNAL_BYTES: u64 = 16 * 1024 * 1024;
const MAX_JOURNAL_RECORDS: usize = 32_768;
const MAX_JOURNAL_RECORD_BYTES: u64 = 2 * 1024;
const MAX_PROFILES: usize = MAX_RUNTIME_CONTROLLER_ENVIRONMENTS;
const MAX_RECEIPTS: usize = 16_384;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct StoredReceipt {
    pub request_digest: Digest,
    pub receipt: RuntimeControllerReceipt,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delete_fence: Option<DeleteClaimFence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_delete_fingerprint: Option<Digest>,
}

/// Frozen backend authority for deletion on the existing lifecycle worker.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct RuntimeDeleteIntent {
    pub resource_set_fingerprint: Digest,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<crate::operations::DestructivePreview>,
    pub deadline_ms: u64,
    pub deferred: bool,
    pub completed: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct PendingDelete {
    pub claim: DeleteClaim,
    pub claimed: bool,
    pub registration_removed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completion: Option<DeleteHostResult>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct PendingMutation {
    pub operation_id: Id,
    pub request_digest: Digest,
    pub request: RuntimeControllerRequest,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delete: Option<PendingDelete>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_delete: Option<RuntimeDeleteIntent>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct FreshCreation {
    pub request: CreateFreshRequest,
    pub claim: FreshClaim,
    pub project_quota: RuntimeControllerQuota,
    pub claimed_attempts: std::collections::BTreeSet<u8>,
    pub attempt_keys: Vec<Id>,
    pub cancelled: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct StoredFreshReceipt {
    pub request_digest: Digest,
    pub receipt: RuntimeControllerRemoteReceipt,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum MutationJournalProgress {
    Absent,
    Intent,
    ProviderObserved {
        disposition: ProviderDisposition,
        receipt_digest: Option<Digest>,
    },
    Terminal,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct DurableControllerState {
    pub contract_version: String,
    pub runtime_id: Id,
    pub installation_quota: RuntimeControllerQuota,
    pub profiles: BTreeMap<Id, RegisteredEnvironmentProfile>,
    #[serde(default)]
    pub retired_profile_generation: u64,
    pub environments: BTreeMap<Id, RuntimeEnvironmentRecord>,
    pub receipts: BTreeMap<Id, StoredReceipt>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending: Option<PendingMutation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fresh_host: Option<FreshHostRegistration>,
    #[serde(default)]
    pub fresh_revoked: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fresh_creations: BTreeMap<Id, FreshCreation>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fresh_receipts: BTreeMap<Id, StoredFreshReceipt>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fresh_pending: Option<Id>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub publications: BTreeMap<Id, super::publication::StoredPublication>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub projects: BTreeMap<Id, super::publication::StoredProjectDefinition>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub project_unregistrations: BTreeMap<Id, super::publication::StoredProjectUnregistration>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub runtime_launches: BTreeMap<Id, super::launch::RuntimeLaunchRecord>,
}

impl DurableControllerState {
    pub fn new(runtime_id: Id, installation_quota: RuntimeControllerQuota) -> Self {
        Self {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            runtime_id,
            installation_quota,
            profiles: BTreeMap::new(),
            retired_profile_generation: 0,
            environments: BTreeMap::new(),
            receipts: BTreeMap::new(),
            pending: None,
            fresh_host: None,
            fresh_revoked: false,
            fresh_creations: BTreeMap::new(),
            fresh_receipts: BTreeMap::new(),
            fresh_pending: None,
            publications: BTreeMap::new(),
            projects: BTreeMap::new(),
            project_unregistrations: BTreeMap::new(),
            runtime_launches: BTreeMap::new(),
        }
    }

    pub fn validate(&self) -> Result<(), HostControlError> {
        super::launch::validate_launches(self)?;
        self.installation_quota.validate()?;
        super::publication::validate_publications(self)?;
        if !retained_version(&self.contract_version)
            || self.profiles.len() > MAX_PROFILES
            || self.environments.len() > MAX_RUNTIME_CONTROLLER_ENVIRONMENTS
            || self.reserved_receipts() > MAX_RECEIPTS
            || self.fresh_creations.len() > self.fresh_receipts.len()
            || (self.pending.is_some() && self.fresh_pending.is_some())
            || self.installation_quota.max_environments as usize
                > MAX_RUNTIME_CONTROLLER_ENVIRONMENTS
        {
            return Err(HostControlError::invalid(
                "runtime-controller state is invalid or exceeds its bound",
            ));
        }
        let mut project_quotas = BTreeMap::new();
        if let Some(host) = &self.fresh_host {
            host.validate()?;
            if host.runtime_id != self.runtime_id {
                return Err(HostControlError::invalid("Fresh host runtime is crossed"));
            }
        }
        for (profile_id, profile) in &self.profiles {
            profile.validate()?;
            if profile_id != &profile.profile_id || profile.runtime_id != self.runtime_id {
                return Err(HostControlError::invalid(
                    "runtime-controller profile identity is inconsistent",
                ));
            }
            if project_quotas
                .insert(profile.project_id.clone(), profile.project_quota)
                .is_some_and(|quota| quota != profile.project_quota)
            {
                return Err(HostControlError::invalid(
                    "runtime-controller project profiles disagree on quota",
                ));
            }
        }
        let mut project_environment_counts = BTreeMap::<Id, usize>::new();
        let mut project_running_counts = BTreeMap::<Id, usize>::new();
        let mut installation_running = 0_usize;
        for (environment_id, environment) in &self.environments {
            environment.validate()?;
            if environment_id != &environment.environment_id
                || environment.runtime_id != self.runtime_id
                || self
                    .profiles
                    .get(&environment.profile_id)
                    .is_none_or(|profile| {
                        profile.project_id != environment.project_id
                            || profile.generation != environment.profile_generation
                    })
            {
                return Err(HostControlError::invalid(
                    "runtime-controller environment identity is inconsistent",
                ));
            }
            let count = project_environment_counts
                .entry(environment.project_id.clone())
                .or_default();
            *count = count.saturating_add(1);
            if project_quotas
                .get(&environment.project_id)
                .is_none_or(|quota| *count > quota.max_environments as usize)
            {
                return Err(HostControlError::invalid(
                    "runtime-controller project environment quota is exceeded",
                ));
            }
            if environment.running {
                installation_running = installation_running.saturating_add(1);
                let running = project_running_counts
                    .entry(environment.project_id.clone())
                    .or_default();
                *running = running.saturating_add(1);
                if project_quotas
                    .get(&environment.project_id)
                    .is_none_or(|quota| *running > quota.max_running_environments as usize)
                {
                    return Err(HostControlError::invalid(
                        "runtime-controller project running quota is exceeded",
                    ));
                }
            }
        }
        for (key, creation) in &self.fresh_creations {
            fresh_bound(creation, 4096)?;
            creation.project_quota.validate()?;
            if let Some(source) = &creation.claim.source_ref {
                source
                    .validate()
                    .map_err(|_| HostControlError::invalid("Fresh selection is invalid"))?;
            }
            super::RuntimeControllerRemoteRequest::CreateFresh(creation.request.clone())
                .validate()?;
            if key != &creation.request.idempotency_key
                || key != &creation.claim.creation_idempotency_key
                || creation.claim.runtime_id != self.runtime_id
                || creation.request.runtime_id != self.runtime_id
                || creation
                    .claimed_attempts
                    .iter()
                    .any(|attempt| *attempt == 0 || *attempt > creation.claim.attempt)
                || !(1..=3).contains(&creation.claim.attempt)
                || creation.attempt_keys.len() != usize::from(creation.claim.attempt)
                || creation.attempt_keys.last() != Some(&creation.claim.attempt_idempotency_key)
                || creation.attempt_keys.first() != Some(key)
                || creation.claim.request_digest
                    != super::RuntimeControllerRemoteRequest::CreateFresh(creation.request.clone())
                        .digest()?
                || creation.claim.project_id != creation.request.project_id
                || creation.claim.host_id != creation.request.host_id
                || creation.claim.host_generation != creation.request.host_generation
                || creation.claim.template_id != creation.request.template_id
                || creation.claim.template_revision != creation.request.template_revision
                || creation
                    .request
                    .source_ref
                    .as_ref()
                    .is_some_and(|source| creation.claim.source_ref.as_ref() != Some(source))
                || super::controller::operation_id(&creation.claim.request_digest)?
                    != creation.claim.operation_id
                || crate::environment::derive_environment_id(
                    creation.claim.project_id.as_str(),
                    &creation.claim.environment_instance_id,
                )
                .ok()
                .as_deref()
                    != Some(creation.claim.environment_id.as_str())
            {
                return Err(HostControlError::invalid(
                    "Fresh creation identity is inconsistent",
                ));
            }
            for (index, attempt_key) in creation.attempt_keys.iter().enumerate() {
                if !matches!(self.fresh_receipts.get(attempt_key).map(|stored| &stored.receipt), Some(RuntimeControllerRemoteReceipt::Fresh(receipt)) if receipt.creation_idempotency_key == *key && receipt.operation_id.as_ref() == Some(&creation.claim.operation_id) && receipt.attempt == Some((index + 1) as u8) && receipt.environment_id.as_ref() == Some(&creation.claim.environment_id) && receipt.project_id == creation.claim.project_id)
                {
                    return Err(HostControlError::invalid(
                        "Fresh attempt crosses its creation",
                    ));
                }
            }
        }
        for (key, stored) in &self.fresh_receipts {
            stored.receipt.validate()?;
            if !matches!(
                stored.receipt,
                RuntimeControllerRemoteReceipt::Fresh(_)
                    | RuntimeControllerRemoteReceipt::FreshCancel(_)
            ) || key != stored.receipt.idempotency_key()
                || stored.receipt.runtime_id() != &self.runtime_id
                || self.receipts.contains_key(key)
            {
                return Err(HostControlError::invalid(
                    "Fresh receipt identity is inconsistent",
                ));
            }
        }
        if let Some(key) = &self.fresh_pending {
            let creation = self
                .fresh_creations
                .get(key)
                .ok_or_else(|| HostControlError::invalid("Fresh reservation is missing"))?;
            let receipt = self
                .fresh_receipts
                .get(&creation.claim.attempt_idempotency_key)
                .ok_or_else(|| HostControlError::invalid("Fresh attempt is missing"))?;
            if !matches!(&receipt.receipt, RuntimeControllerRemoteReceipt::Fresh(value) if matches!(value.outcome, FreshOutcome::Pending | FreshOutcome::Uncertain))
                || self
                    .environments
                    .contains_key(&creation.claim.environment_id)
                || project_environment_counts
                    .get(&creation.claim.project_id)
                    .copied()
                    .unwrap_or(0)
                    + self.reserved_runtime_environments(Some(&creation.claim.project_id))
                    >= creation.project_quota.max_environments as usize
                || project_running_counts
                    .get(&creation.claim.project_id)
                    .copied()
                    .unwrap_or(0)
                    + self.reserved_runtime_running(Some(&creation.claim.project_id))
                    >= creation.project_quota.max_running_environments as usize
            {
                return Err(HostControlError::invalid(
                    "Fresh reservation is inconsistent or exceeds quota",
                ));
            }
            installation_running += 1;
        }
        if self.environments.len() + usize::from(self.fresh_pending.is_some())
            > self.installation_quota.max_environments as usize
            || installation_running > self.installation_quota.max_running_environments as usize
        {
            return Err(HostControlError::invalid(
                "runtime-controller installation environment quota is exceeded",
            ));
        }
        for (idempotency_key, stored) in &self.receipts {
            stored.receipt.validate()?;
            if let Some(fence) = &stored.delete_fence {
                fence.validate()?;
                if fence.request_digest != stored.request_digest
                    || fence.runtime_id != self.runtime_id
                    || fence.operation_id
                        != super::controller::operation_id(&stored.request_digest)?
                    || !matches!(stored.receipt.contract_version.as_str(), "3.0.0" | "5.0.0")
                    || !matches!(
                        stored.receipt.outcome,
                        RuntimeControllerOutcome::Deleted | RuntimeControllerOutcome::Failed
                    )
                {
                    return Err(HostControlError::invalid(
                        "Delete receipt fence is inconsistent",
                    ));
                }
            } else if stored.receipt.outcome == RuntimeControllerOutcome::Deleted
                && stored.runtime_delete_fingerprint.is_none()
            {
                return Err(HostControlError::invalid(
                    "Delete receipt omitted its original fence",
                ));
            }
            if stored.runtime_delete_fingerprint.is_some()
                && (stored.delete_fence.is_some()
                    || !matches!(
                        stored.receipt.outcome,
                        RuntimeControllerOutcome::Deleted
                            | RuntimeControllerOutcome::Uncertain
                            | RuntimeControllerOutcome::Observed
                    ))
            {
                return Err(HostControlError::invalid(
                    "runtime Delete receipt is inconsistent",
                ));
            }
            if idempotency_key != &stored.receipt.idempotency_key
                || stored.receipt.runtime_id != self.runtime_id
            {
                return Err(HostControlError::invalid(
                    "runtime-controller idempotency record is inconsistent",
                ));
            }
        }
        if let Some(pending) = &self.pending {
            pending.request.validate().map_err(|_| {
                HostControlError::invalid("runtime-controller pending intent is invalid")
            })?;
            if let Some(delete) = &pending.runtime_delete {
                let environment = self.environments.get(&pending.request.environment_id);
                if pending.delete.is_some()
                    || pending.request.operation
                        != super::RuntimeControllerOperation::DeleteEnvironment
                    || delete.deadline_ms == 0
                    || (delete.deferred && delete.completed)
                    || !environment.is_some_and(|environment| {
                        super::controller::runtime_owns_environment(
                            self,
                            &environment.environment_id,
                        ) && Some(&environment.project_id) == pending.request.project_id.as_ref()
                            && Some(environment.environment_generation)
                                == pending.request.expected_environment_generation
                            && Some(environment.profile_generation)
                                == pending.request.profile_generation
                    })
                {
                    return Err(HostControlError::invalid(
                        "runtime Delete intent is inconsistent",
                    ));
                }
            } else if let Some(delete) = &pending.delete {
                delete.claim.validate()?;
                fresh_bound(delete, 4096)?;
                let environment = self.environments.get(&pending.request.environment_id);
                let registration_matches = if delete.registration_removed {
                    environment.is_none() && !self.profiles.contains_key(&delete.claim.profile_id)
                } else {
                    environment.is_some_and(|environment| {
                        environment.profile_id == delete.claim.profile_id
                            && Some(environment.profile_generation)
                                == pending.request.profile_generation
                            && Some(environment.environment_generation)
                                == pending.request.expected_environment_generation
                            && Some(&environment.project_id) == pending.request.project_id.as_ref()
                    })
                };
                if delete.claim.request != pending.request
                    || delete.claim.operation_id != pending.operation_id
                    || delete.claim.request_digest != pending.request_digest
                    || !registration_matches
                    || (!delete.claimed
                        && (delete.registration_removed || delete.completion.is_some()))
                    || (delete.completion == Some(DeleteHostResult::Deleted)
                        && !delete.registration_removed)
                    || matches!(
                        delete.completion,
                        Some(DeleteHostResult::NoEffect {
                            error_code: super::RuntimeControllerErrorCode::Uncertain
                        })
                    )
                    || (matches!(delete.completion, Some(DeleteHostResult::NoEffect { .. }))
                        && delete.registration_removed)
                {
                    return Err(HostControlError::invalid(
                        "pending Delete identity or cleanup stage is inconsistent",
                    ));
                }
            } else if pending.request.operation
                == super::RuntimeControllerOperation::DeleteEnvironment
            {
                return Err(HostControlError::invalid(
                    "pending Delete omitted its frozen claim",
                ));
            }
            if !pending.request.is_mutation()
                || pending.request.runtime_id != self.runtime_id
                || super::controller::removal_request_digest(
                    &pending.request,
                    pending
                        .runtime_delete
                        .as_ref()
                        .and_then(|delete| delete.preview.as_ref()),
                )? != pending.request_digest
            {
                return Err(HostControlError::invalid(
                    "runtime-controller pending intent is inconsistent",
                ));
            }
        }
        Ok(())
    }

    fn reserved_receipts(&self) -> usize {
        self.receipts
            .len()
            .saturating_add(self.fresh_receipts.len())
            .saturating_add(self.publications.len().saturating_mul(2))
            .saturating_add(self.project_unregistrations.len())
            .saturating_add(self.runtime_launches.len())
            .saturating_add(
                self.runtime_launches
                    .values()
                    .map(|record| record.cancellation_keys.len() + record.retry_receipts.len())
                    .sum::<usize>(),
            )
            // Private administration cannot consume an admitted mutation's
            // terminal slot while its provider effect is still in progress.
            .saturating_add(usize::from(self.pending.as_ref().is_some_and(|pending| {
                !self.receipts.contains_key(&pending.request.idempotency_key)
            })))
    }

    pub fn has_capacity_for_receipt(&self, key: &Id) -> bool {
        self.receipts.contains_key(key)
            || self.fresh_receipts.contains_key(key)
            || self
                .pending
                .as_ref()
                .is_some_and(|pending| &pending.request.idempotency_key == key)
            || self.reserved_receipts() < MAX_RECEIPTS
    }

    pub(super) fn reserved_runtime_environments(&self, project: Option<&Id>) -> usize {
        self.runtime_launches
            .values()
            .filter(|record| {
                record.reserves()
                    && !self
                        .environments
                        .contains_key(&record.receipt.environment_id)
                    && project.is_none_or(|project| &record.request.project_id == project)
            })
            .count()
    }

    pub(super) fn reserved_runtime_running(&self, project: Option<&Id>) -> usize {
        self.runtime_launches
            .values()
            .filter(|record| {
                record.reserves()
                    && self
                        .environments
                        .get(&record.receipt.environment_id)
                        .is_none_or(|environment| !environment.running)
                    && project.is_none_or(|project| &record.request.project_id == project)
            })
            .count()
    }

    pub fn has_capacity_for_profile(&self, profile_id: &Id) -> bool {
        self.profiles.contains_key(profile_id) || self.profiles.len() < MAX_PROFILES
    }
}

pub(crate) struct RuntimeControllerStore {
    root: PathBuf,
    state_path: PathBuf,
    journal: Journal,
    _lock: File,
    requires_reopen: Cell<bool>,
}

impl RuntimeControllerStore {
    pub(super) fn root(&self) -> &Path {
        &self.root
    }

    pub fn open(
        root: impl Into<PathBuf>,
        runtime_id: Id,
        installation_quota: RuntimeControllerQuota,
    ) -> Result<(Self, DurableControllerState), HostControlError> {
        installation_quota.validate()?;
        let root = root.into();
        if !root.is_absolute() {
            return Err(HostControlError::invalid(
                "runtime-controller state root must be absolute",
            ));
        }
        ensure_directory(&root)?;
        let lock_path = root.join("controller.lock");
        reject_non_file(&lock_path)?;
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&lock_path)
            .map_err(|error| HostControlError::io("runtime-controller lock open", &error))?;
        lock.try_lock().map_err(|error| match error {
            std::fs::TryLockError::WouldBlock => {
                HostControlError::invalid("runtime-controller state already has an owner")
            }
            std::fs::TryLockError::Error(error) => {
                HostControlError::io("runtime-controller lock acquisition", &error)
            }
        })?;

        let state_path = root.join("controller-state.json");
        recover_replace(&state_path)?;
        let state = if state_path.exists() {
            read_state(&state_path)?
        } else {
            DurableControllerState::new(runtime_id.clone(), installation_quota)
        };
        state.validate()?;
        if state.runtime_id != runtime_id || state.installation_quota != installation_quota {
            return Err(HostControlError::invalid(
                "runtime-controller identity or installation quota changed",
            ));
        }

        let journal_path = root.join("controller-journal.jsonl");
        reject_bounded_file(&journal_path, MAX_JOURNAL_BYTES)?;
        let journal = Journal::open(journal_path)?;
        if journal.records().len() > MAX_JOURNAL_RECORDS {
            return Err(HostControlError::invalid(
                "runtime-controller journal exceeds its record bound",
            ));
        }
        let mut store = Self {
            root,
            state_path,
            journal,
            _lock: lock,
            requires_reopen: Cell::new(false),
        };
        store.reconcile_journal(&state)?;
        Ok((store, state))
    }

    pub fn save(&self, state: &DurableControllerState) -> Result<(), HostControlError> {
        self.save_with_directory_sync(state, sync_directory)
    }

    fn save_with_directory_sync(
        &self,
        state: &DurableControllerState,
        sync: impl FnOnce(&Path) -> Result<(), HostControlError>,
    ) -> Result<(), HostControlError> {
        self.ensure_writable()?;
        state.validate()?;
        let bytes = serde_json::to_vec(state)
            .map_err(|_| HostControlError::invalid("runtime-controller state cannot serialize"))?;
        if bytes.len() as u64 > MAX_STATE_BYTES {
            return Err(HostControlError::invalid(
                "runtime-controller state exceeds its byte bound",
            ));
        }
        recover_replace(&self.state_path)?;
        let stage = self.state_path.with_extension("json.new");
        let backup = self.state_path.with_extension("json.previous");
        write_new(&stage, &bytes)?;
        // Once replacement starts, an I/O error can leave either complete
        // snapshot on disk. Do not let a caller with the old in-memory state
        // overwrite a possibly committed receipt; reopening resolves it.
        self.requires_reopen.set(true);
        if self.state_path.exists() {
            if backup.exists() {
                fs::remove_file(&backup).map_err(|error| {
                    HostControlError::io("runtime-controller old backup removal", &error)
                })?;
            }
            fs::rename(&self.state_path, &backup).map_err(|error| {
                HostControlError::io("runtime-controller backup publish", &error)
            })?;
        }
        if let Err(error) = fs::rename(&stage, &self.state_path) {
            if backup.exists() && !self.state_path.exists() {
                let _ = fs::rename(&backup, &self.state_path);
            }
            return Err(HostControlError::io(
                "runtime-controller state publish",
                &error,
            ));
        }
        sync(&self.root)?;
        if backup.exists() {
            fs::remove_file(&backup).map_err(|error| {
                HostControlError::io("runtime-controller backup cleanup", &error)
            })?;
        }
        self.requires_reopen.set(false);
        Ok(())
    }

    pub(super) fn ensure_writable(&self) -> Result<(), HostControlError> {
        if self.requires_reopen.get() {
            Err(HostControlError::invalid(
                "runtime-controller state replacement is uncertain; reopen before another mutation",
            ))
        } else {
            Ok(())
        }
    }

    pub fn append(&mut self, event: JournalEvent) -> Result<(), HostControlError> {
        self.append_record(event).map(|_| ())
    }

    pub(super) fn journal_records(&self) -> &[JournalRecord] {
        self.journal.records()
    }

    pub(super) fn append_record(
        &mut self,
        event: JournalEvent,
    ) -> Result<JournalRecord, HostControlError> {
        self.ensure_writable()?;
        self.ensure_append_capacity(1)?;
        match self
            .journal
            .append(jiff::Timestamp::now().to_string(), event)
        {
            Ok(record) => Ok(record.clone()),
            Err(error) => {
                // A short write or failed sync may already have changed the
                // journal. Do not append from its stale in-memory tail again.
                self.requires_reopen.set(true);
                Err(error)
            }
        }
    }

    pub fn ensure_append_capacity(&self, additional: usize) -> Result<(), HostControlError> {
        if self.journal.records().len().saturating_add(additional) > MAX_JOURNAL_RECORDS {
            return Err(HostControlError::invalid(
                "runtime-controller journal has reached its record bound",
            ));
        }
        let size = fs::metadata(self.journal.path())
            .map_err(|error| HostControlError::io("runtime-controller journal size", &error))?
            .len();
        let reserved = u64::try_from(additional)
            .unwrap_or(u64::MAX)
            .saturating_mul(MAX_JOURNAL_RECORD_BYTES);
        if size.saturating_add(reserved) > MAX_JOURNAL_BYTES {
            return Err(HostControlError::invalid(
                "runtime-controller journal has reached its byte bound",
            ));
        }
        Ok(())
    }

    pub fn mutation_progress(
        &self,
        pending: &PendingMutation,
    ) -> Result<MutationJournalProgress, HostControlError> {
        self.operation_progress_with_effects(
            &pending.operation_id,
            &pending.request.idempotency_key,
            &pending.request_digest,
            pending.runtime_delete.is_some(),
        )
    }

    pub fn operation_progress(
        &self,
        operation_id: &Id,
        key: &Id,
        digest: &Digest,
    ) -> Result<MutationJournalProgress, HostControlError> {
        self.operation_progress_with_effects(operation_id, key, digest, false)
    }

    fn operation_progress_with_effects(
        &self,
        operation_id: &Id,
        key: &Id,
        digest: &Digest,
        removal_effects: bool,
    ) -> Result<MutationJournalProgress, HostControlError> {
        let mut progress = MutationJournalProgress::Absent;
        let mut last_matching_index = None;
        for (index, record) in self.journal.records().iter().enumerate() {
            let event_operation_id = match &record.event {
                JournalEvent::Intent { operation_id, .. }
                | JournalEvent::ProviderObserved { operation_id, .. }
                | JournalEvent::AdmissionNonceConsumed { operation_id, .. }
                | JournalEvent::Terminal { operation_id, .. } => operation_id,
            };
            if event_operation_id != operation_id {
                if removal_effects
                    && progress == MutationJournalProgress::Intent
                    && [
                        format!("{operation_id}-stop"),
                        format!("{operation_id}-remove"),
                    ]
                    .iter()
                    .any(|effect| effect == event_operation_id.as_str())
                {
                    last_matching_index = Some(index);
                }
                continue;
            }
            last_matching_index = Some(index);
            progress = match (&progress, &record.event) {
                (
                    MutationJournalProgress::Absent,
                    JournalEvent::Intent {
                        idempotency_key,
                        intent_digest,
                        ..
                    },
                ) if idempotency_key == key && intent_digest == digest => {
                    MutationJournalProgress::Intent
                }
                (
                    MutationJournalProgress::Intent,
                    JournalEvent::ProviderObserved {
                        disposition,
                        receipt_digest,
                        ..
                    },
                ) => MutationJournalProgress::ProviderObserved {
                    disposition: *disposition,
                    receipt_digest: receipt_digest.clone(),
                },
                (
                    MutationJournalProgress::ProviderObserved { .. },
                    JournalEvent::Terminal { .. },
                ) => MutationJournalProgress::Terminal,
                _ => return Err(journal_state_mismatch()),
            };
        }
        if !matches!(
            progress,
            MutationJournalProgress::Absent | MutationJournalProgress::Terminal
        ) && last_matching_index != self.journal.records().len().checked_sub(1)
        {
            return Err(journal_state_mismatch());
        }
        Ok(progress)
    }

    pub(crate) fn reconcile_journal(
        &mut self,
        state: &DurableControllerState,
    ) -> Result<(), HostControlError> {
        if let Some(key) = &state.fresh_pending {
            let creation = state
                .fresh_creations
                .get(key)
                .ok_or_else(journal_state_mismatch)?;
            let key = &creation.claim.attempt_idempotency_key;
            let stored = state
                .fresh_receipts
                .get(key)
                .ok_or_else(journal_state_mismatch)?;
            let operation_id = super::controller::operation_id(&stored.request_digest)?;
            return match self.operation_progress(&operation_id, key, &stored.request_digest)? {
                MutationJournalProgress::Absent => {
                    self.close_superseded_fresh_attempt(state, &creation.claim)?;
                    self.append(JournalEvent::Intent {
                        operation_id,
                        idempotency_key: key.clone(),
                        intent_digest: stored.request_digest.clone(),
                    })
                }
                MutationJournalProgress::Intent
                | MutationJournalProgress::ProviderObserved { .. } => Ok(()),
                MutationJournalProgress::Terminal => Err(journal_state_mismatch()),
            };
        }
        if let Some(pending) = &state.pending {
            return match self.mutation_progress(pending)? {
                MutationJournalProgress::Absent => {
                    if self.journal.records().last().is_some_and(|record| {
                        !matches!(record.event, JournalEvent::Terminal { .. })
                    }) {
                        return Err(journal_state_mismatch());
                    }
                    self.append(JournalEvent::Intent {
                        operation_id: pending.operation_id.clone(),
                        idempotency_key: pending.request.idempotency_key.clone(),
                        intent_digest: pending.request_digest.clone(),
                    })
                }
                MutationJournalProgress::Intent
                | MutationJournalProgress::ProviderObserved { .. } => Ok(()),
                MutationJournalProgress::Terminal => Err(journal_state_mismatch()),
            };
        }

        if self
            .journal
            .records()
            .last()
            .is_some_and(|record| super::launch::owns_journal_tail(state, &record.event))
        {
            // Runtime creation has durable identity before the effect but may
            // have no final provider record yet. Preserve that uncertainty for
            // its executor to inspect; native receipt synthesis does not apply.
            return Ok(());
        }

        if let Some(JournalEvent::Intent {
            operation_id,
            idempotency_key,
            intent_digest,
        }) = self
            .journal
            .records()
            .last()
            .map(|record| record.event.clone())
            && let Some(stored) = state.fresh_receipts.get(&idempotency_key)
        {
            if stored.request_digest != intent_digest
                || !matches!(&stored.receipt, RuntimeControllerRemoteReceipt::Fresh(receipt) if matches!(receipt.outcome, FreshOutcome::Created | FreshOutcome::Failed | FreshOutcome::Cancelled))
            {
                return Err(journal_state_mismatch());
            }
            self.append(JournalEvent::ProviderObserved { operation_id, disposition: if matches!(&stored.receipt, RuntimeControllerRemoteReceipt::Fresh(receipt) if receipt.outcome == FreshOutcome::Created) { ProviderDisposition::Succeeded } else { ProviderDisposition::Failed }, receipt_digest: Some(stored.receipt.digest()?) })?;
        }
        let Some(JournalEvent::ProviderObserved {
            operation_id,
            disposition,
            receipt_digest,
        }) = self
            .journal
            .records()
            .last()
            .map(|record| record.event.clone())
        else {
            return if self.journal.records().last().is_some_and(|record| {
                matches!(
                    record.event,
                    JournalEvent::Intent { .. } | JournalEvent::AdmissionNonceConsumed { .. }
                )
            }) {
                Err(journal_state_mismatch())
            } else {
                Ok(())
            };
        };

        let mut operation_records =
            self.journal
                .records()
                .iter()
                .filter(|record| match &record.event {
                    JournalEvent::Intent {
                        operation_id: candidate,
                        ..
                    }
                    | JournalEvent::ProviderObserved {
                        operation_id: candidate,
                        ..
                    }
                    | JournalEvent::AdmissionNonceConsumed {
                        operation_id: candidate,
                        ..
                    }
                    | JournalEvent::Terminal {
                        operation_id: candidate,
                        ..
                    } => candidate == &operation_id,
                });
        let intent_record = operation_records
            .next()
            .ok_or_else(journal_state_mismatch)?;
        let provider_record = operation_records
            .next()
            .ok_or_else(journal_state_mismatch)?;
        if operation_records.next().is_some() {
            return Err(journal_state_mismatch());
        }
        let (idempotency_key, intent_digest) = match &intent_record.event {
            JournalEvent::Intent {
                idempotency_key,
                intent_digest,
                ..
            } => (idempotency_key.clone(), intent_digest.clone()),
            _ => return Err(journal_state_mismatch()),
        };
        if provider_record.sequence != intent_record.sequence.saturating_add(1) {
            let runtime_delete = state
                .receipts
                .get(&idempotency_key)
                .is_some_and(|stored| stored.runtime_delete_fingerprint.is_some());
            let effects = [
                format!("{operation_id}-stop"),
                format!("{operation_id}-remove"),
            ];
            if !runtime_delete
                || self
                    .journal
                    .records()
                    .iter()
                    .filter(|record| {
                        record.sequence > intent_record.sequence
                            && record.sequence < provider_record.sequence
                    })
                    .any(|record| {
                        !effects.iter().any(|effect| {
                            effect == super::launch::event_operation(&record.event).as_str()
                        })
                    })
            {
                return Err(journal_state_mismatch());
            }
        }
        match &provider_record.event {
            JournalEvent::ProviderObserved {
                disposition: recorded_disposition,
                receipt_digest: recorded_receipt_digest,
                ..
            } if *recorded_disposition == disposition
                && recorded_receipt_digest == &receipt_digest => {}
            _ => return Err(journal_state_mismatch()),
        }
        if let Some(stored) = state.fresh_receipts.get(&idempotency_key) {
            if stored.request_digest != intent_digest
                || receipt_digest.as_ref() != Some(&stored.receipt.digest()?)
            {
                return Err(journal_state_mismatch());
            }
            return self.append(JournalEvent::Terminal {
                operation_id,
                disposition: if disposition == ProviderDisposition::Succeeded {
                    TerminalDisposition::Succeeded
                } else {
                    TerminalDisposition::Failed
                },
            });
        }
        let stored = state
            .receipts
            .get(&idempotency_key)
            .filter(|stored| stored.request_digest == intent_digest)
            .ok_or_else(journal_state_mismatch)?;
        let stored_receipt_digest = stored.receipt.digest()?;
        if receipt_digest.as_ref() != Some(&stored_receipt_digest) {
            return Err(journal_state_mismatch());
        }
        let terminal_disposition = terminal_disposition(&stored.receipt, disposition)?;
        self.append(JournalEvent::Terminal {
            operation_id,
            disposition: terminal_disposition,
        })
    }

    fn close_superseded_fresh_attempt(
        &mut self,
        state: &DurableControllerState,
        claim: &FreshClaim,
    ) -> Result<(), HostControlError> {
        let Some(last) = self.journal.records().last() else {
            return Ok(());
        };
        let operation = match &last.event {
            JournalEvent::Terminal { .. } => return Ok(()),
            JournalEvent::Intent { operation_id, .. }
            | JournalEvent::ProviderObserved { operation_id, .. } => operation_id.clone(),
            _ => return Err(journal_state_mismatch()),
        };
        let (key, stored) = state
            .fresh_receipts
            .iter()
            .find(|(_, stored)| {
                super::controller::operation_id(&stored.request_digest).as_ref() == Ok(&operation)
            })
            .ok_or_else(journal_state_mismatch)?;
        if !matches!(&stored.receipt, RuntimeControllerRemoteReceipt::Fresh(receipt) if receipt.outcome == FreshOutcome::Uncertain && receipt.operation_id.as_ref() == Some(&claim.operation_id) && receipt.attempt.is_some_and(|attempt| attempt + 1 == claim.attempt))
        {
            return Err(journal_state_mismatch());
        }
        let fingerprint = stored.receipt.digest()?;
        match self.operation_progress(&operation, key, &stored.request_digest)? {
            MutationJournalProgress::Intent => self.append(JournalEvent::ProviderObserved {
                operation_id: operation.clone(),
                disposition: ProviderDisposition::Partial,
                receipt_digest: Some(fingerprint.clone()),
            })?,
            MutationJournalProgress::ProviderObserved {
                disposition: ProviderDisposition::Partial,
                receipt_digest,
            } if receipt_digest.as_ref() == Some(&fingerprint) => {}
            _ => return Err(journal_state_mismatch()),
        }
        self.append(JournalEvent::Terminal {
            operation_id: operation,
            disposition: TerminalDisposition::Partial,
        })
    }
}

fn terminal_disposition(
    receipt: &RuntimeControllerReceipt,
    provider_disposition: ProviderDisposition,
) -> Result<TerminalDisposition, HostControlError> {
    match (receipt.outcome, provider_disposition) {
        (
            RuntimeControllerOutcome::StoppedRetained
            | RuntimeControllerOutcome::Restarted
            | RuntimeControllerOutcome::Deleted,
            ProviderDisposition::Succeeded,
        ) => Ok(TerminalDisposition::Succeeded),
        (
            RuntimeControllerOutcome::Failed,
            ProviderDisposition::Failed | ProviderDisposition::ContractMismatch,
        ) => Ok(TerminalDisposition::Failed),
        (RuntimeControllerOutcome::Uncertain, ProviderDisposition::Partial) => {
            Ok(TerminalDisposition::Partial)
        }
        _ => Err(journal_state_mismatch()),
    }
}

fn journal_state_mismatch() -> HostControlError {
    HostControlError::new(
        HostControlErrorCode::PartialState,
        ErrorCategory::Internal,
        "runtime-controller state and journal disagree",
        false,
    )
}

fn read_state(path: &Path) -> Result<DurableControllerState, HostControlError> {
    let metadata = fs::symlink_metadata(path)
        .map_err(|error| HostControlError::io("runtime-controller state inspection", &error))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() || metadata.len() > MAX_STATE_BYTES
    {
        return Err(HostControlError::invalid(
            "runtime-controller state is not a bounded regular file",
        ));
    }
    let mut file = File::open(path)
        .map_err(|error| HostControlError::io("runtime-controller state open", &error))?;
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.read_to_end(&mut bytes)
        .map_err(|error| HostControlError::io("runtime-controller state read", &error))?;
    if bytes.len() as u64 != metadata.len() {
        return Err(HostControlError::invalid(
            "runtime-controller state changed while being read",
        ));
    }
    serde_json::from_slice(&bytes)
        .map_err(|_| HostControlError::invalid("runtime-controller state is corrupt"))
}

pub(super) fn ensure_directory(path: &Path) -> Result<(), HostControlError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if is_link_or_reparse(&metadata) || !metadata.is_dir() => Err(
            HostControlError::invalid("runtime-controller root is not a regular directory"),
        ),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir_all(path).map_err(|error| {
                HostControlError::io("runtime-controller directory creation", &error)
            })?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                fs::set_permissions(path, fs::Permissions::from_mode(0o700)).map_err(|error| {
                    HostControlError::io("runtime-controller directory permissions", &error)
                })?;
            }
            Ok(())
        }
        Err(error) => Err(HostControlError::io(
            "runtime-controller directory inspection",
            &error,
        )),
    }
}

fn reject_bounded_file(path: &Path, maximum: u64) -> Result<(), HostControlError> {
    match fs::symlink_metadata(path) {
        Ok(metadata)
            if is_link_or_reparse(&metadata) || !metadata.is_file() || metadata.len() > maximum =>
        {
            Err(HostControlError::invalid(
                "runtime-controller file is not a bounded regular file",
            ))
        }
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(HostControlError::io(
            "runtime-controller file inspection",
            &error,
        )),
    }
}

fn reject_non_file(path: &Path) -> Result<(), HostControlError> {
    reject_bounded_file(path, u64::MAX)
}

fn recover_replace(path: &Path) -> Result<(), HostControlError> {
    let stage = path.with_extension("json.new");
    let backup = path.with_extension("json.previous");
    reject_non_file(path)?;
    reject_non_file(&stage)?;
    reject_non_file(&backup)?;
    if path.exists() {
        if stage.exists() {
            fs::remove_file(&stage).map_err(|error| {
                HostControlError::io("runtime-controller stale stage cleanup", &error)
            })?;
        }
        if backup.exists() {
            sync_directory(path.parent().ok_or_else(|| {
                HostControlError::invalid("runtime-controller state has no parent")
            })?)?;
            fs::remove_file(&backup).map_err(|error| {
                HostControlError::io("runtime-controller stale backup cleanup", &error)
            })?;
        }
    } else if backup.exists() {
        fs::rename(&backup, path)
            .map_err(|error| HostControlError::io("runtime-controller state recovery", &error))?;
        sync_directory(
            path.parent().ok_or_else(|| {
                HostControlError::invalid("runtime-controller state has no parent")
            })?,
        )?;
        if stage.exists() {
            fs::remove_file(&stage).map_err(|error| {
                HostControlError::io("runtime-controller orphan stage cleanup", &error)
            })?;
        }
    } else if stage.exists() {
        fs::remove_file(&stage).map_err(|error| {
            HostControlError::io("runtime-controller orphan state cleanup", &error)
        })?;
    }
    Ok(())
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<(), HostControlError> {
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options
        .open(path)
        .map_err(|error| HostControlError::io("runtime-controller state staging", &error))?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|error| HostControlError::io("runtime-controller state write", &error))
}

#[cfg(unix)]
pub(super) fn sync_directory(path: &Path) -> Result<(), HostControlError> {
    File::open(path)
        .and_then(|directory| directory.sync_all())
        .map_err(|error| HostControlError::io("runtime-controller directory sync", &error))
}

#[cfg(not(unix))]
pub(super) fn sync_directory(_path: &Path) -> Result<(), HostControlError> {
    Ok(())
}

pub(super) fn is_link_or_reparse(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt as _;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    #[test]
    fn failed_directory_sync_retains_the_previous_controller_snapshot() {
        let root = std::env::temp_dir().join(format!(
            "spacesuit-controller-state-sync-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let runtime_id = Id::new("runtime-1").unwrap();
        let quota = RuntimeControllerQuota {
            max_environments: 2,
            max_running_environments: 2,
        };
        let (store, state) =
            RuntimeControllerStore::open(&root, runtime_id.clone(), quota).unwrap();
        store.save(&state).unwrap();

        assert!(
            store
                .save_with_directory_sync(&state, |_| {
                    Err(HostControlError::backend_failure(false))
                })
                .is_err()
        );
        let state_path = root.join("controller-state.json");
        let backup = state_path.with_extension("json.previous");
        assert!(state_path.is_file());
        assert!(backup.is_file());

        fs::remove_file(&state_path).unwrap();
        drop(store);
        let (reopened, recovered) = RuntimeControllerStore::open(&root, runtime_id, quota).unwrap();
        assert_eq!(recovered, state);
        drop(reopened);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unacknowledged_replacement_cannot_be_overwritten_by_stale_memory() {
        let root = std::env::temp_dir().join(format!(
            "spacesuit-controller-state-uncertain-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let runtime = Id::new("runtime").unwrap();
        let quota = RuntimeControllerQuota {
            max_environments: 2,
            max_running_environments: 2,
        };
        let (store, old) = RuntimeControllerStore::open(&root, runtime.clone(), quota).unwrap();
        store.save(&old).unwrap();
        let mut next = old.clone();
        next.retired_profile_generation = 7;
        assert!(
            store
                .save_with_directory_sync(&next, |_| Err(HostControlError::backend_failure(false)))
                .is_err()
        );
        let committed_bytes = fs::read(root.join("controller-state.json")).unwrap();
        assert!(store.save(&old).is_err());
        assert_eq!(
            fs::read(root.join("controller-state.json")).unwrap(),
            committed_bytes
        );
        drop(store);
        let (store, recovered) = RuntimeControllerStore::open(&root, runtime, quota).unwrap();
        assert_eq!(recovered, next);
        store.save(&recovered).unwrap();
        drop(store);
        fs::remove_dir_all(root).unwrap();
    }
}
