use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
    str::FromStr,
};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::configuration::Digest;

use super::{ErrorCategory, HostControlError, HostControlErrorCode, Id};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum LockScope {
    Project,
    Environment,
    Resource,
    Pool,
    GlobalUpdate,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum LockState {
    Active,
    Released,
    Stale,
    Recovering,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LockRecord {
    pub lock_id: Id,
    pub scope: LockScope,
    pub scope_id: Id,
    pub holder_operation_id: Id,
    pub intent_digest: Digest,
    pub fencing_token: u64,
    pub acquired_at: String,
    pub expires_at: String,
    pub state: LockState,
}

pub struct ScopeLock {
    file: File,
    record: LockRecord,
    released: bool,
}

impl ScopeLock {
    #[allow(clippy::too_many_arguments)]
    pub fn acquire(
        path: &Path,
        lock_id: Id,
        scope: LockScope,
        scope_id: Id,
        holder_operation_id: Id,
        intent_digest: Digest,
        acquired_at: impl Into<String>,
        expires_at: impl Into<String>,
    ) -> Result<Self, HostControlError> {
        reject_link_or_non_file(path)?;
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path)
            .map_err(|error| HostControlError::io("scope lock open", &error))?;
        file.try_lock().map_err(|error| match error {
            std::fs::TryLockError::WouldBlock => HostControlError::new(
                HostControlErrorCode::Conflict,
                ErrorCategory::Prerequisite,
                "the requested host-control scope is already locked",
                true,
            ),
            std::fs::TryLockError::Error(error) => {
                HostControlError::io("scope lock acquisition", &error)
            }
        })?;

        let previous = read_record(&mut file)?;
        let fencing_token = match previous {
            None => 1,
            Some(record) => record.fencing_token.checked_add(1).ok_or_else(|| {
                HostControlError::new(
                    HostControlErrorCode::LockStale,
                    ErrorCategory::Internal,
                    "scope lock fencing token is exhausted",
                    false,
                )
            })?,
        };
        let acquired_at = acquired_at.into();
        let expires_at = expires_at.into();
        let acquired = Timestamp::from_str(&acquired_at)
            .map_err(|_| HostControlError::invalid("lock acquiredAt is invalid"))?;
        let expires = Timestamp::from_str(&expires_at)
            .map_err(|_| HostControlError::invalid("lock expiresAt is invalid"))?;
        if expires <= acquired {
            return Err(HostControlError::invalid(
                "lock expiresAt must be later than acquiredAt",
            ));
        }
        let record = LockRecord {
            lock_id,
            scope,
            scope_id,
            holder_operation_id,
            intent_digest,
            fencing_token,
            acquired_at,
            expires_at,
            state: LockState::Active,
        };
        write_record(&mut file, &record)?;
        Ok(Self {
            file,
            record,
            released: false,
        })
    }

    #[must_use]
    pub fn record(&self) -> &LockRecord {
        &self.record
    }

    pub fn release(mut self) -> Result<LockRecord, HostControlError> {
        self.record.state = LockState::Released;
        write_record(&mut self.file, &self.record)?;
        self.file
            .unlock()
            .map_err(|error| HostControlError::io("scope lock release", &error))?;
        self.released = true;
        Ok(self.record.clone())
    }
}

impl Drop for ScopeLock {
    fn drop(&mut self) {
        if !self.released {
            let _ = self.file.unlock();
        }
    }
}

fn read_record(file: &mut File) -> Result<Option<LockRecord>, HostControlError> {
    file.seek(SeekFrom::Start(0))
        .map_err(|error| HostControlError::io("scope lock read", &error))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|error| HostControlError::io("scope lock read", &error))?;
    if bytes.is_empty() {
        return Ok(None);
    }
    let record: LockRecord = serde_json::from_slice(&bytes).map_err(|_| {
        HostControlError::new(
            HostControlErrorCode::LockStale,
            ErrorCategory::Internal,
            "scope lock record is corrupt or unsupported",
            false,
        )
    })?;
    validate_record(&record)?;
    Ok(Some(record))
}

fn validate_record(record: &LockRecord) -> Result<(), HostControlError> {
    let acquired = Timestamp::from_str(&record.acquired_at);
    let expires = Timestamp::from_str(&record.expires_at);
    let valid = record.fencing_token >= 1
        && acquired
            .as_ref()
            .is_ok_and(|acquired| expires.as_ref().is_ok_and(|expires| expires > acquired));
    if valid {
        Ok(())
    } else {
        Err(HostControlError::new(
            HostControlErrorCode::LockStale,
            ErrorCategory::Internal,
            "scope lock record is corrupt or unsupported",
            false,
        ))
    }
}

fn write_record(file: &mut File, record: &LockRecord) -> Result<(), HostControlError> {
    let bytes = serde_json::to_vec(record).map_err(|_| {
        HostControlError::new(
            HostControlErrorCode::LockStale,
            ErrorCategory::Internal,
            "scope lock record could not be serialized",
            false,
        )
    })?;
    file.set_len(0)
        .and_then(|()| file.seek(SeekFrom::Start(0)).map(|_| ()))
        .and_then(|()| file.write_all(&bytes))
        .and_then(|()| file.sync_data())
        .map_err(|error| HostControlError::io("scope lock update", &error))
}

fn reject_link_or_non_file(path: &Path) -> Result<(), HostControlError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
            Err(HostControlError::new(
                HostControlErrorCode::LockStale,
                ErrorCategory::Internal,
                "scope lock path is not a regular file",
                false,
            ))
        }
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(HostControlError::io("scope lock inspection", &error)),
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        configuration::Digest,
        host_control::{HostControlErrorCode, Id, test_support::TestDirectory},
    };

    use super::{LockScope, ScopeLock};

    fn acquire(
        path: &std::path::Path,
        operation: &str,
    ) -> Result<ScopeLock, super::HostControlError> {
        ScopeLock::acquire(
            path,
            Id::new("lock-1").unwrap(),
            LockScope::Environment,
            Id::new("environment-1").unwrap(),
            Id::new(operation).unwrap(),
            Digest::of_text("intent"),
            "2026-08-22T10:00:00Z",
            "2026-08-22T10:05:00Z",
        )
    }

    #[test]
    fn conflicting_holder_is_rejected_and_fencing_increments() {
        let directory = TestDirectory::new();
        let path = directory.path().join("environment.lock");
        let first = acquire(&path, "operation-1").unwrap();
        let error = match acquire(&path, "operation-2") {
            Ok(_) => panic!("conflicting lock unexpectedly acquired"),
            Err(error) => error,
        };
        assert_eq!(error.code, HostControlErrorCode::Conflict);
        assert_eq!(first.record().fencing_token, 1);
        first.release().unwrap();

        let second = acquire(&path, "operation-2").unwrap();
        assert_eq!(second.record().fencing_token, 2);
    }
}
