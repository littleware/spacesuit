#![cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]

#[cfg(not(any(windows, target_os = "macos")))]
fn main() -> std::process::ExitCode {
    eprintln!("PLATFORM_DISTRIBUTION_INVALID: setup requires native macOS or Windows");
    std::process::ExitCode::from(2)
}

#[cfg(any(windows, target_os = "macos"))]
fn main() -> std::process::ExitCode {
    match setup::run() {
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

#[cfg(any(windows, target_os = "macos"))]
mod setup {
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

    #[cfg(windows)]
    const MANIFEST_SCHEMA: &str = "spacesuit.windows-installation/v1";
    #[cfg(windows)]
    const INSTALL_SUCCESS: &str =
        "Spacesuit installation is verified; open a new terminal to run spacesuit";
    #[cfg(target_os = "macos")]
    const MANIFEST_SCHEMA: &str = "spacesuit.macos-installation/v1";
    #[cfg(target_os = "macos")]
    const INSTALL_SUCCESS: &str = "Spacesuit installation is verified";
    const MANIFEST_NAME: &str = "install-manifest.json";
    const TRANSACTION_SCHEMA: &str = "spacesuit.setup-transaction/v1";
    const TRANSACTION_NAME: &str = "install-transaction.json";
    const TRANSACTION_STAGE_NAME: &str = "install-transaction.json.new";
    const REMOVING_SUFFIX: &str = "spacesuit-removing";
    #[cfg(target_os = "macos")]
    const PACKAGE_BINDING_SCHEMA: &str = "spacesuit.macos-package-payload/v1";
    #[derive(Clone, Copy)]
    struct OwnedFileSpec {
        source: &'static str,
        target: &'static str,
        unix_mode: Option<u32>,
    }

    #[cfg(windows)]
    const OWNED_FILES: [OwnedFileSpec; 3] = [
        OwnedFileSpec {
            source: "payload/spacesuit.exe",
            target: "bin/spacesuit.exe",
            unix_mode: None,
        },
        OwnedFileSpec {
            source: "payload/spacesuit.ps1",
            target: "completions/spacesuit.ps1",
            unix_mode: None,
        },
        OwnedFileSpec {
            source: "payload/collaboration.bundle.json",
            target: "share/collaboration.bundle.json",
            unix_mode: None,
        },
    ];
    #[cfg(target_os = "macos")]
    const OWNED_FILES: [OwnedFileSpec; 4] = [
        OwnedFileSpec {
            source: "payload/spacesuit",
            target: "bin/spacesuit",
            unix_mode: Some(0o755),
        },
        OwnedFileSpec {
            source: "payload/spacesuit.bash",
            target: "completions/spacesuit.bash",
            unix_mode: Some(0o644),
        },
        OwnedFileSpec {
            source: "payload/_spacesuit",
            target: "completions/_spacesuit",
            unix_mode: Some(0o644),
        },
        OwnedFileSpec {
            source: "payload/collaboration.bundle.json",
            target: "share/collaboration.bundle.json",
            unix_mode: Some(0o644),
        },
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
        /// Register or verify the payload installed by Homebrew.
        #[cfg(target_os = "macos")]
        #[command(hide = true)]
        Homebrew {
            #[arg(long)]
            verify: bool,
        },
        /// Install or update the package beside this setup executable.
        Install {
            /// Absolute user-owned destination; defaults below the native per-user data root.
            #[arg(long)]
            root: Option<PathBuf>,
        },
        /// Remove only files proven owned by the installed manifest.
        Uninstall {
            /// Exact installation root; defaults below the native per-user data root.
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
        #[serde(default, skip_serializing_if = "Option::is_none")]
        user_path_entry: Option<String>,
    }

    #[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct OwnedFile {
        path: String,
        sha256: String,
    }

    #[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
    #[serde(rename_all = "kebab-case")]
    enum SetupOperation {
        Install,
        Uninstall,
    }

    #[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct SetupTransaction {
        schema: String,
        operation: SetupOperation,
        canonical_root: PathBuf,
        prior: Option<InstallationManifest>,
        next: Option<InstallationManifest>,
    }

    #[cfg(target_os = "macos")]
    #[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct PackageBinding {
        schema: String,
        files: Vec<OwnedFile>,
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
            #[cfg(target_os = "macos")]
            Action::Homebrew { verify } => {
                let location = fs::canonicalize(&package_root)
                    .map_err(|_| SetupError("Homebrew setup location is unavailable"))?;
                let root = location
                    .parent()
                    .filter(|_| location.file_name().is_some_and(|name| name == "libexec"))
                    .ok_or(SetupError("Homebrew setup must be installed in libexec"))?;
                homebrew_manifest(root, verify)?;
                Ok("Homebrew collaboration payload is verified")
            }
            Action::Install { root } => {
                install(&package_root, &resolve_root(root)?)?;
                Ok(INSTALL_SUCCESS)
            }
            Action::Uninstall { root } => {
                uninstall(&resolve_root(root)?)?;
                Ok("Spacesuit owned application files were removed")
            }
        }
    }

    #[cfg(any(target_os = "macos", test))]
    fn homebrew_manifest(root: &Path, verify: bool) -> Result<(), SetupError> {
        use spacesuit_collaboration_protocol::payload::{Bundle, MAX_BUNDLE_BYTES};

        let canonical_root =
            fs::canonicalize(root).map_err(|_| SetupError("Homebrew prefix is unavailable"))?;
        for directory in ["bin", "share"] {
            let metadata = fs::symlink_metadata(root.join(directory))
                .map_err(|_| SetupError("Homebrew payload directory is unavailable"))?;
            if !metadata.is_dir() || is_unsafe_link(&metadata) {
                return Err(SetupError("Homebrew payload directory is unsafe"));
            }
        }
        let bundle_path = root.join("share/collaboration.bundle.json");
        inspect_regular_file(
            &bundle_path,
            "Homebrew collaboration payload is unavailable",
        )?;
        let mut bytes = Vec::new();
        File::open(&bundle_path)
            .and_then(|file| {
                file.take(MAX_BUNDLE_BYTES as u64 + 1)
                    .read_to_end(&mut bytes)
            })
            .map_err(|_| SetupError("Homebrew collaboration payload could not be read"))?;
        if bytes.len() > MAX_BUNDLE_BYTES {
            return Err(SetupError(
                "Homebrew collaboration payload exceeds its size limit",
            ));
        }
        let bundle: Bundle = serde_json::from_slice(&bytes)
            .map_err(|_| SetupError("Homebrew collaboration payload is invalid"))?;
        bundle.validate().map_err(|_| {
            SetupError("Homebrew collaboration payload does not match this release")
        })?;
        let expected = InstallationManifest {
            schema: "spacesuit.macos-installation/v1".to_owned(),
            product_version: env!("CARGO_PKG_VERSION").to_owned(),
            canonical_root,
            files: vec![
                OwnedFile {
                    path: "bin/spacesuit".to_owned(),
                    sha256: sha256_regular(
                        &root.join("bin/spacesuit"),
                        "Homebrew CLI is unavailable or unsafe",
                    )?,
                },
                OwnedFile {
                    path: "share/collaboration.bundle.json".to_owned(),
                    sha256: spacesuit_collaboration_protocol::digest(&bytes),
                },
            ],
            user_path_entry: None,
        };
        let prior = read_manifest(root)?;
        if verify {
            if prior.as_ref() != Some(&expected) {
                return Err(SetupError(
                    "Homebrew installation binding differs from its payload",
                ));
            }
            return Ok(());
        }
        if prior.as_ref().is_some_and(|manifest| {
            manifest.schema != expected.schema
                || manifest.product_version != expected.product_version
                || manifest.user_path_entry.is_some()
                || !manifest
                    .files
                    .iter()
                    .map(|file| &file.path)
                    .eq(expected.files.iter().map(|file| &file.path))
        }) {
            return Err(SetupError(
                "Refusing to replace a different installation's manifest",
            ));
        }
        write_manifest(root, &expected)
    }

    fn resolve_root(root: Option<PathBuf>) -> Result<PathBuf, SetupError> {
        let root = match root {
            Some(root) => root,
            None => default_root()?,
        };
        if !root.is_absolute() {
            return Err(SetupError("installation root must be absolute"));
        }
        Ok(root)
    }

    #[cfg(windows)]
    fn default_root() -> Result<PathBuf, SetupError> {
        dirs::data_local_dir()
            .ok_or(SetupError("LocalAppData is unavailable"))
            .map(|root| root.join("Programs").join("Spacesuit"))
    }

    #[cfg(target_os = "macos")]
    fn default_root() -> Result<PathBuf, SetupError> {
        dirs::data_local_dir()
            .ok_or(SetupError("the macOS user data directory is unavailable"))
            .map(|root| root.join("Spacesuit"))
    }

    trait UserPath {
        fn contains(&mut self, entry: &str) -> Result<bool, SetupError>;
        fn add(&mut self, entry: &str) -> Result<(), SetupError>;
        fn remove(&mut self, entry: &str) -> Result<(), SetupError>;
    }

    struct SystemUserPath;

    #[cfg(windows)]
    impl UserPath for SystemUserPath {
        fn contains(&mut self, entry: &str) -> Result<bool, SetupError> {
            Ok(read_user_path_value()?.is_some_and(|(value, _)| user_path_contains(&value, entry)))
        }

        fn add(&mut self, entry: &str) -> Result<(), SetupError> {
            use winreg::enums::REG_EXPAND_SZ;

            let current = read_user_path_value()?;
            let current_value = current.as_ref().map_or("", |(value, _)| value.as_str());
            let next = add_user_path_entry(current_value, entry)?;
            if next == current_value {
                return Ok(());
            }
            let value_type = current.map_or(REG_EXPAND_SZ, |(_, value_type)| value_type);
            write_user_path_value(&next, value_type)
        }

        fn remove(&mut self, entry: &str) -> Result<(), SetupError> {
            let Some((current, value_type)) = read_user_path_value()? else {
                return Ok(());
            };
            let next = remove_user_path_entry_value(&current, entry);
            if next == current {
                return Ok(());
            }
            write_user_path_value(&next, value_type)
        }
    }

    #[cfg(target_os = "macos")]
    impl UserPath for SystemUserPath {
        fn contains(&mut self, _entry: &str) -> Result<bool, SetupError> {
            Ok(false)
        }

        fn add(&mut self, _entry: &str) -> Result<(), SetupError> {
            Ok(())
        }

        fn remove(&mut self, _entry: &str) -> Result<(), SetupError> {
            Ok(())
        }
    }

    #[cfg(windows)]
    fn expected_user_path_entry(canonical_root: &Path) -> Result<Option<String>, SetupError> {
        let value = canonical_root
            .join("bin")
            .to_str()
            .ok_or(SetupError("installation bin path is not valid Unicode"))?
            .to_owned();
        let value = if let Some(path) = value.strip_prefix(r"\\?\UNC\") {
            format!(r"\\{path}")
        } else if let Some(path) = value.strip_prefix(r"\\?\") {
            path.to_owned()
        } else {
            value
        };
        validate_user_path_entry(&value)?;
        Ok(Some(value))
    }

    #[cfg(target_os = "macos")]
    fn expected_user_path_entry(_canonical_root: &Path) -> Result<Option<String>, SetupError> {
        Ok(None)
    }

    fn valid_manifest_user_path_entry(
        manifest: &InstallationManifest,
        canonical_root: &Path,
    ) -> Result<Option<String>, SetupError> {
        if manifest.user_path_entry.is_some() {
            expected_user_path_entry(canonical_root)
        } else {
            Ok(None)
        }
    }

    fn plan_user_path_entry(
        canonical_root: &Path,
        prior: Option<&InstallationManifest>,
        user_path: &mut impl UserPath,
    ) -> Result<Option<String>, SetupError> {
        let Some(entry) = expected_user_path_entry(canonical_root)? else {
            return Ok(None);
        };
        if prior
            .and_then(|manifest| manifest.user_path_entry.as_ref())
            .is_some()
            || !user_path.contains(&entry)?
        {
            Ok(Some(entry))
        } else {
            Ok(None)
        }
    }

    fn install_user_path_entry(
        manifest: &InstallationManifest,
        user_path: &mut impl UserPath,
    ) -> Result<(), SetupError> {
        if let Some(entry) = &manifest.user_path_entry
            && !user_path.contains(entry)?
        {
            user_path.add(entry)?;
        }
        Ok(())
    }

    fn remove_user_path_entry(
        manifest: &InstallationManifest,
        user_path: &mut impl UserPath,
    ) -> Result<(), SetupError> {
        if let Some(entry) = &manifest.user_path_entry {
            user_path.remove(entry)?;
        }
        Ok(())
    }

    #[cfg(windows)]
    fn read_user_path_value() -> Result<Option<(String, winreg::enums::RegType)>, SetupError> {
        use std::io::ErrorKind;
        use winreg::{
            RegKey,
            enums::{HKEY_CURRENT_USER, KEY_READ, REG_EXPAND_SZ, REG_SZ},
        };

        let current_user = RegKey::predef(HKEY_CURRENT_USER);
        let key = match current_user.open_subkey_with_flags("Environment", KEY_READ) {
            Ok(key) => key,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(SetupError("current-user PATH could not be inspected")),
        };
        let raw = match key.get_raw_value("Path") {
            Ok(raw) => raw,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(SetupError("current-user PATH could not be inspected")),
        };
        if raw.vtype != REG_SZ && raw.vtype != REG_EXPAND_SZ {
            return Err(SetupError("current-user PATH registry type is invalid"));
        }
        let value = decode_registry_string(&raw.bytes)?;
        Ok(Some((value, raw.vtype)))
    }

    #[cfg(windows)]
    fn write_user_path_value(
        value: &str,
        value_type: winreg::enums::RegType,
    ) -> Result<(), SetupError> {
        use winreg::{RegKey, RegValue, enums::HKEY_CURRENT_USER};

        let current_user = RegKey::predef(HKEY_CURRENT_USER);
        let (key, _) = current_user
            .create_subkey("Environment")
            .map_err(|_| SetupError("current-user PATH registry key could not be opened"))?;
        key.set_raw_value(
            "Path",
            &RegValue {
                bytes: encode_registry_string(value),
                vtype: value_type,
            },
        )
        .map_err(|_| SetupError("current-user PATH could not be updated"))
    }

    #[cfg(windows)]
    fn decode_registry_string(bytes: &[u8]) -> Result<String, SetupError> {
        let (pairs, remainder) = bytes.as_chunks::<2>();
        if !remainder.is_empty() {
            return Err(SetupError("current-user PATH registry value is invalid"));
        }
        let mut units = pairs
            .iter()
            .copied()
            .map(u16::from_le_bytes)
            .collect::<Vec<_>>();
        while units.last() == Some(&0) {
            units.pop();
        }
        if units.contains(&0) {
            return Err(SetupError("current-user PATH registry value is invalid"));
        }
        String::from_utf16(&units)
            .map_err(|_| SetupError("current-user PATH registry value is invalid"))
    }

    #[cfg(windows)]
    fn encode_registry_string(value: &str) -> Vec<u8> {
        value
            .encode_utf16()
            .chain(std::iter::once(0))
            .flat_map(u16::to_le_bytes)
            .collect()
    }

    #[cfg(windows)]
    fn validate_user_path_entry(entry: &str) -> Result<(), SetupError> {
        if entry.is_empty() || entry.contains([';', '\0']) {
            return Err(SetupError("installation bin path is invalid for PATH"));
        }
        Ok(())
    }

    #[cfg(windows)]
    fn user_path_contains(value: &str, entry: &str) -> bool {
        let expected = normalized_user_path_entry(entry);
        value
            .split(';')
            .any(|candidate| normalized_user_path_entry(candidate) == expected)
    }

    #[cfg(windows)]
    fn add_user_path_entry(value: &str, entry: &str) -> Result<String, SetupError> {
        validate_user_path_entry(entry)?;
        if user_path_contains(value, entry) {
            return Ok(value.to_owned());
        }
        let next = if value.is_empty() {
            entry.to_owned()
        } else {
            format!("{value};{entry}")
        };
        if next.encode_utf16().count() >= 32_767 {
            return Err(SetupError("current-user PATH is too long to update safely"));
        }
        Ok(next)
    }

    #[cfg(windows)]
    fn remove_user_path_entry_value(value: &str, entry: &str) -> String {
        let expected = normalized_user_path_entry(entry);
        let mut entries = value.split(';').collect::<Vec<_>>();
        if let Some(index) = entries
            .iter()
            .rposition(|candidate| normalized_user_path_entry(candidate) == expected)
        {
            entries.remove(index);
        }
        entries.join(";")
    }

    #[cfg(windows)]
    fn normalized_user_path_entry(value: &str) -> String {
        let value = value.trim();
        let value = value
            .strip_prefix('"')
            .and_then(|value| value.strip_suffix('"'))
            .unwrap_or(value);
        let value = value.replace('/', r"\");
        let value = if let Some(path) = value.strip_prefix(r"\\?\UNC\") {
            format!(r"\\{path}")
        } else if let Some(path) = value.strip_prefix(r"\\?\") {
            path.to_owned()
        } else {
            value
        };
        value.trim_end_matches('\\').to_lowercase()
    }

    fn install(package_root: &Path, root: &Path) -> Result<(), SetupError> {
        install_with_user_path(package_root, root, &mut SystemUserPath)
    }

    fn install_with_user_path(
        package_root: &Path,
        root: &Path,
        user_path: &mut impl UserPath,
    ) -> Result<(), SetupError> {
        ensure_directory(root)?;
        let canonical_root = fs::canonicalize(root)
            .map_err(|_| SetupError("installation root cannot be resolved"))?;
        recover_transaction(root, &canonical_root, user_path)?;
        let package_files = inspect_package(package_root)?;
        let prior = read_manifest(root)?;
        if let Some(prior) = &prior {
            validate_manifest(prior, &canonical_root)?;
            verify_owned_files(root, prior)?;
            for file in OWNED_FILES.iter().skip(prior.files.len()) {
                if path_present(&root.join(file.target))? {
                    return Err(SetupError("an installation target is not proven owned"));
                }
            }
        } else {
            for file in OWNED_FILES {
                if path_present(&root.join(file.target))? {
                    return Err(SetupError("an installation target is not proven owned"));
                }
            }
        }

        let next = InstallationManifest {
            schema: MANIFEST_SCHEMA.to_owned(),
            product_version: env!("CARGO_PKG_VERSION").to_owned(),
            canonical_root: canonical_root.clone(),
            files: package_files,
            user_path_entry: plan_user_path_entry(&canonical_root, prior.as_ref(), user_path)?,
        };
        preflight_install_transients(root)?;
        write_transaction(
            root,
            &SetupTransaction {
                schema: TRANSACTION_SCHEMA.to_owned(),
                operation: SetupOperation::Install,
                canonical_root: canonical_root.clone(),
                prior: prior.clone(),
                next: Some(next.clone()),
            },
        )?;

        let mut prepared = Vec::new();
        for (index, file) in OWNED_FILES.into_iter().enumerate() {
            let target = root.join(file.target);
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
                record: next.files[index].clone(),
            });
        }
        for (index, file) in OWNED_FILES.into_iter().enumerate() {
            let stage = prepared[index].stage.clone();
            if let Err(error) = copy_new(&package_root.join(file.source), &stage, file.unix_mode) {
                remove_stages(&prepared);
                return Err(error);
            }
            if sha256(&stage)? != prepared[index].record.sha256 {
                remove_stages(&prepared);
                return Err(SetupError(
                    "staged package payload changed during installation",
                ));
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
        if let Err(error) = write_manifest(root, &next) {
            rollback_files(&prepared, activated);
            return Err(error);
        }
        recover_transaction(root, &canonical_root, user_path)?;
        Ok(())
    }

    fn uninstall(root: &Path) -> Result<(), SetupError> {
        uninstall_with_user_path(root, &mut SystemUserPath)
    }

    fn uninstall_with_user_path(
        root: &Path,
        user_path: &mut impl UserPath,
    ) -> Result<(), SetupError> {
        let canonical_root = fs::canonicalize(root)
            .map_err(|_| SetupError("installation root cannot be resolved"))?;
        let recovering = path_present(&root.join(TRANSACTION_NAME))?;
        recover_transaction(root, &canonical_root, user_path)?;
        let Some(manifest) = read_manifest(root)? else {
            if recovering {
                for directory in [
                    root.join("completions"),
                    root.join("bin"),
                    root.join("share"),
                    root.to_owned(),
                ] {
                    let _ = fs::remove_dir(directory);
                }
                return Ok(());
            }
            return Err(SetupError("installation manifest is unavailable"));
        };
        validate_manifest(&manifest, &canonical_root)?;
        verify_owned_files(root, &manifest)?;
        write_transaction(
            root,
            &SetupTransaction {
                schema: TRANSACTION_SCHEMA.to_owned(),
                operation: SetupOperation::Uninstall,
                canonical_root: canonical_root.clone(),
                prior: Some(manifest),
                next: None,
            },
        )?;
        recover_transaction(root, &canonical_root, user_path)?;
        for directory in [
            root.join("completions"),
            root.join("bin"),
            root.join("share"),
            root.to_owned(),
        ] {
            let _ = fs::remove_dir(directory);
        }
        Ok(())
    }

    fn inspect_package(package_root: &Path) -> Result<Vec<OwnedFile>, SetupError> {
        let mut records = Vec::with_capacity(OWNED_FILES.len());
        for file in OWNED_FILES {
            let path = package_root.join(file.source);
            inspect_regular_file(&path, "package payload is unavailable")?;
            records.push(OwnedFile {
                path: file.target.to_owned(),
                sha256: sha256(&path)?,
            });
        }
        verify_package_binding(&records)?;
        Ok(records)
    }

    #[cfg(windows)]
    fn verify_package_binding(_records: &[OwnedFile]) -> Result<(), SetupError> {
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn verify_package_binding(records: &[OwnedFile]) -> Result<(), SetupError> {
        let Some(encoded) = option_env!("SPACESUIT_MACOS_PACKAGE_BINDING") else {
            if cfg!(test) {
                return Ok(());
            }
            return Err(SetupError(
                "the signed setup payload binding is unavailable",
            ));
        };
        let binding: PackageBinding = serde_json::from_str(encoded)
            .map_err(|_| SetupError("the signed setup payload binding is invalid"))?;
        if binding.schema != PACKAGE_BINDING_SCHEMA || binding.files != records {
            return Err(SetupError(
                "the package payload does not match signed setup",
            ));
        }
        Ok(())
    }

    fn recover_transaction(
        root: &Path,
        canonical_root: &Path,
        user_path: &mut impl UserPath,
    ) -> Result<(), SetupError> {
        let transaction_path = root.join(TRANSACTION_NAME);
        let transaction_stage = root.join(TRANSACTION_STAGE_NAME);
        let transaction_present = path_present(&transaction_path)?;
        if path_present(&transaction_stage)? {
            return Err(SetupError(if transaction_present {
                "setup transaction staging conflicts with recovery"
            } else {
                "uncommitted setup transaction staging is not proven owned"
            }));
        }
        if !transaction_present {
            return Ok(());
        }

        let transaction: SetupTransaction = read_json_file(
            &transaction_path,
            "setup transaction is unavailable or invalid",
        )?;
        validate_transaction(&transaction, canonical_root)?;
        match transaction.operation {
            SetupOperation::Install => recover_install(root, &transaction, user_path)?,
            SetupOperation::Uninstall => complete_uninstall(root, &transaction, user_path)?,
        }
        Ok(())
    }

    fn validate_transaction(
        transaction: &SetupTransaction,
        canonical_root: &Path,
    ) -> Result<(), SetupError> {
        if transaction.schema != TRANSACTION_SCHEMA || transaction.canonical_root != canonical_root
        {
            return Err(SetupError("setup transaction identity does not match"));
        }
        match transaction.operation {
            SetupOperation::Install => {
                let next = transaction
                    .next
                    .as_ref()
                    .ok_or(SetupError("install transaction has no next manifest"))?;
                validate_manifest(next, canonical_root)?;
                if let Some(prior) = &transaction.prior {
                    validate_manifest(prior, canonical_root)?;
                }
            }
            SetupOperation::Uninstall => {
                let prior = transaction
                    .prior
                    .as_ref()
                    .ok_or(SetupError("uninstall transaction has no prior manifest"))?;
                validate_manifest(prior, canonical_root)?;
                if transaction.next.is_some() {
                    return Err(SetupError(
                        "uninstall transaction unexpectedly has a next manifest",
                    ));
                }
            }
        }
        Ok(())
    }

    fn write_transaction(root: &Path, transaction: &SetupTransaction) -> Result<(), SetupError> {
        let target = root.join(TRANSACTION_NAME);
        let stage = root.join(TRANSACTION_STAGE_NAME);
        reject_existing(&target)?;
        reject_existing(&stage)?;
        let bytes = serde_json::to_vec_pretty(transaction)
            .map_err(|_| SetupError("setup transaction could not be serialized"))?;
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&stage)
            .map_err(|_| SetupError("setup transaction could not be staged"))?;
        if file
            .write_all(&bytes)
            .and_then(|()| file.sync_all())
            .is_err()
        {
            drop(file);
            let _ = fs::remove_file(&stage);
            return Err(SetupError("setup transaction could not be staged"));
        }
        drop(file);
        if fs::rename(&stage, &target).is_err() {
            let _ = fs::remove_file(&stage);
            return Err(SetupError("setup transaction could not be activated"));
        }
        Ok(())
    }

    fn recover_install(
        root: &Path,
        transaction: &SetupTransaction,
        user_path: &mut impl UserPath,
    ) -> Result<(), SetupError> {
        let next = transaction
            .next
            .as_ref()
            .ok_or(SetupError("install transaction has no next manifest"))?;
        let current = read_manifest(root)?;
        if current.as_ref() == Some(next) {
            verify_owned_files(root, next)?;
            cleanup_committed_install(root, transaction)?;
            install_user_path_entry(next, user_path)?;
        } else {
            rollback_interrupted_install(root, transaction, current.as_ref())?;
        }
        remove_transaction(root)
    }

    fn cleanup_committed_install(
        root: &Path,
        transaction: &SetupTransaction,
    ) -> Result<(), SetupError> {
        let prior = transaction.prior.as_ref();
        let next = transaction
            .next
            .as_ref()
            .ok_or(SetupError("install transaction has no next manifest"))?;
        for (index, file) in OWNED_FILES.into_iter().enumerate() {
            let target = root.join(file.target);
            let stage = sibling(&target, "spacesuit-new")?;
            let backup = sibling(&target, "spacesuit-previous")?;
            let Some(next_file) = next.files.get(index) else {
                reject_existing(&stage)?;
                reject_existing(&backup)?;
                continue;
            };
            if path_present(&stage)? {
                verify_staged_payload(&stage, &next_file.sha256, file.unix_mode)?;
                remove_owned_regular_file(&stage, "install staging is unsafe")?;
            }
            if path_present(&backup)? {
                let prior = prior
                    .and_then(|p| p.files.get(index))
                    .ok_or(SetupError("unexpected install backup is present"))?;
                verify_file_digest(&backup, &prior.sha256)?;
                fs::remove_file(&backup)
                    .map_err(|_| SetupError("obsolete owned file could not be removed"))?;
            }
            verify_file_digest(&target, &next_file.sha256)?;
        }
        cleanup_manifest_transients(root, transaction)
    }

    fn rollback_interrupted_install(
        root: &Path,
        transaction: &SetupTransaction,
        current_manifest: Option<&InstallationManifest>,
    ) -> Result<(), SetupError> {
        let prior = transaction.prior.as_ref();
        let next = transaction
            .next
            .as_ref()
            .ok_or(SetupError("install transaction has no next manifest"))?;
        for (index, file) in OWNED_FILES.into_iter().enumerate() {
            let target = root.join(file.target);
            let stage = sibling(&target, "spacesuit-new")?;
            let backup = sibling(&target, "spacesuit-previous")?;
            let Some(next_file) = next.files.get(index) else {
                reject_existing(&stage)?;
                reject_existing(&backup)?;
                continue;
            };
            let prior_file = prior.and_then(|p| p.files.get(index));
            if path_present(&stage)? {
                verify_staged_payload(&stage, &next_file.sha256, file.unix_mode)?;
                remove_owned_regular_file(&stage, "install staging is unsafe")?;
            }
            if path_present(&backup)? {
                let prior = prior_file.ok_or(SetupError("unexpected install backup is present"))?;
                verify_file_digest(&backup, &prior.sha256)?;
                if path_present(&target)? {
                    let digest = sha256_regular(&target, "interrupted install target is unsafe")?;
                    if digest == prior.sha256 {
                        fs::remove_file(&backup).map_err(|_| {
                            SetupError("duplicate install backup could not be removed")
                        })?;
                        continue;
                    }
                    if digest != next_file.sha256 {
                        return Err(SetupError("interrupted install target is not recoverable"));
                    }
                    fs::remove_file(&target).map_err(|_| {
                        SetupError("interrupted install target could not be removed")
                    })?;
                }
                fs::rename(&backup, &target)
                    .map_err(|_| SetupError("prior installed file could not be restored"))?;
            } else if path_present(&target)? {
                let digest = sha256_regular(&target, "interrupted install target is unsafe")?;
                match prior_file {
                    Some(prior) if digest == prior.sha256 => {}
                    None if digest == next_file.sha256 => {
                        fs::remove_file(&target).map_err(|_| {
                            SetupError("interrupted first-install file could not be removed")
                        })?;
                    }
                    _ => return Err(SetupError("interrupted install target is not recoverable")),
                }
            } else if prior_file.is_some() {
                return Err(SetupError(
                    "prior installed file is unavailable for recovery",
                ));
            }
        }
        restore_prior_manifest(root, transaction, current_manifest)?;
        match prior {
            Some(prior) => verify_owned_files(root, prior)?,
            None => {
                for file in OWNED_FILES {
                    if path_present(&root.join(file.target))? {
                        return Err(SetupError("first-install rollback retained an owned file"));
                    }
                }
            }
        }
        Ok(())
    }

    fn restore_prior_manifest(
        root: &Path,
        transaction: &SetupTransaction,
        current_manifest: Option<&InstallationManifest>,
    ) -> Result<(), SetupError> {
        let target = root.join(MANIFEST_NAME);
        let stage = root.join("install-manifest.json.new");
        let backup = root.join("install-manifest.json.previous");
        if path_present(&stage)? {
            let next = transaction
                .next
                .as_ref()
                .ok_or(SetupError("install transaction has no next manifest"))?;
            verify_manifest_file(&stage, next, "installation manifest staging is unsafe")?;
            remove_owned_regular_file(&stage, "installation manifest staging is unsafe")?;
        }
        if path_present(&backup)? {
            let prior = transaction.prior.as_ref().ok_or(SetupError(
                "unexpected prior installation manifest is present",
            ))?;
            let backup_manifest: InstallationManifest = read_json_file(
                &backup,
                "prior installation manifest is unavailable or invalid",
            )?;
            if backup_manifest != *prior {
                return Err(SetupError(
                    "prior installation manifest does not match recovery",
                ));
            }
            match current_manifest {
                Some(current) if current == prior => {
                    fs::remove_file(&backup)
                        .map_err(|_| SetupError("duplicate prior manifest could not be removed"))?;
                }
                Some(current) if Some(current) == transaction.next.as_ref() => {
                    fs::remove_file(&target).map_err(|_| {
                        SetupError("new installation manifest could not be removed")
                    })?;
                    fs::rename(&backup, &target).map_err(|_| {
                        SetupError("prior installation manifest could not be restored")
                    })?;
                }
                None => fs::rename(&backup, &target)
                    .map_err(|_| SetupError("prior installation manifest could not be restored"))?,
                _ => return Err(SetupError("installation manifest is not recoverable")),
            }
        } else {
            match (transaction.prior.as_ref(), current_manifest) {
                (Some(prior), Some(current)) if prior == current => {}
                (None, Some(current)) if Some(current) == transaction.next.as_ref() => {
                    fs::remove_file(&target).map_err(|_| {
                        SetupError("interrupted first-install manifest could not be removed")
                    })?;
                }
                (None, None) => {}
                _ => return Err(SetupError("installation manifest is not recoverable")),
            }
        }
        Ok(())
    }

    fn cleanup_manifest_transients(
        root: &Path,
        transaction: &SetupTransaction,
    ) -> Result<(), SetupError> {
        let stage = root.join("install-manifest.json.new");
        let backup = root.join("install-manifest.json.previous");
        if path_present(&stage)? {
            let next = transaction
                .next
                .as_ref()
                .ok_or(SetupError("install transaction has no next manifest"))?;
            verify_manifest_file(&stage, next, "installation manifest staging is unsafe")?;
            remove_owned_regular_file(&stage, "installation manifest staging is unsafe")?;
        }
        if path_present(&backup)? {
            let expected = transaction.prior.as_ref().ok_or(SetupError(
                "unexpected installation manifest backup is present",
            ))?;
            let actual: InstallationManifest = read_json_file(
                &backup,
                "installation manifest backup is unavailable or invalid",
            )?;
            if actual != *expected {
                return Err(SetupError(
                    "installation manifest backup does not match recovery",
                ));
            }
            fs::remove_file(&backup)
                .map_err(|_| SetupError("installation manifest backup could not be removed"))?;
        }
        Ok(())
    }

    fn preflight_install_transients(root: &Path) -> Result<(), SetupError> {
        for file in OWNED_FILES {
            let target = root.join(file.target);
            reject_existing(&sibling(&target, "spacesuit-new")?)?;
            reject_existing(&sibling(&target, "spacesuit-previous")?)?;
        }
        reject_existing(&root.join("install-manifest.json.new"))?;
        reject_existing(&root.join("install-manifest.json.previous"))
    }

    fn complete_uninstall(
        root: &Path,
        transaction: &SetupTransaction,
        user_path: &mut impl UserPath,
    ) -> Result<(), SetupError> {
        let prior = transaction
            .prior
            .as_ref()
            .ok_or(SetupError("uninstall transaction has no prior manifest"))?;
        for (index, file) in OWNED_FILES.into_iter().take(prior.files.len()).enumerate() {
            let target = root.join(file.target);
            let removing = sibling(&target, REMOVING_SUFFIX)?;
            let target_present = path_present(&target)?;
            let removing_present = path_present(&removing)?;
            if target_present && removing_present {
                return Err(SetupError("uninstall target conflicts with staged removal"));
            }
            if target_present {
                verify_file_digest(&target, &prior.files[index].sha256)?;
                fs::rename(&target, &removing).map_err(|_| {
                    SetupError("owned application file could not be staged for removal")
                })?;
            }
            if path_present(&removing)? {
                verify_file_digest(&removing, &prior.files[index].sha256)?;
                fs::remove_file(&removing)
                    .map_err(|_| SetupError("owned application file could not be removed"))?;
            }
        }

        let manifest = root.join(MANIFEST_NAME);
        let removing = root.join("install-manifest.json.spacesuit-removing");
        let manifest_present = path_present(&manifest)?;
        let removing_present = path_present(&removing)?;
        if manifest_present && removing_present {
            return Err(SetupError(
                "installation manifest conflicts with staged removal",
            ));
        }
        if manifest_present {
            let actual: InstallationManifest =
                read_json_file(&manifest, "installation manifest is unavailable or invalid")?;
            if actual != *prior {
                return Err(SetupError("installation manifest changed during uninstall"));
            }
            fs::rename(&manifest, &removing)
                .map_err(|_| SetupError("installation manifest could not be staged for removal"))?;
        }
        if path_present(&removing)? {
            let actual: InstallationManifest = read_json_file(
                &removing,
                "staged installation manifest is unavailable or invalid",
            )?;
            if actual != *prior {
                return Err(SetupError(
                    "staged installation manifest changed during uninstall",
                ));
            }
            fs::remove_file(&removing)
                .map_err(|_| SetupError("installation manifest could not be removed"))?;
        }
        remove_user_path_entry(prior, user_path)?;
        remove_transaction(root)
    }

    fn remove_transaction(root: &Path) -> Result<(), SetupError> {
        let path = root.join(TRANSACTION_NAME);
        inspect_regular_file(&path, "setup transaction is unavailable or unsafe")?;
        fs::remove_file(path).map_err(|_| SetupError("setup transaction could not be removed"))
    }

    fn read_manifest(root: &Path) -> Result<Option<InstallationManifest>, SetupError> {
        let path = root.join(MANIFEST_NAME);
        if !path_present(&path)? {
            return Ok(None);
        }
        read_json_file(&path, "installation manifest is unavailable or invalid").map(Some)
    }

    fn read_json_file<T: for<'de> Deserialize<'de>>(
        path: &Path,
        message: &'static str,
    ) -> Result<T, SetupError> {
        inspect_regular_file(path, message)?;
        let bytes = fs::read(path).map_err(|_| SetupError(message))?;
        serde_json::from_slice(&bytes).map_err(|_| SetupError(message))
    }

    fn validate_manifest(
        manifest: &InstallationManifest,
        canonical_root: &Path,
    ) -> Result<(), SetupError> {
        let expected = OWNED_FILES
            .into_iter()
            .map(|file| file.target)
            .collect::<Vec<_>>();
        let actual = manifest
            .files
            .iter()
            .map(|file| file.path.as_str())
            .collect::<Vec<_>>();
        if manifest.schema != MANIFEST_SCHEMA
            || manifest.canonical_root != canonical_root
            || (actual != expected && actual != expected[..expected.len() - 1])
            || manifest.user_path_entry.as_deref()
                != valid_manifest_user_path_entry(manifest, canonical_root)?.as_deref()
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
        for file in OWNED_FILES {
            let Some(digest) = expected.get(file.target) else {
                continue;
            };
            let path = root.join(file.target);
            inspect_regular_file(&path, "an installed file is unavailable or unsafe")?;
            if sha256(&path)? != *digest || !mode_matches(&path, file.unix_mode)? {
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
        if path_present(path)? {
            let metadata = fs::symlink_metadata(path)
                .map_err(|_| SetupError("installation directory cannot be inspected"))?;
            if !metadata.is_dir() || is_unsafe_link(&metadata) {
                return Err(SetupError("installation directory is not a safe directory"));
            }
            return Ok(());
        }
        fs::create_dir_all(path)
            .map_err(|_| SetupError("installation directory could not be created"))?;
        let metadata = fs::symlink_metadata(path)
            .map_err(|_| SetupError("installation directory cannot be inspected"))?;
        if metadata.is_dir() && !is_unsafe_link(&metadata) {
            Ok(())
        } else {
            Err(SetupError("installation directory is not a safe directory"))
        }
    }

    fn inspect_regular_file(path: &Path, message: &'static str) -> Result<(), SetupError> {
        let metadata = fs::symlink_metadata(path).map_err(|_| SetupError(message))?;
        if metadata.is_file() && !is_unsafe_link(&metadata) {
            Ok(())
        } else {
            Err(SetupError(message))
        }
    }

    fn path_present(path: &Path) -> Result<bool, SetupError> {
        match fs::symlink_metadata(path) {
            Ok(_) => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(_) => Err(SetupError("setup path cannot be inspected")),
        }
    }

    fn sha256_regular(path: &Path, message: &'static str) -> Result<String, SetupError> {
        inspect_regular_file(path, message)?;
        sha256(path)
    }

    fn verify_file_digest(path: &Path, expected: &str) -> Result<(), SetupError> {
        if sha256_regular(path, "owned setup file is unavailable or unsafe")? != expected {
            return Err(SetupError(
                "owned setup file digest does not match recovery",
            ));
        }
        Ok(())
    }

    fn verify_staged_payload(
        path: &Path,
        expected_digest: &str,
        expected_mode: Option<u32>,
    ) -> Result<(), SetupError> {
        verify_file_digest(path, expected_digest)?;
        if !mode_matches(path, expected_mode)? {
            return Err(SetupError("staged setup file mode does not match recovery"));
        }
        Ok(())
    }

    fn verify_manifest_file(
        path: &Path,
        expected: &InstallationManifest,
        message: &'static str,
    ) -> Result<(), SetupError> {
        let actual: InstallationManifest = read_json_file(path, message)?;
        if actual != *expected {
            return Err(SetupError(message));
        }
        Ok(())
    }

    fn remove_owned_regular_file(path: &Path, message: &'static str) -> Result<(), SetupError> {
        inspect_regular_file(path, message)?;
        fs::remove_file(path).map_err(|_| SetupError(message))
    }

    #[cfg(windows)]
    fn is_unsafe_link(metadata: &fs::Metadata) -> bool {
        use std::os::windows::fs::MetadataExt as _;

        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }

    #[cfg(target_os = "macos")]
    fn is_unsafe_link(metadata: &fs::Metadata) -> bool {
        metadata.file_type().is_symlink()
    }

    fn copy_new(source: &Path, target: &Path, unix_mode: Option<u32>) -> Result<(), SetupError> {
        let mut input =
            File::open(source).map_err(|_| SetupError("package payload could not be opened"))?;
        let mut output = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(target)
            .map_err(|_| SetupError("package payload could not be staged"))?;
        std::io::copy(&mut input, &mut output)
            .and_then(|_| output.sync_all())
            .map_err(|_| SetupError("package payload could not be staged"))?;
        set_mode(target, unix_mode)
    }

    #[cfg(windows)]
    fn set_mode(_path: &Path, _mode: Option<u32>) -> Result<(), SetupError> {
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn set_mode(path: &Path, mode: Option<u32>) -> Result<(), SetupError> {
        use std::os::unix::fs::PermissionsExt as _;

        let mode = mode.ok_or(SetupError("package payload mode is unavailable"))?;
        fs::set_permissions(path, fs::Permissions::from_mode(mode))
            .map_err(|_| SetupError("package payload mode could not be applied"))
    }

    #[cfg(windows)]
    fn mode_matches(_path: &Path, _mode: Option<u32>) -> Result<bool, SetupError> {
        Ok(true)
    }

    #[cfg(target_os = "macos")]
    fn mode_matches(path: &Path, mode: Option<u32>) -> Result<bool, SetupError> {
        use std::os::unix::fs::PermissionsExt as _;

        let expected = mode.ok_or(SetupError("installed file mode is unavailable"))?;
        let actual = fs::metadata(path)
            .map_err(|_| SetupError("installed file mode could not be inspected"))?
            .permissions()
            .mode()
            & 0o777;
        Ok(actual == expected)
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
        if path_present(path)? {
            Err(SetupError("a setup staging path already exists"))
        } else {
            Ok(())
        }
    }

    #[cfg(test)]
    mod tests {
        use std::{fs, path::PathBuf};

        use super::{
            MANIFEST_SCHEMA, OWNED_FILES, REMOVING_SUFFIX, SetupOperation, SetupTransaction,
            TRANSACTION_SCHEMA, UserPath, inspect_package, install_with_user_path, read_manifest,
            sibling, uninstall_with_user_path, write_transaction,
        };

        #[cfg(windows)]
        #[test]
        fn registry_path_accepts_utf16_and_rejects_partial_or_embedded_units() {
            let path = r"C:\Tools\東京";
            let encoded = super::encode_registry_string(path);
            assert_eq!(super::decode_registry_string(&encoded).unwrap(), path);
            assert!(super::decode_registry_string(&encoded[1..]).is_err());
            assert!(super::decode_registry_string(&[65, 0, 0, 0, 66, 0]).is_err());
            assert!(super::decode_registry_string(&[0, 0xd8]).is_err());
        }

        #[derive(Default)]
        struct TestUserPath {
            #[cfg(windows)]
            value: String,
        }

        impl UserPath for TestUserPath {
            fn contains(&mut self, entry: &str) -> Result<bool, super::SetupError> {
                #[cfg(windows)]
                {
                    Ok(super::user_path_contains(&self.value, entry))
                }
                #[cfg(target_os = "macos")]
                {
                    let _ = entry;
                    Ok(false)
                }
            }

            fn add(&mut self, entry: &str) -> Result<(), super::SetupError> {
                #[cfg(windows)]
                {
                    self.value = super::add_user_path_entry(&self.value, entry)?;
                }
                #[cfg(target_os = "macos")]
                let _ = entry;
                Ok(())
            }

            fn remove(&mut self, entry: &str) -> Result<(), super::SetupError> {
                #[cfg(windows)]
                {
                    self.value = super::remove_user_path_entry_value(&self.value, entry);
                }
                #[cfg(target_os = "macos")]
                let _ = entry;
                Ok(())
            }
        }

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

        fn homebrew_bundle() -> Vec<u8> {
            use base64::{Engine as _, engine::general_purpose::STANDARD};
            use serde_json::json;
            use sha2::{Digest as _, Sha256};

            let mut targets = Vec::new();
            let mut files = Vec::new();
            for (architecture, machine) in [("x86-64", 62_u16), ("aarch64", 183_u16)] {
                let mut artifacts = Vec::new();
                for (name, mode) in [
                    ("spacesuit-collaboration-worker", 0o500),
                    ("spacesuit-collaborate", 0o555),
                    ("SKILL.md", 0o444),
                ] {
                    let mut data = vec![0; 120];
                    data[..6].copy_from_slice(b"\x7fELF\x02\x01");
                    data[16..18].copy_from_slice(&2_u16.to_le_bytes());
                    data[18..20].copy_from_slice(&machine.to_le_bytes());
                    data[32..40].copy_from_slice(&64_u64.to_le_bytes());
                    data[54..56].copy_from_slice(&56_u16.to_le_bytes());
                    data[56..58].copy_from_slice(&1_u16.to_le_bytes());
                    data[64..68].copy_from_slice(&1_u32.to_le_bytes());
                    if name == "SKILL.md" {
                        data = b"Communication instructions".to_vec();
                    }
                    artifacts.push(json!({"name": name, "mode": mode, "bytes": data.len(), "sha256": Sha256::digest(&data).iter().map(|byte| format!("{byte:02x}")).collect::<String>()}));
                    files.push(json!({"architecture": architecture, "name": name, "data": STANDARD.encode(data)}));
                }
                targets.push(json!({"architecture": architecture, "artifacts": artifacts}));
            }
            serde_json::to_vec(&json!({"manifest": {"version": 1, "release_version": env!("CARGO_PKG_VERSION"), "targets": targets}, "files": files})).unwrap()
        }

        #[test]
        fn homebrew_registration_verifies_payload_and_rebinds_a_relocated_bottle() {
            let directory = TestDirectory::new("homebrew");
            let root = directory.0.join("prefix");
            fs::create_dir_all(root.join("bin")).unwrap();
            fs::create_dir_all(root.join("share")).unwrap();
            fs::write(root.join("bin/spacesuit"), b"native CLI").unwrap();
            fs::write(
                root.join("share/collaboration.bundle.json"),
                homebrew_bundle(),
            )
            .unwrap();
            fs::write(root.join("unrelated.txt"), b"preserve").unwrap();
            assert!(super::homebrew_manifest(&root, true).is_err());
            assert!(!root.join("install-manifest.json").exists());
            super::homebrew_manifest(&root, false).unwrap();
            super::homebrew_manifest(&root, true).unwrap();
            let manifest = read_manifest(&root).unwrap().unwrap();
            assert_eq!(manifest.schema, "spacesuit.macos-installation/v1");
            assert_eq!(manifest.canonical_root, root);
            assert_eq!(
                manifest
                    .files
                    .iter()
                    .map(|file| file.path.as_str())
                    .collect::<Vec<_>>(),
                ["bin/spacesuit", "share/collaboration.bundle.json"]
            );
            let relocated = directory.0.join("relocated");
            fs::rename(&root, &relocated).unwrap();
            assert!(super::homebrew_manifest(&relocated, true).is_err());
            super::homebrew_manifest(&relocated, false).unwrap();
            super::homebrew_manifest(&relocated, true).unwrap();
            let original = fs::read(relocated.join("install-manifest.json")).unwrap();
            fs::write(
                relocated.join("share/collaboration.bundle.json"),
                b"invalid bundle",
            )
            .unwrap();
            assert!(super::homebrew_manifest(&relocated, false).is_err());
            assert_eq!(
                fs::read(relocated.join("install-manifest.json")).unwrap(),
                original
            );
            assert_eq!(
                fs::read(relocated.join("unrelated.txt")).unwrap(),
                b"preserve"
            );
        }

        fn package(directory: &TestDirectory, binary: &[u8], completion: &[u8]) -> PathBuf {
            let root = directory.0.join("package");
            fs::create_dir(&root).unwrap();
            fs::create_dir(root.join("payload")).unwrap();
            for file in OWNED_FILES {
                fs::write(
                    root.join(file.source),
                    if file.target.starts_with("bin/") {
                        binary
                    } else {
                        completion
                    },
                )
                .unwrap();
            }
            root
        }

        fn binary() -> super::OwnedFileSpec {
            OWNED_FILES
                .into_iter()
                .find(|file| file.target.starts_with("bin/"))
                .unwrap()
        }

        fn first_completion() -> super::OwnedFileSpec {
            OWNED_FILES
                .into_iter()
                .find(|file| file.target.starts_with("completions/"))
                .unwrap()
        }

        #[test]
        fn legacy_installation_adds_payload_atomically_and_rolls_back_the_new_slot() {
            // TC-CON-RADIO-004: upgrading an existing native installation must
            // retain its ownership while adding the data-only release bundle.
            for fail in [false, true] {
                let directory = TestDirectory::new(if fail {
                    "legacy-rollback"
                } else {
                    "legacy-upgrade"
                });
                let package = package(&directory, b"binary-one", b"payload-one");
                let root = directory.0.join("installed");
                let mut user_path = TestUserPath::default();
                install_with_user_path(&package, &root, &mut user_path).unwrap();
                let mut prior = read_manifest(&root).unwrap().unwrap();
                let added = prior.files.pop().unwrap();
                assert_eq!(added.path, "share/collaboration.bundle.json");
                fs::remove_file(root.join(&added.path)).unwrap();
                super::write_manifest(&root, &prior).unwrap();
                fs::write(package.join(binary().source), b"binary-two").unwrap();
                if fail {
                    fs::write(root.join("install-manifest.json.new"), b"foreign").unwrap();
                    assert!(install_with_user_path(&package, &root, &mut user_path).is_err());
                    assert!(!root.join(&added.path).exists());
                    assert_eq!(fs::read(root.join(binary().target)).unwrap(), b"binary-one");
                    assert_eq!(
                        read_manifest(&root).unwrap().unwrap().files.len(),
                        OWNED_FILES.len() - 1
                    );
                } else {
                    install_with_user_path(&package, &root, &mut user_path).unwrap();
                    assert_eq!(fs::read(root.join(binary().target)).unwrap(), b"binary-two");
                    assert_eq!(fs::read(root.join(&added.path)).unwrap(), b"payload-one");
                    assert_eq!(
                        read_manifest(&root).unwrap().unwrap().files.len(),
                        OWNED_FILES.len()
                    );
                }
            }
        }

        #[test]
        fn uninstall_collects_owned_payload_directories_after_normal_or_interrupted_removal() {
            // TC-CON-RADIO-004: the installed data bundle adds no residue after
            // owned removal; resumed uninstall has the same cleanup behavior.
            for interrupted in [false, true] {
                let directory = TestDirectory::new("payload-uninstall");
                let package = package(&directory, b"binary", b"completion");
                let root = directory.0.join("installed");
                let mut user_path = TestUserPath::default();
                install_with_user_path(&package, &root, &mut user_path).unwrap();
                if interrupted {
                    write_transaction(
                        &root,
                        &SetupTransaction {
                            schema: TRANSACTION_SCHEMA.to_owned(),
                            operation: SetupOperation::Uninstall,
                            canonical_root: fs::canonicalize(&root).unwrap(),
                            prior: read_manifest(&root).unwrap(),
                            next: None,
                        },
                    )
                    .unwrap();
                    let target = root.join(binary().target);
                    fs::rename(&target, sibling(&target, REMOVING_SUFFIX).unwrap()).unwrap();
                }
                uninstall_with_user_path(&root, &mut user_path).unwrap();
                assert!(!root.exists());
            }
        }

        #[test]
        fn install_update_and_uninstall_preserve_foreign_files() {
            let directory = TestDirectory::new("lifecycle");
            let package = package(&directory, b"binary-one", b"completion-one");
            let root = directory.0.join("installed");
            let mut user_path = TestUserPath::default();
            #[cfg(windows)]
            {
                user_path.value = r"C:\Tools;C:\Other".to_owned();
            }
            install_with_user_path(&package, &root, &mut user_path).unwrap();
            #[cfg(windows)]
            {
                let entry = read_manifest(&root)
                    .unwrap()
                    .unwrap()
                    .user_path_entry
                    .unwrap();
                assert_eq!(user_path.value, format!(r"C:\Tools;C:\Other;{entry}"));
            }
            #[cfg(target_os = "macos")]
            {
                use std::os::unix::fs::PermissionsExt as _;

                for file in OWNED_FILES {
                    assert_eq!(
                        fs::metadata(root.join(file.target))
                            .unwrap()
                            .permissions()
                            .mode()
                            & 0o777,
                        file.unix_mode.unwrap()
                    );
                }
            }
            fs::write(root.join("foreign.txt"), b"preserve").unwrap();
            fs::write(root.join("share/foreign.txt"), b"preserve").unwrap();
            fs::write(package.join(binary().source), b"binary-two").unwrap();
            install_with_user_path(&package, &root, &mut user_path).unwrap();
            #[cfg(windows)]
            assert_eq!(user_path.value.split(';').count(), 3);
            assert_eq!(fs::read(root.join(binary().target)).unwrap(), b"binary-two");
            uninstall_with_user_path(&root, &mut user_path).unwrap();
            #[cfg(windows)]
            assert_eq!(user_path.value, r"C:\Tools;C:\Other");
            assert_eq!(fs::read(root.join("foreign.txt")).unwrap(), b"preserve");
            assert_eq!(
                fs::read(root.join("share/foreign.txt")).unwrap(),
                b"preserve"
            );
            for file in OWNED_FILES {
                assert!(!root.join(file.target).exists());
            }
            assert!(!root.join("install-manifest.json").exists());
        }

        #[cfg(windows)]
        #[test]
        fn preexisting_user_path_entry_is_preserved_and_not_claimed() {
            let directory = TestDirectory::new("preexisting-user-path");
            let package = package(&directory, b"binary", b"completion");
            let root = directory.0.join("installed");
            fs::create_dir(&root).unwrap();
            let entry = super::expected_user_path_entry(&fs::canonicalize(&root).unwrap())
                .unwrap()
                .unwrap();
            let original = format!("C:\\Tools;\"{entry}\";C:\\Other");
            let mut user_path = TestUserPath {
                value: original.clone(),
            };

            install_with_user_path(&package, &root, &mut user_path).unwrap();
            assert_eq!(read_manifest(&root).unwrap().unwrap().user_path_entry, None);
            uninstall_with_user_path(&root, &mut user_path).unwrap();
            assert_eq!(user_path.value, original);
        }

        #[cfg(windows)]
        #[test]
        fn user_path_installation_preserves_existing_empty_entries() {
            // Implements TC-ACC-PLATFORM-001: uninstall removes only owned PATH state.
            let entry = r"C:\Spacesuit\bin";
            for original in ["", ";", ";;", r"C:\One;", r"C:\One;;", r";C:\One;;C:\Two;"] {
                let installed = super::add_user_path_entry(original, entry).unwrap();
                assert_eq!(
                    super::add_user_path_entry(&installed, entry).unwrap(),
                    installed
                );
                assert_eq!(
                    super::remove_user_path_entry_value(&installed, entry),
                    original,
                    "original PATH: {original:?}",
                );
            }
        }

        #[cfg(windows)]
        #[test]
        fn user_path_editing_is_idempotent_and_removes_only_the_owned_entry() {
            let entry = r"C:\Users\developer\AppData\Local\Programs\Spacesuit\bin";
            let original = r"C:\One;;C:\Two";
            let installed = super::add_user_path_entry(original, entry).unwrap();
            assert_eq!(installed, format!("{original};{entry}"));
            assert_eq!(
                super::add_user_path_entry(&installed, &entry.to_uppercase()).unwrap(),
                installed
            );
            assert_eq!(
                super::remove_user_path_entry_value(&installed, entry),
                original
            );

            let duplicate = format!("{entry};C:\\Other;{entry}");
            assert_eq!(
                super::remove_user_path_entry_value(&duplicate, entry),
                format!("{entry};C:\\Other")
            );
        }

        #[test]
        fn modified_owned_file_blocks_update_and_uninstall() {
            let directory = TestDirectory::new("modified");
            let package = package(&directory, b"binary", b"completion");
            let root = directory.0.join("installed");
            let mut user_path = TestUserPath::default();
            install_with_user_path(&package, &root, &mut user_path).unwrap();
            fs::write(root.join(binary().target), b"foreign-change").unwrap();
            assert!(install_with_user_path(&package, &root, &mut user_path).is_err());
            assert!(uninstall_with_user_path(&root, &mut user_path).is_err());
            assert_eq!(
                fs::read(root.join(binary().target)).unwrap(),
                b"foreign-change"
            );
            assert!(root.join(first_completion().target).exists());
            assert!(root.join("install-manifest.json").exists());
        }

        #[test]
        fn failed_update_rolls_back_every_owned_file() {
            let directory = TestDirectory::new("rollback");
            let package = package(&directory, b"binary-one", b"completion-one");
            let root = directory.0.join("installed");
            let mut user_path = TestUserPath::default();
            install_with_user_path(&package, &root, &mut user_path).unwrap();
            let prior_manifest = fs::read(root.join("install-manifest.json")).unwrap();
            for file in OWNED_FILES {
                fs::write(
                    package.join(file.source),
                    if file.target.starts_with("bin/") {
                        b"binary-two".as_slice()
                    } else {
                        b"completion-two".as_slice()
                    },
                )
                .unwrap();
            }
            fs::write(root.join("install-manifest.json.new"), b"foreign").unwrap();

            assert!(install_with_user_path(&package, &root, &mut user_path).is_err());
            assert_eq!(fs::read(root.join(binary().target)).unwrap(), b"binary-one");
            for file in OWNED_FILES
                .into_iter()
                .filter(|file| file.target.starts_with("completions/"))
            {
                assert_eq!(fs::read(root.join(file.target)).unwrap(), b"completion-one");
            }
            assert_eq!(
                fs::read(root.join("install-manifest.json")).unwrap(),
                prior_manifest
            );
            assert_eq!(
                fs::read(root.join("install-manifest.json.new")).unwrap(),
                b"foreign"
            );
            assert!(!root.join(super::TRANSACTION_NAME).exists());
            assert!(install_with_user_path(&package, &root, &mut user_path).is_err());
            assert_eq!(
                fs::read(root.join("install-manifest.json.new")).unwrap(),
                b"foreign"
            );
        }

        #[test]
        fn interrupted_update_recovers_before_applying_the_new_package() {
            let directory = TestDirectory::new("interrupted-update");
            let package = package(&directory, b"binary-one", b"completion-one");
            let root = directory.0.join("installed");
            let mut user_path = TestUserPath::default();
            install_with_user_path(&package, &root, &mut user_path).unwrap();
            let prior = read_manifest(&root).unwrap().unwrap();

            fs::write(package.join(binary().source), b"binary-two").unwrap();
            let next = super::InstallationManifest {
                schema: MANIFEST_SCHEMA.to_owned(),
                product_version: env!("CARGO_PKG_VERSION").to_owned(),
                canonical_root: fs::canonicalize(&root).unwrap(),
                files: inspect_package(&package).unwrap(),
                user_path_entry: prior.user_path_entry.clone(),
            };
            write_transaction(
                &root,
                &SetupTransaction {
                    schema: TRANSACTION_SCHEMA.to_owned(),
                    operation: SetupOperation::Install,
                    canonical_root: fs::canonicalize(&root).unwrap(),
                    prior: Some(prior),
                    next: Some(next),
                },
            )
            .unwrap();
            let target = root.join(binary().target);
            fs::rename(&target, sibling(&target, "spacesuit-previous").unwrap()).unwrap();

            install_with_user_path(&package, &root, &mut user_path).unwrap();
            assert_eq!(fs::read(root.join(binary().target)).unwrap(), b"binary-two");
            assert!(!root.join(super::TRANSACTION_NAME).exists());
        }

        #[test]
        fn interrupted_uninstall_completes_without_removing_foreign_files() {
            let directory = TestDirectory::new("interrupted-uninstall");
            let package = package(&directory, b"binary", b"completion");
            let root = directory.0.join("installed");
            let mut user_path = TestUserPath::default();
            install_with_user_path(&package, &root, &mut user_path).unwrap();
            fs::write(root.join("foreign.txt"), b"preserve").unwrap();
            let prior = read_manifest(&root).unwrap().unwrap();
            write_transaction(
                &root,
                &SetupTransaction {
                    schema: TRANSACTION_SCHEMA.to_owned(),
                    operation: SetupOperation::Uninstall,
                    canonical_root: fs::canonicalize(&root).unwrap(),
                    prior: Some(prior),
                    next: None,
                },
            )
            .unwrap();
            let target = root.join(binary().target);
            let removing = sibling(&target, REMOVING_SUFFIX).unwrap();
            fs::rename(&target, &removing).unwrap();
            fs::remove_file(removing).unwrap();

            uninstall_with_user_path(&root, &mut user_path).unwrap();
            assert_eq!(fs::read(root.join("foreign.txt")).unwrap(), b"preserve");
            assert!(!root.join("install-manifest.json").exists());
            assert!(!root.join(super::TRANSACTION_NAME).exists());
        }

        #[cfg(target_os = "macos")]
        #[test]
        fn dangling_symlink_at_an_install_target_is_never_adopted() {
            use std::os::unix::fs::symlink;

            let directory = TestDirectory::new("dangling-target");
            let package = package(&directory, b"binary", b"completion");
            let root = directory.0.join("installed");
            fs::create_dir(&root).unwrap();
            fs::create_dir(root.join("bin")).unwrap();
            let target = root.join(binary().target);
            symlink(root.join("missing"), &target).unwrap();

            let mut user_path = TestUserPath::default();
            assert!(install_with_user_path(&package, &root, &mut user_path).is_err());
            assert!(
                fs::symlink_metadata(&target)
                    .unwrap()
                    .file_type()
                    .is_symlink()
            );
        }
    }
}
