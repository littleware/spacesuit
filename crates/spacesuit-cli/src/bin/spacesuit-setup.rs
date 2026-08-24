#![cfg_attr(not(windows), allow(dead_code))]

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("PLATFORM_DISTRIBUTION_INVALID: Windows setup requires native Windows");
    std::process::ExitCode::from(2)
}

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    match windows::run() {
        Ok(message) => {
            println!("{message}");
            std::process::ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("PLATFORM_DISTRIBUTION_INVALID: {error}");
            std::process::ExitCode::from(2)
        }
    }
}

#[cfg(windows)]
mod windows {
    use std::{
        collections::BTreeMap,
        fmt,
        fs::{self, File, OpenOptions},
        io::{Read as _, Write as _},
        path::{Path, PathBuf},
    };

    use clap::{Parser, Subcommand};
    use serde::{Deserialize, Serialize};
    use sha2::{Digest as _, Sha256};

    const MANIFEST_SCHEMA: &str = "spacesuit.windows-installation/v1";
    const MANIFEST_NAME: &str = "install-manifest.json";
    const OWNED_FILES: [(&str, &str); 2] = [
        ("payload/spacesuit.exe", "bin/spacesuit.exe"),
        ("payload/spacesuit.ps1", "completions/spacesuit.ps1"),
    ];

