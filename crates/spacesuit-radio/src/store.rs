use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

use crate::{RadioCore, RadioError, RadioErrorCode, RadioId, state::CompletedInput};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};

const STATE_FILE: &str = "radio-state.json";
const INDEX_MARKER: &[u8] = br#"{"version":"spacesuit.radio-index/v1"}"#;
const DB_FILE: &str = "radio-state.sqlite";
const RADIO_APPLICATION_ID: i64 = 0x53535244;
const MAX_STATE_BYTES: u64 = 4 * 1024 * 1024;

fn storage_error(message: &'static str) -> RadioError {
    RadioError::new(RadioErrorCode::Storage, true, message)
}

fn integrity_error(message: &'static str) -> RadioError {
    RadioError::new(RadioErrorCode::Integrity, false, message)
}

/// The Hub and its Slack provider workers use the same method quota. Only a
/// provider throttle creates a row. SQLite serializes overlapping responses.
#[derive(Clone)]
pub(crate) struct SlackReplyCooldown {
    root: PathBuf,
    scope: String,
}

impl SlackReplyCooldown {
    pub(crate) fn new(root: &Path, team: &str, app: &str) -> Self {
        Self {
            root: root.to_owned(),
            scope: format!("{team}/{app}"),
        }
    }

    pub(crate) fn remaining(&self, delay: Option<u64>) -> Result<u64, RadioError> {
        const FILE: &str = "slack-replies.sqlite";
        inspect_optional_directory(&self.root)?;
        let path = self.root.join(FILE);
        for suffix in ["", "-journal", "-wal", "-shm"] {
            reject_link_or_non_file(&self.root.join(format!("{FILE}{suffix}")))?;
        }
        if delay.is_none()
            && !path
                .try_exists()
                .map_err(|_| storage_error("Slack quota state is unavailable"))?
        {
            return Ok(0);
        }
        let failed = |_| storage_error("Slack reply quota state is unavailable");
        let db = Connection::open_with_flags(
            path,
            if delay.is_some() {
                OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE
            } else {
                OpenFlags::SQLITE_OPEN_READ_ONLY
            },
        )
        .map_err(failed)?;
        let now = jiff::Timestamp::now().as_millisecond();
        if let Some(seconds) = delay {
            let until = now
                .saturating_add(i64::try_from(seconds.saturating_mul(1000)).unwrap_or(i64::MAX))
                .saturating_add(1);
            db.execute_batch(
                "PRAGMA synchronous=FULL; CREATE TABLE IF NOT EXISTS cooldown (
                scope TEXT PRIMARY KEY NOT NULL, until_ms INTEGER NOT NULL
            ) STRICT;",
            )
            .map_err(failed)?;
            db.execute(
                "INSERT INTO cooldown VALUES (?1, ?2) ON CONFLICT(scope)
                DO UPDATE SET until_ms = max(until_ms, excluded.until_ms)",
                params![self.scope, until],
            )
            .map_err(failed)?;
        }
        let until: Option<i64> = db
            .query_row(
                "SELECT until_ms FROM cooldown WHERE scope=?1",
                [&self.scope],
                |row| row.get(0),
            )
            .optional()
            .map_err(failed)?;
        Ok(until
            .unwrap_or(0)
            .saturating_sub(now)
            .max(0)
            .unsigned_abs()
            .div_ceil(1000))
    }
}

