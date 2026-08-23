use std::{
    collections::VecDeque,
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    str::FromStr,
};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::host_control::{HostControlError, Id};

pub const LOG_SEGMENT_BYTES: u64 = 16 * 1024 * 1024;
pub const LOG_RETENTION_SECONDS: u64 = 7 * 24 * 60 * 60;
pub const ENVIRONMENT_LOG_BYTES: u64 = 256 * 1024 * 1024;
pub const GLOBAL_LOG_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const LOG_RECORD_BYTES: usize = 64 * 1024;
const LOSS_SCHEMA: &str = "spacesuit.log-loss/v1";

#[derive(Clone, Copy, Debug)]
struct LogLimits {
    segment_bytes: u64,
    retention_seconds: u64,
    environment_bytes: u64,
    global_bytes: u64,
}

impl LogLimits {
    const PRODUCTION: Self = Self {
        segment_bytes: LOG_SEGMENT_BYTES,
        retention_seconds: LOG_RETENTION_SECONDS,
        environment_bytes: ENVIRONMENT_LOG_BYTES,
        global_bytes: GLOBAL_LOG_BYTES,
    };
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Debug,
    Info,
    Warn,
    Error,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum LogOutcome {
    Succeeded,
    Failed,
    Partial,
    Refused,
    Cancelled,
}

/// A log record is deliberately metadata-only. There is no message, argv,
/// path, prompt, payload, header, file-content, or arbitrary detail field.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LogRecord {
    pub timestamp: String,
    pub level: LogLevel,
    pub component: Id,
    pub event: Id,
    pub operation_id: Option<Id>,
    pub outcome: Option<LogOutcome>,
    pub reference: Option<Id>,
}

