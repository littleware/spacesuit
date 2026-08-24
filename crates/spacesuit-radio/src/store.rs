use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

use crate::{RadioCore, RadioError, RadioErrorCode};

const STATE_FILE: &str = "radio-state.json";
const MAX_STATE_BYTES: u64 = 4 * 1024 * 1024;

fn storage_error(message: &'static str) -> RadioError {
    RadioError::new(RadioErrorCode::Storage, true, message)
}

fn integrity_error(message: &'static str) -> RadioError {
    RadioError::new(RadioErrorCode::Integrity, false, message)
}

/// One private, metadata-only durable store for a Radio controller.
pub struct RadioStateStore {
    root: PathBuf,
}

impl RadioStateStore {
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, RadioError> {
        let root = root.into();
        if !root.is_absolute() {
            return Err(storage_error("Radio state root must be absolute"));
        }
        inspect_optional_directory(&root)?;
        Ok(Self { root })
    }

    pub fn write(&self, core: &RadioCore) -> Result<(), RadioError> {
        ensure_directory(&self.root)?;
        let path = self.root.join(STATE_FILE);
        let lock = locked_file(&self.root.join("radio-state.lock"))?;
        recover_interrupted_replace(&path)?;
        let bytes = core.snapshot_bytes()?;
        if bytes.len() as u64 > MAX_STATE_BYTES {
            return Err(storage_error("Radio state exceeds its fixed byte bound"));
        }

        let stage = path.with_extension("json.new");
        let backup = path.with_extension("json.previous");
        reject_link_or_non_file(&stage)?;
        write_new_file(&stage, &bytes)?;
        if path.exists() {
            reject_link_or_non_file(&path)?;
            if backup.exists() {
                fs::remove_file(&backup)
                    .map_err(|_| storage_error("old Radio state backup could not be removed"))?;
            }
            fs::rename(&path, &backup)
                .map_err(|_| storage_error("Radio state backup could not be published"))?;
        }
        if fs::rename(&stage, &path).is_err() {
            if backup.exists() && !path.exists() {
                let _ = fs::rename(&backup, &path);
            }
            return Err(storage_error("Radio state could not be published"));
        }
        sync_directory(&self.root);
        if backup.exists() {
            fs::remove_file(&backup)
                .map_err(|_| storage_error("Radio state backup could not be cleaned up"))?;
        }
        lock.unlock()
            .map_err(|_| storage_error("Radio state lock could not be released"))?;
        Ok(())
    }

    pub fn read(&self) -> Result<Option<RadioCore>, RadioError> {
        if !self.root.exists() {
            return Ok(None);
        }
        inspect_optional_directory(&self.root)?;
        let path = self.root.join(STATE_FILE);
        let lock = locked_file(&self.root.join("radio-state.lock"))?;
        recover_interrupted_replace(&path)?;
        let result = match File::open(&path) {
            Ok(mut file) => {
                let metadata = file
                    .metadata()
                    .map_err(|_| storage_error("Radio state metadata is unavailable"))?;
                if metadata.len() > MAX_STATE_BYTES {
                    return Err(integrity_error("Radio state exceeds its fixed byte bound"));
                }
                let mut bytes = Vec::with_capacity(metadata.len() as usize);
                file.read_to_end(&mut bytes)
                    .map_err(|_| storage_error("Radio state could not be read"))?;
                Some(RadioCore::restore(&bytes)?)
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(_) => return Err(storage_error("Radio state could not be opened")),
        };
        lock.unlock()
            .map_err(|_| storage_error("Radio state lock could not be released"))?;
        Ok(result)
    }
}

fn inspect_optional_directory(path: &Path) -> Result<(), RadioError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => Err(
            integrity_error("Radio state root is not an owned regular directory"),
        ),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(storage_error("Radio state root could not be inspected")),
    }
}

fn ensure_directory(path: &Path) -> Result<(), RadioError> {
    inspect_optional_directory(path)?;
    if !path.exists() {
        fs::create_dir_all(path)
            .map_err(|_| storage_error("Radio state root could not be created"))?;
        inspect_optional_directory(path)?;
    }
    Ok(())
}

fn locked_file(path: &Path) -> Result<File, RadioError> {
    reject_link_or_non_file(path)?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)
        .map_err(|_| storage_error("Radio state lock could not be opened"))?;
    file.try_lock().map_err(|error| match error {
        std::fs::TryLockError::WouldBlock => RadioError::new(
            RadioErrorCode::Lease,
            true,
            "another Radio controller holds the state lock",
        ),
        std::fs::TryLockError::Error(_) => storage_error("Radio state lock could not be acquired"),
    })?;
    Ok(file)
}

