use std::{
    fs::{self, File, Metadata, OpenOptions},
    io::{Read, Seek, SeekFrom},
    path::{Component, Path, PathBuf},
};

use crate::configuration::Digest;
use zeroize::Zeroizing;

use super::{
    AuthenticationCapture, AuthenticationDelivery, AuthenticationIntent, AuthenticationSnapshot,
    AuthenticationWarning, ProjectionError, ProjectionMount, RefreshDecision, SecretBytes,
    SourceVersion,
};

const MAX_AUTHENTICATION_BYTES: usize = 16 * 1024 * 1024;

/// Validate and bind only the selected file; live delivery never copies its bytes.
pub fn prepare_authentication_mount(
    intent: &AuthenticationIntent,
) -> Result<Option<ProjectionMount>, ProjectionError> {
    if intent.delivery != AuthenticationDelivery::Live {
        return Ok(None);
    }
    authentication_mount(
        intent.projection_id.clone(),
        intent.target_claim_id_digest.clone(),
        &intent.source_path,
        intent.target_path.clone(),
        intent.writable,
        intent.follow_symlink,
    )
    .map(Some)
}

pub(super) fn authentication_mount(
    projection_id: crate::host_control::Id,
    target_claim_id_digest: Digest,
    path: &Path,
    target_path: String,
    writable: bool,
    follow_symlink: bool,
) -> Result<ProjectionMount, ProjectionError> {
    let resolved = checked_auth_path(path, follow_symlink)
        .map_err(|_| ProjectionError::authentication_unavailable())?;
    let source_path = if follow_symlink {
        let parent = path
            .parent()
            .ok_or_else(ProjectionError::authentication_unavailable)?;
        let name = path
            .file_name()
            .ok_or_else(ProjectionError::authentication_unavailable)?;
        fs::canonicalize(parent)
            .map_err(|_| ProjectionError::authentication_unavailable())?
            .join(name)
    } else {
        resolved
    };
    let source_path_digest =
        Digest::of_text(&super::prepare::host_path_identity_text(&source_path)?);
    Ok(ProjectionMount {
        projection_id,
        target_claim_id_digest,
        source_path_digest,
        entry_type: Some(super::ProjectionEntryType::File),
        source_path,
        target_path,
        writable,
        follow_symlink,
    })
}

/// Inspect whether the selected authentication source is a bounded readable
/// regular file without reading or returning any of its bytes.
pub fn inspect_authentication_source(
    intent: &AuthenticationIntent,
) -> Result<(), AuthenticationWarning> {
    checked_auth_path(&intent.source_path, intent.follow_symlink).map(|_| ())
}

pub(super) fn checked_auth_path(
    path: &Path,
    follow: bool,
) -> Result<PathBuf, AuthenticationWarning> {
    if follow {
        let parent = path.parent().ok_or(AuthenticationWarning::UnsafeSource)?;
        inspect_selected_path(parent)?;
        let leaf = fs::symlink_metadata(path).map_err(map_source_error)?;
        if !leaf.file_type().is_symlink() && (is_link_or_reparse(&leaf) || !leaf.is_file()) {
            return Err(AuthenticationWarning::UnsafeSource);
        }
    } else {
        inspect_selected_path(path)?;
    }
    let resolved = fs::canonicalize(path).map_err(map_source_error)?;
    inspect_authentication_path(if follow { &resolved } else { path })?;
    Ok(resolved)
}

fn inspect_authentication_path(path: &Path) -> Result<(), AuthenticationWarning> {
    let path_metadata = inspect_selected_path(path)?;
    if !path_metadata.is_file() {
        return Err(AuthenticationWarning::UnsafeSource);
    }
    if path_metadata.len() == 0 {
        return Err(AuthenticationWarning::Empty);
    }
    if path_metadata.len() > MAX_AUTHENTICATION_BYTES as u64 {
        return Err(AuthenticationWarning::Oversized);
    }
    let file = open_without_reparse(path)?;
    let opened = file
        .metadata()
        .map_err(|_| AuthenticationWarning::Unreadable)?;
    if !opened.is_file() || identity(&path_metadata) != identity(&opened) {
        return Err(AuthenticationWarning::Unstable);
    }
    Ok(())
}

