use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use crate::backend::RuntimeTarget;
use crate::configuration::Digest;
use crate::host_control::{HostControlError, Id, Journal, JournalRecord};

use super::diagnostics::MAX_DIAGNOSTIC_BYTES;
use super::{
    ContractRecordReference, DiagnosticBundleResult, DiagnosticDestination, DiagnosticPreview,
    DiagnosticSnapshot, EnvironmentStateRecord, LifecycleState, NamedRuntime,
    ProjectRuntimeBinding,
};

/// Maximum serialized size of an owned persisted contract record.
pub const MAX_CONTRACT_RECORD_BYTES: u64 = 16 * 1024 * 1024;

const SETTINGS_CONTENTION: &str = "runtime settings are being changed by another operation";

/// The one host-owned operations state root. Environment records are replaced
/// through a recoverable staging/backup sequence while the file is locked.
pub struct OperationsStore {
    root: PathBuf,
}

/// Holds the installation-wide lock that serializes environment activation
/// against removal of the complete environment set.
#[must_use]
pub struct EnvironmentSetGuard {
    _lock: OperationLock,
}

struct OperationLock {
    file: File,
    held: bool,
}

impl OperationLock {
    fn unlock(mut self) -> std::io::Result<()> {
        self.file.unlock()?;
        self.held = false;
        Ok(())
    }
}

impl Drop for OperationLock {
    fn drop(&mut self) {
        if self.held {
            // Closing one descriptor is insufficient while a duplicate remains
            // alive, for example during concurrent child process creation.
            let _ = self.file.unlock();
        }
    }
}

impl OperationsStore {
    pub fn for_current_user() -> Result<Self, HostControlError> {
        let root = dirs::data_local_dir()
            .ok_or_else(|| HostControlError::invalid("native user data directory is unavailable"))?
            .join("spacesuit");
        Self::open(root)
    }

    pub fn open(root: impl Into<PathBuf>) -> Result<Self, HostControlError> {
        let root = root.into();
        if !root.is_absolute() {
            return Err(HostControlError::invalid(
                "operations state root must be absolute",
            ));
        }
        inspect_optional_directory(&root)?;
        Ok(Self { root })
    }

    pub fn preview_diagnostics(
        &self,
        snapshot: DiagnosticSnapshot,
        destination: &DiagnosticDestination,
        selection: &Digest,
    ) -> Result<DiagnosticPreview, HostControlError> {
        let preview = DiagnosticPreview::create(&snapshot, destination, selection)?;
        let bytes = snapshot.into_pending_bytes(selection)?;
        let (_lock, path) = self.lock_diagnostic_snapshot()?;
        replace_locked_record(&path, &bytes)?;
        Ok(preview)
    }

    pub fn create_diagnostic_bundle(
        &self,
        destination: &DiagnosticDestination,
        selection: &Digest,
        consent: &Id,
    ) -> Result<DiagnosticBundleResult, HostControlError> {
        let (_lock, path) = self.lock_diagnostic_snapshot()?;
        if !path.exists() {
            return Err(HostControlError::destructive_refused());
        }
        let bytes =
            read_bounded_file_limit(&path, "diagnostic snapshot read", MAX_DIAGNOSTIC_BYTES)?;
        let snapshot = DiagnosticSnapshot::from_pending_bytes(&bytes, selection)?;
        let preview = DiagnosticPreview::create(&snapshot, destination, selection)?;
        let result = preview.write_bundle(&snapshot, destination, selection, consent)?;
        fs::remove_file(&path).map_err(|error| {
            HostControlError::io(
                "diagnostic snapshot cleanup after archive publication",
                &error,
            )
        })?;
        sync_directory(&self.root);
        Ok(result)
    }

    fn lock_diagnostic_snapshot(&self) -> Result<(OperationLock, PathBuf), HostControlError> {
        ensure_directory(&self.root)?;
        let lock = locked_file(
            &self.root.join("diagnostic-preview.lock"),
            "diagnostic preview is being used by another operation",
        )?;
        let path = self.root.join("diagnostic-preview.json");
        recover_interrupted_replace(&path)?;
        Ok((lock, path))
    }

    pub fn lock_environment_set(&self) -> Result<EnvironmentSetGuard, HostControlError> {
        ensure_directory(&self.root)?;
        Ok(EnvironmentSetGuard {
            _lock: locked_file(
                &self.root.join("environment-set.lock"),
                "environment state is being changed by another operation",
            )?,
        })
    }

    /// Foreground operations wait for the current holder without taking over
    /// its lock. SSH settings preparation and opportunistic workers use the
    /// nonblocking acquisition above to avoid waiting on their own open files.
    pub fn wait_for_environment_set(&self) -> Result<EnvironmentSetGuard, HostControlError> {
        self.wait_for_environment_set_until(Instant::now() + Duration::from_secs(45))
    }

    fn wait_for_environment_set_until(
        &self,
        deadline: Instant,
    ) -> Result<EnvironmentSetGuard, HostControlError> {
        loop {
            match self.lock_environment_set() {
                Ok(guard) => return Ok(guard),
                Err(error)
                    if error.message
                        == "environment state is being changed by another operation"
                        && Instant::now() < deadline =>
                {
                    thread::sleep(Duration::from_millis(50));
                }
                Err(error) => return Err(error),
            }
        }
    }

    pub fn read_runtime<T: RuntimeTarget>(
        &self,
        name: &Id,
    ) -> Result<Option<NamedRuntime<T>>, HostControlError> {
        let runtime: Option<NamedRuntime<T>> = self.read_runtime_setting("runtime", name)?;
        if runtime
            .as_ref()
            .is_some_and(|runtime| runtime.name != *name)
        {
            return Err(HostControlError::invalid(
                "runtime setting identity differs from its name",
            ));
        }
        Ok(runtime)
    }

    pub fn write_runtime<T: RuntimeTarget>(
        &self,
        runtime: &NamedRuntime<T>,
    ) -> Result<(), HostControlError> {
        self.write_runtime_setting("runtime", &runtime.name, runtime)
    }

    /// Enumerate saved connections without discovering or starting a backend.
    pub fn runtimes<T: RuntimeTarget>(&self) -> Result<Vec<NamedRuntime<T>>, HostControlError> {
        let directory = self.root.join("runtime-settings");
        inspect_optional_directory(&directory)?;
        if !directory.exists() {
            return Ok(Vec::new());
        }
        let (_lock, paths) = lock_runtime_settings_for_read(&directory, || {
            runtime_setting_paths(&directory, "runtime-")
        })?;
        let mut runtimes = Vec::<NamedRuntime<T>>::new();
        for path in paths {
            if !regular_file_exists(&path)? {
                // Recovery discarded an orphaned staging file.
                continue;
            }
            let runtime: NamedRuntime<T> =
                serde_json::from_slice(&read_bounded_file(&path, "runtime listing")?).map_err(
                    |_| HostControlError::invalid("runtime setting is corrupt or unsupported"),
                )?;
            if path != self.runtime_setting_path("runtime", &runtime.name) {
                return Err(HostControlError::invalid(
                    "runtime setting identity differs from its name",
                ));
            }
            runtimes.push(runtime);
        }
        runtimes.sort_by(|left, right| left.name.cmp(&right.name));
        Ok(runtimes)
    }

