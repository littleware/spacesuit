//! Explicit one-way publication into a selected live source. The provider mounts
//! only that source directory; this code never receives a claim or host root.
use crate::projections::{ProjectionEntryType, ProjectionError, ProjectionMount};
use std::{
    fs,
    io::{self, Read},
};
use zeroize::Zeroizing;

const MAX_FILES: usize = 10_000;
const MAX_BYTES: usize = 256 * 1024 * 1024;

fn invalid() -> ProjectionError {
    ProjectionError::source(
        "selected live source is unsafe, changed, incomplete or exceeds its bounds",
    )
}

/// Capture with the existing stable direct-file reader. No host bytes are read
/// until an explicit seed or refresh has selected an exact cluster directory.
pub fn capture(mount: &ProjectionMount) -> Result<Zeroizing<Vec<u8>>, ProjectionError> {
    let mut builder = tar::Builder::new(super::SensitiveArchive::with_capacity(0));
    let source = if mount.follows_auth_symlink() {
        super::super::source::checked_auth_path(mount.source_path(), true).map_err(|_| invalid())?
    } else {
        mount.source_path().to_path_buf()
    };
    let mut pending = vec![(source, "data".to_owned())];
    let mut files = 0usize;
    let mut bytes = 0usize;
    while let Some((path, relative)) = pending.pop() {
        files += 1;
        if files > MAX_FILES {
            return Err(invalid());
        }
        let metadata =
            crate::projections::source::inspect_selected_path(&path).map_err(|_| invalid())?;
        if relative == "data"
            && mount.entry_type()
                != Some(if metadata.is_file() {
                    ProjectionEntryType::File
                } else {
                    ProjectionEntryType::Directory
                })
        {
            return Err(invalid());
        }
        let mut header = tar::Header::new_gnu();
        header.set_uid(1000);
        header.set_gid(1000);
        header.set_mtime(0);
        #[cfg(unix)]
        let permissions = {
            use std::os::unix::fs::PermissionsExt;
            metadata.permissions().mode() & 0o777
        };
        #[cfg(not(unix))]
        let permissions = if metadata.is_dir() { 0o700 } else { 0o600 };
        header.set_mode(permissions);
        if metadata.is_dir() {
            header.set_entry_type(tar::EntryType::Directory);
            header.set_size(0);
            builder
                .append_data(&mut header, &relative, io::empty())
                .map_err(|_| invalid())?;
            let mut children = fs::read_dir(&path)
                .map_err(|_| invalid())?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|_| invalid())?;
            if files + pending.len() + children.len() > MAX_FILES {
                return Err(invalid());
            }
            children.sort_by_key(std::fs::DirEntry::file_name);
            for child in children.into_iter().rev() {
                let name = child.file_name().into_string().map_err(|_| invalid())?;
                if name.contains(['\\', '/', '\0']) || name.chars().any(char::is_control) {
                    return Err(invalid());
                }
                pending.push((child.path(), format!("{relative}/{name}")));
            }
        } else if metadata.is_file() {
            let content = crate::projections::source::read_stable_allow_empty(&path)
                .map_err(|_| invalid())?;
            content.expose(|content| {
                bytes = bytes.checked_add(content.len()).ok_or_else(invalid)?;
                if bytes > MAX_BYTES {
                    return Err(invalid());
                }
                header.set_entry_type(tar::EntryType::Regular);
                header.set_size(content.len() as u64);
                builder
                    .append_data(&mut header, &relative, content)
                    .map_err(|_| invalid())
            })?;
        } else {
            return Err(invalid());
        }
    }
    let archive = builder.into_inner().map_err(|_| invalid())?.into_inner();
    if archive.len() > MAX_BYTES {
        return Err(invalid());
    }
    Ok(archive)
}