    #[derive(Parser)]
    #[command(
        name = "spacesuit-setup",
        about = "Install or remove Spacesuit for one user"
    )]
    struct Cli {
        #[command(subcommand)]
        action: Action,
    }

    #[derive(Subcommand)]
    enum Action {
        /// Install or update the package beside this setup executable.
        Install {
            /// Absolute user-owned destination; defaults below LocalAppData.
            #[arg(long)]
            root: Option<PathBuf>,
        },
        /// Remove only files proven owned by the installed manifest.
        Uninstall {
            /// Exact installation root; defaults below LocalAppData.
            #[arg(long)]
            root: Option<PathBuf>,
        },
    }

    #[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct InstallationManifest {
        schema: String,
        product_version: String,
        canonical_root: PathBuf,
        files: Vec<OwnedFile>,
    }

    #[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct OwnedFile {
        path: String,
        sha256: String,
    }

    struct PreparedFile {
        target: PathBuf,
        stage: PathBuf,
        backup: PathBuf,
        record: OwnedFile,
    }

    #[derive(Debug)]
    pub(super) struct SetupError(&'static str);

    impl fmt::Display for SetupError {
        fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str(self.0)
        }
    }

    pub fn run() -> Result<&'static str, SetupError> {
        let package_root = std::env::current_exe()
            .map_err(|_| SetupError("setup executable identity is unavailable"))?
            .parent()
            .ok_or(SetupError("setup executable location is invalid"))?
            .to_owned();
        match Cli::parse().action {
            Action::Install { root } => {
                install(&package_root, &resolve_root(root)?)?;
                Ok("Spacesuit installation is verified")
            }
            Action::Uninstall { root } => {
                uninstall(&resolve_root(root)?)?;
                Ok("Spacesuit owned application files were removed")
            }
        }
    }

    fn resolve_root(root: Option<PathBuf>) -> Result<PathBuf, SetupError> {
        let root = match root {
            Some(root) => root,
            None => dirs::data_local_dir()
                .ok_or(SetupError("LocalAppData is unavailable"))?
                .join("Programs")
                .join("Spacesuit"),
        };
        if !root.is_absolute() {
            return Err(SetupError("installation root must be absolute"));
        }
        Ok(root)
    }

    fn install(package_root: &Path, root: &Path) -> Result<(), SetupError> {
        inspect_package(package_root)?;
        ensure_directory(root)?;
        let canonical_root = fs::canonicalize(root)
            .map_err(|_| SetupError("installation root cannot be resolved"))?;
        let prior = read_manifest(root)?;
        if let Some(prior) = &prior {
            validate_manifest(prior, &canonical_root)?;
            verify_owned_files(root, prior)?;
        } else {
            for (_, relative) in OWNED_FILES {
                if root.join(relative).exists() {
                    return Err(SetupError("an installation target is not proven owned"));
                }
            }
        }

        let mut prepared = Vec::new();
        for (_, target_relative) in OWNED_FILES {
            let target = root.join(target_relative);
            let parent = target
                .parent()
                .ok_or(SetupError("installation target is invalid"))?;
            ensure_directory(parent)?;
            let stage = sibling(&target, "spacesuit-new")?;
            let backup = sibling(&target, "spacesuit-previous")?;
            reject_existing(&stage)?;
            reject_existing(&backup)?;
            prepared.push(PreparedFile {
                target,
                stage,
                backup,
                record: OwnedFile {
                    path: target_relative.to_owned(),
                    sha256: String::new(),
                },
            });
        }
        for (index, (source_relative, _)) in OWNED_FILES.into_iter().enumerate() {
            let stage = prepared[index].stage.clone();
            if let Err(error) = copy_new(&package_root.join(source_relative), &stage) {
                remove_stages(&prepared);
                return Err(error);
            }
            match sha256(&stage) {
                Ok(digest) => prepared[index].record.sha256 = digest,
                Err(error) => {
                    remove_stages(&prepared);
                    return Err(error);
                }
            }
        }

        let mut activated = 0;
        for file in &prepared {
            if file.target.exists() && fs::rename(&file.target, &file.backup).is_err() {
                rollback_files(&prepared, activated);
                return Err(SetupError("installed file could not be staged for update"));
            }
            if fs::rename(&file.stage, &file.target).is_err() {
                if file.backup.exists() {
                    let _ = fs::rename(&file.backup, &file.target);
                }
                rollback_files(&prepared, activated);
                return Err(SetupError("installed file could not be activated"));
            }
            activated += 1;
        }
        let next = InstallationManifest {
            schema: MANIFEST_SCHEMA.to_owned(),
            product_version: env!("CARGO_PKG_VERSION").to_owned(),
            canonical_root,
            files: prepared.iter().map(|file| file.record.clone()).collect(),
        };
        if let Err(error) = write_manifest(root, &next) {
            rollback_files(&prepared, activated);
            return Err(error);
        }
        for file in &prepared {
            if file.backup.exists() {
                fs::remove_file(&file.backup)
                    .map_err(|_| SetupError("obsolete owned file could not be removed"))?;
            }
        }
        Ok(())
    }

    fn uninstall(root: &Path) -> Result<(), SetupError> {
        let canonical_root = fs::canonicalize(root)
            .map_err(|_| SetupError("installation root cannot be resolved"))?;
        let manifest =
            read_manifest(root)?.ok_or(SetupError("installation manifest is unavailable"))?;
        validate_manifest(&manifest, &canonical_root)?;
        verify_owned_files(root, &manifest)?;
        for file in &manifest.files {
            fs::remove_file(root.join(&file.path))
                .map_err(|_| SetupError("owned application file could not be removed"))?;
        }
        fs::remove_file(root.join(MANIFEST_NAME))
            .map_err(|_| SetupError("installation manifest could not be removed"))?;
        for directory in [root.join("completions"), root.join("bin"), root.to_owned()] {
            let _ = fs::remove_dir(directory);
        }
        Ok(())
    }

    fn inspect_package(package_root: &Path) -> Result<(), SetupError> {
        for (source, _) in OWNED_FILES {
            inspect_regular_file(&package_root.join(source), "package payload is unavailable")?;
        }
        Ok(())
    }

    fn read_manifest(root: &Path) -> Result<Option<InstallationManifest>, SetupError> {
        let path = root.join(MANIFEST_NAME);
        if !path.exists() {
            return Ok(None);
        }
        inspect_regular_file(&path, "installation manifest is not a regular file")?;
        let bytes =
            fs::read(path).map_err(|_| SetupError("installation manifest could not be read"))?;
        serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|_| SetupError("installation manifest is invalid"))
    }

    fn validate_manifest(
        manifest: &InstallationManifest,
        canonical_root: &Path,
    ) -> Result<(), SetupError> {
        let expected = OWNED_FILES
            .into_iter()
            .map(|(_, target)| target)
            .collect::<Vec<_>>();
        let actual = manifest
            .files
            .iter()
            .map(|file| file.path.as_str())
            .collect::<Vec<_>>();
        if manifest.schema != MANIFEST_SCHEMA
            || manifest.canonical_root != canonical_root
            || actual != expected
            || manifest
                .files
                .iter()
                .any(|file| !valid_digest(&file.sha256))
        {
            return Err(SetupError("installation ownership manifest does not match"));
        }
        Ok(())
    }

    fn verify_owned_files(root: &Path, manifest: &InstallationManifest) -> Result<(), SetupError> {
        let expected = manifest
            .files
            .iter()
            .map(|file| (file.path.as_str(), file.sha256.as_str()))
            .collect::<BTreeMap<_, _>>();
        for (_, relative) in OWNED_FILES {
            let path = root.join(relative);
            inspect_regular_file(&path, "an installed file is unavailable or unsafe")?;
            if sha256(&path)? != expected[relative] {
                return Err(SetupError("an installed file is modified or unowned"));
            }
        }
        Ok(())
    }

    fn write_manifest(root: &Path, manifest: &InstallationManifest) -> Result<(), SetupError> {
        let bytes = serde_json::to_vec_pretty(manifest)
            .map_err(|_| SetupError("installation manifest could not be serialized"))?;
        let target = root.join(MANIFEST_NAME);
        let stage = root.join("install-manifest.json.new");
        let backup = root.join("install-manifest.json.previous");
        reject_existing(&stage)?;
        reject_existing(&backup)?;
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&stage)
            .map_err(|_| SetupError("installation manifest could not be staged"))?;
        if file
            .write_all(&bytes)
            .and_then(|()| file.sync_all())
            .is_err()
        {
            drop(file);
            let _ = fs::remove_file(&stage);
            return Err(SetupError("installation manifest could not be staged"));
        }
        drop(file);
        if target.exists() && fs::rename(&target, &backup).is_err() {
            let _ = fs::remove_file(&stage);
            return Err(SetupError(
                "prior installation manifest could not be replaced",
            ));
        }
        if fs::rename(&stage, &target).is_err() {
            if backup.exists() {
                let _ = fs::rename(&backup, &target);
            }
            let _ = fs::remove_file(&stage);
            return Err(SetupError("installation manifest could not be activated"));
        }
        if backup.exists() && fs::remove_file(&backup).is_err() {
            let _ = fs::remove_file(&target);
            let _ = fs::rename(&backup, &target);
            return Err(SetupError(
                "prior installation manifest could not be removed",
            ));
        }
        Ok(())
    }

    fn rollback_files(files: &[PreparedFile], activated: usize) {
        for file in files.iter().take(activated).rev() {
            if file.backup.exists() {
                let _ = fs::remove_file(&file.target);
                let _ = fs::rename(&file.backup, &file.target);
            } else {
                let _ = fs::remove_file(&file.target);
            }
        }
        remove_stages(files);
    }

    fn remove_stages(files: &[PreparedFile]) {
        for file in files {
            if file.stage.exists() {
                let _ = fs::remove_file(&file.stage);
            }
        }
    }

    fn ensure_directory(path: &Path) -> Result<(), SetupError> {
        if path.exists() {
            let metadata = fs::symlink_metadata(path)
                .map_err(|_| SetupError("installation directory cannot be inspected"))?;
            if !metadata.is_dir() || is_reparse(&metadata) {
                return Err(SetupError("installation directory is not a safe directory"));
            }
            return Ok(());
        }
        fs::create_dir_all(path)
            .map_err(|_| SetupError("installation directory could not be created"))?;
        let metadata = fs::symlink_metadata(path)
            .map_err(|_| SetupError("installation directory cannot be inspected"))?;
        if metadata.is_dir() && !is_reparse(&metadata) {
            Ok(())
        } else {
            Err(SetupError("installation directory is not a safe directory"))
        }
    }

    fn inspect_regular_file(path: &Path, message: &'static str) -> Result<(), SetupError> {
        let metadata = fs::symlink_metadata(path).map_err(|_| SetupError(message))?;
        if metadata.is_file() && !is_reparse(&metadata) {
            Ok(())
        } else {
            Err(SetupError(message))
        }
    }

    fn is_reparse(metadata: &fs::Metadata) -> bool {
        use std::os::windows::fs::MetadataExt as _;

        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }

    fn copy_new(source: &Path, target: &Path) -> Result<(), SetupError> {
        let mut input =
            File::open(source).map_err(|_| SetupError("package payload could not be opened"))?;
        let mut output = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(target)
            .map_err(|_| SetupError("package payload could not be staged"))?;
        std::io::copy(&mut input, &mut output)
            .and_then(|_| output.sync_all())
            .map_err(|_| SetupError("package payload could not be staged"))
    }

    fn sha256(path: &Path) -> Result<String, SetupError> {
        let mut file =
            File::open(path).map_err(|_| SetupError("owned file could not be verified"))?;
        let mut hasher = Sha256::new();
        let mut buffer = [0_u8; 64 * 1024];
        loop {
            let count = file
                .read(&mut buffer)
                .map_err(|_| SetupError("owned file could not be verified"))?;
            if count == 0 {
                break;
            }
            hasher.update(&buffer[..count]);
        }
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let digest = hasher.finalize();
        let mut encoded = String::with_capacity(64);
        for byte in digest {
            encoded.push(char::from(HEX[usize::from(byte >> 4)]));
            encoded.push(char::from(HEX[usize::from(byte & 0x0f)]));
        }
        Ok(encoded)
    }

    fn valid_digest(value: &str) -> bool {
        value.len() == 64
            && value
                .chars()
                .all(|character| character.is_ascii_digit() || ('a'..='f').contains(&character))
    }

    fn sibling(path: &Path, suffix: &str) -> Result<PathBuf, SetupError> {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or(SetupError("installation target name is invalid"))?;
        Ok(path.with_file_name(format!("{name}.{suffix}")))
    }

    fn reject_existing(path: &Path) -> Result<(), SetupError> {
        if path.exists() {
            Err(SetupError("a setup staging path already exists"))
        } else {
            Ok(())
        }
    }

    #[cfg(test)]
    mod tests {
        use std::{fs, path::PathBuf};

        use super::{install, uninstall};

        struct TestDirectory(PathBuf);

        impl TestDirectory {
            fn new(label: &str) -> Self {
                let serial = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos();
                let path = std::env::temp_dir().join(format!(
                    "spacesuit-setup-{label}-{}-{}",
                    std::process::id(),
                    serial
                ));
                fs::create_dir(&path).unwrap();
                Self(fs::canonicalize(path).unwrap())
            }
        }

        impl Drop for TestDirectory {
            fn drop(&mut self) {
                fs::remove_dir_all(&self.0).unwrap();
            }
        }

        fn package(directory: &TestDirectory, binary: &[u8], completion: &[u8]) -> PathBuf {
            let root = directory.0.join("package");
            fs::create_dir(&root).unwrap();
            fs::create_dir(root.join("payload")).unwrap();
            fs::write(root.join("payload/spacesuit.exe"), binary).unwrap();
            fs::write(root.join("payload/spacesuit.ps1"), completion).unwrap();
            root
        }

        #[test]
        fn install_update_and_uninstall_preserve_foreign_files() {
            let directory = TestDirectory::new("lifecycle");
            let package = package(&directory, b"binary-one", b"completion-one");
            let root = directory.0.join("installed");
            install(&package, &root).unwrap();
            fs::write(root.join("foreign.txt"), b"preserve").unwrap();
            fs::write(package.join("payload/spacesuit.exe"), b"binary-two").unwrap();
            install(&package, &root).unwrap();
            assert_eq!(
                fs::read(root.join("bin/spacesuit.exe")).unwrap(),
                b"binary-two"
            );
            uninstall(&root).unwrap();
            assert_eq!(fs::read(root.join("foreign.txt")).unwrap(), b"preserve");
            assert!(!root.join("bin/spacesuit.exe").exists());
            assert!(!root.join("completions/spacesuit.ps1").exists());
            assert!(!root.join("install-manifest.json").exists());
        }

        #[test]
        fn modified_owned_file_blocks_update_and_uninstall() {
            let directory = TestDirectory::new("modified");
            let package = package(&directory, b"binary", b"completion");
            let root = directory.0.join("installed");
            install(&package, &root).unwrap();
            fs::write(root.join("bin/spacesuit.exe"), b"foreign-change").unwrap();
            assert!(install(&package, &root).is_err());
            assert!(uninstall(&root).is_err());
            assert_eq!(
                fs::read(root.join("bin/spacesuit.exe")).unwrap(),
                b"foreign-change"
            );
            assert!(root.join("completions/spacesuit.ps1").exists());
            assert!(root.join("install-manifest.json").exists());
        }

        #[test]
        fn failed_update_rolls_back_every_owned_file() {
            let directory = TestDirectory::new("rollback");
            let package = package(&directory, b"binary-one", b"completion-one");
            let root = directory.0.join("installed");
            install(&package, &root).unwrap();
            let prior_manifest = fs::read(root.join("install-manifest.json")).unwrap();
            fs::write(package.join("payload/spacesuit.exe"), b"binary-two").unwrap();
            fs::write(package.join("payload/spacesuit.ps1"), b"completion-two").unwrap();
            fs::write(root.join("install-manifest.json.new"), b"foreign").unwrap();

            assert!(install(&package, &root).is_err());
            assert_eq!(
                fs::read(root.join("bin/spacesuit.exe")).unwrap(),
                b"binary-one"
            );
            assert_eq!(
                fs::read(root.join("completions/spacesuit.ps1")).unwrap(),
                b"completion-one"
            );
            assert_eq!(
                fs::read(root.join("install-manifest.json")).unwrap(),
                prior_manifest
            );
            assert_eq!(
                fs::read(root.join("install-manifest.json.new")).unwrap(),
                b"foreign"
            );
        }
    }
}