    /// Generated setup progress shares the native operations store. The shared
    /// setup owner supplies its closed type and holds the installation lock.
    pub fn read_runtime_installation<T: serde::de::DeserializeOwned>(
        &self,
        name: &Id,
    ) -> Result<Option<T>, HostControlError> {
        self.read_runtime_setting("installation", name)
    }

    pub fn write_runtime_installation<T: serde::Serialize>(
        &self,
        name: &Id,
        installation: &T,
    ) -> Result<(), HostControlError> {
        self.write_runtime_setting("installation", name, installation)
    }

    pub fn open_runtime_journal(&self, name: &Id) -> Result<Journal, HostControlError> {
        ensure_directory(&self.root)?;
        let directory = self.root.join("runtime-settings");
        ensure_directory(&directory)?;
        let path = self.runtime_setting_path("installation", name);
        Journal::open(path.with_extension("journal.jsonl"))
    }

    /// Forget only the completed installation and this machine's matching
    /// selections. The caller holds the environment-set lock and has already
    /// recorded successful remote cleanup in the retained operation journal.
    pub fn forget_runtime<T: RuntimeTarget, S: serde::Serialize>(
        &self,
        expected: &NamedRuntime<T>,
        installation: &S,
    ) -> Result<(), HostControlError> {
        let directory = self.root.join("runtime-settings");
        inspect_optional_directory(&directory)?;
        if !directory.exists() {
            return Ok(());
        }
        let _lock = locked_file(&directory.join("settings.lock"), SETTINGS_CONTENTION)?;
        let installation_path = self.runtime_setting_path("installation", &expected.name);
        let runtime_path = self.runtime_setting_path("runtime", &expected.name);
        let mut selected = Vec::new();
        for (path, value) in [
            (runtime_path, serde_json::to_value(expected)),
            (installation_path, serde_json::to_value(installation)),
        ] {
            recover_interrupted_replace(&path)?;
            if path.exists() {
                let current: serde_json::Value =
                    serde_json::from_slice(&read_bounded_file(&path, "runtime removal read")?)
                        .map_err(|_| {
                            HostControlError::invalid("runtime setting is corrupt or unsupported")
                        })?;
                if current
                    != value.map_err(|_| {
                        HostControlError::invalid("runtime setting could not be serialized")
                    })?
                {
                    return Err(HostControlError::destructive_refused());
                }
                selected.push(path);
            }
        }
        for path in runtime_setting_paths(&directory, "project-")? {
            recover_interrupted_replace(&path)?;
            if !regular_file_exists(&path)? {
                continue;
            }
            let binding: ProjectRuntimeBinding =
                serde_json::from_slice(&read_bounded_file(&path, "project runtime selection")?)
                    .map_err(|_| {
                        HostControlError::invalid(
                            "project runtime selection is corrupt or unsupported",
                        )
                    })?;
            if binding.matches(expected) {
                if path != self.runtime_setting_path("project", &binding.project_id) {
                    return Err(HostControlError::destructive_refused());
                }
                selected.push(path);
            }
        }
        // Leave the installation record until all other selections are gone,
        // so an interrupted local cleanup still has its original retry identity.
        selected
            .sort_by_key(|path| path == &self.runtime_setting_path("installation", &expected.name));
        for path in selected {
            fs::remove_file(path).map_err(|error| {
                HostControlError::io("completed runtime setting removal", &error)
            })?;
            sync_directory(&directory);
        }
        Ok(())
    }

    pub fn read_project_runtime(
        &self,
        project_id: &Id,
    ) -> Result<Option<ProjectRuntimeBinding>, HostControlError> {
        let binding: Option<ProjectRuntimeBinding> =
            self.read_runtime_setting("project", project_id)?;
        if binding
            .as_ref()
            .is_some_and(|binding| binding.project_id != *project_id)
        {
            return Err(HostControlError::invalid(
                "saved runtime belongs to another project",
            ));
        }
        Ok(binding)
    }

    pub fn write_project_runtime(
        &self,
        binding: &ProjectRuntimeBinding,
    ) -> Result<(), HostControlError> {
        self.write_runtime_setting("project", &binding.project_id, binding)
    }

    fn runtime_setting_path(&self, kind: &str, identity: &Id) -> PathBuf {
        let digest = crate::configuration::Digest::of_text(identity.as_str());
        self.root
            .join("runtime-settings")
            .join(format!("{kind}-{}.json", &digest.as_str()[7..]))
    }

    fn read_runtime_setting<T: serde::de::DeserializeOwned>(
        &self,
        kind: &str,
        identity: &Id,
    ) -> Result<Option<T>, HostControlError> {
        let path = self.runtime_setting_path(kind, identity);
        let directory = path.parent().expect("runtime setting has a parent");
        inspect_optional_directory(directory)?;
        if !directory.exists() {
            return Ok(None);
        }
        let (_lock, _) =
            lock_runtime_settings_for_read(directory, || Ok(std::slice::from_ref(&path)))?;
        if !regular_file_exists(&path)? {
            return Ok(None);
        }
        serde_json::from_slice(&read_bounded_file(&path, "runtime setting read")?)
            .map(Some)
            .map_err(|_| HostControlError::invalid("runtime setting is corrupt or unsupported"))
    }

    fn write_runtime_setting<T: serde::Serialize>(
        &self,
        kind: &str,
        identity: &Id,
        setting: &T,
    ) -> Result<(), HostControlError> {
        let path = self.runtime_setting_path(kind, identity);
        let directory = path.parent().expect("runtime setting has a parent");
        ensure_directory(&self.root)?;
        ensure_directory(directory)?;
        let _lock = locked_file(&directory.join("settings.lock"), SETTINGS_CONTENTION)?;
        recover_interrupted_replace(&path)?;
        let bytes = serde_json::to_vec(setting)
            .map_err(|_| HostControlError::invalid("runtime setting could not be serialized"))?;
        replace_locked_record(&path, &bytes)
    }

    pub fn write_environment(
        &self,
        state: &EnvironmentStateRecord,
    ) -> Result<(), HostControlError> {
        state.validate()?;
        ensure_directory(&self.root)?;
        ensure_directory(&self.root.join("environments"))?;
        let directory = self
            .project_directory(&state.project_id, true)?
            .ok_or_else(|| {
                HostControlError::invalid("operations state directory is unavailable")
            })?;
        let path = directory.join(format!("{}.json", state.environment_id));
        let lock_path = directory.join(format!("{}.lock", state.environment_id));
        let lock = locked_file(
            &lock_path,
            "the environment record is being changed by another operation",
        )?;
        recover_interrupted_replace(&path)?;

        let bytes = serde_json::to_vec(state)
            .map_err(|_| HostControlError::invalid("environment state could not be serialized"))?;
        replace_locked_record(&path, &bytes)?;
        lock.unlock()
            .map_err(|error| HostControlError::io("state lock release", &error))?;
        Ok(())
    }