/// Executed in the finite non-root helper, which has no API token or listener.
/// File refresh keeps the existing inode. Seed refuses partial earlier state.
pub fn run(
    action: &str,
    kind: ProjectionEntryType,
    digest: Option<&str>,
    input: impl Read,
) -> Result<&'static str, ProjectionError> {
    #[cfg(target_os = "linux")]
    {
        linux::run(action, kind, digest, input).map_err(|_| invalid())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (action, kind, digest, input);
        Err(invalid())
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use crate::configuration::Digest;
    use libc::{O_DIRECTORY, O_NOFOLLOW};
    use std::path::{Component, Path};
    const MAX_FILE_BYTES: usize = 16 * 1024 * 1024;
    use std::{
        collections::BTreeSet,
        fs::{File, OpenOptions},
        io::Write,
        os::{
            fd::AsRawFd,
            unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
        },
        path::PathBuf,
    };

    fn unsafe_source() -> io::Error {
        io::Error::other("selected source is not a direct owned object")
    }
    fn child(parent: &File, name: &str) -> PathBuf {
        PathBuf::from(format!("/proc/self/fd/{}/{}", parent.as_raw_fd(), name))
    }
    fn directory(path: &Path) -> io::Result<File> {
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(O_NOFOLLOW | O_DIRECTORY)
            .open(path)?;
        if !file.metadata()?.is_dir() {
            return Err(unsafe_source());
        }
        Ok(file)
    }
    fn regular(file: File) -> io::Result<File> {
        let meta = file.metadata()?;
        if !meta.is_file() || meta.uid() != 1000 {
            return Err(unsafe_source());
        }
        Ok(file)
    }

    #[test]
    fn source_directories_require_native_directory_and_nofollow_flags() {
        // TC-CON-BACKEND-KUBERNETES-001: exercise actual Linux opens on each
        // native architecture, including ARM64's different flag values.
        let root =
            std::env::temp_dir().join(format!("spacesuit-source-flags-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("direct")).unwrap();
        fs::write(root.join("file"), b"source").unwrap();
        std::os::unix::fs::symlink(root.join("direct"), root.join("link")).unwrap();
        assert!(directory(&root.join("direct")).is_ok());
        assert!(directory(&root.join("file")).is_err());
        assert!(directory(&root.join("link")).is_err());
        let opened = directory(&root).unwrap();
        assert!(parent(&opened, Path::new("link/child")).is_err());
        drop(opened);
        fs::remove_dir_all(root).unwrap();
    }
    #[derive(Clone, Copy, Eq, PartialEq)]
    enum SourceState {
        Unseeded,
        SignedOut,
        Ready(u64),
    }

    fn state(root: &File, kind: ProjectionEntryType, view: bool) -> io::Result<SourceState> {
        let marker = match OpenOptions::new()
            .read(true)
            .custom_flags(O_NOFOLLOW | libc::O_NONBLOCK)
            .open(child(root, ".ready"))
        {
            Ok(file) => regular(file)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(SourceState::Unseeded);
            }
            Err(error) => return Err(error),
        };
        let mut value = String::new();
        marker.take(64).read_to_string(&mut value)?;
        let inode = value
            .strip_suffix('\n')
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|v| *v != 0)
            .ok_or_else(unsafe_source)?;
        let file = match OpenOptions::new()
            .read(true)
            .custom_flags(O_NOFOLLOW | libc::O_NONBLOCK)
            .open(child(root, "data"))
        {
            Ok(file) => file,
            Err(error) if view && error.kind() == io::ErrorKind::NotFound => {
                return Ok(SourceState::SignedOut);
            }
            Err(error) => return Err(error),
        };
        let meta = file.metadata()?;
        if meta.uid() != 1000
            || meta.is_file() != (kind == ProjectionEntryType::File)
            || meta.is_dir() != (kind == ProjectionEntryType::Directory)
            || (!view && inode != meta.ino())
        {
            return Err(unsafe_source());
        }
        Ok(SourceState::Ready(meta.ino()))
    }
    fn parent(root: &File, path: &Path) -> io::Result<(File, String)> {
        let parts = path
            .components()
            .map(|part| match part {
                Component::Normal(name) => {
                    name.to_str().map(str::to_owned).ok_or_else(unsafe_source)
                }
                _ => Err(unsafe_source()),
            })
            .collect::<io::Result<Vec<_>>>()?;
        if parts.first().map(String::as_str) != Some("data") || parts.len() > 256 {
            return Err(unsafe_source());
        }
        let mut current = root.try_clone()?;
        for name in &parts[..parts.len() - 1] {
            current = directory(&child(&current, name))?;
        }
        Ok((current, parts.last().ok_or_else(unsafe_source)?.clone()))
    }

    pub(super) fn run(
        action: &str,
        kind: ProjectionEntryType,
        digest: Option<&str>,
        input: impl Read,
    ) -> io::Result<&'static str> {
        let root = directory(Path::new("/source"))?;
        let lock = regular(
            OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .mode(0o600)
                .custom_flags(O_NOFOLLOW | libc::O_NONBLOCK)
                .open(child(&root, ".lock"))?,
        )?;
        lock.try_lock().map_err(|_| unsafe_source())?;
        use crate::projections::materialize::auth_view::{self, Action};
        let view = action.starts_with("view-");
        let action = action.strip_prefix("view-").unwrap_or(action);
        if view && kind != ProjectionEntryType::File {
            return Err(unsafe_source());
        }
        let publish =
            |action| auth_view::reconcile(Path::new("/source"), Path::new("/source/data"), action);
        let prior = state(&root, kind, view)?;
        if action == "inspect" {
            if view {
                publish(match prior {
                    SourceState::Unseeded => Action::Prepare,
                    SourceState::SignedOut => Action::Clear,
                    SourceState::Ready(_) => Action::Publish,
                })?;
                if prior == SourceState::SignedOut {
                    return Ok("signed-out");
                }
            }
            return Ok(if prior != SourceState::Unseeded {
                "present"
            } else {
                "absent"
            });
        }
        if !matches!(action, "seed" | "refresh")
            || (action == "seed" && prior != SourceState::Unseeded)
        {
            return Err(unsafe_source());
        }
        // A previous seed with no completion marker is deliberately not replayed.
        if action == "seed" && fs::symlink_metadata(child(&root, "data")).is_ok() {
            return Err(unsafe_source());
        }
        let mut bytes = Zeroizing::new(Vec::new());
        input.take((MAX_BYTES + 1) as u64).read_to_end(&mut bytes)?;
        if bytes.len() > MAX_BYTES || Some(Digest::of_bytes(&bytes).as_str()) != digest {
            return Err(unsafe_source());
        }
        let mut archive = tar::Archive::new(bytes.as_slice());
        let mut names = BTreeSet::new();
        let mut directory_modes = Vec::new();
        for entry in archive.entries()? {
            let mut entry = entry?;
            let path = entry.path()?.into_owned();
            if path.as_os_str().len() > 4096
                || !names.insert(path.clone())
                || names.len() > MAX_FILES
            {
                return Err(unsafe_source());
            }
            let entry_kind = entry.header().entry_type();
            let is_file = entry_kind.is_file();
            if (!is_file && !entry_kind.is_dir())
                || entry.size() > MAX_FILE_BYTES as u64
                || (path == Path::new("data") && is_file != (kind == ProjectionEntryType::File))
                || (kind == ProjectionEntryType::File && path != Path::new("data"))
            {
                return Err(unsafe_source());
            }
            let (parent, name) = parent(&root, &path)?;
            let path = child(&parent, &name);
            let mode = entry.header().mode()? & 0o777;
            if is_file {
                // Pin the owned inode before changing its owner-write bit. A
                // read-only host mode must still permit an explicit refresh.
                let file = match OpenOptions::new()
                    .read(true)
                    .custom_flags(O_NOFOLLOW | libc::O_NONBLOCK)
                    .open(&path)
                {
                    Ok(file) => regular(file)?,
                    Err(error) if error.kind() == io::ErrorKind::NotFound => regular(
                        OpenOptions::new()
                            .read(true)
                            .write(true)
                            .create_new(true)
                            .mode(0o600)
                            .custom_flags(O_NOFOLLOW | libc::O_NONBLOCK)
                            .open(&path)?,
                    )?,
                    Err(error) => return Err(error),
                };
                let previous_mode = file.metadata()?.permissions().mode() & 0o777;
                file.set_permissions(fs::Permissions::from_mode(previous_mode | 0o200))?;
                let expected = entry.size();
                let result = (|| {
                    let mut output = OpenOptions::new()
                        .write(true)
                        .open(format!("/proc/self/fd/{}", file.as_raw_fd()))?;
                    let written = io::copy(&mut entry, &mut output)?;
                    if written != expected {
                        return Err(unsafe_source());
                    }
                    output.set_len(written)
                })();
                file.set_permissions(fs::Permissions::from_mode(if result.is_ok() {
                    mode
                } else {
                    previous_mode
                }))?;
                result?;
                file.sync_all()?;
            } else {
                match fs::create_dir(&path) {
                    Ok(()) => (),
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => (),
                    Err(error) => return Err(error),
                }
                let dir = directory(&path)?;
                if dir.metadata()?.uid() != 1000 {
                    return Err(unsafe_source());
                }
                dir.set_permissions(fs::Permissions::from_mode(mode | 0o700))?;
                dir.sync_all()?;
                directory_modes.push((dir, mode));
            }
            parent.sync_all()?;
        }
        if !names.contains(Path::new("data")) {
            return Err(unsafe_source());
        }
        for (directory, mode) in directory_modes.into_iter().rev() {
            directory.set_permissions(fs::Permissions::from_mode(mode))?;
            directory.sync_all()?;
        }
        let data = OpenOptions::new()
            .read(true)
            .custom_flags(O_NOFOLLOW | libc::O_NONBLOCK)
            .open(child(&root, "data"))?;
        let inode = data.metadata()?.ino();
        if matches!(prior, SourceState::Ready(previous) if previous != inode) {
            return Err(unsafe_source());
        }
        let mut marker = regular(
            OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .mode(0o600)
                .custom_flags(O_NOFOLLOW | libc::O_NONBLOCK)
                .open(child(&root, ".ready"))?,
        )?;
        let value = format!("{inode}\n");
        marker.write_all(value.as_bytes())?;
        marker.set_len(value.len() as u64)?;
        marker.sync_all()?;
        root.sync_all()?;
        if view {
            publish(Action::Publish)?;
        }
        Ok("complete")
    }
}
