use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    io::{Read, Seek, Write},
    path::{Component, Path, PathBuf},
};

use getrandom::getrandom;
use serde::Serialize;
use sha2::{Digest as _, Sha256};

use crate::{
    Digest, Identifier, SessionError,
    error::{file, limit},
};

const RESULT_FILE_MAX: u64 = 100 * 1024 * 1024;
const RESULT_AGGREGATE_MAX: usize = 250 * 1024 * 1024;
const RESULT_FILE_COUNT_MAX: usize = 10;

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultFile {
    pub display_name: String,
    pub media_class: &'static str,
    pub length: u64,
    pub content_digest: Digest,
    pub offset: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CollectedResult {
    pub files: Vec<ResultFile>,
    pub body: Vec<u8>,
}

/// Capability-like roots for files owned by this one environment session.
#[derive(Clone, Debug)]
pub struct OwnedFileStore {
    inbox: PathBuf,
    outbox: PathBuf,
    #[cfg(target_os = "linux")]
    inbox_directory: std::sync::Arc<File>,
}

impl OwnedFileStore {
    pub fn open(inbox: impl AsRef<Path>, outbox: impl AsRef<Path>) -> Result<Self, SessionError> {
        let inbox = validate_root(inbox.as_ref())?;
        let outbox = validate_root(outbox.as_ref())?;
        if inbox == outbox || inbox.starts_with(&outbox) || outbox.starts_with(&inbox) {
            return Err(file("owned roots must be separate directories"));
        }
        #[cfg(target_os = "linux")]
        let inbox_directory = {
            use std::os::unix::fs::OpenOptionsExt as _;
            std::sync::Arc::new(
                OpenOptions::new()
                    .read(true)
                    .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
                    .open(&inbox)
                    .map_err(|_| file("owned inbox could not be opened directly"))?,
            )
        };
        Ok(Self {
            inbox,
            outbox,
            #[cfg(target_os = "linux")]
            inbox_directory,
        })
    }

    fn inbox_io_root(&self) -> Result<PathBuf, SessionError> {
        if validate_root(&self.inbox)? != self.inbox {
            return Err(file("owned inbox path changed"));
        }
        #[cfg(target_os = "linux")]
        {
            use std::os::{fd::AsRawFd as _, unix::fs::MetadataExt as _};
            let current =
                fs::symlink_metadata(&self.inbox).map_err(|_| file("owned inbox disappeared"))?;
            let pinned = self
                .inbox_directory
                .metadata()
                .map_err(|_| file("owned inbox handle is unavailable"))?;
            if current.dev() != pinned.dev() || current.ino() != pinned.ino() {
                return Err(file("owned inbox identity changed"));
            }
            // The shipped Linux endpoint keeps file operations anchored to the
            // opened directory even if the namespace changes during a request.
            Ok(PathBuf::from(format!(
                "/proc/self/fd/{}",
                self.inbox_directory.as_raw_fd()
            )))
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(self.inbox.clone())
        }
    }

    #[must_use]
    pub fn attachment_path(&self, attachment_id: &Identifier) -> PathBuf {
        self.inbox.join(derived_name("attachment", attachment_id))
    }

    #[must_use]
    pub fn result_drop_path(&self, result_drop_id: &Identifier) -> PathBuf {
        self.outbox.join(derived_name("result", result_drop_id))
    }

    pub fn stage_attachment(
        &self,
        attachment_id: &Identifier,
        expected_length: u64,
        expected_digest: Digest,
        body: &[u8],
    ) -> Result<PathBuf, SessionError> {
        if expected_length > RESULT_FILE_MAX || body.len() as u64 != expected_length {
            return Err(limit("attachment length is outside its declared bound"));
        }
        if Digest::of(body) != expected_digest {
            return Err(file("attachment digest does not match"));
        }

        let inbox = self.inbox_io_root()?;
        let destination = inbox.join(derived_name("attachment", attachment_id));
        let owner = fs::metadata(&inbox).map_err(|_| file("owned inbox is unavailable"))?;
        match fs::symlink_metadata(&destination) {
            Ok(_) => {
                verify_and_seal_attachment(&destination, &owner, expected_length, expected_digest)?;
                self.inbox_io_root()?;
                return Ok(self.attachment_path(attachment_id));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(file("owned destination could not be inspected")),
        }
        let (stage_path, mut stage) = create_stage_file(&inbox)?;
        let outcome = (|| {
            stage
                .write_all(body)
                .and_then(|()| stage.sync_all())
                .map_err(|_| file("attachment staging write failed"))?;
            let metadata = stage
                .metadata()
                .map_err(|_| file("attachment staging metadata failed"))?;
            if !metadata.file_type().is_file() || metadata.len() != expected_length {
                return Err(file("attachment staging file changed"));
            }
            drop(stage);
            match fs::hard_link(&stage_path, &destination) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(_) => return Err(file("attachment could not be published")),
            }
            fs::remove_file(&stage_path)
                .map_err(|_| file("attachment staging link could not be removed"))?;
            verify_and_seal_attachment(&destination, &owner, expected_length, expected_digest)?;
            self.inbox_io_root()?;
            Ok(self.attachment_path(attachment_id))
        })();
        if outcome.is_err() {
            let _ = fs::remove_file(&stage_path);
        }
        outcome
    }

    pub fn remove_attachment(&self, attachment_id: &Identifier) -> Result<(), SessionError> {
        let path = self
            .inbox_io_root()?
            .join(derived_name("attachment", attachment_id));
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
                return Err(file("owned attachment is not a direct regular file"));
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return self.inbox_io_root().map(|_| ());
            }
            Err(_) => return Err(file("owned attachment could not be inspected")),
        }
        #[cfg(windows)]
        restore_attachment_write_permission(&path)?;
        match fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(file("owned attachment could not be removed")),
        }
        self.inbox_io_root().map(|_| ())
    }

    pub fn prepare_result_drop(
        &self,
        result_drop_id: &Identifier,
    ) -> Result<PathBuf, SessionError> {
        let path = self.result_drop_path(result_drop_id);
        reject_existing_path(&path)?;
        create_private_directory(&path).map_err(|_| file("result drop could not be created"))?;
        require_direct_directory(&path)?;
        Ok(path)
    }

    pub fn collect_result_files(
        &self,
        result_drop_id: &Identifier,
    ) -> Result<CollectedResult, SessionError> {
        let drop = self.result_drop_path(result_drop_id);
        require_direct_directory(&drop)?;
        let mut paths = direct_entries(&drop)?;
        if paths.len() > RESULT_FILE_COUNT_MAX {
            return Err(limit("result file count exceeds its bound"));
        }
        paths.sort_by(|left, right| left.file_name().cmp(&right.file_name()));

        let mut folded_names = BTreeSet::new();
        let mut body = Vec::new();
        let mut files = Vec::with_capacity(paths.len());
        for path in paths {
            let display_name = path
                .file_name()
                .and_then(|name| name.to_str())
                .filter(|name| !name.is_empty() && name.chars().count() <= 255)
                .ok_or_else(|| file("result display name is invalid"))?
                .to_owned();
            if !folded_names.insert(display_name.to_lowercase()) {
                return Err(file("result display names collide"));
            }
            let link_metadata =
                fs::symlink_metadata(&path).map_err(|_| file("result file metadata failed"))?;
            if link_metadata.file_type().is_symlink() || !link_metadata.file_type().is_file() {
                return Err(file("result entry is not a direct regular file"));
            }
            if link_metadata.len() > RESULT_FILE_MAX {
                return Err(limit("result file exceeds its bound"));
            }

            let mut input = open_direct_read(&path)?;
            let before = input
                .metadata()
                .map_err(|_| file("result file metadata failed"))?;
            if !before.file_type().is_file() || before.len() != link_metadata.len() {
                return Err(file("result file changed before collection"));
            }
            let offset = body.len();
            let next_length = offset
                .checked_add(before.len() as usize)
                .ok_or_else(|| limit("result aggregate cannot be represented"))?;
            if next_length > RESULT_AGGREGATE_MAX {
                return Err(limit("result aggregate exceeds its bound"));
            }
            input
                .read_to_end(&mut body)
                .map_err(|_| file("result file could not be read"))?;
            if body.len() != next_length {
                return Err(file("result file length changed while reading"));
            }
            let after = input
                .metadata()
                .map_err(|_| file("result file metadata failed"))?;
            let final_link = fs::symlink_metadata(&path)
                .map_err(|_| file("result file disappeared during collection"))?;
            if !same_file_state(&before, &after)
                || final_link.file_type().is_symlink()
                || !same_file_state(&before, &final_link)
            {
                return Err(file("result file changed during collection"));
            }
            let bytes = &body[offset..next_length];
            files.push(ResultFile {
                media_class: media_class(&display_name),
                display_name,
                length: before.len(),
                content_digest: Digest::of(bytes),
                offset: offset as u64,
            });
        }
        Ok(CollectedResult { files, body })
    }

    pub fn remove_result_drop(&self, result_drop_id: &Identifier) -> Result<(), SessionError> {
        let drop = self.result_drop_path(result_drop_id);
        require_direct_directory(&drop)?;
        let entries = direct_entries(&drop)?;
        if entries.len() > RESULT_FILE_COUNT_MAX {
            return Err(limit("result file count exceeds its bound"));
        }
        for entry in &entries {
            require_direct_file(entry)?;
        }
        for entry in entries {
            fs::remove_file(entry).map_err(|_| file("result file could not be removed"))?;
        }
        fs::remove_dir(drop).map_err(|_| file("result drop could not be removed"))
    }
}