    pub fn read_environment(
        &self,
        project_id: &Id,
        environment_id: &Id,
    ) -> Result<Option<EnvironmentStateRecord>, HostControlError> {
        let Some(directory) = self.project_directory(project_id, false)? else {
            return Ok(None);
        };
        let path = directory.join(format!("{environment_id}.json"));
        let lock_path = directory.join(format!("{environment_id}.lock"));
        let lock = locked_file(
            &lock_path,
            "the environment record is being changed by another operation",
        )?;
        recover_interrupted_replace(&path)?;
        let result = match File::open(&path) {
            Ok(mut file) => {
                let mut bytes = Vec::new();
                file.read_to_end(&mut bytes)
                    .map_err(|error| HostControlError::io("environment state read", &error))?;
                let state: EnvironmentStateRecord =
                    serde_json::from_slice(&bytes).map_err(|_| {
                        HostControlError::invalid("environment state is corrupt or unsupported")
                    })?;
                state.validate()?;
                if &state.project_id != project_id || &state.environment_id != environment_id {
                    return Err(HostControlError::invalid(
                        "environment state identity does not match its selected location",
                    ));
                }
                Some(state)
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => {
                return Err(HostControlError::io("environment state open", &error));
            }
        };
        lock.unlock()
            .map_err(|error| HostControlError::io("state lock release", &error))?;
        Ok(result)
    }

    /// Read every recorded environment for one project in stable environment
    /// identity order. A record disappearing between listing and reading is a
    /// concurrent state change, so callers must retry rather than acting on a
    /// partial snapshot.
    pub fn environment_states(
        &self,
        project_id: &Id,
    ) -> Result<Vec<EnvironmentStateRecord>, HostControlError> {
        let mut states = Vec::new();
        for environment_id in self.environment_ids(project_id)? {
            let state = self
                .read_environment(project_id, &environment_id)?
                .ok_or_else(|| {
                    HostControlError::invalid(
                        "recorded environment state changed during enumeration",
                    )
                })?;
            states.push(state);
        }
        Ok(states)
    }

    /// Read every recorded environment in stable project and environment
    /// identity order.
    pub fn all_environment_states(&self) -> Result<Vec<EnvironmentStateRecord>, HostControlError> {
        let mut states = Vec::new();
        for project_id in self.project_ids()? {
            states.extend(self.environment_states(&project_id)?);
        }
        Ok(states)
    }

    /// Remove one exact inert environment record and its operation journal.
    /// The per-environment lock file remains as the stable synchronization
    /// object for any concurrent or later operation using the same identity.
    pub fn remove_inert_environment(
        &self,
        expected: &EnvironmentStateRecord,
    ) -> Result<(), HostControlError> {
        expected.validate()?;
        if expected.lifecycle != LifecycleState::Absent
            || expected.plan_fingerprint.is_some()
            || expected.backend.is_some()
            || expected.image.is_some()
            || expected.codex.is_some()
            || expected.session.is_some()
            || !expected.resources.is_empty()
        {
            return Err(HostControlError::invalid(
                "environment state removal requires an absent record with no retained state",
            ));
        }
        let Some(directory) = self.project_directory(&expected.project_id, false)? else {
            return Ok(());
        };
        let path = directory.join(format!("{}.json", expected.environment_id));
        let journal_path = directory.join(format!("{}.journal.jsonl", expected.environment_id));
        let lock_path = directory.join(format!("{}.lock", expected.environment_id));
        let lock = locked_file(
            &lock_path,
            "the environment record is being changed by another operation",
        )?;
        recover_interrupted_replace(&path)?;

        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
                return Err(HostControlError::invalid(
                    "environment state is not a regular file",
                ));
            }
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                lock.unlock()
                    .map_err(|error| HostControlError::io("state lock release", &error))?;
                return Ok(());
            }
            Err(error) => {
                return Err(HostControlError::io(
                    "environment state removal inspection",
                    &error,
                ));
            }
        };
        let expected_bytes = serde_json::to_vec(expected)
            .map_err(|_| HostControlError::invalid("environment state could not be serialized"))?;
        let mut file = File::open(&path)
            .map_err(|error| HostControlError::io("environment state removal read", &error))?;
        let mut actual_bytes = Vec::with_capacity(metadata.len() as usize);
        file.read_to_end(&mut actual_bytes)
            .map_err(|error| HostControlError::io("environment state removal read", &error))?;
        drop(file);
        if actual_bytes.len() as u64 != metadata.len() {
            return Err(HostControlError::invalid(
                "environment state changed while it was read for removal",
            ));
        }
        let actual: EnvironmentStateRecord =
            serde_json::from_slice(&actual_bytes).map_err(|_| {
                HostControlError::invalid("environment state is corrupt or unsupported")
            })?;
        actual.validate()?;
        if actual.project_id != expected.project_id
            || actual.environment_id != expected.environment_id
        {
            return Err(HostControlError::invalid(
                "environment state identity does not match its selected location",
            ));
        }
        if actual != *expected || actual_bytes != expected_bytes {
            return Err(HostControlError::invalid(
                "environment state changed before removal",
            ));
        }

        let journal_exists = match fs::symlink_metadata(&journal_path) {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
                return Err(HostControlError::invalid(
                    "operation journal is not a regular file",
                ));
            }
            Ok(_) => true,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
            Err(error) => {
                return Err(HostControlError::io(
                    "operation journal removal inspection",
                    &error,
                ));
            }
        };
        if journal_exists {
            fs::remove_file(&journal_path)
                .map_err(|error| HostControlError::io("operation journal removal", &error))?;
            sync_directory(&directory);
        }
        fs::remove_file(&path)
            .map_err(|error| HostControlError::io("environment state removal", &error))?;
        sync_directory(&directory);
        lock.unlock()
            .map_err(|error| HostControlError::io("state lock release", &error))?;
        Ok(())
    }

    pub fn environment_ids(&self, project_id: &Id) -> Result<Vec<Id>, HostControlError> {
        let Some(directory) = self.project_directory(project_id, false)? else {
            return Ok(Vec::new());
        };
        let mut ids = Vec::new();
        for entry in fs::read_dir(directory)
            .map_err(|error| HostControlError::io("environment state listing", &error))?
        {
            let entry =
                entry.map_err(|error| HostControlError::io("environment state listing", &error))?;
            let file_type = entry
                .file_type()
                .map_err(|error| HostControlError::io("environment state inspection", &error))?;
            if !file_type.is_file() {
                continue;
            }
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            let id = name
                .strip_suffix(".json")
                .or_else(|| name.strip_suffix(".json.new"))
                .or_else(|| name.strip_suffix(".json.previous"));
            let Some(id) = id else {
                continue;
            };
            if let Ok(id) = Id::new(id) {
                ids.push(id);
            }
        }
        ids.sort();
        ids.dedup();
        Ok(ids)
    }

    pub fn project_ids(&self) -> Result<Vec<Id>, HostControlError> {
        let directory = self.root.join("environments");
        if !directory.exists() {
            return Ok(Vec::new());
        }
        inspect_optional_directory(&directory)?;
        let mut ids = Vec::new();
        for entry in fs::read_dir(directory)
            .map_err(|error| HostControlError::io("project state listing", &error))?
        {
            let entry =
                entry.map_err(|error| HostControlError::io("project state listing", &error))?;
            let file_type = entry
                .file_type()
                .map_err(|error| HostControlError::io("project state inspection", &error))?;
            if !file_type.is_dir() || file_type.is_symlink() {
                continue;
            }
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            if let Ok(id) = Id::new(name)
                && !self.environment_ids(&id)?.is_empty()
            {
                ids.push(id);
            }
        }
        ids.sort();
        ids.dedup();
        Ok(ids)
    }

    /// Persist one immutable, digest-addressed typed contract record. Existing
    /// bytes are reused only after their canonical digest is verified.
    pub fn write_contract_record(
        &self,
        reference: &ContractRecordReference,
        bytes: &[u8],
    ) -> Result<(), HostControlError> {
        validate_contract_record(reference, bytes)?;
        ensure_directory(&self.root)?;
        let directory = self.root.join("contract-records");
        ensure_directory(&directory)?;
        let path = contract_record_path(&directory, reference)?;
        let stage = path.with_extension("json.new");
        let lock_path = directory.join("records.lock");
        let lock = locked_file(
            &lock_path,
            "contract records are being changed by another operation",
        )?;
        reject_existing_non_file(&path)?;
        reject_existing_non_file(&stage)?;
        if path.exists() {
            let existing = read_bounded_file(&path, "contract record")?;
            validate_contract_record(reference, &existing)?;
            lock.unlock()
                .map_err(|error| HostControlError::io("contract record lock release", &error))?;
            return Ok(());
        }
        if stage.exists() {
            fs::remove_file(&stage)
                .map_err(|error| HostControlError::io("contract record staging cleanup", &error))?;
        }
        write_new_file(&stage, bytes)?;
        fs::rename(&stage, &path)
            .map_err(|error| HostControlError::io("contract record publish", &error))?;
        sync_directory(&directory);
        lock.unlock()
            .map_err(|error| HostControlError::io("contract record lock release", &error))?;
        Ok(())
    }

    pub fn read_contract_record(
        &self,
        reference: &ContractRecordReference,
    ) -> Result<Vec<u8>, HostControlError> {
        let directory = self.root.join("contract-records");
        inspect_optional_directory(&directory)?;
        if !directory.exists() {
            return Err(HostControlError::invalid(
                "referenced contract record is unavailable",
            ));
        }
        let path = contract_record_path(&directory, reference)?;
        reject_existing_non_file(&path)?;
        let bytes = read_bounded_file(&path, "contract record")?;
        validate_contract_record(reference, &bytes)?;
        Ok(bytes)
    }

    /// Remove one exact immutable record after its environment state has been
    /// durably advanced to a different reference.
    pub fn remove_contract_record(
        &self,
        reference: &ContractRecordReference,
    ) -> Result<(), HostControlError> {
        let directory = self.root.join("contract-records");
        inspect_optional_directory(&directory)?;
        if !directory.exists() {
            return Ok(());
        }
        let path = contract_record_path(&directory, reference)?;
        let lock_path = directory.join("records.lock");
        let lock = locked_file(
            &lock_path,
            "contract records are being changed by another operation",
        )?;
        match fs::symlink_metadata(&path) {
            Ok(_) => {
                let bytes = read_bounded_file(&path, "contract record")?;
                validate_contract_record(reference, &bytes)?;
                fs::remove_file(&path)
                    .map_err(|error| HostControlError::io("contract record removal", &error))?;
                sync_directory(&directory);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(HostControlError::io(
                    "contract record removal inspection",
                    &error,
                ));
            }
        }
        lock.unlock()
            .map_err(|error| HostControlError::io("contract record lock release", &error))?;
        Ok(())
    }

    pub fn journal_records(
        &self,
        project_id: &Id,
        environment_id: &Id,
    ) -> Result<Vec<JournalRecord>, HostControlError> {
        Ok(self
            .open_existing_journal(project_id, environment_id)?
            .map_or_else(Vec::new, |journal| journal.records().to_vec()))
    }

    pub fn open_existing_journal(
        &self,
        project_id: &Id,
        environment_id: &Id,
    ) -> Result<Option<Journal>, HostControlError> {
        let Some(directory) = self.project_directory(project_id, false)? else {
            return Ok(None);
        };
        let path = directory.join(format!("{environment_id}.journal.jsonl"));
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => Err(
                HostControlError::invalid("operation journal is not a regular file"),
            ),
            Ok(_) => Journal::open(path).map(Some),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(HostControlError::io("operation journal inspection", &error)),
        }
    }

    pub fn open_or_create_journal(
        &self,
        project_id: &Id,
        environment_id: &Id,
    ) -> Result<Journal, HostControlError> {
        ensure_directory(&self.root)?;
        ensure_directory(&self.root.join("environments"))?;
        let directory = self.project_directory(project_id, true)?.ok_or_else(|| {
            HostControlError::invalid("operations state directory is unavailable")
        })?;
        Journal::open(directory.join(format!("{environment_id}.journal.jsonl")))
    }

    fn project_directory(
        &self,
        project_id: &Id,
        create: bool,
    ) -> Result<Option<PathBuf>, HostControlError> {
        let directory = self.root.join("environments").join(project_id.as_str());
        if create {
            ensure_directory(&directory)?;
            Ok(Some(directory))
        } else if directory.exists() {
            inspect_optional_directory(&directory)?;
            Ok(Some(directory))
        } else {
            Ok(None)
        }
    }
}

