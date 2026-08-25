use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

use flate2::{Compression, GzBuilder};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    configuration::Digest,
    host_control::{HostControlError, Id, OwnershipProof},
};

use super::{
    DestructivePreview, DoctorInspection, EnvironmentCompatibilityReport, LogSummary,
    RecoveryInspection, SchemaSupport, VersionReport,
};

pub const DIAGNOSTIC_PREVIEW_SCHEMA: &str = "spacesuit.diagnostic-preview/v1";
pub const DIAGNOSTIC_RESULT_SCHEMA: &str = "spacesuit.diagnostic-bundle/v1";
pub const MAX_DIAGNOSTIC_BYTES: u64 = 64 * 1024 * 1024;

const EXCLUSIONS: &[&str] = &[
    "credentials",
    "prompts-and-model-output",
    "user-and-repository-files",
    "process-environment",
    "core-files",
    "minidumps",
    "crash-dumps",
    "crash-reports",
    "debugger-memory",
];

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DiagnosticRecordKind {
    Version,
    EnvironmentCompatibility,
    OwnershipReceipt,
    DestructivePreview,
    RecoveryInspection,
    DoctorInspection,
    LogSummary,
}

#[derive(Clone, Debug)]
struct EncodedRecord {
    id: Id,
    kind: DiagnosticRecordKind,
    bytes: Vec<u8>,
}

/// A diagnostic snapshot accepts only already typed, metadata-only records.
/// It has no directory scanner or arbitrary file/byte source API.
#[derive(Clone, Debug, Default)]
pub struct DiagnosticSnapshot {
    records: BTreeMap<Id, EncodedRecord>,
}

impl DiagnosticSnapshot {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_version(&mut self, value: &VersionReport) -> Result<(), HostControlError> {
        self.insert(Id::new("version")?, DiagnosticRecordKind::Version, value)
    }

    pub fn add_environment(
        &mut self,
        value: &EnvironmentCompatibilityReport,
    ) -> Result<(), HostControlError> {
        value.validate(&SchemaSupport::current())?;
        self.insert(
            Id::new(format!("environment:{}", value.environment_id))?,
            DiagnosticRecordKind::EnvironmentCompatibility,
            value,
        )
    }

    pub fn add_doctor(&mut self, value: &DoctorInspection) -> Result<(), HostControlError> {
        self.insert(
            Id::new("doctor")?,
            DiagnosticRecordKind::DoctorInspection,
            value,
        )
    }

    pub fn add_log_summary(&mut self, value: &LogSummary) -> Result<(), HostControlError> {
        self.insert(
            Id::new(format!("logs:{}", value.environment_id))?,
            DiagnosticRecordKind::LogSummary,
            value,
        )
    }

    pub fn add_ownership(&mut self, value: &OwnershipProof) -> Result<(), HostControlError> {
        self.insert(
            Id::new(format!("ownership:{}", value.resource_id))?,
            DiagnosticRecordKind::OwnershipReceipt,
            value,
        )
    }

    pub fn add_destructive_preview(
        &mut self,
        value: &DestructivePreview,
    ) -> Result<(), HostControlError> {
        self.insert(
            Id::new(format!(
                "destructive:{}",
                &value.preview_digest.as_str()[7..39]
            ))?,
            DiagnosticRecordKind::DestructivePreview,
            value,
        )
    }

    pub fn add_recovery_inspection(
        &mut self,
        value: &RecoveryInspection,
    ) -> Result<(), HostControlError> {
        self.insert(
            Id::new(format!(
                "recovery:{}",
                &value.inspection_digest.as_str()[7..39]
            ))?,
            DiagnosticRecordKind::RecoveryInspection,
            value,
        )
    }

