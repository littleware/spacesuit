//! Inactive bytes on the environment disk are untrusted until the closed
//! supervisor checks the digest supplied by its Controller.
use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};
use spacesuit_admission_supervisor::{PackageArchitecture, StagedPackage, invalid, valid_digest};
use std::{
    fs::{self, File, OpenOptions, Permissions},
    io::{self, Read, Seek, Write},
    os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    path::{Component, Path},
};

const ROOT: &str = "/opt/spacesuit";
const ARCHIVE: &str = ".codex-staged.tar.gz";
const MAXIMUM_PACKAGE_BYTES: u64 = 256 * 1024 * 1024;
const PREFIX: &str = "codex-package-runtime-";

fn private_file(path: &Path) -> io::Result<File> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file() || metadata.uid() != 1000 || metadata.nlink() != 1 {
        return Err(invalid());
    }
    let file = File::open(path)?;
    let opened = file.metadata()?;
    if metadata.dev() != opened.dev() || metadata.ino() != opened.ino() {
        return Err(invalid());
    }
    Ok(file)
}

fn valid_target(name: &str) -> bool {
    name == "codex-package-image"
        || name.strip_prefix(PREFIX).is_some_and(|suffix| {
            let Some((digest, boot)) = suffix.split_once('-') else {
                return false;
            };
            digest.len() == 24
                && boot.len() == 24
                && digest
                    .bytes()
                    .chain(boot.bytes())
                    .all(|byte| byte.is_ascii_hexdigit())
        })
}

pub(crate) fn stage_package(expected: &str) -> io::Result<()> {
    if !valid_digest(expected) || rustix::process::getuid().as_raw() != 1000 {
        return Err(invalid());
    }
    let root = Path::new(ROOT);
    let mut nonce = [0; 16];
    getrandom::getrandom(&mut nonce).map_err(|_| invalid())?;
    let nonce = spacesuit_admission_supervisor::digest(&nonce);
    let temporary = root.join(format!(".codex-transfer-{}", &nonce[7..31]));
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    output.set_permissions(Permissions::from_mode(0o600))?;
    let result = (|| {
        verify_archive(io::stdin().lock(), &mut output, expected)?;
        output.sync_all()?;
        fs::rename(&temporary, root.join(ARCHIVE))?;
        File::open(root)?.sync_all()
    })();
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}