fn contract_record_path(
    directory: &Path,
    reference: &ContractRecordReference,
) -> Result<PathBuf, HostControlError> {
    let digest = reference
        .record_digest
        .as_str()
        .strip_prefix("sha256:")
        .filter(|value| value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .ok_or_else(|| HostControlError::invalid("contract record digest is invalid"))?;
    Ok(directory.join(format!("{digest}.json")))
}

fn validate_contract_record(
    reference: &ContractRecordReference,
    bytes: &[u8],
) -> Result<(), HostControlError> {
    if bytes.len() as u64 > MAX_CONTRACT_RECORD_BYTES {
        return Err(HostControlError::invalid(
            "contract record exceeds its bounded size",
        ));
    }
    let value: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|_| HostControlError::invalid("contract record is not valid JSON"))?;
    let digest = crate::configuration::Digest::of_json(&value)
        .map_err(|_| HostControlError::invalid("contract record is not canonicalizable"))?;
    if digest != reference.record_digest {
        return Err(HostControlError::invalid(
            "contract record digest does not match its reference",
        ));
    }
    Ok(())
}

fn read_bounded_file(path: &Path, operation: &'static str) -> Result<Vec<u8>, HostControlError> {
    read_bounded_file_limit(path, operation, MAX_CONTRACT_RECORD_BYTES)
}

