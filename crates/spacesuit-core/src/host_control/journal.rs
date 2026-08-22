use std::{
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    str::FromStr,
};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::configuration::Digest;

use super::{ErrorCategory, HostControlError, HostControlErrorCode, Id};

const JOURNAL_VERSION: &str = "1.0.0";

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum JournalEvent {
    Intent {
        operation_id: Id,
        idempotency_key: Id,
        intent_digest: Digest,
    },
    ProviderObserved {
        operation_id: Id,
        disposition: ProviderDisposition,
        receipt_digest: Option<Digest>,
    },
    AdmissionNonceConsumed {
        operation_id: Id,
        nonce_digest: Digest,
    },
    Terminal {
        operation_id: Id,
        disposition: TerminalDisposition,
    },
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderDisposition {
    Succeeded,
    Failed,
    Partial,
    Unsupported,
    ContractMismatch,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum TerminalDisposition {
    Succeeded,
    Failed,
    Partial,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct JournalRecord {
    pub contract_version: String,
    pub sequence: u64,
    pub timestamp: String,
    pub previous_digest: Option<Digest>,
    pub event: JournalEvent,
    pub record_digest: Digest,
}

/// A small append-only, checksum-linked operation journal. Callers hold the
/// matching scope lock while appending.
pub struct Journal {
    path: PathBuf,
    file: File,
    records: Vec<JournalRecord>,
}

impl Journal {
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, HostControlError> {
        let path = path.into();
        reject_link_or_non_file(&path)?;
        let file = OpenOptions::new()
            .create(true)
            .read(true)
            .append(true)
            .open(&path)
            .map_err(|error| HostControlError::io("journal open", &error))?;
        let records = replay(&file)?;
        Ok(Self {
            path,
            file,
            records,
        })
    }

    #[must_use]
    pub fn records(&self) -> &[JournalRecord] {
        &self.records
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn append(
        &mut self,
        timestamp: impl Into<String>,
        event: JournalEvent,
    ) -> Result<&JournalRecord, HostControlError> {
        let timestamp = timestamp.into();
        Timestamp::from_str(&timestamp).map_err(|_| {
            HostControlError::invalid("journal timestamp is not an RFC 3339 instant")
        })?;
        let sequence = u64::try_from(self.records.len()).map_err(|_| {
            HostControlError::new(
                HostControlErrorCode::PartialState,
                ErrorCategory::Internal,
                "journal sequence overflow",
                false,
            )
        })?;
        let previous_digest = self
            .records
            .last()
            .map(|record| record.record_digest.clone());
        let record_digest = record_digest(sequence, &timestamp, &previous_digest, &event)?;
        let record = JournalRecord {
            contract_version: JOURNAL_VERSION.to_owned(),
            sequence,
            timestamp,
            previous_digest,
            event,
            record_digest,
        };
        let mut bytes = serde_json::to_vec(&record).map_err(|_| journal_corrupt())?;
        bytes.push(b'\n');
        self.file
            .write_all(&bytes)
            .and_then(|()| self.file.sync_data())
            .map_err(|error| HostControlError::io("journal append", &error))?;
        self.records.push(record);
        Ok(self.records.last().expect("a record was just appended"))
    }
}

fn replay(file: &File) -> Result<Vec<JournalRecord>, HostControlError> {
    let mut records = Vec::new();
    let reader = BufReader::new(
        file.try_clone()
            .map_err(|error| HostControlError::io("journal read", &error))?,
    );
    for line in reader.lines() {
        let line = line.map_err(|error| HostControlError::io("journal read", &error))?;
        if line.is_empty() {
            return Err(journal_corrupt());
        }
        let record: JournalRecord = serde_json::from_str(&line).map_err(|_| journal_corrupt())?;
        validate_record(&record, &records)?;
        records.push(record);
    }
    Ok(records)
}

fn validate_record(
    record: &JournalRecord,
    prior: &[JournalRecord],
) -> Result<(), HostControlError> {
    if record.contract_version != JOURNAL_VERSION
        || record.sequence != u64::try_from(prior.len()).map_err(|_| journal_corrupt())?
        || record.previous_digest != prior.last().map(|previous| previous.record_digest.clone())
        || Timestamp::from_str(&record.timestamp).is_err()
        || record.record_digest
            != record_digest(
                record.sequence,
                &record.timestamp,
                &record.previous_digest,
                &record.event,
            )?
    {
        return Err(journal_corrupt());
    }
    Ok(())
}

fn record_digest(
    sequence: u64,
    timestamp: &str,
    previous_digest: &Option<Digest>,
    event: &JournalEvent,
) -> Result<Digest, HostControlError> {
    Digest::of_json(&json!({
        "contractVersion": JOURNAL_VERSION,
        "sequence": sequence,
        "timestamp": timestamp,
        "previousDigest": previous_digest,
        "event": event,
    }))
    .map_err(|_| journal_corrupt())
}

fn reject_link_or_non_file(path: &Path) -> Result<(), HostControlError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
            Err(HostControlError::new(
                HostControlErrorCode::PartialState,
                ErrorCategory::Internal,
                "journal path is not a regular file",
                false,
            ))
        }
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(HostControlError::io("journal inspection", &error)),
    }
}

fn journal_corrupt() -> HostControlError {
    HostControlError::new(
        HostControlErrorCode::PartialState,
        ErrorCategory::Internal,
        "journal is incomplete, corrupt, or uses an unsupported version",
        false,
    )
}

#[cfg(test)]
mod tests {
    use std::{fs, io::Write};

    use crate::configuration::Digest;

    use super::{Journal, JournalEvent, TerminalDisposition};
    use crate::host_control::{HostControlErrorCode, Id, test_support::TestDirectory};

    #[test]
    fn journal_replays_an_intact_digest_chain() {
        let directory = TestDirectory::new();
        let path = directory.path().join("operations.jsonl");
        let operation_id = Id::new("operation-1").unwrap();
        {
            let mut journal = Journal::open(&path).unwrap();
            journal
                .append(
                    "2026-08-22T10:00:00Z",
                    JournalEvent::Intent {
                        operation_id: operation_id.clone(),
                        idempotency_key: Id::new("idempotency-1").unwrap(),
                        intent_digest: Digest::of_text("intent"),
                    },
                )
                .unwrap();
            journal
                .append(
                    "2026-08-22T10:00:01Z",
                    JournalEvent::Terminal {
                        operation_id,
                        disposition: TerminalDisposition::Succeeded,
                    },
                )
                .unwrap();
        }
        let journal = Journal::open(&path).unwrap();
        assert_eq!(journal.records().len(), 2);
        assert_eq!(journal.records()[1].sequence, 1);
    }

    #[test]
    fn a_partial_or_modified_record_fails_closed() {
        let directory = TestDirectory::new();
        let path = directory.path().join("operations.jsonl");
        let mut file = fs::File::create(&path).unwrap();
        file.write_all(b"{\"contractVersion\":\"1.0.0\"").unwrap();
        drop(file);
        let error = match Journal::open(&path) {
            Ok(_) => panic!("partial journal unexpectedly opened"),
            Err(error) => error,
        };
        assert_eq!(error.code, HostControlErrorCode::PartialState);
    }
}