fn require_owned_attachment(
    metadata: &fs::Metadata,
    owner: &fs::Metadata,
    length: u64,
) -> Result<(), SessionError> {
    if metadata.file_type().is_symlink() || !metadata.is_file() || metadata.len() != length {
        return Err(file("attachment is not the expected direct regular file"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        if metadata.uid() != owner.uid() || metadata.nlink() != 1 {
            return Err(file("attachment ownership or link count is invalid"));
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt as _;
        let _ = owner;
        if metadata.file_attributes() & 0x400 != 0 {
            return Err(file("attachment is a reparse point"));
        }
    }
    Ok(())
}

fn verify_attachment_pass(
    path: &Path,
    input: &mut File,
    owner: &fs::Metadata,
    length: u64,
    digest: Digest,
    after_read: impl FnOnce(),
) -> Result<(), SessionError> {
    let before = input
        .metadata()
        .map_err(|_| file("attachment metadata is unavailable"))?;
    let initial_path =
        fs::symlink_metadata(path).map_err(|_| file("attachment path is unavailable"))?;
    require_owned_attachment(&before, owner, length)?;
    require_owned_attachment(&initial_path, owner, length)?;
    if !same_file_state(&before, &initial_path) {
        return Err(file("attachment changed before verification"));
    }
    input
        .rewind()
        .map_err(|_| file("attachment could not be read"))?;
    let mut bounded = input.take(length + 1);
    let mut hasher = Sha256::new();
    let mut total = 0_u64;
    let mut buffer = [0_u8; 8192];
    loop {
        let count = bounded
            .read(&mut buffer)
            .map_err(|_| file("attachment could not be read"))?;
        if count == 0 {
            break;
        }
        total += count as u64;
        hasher.update(&buffer[..count]);
    }
    if total != length || <[u8; 32]>::from(hasher.finalize()) != digest.bytes() {
        return Err(file("existing attachment content does not match"));
    }
    after_read();
    let after = bounded
        .get_ref()
        .metadata()
        .map_err(|_| file("attachment metadata is unavailable"))?;
    let final_path = fs::symlink_metadata(path)
        .map_err(|_| file("attachment disappeared during verification"))?;
    require_owned_attachment(&final_path, owner, length)?;
    if !same_file_state(&before, &after) || !same_file_state(&before, &final_path) {
        return Err(file("attachment changed during verification"));
    }
    Ok(())
}

fn verify_and_seal_attachment(
    path: &Path,
    owner: &fs::Metadata,
    length: u64,
    digest: Digest,
) -> Result<(), SessionError> {
    let metadata = fs::symlink_metadata(path)
        .map_err(|_| file("attachment publication could not be verified"))?;
    require_owned_attachment(&metadata, owner, length)?;
    let mut input = open_attachment_read(path)?;
    verify_attachment_pass(path, &mut input, owner, length, digest, || {})?;
    let metadata = input
        .metadata()
        .map_err(|_| file("verified attachment metadata is unavailable"))?;
    let mut permissions = metadata.permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        permissions.set_mode(0o400);
    }
    #[cfg(not(unix))]
    permissions.set_readonly(true);
    if permissions != metadata.permissions() {
        input
            .set_permissions(permissions)
            .map_err(|_| file("verified attachment could not be made read-only"))?;
        #[cfg(unix)]
        input
            .sync_all()
            .map_err(|_| file("attachment permissions could not be synced"))?;
        verify_attachment_pass(path, &mut input, owner, length, digest, || {})?;
    }
    Ok(())
}

#[cfg(windows)]
#[allow(clippy::permissions_set_readonly_false)]
fn restore_attachment_write_permission(path: &Path) -> Result<(), SessionError> {
    let input = open_attachment_read(path)?;
    let mut permissions = input
        .metadata()
        .map_err(|_| file("owned attachment metadata is unavailable"))?
        .permissions();
    permissions.set_readonly(false);
    input
        .set_permissions(permissions)
        .map_err(|_| file("owned attachment cleanup permissions could not be set"))
}

fn validate_root(path: &Path) -> Result<PathBuf, SessionError> {
    if !path.is_absolute()
        || path
            .components()
            .any(|component| matches!(component, Component::ParentDir | Component::CurDir))
    {
        return Err(file("owned root must be an absolute normalized path"));
    }
    let metadata = fs::symlink_metadata(path).map_err(|_| file("owned root does not exist"))?;
    if metadata.file_type().is_symlink() || !metadata.file_type().is_dir() {
        return Err(file("owned root is not a direct directory"));
    }
    fs::canonicalize(path).map_err(|_| file("owned root could not be canonicalized"))
}

fn derived_name(kind: &str, identifier: &Identifier) -> String {
    let digest = Digest::of(identifier.as_str().as_bytes()).to_string();
    format!("{kind}-{}", digest.trim_start_matches("sha256:"))
}

fn reject_existing_path(path: &Path) -> Result<(), SessionError> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Ok(_) => Err(file("owned destination already exists")),
        Err(_) => Err(file("owned destination could not be inspected")),
    }
}