fn read_bounded_file_limit(
    path: &Path,
    operation: &'static str,
    limit: u64,
) -> Result<Vec<u8>, HostControlError> {
    let metadata =
        fs::symlink_metadata(path).map_err(|error| HostControlError::io(operation, &error))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() || metadata.len() > limit {
        return Err(HostControlError::invalid(
            "contract record is not a bounded regular file",
        ));
    }
    let file = File::open(path).map_err(|error| HostControlError::io(operation, &error))?;
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| HostControlError::io(operation, &error))?;
    if bytes.len() as u64 != metadata.len() {
        return Err(HostControlError::invalid(
            "contract record changed while it was read",
        ));
    }
    Ok(bytes)
}

fn inspect_optional_directory(path: &Path) -> Result<(), HostControlError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => Err(
            HostControlError::invalid("operations state path is not a regular directory"),
        ),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(HostControlError::io(
            "operations state directory inspection",
            &error,
        )),
    }
}

// A crash can leave a setting visible only through its backup or staging file.
fn runtime_setting_paths(directory: &Path, prefix: &str) -> Result<Vec<PathBuf>, HostControlError> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(directory)
        .map_err(|error| HostControlError::io("runtime settings listing", &error))?
    {
        let entry =
            entry.map_err(|error| HostControlError::io("runtime settings listing", &error))?;
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        let record = name
            .strip_suffix(".previous")
            .or_else(|| name.strip_suffix(".new"))
            .unwrap_or(name);
        let Some(hash) = record
            .strip_prefix(prefix)
            .and_then(|filename| filename.strip_suffix(".json"))
        else {
            continue;
        };
        if Digest::try_from(format!("sha256:{hash}")).is_err() {
            if record == name {
                return Err(HostControlError::invalid(
                    "runtime setting filename is invalid",
                ));
            }
            // A replacement written by this store always has a digest in its name.
            continue;
        }
        paths.push(directory.join(record));
    }
    paths.sort_unstable();
    paths.dedup();
    Ok(paths)
}

fn lock_runtime_settings_for_read<P: AsRef<[PathBuf]>>(
    directory: &Path,
    select_paths: impl Fn() -> Result<P, HostControlError>,
) -> Result<(OperationLock, P), HostControlError> {
    let lock_path = directory.join("settings.lock");
    let reader = lock_file_with(&lock_path, SETTINGS_CONTENTION, File::try_lock_shared)?;
    let paths = select_paths()?;
    for path in paths.as_ref() {
        if regular_file_exists(&path.with_extension("json.new"))?
            || regular_file_exists(&path.with_extension("json.previous"))?
        {
            // A writer may finish or change the selection between acquisitions.
            drop(reader);
            let writer = locked_file(&lock_path, SETTINGS_CONTENTION)?;
            let current = select_paths()?;
            for path in current.as_ref() {
                recover_interrupted_replace(path)?;
            }
            return Ok((writer, current));
        }
    }
    Ok((reader, paths))
}

fn locked_file(path: &Path, contention: &'static str) -> Result<OperationLock, HostControlError> {
    lock_file_with(path, contention, File::try_lock)
}

fn lock_file_with(
    path: &Path,
    contention: &'static str,
    try_lock: fn(&File) -> Result<(), std::fs::TryLockError>,
) -> Result<OperationLock, HostControlError> {
    reject_existing_non_file(path)?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)
        .map_err(|error| HostControlError::io("state lock open", &error))?;
    try_lock(&file).map_err(|error| match error {
        std::fs::TryLockError::WouldBlock => HostControlError::invalid(contention),
        std::fs::TryLockError::Error(error) => {
            HostControlError::io("state lock acquisition", &error)
        }
    })?;
    Ok(OperationLock { file, held: true })
}

fn recover_interrupted_replace(path: &Path) -> Result<(), HostControlError> {
    let stage = path.with_extension("json.new");
    let backup = path.with_extension("json.previous");
    reject_existing_non_file(&stage)?;
    reject_existing_non_file(&backup)?;
    reject_existing_non_file(path)?;
    if path.exists() {
        if stage.exists() {
            fs::remove_file(&stage)
                .map_err(|error| HostControlError::io("stale state staging cleanup", &error))?;
        }
        if backup.exists() {
            fs::remove_file(&backup)
                .map_err(|error| HostControlError::io("stale state backup cleanup", &error))?;
        }
    } else if backup.exists() {
        fs::rename(&backup, path)
            .map_err(|error| HostControlError::io("state recovery", &error))?;
        if stage.exists() {
            fs::remove_file(&stage)
                .map_err(|error| HostControlError::io("state staging cleanup", &error))?;
        }
    } else if stage.exists() {
        fs::remove_file(&stage)
            .map_err(|error| HostControlError::io("orphan state staging cleanup", &error))?;
    }
    Ok(())
}

fn replace_locked_record(path: &Path, bytes: &[u8]) -> Result<(), HostControlError> {
    let stage = path.with_extension("json.new");
    let backup = path.with_extension("json.previous");
    reject_existing_non_file(&stage)?;
    write_new_file(&stage, bytes)?;
    if path.exists() {
        reject_existing_non_file(path)?;
        if backup.exists() {
            fs::remove_file(&backup)
                .map_err(|error| HostControlError::io("old state backup removal", &error))?;
        }
        fs::rename(path, &backup)
            .map_err(|error| HostControlError::io("state backup publish", &error))?;
    }
    if let Err(error) = fs::rename(&stage, path) {
        if backup.exists() && !path.exists() {
            let _ = fs::rename(&backup, path);
        }
        return Err(HostControlError::io("state publish", &error));
    }
    sync_directory(path.parent().expect("state record has a parent"));
    if backup.exists() {
        fs::remove_file(&backup)
            .map_err(|error| HostControlError::io("state backup cleanup", &error))?;
    }
    Ok(())
}

fn ensure_directory(path: &Path) -> Result<(), HostControlError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => Err(
            HostControlError::invalid("operations state path is not a regular directory"),
        ),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir_all(path).map_err(|error| {
                HostControlError::io("operations state directory creation", &error)
            })?;
            let metadata = fs::symlink_metadata(path).map_err(|error| {
                HostControlError::io("operations state directory inspection", &error)
            })?;
            if metadata.file_type().is_symlink() || !metadata.is_dir() {
                Err(HostControlError::invalid(
                    "operations state path is not a regular directory",
                ))
            } else {
                Ok(())
            }
        }
        Err(error) => Err(HostControlError::io(
            "operations state directory inspection",
            &error,
        )),
    }
}

fn reject_existing_non_file(path: &Path) -> Result<(), HostControlError> {
    regular_file_exists(path).map(|_| ())
}

fn regular_file_exists(path: &Path) -> Result<bool, HostControlError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => Err(
            HostControlError::invalid("operations state file is not a regular file"),
        ),
        Ok(_) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(HostControlError::io("operations state inspection", &error)),
    }
}

