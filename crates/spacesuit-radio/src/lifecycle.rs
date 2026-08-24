use std::{
    fs::{self, File},
    io::Read as _,
    path::{Component, Path, PathBuf},
};

use serde::Serialize;
use sha2::{Digest as _, Sha256};
use spacesuit_core::configuration::Digest;

use crate::{
    MAX_AGGREGATE_ATTACHMENT_BYTES, MAX_AGGREGATE_RESULT_BYTES, MAX_SPOOL_BYTES_PER_BINDING,
    RadioError, RadioErrorCode, RadioId,
};

const UNINSTALL_PREVIEW_SCHEMA: &str = "spacesuit.radio-uninstall-preview/v1";
const MAX_SETUP_BYTES: u64 = 64 * 1024;
const MAX_STATE_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RadioUninstallScope {
    pub app_credential_handle_id: RadioId,
    pub bot_credential_handle_id: RadioId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_key_store_id: Option<RadioId>,
    pub login_autostart: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RadioUninstallPreview {
    pub schema: String,
    pub owned_file_count: usize,
    pub owned_directory_count: usize,
    pub owned_bytes: u64,
    pub provider_credentials_to_revoke: usize,
    pub content_keys_to_destroy: usize,
    pub login_autostart_to_remove: bool,
    pub inventory_fingerprint: Digest,
    pub destructive_authorization_id: RadioId,
}

pub struct RadioUninstallInventory {
    root: PathBuf,
    scope: RadioUninstallScope,
    files: Vec<OwnedFile>,
    directories: Vec<PathBuf>,
    preview: RadioUninstallPreview,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct OwnedFile {
    relative_path: String,
    byte_length: u64,
    content_digest: Digest,
}

impl RadioUninstallInventory {
    pub fn inspect(
        root: impl Into<PathBuf>,
        scope: RadioUninstallScope,
    ) -> Result<Self, RadioError> {
        let root = root.into();
        if !root.is_absolute() {
            return Err(integrity("Radio uninstall root must be absolute"));
        }
        require_directory(&root)?;

        let mut files = Vec::new();
        let mut directories = vec![root.clone()];
        inspect_root(&root, &mut files, &mut directories)?;
        files.sort_by(|left, right| left.relative_path.cmp(&right.relative_path));
        directories.sort();

        let owned_bytes = files.iter().try_fold(0_u64, |total, file| {
            total
                .checked_add(file.byte_length)
                .ok_or_else(|| integrity("Radio uninstall inventory byte count overflowed"))
        })?;
        let inventory_fingerprint = Digest::of_json(&serde_json::json!({
            "schema": UNINSTALL_PREVIEW_SCHEMA,
            "scope": &scope,
            "files": &files,
            "directories": directories
                .iter()
                .map(|path| relative_name(&root, path))
                .collect::<Result<Vec<_>, _>>()?,
        }))
        .map_err(|_| integrity("Radio uninstall inventory could not be canonicalized"))?;
        let authorization_digest = Digest::of_json(&serde_json::json!({
            "schema": UNINSTALL_PREVIEW_SCHEMA,
            "inventoryFingerprint": &inventory_fingerprint,
            "ownedFileCount": files.len(),
            "ownedDirectoryCount": directories.len(),
            "ownedBytes": owned_bytes,
        }))
        .map_err(|_| integrity("Radio uninstall authorization could not be canonicalized"))?;
        let destructive_authorization_id = RadioId::new(format!(
            "radio-uninstall:{}",
            authorization_digest.as_str().trim_start_matches("sha256:")
        ))?;
        let preview = RadioUninstallPreview {
            schema: UNINSTALL_PREVIEW_SCHEMA.to_owned(),
            owned_file_count: files.len(),
            owned_directory_count: directories.len(),
            owned_bytes,
            provider_credentials_to_revoke: 2,
            content_keys_to_destroy: usize::from(scope.content_key_store_id.is_some()),
            login_autostart_to_remove: scope.login_autostart,
            inventory_fingerprint,
            destructive_authorization_id,
        };
        Ok(Self {
            root,
            scope,
            files,
            directories,
            preview,
        })
    }

    #[must_use]
    pub const fn preview(&self) -> &RadioUninstallPreview {
        &self.preview
    }

    /// Apply an unchanged authorized uninstall. The closures are deliberately
    /// ordered so the provider route and encryption key disappear before any
    /// retained ciphertext or state is removed.
    pub fn apply(
        &self,
        authorization: &RadioId,
        remove_login_autostart: impl FnOnce() -> Result<(), RadioError>,
        revoke_provider_credentials: impl FnOnce() -> Result<(), RadioError>,
        destroy_content_key: impl FnOnce() -> Result<(), RadioError>,
    ) -> Result<(), RadioError> {
        let current = Self::inspect(self.root.clone(), self.scope.clone())?;
        if authorization != &self.preview.destructive_authorization_id
            || current.preview != self.preview
        {
            return Err(RadioError::new(
                RadioErrorCode::Authority,
                false,
                "Radio uninstall authorization does not match the unchanged preview",
            ));
        }

        remove_login_autostart()?;
        revoke_provider_credentials()?;
        destroy_content_key()?;
        current.remove_owned_files_and_directories()
    }

    fn remove_owned_files_and_directories(mut self) -> Result<(), RadioError> {
        self.files.sort_by(|left, right| {
            deletion_priority(&right.relative_path)
                .cmp(&deletion_priority(&left.relative_path))
                .then_with(|| right.relative_path.cmp(&left.relative_path))
        });
        for expected in &self.files {
            let path = join_relative(&self.root, &expected.relative_path)?;
            let current = inspect_file(&self.root, &path, u64::MAX)?;
            if &current != expected {
                return Err(RadioError::new(
                    RadioErrorCode::Authority,
                    false,
                    "Radio uninstall inventory changed after authorization",
                ));
            }
            fs::remove_file(&path).map_err(|_| storage("owned Radio file could not be removed"))?;
        }

        self.directories.sort_by(|left, right| {
            right
                .components()
                .count()
                .cmp(&left.components().count())
                .then_with(|| right.cmp(left))
        });
        for directory in self.directories {
            require_directory(&directory)?;
            fs::remove_dir(&directory).map_err(|error| {
                if error.kind() == std::io::ErrorKind::DirectoryNotEmpty {
                    integrity("Radio uninstall found an unowned or concurrently created entry")
                } else {
                    storage("owned Radio directory could not be removed")
                }
            })?;
        }
        Ok(())
    }
}

fn inspect_root(
    root: &Path,
    files: &mut Vec<OwnedFile>,
    directories: &mut Vec<PathBuf>,
) -> Result<(), RadioError> {
    let mut saw_setup = false;
    for entry in read_directory(root)? {
        let name = utf8_name(&entry)?;
        let path = entry.path();
        match name.as_str() {
            "setup.json" => {
                files.push(inspect_file(root, &path, MAX_SETUP_BYTES)?);
                saw_setup = true;
            }
            "setup.lock" | "setup.json.new" => {
                files.push(inspect_file(root, &path, MAX_SETUP_BYTES)?);
            }
            "controller" => inspect_controller(root, &path, files, directories)?,
            _ => return Err(unowned()),
        }
    }
    if !saw_setup {
        return Err(integrity("Radio uninstall requires its owned setup record"));
    }
    Ok(())
}

fn inspect_controller(
    root: &Path,
    path: &Path,
    files: &mut Vec<OwnedFile>,
    directories: &mut Vec<PathBuf>,
) -> Result<(), RadioError> {
    require_directory(path)?;
    directories.push(path.to_path_buf());
    for entry in read_directory(path)? {
        let name = utf8_name(&entry)?;
        let child = entry.path();
        match name.as_str() {
            "state" => inspect_state(root, &child, files, directories)?,
            "spool" => inspect_spool(root, &child, files, directories)?,
            "staging" => inspect_staging(root, &child, files, directories, 32, false)?,
            "results" => inspect_staging(root, &child, files, directories, 64, true)?,
            _ => return Err(unowned()),
        }
    }
    Ok(())
}

fn inspect_state(
    root: &Path,
    path: &Path,
    files: &mut Vec<OwnedFile>,
    directories: &mut Vec<PathBuf>,
) -> Result<(), RadioError> {
    require_directory(path)?;
    directories.push(path.to_path_buf());
    for entry in read_directory(path)? {
        let name = utf8_name(&entry)?;
        if !matches!(
            name.as_str(),
            "radio-state.json"
                | "radio-state.lock"
                | "radio-state.json.new"
                | "radio-state.json.previous"
        ) {
            return Err(unowned());
        }
        files.push(inspect_file(root, &entry.path(), MAX_STATE_BYTES)?);
    }
    Ok(())
}

fn inspect_spool(
    root: &Path,
    path: &Path,
    files: &mut Vec<OwnedFile>,
    directories: &mut Vec<PathBuf>,
) -> Result<(), RadioError> {
    require_directory(path)?;
    directories.push(path.to_path_buf());
    let mut total = 0_u64;
    for entry in read_directory(path)? {
        let name = utf8_name(&entry)?;
        if !matches!(name.as_str(), "ingress" | "inbox" | "outbox") {
            return Err(unowned());
        }
        let partition = entry.path();
        require_directory(&partition)?;
        directories.push(partition.clone());
        for record in read_directory(&partition)? {
            let record_name = utf8_name(&record)?;
            if !spool_file_name(&record_name) {
                return Err(unowned());
            }
            let file = inspect_file(root, &record.path(), MAX_SPOOL_BYTES_PER_BINDING)?;
            total = total
                .checked_add(file.byte_length)
                .ok_or_else(|| integrity("Radio spool byte count overflowed"))?;
            if total > MAX_SPOOL_BYTES_PER_BINDING {
                return Err(integrity("Radio spool exceeds its uninstall scan bound"));
            }
            files.push(file);
        }
    }
    Ok(())
}

fn inspect_staging(
    root: &Path,
    path: &Path,
    files: &mut Vec<OwnedFile>,
    directories: &mut Vec<PathBuf>,
    component_length: usize,
    result: bool,
) -> Result<(), RadioError> {
    require_directory(path)?;
    directories.push(path.to_path_buf());
    let aggregate_bound = if result {
        MAX_AGGREGATE_RESULT_BYTES
    } else {
        MAX_AGGREGATE_ATTACHMENT_BYTES
    };
    let mut total = 0_u64;
    for job in read_directory(path)? {
        let job_name = utf8_name(&job)?;
        if !lower_hex(&job_name, component_length) {
            return Err(unowned());
        }
        let job_path = job.path();
        require_directory(&job_path)?;
        directories.push(job_path.clone());
        for artifact in read_directory(&job_path)? {
            let name = utf8_name(&artifact)?;
            let valid = if result {
                lower_hex(&name, component_length)
            } else {
                lower_hex(&name, component_length)
                    || name
                        .strip_suffix(".partial")
                        .is_some_and(|stem| lower_hex(stem, component_length))
            };
            if !valid {
                return Err(unowned());
            }
            let file = inspect_file(root, &artifact.path(), aggregate_bound)?;
            total = total
                .checked_add(file.byte_length)
                .ok_or_else(|| integrity("Radio staging byte count overflowed"))?;
            if total > aggregate_bound {
                return Err(integrity("Radio staging exceeds its uninstall scan bound"));
            }
            files.push(file);
        }
    }
    Ok(())
}

fn inspect_file(root: &Path, path: &Path, maximum_bytes: u64) -> Result<OwnedFile, RadioError> {
    let metadata = fs::symlink_metadata(path)
        .map_err(|_| storage("Radio uninstall file metadata is unavailable"))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() || metadata.len() > maximum_bytes {
        return Err(integrity(
            "Radio uninstall encountered an invalid owned file",
        ));
    }
    let mut input = File::open(path)
        .map_err(|_| storage("Radio uninstall file could not be opened for verification"))?;
    let mut hasher = Sha256::new();
    let mut total = 0_u64;
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = input
            .read(&mut buffer)
            .map_err(|_| storage("Radio uninstall file could not be verified"))?;
        if count == 0 {
            break;
        }
        total = total
            .checked_add(count as u64)
            .ok_or_else(|| integrity("Radio uninstall file byte count overflowed"))?;
        if total > maximum_bytes {
            return Err(integrity("Radio uninstall file exceeds its bound"));
        }
        hasher.update(&buffer[..count]);
    }
    if total != metadata.len() {
        return Err(integrity(
            "Radio uninstall file changed while it was inspected",
        ));
    }
    let mut encoded = String::with_capacity(71);
    encoded.push_str("sha256:");
    for byte in hasher.finalize() {
        use std::fmt::Write as _;
        write!(&mut encoded, "{byte:02x}").expect("writing to String cannot fail");
    }
    Ok(OwnedFile {
        relative_path: relative_name(root, path)?,
        byte_length: total,
        content_digest: Digest::try_from(encoded)
            .map_err(|_| integrity("Radio uninstall digest could not be represented"))?,
    })
}

fn require_directory(path: &Path) -> Result<(), RadioError> {
    let metadata = fs::symlink_metadata(path)
        .map_err(|_| storage("Radio uninstall directory metadata is unavailable"))?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(integrity(
            "Radio uninstall encountered an invalid owned directory",
        ));
    }
    Ok(())
}