    fn insert(
        &mut self,
        id: Id,
        kind: DiagnosticRecordKind,
        value: &impl Serialize,
    ) -> Result<(), HostControlError> {
        let mut bytes = serde_json::to_vec(value)
            .map_err(|_| HostControlError::invalid("diagnostic record could not be serialized"))?;
        bytes.push(b'\n');
        if bytes.len() > usize::try_from(MAX_DIAGNOSTIC_BYTES).unwrap_or(usize::MAX) {
            return Err(HostControlError::invalid(
                "one diagnostic record exceeds the bundle bound",
            ));
        }
        if self.records.contains_key(&id) {
            return Err(HostControlError::invalid(
                "diagnostic record identity is duplicated",
            ));
        }
        self.records
            .insert(id.clone(), EncodedRecord { id, kind, bytes });
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct DiagnosticDestination {
    id: Id,
    path: PathBuf,
}

impl DiagnosticDestination {
    pub fn new(path: impl Into<PathBuf>) -> Result<Self, HostControlError> {
        let path = path.into();
        if !path.is_absolute() || path.file_name().is_none() {
            return Err(HostControlError::invalid(
                "diagnostic destination must be one absolute file path",
            ));
        }
        reject_existing_destination(&path)?;
        let digest = Digest::of_bytes(&native_path_bytes(&path));
        Ok(Self {
            id: Id::new(format!("destination:{}", &digest.as_str()[7..39]))?,
            path,
        })
    }

    #[must_use]
    pub fn id(&self) -> &Id {
        &self.id
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiagnosticManifestEntry {
    pub record_id: Id,
    pub record_kind: DiagnosticRecordKind,
    pub byte_length: u64,
    pub content_digest: Digest,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiagnosticPreview {
    pub schema: String,
    pub destination_id: Id,
    pub entries: Vec<DiagnosticManifestEntry>,
    pub exclusions: Vec<String>,
    pub total_uncompressed_bytes: u64,
    pub manifest_digest: Digest,
    pub consent_id: Id,
}

impl DiagnosticPreview {
    pub fn create(
        snapshot: &DiagnosticSnapshot,
        destination: &DiagnosticDestination,
    ) -> Result<Self, HostControlError> {
        let mut entries = Vec::with_capacity(snapshot.records.len());
        let mut total_uncompressed_bytes = 0_u64;
        for record in snapshot.records.values() {
            let byte_length = u64::try_from(record.bytes.len()).map_err(|_| {
                HostControlError::invalid("diagnostic record length is not representable")
            })?;
            total_uncompressed_bytes = total_uncompressed_bytes
                .checked_add(byte_length)
                .ok_or_else(|| HostControlError::invalid("diagnostic bundle length overflow"))?;
            entries.push(DiagnosticManifestEntry {
                record_id: record.id.clone(),
                record_kind: record.kind,
                byte_length,
                content_digest: Digest::of_bytes(&record.bytes),
            });
        }
        if total_uncompressed_bytes > MAX_DIAGNOSTIC_BYTES {
            return Err(HostControlError::invalid(
                "diagnostic bundle exceeds its 64 MiB bound",
            ));
        }
        let exclusions = EXCLUSIONS.iter().map(|value| (*value).to_owned()).collect();
        let manifest_digest = Digest::of_json(&json!({
            "schema": DIAGNOSTIC_PREVIEW_SCHEMA,
            "destinationId": &destination.id,
            "entries": &entries,
            "exclusions": &exclusions,
            "totalUncompressedBytes": total_uncompressed_bytes,
        }))
        .map_err(|_| HostControlError::invalid("diagnostic manifest could not be canonicalized"))?;
        let consent_id = Id::new(format!(
            "diagnostic-consent:{}",
            &manifest_digest.as_str()[7..]
        ))?;
        Ok(Self {
            schema: DIAGNOSTIC_PREVIEW_SCHEMA.to_owned(),
            destination_id: destination.id.clone(),
            entries,
            exclusions,
            total_uncompressed_bytes,
            manifest_digest,
            consent_id,
        })
    }

    pub fn write_bundle(
        &self,
        snapshot: &DiagnosticSnapshot,
        destination: &DiagnosticDestination,
        consent_id: &Id,
    ) -> Result<DiagnosticBundleResult, HostControlError> {
        let current = Self::create(snapshot, destination)?;
        if self != &current || &self.consent_id != consent_id {
            return Err(HostControlError::destructive_refused());
        }
        reject_existing_destination(&destination.path)?;
        let parent = destination.path.parent().ok_or_else(|| {
            HostControlError::invalid("diagnostic destination has no parent directory")
        })?;
        let metadata = fs::symlink_metadata(parent)
            .map_err(|error| HostControlError::io("diagnostic destination inspection", &error))?;
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Err(HostControlError::invalid(
                "diagnostic destination parent is not a regular directory",
            ));
        }
        let stage = parent.join(format!(
            ".spacesuit-diagnostic-{}.tmp",
            &self.manifest_digest.as_str()[7..23]
        ));
        reject_existing_destination(&stage)?;
        let stage_guard = StagedPath(stage.clone());
        let file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&stage)
            .map_err(|error| HostControlError::io("diagnostic staging", &error))?;
        let encoder = GzBuilder::new()
            .mtime(0)
            .write(file, Compression::default());
        let mut archive = tar::Builder::new(encoder);
        append_archive_entry(
            &mut archive,
            "manifest.json",
            &serde_json::to_vec(self).map_err(|_| {
                HostControlError::invalid("diagnostic manifest could not be serialized")
            })?,
        )?;
        for record in snapshot.records.values() {
            append_archive_entry(
                &mut archive,
                &format!("records/{}.json", record.id),
                &record.bytes,
            )?;
        }
        let encoder = archive
            .into_inner()
            .map_err(|error| HostControlError::io("diagnostic archive finish", &error))?;
        let file = encoder
            .finish()
            .map_err(|error| HostControlError::io("diagnostic compression finish", &error))?;
        file.sync_all()
            .map_err(|error| HostControlError::io("diagnostic staging sync", &error))?;
        drop(file);
        let mut bytes = Vec::new();
        File::open(&stage)
            .and_then(|mut file| file.read_to_end(&mut bytes))
            .map_err(|error| HostControlError::io("diagnostic verification read", &error))?;
        let bundle_digest = Digest::of_bytes(&bytes);
        let byte_length = u64::try_from(bytes.len())
            .map_err(|_| HostControlError::invalid("diagnostic archive length overflow"))?;
        fs::hard_link(&stage, &destination.path)
            .map_err(|error| HostControlError::io("diagnostic publish", &error))?;
        fs::remove_file(&stage)
            .map_err(|error| HostControlError::io("diagnostic staging cleanup", &error))?;
        stage_guard.disarm();
        sync_directory(parent);
        Ok(DiagnosticBundleResult {
            schema: DIAGNOSTIC_RESULT_SCHEMA.to_owned(),
            destination_id: destination.id.clone(),
            manifest_digest: self.manifest_digest.clone(),
            bundle_digest,
            byte_length,
        })
    }
}

fn append_archive_entry<W: Write>(
    archive: &mut tar::Builder<W>,
    path: &str,
    bytes: &[u8],
) -> Result<(), HostControlError> {
    let mut header = tar::Header::new_gnu();
    header.set_mode(0o600);
    header.set_mtime(0);
    header.set_size(
        u64::try_from(bytes.len())
            .map_err(|_| HostControlError::invalid("diagnostic entry length overflow"))?,
    );
    header.set_cksum();
    archive
        .append_data(&mut header, path, bytes)
        .map_err(|error| HostControlError::io("diagnostic archive write", &error))
}

fn reject_existing_destination(path: &Path) -> Result<(), HostControlError> {
    match fs::symlink_metadata(path) {
        Ok(_) => Err(HostControlError::invalid(
            "diagnostic destination already exists or conflicts",
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(HostControlError::io(
            "diagnostic destination inspection",
            &error,
        )),
    }
}

#[cfg(unix)]
fn native_path_bytes(path: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt as _;
    path.as_os_str().as_bytes().to_vec()
}

#[cfg(windows)]
fn native_path_bytes(path: &Path) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt as _;
    path.as_os_str()
        .encode_wide()
        .flat_map(u16::to_le_bytes)
        .collect()
}

#[cfg(not(any(unix, windows)))]
fn native_path_bytes(path: &Path) -> Vec<u8> {
    path.as_os_str().to_string_lossy().as_bytes().to_vec()
}

fn sync_directory(path: &Path) {
    if let Ok(directory) = File::open(path) {
        let _ = directory.sync_all();
    }
}

struct StagedPath(PathBuf);

impl StagedPath {
    fn disarm(mut self) {
        self.0 = PathBuf::new();
    }
}

impl Drop for StagedPath {
    fn drop(&mut self) {
        if !self.0.as_os_str().is_empty() {
            let _ = fs::remove_file(&self.0);
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiagnosticBundleResult {
    pub schema: String,
    pub destination_id: Id,
    pub manifest_digest: Digest,
    pub bundle_digest: Digest,
    pub byte_length: u64,
}

#[cfg(test)]
mod tests {
    use std::{fs, fs::File, io::Read};

    use flate2::read::GzDecoder;

    use super::{DiagnosticDestination, DiagnosticPreview, DiagnosticSnapshot};
    use crate::{
        host_control::test_support::TestDirectory,
        operations::{ProductBuild, SchemaSupport, TargetArchitecture, TargetOs, VersionReport},
    };

    fn version_report() -> VersionReport {
        VersionReport::new(
            ProductBuild::new(
                "0.1.0",
                "test-diagnostics",
                "0000000000000000000000000000000000000000",
                TargetOs::Windows,
                TargetArchitecture::Amd64,
            )
            .unwrap(),
            SchemaSupport::current(),
        )
        .unwrap()
    }

    #[test]
    fn bundles_have_no_file_scanner_and_ignore_adjacent_forbidden_artifacts() {
        let directory = TestDirectory::new();
        let sentinel = b"forbidden-process-environment-and-core-sentinel";
        fs::write(directory.path().join("core.123"), sentinel).unwrap();
        fs::write(directory.path().join("process.environ"), sentinel).unwrap();
        let destination =
            DiagnosticDestination::new(directory.path().join("bundle.tar.gz")).unwrap();
        let mut snapshot = DiagnosticSnapshot::new();
        snapshot.add_version(&version_report()).unwrap();
        let preview = DiagnosticPreview::create(&snapshot, &destination).unwrap();
        preview
            .write_bundle(&snapshot, &destination, &preview.consent_id)
            .unwrap();

        let decoder = GzDecoder::new(File::open(directory.path().join("bundle.tar.gz")).unwrap());
        let mut archive = tar::Archive::new(decoder);
        let mut names = Vec::new();
        for entry in archive.entries().unwrap() {
            let mut entry = entry.unwrap();
            names.push(entry.path().unwrap().to_string_lossy().to_string());
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            assert!(
                !bytes
                    .windows(sentinel.len())
                    .any(|window| window == sentinel)
            );
        }
        assert_eq!(names, vec!["manifest.json", "records/version.json"]);
    }

    #[test]
    fn changed_manifest_or_consent_creates_no_bundle() {
        let directory = TestDirectory::new();
        let path = directory.path().join("bundle.tar.gz");
        let destination = DiagnosticDestination::new(&path).unwrap();
        let mut original = DiagnosticSnapshot::new();
        original.add_version(&version_report()).unwrap();
        let preview = DiagnosticPreview::create(&original, &destination).unwrap();
        let wrong = crate::host_control::Id::new("different-consent").unwrap();
        assert!(
            preview
                .write_bundle(&original, &destination, &wrong)
                .is_err()
        );
        assert!(!path.exists());
    }
}
