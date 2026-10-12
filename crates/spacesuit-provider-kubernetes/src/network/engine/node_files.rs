//! The existing node installer also removes its exact files during uninstall.
use super::{invalid, read_bounded};
use serde_json::Value;
use spacesuit_core::{configuration::Digest, host_control::Id};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
};

const MAX_PROFILE_BYTES: usize = 1024 * 1024;

fn expected_profile() -> io::Result<Digest> {
    std::env::var("SPACESUIT_PROFILE_DIGEST")
        .ok()
        .and_then(|value| Digest::try_from(value).ok())
        .ok_or_else(|| invalid("profile digest is missing"))
}

fn verify(bytes: &[u8], expected: &Digest) -> io::Result<()> {
    let value: Value = serde_json::from_slice(bytes).map_err(|_| invalid("profile is invalid"))?;
    if &Digest::of_json(&value).map_err(|_| invalid("profile cannot be canonicalized"))? != expected
    {
        return Err(invalid("profile differs from its expected digest"));
    }
    Ok(())
}

pub fn install_profile() -> io::Result<()> {
    let bytes = read_bounded("/profile-input/codex.json", MAX_PROFILE_BYTES)?;
    verify(&bytes, &expected_profile()?)?;
    let directory = Path::new("/node-profile/spacesuit");
    fs::create_dir_all(directory)?;
    let temporary = directory.join(".codex.json.new");
    let mut file = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .mode(0o644)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(&temporary)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    fs::rename(temporary, directory.join("codex.json"))?;
    File::open(directory)?.sync_all()
}

/// Native removal runs this only after every environment/system writer has
/// stopped and claim-owned volumes have been reclaimed. No recursive deletion.
pub fn remove_node_files() -> io::Result<()> {
    let expected = expected_profile()?;
    let runtime_id = std::env::var("SPACESUIT_RUNTIME_ID")
        .ok()
        .and_then(|value| Id::new(value).ok())
        .ok_or_else(|| invalid("installation identity is missing"))?;
    remove_empty_storage(Path::new("/installation-storage"), &runtime_id)?;
    remove_profile(Path::new("/node-profile"), &expected)
}

fn remove_empty_storage(root: &Path, runtime_id: &Id) -> io::Result<()> {
    let directory = root.join(crate::installation::storage_directory_name(runtime_id));
    match fs::remove_dir(directory) {
        Ok(()) => File::open(root)?.sync_all(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn remove_profile(root: &Path, expected: &Digest) -> io::Result<()> {
    let directory = root.join("spacesuit");
    match fs::symlink_metadata(&directory) {
        Ok(metadata) if metadata.is_dir() => (),
        Ok(_) => return Err(invalid("profile directory is not a directory")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    }
    let mut selected = Vec::new();
    for name in ["codex.json", ".codex.json.new"] {
        let path = directory.join(name);
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.is_file() => (),
            Ok(_) => return Err(invalid("profile is not a regular file")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        }
        let mut bytes = Vec::new();
        OpenOptions::new()
            .read(true)
            .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
            .open(&path)?
            .take(MAX_PROFILE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() > MAX_PROFILE_BYTES {
            return Err(invalid("profile exceeds its size bound"));
        }
        verify(&bytes, expected)?;
        selected.push(path);
    }
    for path in selected {
        fs::remove_file(path)?;
    }
    File::open(&directory)?.sync_all()?;
    match fs::remove_dir(directory) {
        Ok(()) => File::open(root)?.sync_all(),
        // Leave any unrelated file and its containing directory alone.
        Err(error) if error.kind() == io::ErrorKind::DirectoryNotEmpty => Ok(()),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uninstall_removes_only_matching_profile_and_empty_installation_storage() {
        // TC-ACC-BACKEND-KUBERNETES-002 / K27: exact cleanup, interruption
        // recovery and foreign data preservation on the real Linux filesystem.
        let mut nonce = [0; 8];
        getrandom::getrandom(&mut nonce).unwrap();
        let root = std::env::temp_dir().join(format!(
            "spacesuit-node-cleanup-{:x}",
            u64::from_ne_bytes(nonce)
        ));
        let profile = root.join("spacesuit");
        fs::create_dir_all(&profile).unwrap();
        let expected = Digest::of_text("{}");
        fs::write(profile.join("codex.json"), b"{}").unwrap();
        fs::write(profile.join(".codex.json.new"), b"{}").unwrap();
        fs::write(profile.join("foreign"), b"retained").unwrap();
        remove_profile(&root, &expected).unwrap();
        remove_profile(&root, &expected).unwrap();
        assert!(!profile.join("codex.json").exists());
        assert!(!profile.join(".codex.json.new").exists());
        assert_eq!(fs::read(profile.join("foreign")).unwrap(), b"retained");
        fs::write(profile.join("codex.json"), b"{\"changed\":true}").unwrap();
        assert!(remove_profile(&root, &expected).is_err());
        assert_eq!(
            fs::read(profile.join("codex.json")).unwrap(),
            b"{\"changed\":true}"
        );
        fs::remove_file(profile.join("codex.json")).unwrap();
        std::os::unix::fs::symlink(profile.join("foreign"), profile.join("codex.json")).unwrap();
        assert!(remove_profile(&root, &expected).is_err());
        assert_eq!(fs::read(profile.join("foreign")).unwrap(), b"retained");
        let runtime_id = Id::new("installation").unwrap();
        let storage = root.join(crate::installation::storage_directory_name(&runtime_id));
        fs::create_dir(&storage).unwrap();
        fs::write(storage.join("unreclaimed"), b"data").unwrap();
        assert!(remove_empty_storage(&root, &runtime_id).is_err());
        assert_eq!(fs::read(storage.join("unreclaimed")).unwrap(), b"data");
        fs::remove_file(storage.join("unreclaimed")).unwrap();
        remove_empty_storage(&root, &runtime_id).unwrap();
        remove_empty_storage(&root, &runtime_id).unwrap();
        assert!(!storage.exists());
        fs::remove_dir_all(root).unwrap();
    }
}
