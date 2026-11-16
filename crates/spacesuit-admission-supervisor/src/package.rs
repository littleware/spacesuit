//! Content-independent installation of a verified upstream Codex distribution.
//! The upstream tree stays intact. Only the outer launch path is Spacesuit-owned.
use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions, Permissions},
    io::{self, Read, Seek},
    os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    path::{Component, Path, PathBuf},
};

const MAX_ARCHIVE: u64 = 256 * 1024 * 1024;
const MAX_EXPANDED: u64 = 2 * 1024 * 1024 * 1024;
const MAX_ENTRIES: usize = 65_536;

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid Codex installation")
}

fn relative(path: &Path) -> io::Result<PathBuf> {
    let mut result = PathBuf::new();
    for part in path.components() {
        match part {
            Component::Normal(value) => result.push(value),
            Component::CurDir => (),
            _ => return Err(invalid()),
        }
    }
    if result.as_os_str().is_empty() {
        return Err(invalid());
    }
    Ok(result)
}

fn link_target(parent: &Path, target: &Path) -> io::Result<PathBuf> {
    let mut result = parent.to_path_buf();
    for part in target.components() {
        match part {
            Component::Normal(value) => result.push(value),
            Component::CurDir => (),
            Component::ParentDir if result.pop() => (),
            _ => return Err(invalid()),
        }
    }
    Ok(result)
}

/// Destination must be absent and private to the caller throughout installation.
/// The caller owns removal after a failure; no partially installed tree is published.
pub fn install(archive: &Path, destination: &Path, digest: &str) -> io::Result<()> {
    install_file(File::open(archive)?, destination, digest)
}

/// Use an already ownership-checked file handle without reopening a mutable path.
pub fn install_file(mut input: File, destination: &Path, digest: &str) -> io::Result<()> {
    if !crate::valid_digest(digest) {
        return Err(invalid());
    }
    let length = input.metadata()?.len();
    if length == 0 || length > MAX_ARCHIVE {
        return Err(invalid());
    }
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let count = input.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    let hex = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    if format!("sha256:{hex}") != digest {
        return Err(invalid());
    }
    input.rewind()?;
    fs::create_dir(destination)?;
    fs::set_permissions(destination, Permissions::from_mode(0o700))?;
    let upstream = destination.join("upstream");
    fs::create_dir(&upstream)?;
    extract(input, &upstream)?;
    let manifest_bytes = fs::read(upstream.join("codex-package.json"))?;
    let manifest: serde_json::Value = serde_json::from_slice(&manifest_bytes)?;
    let entrypoint = relative(Path::new(
        manifest["entrypoint"].as_str().ok_or_else(invalid)?,
    ))?;
    let executable = upstream.join(&entrypoint).canonicalize()?;
    if !executable.starts_with(upstream.canonicalize()?)
        || !executable.is_file()
        || fs::metadata(&executable)?.mode() & 0o111 == 0
    {
        return Err(invalid());
    }
    fs::create_dir(destination.join("bin"))?;
    symlink(
        Path::new("../upstream").join(entrypoint),
        destination.join("bin/codex"),
    )?;
    // This optional upstream declaration augments PATH; it never requires a helper.
    if let Some(path) = manifest["pathDir"].as_str() {
        let path = relative(Path::new(path))?;
        let resolved = upstream.join(&path).canonicalize()?;
        if !resolved.starts_with(upstream.canonicalize()?) || !resolved.is_dir() {
            return Err(invalid());
        }
        symlink(
            Path::new("upstream").join(path),
            destination.join("codex-path"),
        )?;
    }
    // Runtime facts retain only the optional upstream identity. Unknown metadata
    // stays intact in upstream/ and cannot inflate the bounded observation frame.
    let identity = match manifest.get("version").and_then(serde_json::Value::as_str) {
        Some(version) => serde_json::json!({"version": version}),
        None => serde_json::json!({}),
    };
    fs::write(
        destination.join("codex-package.json"),
        serde_json::to_vec(&identity)?,
    )?;
    fs::set_permissions(
        destination.join("codex-package.json"),
        Permissions::from_mode(0o444),
    )?;
    fs::set_permissions(destination.join("bin"), Permissions::from_mode(0o555))?;
    // The caller adds its runtime identity before making the outer root immutable.
    Ok(())
}

