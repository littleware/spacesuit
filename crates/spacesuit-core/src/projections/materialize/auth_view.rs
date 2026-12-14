//! One bounded credential, published by rename on a private provider volume.
use std::{io, path::Path};

pub const DIRECTORY: &str = "/run/spacesuit/live-auth";
pub const SOURCE: &str = "/run/spacesuit-auth-source";
pub const OUTPUT: &str = "/run/spacesuit-auth-output";
pub const SUBDIRECTORY: &str = "published";

#[derive(Clone, Copy)]
pub enum Action {
    Prepare,
    Publish,
    Clear,
}

#[cfg(target_os = "linux")]
pub fn reconcile(root: &Path, source: &Path, action: Action) -> io::Result<()> {
    use crate::projections::source::read_stable;
    use std::{
        fs::{self, File, OpenOptions},
        io::{ErrorKind, Write},
        os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt, fchown},
    };
    const UID: u32 = 1000;
    let invalid = || io::Error::other("live credential publication unavailable");
    let open_directory = |path: &Path| {
        OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(path)
    };
    let parent = open_directory(root)?;
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(root.join(".auth-publish.lock"))?;
    lock.try_lock().map_err(|_| invalid())?;
    let view = root.join(SUBDIRECTORY);
    let created = match fs::DirBuilder::new().mode(0o700).create(&view) {
        Ok(()) => true,
        Err(e) if e.kind() == ErrorKind::AlreadyExists => false,
        Err(e) => return Err(e),
    };
    let directory = open_directory(&view)?;
    let set_owner = |file: &File| -> io::Result<()> {
        if file.metadata()?.uid() != UID {
            fchown(file, Some(UID), Some(UID))?;
        }
        Ok(())
    };
    if created || directory.metadata()?.uid() == 0 {
        set_owner(&directory)?;
        parent.sync_all()?;
    }
    if directory.metadata()?.uid() != UID
        || directory.metadata()?.permissions().mode() & 0o777 != 0o700
    {
        return Err(invalid());
    }
    let final_path = view.join("auth.json");
    match action {
        Action::Prepare => Ok(()),
        Action::Clear => match fs::remove_file(final_path) {
            Ok(()) => directory.sync_all(),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        },
        Action::Publish => {
            let bytes = read_stable(source).map_err(|_| invalid())?;
            if read_stable(&final_path)
                .is_ok_and(|old| old.expose(|left| bytes.expose(|right| left == right)))
            {
                return Ok(());
            }
            // Both paths are on the same volume. Only the final directory is
            // mounted in the project. A crash leaves a private reusable stage.
            let stage = root.join(".auth-publish.next");
            match fs::remove_file(&stage) {
                Ok(()) => (),
                Err(e) if e.kind() == ErrorKind::NotFound => (),
                Err(e) => return Err(e),
            }
            let mut next = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .custom_flags(libc::O_NOFOLLOW)
                .open(&stage)?;
            next.set_permissions(fs::Permissions::from_mode(0o600))?;
            bytes.expose(|data| next.write_all(data))?;
            set_owner(&next)?;
            next.sync_all()?;
            fs::rename(stage, final_path)?;
            directory.sync_all()?;
            parent.sync_all()
        }
    }
}

#[cfg(not(target_os = "linux"))]
pub fn reconcile(_: &Path, _: &Path, _: Action) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "live credential publication requires the Linux provider helper",
    ))
}
