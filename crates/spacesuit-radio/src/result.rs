use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

use sha2::{Digest as _, Sha256};
use spacesuit_core::configuration::Digest;

use crate::{
    MAX_AGGREGATE_RESULT_BYTES, MAX_RESULT_FILE_BYTES, MAX_RESULT_FILES, OpaqueRef,
    OutboundAttachment, RadioError, RadioErrorCode, RadioId,
    attachment::{ensure_private_directory, remove_owned_file, sha256_digest},
};

const OWNED_RESULT_PREFIX: &str = "radio-result-v1.";

fn result_error(message: &'static str) -> RadioError {
    RadioError::new(RadioErrorCode::ProviderAttachment, false, message)
}

fn storage_error(message: &'static str) -> RadioError {
    RadioError::new(RadioErrorCode::Storage, true, message)
}

/// One bounded file read through the provider's fixed result-drop boundary.
/// The bytes are intentionally not debug-printable.
pub struct CollectedResultFile {
    pub display_name: String,
    pub bytes: Vec<u8>,
    pub content_digest: Digest,
}

/// A controller-owned result file paired with the exact outbound descriptor.
/// The host path is private controller state and is never serialized.
pub struct ResultArtifactSource {
    pub descriptor: OutboundAttachment,
    pub host_path: PathBuf,
}

pub(crate) struct ResultStaging {
    root: PathBuf,
}

impl ResultStaging {
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, RadioError> {
        let root = root.into();
        if !root.is_absolute() {
            return Err(storage_error("result staging root must be absolute"));
        }
        ensure_private_directory(&root)?;
        Ok(Self { root })
    }

    pub fn store(
        &self,
        job_id: &RadioId,
        files: Vec<CollectedResultFile>,
    ) -> Result<Vec<OutboundAttachment>, RadioError> {
        if files.len() > MAX_RESULT_FILES {
            return Err(result_error("result set exceeds its file-count bound"));
        }
        let aggregate = files.iter().try_fold(0_u64, |total, file| {
            let length = u64::try_from(file.bytes.len())
                .map_err(|_| result_error("result file length overflowed"))?;
            if length > MAX_RESULT_FILE_BYTES
                || !(1..=255).contains(&file.display_name.chars().count())
                || Digest::of_bytes(&file.bytes) != file.content_digest
            {
                return Err(result_error(
                    "result file failed its bounded integrity contract",
                ));
            }
            total
                .checked_add(length)
                .ok_or_else(|| result_error("result aggregate overflowed"))
        })?;
        if aggregate > MAX_AGGREGATE_RESULT_BYTES {
            return Err(result_error("result set exceeds its aggregate byte bound"));
        }

        let job_digest = Digest::of_text(job_id.as_str());
        let job_component = digest_component(&job_digest)?;
        let directory = self.root.join(job_component);
        ensure_private_directory(&directory)?;
        let mut descriptors = Vec::with_capacity(files.len());
        let mut staged_paths = Vec::with_capacity(files.len());
        let store_result = (|| {
            for (index, file) in files.into_iter().enumerate() {
                let byte_length = u64::try_from(file.bytes.len())
                    .map_err(|_| result_error("result file length overflowed"))?;
                let identity = Digest::of_json(&serde_json::json!({
                    "jobId": job_id,
                    "index": index,
                    "displayName": &file.display_name,
                    "contentDigest": &file.content_digest,
                }))
                .map_err(|_| result_error("result identity could not be canonicalized"))?;
                let file_component = digest_component(&identity)?;
                let result_ref = OpaqueRef::new(format!(
                    "{OWNED_RESULT_PREFIX}{job_component}.{file_component}"
                ))?;
                let path = directory.join(file_component);
                ensure_direct_regular_or_absent(&directory, &path)?;
                staged_paths.push(path.clone());
                if path.exists() {
                    verify_file(&path, &file.content_digest, byte_length)?;
                } else {
                    let mut output = OpenOptions::new()
                        .create_new(true)
                        .write(true)
                        .open(&path)
                        .map_err(|_| storage_error("result staging file could not be created"))?;
                    output
                        .write_all(&file.bytes)
                        .and_then(|()| output.sync_all())
                        .map_err(|_| {
                            storage_error("result staging file could not be synchronized")
                        })?;
                    drop(output);
                    set_read_only(&path)?;
                    verify_file(&path, &file.content_digest, byte_length)?;
                }
                descriptors.push(OutboundAttachment::new(
                    RadioId::new(format!(
                        "result:{}",
                        identity.as_str().trim_start_matches("sha256:")
                    ))?,
                    result_ref,
                    file.content_digest,
                    byte_length,
                    file.display_name,
                )?);
            }
            Ok(())
        })();
        if let Err(error) = store_result {
            for path in staged_paths {
                let _ = remove_owned_file(&directory, &path);
            }
            let _ = fs::remove_dir(&directory);
            return Err(error);
        }
        Ok(descriptors)
    }

