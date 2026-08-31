use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
};

use getrandom::getrandom;
use serde::Serialize;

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
}

impl OwnedFileStore {
    pub fn open(inbox: impl AsRef<Path>, outbox: impl AsRef<Path>) -> Result<Self, SessionError> {
        let inbox = validate_root(inbox.as_ref())?;
        let outbox = validate_root(outbox.as_ref())?;
        if inbox == outbox || inbox.starts_with(&outbox) || outbox.starts_with(&inbox) {
            return Err(file("owned roots must be separate directories"));
        }
        Ok(Self { inbox, outbox })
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

        let destination = self.attachment_path(attachment_id);
        reject_existing_path(&destination)?;
        let (stage_path, mut stage) = create_stage_file(&self.inbox)?;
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
            fs::hard_link(&stage_path, &destination)
                .map_err(|_| file("attachment destination collided"))?;
            let _ = fs::remove_file(&stage_path);
            let published = fs::symlink_metadata(&destination)
                .map_err(|_| file("attachment publication could not be verified"))?;
            if published.file_type().is_symlink()
                || !published.file_type().is_file()
                || published.len() != expected_length
            {
                let _ = fs::remove_file(&destination);
                return Err(file("attachment publication is not a direct regular file"));
            }
            Ok(destination.clone())
        })();
        if outcome.is_err() {
            let _ = fs::remove_file(&stage_path);
        }
        outcome
    }

    pub fn remove_attachment(&self, attachment_id: &Identifier) -> Result<(), SessionError> {
        let path = self.attachment_path(attachment_id);
        require_direct_file(&path)?;
        fs::remove_file(path).map_err(|_| file("owned attachment could not be removed"))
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
        options.custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC);
    }
    options
        .open(path)
        .map_err(|_| file("result file could not be opened directly"))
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
            && left.mtime() == right.mtime()
            && left.mtime_nsec() == right.mtime_nsec()
            && left.ctime() == right.ctime()
            && left.ctime_nsec() == right.ctime_nsec()
    }
    #[cfg(not(unix))]
    {
        left.modified().ok() == right.modified().ok()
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