fn write_new_file(path: &Path, bytes: &[u8]) -> Result<(), HostControlError> {
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .map_err(|error| HostControlError::io("state staging", &error))?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|error| HostControlError::io("state staging write", &error))
}

fn sync_directory(path: &Path) {
    if let Ok(directory) = File::open(path) {
        let _ = directory.sync_all();
    }
}

#[cfg(test)]
#[path = "diagnostic_store_tests.rs"]
mod diagnostic_tests;

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{OperationsStore, contract_record_path};
    use crate::{
        configuration::Digest,
        host_control::{Id, test_support::TestDirectory},
        operations::{
            ContractRecordReference, EnvironmentStateRecord, LifecycleState, ResolvedSchemaVersions,
        },
    };

    fn state() -> EnvironmentStateRecord {
        EnvironmentStateRecord::new(
            Id::new("project-1").unwrap(),
            Id::new("environment-1").unwrap(),
            LifecycleState::Absent,
            None,
            ResolvedSchemaVersions::current(),
            None,
            None,
            None,
            None,
            Vec::new(),
            "2026-08-22T12:00:00Z",
        )
        .unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn operation_lock_ends_with_owner_even_when_descriptor_is_retained() {
        // FR-HOST-CONTROL-005-CONCURRENCY: a duplicated descriptor, including
        // one temporarily retained during child creation, is not a lock owner.
        let directory = TestDirectory::new();
        let path = directory.path().join("state.lock");
        let owner = super::locked_file(&path, "busy").unwrap();
        let retained_descriptor = owner.file.try_clone().unwrap();
        assert!(super::locked_file(&path, "busy").is_err());

        drop(owner);
        let next_owner = super::locked_file(&path, "busy")
            .expect("the completed operation must release its lock");
        drop(retained_descriptor);
        assert!(super::locked_file(&path, "busy").is_err());
        drop(next_owner);
        assert!(super::locked_file(&path, "busy").is_ok());
    }

    #[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
    struct Target(Digest);
    impl crate::backend::RuntimeTarget for Target {
        fn provider(&self) -> crate::backend::ProviderKind {
            crate::backend::ProviderKind::Kubernetes
        }
        fn fingerprint(&self) -> &Digest {
            &self.0
        }
    }

    fn test_runtime() -> crate::operations::NamedRuntime<Target> {
        crate::operations::NamedRuntime {
            name: Id::new("local").unwrap(),
            runtime_id: Id::new("selected").unwrap(),
            target: Target(Digest::of_text("target")),
        }
    }

    #[test]
    fn runtime_readers_share_committed_settings_and_exclude_writers() {
        // TC-ACC-HOST-CONTROL-001: exercise lookup and enumeration with a live reader.
        let directory = TestDirectory::new();
        let store = OperationsStore::open(directory.path().join("state")).unwrap();
        let runtime = test_runtime();
        store.write_runtime(&runtime).unwrap();
        let settings_lock = store.root.join("runtime-settings/settings.lock");
        let reader = fs::File::open(&settings_lock).unwrap();
        reader.try_lock_shared().unwrap();
        assert_eq!(
            store.read_runtime(&runtime.name).unwrap().as_ref(),
            Some(&runtime)
        );
        assert_eq!(
            store.runtimes::<Target>().unwrap().as_slice(),
            std::slice::from_ref(&runtime)
        );
        assert!(store.write_runtime(&runtime).is_err());
        reader.unlock().unwrap();
        let writer = super::locked_file(&settings_lock, "busy").unwrap();
        assert!(store.read_runtime::<Target>(&runtime.name).is_err());
        assert!(store.runtimes::<Target>().is_err());
        drop(writer);
        store.write_runtime(&runtime).unwrap();
    }

    #[test]
    fn runtime_readers_recover_interrupted_replacements_only_with_exclusive_access() {
        // TC-ACC-HOST-CONTROL-001: recover a missing published file during a listing or a lookup.
        for listing in [true, false] {
            let directory = TestDirectory::new();
            let store = OperationsStore::open(directory.path().join("state")).unwrap();
            let runtime = test_runtime();
            store.write_runtime(&runtime).unwrap();
            let path = store.runtime_setting_path("runtime", &runtime.name);
            let backup = path.with_extension("json.previous");
            let stage = path.with_extension("json.new");
            fs::rename(&path, &backup).unwrap();
            fs::write(&stage, b"unpublished").unwrap();
            let reader = fs::File::open(path.with_file_name("settings.lock")).unwrap();
            reader.try_lock_shared().unwrap();
            assert!(store.read_runtime::<Target>(&runtime.name).is_err());
            assert!(store.runtimes::<Target>().is_err());
            assert!(!path.exists() && backup.is_file() && stage.is_file());
            reader.unlock().unwrap();
            if listing {
                assert_eq!(
                    store.runtimes::<Target>().unwrap().as_slice(),
                    std::slice::from_ref(&runtime)
                );
            } else {
                assert_eq!(
                    store.read_runtime(&runtime.name).unwrap().as_ref(),
                    Some(&runtime)
                );
            }
            assert!(path.is_file() && !backup.exists() && !stage.exists());
        }
    }

    #[test]
    fn runtime_listing_discards_only_staging_files_owned_by_the_store() {
        // TC-ACC-HOST-CONTROL-001: recovery only touches generated record paths.
        let directory = TestDirectory::new();
        let store = OperationsStore::open(directory.path().join("state")).unwrap();
        let runtime = test_runtime();
        store.write_runtime(&runtime).unwrap();
        let path = store.runtime_setting_path("runtime", &runtime.name);
        let stage = path.with_extension("json.new");
        fs::rename(&path, &stage).unwrap();
        let unrelated = path.with_file_name("runtime-notes.json.new");
        fs::write(&unrelated, b"notes").unwrap();

        assert!(store.runtimes::<Target>().unwrap().is_empty());
        assert!(!path.exists() && !stage.exists());
        assert_eq!(fs::read(&unrelated).unwrap(), b"notes");
        let reader = fs::File::open(path.with_file_name("settings.lock")).unwrap();
        reader.try_lock_shared().unwrap();
        assert!(store.runtimes::<Target>().unwrap().is_empty());
    }

    #[test]
    fn completed_runtime_forgetting_preserves_other_selections_and_refuses_changed_records() {
        // K27: local cleanup shares the original installation identity, remains
        // resumable after absence, and must not discard another runtime's data.
        let directory = TestDirectory::new();
        let store = OperationsStore::open(directory.path().join("state")).unwrap();
        let selected = crate::operations::NamedRuntime {
            name: Id::new("selected").unwrap(),
            runtime_id: Id::new("original").unwrap(),
            target: Target(Digest::of_text("selected target")),
        };
        let foreign = crate::operations::NamedRuntime {
            name: Id::new("foreign").unwrap(),
            runtime_id: Id::new("other").unwrap(),
            target: Target(Digest::of_text("foreign target")),
        };
        let owned_project = selected.bind_project(Id::new("selected-project").unwrap());
        let foreign_project = foreign.bind_project(Id::new("foreign-project").unwrap());
        let installation = serde_json::json!({"runtimeId":"original", "stage":"complete"});
        store.write_runtime(&selected).unwrap();
        store.write_runtime(&foreign).unwrap();
        store
            .write_runtime_installation(&selected.name, &installation)
            .unwrap();
        store.write_project_runtime(&owned_project).unwrap();
        store.write_project_runtime(&foreign_project).unwrap();
        let mut replacement = selected.clone();
        replacement.runtime_id = Id::new("replacement").unwrap();
        store.write_runtime(&replacement).unwrap();
        assert!(store.forget_runtime(&selected, &installation).is_err());
        assert_eq!(
            store.read_runtime::<Target>(&selected.name).unwrap(),
            Some(replacement)
        );
        assert_eq!(
            store
                .read_project_runtime(&owned_project.project_id)
                .unwrap(),
            Some(owned_project.clone())
        );
        store.write_runtime(&selected).unwrap();
        store
            .write_runtime_installation(
                &selected.name,
                &serde_json::json!({"runtimeId":"original", "stage":"changed"}),
            )
            .unwrap();
        assert!(store.forget_runtime(&selected, &installation).is_err());
        assert_eq!(
            store.read_runtime::<Target>(&selected.name).unwrap(),
            Some(selected.clone())
        );
        store
            .write_runtime_installation(&selected.name, &installation)
            .unwrap();
        // A project binding may have only its backup at the time of removal.
        for binding in [&owned_project, &foreign_project] {
            let path = store.runtime_setting_path("project", &binding.project_id);
            fs::rename(&path, path.with_extension("json.previous")).unwrap();
        }
        let reader = fs::File::open(store.root.join("runtime-settings/settings.lock")).unwrap();
        reader.try_lock_shared().unwrap();
        assert!(store.forget_runtime(&selected, &installation).is_err());
        reader.unlock().unwrap();
        store.forget_runtime(&selected, &installation).unwrap();
        store.forget_runtime(&selected, &installation).unwrap();
        assert!(
            store
                .read_runtime::<Target>(&selected.name)
                .unwrap()
                .is_none()
        );
        assert!(
            store
                .read_runtime_installation::<serde_json::Value>(&selected.name)
                .unwrap()
                .is_none()
        );
        assert!(
            store
                .read_project_runtime(&owned_project.project_id)
                .unwrap()
                .is_none()
        );
        assert_eq!(
            store.read_runtime::<Target>(&foreign.name).unwrap(),
            Some(foreign)
        );
        assert_eq!(
            store
                .read_project_runtime(&foreign_project.project_id)
                .unwrap(),
            Some(foreign_project)
        );
    }

    #[test]
    fn environment_set_lock_serializes_activation_and_global_removal() {
        let directory = TestDirectory::new();
        let store = OperationsStore::open(directory.path().join("state")).unwrap();
        let first = store.lock_environment_set().unwrap();
        assert!(store.lock_environment_set().is_err());
        drop(first);
        assert!(store.lock_environment_set().is_ok());
    }

    #[test]
    fn environment_set_wait_serializes_after_the_current_holder() {
        use std::sync::mpsc;

        let directory = TestDirectory::new();
        let store = OperationsStore::open(directory.path().join("state")).unwrap();
        let holder = store.lock_environment_set().unwrap();
        let (started_tx, started_rx) = mpsc::channel();
        let (result_tx, result_rx) = mpsc::channel();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                started_tx.send(()).unwrap();
                result_tx.send(store.wait_for_environment_set()).unwrap();
            });
            started_rx
                .recv_timeout(super::Duration::from_secs(5))
                .unwrap();
            assert!(matches!(
                result_rx.recv_timeout(super::Duration::from_millis(150)),
                Err(mpsc::RecvTimeoutError::Timeout)
            ));
            drop(holder);
            let next = result_rx
                .recv_timeout(super::Duration::from_secs(5))
                .unwrap()
                .unwrap();
            assert!(store.lock_environment_set().is_err());
            drop(next);
        });
        assert!(store.lock_environment_set().is_ok());
    }

    #[test]
    fn environment_set_wait_is_bounded_and_preserves_the_holder() {
        let directory = TestDirectory::new();
        let store = OperationsStore::open(directory.path().join("state")).unwrap();
        let holder = store.lock_environment_set().unwrap();
        assert!(
            store
                .wait_for_environment_set_until(
                    super::Instant::now() + super::Duration::from_millis(75),
                )
                .is_err()
        );
        assert!(store.lock_environment_set().is_err());
        drop(holder);
        assert!(
            store
                .wait_for_environment_set_until(super::Instant::now())
                .is_ok()
        );
    }

    #[test]
    fn environment_set_wait_returns_non_contention_errors_without_waiting() {
        let directory = TestDirectory::new();
        let root = directory.path().join("state");
        let lock = root.join("environment-set.lock");
        fs::create_dir_all(&lock).unwrap();
        let store = OperationsStore::open(root).unwrap();
        let started = super::Instant::now();
        assert!(
            store
                .wait_for_environment_set_until(started + super::Duration::from_secs(5))
                .is_err()
        );
        assert!(started.elapsed() < super::Duration::from_secs(2));
        assert!(lock.is_dir());
    }

    #[test]
    fn state_replace_and_replay_are_identity_checked() {
        let directory = TestDirectory::new();
        let store = OperationsStore::open(directory.path().join("state")).unwrap();
        let mut expected = state();
        store.write_environment(&expected).unwrap();
        expected.lifecycle = LifecycleState::Stopped;
        store.write_environment(&expected).unwrap();
        let actual = store
            .read_environment(&expected.project_id, &expected.environment_id)
            .unwrap()
            .unwrap();
        assert_eq!(actual.lifecycle, LifecycleState::Stopped);
    }

    #[test]
    fn interrupted_replace_restores_the_last_complete_record() {
        let directory = TestDirectory::new();
        let root = directory.path().join("state");
        let store = OperationsStore::open(&root).unwrap();
        let expected = state();
        store.write_environment(&expected).unwrap();
        let path = root
            .join("environments")
            .join("project-1")
            .join("environment-1.json");
        fs::rename(&path, path.with_extension("json.previous")).unwrap();
        fs::write(path.with_extension("json.new"), b"partial").unwrap();
        let actual = store
            .read_environment(&expected.project_id, &expected.environment_id)
            .unwrap()
            .unwrap();
        assert_eq!(actual, expected);
        assert!(!path.with_extension("json.new").exists());
    }

    #[test]
    fn inert_environment_removal_deletes_exact_state_and_journal_but_keeps_lock() {
        let directory = TestDirectory::new();
        let root = directory.path().join("state");
        let store = OperationsStore::open(&root).unwrap();
        let expected = state();
        store.write_environment(&expected).unwrap();
        drop(
            store
                .open_or_create_journal(&expected.project_id, &expected.environment_id)
                .unwrap(),
        );
        let environment_directory = root.join("environments").join("project-1");
        let state_path = environment_directory.join("environment-1.json");
        let journal_path = environment_directory.join("environment-1.journal.jsonl");
        let lock_path = environment_directory.join("environment-1.lock");
        let stage_path = state_path.with_extension("json.new");
        let backup_path = state_path.with_extension("json.previous");
        fs::rename(&state_path, &backup_path).unwrap();
        fs::write(&stage_path, b"partial").unwrap();

        store.remove_inert_environment(&expected).unwrap();

        assert!(!state_path.exists());
        assert!(!stage_path.exists());
        assert!(!backup_path.exists());
        assert!(!journal_path.exists());
        assert!(lock_path.is_file());
    }

    #[test]
    fn inert_environment_removal_is_idempotent_when_state_is_absent() {
        let directory = TestDirectory::new();
        let root = directory.path().join("state");
        let store = OperationsStore::open(&root).unwrap();
        let expected = state();

        store.remove_inert_environment(&expected).unwrap();
        store.write_environment(&expected).unwrap();
        store.remove_inert_environment(&expected).unwrap();
        store.remove_inert_environment(&expected).unwrap();
    }

    #[test]
    fn inert_environment_removal_refuses_changed_state() {
        let directory = TestDirectory::new();
        let root = directory.path().join("state");
        let store = OperationsStore::open(&root).unwrap();
        let expected = state();
        let mut changed = expected.clone();
        changed.updated_at = "2026-08-22T12:00:01Z".to_owned();
        store.write_environment(&changed).unwrap();
        drop(
            store
                .open_or_create_journal(&expected.project_id, &expected.environment_id)
                .unwrap(),
        );

        assert!(store.remove_inert_environment(&expected).is_err());
        assert_eq!(
            store
                .read_environment(&expected.project_id, &expected.environment_id)
                .unwrap(),
            Some(changed)
        );
        assert!(
            store
                .open_existing_journal(&expected.project_id, &expected.environment_id)
                .unwrap()
                .is_some()
        );
    }

    #[test]
    fn inert_environment_removal_refuses_non_absent_state() {
        let directory = TestDirectory::new();
        let root = directory.path().join("state");
        let store = OperationsStore::open(&root).unwrap();
        let mut expected = state();
        expected.lifecycle = LifecycleState::Stopped;
        store.write_environment(&expected).unwrap();
        drop(
            store
                .open_or_create_journal(&expected.project_id, &expected.environment_id)
                .unwrap(),
        );

        assert!(store.remove_inert_environment(&expected).is_err());
        assert_eq!(
            store
                .read_environment(&expected.project_id, &expected.environment_id)
                .unwrap(),
            Some(expected.clone())
        );
        assert!(
            store
                .open_existing_journal(&expected.project_id, &expected.environment_id)
                .unwrap()
                .is_some()
        );
    }

    #[test]
    fn project_listing_is_identity_checked_and_sorted() {
        let directory = TestDirectory::new();
        let store = OperationsStore::open(directory.path().join("state")).unwrap();
        let first = state();
        let mut second = state();
        second.project_id = Id::new("project-0").unwrap();
        store.write_environment(&first).unwrap();
        store.write_environment(&second).unwrap();
        assert_eq!(
            store.project_ids().unwrap(),
            vec![Id::new("project-0").unwrap(), Id::new("project-1").unwrap()]
        );
    }

    #[test]
    fn project_listing_ignores_directories_that_only_retain_operation_locks() {
        let directory = TestDirectory::new();
        let root = directory.path().join("state");
        let store = OperationsStore::open(&root).unwrap();
        let expected = state();
        store.write_environment(&expected).unwrap();
        store.remove_inert_environment(&expected).unwrap();

        assert!(store.project_ids().unwrap().is_empty());
    }

    #[test]
    fn project_environment_enumeration_returns_validated_states_in_identity_order() {
        let directory = TestDirectory::new();
        let store = OperationsStore::open(directory.path().join("state")).unwrap();
        let mut later = state();
        later.environment_id = Id::new("environment-2").unwrap();
        let mut earlier = state();
        earlier.environment_id = Id::new("environment-0").unwrap();
        store.write_environment(&later).unwrap();
        store.write_environment(&earlier).unwrap();

        assert_eq!(
            store
                .environment_states(&Id::new("project-1").unwrap())
                .unwrap(),
            vec![earlier, later]
        );
        assert!(
            store
                .environment_states(&Id::new("unrecorded-project").unwrap())
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn global_environment_enumeration_is_stable_across_projects() {
        let directory = TestDirectory::new();
        let store = OperationsStore::open(directory.path().join("state")).unwrap();
        let last = state();
        let mut first = state();
        first.project_id = Id::new("project-0").unwrap();
        first.environment_id = Id::new("environment-2").unwrap();
        let mut middle = first.clone();
        middle.environment_id = Id::new("environment-3").unwrap();
        store.write_environment(&last).unwrap();
        store.write_environment(&middle).unwrap();
        store.write_environment(&first).unwrap();

        assert_eq!(
            store.all_environment_states().unwrap(),
            vec![first, middle, last]
        );
    }

    #[test]
    fn environment_enumeration_recovers_an_interrupted_state_replace() {
        let directory = TestDirectory::new();
        let root = directory.path().join("state");
        let store = OperationsStore::open(&root).unwrap();
        let expected = state();
        store.write_environment(&expected).unwrap();
        let state_path = root
            .join("environments")
            .join("project-1")
            .join("environment-1.json");
        fs::rename(&state_path, state_path.with_extension("json.previous")).unwrap();
        fs::write(state_path.with_extension("json.new"), b"partial").unwrap();

        assert_eq!(store.all_environment_states().unwrap(), vec![expected]);
        assert!(state_path.is_file());
        assert!(!state_path.with_extension("json.new").exists());
        assert!(!state_path.with_extension("json.previous").exists());
    }

    #[test]
    fn contract_records_are_immutable_bounded_and_digest_verified() {
        let directory = TestDirectory::new();
        let root = directory.path().join("state");
        let store = OperationsStore::open(&root).unwrap();
        let value = serde_json::json!({"kind": "typed-record", "version": 1});
        let bytes = serde_json::to_vec(&value).unwrap();
        let reference = ContractRecordReference::new(
            "IFC-HOST-CONTROL-OPERATIONS-001",
            "1.0.0",
            "test-record",
            "record-1",
            Digest::of_json(&value).unwrap(),
        )
        .unwrap();
        store.write_contract_record(&reference, &bytes).unwrap();
        assert_eq!(store.read_contract_record(&reference).unwrap(), bytes);
        store.remove_contract_record(&reference).unwrap();
        assert!(store.read_contract_record(&reference).is_err());
        store.write_contract_record(&reference, &bytes).unwrap();

        let path = contract_record_path(&root.join("contract-records"), &reference).unwrap();
        fs::write(path, b"{}").unwrap();
        assert!(store.read_contract_record(&reference).is_err());
        assert!(store.write_contract_record(&reference, b"{}").is_err());
    }
}