fn create_stage_file(root: &Path) -> Result<(PathBuf, File), SessionError> {
    for _ in 0..16 {
        let mut random = [0_u8; 16];
        getrandom(&mut random).map_err(|_| file("staging name entropy failed"))?;
        let mut suffix = String::with_capacity(32);
        for byte in random {
            use std::fmt::Write as _;
            write!(&mut suffix, "{byte:02x}").expect("writing to String cannot fail");
        }
        let path = root.join(format!(".stage-{suffix}"));
        match create_new_direct(&path) {
            Ok(handle) => return Ok((path, handle)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return Err(file("staging file could not be created")),
        }
    }
    Err(file("a unique staging file could not be created"))
}

fn create_new_direct(path: &Path) -> std::io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC);
    }
    options.open(path)
}

fn open_direct_read(path: &Path) -> Result<File, SessionError> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        options.custom_flags(0x0020_0000);
    }
    options
        .open(path)
        .map_err(|_| file("result file could not be opened directly"))
}

#[cfg(windows)]
fn open_attachment_read(path: &Path) -> Result<File, SessionError> {
    use std::os::windows::fs::OpenOptionsExt as _;
    // Read data and set attributes on the same verified handle, without
    // following a final reparse point or admitting concurrent writers.
    OpenOptions::new()
        .access_mode(0x8000_0100)
        .share_mode(0x0000_0001)
        .custom_flags(0x0020_0000)
        .open(path)
        .map_err(|_| file("attachment could not be opened directly"))
}