fn read_directory(path: &Path) -> Result<Vec<fs::DirEntry>, RadioError> {
    let mut entries = fs::read_dir(path)
        .map_err(|_| storage("Radio uninstall directory could not be inspected"))?
        .map(|entry| entry.map_err(|_| storage("Radio uninstall entry could not be inspected")))
        .collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(fs::DirEntry::file_name);
    Ok(entries)
}

fn utf8_name(entry: &fs::DirEntry) -> Result<String, RadioError> {
    entry
        .file_name()
        .into_string()
        .map_err(|_| integrity("Radio uninstall encountered a non-UTF-8 entry"))
}

fn relative_name(root: &Path, path: &Path) -> Result<String, RadioError> {
    let relative = path
        .strip_prefix(root)
        .map_err(|_| integrity("Radio uninstall path escaped its owned root"))?;
    let mut components = Vec::new();
    for component in relative.components() {
        match component {
            Component::Normal(value) => components.push(
                value
                    .to_str()
                    .ok_or_else(|| integrity("Radio uninstall path is not UTF-8"))?,
            ),
            _ => return Err(integrity("Radio uninstall path is not canonical")),
        }
    }
    Ok(if components.is_empty() {
        ".".to_owned()
    } else {
        components.join("/")
    })
}

fn join_relative(root: &Path, relative: &str) -> Result<PathBuf, RadioError> {
    if relative == "." || relative.is_empty() {
        return Err(integrity("Radio uninstall file path is invalid"));
    }
    let mut path = root.to_path_buf();
    for component in relative.split('/') {
        if component.is_empty() || component == "." || component == ".." {
            return Err(integrity("Radio uninstall file path is invalid"));
        }
        path.push(component);
    }
    if path.parent().is_none() || !path.starts_with(root) {
        return Err(integrity("Radio uninstall file path escaped its root"));
    }
    Ok(path)
}

