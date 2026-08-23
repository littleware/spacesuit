use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

use crate::host_control::{HostControlError, Id, Journal, JournalRecord};

use super::EnvironmentStateRecord;

/// The one host-owned operations state root. Environment records are replaced
/// through a recoverable staging/backup sequence while the file is locked.
pub struct OperationsStore {
    root: PathBuf,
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
        let lock = locked_file(&lock_path)?;
        recover_interrupted_replace(&path)?;

        let bytes = serde_json::to_vec(state)
            .map_err(|_| HostControlError::invalid("environment state could not be serialized"))?;
        let stage = path.with_extension("json.new");
        let backup = path.with_extension("json.previous");
        reject_existing_non_file(&stage)?;
        write_new_file(&stage, &bytes)?;

        if path.exists() {
            reject_existing_non_file(&path)?;
            if backup.exists() {
                fs::remove_file(&backup)
                    .map_err(|error| HostControlError::io("old state backup removal", &error))?;
            }
            fs::rename(&path, &backup)
                .map_err(|error| HostControlError::io("state backup publish", &error))?;
        }
        if let Err(error) = fs::rename(&stage, &path) {
            if backup.exists() && !path.exists() {
                let _ = fs::rename(&backup, &path);
            }
            return Err(HostControlError::io("state publish", &error));
        }
        sync_directory(&directory);
        if backup.exists() {
            fs::remove_file(&backup)
                .map_err(|error| HostControlError::io("state backup cleanup", &error))?;
        }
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
        let lock = locked_file(&lock_path)?;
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
            let Some(id) = name.strip_suffix(".json") else {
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

fn locked_file(path: &Path) -> Result<File, HostControlError> {
    reject_existing_non_file(path)?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)
        .map_err(|error| HostControlError::io("state lock open", &error))?;
    file.try_lock().map_err(|error| match error {
        std::fs::TryLockError::WouldBlock => {
            HostControlError::invalid("environment state is being changed by another operation")
        }
        std::fs::TryLockError::Error(error) => {
            HostControlError::io("state lock acquisition", &error)
        }
    })?;
    Ok(file)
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
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => Err(
            HostControlError::invalid("operations state file is not a regular file"),
        ),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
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
mod tests {
    use std::fs;

    use super::OperationsStore;
    use crate::{
        host_control::{Id, test_support::TestDirectory},
        operations::{EnvironmentStateRecord, LifecycleState, ResolvedSchemaVersions},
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
}