impl LogRecord {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        timestamp: impl Into<String>,
        level: LogLevel,
        component: impl Into<String>,
        event: impl Into<String>,
        operation_id: Option<Id>,
        outcome: Option<LogOutcome>,
        reference: Option<Id>,
    ) -> Result<Self, HostControlError> {
        let value = Self {
            timestamp: timestamp.into(),
            level,
            component: Id::new(component)?,
            event: Id::new(event)?,
            operation_id,
            outcome,
            reference,
        };
        value.validate()?;
        Ok(value)
    }

    fn validate(&self) -> Result<(), HostControlError> {
        if Timestamp::from_str(&self.timestamp).is_err() {
            Err(HostControlError::invalid(
                "log timestamp is not an RFC 3339 instant",
            ))
        } else {
            Ok(())
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LogAppendDisposition {
    Stored,
    Dropped,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LogAppendResult {
    pub disposition: LogAppendDisposition,
    pub dropped_records: u64,
    pub dropped_bytes: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LogSummary {
    pub schema: String,
    pub environment_id: Id,
    pub active_segments: u64,
    pub closed_segments: u64,
    pub retained_bytes: u64,
    pub dropped_records: u64,
    pub dropped_bytes: u64,
}

pub struct BoundedLogStore {
    root: PathBuf,
    limits: LogLimits,
}

impl BoundedLogStore {
    pub fn for_current_user() -> Result<Self, HostControlError> {
        let root = dirs::data_local_dir()
            .ok_or_else(|| HostControlError::invalid("native user data directory is unavailable"))?
            .join("spacesuit")
            .join("logs");
        Self::open(root)
    }

    pub fn open(root: impl Into<PathBuf>) -> Result<Self, HostControlError> {
        let root = root.into();
        if !root.is_absolute() {
            return Err(HostControlError::invalid("log root must be absolute"));
        }
        inspect_optional_directory(&root)?;
        Ok(Self {
            root,
            limits: LogLimits::PRODUCTION,
        })
    }

    #[cfg(test)]
    fn with_limits(root: PathBuf, limits: LogLimits) -> Result<Self, HostControlError> {
        let mut store = Self::open(root)?;
        store.limits = limits;
        Ok(store)
    }

    pub fn append(
        &self,
        environment_id: &Id,
        now_epoch_seconds: u64,
        record: &LogRecord,
    ) -> Result<LogAppendResult, HostControlError> {
        record.validate()?;
        let mut bytes = serde_json::to_vec(record)
            .map_err(|_| HostControlError::invalid("log record could not be serialized"))?;
        bytes.push(b'\n');
        if bytes.len() > LOG_RECORD_BYTES
            || u64::try_from(bytes.len()).unwrap_or(u64::MAX) > self.limits.segment_bytes
        {
            return Err(HostControlError::invalid(
                "log record exceeds its bounded metadata contract",
            ));
        }
        ensure_directory(&self.root)?;
        let environments = self.root.join("environments");
        ensure_directory(&environments)?;
        let environment = environments.join(environment_id.as_str());
        ensure_directory(&environment)?;
        let lock = global_lock(&self.root)?;

        self.evict_expired(now_epoch_seconds)?;
        let mut segments = self.scan_segments()?;
        let active = active_for(&segments, environment_id)?;
        let byte_length = u64::try_from(bytes.len())
            .map_err(|_| HostControlError::invalid("log record length overflow"))?;
        if active
            .as_ref()
            .is_some_and(|segment| segment.bytes + byte_length > self.limits.segment_bytes)
        {
            self.seal_path(
                &active.expect("the active segment exists"),
                now_epoch_seconds,
            )?;
            segments = self.scan_segments()?;
        }
        self.evict_for_capacity(environment_id, byte_length, &mut segments)?;
        let environment_bytes = segments
            .iter()
            .filter(|segment| &segment.environment_id == environment_id)
            .map(|segment| segment.bytes)
            .sum::<u64>();
        let global_bytes = segments.iter().map(|segment| segment.bytes).sum::<u64>();
        if environment_bytes.saturating_add(byte_length) > self.limits.environment_bytes
            || global_bytes.saturating_add(byte_length) > self.limits.global_bytes
        {
            let loss = increment_loss(&environment, byte_length)?;
            unlock(lock)?;
            return Ok(LogAppendResult {
                disposition: LogAppendDisposition::Dropped,
                dropped_records: loss.dropped_records,
                dropped_bytes: loss.dropped_bytes,
            });
        }
        let active = active_for(&segments, environment_id)?;
        let path = active.map_or_else(
            || environment.join(format!("active-{now_epoch_seconds:020}.jsonl")),
            |segment| segment.path,
        );
        inspect_optional_file(&path)?;
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(|error| HostControlError::io("log segment open", &error))?;
        file.write_all(&bytes)
            .and_then(|()| file.sync_data())
            .map_err(|error| HostControlError::io("log append", &error))?;
        let loss = read_loss(&environment)?;
        unlock(lock)?;
        Ok(LogAppendResult {
            disposition: LogAppendDisposition::Stored,
            dropped_records: loss.dropped_records,
            dropped_bytes: loss.dropped_bytes,
        })
    }

    pub fn seal_environment(
        &self,
        environment_id: &Id,
        now_epoch_seconds: u64,
    ) -> Result<(), HostControlError> {
        if !self.root.exists() {
            return Ok(());
        }
        let lock = global_lock(&self.root)?;
        let segments = self.scan_segments()?;
        if let Some(active) = active_for(&segments, environment_id)? {
            self.seal_path(&active, now_epoch_seconds)?;
        }
        unlock(lock)
    }

    pub fn summary(&self, environment_id: &Id) -> Result<LogSummary, HostControlError> {
        if !self.root.exists() {
            return Ok(LogSummary {
                schema: "spacesuit.log-summary/v1".to_owned(),
                environment_id: environment_id.clone(),
                active_segments: 0,
                closed_segments: 0,
                retained_bytes: 0,
                dropped_records: 0,
                dropped_bytes: 0,
            });
        }
        let segments = self.scan_segments()?;
        let selected: Vec<_> = segments
            .iter()
            .filter(|segment| &segment.environment_id == environment_id)
            .collect();
        let environment = self.root.join("environments").join(environment_id.as_str());
        let loss = read_loss(&environment)?;
        Ok(LogSummary {
            schema: "spacesuit.log-summary/v1".to_owned(),
            environment_id: environment_id.clone(),
            active_segments: u64::try_from(selected.iter().filter(|value| !value.closed).count())
                .unwrap_or(u64::MAX),
            closed_segments: u64::try_from(selected.iter().filter(|value| value.closed).count())
                .unwrap_or(u64::MAX),
            retained_bytes: selected.iter().map(|value| value.bytes).sum(),
            dropped_records: loss.dropped_records,
            dropped_bytes: loss.dropped_bytes,
        })
    }

    pub fn records(
        &self,
        environment_id: &Id,
        maximum_records: usize,
        since: Option<&str>,
    ) -> Result<Vec<LogRecord>, HostControlError> {
        if maximum_records == 0 || maximum_records > 10_000 {
            return Err(HostControlError::invalid(
                "logs maximumRecords must be between 1 and 10000",
            ));
        }
        let since = since
            .map(Timestamp::from_str)
            .transpose()
            .map_err(|_| HostControlError::invalid("logs since timestamp is invalid"))?;
        if !self.root.exists() {
            return Ok(Vec::new());
        }
        let mut segments: Vec<_> = self
            .scan_segments()?
            .into_iter()
            .filter(|segment| &segment.environment_id == environment_id)
            .collect();
        segments.sort_by_key(|segment| (segment.opened_at, segment.closed));
        let mut records = VecDeque::with_capacity(maximum_records);
        for segment in segments {
            let file = File::open(segment.path)
                .map_err(|error| HostControlError::io("log segment read", &error))?;
            for line in BufReader::new(file).lines() {
                let line =
                    line.map_err(|error| HostControlError::io("log segment read", &error))?;
                let record: LogRecord = serde_json::from_str(&line)
                    .map_err(|_| HostControlError::invalid("log segment is corrupt"))?;
                record.validate()?;
                let timestamp = Timestamp::from_str(&record.timestamp)
                    .map_err(|_| HostControlError::invalid("log timestamp is invalid"))?;
                if since.as_ref().is_some_and(|since| &timestamp < since) {
                    continue;
                }
                if records.len() == maximum_records {
                    records.pop_front();
                }
                records.push_back(record);
            }
        }
        Ok(records.into())
    }

    fn evict_expired(&self, now: u64) -> Result<(), HostControlError> {
        for segment in self.scan_segments()? {
            if segment.closed
                && segment.closed_at.is_some_and(|closed| {
                    now.saturating_sub(closed) >= self.limits.retention_seconds
                })
            {
                remove_segment(&segment)?;
            }
        }
        Ok(())
    }

    fn evict_for_capacity(
        &self,
        environment_id: &Id,
        incoming: u64,
        segments: &mut Vec<Segment>,
    ) -> Result<(), HostControlError> {
        segments.sort_by_key(|segment| (segment.closed_at.unwrap_or(u64::MAX), segment.opened_at));
        loop {
            let environment_bytes = segments
                .iter()
                .filter(|segment| &segment.environment_id == environment_id)
                .map(|segment| segment.bytes)
                .sum::<u64>();
            if environment_bytes.saturating_add(incoming) <= self.limits.environment_bytes {
                break;
            }
            let Some(index) = segments
                .iter()
                .position(|segment| segment.closed && &segment.environment_id == environment_id)
            else {
                break;
            };
            remove_segment(&segments[index])?;
            segments.remove(index);
        }
        loop {
            let global_bytes = segments.iter().map(|segment| segment.bytes).sum::<u64>();
            if global_bytes.saturating_add(incoming) <= self.limits.global_bytes {
                break;
            }
            let Some(index) = segments.iter().position(|segment| segment.closed) else {
                break;
            };
            remove_segment(&segments[index])?;
            segments.remove(index);
        }
        Ok(())
    }

    fn scan_segments(&self) -> Result<Vec<Segment>, HostControlError> {
        let environments = self.root.join("environments");
        if !environments.exists() {
            return Ok(Vec::new());
        }
        inspect_optional_directory(&environments)?;
        let mut segments = Vec::new();
        for environment in fs::read_dir(environments)
            .map_err(|error| HostControlError::io("log environment listing", &error))?
        {
            let environment = environment
                .map_err(|error| HostControlError::io("log environment listing", &error))?;
            if !environment
                .file_type()
                .map_err(|error| HostControlError::io("log environment inspection", &error))?
                .is_dir()
            {
                continue;
            }
            let Some(name) = environment.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            let Ok(environment_id) = Id::new(name) else {
                continue;
            };
            for entry in fs::read_dir(environment.path())
                .map_err(|error| HostControlError::io("log segment listing", &error))?
            {
                let entry =
                    entry.map_err(|error| HostControlError::io("log segment listing", &error))?;
                if !entry
                    .file_type()
                    .map_err(|error| HostControlError::io("log segment inspection", &error))?
                    .is_file()
                {
                    continue;
                }
                let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                    continue;
                };
                let Some((opened_at, closed_at)) = parse_segment_name(&name) else {
                    continue;
                };
                let bytes = entry
                    .metadata()
                    .map_err(|error| HostControlError::io("log segment inspection", &error))?
                    .len();
                if bytes > self.limits.segment_bytes {
                    return Err(HostControlError::invalid(
                        "log segment exceeds the configured hard bound",
                    ));
                }
                segments.push(Segment {
                    path: entry.path(),
                    environment_id: environment_id.clone(),
                    opened_at,
                    closed_at,
                    closed: closed_at.is_some(),
                    bytes,
                });
            }
        }
        Ok(segments)
    }

    fn seal_path(&self, segment: &Segment, now: u64) -> Result<(), HostControlError> {
        if segment.closed {
            return Ok(());
        }
        let parent = segment
            .path
            .parent()
            .ok_or_else(|| HostControlError::invalid("log segment has no parent"))?;
        for sequence in 0_u32..=u32::MAX {
            let target = parent.join(format!(
                "closed-{:020}-{now:020}-{sequence:010}.jsonl",
                segment.opened_at
            ));
            if !target.exists() {
                return fs::rename(&segment.path, target)
                    .map_err(|error| HostControlError::io("log segment sealing", &error));
            }
        }
        Err(HostControlError::invalid(
            "log segment sequence is exhausted",
        ))
    }
}

#[derive(Clone, Debug)]
struct Segment {
    path: PathBuf,
    environment_id: Id,
    opened_at: u64,
    closed_at: Option<u64>,
    closed: bool,
    bytes: u64,
}

fn active_for(
    segments: &[Segment],
    environment_id: &Id,
) -> Result<Option<Segment>, HostControlError> {
    let active: Vec<_> = segments
        .iter()
        .filter(|segment| !segment.closed && &segment.environment_id == environment_id)
        .cloned()
        .collect();
    match active.as_slice() {
        [] => Ok(None),
        [only] => Ok(Some(only.clone())),
        _ => Err(HostControlError::invalid(
            "multiple active log segments require recovery",
        )),
    }
}

fn parse_segment_name(name: &str) -> Option<(u64, Option<u64>)> {
    if let Some(value) = name
        .strip_prefix("active-")
        .and_then(|value| value.strip_suffix(".jsonl"))
    {
        return value.parse().ok().map(|opened| (opened, None));
    }
    let value = name.strip_prefix("closed-")?.strip_suffix(".jsonl")?;
    let mut fields = value.split('-');
    let opened = fields.next()?.parse().ok()?;
    let closed = fields.next()?.parse().ok()?;
    let _sequence: u32 = fields.next()?.parse().ok()?;
    fields.next().is_none().then_some((opened, Some(closed)))
}

fn remove_segment(segment: &Segment) -> Result<(), HostControlError> {
    fs::remove_file(&segment.path)
        .map_err(|error| HostControlError::io("log segment eviction", &error))
}

fn global_lock(root: &Path) -> Result<File, HostControlError> {
    let path = root.join("retention.lock");
    inspect_optional_file(&path)?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)
        .map_err(|error| HostControlError::io("log retention lock open", &error))?;
    file.try_lock().map_err(|error| match error {
        std::fs::TryLockError::WouldBlock => {
            HostControlError::invalid("log retention is already running")
        }
        std::fs::TryLockError::Error(error) => {
            HostControlError::io("log retention lock acquisition", &error)
        }
    })?;
    Ok(file)
}

fn unlock(file: File) -> Result<(), HostControlError> {
    file.unlock()
        .map_err(|error| HostControlError::io("log retention lock release", &error))
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LossRecord {
    #[serde(default = "loss_schema")]
    schema: String,
    dropped_records: u64,
    dropped_bytes: u64,
}

fn loss_schema() -> String {
    LOSS_SCHEMA.to_owned()
}

fn read_loss(environment: &Path) -> Result<LossRecord, HostControlError> {
    let path = environment.join("loss.json");
    inspect_optional_file(&path)?;
    match File::open(&path) {
        Ok(mut file) => {
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes)
                .map_err(|error| HostControlError::io("log loss counter read", &error))?;
            let value: LossRecord = serde_json::from_slice(&bytes)
                .map_err(|_| HostControlError::invalid("log loss counter is corrupt"))?;
            if value.schema != LOSS_SCHEMA {
                return Err(HostControlError::invalid(
                    "log loss counter version is unsupported",
                ));
            }
            Ok(value)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(LossRecord {
            schema: LOSS_SCHEMA.to_owned(),
            ..LossRecord::default()
        }),
        Err(error) => Err(HostControlError::io("log loss counter open", &error)),
    }
}

fn increment_loss(environment: &Path, bytes: u64) -> Result<LossRecord, HostControlError> {
    let mut value = read_loss(environment)?;
    value.dropped_records = value
        .dropped_records
        .checked_add(1)
        .ok_or_else(|| HostControlError::invalid("log loss counter overflow"))?;
    value.dropped_bytes = value
        .dropped_bytes
        .checked_add(bytes)
        .ok_or_else(|| HostControlError::invalid("log loss byte counter overflow"))?;
    let path = environment.join("loss.json");
    let stage = environment.join("loss.json.new");
    inspect_optional_file(&path)?;
    inspect_optional_file(&stage)?;
    if stage.exists() {
        fs::remove_file(&stage)
            .map_err(|error| HostControlError::io("log loss staging cleanup", &error))?;
    }
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&stage)
        .map_err(|error| HostControlError::io("log loss staging", &error))?;
    let encoded = serde_json::to_vec(&value)
        .map_err(|_| HostControlError::invalid("log loss counter could not be serialized"))?;
    file.write_all(&encoded)
        .and_then(|()| file.sync_all())
        .map_err(|error| HostControlError::io("log loss staging write", &error))?;
    drop(file);
    if path.exists() {
        fs::remove_file(&path)
            .map_err(|error| HostControlError::io("log loss counter replace", &error))?;
    }
    fs::rename(&stage, &path)
        .map_err(|error| HostControlError::io("log loss counter publish", &error))?;
    Ok(value)
}

fn inspect_optional_directory(path: &Path) -> Result<(), HostControlError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => Err(
            HostControlError::invalid("log path is not a regular directory"),
        ),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(HostControlError::io("log directory inspection", &error)),
    }
}