pub(super) fn activate(package: &StagedPackage, boot: &str) -> io::Result<()> {
    package.validate()?;
    if !valid_digest(boot) {
        return Err(invalid());
    }
    let root = Path::new(ROOT);
    let previous = fs::read_link(root.join("codex-package"))?;
    let previous = previous
        .to_str()
        .filter(|name| valid_target(name))
        .ok_or_else(invalid)?;
    let mut archive = private_file(&root.join(ARCHIVE))?;
    let length = archive.metadata()?.len();
    if length == 0 || length > MAXIMUM_PACKAGE_BYTES {
        return Err(invalid());
    }
    verify_archive(&mut archive, io::sink(), &package.digest)?;
    archive.rewind()?;

    let name = format!("{PREFIX}{}-{}", &package.digest[7..31], &boot[7..31]);
    let target = root.join(&name);
    // A failed request in this still-closed boot may leave its own extraction.
    if target.exists() {
        let metadata = fs::symlink_metadata(&target)?;
        if previous == name || !metadata.is_dir() || metadata.uid() != 1000 {
            return Err(invalid());
        }
        writable_tree(&target)?;
        fs::remove_dir_all(&target)?;
    }
    fs::create_dir(&target)?;
    let result = (|| {
        let mut directories = vec![target.clone()];
        let mut contents = tar::Archive::new(GzDecoder::new(archive));
        for entry in contents.entries()? {
            let mut entry = entry?;
            let path = entry.path()?.into_owned();
            if path.as_os_str().is_empty()
                || path
                    .components()
                    .any(|part| !matches!(part, Component::Normal(_)))
                || path == Path::new(".spacesuit-runtime.json")
            {
                return Err(invalid());
            }
            let destination = target.join(path);
            let kind = entry.header().entry_type();
            if kind.is_dir() {
                fs::create_dir(&destination)?;
                directories.push(destination);
            } else if kind.is_file() {
                let mut file = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&destination)?;
                let executable = entry.header().mode()? & 0o111 != 0;
                io::copy(&mut entry, &mut file)?;
                file.set_permissions(Permissions::from_mode(if executable {
                    0o555
                } else {
                    0o444
                }))?;
                file.sync_all()?;
            } else {
                return Err(invalid());
            }
        }
        let manifest: serde_json::Value =
            serde_json::from_reader(File::open(target.join("codex-package.json"))?)?;
        let triple = match package.architecture {
            PackageArchitecture::Amd64 => "x86_64-unknown-linux-musl",
            PackageArchitecture::Arm64 => "aarch64-unknown-linux-musl",
        };
        if manifest["layoutVersion"] != 1
            || manifest["version"] != package.release
            || manifest["target"] != triple
            || manifest["variant"] != "codex"
            || manifest["entrypoint"] != "bin/codex"
            || manifest["resourcesDir"] != "codex-resources"
            || manifest["pathDir"] != "codex-path"
        {
            return Err(invalid());
        }
        let mut metadata = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(target.join(".spacesuit-runtime.json"))?;
        serde_json::to_writer(
            &mut metadata,
            &serde_json::json!({
                "kind":"spacesuit-codex-runtime", "contractVersion":1,
                "release":package.release, "architecture":package.architecture,
                "packageDigest":package.digest
            }),
        )?;
        metadata.set_permissions(Permissions::from_mode(0o444))?;
        metadata.sync_all()?;
        for directory in directories.into_iter().rev() {
            fs::set_permissions(&directory, Permissions::from_mode(0o555))?;
            File::open(directory)?.sync_all()?;
        }
        let link = root.join(format!(".codex-open-{}", &boot[7..31]));
        match fs::remove_file(&link) {
            Ok(()) => (),
            Err(error) if error.kind() == io::ErrorKind::NotFound => (),
            Err(error) => return Err(error),
        }
        symlink(&name, &link)?;
        fs::rename(link, root.join("codex-package"))?;
        File::open(root)?.sync_all()?;
        // Keep the version we just replaced. No unselected runtime directories
        // accumulate, and the immutable image package is never removed.
        for entry in fs::read_dir(root)? {
            let entry = entry?;
            let old = entry.file_name();
            let Some(old) = old.to_str() else { continue };
            if !old.starts_with(PREFIX) || !valid_target(old) || old == name || old == previous {
                continue;
            }
            if entry.file_type()?.is_dir() && entry.metadata()?.uid() == 1000 {
                writable_tree(&entry.path())?;
                fs::remove_dir_all(entry.path())?;
            }
        }
        File::open(root)?.sync_all()
    })();
    // A failed verification leaves the selected symlink and previous version
    // untouched. A failed publication remains closed and visibly incomplete.
    result
}

fn writable_tree(path: &Path) -> io::Result<()> {
    fs::set_permissions(path, Permissions::from_mode(0o700))?;
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            writable_tree(&entry.path())?;
        }
    }
    Ok(())
}

fn verify_archive(mut input: impl Read, mut output: impl Write, expected: &str) -> io::Result<()> {
    let mut hash = Sha256::new();
    let mut total = 0;
    let mut buffer = [0; 64 * 1024];
    loop {
        let count = input.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        total += count as u64;
        if total > MAXIMUM_PACKAGE_BYTES {
            return Err(invalid());
        }
        hash.update(&buffer[..count]);
        output.write_all(&buffer[..count])?;
    }
    let digest: String = hash
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if total == 0 || format!("sha256:{digest}") != expected {
        return Err(invalid());
    }
    Ok(())
}