/// Capture one stable, bounded, opaque official Codex authentication file.
/// Every source failure is represented by the prior-or-none decision and no
/// partial or empty value is returned.
#[must_use]
pub fn capture_authentication(
    intent: AuthenticationIntent,
    prior_source_version: Option<SourceVersion>,
) -> AuthenticationCapture {
    let projection_id = intent.projection_id.clone();
    match read_stable_capture(&intent.source_path, true, || {}) {
        Ok((secret, metadata)) => {
            // Version the selected file, not its credential bytes. This lets a
            // retained container keep credentials that Codex refreshed itself.
            let source_version = Digest::of_json(&serde_json::json!({
                "path": intent.source_path,
                "metadata": metadata,
            }))
            .ok()
            .and_then(|digest| {
                SourceVersion::parse(format!("auth-source-{}", &digest.as_str()[7..39],)).ok()
            });
            match (
                AuthenticationSnapshot::new(
                    projection_id.to_string(),
                    intent.plan_fingerprint,
                    intent.target_claim_id_digest,
                    intent.target_path,
                    prior_source_version.clone(),
                    secret,
                ),
                source_version,
            ) {
                (Ok(mut snapshot), Some(version)) => {
                    snapshot.source_version = version;
                    AuthenticationCapture::Available(snapshot)
                }
                _ => AuthenticationCapture::Unavailable(RefreshDecision::unavailable(
                    projection_id,
                    AuthenticationWarning::Unreadable,
                    prior_source_version,
                )),
            }
        }
        Err(warning) => AuthenticationCapture::Unavailable(RefreshDecision::unavailable(
            projection_id,
            warning,
            prior_source_version,
        )),
    }
}

pub(crate) fn read_stable(path: &Path) -> Result<SecretBytes, AuthenticationWarning> {
    read_stable_with_hook(path, true, || {})
}

pub(crate) fn read_stable_allow_empty(path: &Path) -> Result<SecretBytes, AuthenticationWarning> {
    read_stable_with_hook(path, false, || {})
}

fn read_stable_with_hook(
    path: &Path,
    require_nonempty: bool,
    between_reads: impl FnOnce(),
) -> Result<SecretBytes, AuthenticationWarning> {
    read_stable_capture(path, require_nonempty, between_reads).map(|(secret, _)| secret)
}

fn read_stable_capture(
    path: &Path,
    require_nonempty: bool,
    between_reads: impl FnOnce(),
) -> Result<(SecretBytes, FileIdentity), AuthenticationWarning> {
    let path_metadata = inspect_selected_path(path)?;
    if !path_metadata.is_file() {
        return Err(AuthenticationWarning::UnsafeSource);
    }
    if require_nonempty && path_metadata.len() == 0 {
        return Err(AuthenticationWarning::Empty);
    }
    if path_metadata.len() > MAX_AUTHENTICATION_BYTES as u64 {
        return Err(AuthenticationWarning::Oversized);
    }

    let mut file = open_without_reparse(path)?;
    let opened_before = file
        .metadata()
        .map_err(|_| AuthenticationWarning::Unreadable)?;
    if !opened_before.is_file()
        || identity(&path_metadata) != identity(&opened_before)
        || (require_nonempty && opened_before.len() == 0)
    {
        return Err(AuthenticationWarning::Unstable);
    }

    let mut first = Zeroizing::new(Vec::new());
    read_pass(&mut file, &mut first)?;
    if require_nonempty && first.is_empty() {
        return Err(AuthenticationWarning::Empty);
    }
    between_reads();
    file.seek(SeekFrom::Start(0))
        .map_err(|_| AuthenticationWarning::Unreadable)?;
    let mut second = Zeroizing::new(Vec::new());
    read_pass(&mut file, &mut second)?;

    let opened_after = file
        .metadata()
        .map_err(|_| AuthenticationWarning::Unreadable)?;
    let final_path_metadata = inspect_selected_path(path)?;
    if first.as_slice() != second.as_slice()
        || identity(&opened_before) != identity(&opened_after)
        || identity(&opened_after) != identity(&final_path_metadata)
    {
        return Err(AuthenticationWarning::Unstable);
    }
    Ok((SecretBytes::from_zeroizing(first), identity(&opened_after)))
}

fn read_pass(
    file: &mut File,
    output: &mut Zeroizing<Vec<u8>>,
) -> Result<(), AuthenticationWarning> {
    file.take((MAX_AUTHENTICATION_BYTES + 1) as u64)
        .read_to_end(output)
        .map_err(|_| AuthenticationWarning::Unreadable)?;
    if output.len() > MAX_AUTHENTICATION_BYTES {
        Err(AuthenticationWarning::Oversized)
    } else {
        Ok(())
    }
}

