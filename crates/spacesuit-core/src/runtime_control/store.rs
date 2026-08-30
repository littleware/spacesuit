use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{
    configuration::Digest,
    host_control::{HostControlError, Id, Journal, JournalEvent},
};

use super::{
    RegisteredEnvironmentProfile, RuntimeControllerQuota, RuntimeControllerReceipt,
    RuntimeControllerRequest, RuntimeEnvironmentRecord,
    contract::RUNTIME_CONTROLLER_CONTRACT_VERSION,
};

const MAX_STATE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_JOURNAL_BYTES: u64 = 16 * 1024 * 1024;
const MAX_JOURNAL_RECORDS: usize = 32_768;
const MAX_JOURNAL_RECORD_BYTES: u64 = 2 * 1024;
const MAX_ENVIRONMENTS: usize = 4_096;
const MAX_PROFILES: usize = MAX_ENVIRONMENTS;
const MAX_RECEIPTS: usize = 16_384;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct StoredReceipt {
    pub request_digest: Digest,
    pub receipt: RuntimeControllerReceipt,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct PendingMutation {
    pub operation_id: Id,
    pub request_digest: Digest,
    pub request: RuntimeControllerRequest,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creation_nonce: Option<Id>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct DurableControllerState {
    pub contract_version: String,
    pub runtime_id: Id,
    pub installation_quota: RuntimeControllerQuota,
    pub profiles: BTreeMap<Id, RegisteredEnvironmentProfile>,
    pub environments: BTreeMap<Id, RuntimeEnvironmentRecord>,
    pub receipts: BTreeMap<Id, StoredReceipt>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending: Option<PendingMutation>,
}

impl DurableControllerState {
    pub fn new(runtime_id: Id, installation_quota: RuntimeControllerQuota) -> Self {
        Self {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            runtime_id,
            installation_quota,
            profiles: BTreeMap::new(),
            environments: BTreeMap::new(),
            receipts: BTreeMap::new(),
            pending: None,
        }
    }

    pub fn validate(&self) -> Result<(), HostControlError> {
        self.installation_quota.validate()?;
        if self.contract_version != RUNTIME_CONTROLLER_CONTRACT_VERSION
            || self.profiles.len() > MAX_PROFILES
            || self.environments.len() > MAX_ENVIRONMENTS
            || self.receipts.len() > MAX_RECEIPTS
            || self.installation_quota.max_environments as usize > MAX_ENVIRONMENTS
        {
            return Err(HostControlError::invalid(
                "runtime-controller state is invalid or exceeds its bound",
            ));
        }
        let mut project_quotas = BTreeMap::new();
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
        if self.environments.len() > self.installation_quota.max_environments as usize
            || installation_running > self.installation_quota.max_running_environments as usize
        {
            return Err(HostControlError::invalid(
                "runtime-controller installation environment quota is exceeded",
            ));
        }
        for (idempotency_key, stored) in &self.receipts {
            stored.receipt.validate()?;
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
            if !pending.request.is_mutation()
                || pending.request.runtime_id != self.runtime_id
                || pending.request.digest()? != pending.request_digest
                || pending.creation_nonce.is_some()
            {
                return Err(HostControlError::invalid(
                    "runtime-controller pending intent is inconsistent",
                ));
            }
        }
        Ok(())
    }

    pub fn has_capacity_for_receipt(&self, key: &Id) -> bool {
        self.receipts.contains_key(key) || self.receipts.len() < MAX_RECEIPTS
    }

    pub fn has_capacity_for_profile(&self, profile_id: &Id) -> bool {
        self.profiles.contains_key(profile_id) || self.profiles.len() < MAX_PROFILES
    }

    fn normalize_profile_keys(&mut self) -> Result<bool, HostControlError> {
        if self
            .profiles
            .iter()
            .all(|(key, profile)| key == &profile.profile_id)
        {
            return Ok(false);
        }

        let profiles = std::mem::take(&mut self.profiles);
        let mut normalized = BTreeMap::new();
        for (key, profile) in profiles {
            if key != profile.project_id && key != profile.profile_id {
                return Err(HostControlError::invalid(
                    "runtime-controller profile key is neither its legacy project identity nor its profile identity",
                ));
            }
            if normalized
                .insert(profile.profile_id.clone(), profile)
                .is_some()
            {
                return Err(HostControlError::invalid(
                    "runtime-controller profile identity is duplicated",
                ));
            }
        }
        self.profiles = normalized;
        Ok(true)
    }
}

pub(crate) struct RuntimeControllerStore {
    root: PathBuf,
    state_path: PathBuf,
    journal: Journal,
    _lock: File,
}

impl RuntimeControllerStore {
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
        let mut state = if state_path.exists() {
            read_state(&state_path)?
        } else {
            DurableControllerState::new(runtime_id.clone(), installation_quota)
        };
        let normalized_profile_keys = state.normalize_profile_keys()?;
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
        let store = Self {
            root,
            state_path,
            journal,
            _lock: lock,
        };
        if normalized_profile_keys {
            store.save(&state)?;
        }
        Ok((store, state))
    }

    pub fn save(&self, state: &DurableControllerState) -> Result<(), HostControlError> {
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
        sync_directory(&self.root);
        if backup.exists() {
            fs::remove_file(&backup).map_err(|error| {
                HostControlError::io("runtime-controller backup cleanup", &error)
            })?;
        }
        Ok(())
    }

    pub fn append(&mut self, event: JournalEvent) -> Result<(), HostControlError> {
        self.ensure_append_capacity(1)?;
        self.journal
            .append(jiff::Timestamp::now().to_string(), event)?;
        Ok(())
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

fn ensure_directory(path: &Path) -> Result<(), HostControlError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => Err(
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
            if metadata.file_type().is_symlink()
                || !metadata.is_file()
                || metadata.len() > maximum =>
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
            fs::remove_file(&backup).map_err(|error| {
                HostControlError::io("runtime-controller stale backup cleanup", &error)
            })?;
        }
    } else if backup.exists() {
        fs::rename(&backup, path)
            .map_err(|error| HostControlError::io("runtime-controller state recovery", &error))?;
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

fn sync_directory(path: &Path) {
    if let Ok(directory) = File::open(path) {
        let _ = directory.sync_all();
    }
}