    pub fn resolve(
        &self,
        descriptor: &OutboundAttachment,
    ) -> Result<ResultArtifactSource, RadioError> {
        let (job_component, file_component) = parse_result_ref(&descriptor.result_ref)
            .ok_or_else(|| result_error("result reference is not controller-owned"))?;
        let directory = self.root.join(job_component);
        let path = directory.join(file_component);
        ensure_direct_regular_or_absent(&directory, &path)?;
        verify_file(&path, &descriptor.content_digest, descriptor.byte_length)?;
        Ok(ResultArtifactSource {
            descriptor: descriptor.clone(),
            host_path: path,
        })
    }

    pub fn cleanup<'a>(
        &self,
        descriptors: impl IntoIterator<Item = &'a OutboundAttachment>,
    ) -> Result<(), RadioError> {
        let mut directories = std::collections::BTreeSet::new();
        for descriptor in descriptors {
            let (job_component, file_component) = parse_result_ref(&descriptor.result_ref)
                .ok_or_else(|| result_error("result cleanup reference is invalid"))?;
            let directory = self.root.join(job_component);
            remove_owned_file(&directory, &directory.join(file_component))?;
            directories.insert(directory);
        }
        for directory in directories {
            match fs::remove_dir(&directory) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) if error.kind() == std::io::ErrorKind::DirectoryNotEmpty => {}
                Err(_) => return Err(storage_error("result staging directory was not removed")),
            }
        }
        Ok(())
    }

    pub fn reconcile(&self, retained: &[OutboundAttachment]) -> Result<(), RadioError> {
        let retained_keys = retained
            .iter()
            .map(|descriptor| {
                let (job, file) = parse_result_ref(&descriptor.result_ref)
                    .ok_or_else(|| result_error("retained result reference is invalid"))?;
                Ok((job.to_owned(), file.to_owned()))
            })
            .collect::<Result<std::collections::BTreeSet<_>, RadioError>>()?;
        for directory in fs::read_dir(&self.root)
            .map_err(|_| storage_error("result staging root could not be reconciled"))?
        {
            let directory = directory
                .map_err(|_| storage_error("result staging entry could not be inspected"))?;
            let job = directory
                .file_name()
                .into_string()
                .map_err(|_| result_error("result staging identity is not UTF-8"))?;
            let file_type = directory
                .file_type()
                .map_err(|_| storage_error("result staging entry type is unavailable"))?;
            if !safe_component(&job) || file_type.is_symlink() || !file_type.is_dir() {
                return Err(result_error(
                    "result staging root contains an unowned entry",
                ));
            }
            let directory_path = directory.path();
            for file in fs::read_dir(&directory_path)
                .map_err(|_| storage_error("result staging directory could not be reconciled"))?
            {
                let file =
                    file.map_err(|_| storage_error("result staging file could not be inspected"))?;
                let name = file
                    .file_name()
                    .into_string()
                    .map_err(|_| result_error("result staging file identity is not UTF-8"))?;
                let file_type = file
                    .file_type()
                    .map_err(|_| storage_error("result staging file type is unavailable"))?;
                if !safe_component(&name) || file_type.is_symlink() || !file_type.is_file() {
                    return Err(result_error(
                        "result staging directory contains an unowned entry",
                    ));
                }
                if !retained_keys.contains(&(job.clone(), name)) {
                    remove_owned_file(&directory_path, &file.path())?;
                }
            }
            match fs::remove_dir(&directory_path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::DirectoryNotEmpty => {}
                Err(_) => {
                    return Err(storage_error(
                        "empty result staging directory was not removed",
                    ));
                }
            }
        }
        Ok(())
    }
}

fn digest_component(digest: &Digest) -> Result<&str, RadioError> {
    digest
        .as_str()
        .strip_prefix("sha256:")
        .filter(|value| safe_component(value))
        .ok_or_else(|| result_error("result identity digest is invalid"))
}

fn parse_result_ref(reference: &OpaqueRef) -> Option<(&str, &str)> {
    let value = reference.as_str().strip_prefix(OWNED_RESULT_PREFIX)?;
    let (job, file) = value.split_once('.')?;
    (safe_component(job) && safe_component(file)).then_some((job, file))
}

fn safe_component(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn ensure_direct_regular_or_absent(parent: &Path, path: &Path) -> Result<(), RadioError> {
    if path.parent() != Some(parent) {
        return Err(result_error("result file is not a direct owned child"));
    }
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
            Err(result_error("result file is not a regular owned file"))
        }
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(storage_error("result staging file is unavailable")),
    }
}