fn extract(input: File, root: &Path) -> io::Result<()> {
    let mut archive = tar::Archive::new(GzDecoder::new(input));
    let mut seen = BTreeSet::new();
    let mut directories = BTreeSet::from([root.to_path_buf()]);
    let mut links = Vec::new();
    let mut expanded = 0u64;
    for entry in archive.entries()? {
        let mut entry = entry?;
        let raw = entry.path()?.into_owned();
        if entry.header().mode()? & 0o7000 != 0 {
            return Err(invalid());
        }
        if raw == Path::new(".") && entry.header().entry_type().is_dir() {
            continue;
        }
        let path = relative(&raw)?;
        if !seen.insert(path.clone()) || seen.len() > MAX_ENTRIES {
            return Err(invalid());
        }
        let kind = entry.header().entry_type();
        let mode = entry.header().mode()?;
        if mode & 0o7000 != 0 {
            return Err(invalid());
        }
        expanded = expanded.checked_add(entry.size()).ok_or_else(invalid)?;
        if expanded > MAX_EXPANDED {
            return Err(invalid());
        }
        let destination = root.join(&path);
        let parent = destination.parent().ok_or_else(invalid)?;
        fs::create_dir_all(parent)?;
        for ancestor in parent.ancestors().take_while(|p| p.starts_with(root)) {
            directories.insert(ancestor.to_path_buf());
        }
        if kind.is_dir() {
            fs::create_dir_all(&destination)?;
            directories.insert(destination);
        } else if kind.is_file() {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(destination)?;
            io::copy(&mut entry, &mut file)?;
            file.set_permissions(Permissions::from_mode(0o444 | (mode & 0o111)))?;
            file.sync_all()?;
        } else if kind.is_symlink() || kind.is_hard_link() {
            let target = entry.link_name()?.ok_or_else(invalid)?.into_owned();
            let resolved = if kind.is_symlink() {
                link_target(path.parent().ok_or_else(invalid)?, &target)?
            } else {
                relative(&target)?
            };
            links.push((destination, target, resolved, kind.is_symlink()));
        } else {
            return Err(invalid());
        }
    }
    // No archive entry is ever extracted through a link, regardless of ordering.
    for (destination, target, _, symbolic) in &links {
        if *symbolic {
            symlink(target, destination)?;
        }
    }
    // Resolve hard links independently of archive order, including chains.
    let mut pending: Vec<_> = links
        .iter()
        .filter(|entry| !entry.3)
        .map(|entry| (&entry.0, &entry.2))
        .collect();
    while !pending.is_empty() {
        let before = pending.len();
        let mut next = Vec::new();
        for (destination, target) in pending {
            let source = root.join(target);
            let resolved = match source.canonicalize() {
                Ok(path) => path,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    next.push((destination, target));
                    continue;
                }
                Err(error) => return Err(error),
            };
            if !resolved.starts_with(root.canonicalize()?)
                || !fs::symlink_metadata(&source)?.is_file()
            {
                return Err(invalid());
            }
            fs::hard_link(source, destination)?;
        }
        if next.len() == before {
            return Err(invalid());
        }
        pending = next;
    }
    let canonical_root = root.canonicalize()?;
    for (destination, _, _, _) in &links {
        if !destination.canonicalize()?.starts_with(&canonical_root) {
            return Err(invalid());
        }
    }
    for directory in directories.iter().rev() {
        fs::set_permissions(directory, Permissions::from_mode(0o555))?;
        File::open(directory)?.sync_all()?;
    }
    Ok(())
}