pub(super) fn inspect_selected_path(path: &Path) -> Result<Metadata, AuthenticationWarning> {
    if !path.is_absolute() {
        return Err(AuthenticationWarning::UnsafeSource);
    }
    let mut current = PathBuf::new();
    for component in path.components() {
        current.push(component.as_os_str());
        if matches!(component, Component::Prefix(_) | Component::RootDir) {
            continue;
        }
        let metadata = fs::symlink_metadata(&current).map_err(map_source_error)?;
        if is_link_or_reparse(&metadata) {
            return Err(AuthenticationWarning::UnsafeSource);
        }
    }
    fs::symlink_metadata(path).map_err(map_source_error)
}

fn map_source_error(error: std::io::Error) -> AuthenticationWarning {
    if error.kind() == std::io::ErrorKind::NotFound {
        AuthenticationWarning::Missing
    } else {
        AuthenticationWarning::Unreadable
    }
}

#[cfg(windows)]
fn open_without_reparse(path: &Path) -> Result<File, AuthenticationWarning> {
    use std::os::windows::fs::OpenOptionsExt;

    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(map_source_error)
}

#[cfg(unix)]
fn open_without_reparse(path: &Path) -> Result<File, AuthenticationWarning> {
    use std::os::unix::fs::OpenOptionsExt;
    OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(map_source_error)
}