fn inspect_optional_file(path: &Path) -> Result<(), HostControlError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
            Err(HostControlError::invalid("log path is not a regular file"))
        }
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(HostControlError::io("log file inspection", &error)),
    }
}

fn ensure_directory(path: &Path) -> Result<(), HostControlError> {
    inspect_optional_directory(path)?;
    if !path.exists() {
        fs::create_dir_all(path)
            .map_err(|error| HostControlError::io("log directory creation", &error))?;
        inspect_optional_directory(path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{
        BoundedLogStore, LogAppendDisposition, LogLevel, LogLimits, LogOutcome, LogRecord,
    };
    use crate::host_control::{Id, test_support::TestDirectory};

    fn store(directory: &TestDirectory, global: u64) -> BoundedLogStore {
        BoundedLogStore::with_limits(
            directory.path().join("logs"),
            LogLimits {
                segment_bytes: 320,
                retention_seconds: 10,
                environment_bytes: 480,
                global_bytes: global,
            },
        )
        .unwrap()
    }

    fn record(serial: u64) -> LogRecord {
        LogRecord::new(
            format!("2026-08-22T12:00:{:02}Z", serial % 60),
            LogLevel::Info,
            "host-control",
            format!("operation-{serial}"),
            Some(Id::new(format!("operation-{serial}")).unwrap()),
            Some(LogOutcome::Succeeded),
            None,
        )
        .unwrap()
    }

    #[test]
    fn segments_rotate_and_caps_evict_only_closed_segments() {
        let directory = TestDirectory::new();
        let store = store(&directory, 960);
        let environment = Id::new("environment-1").unwrap();
        for serial in 0..8 {
            store
                .append(&environment, 100 + serial, &record(serial))
                .unwrap();
        }
        let summary = store.summary(&environment).unwrap();
        assert!(summary.active_segments <= 1);
        assert!(summary.retained_bytes <= 480);
        assert!(summary.closed_segments >= 1);
        assert!(store.records(&environment, 2, None).unwrap().len() <= 2);
    }

    #[test]
    fn no_eligible_closed_segment_drops_with_metadata_only_accounting() {
        let directory = TestDirectory::new();
        let store = store(&directory, 300);
        let first = Id::new("environment-1").unwrap();
        let second = Id::new("environment-2").unwrap();
        store.append(&first, 100, &record(1)).unwrap();
        let result = store.append(&second, 101, &record(2)).unwrap();
        assert_eq!(result.disposition, LogAppendDisposition::Dropped);
        assert_eq!(result.dropped_records, 1);
        assert!(result.dropped_bytes > 0);
        assert_eq!(store.summary(&second).unwrap().retained_bytes, 0);
    }

    #[test]
    fn arbitrary_messages_and_private_paths_are_not_part_of_the_record_contract() {
        let mut value = serde_json::to_value(record(1)).unwrap();
        value["message"] = serde_json::json!("secret C:\\private");
        assert!(serde_json::from_value::<LogRecord>(value).is_err());
        assert!(
            LogRecord::new(
                "2026-08-22T12:00:00Z",
                LogLevel::Info,
                "host-control",
                "contains private path",
                None,
                None,
                None,
            )
            .is_err()
        );
    }

    #[test]
    fn log_files_refuse_link_or_directory_substitution() {
        let directory = TestDirectory::new();
        let store = store(&directory, 960);
        let environment = Id::new("environment-1").unwrap();
        let environment_path = directory
            .path()
            .join("logs")
            .join("environments")
            .join(environment.as_str());
        fs::create_dir_all(environment_path.join("active-00000000000000000100.jsonl")).unwrap();
        assert!(store.append(&environment, 100, &record(1)).is_err());

        fs::remove_dir_all(environment_path.join("active-00000000000000000100.jsonl")).unwrap();
        fs::create_dir(environment_path.join("loss.json")).unwrap();
        assert!(store.summary(&environment).is_err());
    }
}