/// Check every installed entry without assuming any upstream file inventory.
pub fn inspect(directory: &Path, owner: u32) -> io::Result<()> {
    let root = directory.canonicalize()?;
    let mut pending = vec![root.clone()];
    let mut files = BTreeMap::<(u64, u64), (u64, u64)>::new();
    let mut count = 0usize;
    while let Some(path) = pending.pop() {
        count += 1;
        if count > MAX_ENTRIES + 16 {
            return Err(invalid());
        }
        let metadata = fs::symlink_metadata(&path)?;
        if metadata.uid() != owner {
            return Err(invalid());
        }
        if metadata.is_symlink() {
            let target = path.canonicalize()?;
            if !target.starts_with(&root) {
                return Err(invalid());
            }
        } else if metadata.is_dir() {
            if metadata.mode() & 0o7777 != 0o555 {
                return Err(invalid());
            }
            for child in fs::read_dir(&path)? {
                pending.push(child?.path());
            }
        } else if metadata.is_file() {
            if metadata.mode() & 0o7666 != 0o444 {
                return Err(invalid());
            }
            let entry = files
                .entry((metadata.dev(), metadata.ino()))
                .or_insert((0, metadata.nlink()));
            entry.0 += 1;
        } else {
            return Err(invalid());
        }
    }
    if files.values().any(|(observed, total)| observed != total) {
        return Err(invalid());
    }
    let executable = root.join("bin/codex").canonicalize()?;
    if !executable.starts_with(&root)
        || !executable.is_file()
        || fs::metadata(executable)?.mode() & 0o111 == 0
    {
        return Err(invalid());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    // TC-CON-CODEX-001: exercise real archive bytes and filesystem effects.
    use super::*;
    use flate2::{Compression, write::GzEncoder};

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let mut nonce = [0; 16];
            getrandom::getrandom(&mut nonce).unwrap();
            let root = std::env::temp_dir().join(format!(
                "spacesuit-package-{}",
                &crate::digest(&nonce)[7..31]
            ));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            fn writable(path: &Path) {
                if fs::symlink_metadata(path).unwrap().is_dir() {
                    fs::set_permissions(path, Permissions::from_mode(0o700)).unwrap();
                    for child in fs::read_dir(path).unwrap() {
                        writable(&child.unwrap().path());
                    }
                }
            }
            writable(&self.0);
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    struct Member<'a> {
        path: &'a str,
        kind: tar::EntryType,
        mode: u32,
        data: &'a [u8],
        link: Option<&'a str>,
    }
    fn file<'a>(path: &'a str, data: &'a [u8], mode: u32) -> Member<'a> {
        Member {
            path,
            kind: tar::EntryType::Regular,
            mode,
            data,
            link: None,
        }
    }
    fn link<'a>(path: &'a str, target: &'a str, kind: tar::EntryType) -> Member<'a> {
        Member {
            path,
            kind,
            mode: 0o777,
            data: &[],
            link: Some(target),
        }
    }
    fn archive(root: &Path, members: &[Member<'_>]) -> (PathBuf, String) {
        let path = root.join("package.tar.gz");
        let mut tar = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
        for member in members {
            let mut header = tar::Header::new_gnu();
            // Raw header paths deliberately permit malicious fixture inputs.
            header.as_mut_bytes()[..member.path.len()].copy_from_slice(member.path.as_bytes());
            header.set_entry_type(member.kind);
            header.set_mode(member.mode);
            header.set_size(member.data.len() as u64);
            if let Some(target) = member.link {
                header.set_link_name(target).unwrap();
            }
            header.set_cksum();
            tar.append(&header, member.data).unwrap();
        }
        let data = tar.into_inner().unwrap().finish().unwrap();
        let digest = crate::digest(&data);
        fs::write(&path, data).unwrap();
        (path, digest)
    }
    const MANIFEST: &[u8] =
        br#"{"entrypoint":"tools/main","layoutVersion":999,"future":{"unrecognized":true}}"#;
    fn finish(path: &Path) {
        fs::set_permissions(path, Permissions::from_mode(0o555)).unwrap();
    }

    #[test]
    fn codex_packages_preserve_arbitrary_content_links_and_executable_bits() {
        for extras in [false, true] {
            let fixture = Fixture::new();
            let mut members = vec![
                file("codex-package.json", MANIFEST, 0o644),
                file("tools/main", b"executable", 0o755),
            ];
            if extras {
                members.extend([
                    file("new directory/resource", b"upstream resource", 0o644),
                    file("new directory/helper", b"upstream helper", 0o711),
                    link(
                        "tools/resource",
                        "../new directory/resource",
                        tar::EntryType::Symlink,
                    ),
                    link("tools/alias-first", "tools/alias", tar::EntryType::Link),
                    link("tools/alias", "tools/main", tar::EntryType::Link),
                ]);
            }
            let (archive, digest) = archive(&fixture.0, &members);
            let target = fixture.0.join("installed");
            install(&archive, &target, &digest).unwrap();
            finish(&target);
            inspect(&target, fs::metadata(&target).unwrap().uid()).unwrap();
            assert_eq!(fs::read(target.join("bin/codex")).unwrap(), b"executable");
            if extras {
                assert_eq!(
                    fs::read(target.join("upstream/tools/resource")).unwrap(),
                    b"upstream resource"
                );
                assert_eq!(
                    fs::metadata(target.join("upstream/new directory/helper"))
                        .unwrap()
                        .mode()
                        & 0o777,
                    0o555
                );
            }
        }
    }

    #[test]
    fn codex_archive_safety_is_independent_of_filenames() {
        for malicious in [
            file("../escaped", b"bad", 0o644),
            file("/escaped", b"bad", 0o644),
            file("tools/main", b"duplicate", 0o755),
            file("privileged", b"bad", 0o4755),
            Member {
                path: "device",
                kind: tar::EntryType::Char,
                mode: 0o644,
                data: &[],
                link: None,
            },
            link("tools/outside", "../../escaped", tar::EntryType::Symlink),
            link("tools/absolute", "/tmp", tar::EntryType::Symlink),
            link("tools/hard", "../escaped", tar::EntryType::Link),
            link("tools/cycle", "cycle", tar::EntryType::Symlink),
        ] {
            let fixture = Fixture::new();
            let members = [
                file("codex-package.json", MANIFEST, 0o644),
                file("tools/main", b"executable", 0o755),
                malicious,
            ];
            let (archive, digest) = archive(&fixture.0, &members);
            assert!(install(&archive, &fixture.0.join("installed"), &digest).is_err());
            assert!(!fixture.0.join("escaped").exists());
        }
    }

    #[test]
    fn codex_installation_rejects_corruption_and_writes_through_links() {
        let fixture = Fixture::new();
        let members = [
            file("codex-package.json", MANIFEST, 0o644),
            file("tools/main", b"executable", 0o755),
            link("alias", "tools", tar::EntryType::Symlink),
            file("alias/injected", b"bad", 0o644),
        ];
        let (archive, digest) = archive(&fixture.0, &members);
        assert!(
            install(
                &archive,
                &fixture.0.join("wrong-digest"),
                &crate::digest(b"different")
            )
            .is_err()
        );
        assert!(!fixture.0.join("wrong-digest").exists());
        assert!(install(&archive, &fixture.0.join("installed"), &digest).is_err());
    }

    #[test]
    fn codex_inspection_rejects_mutable_content_external_links_and_wrong_owner() {
        for mutation in ["writable", "external-symbolic", "external-hard", "owner"] {
            let fixture = Fixture::new();
            let members = [
                file("codex-package.json", MANIFEST, 0o644),
                file("tools/main", b"executable", 0o755),
            ];
            let (archive, digest) = archive(&fixture.0, &members);
            let target = fixture.0.join("installed");
            install(&archive, &target, &digest).unwrap();
            let uid = fs::metadata(&target).unwrap().uid();
            match mutation {
                "writable" => fs::set_permissions(
                    target.join("upstream/tools/main"),
                    Permissions::from_mode(0o755),
                )
                .unwrap(),
                "external-symbolic" => {
                    fs::write(fixture.0.join("external"), b"external").unwrap();
                    symlink("../external", target.join("escape")).unwrap();
                }
                "external-hard" => fs::hard_link(
                    target.join("upstream/tools/main"),
                    fixture.0.join("external"),
                )
                .unwrap(),
                _ => (),
            }
            finish(&target);
            assert!(inspect(&target, if mutation == "owner" { uid + 1 } else { uid }).is_err());
        }
    }
}