fn verify_file(path: &Path, expected: &Digest, expected_length: u64) -> Result<(), RadioError> {
    let metadata = fs::symlink_metadata(path)
        .map_err(|_| storage_error("result staging file is unavailable"))?;
    if metadata.file_type().is_symlink()
        || !metadata.is_file()
        || metadata.len() != expected_length
        || expected_length > MAX_RESULT_FILE_BYTES
    {
        return Err(result_error("result staging file changed shape"));
    }
    let mut input = fs::File::open(path)
        .map_err(|_| storage_error("result staging file could not be opened"))?;
    let mut hasher = Sha256::new();
    let mut total = 0_u64;
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = input
            .read(&mut buffer)
            .map_err(|_| storage_error("result staging file could not be read"))?;
        if count == 0 {
            break;
        }
        total = total
            .checked_add(count as u64)
            .ok_or_else(|| result_error("result staging byte count overflowed"))?;
        if total > MAX_RESULT_FILE_BYTES {
            return Err(result_error("result staging file exceeded its bound"));
        }
        hasher.update(&buffer[..count]);
    }
    if total != expected_length || sha256_digest(hasher.finalize().as_slice())? != *expected {
        return Err(result_error(
            "result staging file failed its integrity check",
        ));
    }
    Ok(())
}

fn set_read_only(path: &Path) -> Result<(), RadioError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(path, fs::Permissions::from_mode(0o400))
            .map_err(|_| storage_error("result staging permissions could not be set"))?;
    }
    #[cfg(windows)]
    {
        let mut permissions = fs::metadata(path)
            .map_err(|_| storage_error("result staging permissions are unavailable"))?
            .permissions();
        permissions.set_readonly(true);
        fs::set_permissions(path, permissions)
            .map_err(|_| storage_error("result staging permissions could not be set"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use super::{CollectedResultFile, ResultStaging};
    use crate::{MAX_RESULT_FILES, RadioId};
    use spacesuit_core::configuration::Digest;

    struct TestRoot(PathBuf);

    impl TestRoot {
        fn new() -> Self {
            let mut random = [0_u8; 8];
            getrandom::getrandom(&mut random).unwrap();
            let suffix: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
            let path = std::env::temp_dir().join(format!("spacesuit-radio-result-{suffix}"));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestRoot {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn result_staging_uses_opaque_paths_and_revalidates_bytes() {
        let root = TestRoot::new();
        let staging = ResultStaging::open(root.0.join("results")).unwrap();
        let bytes = b"bounded result".to_vec();
        let descriptor = staging
            .store(
                &RadioId::new("job-1").unwrap(),
                vec![CollectedResultFile {
                    display_name: "report.txt".to_owned(),
                    content_digest: Digest::of_bytes(&bytes),
                    bytes,
                }],
            )
            .unwrap()
            .remove(0);
        let source = staging.resolve(&descriptor).unwrap();
        assert!(!source.host_path.to_string_lossy().contains("report.txt"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mut permissions = fs::metadata(&source.host_path).unwrap().permissions();
            assert_eq!(permissions.mode() & 0o777, 0o400);
            permissions.set_mode(0o600);
            fs::set_permissions(&source.host_path, permissions).unwrap();
            fs::write(&source.host_path, b"changed").unwrap();
            assert!(staging.resolve(&descriptor).is_err());
        }
        #[cfg(windows)]
        {
            let permissions = fs::metadata(&source.host_path).unwrap().permissions();
            assert!(permissions.readonly());
            fs::write(&source.host_path, b"changed").unwrap_err();
        }
        staging.cleanup([&descriptor]).unwrap();
    }

    #[test]
    fn result_count_bound_is_closed() {
        let root = TestRoot::new();
        let staging = ResultStaging::open(root.0.join("results")).unwrap();
        let files = (0..=MAX_RESULT_FILES)
            .map(|index| CollectedResultFile {
                display_name: format!("result-{index}"),
                content_digest: Digest::of_bytes(&[]),
                bytes: Vec::new(),
            })
            .collect();
        assert!(
            staging
                .store(&RadioId::new("job-1").unwrap(), files)
                .is_err()
        );
    }

    #[test]
    fn startup_reconciliation_keeps_only_durable_result_descriptors() {
        let root = TestRoot::new();
        let staging = ResultStaging::open(root.0.join("results")).unwrap();
        let retained_bytes = b"retained".to_vec();
        let orphan_bytes = b"orphan".to_vec();
        let retained = staging
            .store(
                &RadioId::new("job-retained").unwrap(),
                vec![CollectedResultFile {
                    display_name: "retained.txt".to_owned(),
                    content_digest: Digest::of_bytes(&retained_bytes),
                    bytes: retained_bytes,
                }],
            )
            .unwrap()
            .remove(0);
        let orphan = staging
            .store(
                &RadioId::new("job-orphan").unwrap(),
                vec![CollectedResultFile {
                    display_name: "orphan.txt".to_owned(),
                    content_digest: Digest::of_bytes(&orphan_bytes),
                    bytes: orphan_bytes,
                }],
            )
            .unwrap()
            .remove(0);

        staging.reconcile(std::slice::from_ref(&retained)).unwrap();

        assert!(staging.resolve(&retained).is_ok());
        assert!(staging.resolve(&orphan).is_err());
        staging.cleanup([&retained]).unwrap();
    }
}