#[cfg(not(windows))]
fn open_attachment_read(path: &Path) -> Result<File, SessionError> {
    open_direct_read(path)
}

fn create_private_directory(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        let mut builder = fs::DirBuilder::new();
        builder.mode(0o700);
        builder.create(path)
    }
    #[cfg(not(unix))]
    {
        fs::DirBuilder::new().create(path)
    }
}

fn require_direct_file(path: &Path) -> Result<(), SessionError> {
    let metadata = fs::symlink_metadata(path).map_err(|_| file("owned file does not exist"))?;
    if metadata.file_type().is_symlink() || !metadata.file_type().is_file() {
        return Err(file("owned path is not a direct regular file"));
    }
    Ok(())
}

fn require_direct_directory(path: &Path) -> Result<(), SessionError> {
    let metadata =
        fs::symlink_metadata(path).map_err(|_| file("owned directory does not exist"))?;
    if metadata.file_type().is_symlink() || !metadata.file_type().is_dir() {
        return Err(file("owned path is not a direct directory"));
    }
    Ok(())
}

fn direct_entries(path: &Path) -> Result<Vec<PathBuf>, SessionError> {
    fs::read_dir(path)
        .map_err(|_| file("owned directory could not be read"))?
        .map(|entry| {
            entry
                .map(|entry| entry.path())
                .map_err(|_| file("owned directory entry could not be read"))
        })
        .collect()
}