fn lower_hex(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn spool_file_name(value: &str) -> bool {
    value
        .strip_suffix(".json")
        .is_some_and(|stem| lower_hex(stem, 64))
        || value
            .strip_prefix('.')
            .and_then(|value| value.strip_suffix(".tmp"))
            .is_some_and(|stem| {
                stem.len() == 16
                    && stem
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
            })
}

fn deletion_priority(relative: &str) -> (usize, u8) {
    let depth = relative.split('/').count();
    let root_setup = u8::from(relative == "setup.json");
    (depth, 255 - root_setup)
}

fn unowned() -> RadioError {
    RadioError::new(
        RadioErrorCode::Integrity,
        false,
        "Radio uninstall encountered an unowned or ambiguous entry",
    )
}

fn storage(message: &'static str) -> RadioError {
    RadioError::new(RadioErrorCode::Storage, true, message)
}

fn integrity(message: &'static str) -> RadioError {
    RadioError::new(RadioErrorCode::Integrity, false, message)
}

#[cfg(test)]
mod tests {
    use std::{
        cell::RefCell,
        fs,
        path::{Path, PathBuf},
    };

    use super::{RadioUninstallInventory, RadioUninstallScope};
    use crate::{RadioError, RadioErrorCode, RadioId};

    struct TestRoot(PathBuf);

    impl TestRoot {
        fn new() -> Self {
            let mut random = [0_u8; 8];
            getrandom::getrandom(&mut random).unwrap();
            let suffix: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
            let path = std::env::temp_dir().join(format!("spacesuit-radio-uninstall-{suffix}"));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestRoot {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn id(value: &str) -> RadioId {
        RadioId::new(value).unwrap()
    }

    fn scope() -> RadioUninstallScope {
        RadioUninstallScope {
            app_credential_handle_id: id("app-handle"),
            bot_credential_handle_id: id("bot-handle"),
            content_key_store_id: Some(id("binding-1")),
            login_autostart: true,
        }
    }

    fn owned_tree(root: &Path) {
        fs::write(root.join("setup.json"), b"setup").unwrap();
        fs::write(root.join("setup.lock"), b"").unwrap();
        let state = root.join("controller/state");
        let spool = root.join("controller/spool/ingress");
        let staging = root.join("controller/staging").join("a".repeat(32));
        let results = root.join("controller/results").join("b".repeat(64));
        fs::create_dir_all(&state).unwrap();
        fs::create_dir_all(&spool).unwrap();
        fs::create_dir_all(root.join("controller/spool/inbox")).unwrap();
        fs::create_dir_all(root.join("controller/spool/outbox")).unwrap();
        fs::create_dir_all(&staging).unwrap();
        fs::create_dir_all(&results).unwrap();
        fs::write(state.join("radio-state.json"), b"state").unwrap();
        fs::write(
            spool.join(format!("{}.json", "c".repeat(64))),
            b"ciphertext",
        )
        .unwrap();
        fs::write(staging.join("d".repeat(32)), b"attachment").unwrap();
        fs::write(results.join("e".repeat(64)), b"result").unwrap();
    }

    #[test]
    fn unchanged_authorized_uninstall_revokes_before_owned_file_removal() {
        let root = TestRoot::new();
        owned_tree(&root.0);
        let inventory = RadioUninstallInventory::inspect(&root.0, scope()).unwrap();
        let preview = inventory.preview().clone();
        assert_eq!(preview.provider_credentials_to_revoke, 2);
        assert_eq!(preview.content_keys_to_destroy, 1);
        let order = RefCell::new(Vec::new());
        inventory
            .apply(
                &preview.destructive_authorization_id,
                || {
                    order.borrow_mut().push("autostart");
                    Ok(())
                },
                || {
                    order.borrow_mut().push("provider-credentials");
                    Ok(())
                },
                || {
                    order.borrow_mut().push("content-key");
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(
            order.into_inner(),
            ["autostart", "provider-credentials", "content-key"]
        );
        assert!(!root.0.exists());
    }

    #[test]
    fn changed_or_unowned_inventory_fails_before_credential_revocation() {
        let root = TestRoot::new();
        owned_tree(&root.0);
        let inventory = RadioUninstallInventory::inspect(&root.0, scope()).unwrap();
        let authorization = inventory.preview().destructive_authorization_id.clone();
        fs::write(root.0.join("controller/state/radio-state.json"), b"changed").unwrap();
        let called = RefCell::new(false);
        let error = inventory
            .apply(
                &authorization,
                || {
                    *called.borrow_mut() = true;
                    Ok(())
                },
                || Ok(()),
                || Ok(()),
            )
            .unwrap_err();
        assert_eq!(error.code, RadioErrorCode::Authority);
        assert!(!*called.borrow());
        assert!(root.0.exists());

        fs::write(root.0.join("foreign.txt"), b"unowned").unwrap();
        assert!(RadioUninstallInventory::inspect(&root.0, scope()).is_err());
        assert_eq!(fs::read(root.0.join("foreign.txt")).unwrap(), b"unowned");
    }

    #[test]
    fn credential_failure_preserves_all_owned_state() {
        let root = TestRoot::new();
        owned_tree(&root.0);
        let inventory = RadioUninstallInventory::inspect(&root.0, scope()).unwrap();
        let authorization = inventory.preview().destructive_authorization_id.clone();
        let error = inventory
            .apply(
                &authorization,
                || Ok(()),
                || {
                    Err(RadioError::new(
                        RadioErrorCode::ProviderUnauthorized,
                        false,
                        "test credential failure",
                    ))
                },
                || Ok(()),
            )
            .unwrap_err();
        assert_eq!(error.code, RadioErrorCode::ProviderUnauthorized);
        assert!(root.0.join("setup.json").exists());
        assert!(root.0.join("controller/state/radio-state.json").exists());
    }
}