#[cfg(windows)]
fn is_link_or_reparse(metadata: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;

    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn is_link_or_reparse(metadata: &Metadata) -> bool {
    metadata.file_type().is_symlink()
}

#[cfg(unix)]
#[derive(Eq, PartialEq, serde::Serialize)]
struct FileIdentity {
    device: u64,
    inode: u64,
    size: u64,
    mode: u32,
    modified_seconds: i64,
    modified_nanoseconds: i64,
}

#[cfg(unix)]
fn identity(metadata: &Metadata) -> FileIdentity {
    use std::os::unix::fs::MetadataExt;

    FileIdentity {
        device: metadata.dev(),
        inode: metadata.ino(),
        size: metadata.size(),
        mode: metadata.mode(),
        modified_seconds: metadata.mtime(),
        modified_nanoseconds: metadata.mtime_nsec(),
    }
}

#[cfg(windows)]
#[derive(Eq, PartialEq, serde::Serialize)]
struct FileIdentity {
    size: u64,
    attributes: u32,
    creation_time: u64,
    modified_time: u64,
}

#[cfg(windows)]
fn identity(metadata: &Metadata) -> FileIdentity {
    use std::os::windows::fs::MetadataExt;

    FileIdentity {
        size: metadata.file_size(),
        attributes: metadata.file_attributes(),
        creation_time: metadata.creation_time(),
        modified_time: metadata.last_write_time(),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use zeroize::Zeroizing;

    use super::{
        MAX_AUTHENTICATION_BYTES, capture_authentication, inspect_authentication_source,
        read_stable_with_hook,
    };
    use crate::{
        configuration::Digest,
        host_control::{Id, test_support::TestDirectory},
        projections::{
            AuthenticationCapture, AuthenticationDelivery, AuthenticationIntent,
            AuthenticationWarning, SecretBytes,
        },
    };

    fn source_test_directory() -> TestDirectory {
        TestDirectory::new_in(&std::env::current_dir().unwrap().join("target"))
    }

    #[test]
    fn authentication_file_versions_track_selected_source_not_each_capture() {
        let directory = source_test_directory();
        let source = directory.path().join("auth.json");
        fs::write(&source, b"opaque-canary").unwrap();
        let capture = |path| {
            let intent = AuthenticationIntent {
                delivery: AuthenticationDelivery::Copy,
                writable: false,
                follow_symlink: false,
                projection_id: Id::new("codex-owner").unwrap(),
                plan_fingerprint: Digest::of_text("plan"),
                target_claim_id_digest: Digest::of_text("claim"),
                source_path: path,
                target_path: "/home/developer/.codex/auth.json".to_owned(),
            };
            let AuthenticationCapture::Available(snapshot) = capture_authentication(intent, None)
            else {
                panic!("test authentication source unavailable");
            };
            snapshot.source_version().clone()
        };
        let first = capture(source.clone());
        assert_eq!(first, capture(source.clone()));
        fs::write(&source, b"changed-opaque-canary").unwrap();
        assert_ne!(first, capture(source.clone()));
        let moved = directory.path().join("selected-auth.json");
        fs::rename(source, &moved).unwrap();
        assert_ne!(first, capture(moved));
        assert!(!format!("{first:?}").contains("canary"));
    }

    #[cfg(unix)]
    #[test]
    fn opt_in_preserves_the_registered_filename_across_retarget_and_replacement() {
        use std::os::unix::fs::symlink;
        let root = source_test_directory();
        let folder = fs::canonicalize(root.path()).unwrap();
        let path = folder.join("auth.json");
        for file in ["one", "two"] {
            fs::write(folder.join(file), file).unwrap();
        }
        symlink("one", &path).unwrap();
        let prepare = |opt_in| {
            super::authentication_mount(
                Id::new("codex").unwrap(),
                Digest::of_text("auth"),
                &path,
                "/home/developer/.codex/auth.json".into(),
                false,
                opt_in,
            )
        };
        assert!(prepare(false).is_err());
        let registered = prepare(true).unwrap();
        assert_eq!(registered.source_path(), path);
        symlink("two", folder.join("next")).unwrap();
        fs::rename(folder.join("next"), &path).unwrap();
        assert_eq!(
            super::checked_auth_path(&path, true).unwrap(),
            folder.join("two")
        );
        assert_eq!(
            prepare(true).unwrap().source_path_digest(),
            registered.source_path_digest()
        );
        fs::rename(folder.join("one"), &path).unwrap();
        assert_eq!(super::checked_auth_path(&path, true).unwrap(), path);
        symlink(&folder, folder.join("bad")).unwrap();
        fs::rename(folder.join("bad"), &path).unwrap();
        assert!(prepare(true).is_err());
    }

    #[test]
    fn stable_nonempty_file_is_captured_without_debug_exposure() {
        let directory = source_test_directory();
        let source = directory.path().join("auth.json");
        fs::write(&source, b"opaque-canary").unwrap();
        let secret = read_stable_with_hook(&source, true, || {}).unwrap();
        assert_eq!(secret.len(), 13);
        assert_eq!(format!("{secret:?}"), "SecretBytes([REDACTED])");
    }

    #[test]
    fn metadata_only_status_distinguishes_available_and_empty_sources() {
        let directory = source_test_directory();
        let source = directory.path().join("auth.json");
        fs::write(&source, b"opaque-canary").unwrap();
        let intent = AuthenticationIntent {
            delivery: AuthenticationDelivery::Copy,
            writable: false,
            follow_symlink: false,
            projection_id: Id::new("codex-owner").unwrap(),
            plan_fingerprint: Digest::of_text("plan"),
            target_claim_id_digest: Digest::of_text("claim"),
            source_path: source.clone(),
            target_path: "/home/developer/.codex/auth.json".to_owned(),
        };
        inspect_authentication_source(&intent).unwrap();
        fs::write(source, b"").unwrap();
        assert_eq!(
            inspect_authentication_source(&intent).unwrap_err(),
            AuthenticationWarning::Empty
        );
    }

    #[test]
    fn empty_missing_and_oversized_sources_publish_nothing() {
        let directory = source_test_directory();
        let empty = directory.path().join("empty");
        fs::write(&empty, b"").unwrap();
        assert_eq!(
            read_stable_with_hook(&empty, true, || {}).unwrap_err(),
            AuthenticationWarning::Empty
        );
        assert_eq!(
            read_stable_with_hook(&directory.path().join("missing"), true, || {}).unwrap_err(),
            AuthenticationWarning::Missing
        );

        let oversized = directory.path().join("oversized");
        let file = fs::File::create(&oversized).unwrap();
        file.set_len((MAX_AUTHENTICATION_BYTES + 1) as u64).unwrap();
        assert_eq!(
            read_stable_with_hook(&oversized, true, || {}).unwrap_err(),
            AuthenticationWarning::Oversized
        );
    }

    #[test]
    fn concurrent_change_is_unstable_and_returns_no_partial_value() {
        let directory = source_test_directory();
        let source = directory.path().join("auth.json");
        fs::write(&source, b"first-complete").unwrap();
        assert_eq!(
            read_stable_with_hook(&source, true, || {
                fs::write(&source, b"second-complete").unwrap()
            })
            .unwrap_err(),
            AuthenticationWarning::Unstable
        );
    }

    #[test]
    fn secret_constructor_remains_zeroizing_and_redacted() {
        let secret = SecretBytes::from_zeroizing(Zeroizing::new(b"private".to_vec()));
        assert!(!format!("{secret:?}").contains("private"));
    }

    #[cfg(unix)]
    #[test]
    fn source_symlink_is_refused() {
        use std::os::unix::fs::symlink;

        let directory = source_test_directory();
        let target = directory.path().join("target");
        let source = directory.path().join("source");
        fs::write(&target, b"opaque").unwrap();
        symlink(&target, &source).unwrap();
        assert_eq!(
            read_stable_with_hook(&source, true, || {}).unwrap_err(),
            AuthenticationWarning::UnsafeSource
        );
    }
}