/// One ordered digest replaces the individually confirmed parts of a sealed native turn.
pub(crate) struct NativeTurnCheckpoint {
    pub thread: crate::OpaqueRef,
    pub turn: crate::OpaqueRef,
    pub first: u64,
    pub last: u64,
    pub digest: spacesuit_core::configuration::Digest,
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
        if !path.exists() && self.root.join(DB_FILE).exists() {
            return Err(integrity_error(
                "Radio metadata index is missing its state marker",
            ));
        }
        let bytes = core.snapshot_bytes()?;
        if self.index_published()? || bytes.len() as u64 > MAX_STATE_BYTES {
            self.save_index(core, &bytes, &[], &[])?;
        } else {
            if core.has_completed_inputs() || core.confirmed_sequence > 0 {
                return Err(integrity_error("Radio input receipt index is missing"));
            }
            Self::replace_json(&path, &bytes)?;
        }
        drop(lock);
        Ok(())
    }

    fn replace_json(path: &Path, bytes: &[u8]) -> Result<(), RadioError> {
        let stage = path.with_extension("json.new");
        let backup = path.with_extension("json.previous");
        reject_link_or_non_file(&stage)?;
        write_new_file(&stage, bytes)?;
        if path.exists() {
            reject_link_or_non_file(path)?;
            if backup.exists() {
                fs::remove_file(&backup)
                    .map_err(|_| storage_error("old Radio state backup could not be removed"))?;
            }
            fs::rename(path, &backup)
                .map_err(|_| storage_error("Radio state backup could not be published"))?;
        }
        if fs::rename(&stage, path).is_err() {
            if backup.exists() && !path.exists() {
                let _ = fs::rename(&backup, path);
            }
            return Err(storage_error("Radio state could not be published"));
        }
        sync_directory(path.parent().expect("Radio state path has a parent"));
        if backup.exists() {
            fs::remove_file(&backup)
                .map_err(|_| storage_error("Radio state backup could not be cleaned up"))?;
        }
        Ok(())
    }

    fn index_published(&self) -> Result<bool, RadioError> {
        let marker = self.root.join(STATE_FILE);
        match fs::metadata(&marker) {
            Ok(info) if info.len() == INDEX_MARKER.len() as u64 => Ok(fs::read(marker)
                .map_err(|_| storage_error("Radio index marker is unreadable"))?
                == INDEX_MARKER),
            Ok(_) => Ok(false),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(_) => Err(storage_error("Radio index marker is inaccessible")),
        }
    }

    fn index(&self, create: bool) -> Result<Connection, RadioError> {
        let path = self
            .root
            .canonicalize()
            .map_err(|_| storage_error("Radio metadata directory is unavailable"))?
            .join(DB_FILE);
        for name in [
            DB_FILE,
            "radio-state.sqlite-journal",
            "radio-state.sqlite-wal",
            "radio-state.sqlite-shm",
        ] {
            reject_link_or_non_file(&self.root.join(name))?;
        }
        let mut flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW;
        if create {
            flags |= OpenFlags::SQLITE_OPEN_CREATE;
        }
        #[cfg(unix)]
        if create && !path.exists() {
            use std::os::unix::fs::OpenOptionsExt;
            OpenOptions::new()
                .mode(0o600)
                .create_new(true)
                .write(true)
                .open(&path)
                .map_err(|_| storage_error("Radio metadata index could not be created"))?;
        }
        let conn = Connection::open_with_flags(path, flags)
            .map_err(|_| storage_error("Radio metadata index could not be opened"))?;
        let application: i64 = conn
            .pragma_query_value(None, "application_id", |r| r.get(0))
            .map_err(|_| integrity_error("Radio metadata index is invalid"))?;
        if create && application == 0 {
            let objects: i64 = conn
                .query_row("SELECT count(*) FROM sqlite_schema", [], |r| r.get(0))
                .map_err(|_| integrity_error("Radio metadata schema is invalid"))?;
            if objects != 0 {
                return Err(integrity_error("unowned database at Radio metadata path"));
            }
        }
        if application != RADIO_APPLICATION_ID && !(create && application == 0) {
            return Err(integrity_error(
                "Radio metadata index has a foreign identity",
            ));
        }
        Ok(conn)
    }

    fn save_index(
        &self,
        core: &RadioCore,
        snapshot: &[u8],
        receipts: &[CompletedInput],
        turns: &[NativeTurnCheckpoint],
    ) -> Result<(), RadioError> {
        let published = self.index_published()?;
        let mut conn = self.index(!published)?;
        let failed = |_| storage_error("Radio metadata transaction could not be committed");
        let tx = conn.transaction().map_err(failed)?;
        if !published {
            tx.pragma_update(None, "application_id", RADIO_APPLICATION_ID)
                .map_err(failed)?;
            tx.execute_batch("CREATE TABLE IF NOT EXISTS active (id INTEGER PRIMARY KEY CHECK (id = 1), snapshot BLOB NOT NULL);
                CREATE TABLE IF NOT EXISTS completed (message TEXT PRIMARY KEY, job TEXT NOT NULL UNIQUE, command TEXT UNIQUE, digest TEXT NOT NULL, disposition BLOB NOT NULL);
                CREATE TABLE IF NOT EXISTS turns (thread TEXT NOT NULL, turn TEXT NOT NULL, first BLOB NOT NULL UNIQUE CHECK(length(first)=8), last BLOB NOT NULL UNIQUE CHECK(length(last)=8), digest TEXT NOT NULL, PRIMARY KEY(thread,turn));").map_err(failed)?;
        }
        if !published {
            // The legacy snapshot remains authoritative until its marker is
            // published. A crash after the SQL commit can leave this candidate.
            tx.execute_batch("DELETE FROM completed; DELETE FROM turns;")
                .map_err(failed)?;
        }
        for receipt in receipts {
            let disposition = serde_json::to_vec(&(receipt.kind, receipt.outcome))
                .map_err(|_| integrity_error("Radio input disposition is invalid"))?;
            tx.execute(
                "INSERT INTO completed(message,job,command,digest,disposition) VALUES (?1,?2,?3,?4,?5)",
                params![receipt.message.as_str(), receipt.job.as_str(), receipt.command.as_ref().map(RadioId::as_str), receipt.digest.as_str(), disposition],
            ).map_err(failed)?;
        }
        for t in turns {
            let previous_end: Option<[u8; 8]> = tx
                .query_row(
                    "SELECT last FROM turns WHERE first <= ?1 ORDER BY first DESC LIMIT 1",
                    [t.last.to_be_bytes().as_slice()],
                    |r| r.get(0),
                )
                .optional()
                .map_err(failed)?;
            if t.first == 0
                || t.last < t.first
                || previous_end.is_some_and(|end| u64::from_be_bytes(end) >= t.first)
            {
                return Err(integrity_error("Radio native confirmation ranges overlap"));
            }
            tx.execute(
                "INSERT INTO turns(thread,turn,first,last,digest) VALUES(?1,?2,?3,?4,?5)",
                params![
                    t.thread.as_str(),
                    t.turn.as_str(),
                    t.first.to_be_bytes().as_slice(),
                    t.last.to_be_bytes().as_slice(),
                    t.digest.as_str()
                ],
            )
            .map_err(failed)?;
        }
        Self::verify_highest_sequence(&tx, core)?;
        tx.execute("INSERT INTO active(id,snapshot) VALUES (1,?1) ON CONFLICT(id) DO UPDATE SET snapshot=excluded.snapshot", [snapshot]).map_err(failed)?;
        tx.commit().map_err(failed)?;
        if !published {
            sync_directory(&self.root);
            Self::replace_json(&self.root.join(STATE_FILE), INDEX_MARKER)?;
        }
        Ok(())
    }

    pub(crate) fn compact_inputs(
        &self,
        core: &mut RadioCore,
        protected: &std::collections::BTreeSet<RadioId>,
    ) -> Result<(), RadioError> {
        if !core.input_compaction_due() {
            return Ok(());
        }
        let mut next = core.clone();
        let receipts = next.take_completed_inputs(protected);
        if receipts.is_empty() {
            return Ok(());
        }
        let _lock = locked_file(&self.root.join("radio-state.lock"))?;
        recover_interrupted_replace(&self.root.join(STATE_FILE))?;
        self.save_index(&next, &next.snapshot_bytes()?, &receipts, &[])?;
        *core = next;
        Ok(())
    }

    pub(crate) fn confirm_native_turns(
        &self,
        next: &RadioCore,
        turns: &[NativeTurnCheckpoint],
    ) -> Result<(), RadioError> {
        let _lock = locked_file(&self.root.join("radio-state.lock"))?;
        recover_interrupted_replace(&self.root.join(STATE_FILE))?;
        self.save_index(next, &next.snapshot_bytes()?, &[], turns)
    }

    pub(crate) fn native_turn(
        &self,
        thread: &crate::OpaqueRef,
        turn: &crate::OpaqueRef,
    ) -> Result<Option<NativeTurnCheckpoint>, RadioError> {
        let row = self
            .index(false)?
            .query_row(
                "SELECT first,last,digest FROM turns WHERE thread=?1 AND turn=?2",
                [thread.as_str(), turn.as_str()],
                |r| {
                    Ok((
                        u64::from_be_bytes(r.get(0)?),
                        u64::from_be_bytes(r.get(1)?),
                        r.get::<_, String>(2)?,
                    ))
                },
            )
            .optional()
            .map_err(|_| storage_error("Radio native checkpoint lookup failed"))?;
        row.map(|(first, last, digest)| {
            Ok(NativeTurnCheckpoint {
                thread: thread.clone(),
                turn: turn.clone(),
                first,
                last,
                digest: spacesuit_core::configuration::Digest::try_from(digest)
                    .map_err(|_| integrity_error("Radio native checkpoint is invalid"))?,
            })
        })
        .transpose()
    }

    pub(crate) fn completed_input(
        &self,
        message: &RadioId,
        job: &RadioId,
        digest: &spacesuit_core::configuration::Digest,
    ) -> Result<Option<crate::ActionKind>, RadioError> {
        let result = self
            .index(false)?
            .query_row(
                "SELECT message,job,digest,disposition FROM completed WHERE message=?1 OR job=?2",
                [message.as_str(), job.as_str()],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, Vec<u8>>(3)?,
                    ))
                },
            )
            .optional()
            .map_err(|_| storage_error("Radio receipt lookup failed"))?;
        let Some((saved_message, saved_job, saved_digest, disposition)) = result else {
            return Ok(None);
        };
        if saved_message != message.as_str()
            || saved_job != job.as_str()
            || saved_digest != digest.as_str()
        {
            return Err(RadioError::new(
                RadioErrorCode::Conflict,
                false,
                "completed Radio input was reused with different content or identity",
            ));
        }
        Self::completed_action(&disposition).map(Some)
    }

    pub(crate) fn completed_command(
        &self,
        command: &RadioId,
    ) -> Result<Option<crate::ActionKind>, RadioError> {
        let disposition: Option<Vec<u8>> = self
            .index(false)?
            .query_row(
                "SELECT disposition FROM completed WHERE command=?1",
                [command.as_str()],
                |r| r.get(0),
            )
            .optional()
            .map_err(|_| storage_error("Radio completed command lookup failed"))?;
        disposition
            .as_deref()
            .map(Self::completed_action)
            .transpose()
    }

    fn completed_action(disposition: &[u8]) -> Result<crate::ActionKind, RadioError> {
        let (kind, outcome): (crate::ActionKind, crate::JobState) =
            spacesuit_agent_session::decode_strict_json(disposition)
                .map_err(|_| integrity_error("Radio input disposition is corrupt"))?;
        if !outcome.is_terminal() {
            return Err(integrity_error(
                "Radio input receipt has no terminal outcome",
            ));
        }
        Ok(kind)
    }

    fn verify_highest_sequence(conn: &Connection, core: &RadioCore) -> Result<(), RadioError> {
        let last: [u8; 8] = conn
            .query_row(
                "SELECT coalesce(max(last),zeroblob(8)) FROM turns",
                [],
                |r| r.get(0),
            )
            .map_err(|_| integrity_error("Radio native checkpoint index is unavailable"))?;
        if u64::from_be_bytes(last) != core.confirmed_sequence {
            return Err(integrity_error(
                "Radio confirmed native range is inconsistent",
            ));
        }
        Ok(())
    }

    fn read_index(&self) -> Result<RadioCore, RadioError> {
        let conn = self.index(false)?;
        let active: Vec<u8> = conn
            .query_row("SELECT snapshot FROM active WHERE id=1", [], |r| r.get(0))
            .map_err(|_| integrity_error("Radio metadata index lacks a valid checkpoint"))?;
        let core = RadioCore::restore(&active)?;
        Self::verify_highest_sequence(&conn, &core)?;
        let has_completed: bool = conn
            .query_row("SELECT EXISTS(SELECT 1 FROM completed)", [], |r| r.get(0))
            .map_err(|_| integrity_error("Radio completed input index is unavailable"))?;
        if has_completed != core.has_completed_inputs() {
            return Err(integrity_error(
                "Radio completed input index is inconsistent",
            ));
        }
        if core.confirmed_sequence > 0 {
            let mut previous = conn
                .prepare("SELECT last FROM turns WHERE first <= ?1 ORDER BY first DESC LIMIT 1")
                .map_err(|_| integrity_error("Radio native checkpoint index is unavailable"))?;
            for seq in core
                .sparse_native_sequences()
                .filter(|seq| *seq <= core.confirmed_sequence)
            {
                let end: Option<[u8; 8]> = previous
                    .query_row([seq.to_be_bytes().as_slice()], |r| r.get(0))
                    .optional()
                    .map_err(|_| integrity_error("Radio native checkpoint lookup failed"))?;
                if end.is_some_and(|end| seq <= u64::from_be_bytes(end)) {
                    return Err(integrity_error(
                        "Radio sparse delivery overlaps a confirmed turn",
                    ));
                }
            }
        }
        Ok(core)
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
                if bytes == INDEX_MARKER {
                    Some(self.read_index()?)
                } else {
                    let core = RadioCore::restore(&bytes)?;
                    if core.has_completed_inputs() || core.confirmed_sequence > 0 {
                        return Err(integrity_error(
                            "Radio metadata index is missing its state marker",
                        ));
                    }
                    Some(core)
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                if self.root.join(DB_FILE).exists() {
                    return Err(integrity_error(
                        "Radio metadata index is missing its state marker",
                    ));
                }
                None
            }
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

// An inherited descriptor can outlive this operation while a child starts.
// Release the lock at the owning scope boundary, including early returns.
#[derive(Debug)]
pub(crate) struct StateLock {
    file: File,
    held: bool,
}

impl StateLock {
    pub(crate) fn new(file: File) -> Self {
        Self { file, held: true }
    }

    pub(crate) fn unlock(mut self) -> std::io::Result<()> {
        self.file.unlock()?;
        self.held = false;
        Ok(())
    }
}

impl Drop for StateLock {
    fn drop(&mut self) {
        if self.held {
            let _ = self.file.unlock();
        }
    }
}

fn locked_file(path: &Path) -> Result<StateLock, RadioError> {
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
    Ok(StateLock::new(file))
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
        ActionSource, BoundedText, InboundAction, LocalBindingTarget, ProviderConversation,
        ProviderIdentity, ProviderInboundEnvelope, RadioBinding, RadioCore, RadioFence, RadioId,
        RadioTimestamp, RemotePrincipal,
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

    #[cfg(unix)]
    #[test]
    fn state_lock_ends_with_the_owner_even_with_a_duplicate_descriptor() {
        let root = TestRoot::new();
        fs::create_dir_all(&root.0).unwrap();
        let path = root.0.join("radio-state.lock");
        for explicit in [false, true] {
            let lock = super::locked_file(&path).unwrap();
            let duplicate = lock.file.try_clone().unwrap();
            assert!(super::locked_file(&path).is_err());
            if explicit {
                lock.unlock().unwrap();
            } else {
                drop(lock);
            }
            super::locked_file(&path).unwrap().unlock().unwrap();
            drop(duplicate);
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
                environment_generation: 1,
                stable_app_server_id: id("server-1"),
                app_server_process_generation: 1,
                plan_fingerprint: Digest::of_text("plan-1"),
                driver_compatibility_key: Digest::of_text("driver-1"),
            },
            None,
            RadioFence::new(1).unwrap(),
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
    fn completed_input_index_grows_past_the_legacy_snapshot_and_reopens_by_key() {
        let root = TestRoot::new();
        let store = RadioStateStore::open(&root.0).unwrap();
        let original = core_with_private_message();
        store.write(&original).unwrap();
        let template: serde_json::Value =
            serde_json::from_slice(&original.snapshot_bytes().unwrap()).unwrap();
        let mut last_size = 0;
        for page in 0..64 {
            let core = store.read().unwrap().unwrap();
            let mut snapshot: serde_json::Value =
                serde_json::from_slice(&core.snapshot_bytes().unwrap()).unwrap();
            for n in page * 512..(page + 1) * 512 {
                let job_id = format!("archived-job-{n}");
                let message = format!("archived-message-{n}");
                let mut job = template["jobs"][0].clone();
                job["jobId"] = job_id.clone().into();
                job["messageId"] = message.clone().into();
                job["state"] = "succeeded".into();
                if n % 2 == 0 {
                    job["actionKind"] = "set-model".into();
                }
                let mut logical = template["logicalMessages"][0].clone();
                logical["key"]["messageId"] = message.into();
                logical["value"]["jobId"] = job_id.into();
                snapshot["jobs"].as_array_mut().unwrap().push(job);
                snapshot["logicalMessages"]
                    .as_array_mut()
                    .unwrap()
                    .push(logical);
            }
            let mut core = RadioCore::restore(&serde_json::to_vec(&snapshot).unwrap()).unwrap();
            store
                .compact_inputs(&mut core, &Default::default())
                .unwrap();
            last_size = core.snapshot_bytes().unwrap().len();
        }
        assert!(fs::metadata(root.0.join(super::DB_FILE)).unwrap().len() > super::MAX_STATE_BYTES);
        assert!(last_size < 4000);
        drop(store);
        let reopened = RadioStateStore::open(&root.0).unwrap();
        assert!(
            reopened
                .read()
                .unwrap()
                .unwrap()
                .job(&id("job-1"))
                .is_some()
        );
        for n in [0, 225, 12287, 32767] {
            let job = id(&format!("archived-job-{n}"));
            let message = id(&format!("archived-message-{n}"));
            let original = Digest::of_text("message-content");
            let entry = reopened
                .completed_input(&message, &job, &original)
                .unwrap()
                .unwrap();
            assert_eq!(
                entry,
                if n % 2 == 0 {
                    crate::ActionKind::SetModel
                } else {
                    crate::ActionKind::FollowUp
                }
            );
            for (key, content) in [
                (&job, Digest::of_text("changed")),
                (&id("other-job"), original),
            ] {
                assert_eq!(
                    reopened
                        .completed_input(&message, key, &content)
                        .unwrap_err()
                        .code,
                    crate::RadioErrorCode::Conflict
                );
            }
        }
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