fn recover_interrupted_replace(path: &Path) -> Result<(), RadioError> {
    let stage = path.with_extension("json.new");
    let backup = path.with_extension("json.previous");
    reject_link_or_non_file(&stage)?;
    reject_link_or_non_file(&backup)?;
    reject_link_or_non_file(path)?;
    if path.exists() {
        remove_if_present(&stage)?;
        remove_if_present(&backup)?;
    } else if backup.exists() {
        fs::rename(&backup, path).map_err(|_| storage_error("Radio state recovery failed"))?;
        remove_if_present(&stage)?;
    } else {
        remove_if_present(&stage)?;
    }
    Ok(())
}

fn reject_link_or_non_file(path: &Path) -> Result<(), RadioError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
            Err(integrity_error("Radio state path is not a regular file"))
        }
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(storage_error("Radio state path could not be inspected")),
    }
}

fn write_new_file(path: &Path, bytes: &[u8]) -> Result<(), RadioError> {
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .map_err(|_| storage_error("Radio state staging file could not be created"))?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|_| storage_error("Radio state staging file could not be written"))
}

fn remove_if_present(path: &Path) -> Result<(), RadioError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(storage_error("stale Radio state file could not be removed")),
    }
}

fn sync_directory(path: &Path) {
    if let Ok(directory) = File::open(path) {
        let _ = directory.sync_all();
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use spacesuit_core::configuration::Digest;

    use super::RadioStateStore;
    use crate::{
        ActionSource, BoundedText, ControllerLease, ControllerRole, InboundAction,
        LocalBindingTarget, ProviderConversation, ProviderIdentity, ProviderInboundEnvelope,
        RadioBinding, RadioCore, RadioId, RadioTimestamp, RemotePrincipal,
    };

    struct TestRoot(PathBuf);

    impl TestRoot {
        fn new() -> Self {
            let mut random = [0_u8; 8];
            getrandom::getrandom(&mut random).unwrap();
            let suffix: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
            let path = std::env::temp_dir().join(format!("spacesuit-radio-state-{suffix}"));
            Self(path)
        }
    }

    impl Drop for TestRoot {
        fn drop(&mut self) {
            if self.0.starts_with(std::env::temp_dir())
                && self.0.file_name().is_some_and(|name| {
                    name.to_string_lossy().starts_with("spacesuit-radio-state-")
                })
            {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
    }

    fn id(value: &str) -> RadioId {
        RadioId::new(value).unwrap()
    }

    fn core_with_private_message() -> RadioCore {
        let provider = ProviderIdentity::slack(id("install-1"), id("team-1"), id("app-1"));
        let binding = RadioBinding::new(
            id("binding-1"),
            provider.clone(),
            id("owner-1"),
            id("channel-1"),
            id("root-1"),
            LocalBindingTarget {
                project_id: id("project-1"),
                environment_id: id("environment-1"),
                primary_container_id: id("container-1"),
                stable_app_server_id: id("server-1"),
                app_server_process_generation: 1,
                plan_fingerprint: Digest::of_text("plan-1"),
                driver_compatibility_key: Digest::of_text("driver-1"),
            },
            None,
            ControllerLease::new(ControllerRole::Radio, 1).unwrap(),
        )
        .unwrap();
        let mut core = RadioCore::new(binding);
        core.ingest(
            ProviderInboundEnvelope::new(
                id("job-1"),
                id("delivery-1"),
                id("message-1"),
                id("correlation-1"),
                RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
                RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
                RemotePrincipal::owner(provider.clone(), id("owner-1")),
                ProviderConversation::private(provider, id("channel-1"), id("root-1")),
                ActionSource::OrdinaryMessage,
                InboundAction::message(
                    Some(BoundedText::new("PRIVATE-PROMPT-SENTINEL").unwrap()),
                    vec![],
                )
                .unwrap(),
                Digest::of_text("message-content"),
            )
            .unwrap(),
        )
        .unwrap();
        core
    }

    #[test]
    fn state_round_trips_without_persisting_message_content() {
        let root = TestRoot::new();
        let store = RadioStateStore::open(&root.0).unwrap();
        let core = core_with_private_message();
        store.write(&core).unwrap();
        let bytes = fs::read(root.0.join("radio-state.json")).unwrap();
        assert!(
            !bytes
                .windows(b"PRIVATE-PROMPT-SENTINEL".len())
                .any(|window| window == b"PRIVATE-PROMPT-SENTINEL")
        );
        let restored = store.read().unwrap().unwrap();
        assert_eq!(
            restored
                .queued_job_ids()
                .map(RadioId::as_str)
                .collect::<Vec<_>>(),
            ["job-1"]
        );
    }

    #[test]
    fn interrupted_replace_restores_the_last_complete_state() {
        let root = TestRoot::new();
        let store = RadioStateStore::open(&root.0).unwrap();
        store.write(&core_with_private_message()).unwrap();
        let path = root.0.join("radio-state.json");
        fs::rename(&path, path.with_extension("json.previous")).unwrap();
        fs::write(path.with_extension("json.new"), b"partial").unwrap();
        assert!(store.read().unwrap().is_some());
        assert!(!path.with_extension("json.new").exists());
    }
}