fn same_file_state(left: &fs::Metadata, right: &fs::Metadata) -> bool {
    if left.len() != right.len() || left.file_type().is_file() != right.file_type().is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        left.dev() == right.dev()
            && left.ino() == right.ino()
            && left.mode() == right.mode()
            && left.uid() == right.uid()
            && left.gid() == right.gid()
            && left.nlink() == right.nlink()
            && left.mtime() == right.mtime()
            && left.mtime_nsec() == right.mtime_nsec()
            && left.ctime() == right.ctime()
            && left.ctime_nsec() == right.ctime_nsec()
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt as _;
        left.creation_time() == right.creation_time()
            && left.last_write_time() == right.last_write_time()
            && left.file_attributes() == right.file_attributes()
    }
    #[cfg(not(any(unix, windows)))]
    {
        left.created().ok() == right.created().ok() && left.modified().ok() == right.modified().ok()
    }
}

fn media_class(name: &str) -> &'static str {
    let extension = Path::new(name)
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "txt" | "md" | "json" | "yaml" | "yml" | "toml" | "csv" | "log" | "xml" | "html"
        | "css" | "js" | "ts" | "rs" | "py" | "sh" => "text",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" => "image",
        "mp3" | "wav" | "ogg" | "m4a" | "flac" => "audio",
        _ => "binary",
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    // TC-CON-ENVIRONMENT-002: equal bytes in a replacement inode do not prove
    // the originally opened file remained at the owned destination.
    #[test]
    fn replacement_during_attachment_verification_is_rejected() {
        let mut random = [0_u8; 8];
        getrandom(&mut random).unwrap();
        let root = std::env::temp_dir().join(format!(
            "spacesuit-session-race-{:x}",
            u64::from_ne_bytes(random)
        ));
        fs::create_dir(&root).unwrap();
        let path = root.join("attachment");
        let retained = root.join("retained");
        fs::write(&path, b"same bytes").unwrap();
        let owner = fs::metadata(&root).unwrap();
        let mut input = open_attachment_read(&path).unwrap();
        let result = verify_attachment_pass(
            &path,
            &mut input,
            &owner,
            10,
            Digest::of(b"same bytes"),
            || {
                fs::rename(&path, &retained).unwrap();
                fs::write(&path, b"same bytes").unwrap();
            },
        );
        assert_eq!(result.unwrap_err().code(), crate::SessionErrorCode::File);
        assert_eq!(fs::read(&path).unwrap(), b"same bytes");
        assert_eq!(fs::read(&retained).unwrap(), b"same bytes");
        drop(input);
        fs::remove_file(path).unwrap();
        fs::remove_file(retained).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
