use std::{
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStderr, ChildStdin, ChildStdout},
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use spacesuit_core::process::NativeCommand;

use crate::{HubEnvironmentSessionRoute, RadioError, RadioErrorCode, RadioId};

const SSH: &str = "/usr/bin/ssh";
const SSH_KEYGEN: &str = "/usr/bin/ssh-keygen";
const MAX_PUBLIC_KEY_BYTES: u64 = 8 * 1024;
const MAX_STDERR_BYTES: usize = 64 * 1024;

/// Hub-owned SSH identity and pinned host key for one environment session.
/// The private key never leaves this store or crosses the admin protocol.
pub struct HubSshCredentialStore {
    root: PathBuf,
}

impl HubSshCredentialStore {
    pub fn open(secrets_root: impl Into<PathBuf>) -> Result<Self, RadioError> {
        let root = secrets_root.into().join("environment-ssh");
        ensure_private_directory(&root)?;
        Ok(Self { root })
    }

    /// Recover the public half, or allocate the exact replacement for lost
    /// private material. Retained identities are never silently regenerated.
    pub fn prepare_identity(
        &self,
        credential_ref: &RadioId,
        retained: bool,
    ) -> Result<(RadioId, String), RadioError> {
        if let Some(public_key) = self.recover_identity(credential_ref)? {
            return Ok((credential_ref.clone(), public_key));
        }
        let replacement = if retained || self.directory(credential_ref).exists() {
            crate::environment_credential_replacement_ref(credential_ref)?
        } else {
            credential_ref.clone()
        };
        let public_key = self.ensure_identity(&replacement)?;
        Ok((replacement, public_key))
    }

    pub(crate) fn recover_identity(
        &self,
        credential_ref: &RadioId,
    ) -> Result<Option<String>, RadioError> {
        let directory = self.directory(credential_ref);
        match fs::symlink_metadata(&directory) {
            Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {}
            Ok(_) => return Err(integrity("SSH identity path is unsafe")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(storage("SSH identity inspection failed")),
        }
        let private = directory.join("id_ed25519");
        match fs::symlink_metadata(&private) {
            Ok(metadata)
                if metadata.is_file()
                    && !metadata.file_type().is_symlink()
                    && metadata.len() <= 16 * 1024 => {}
            Ok(_) => return Err(integrity("SSH private key path is unsafe")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(storage("SSH private key inspection failed")),
        }
        set_mode(&private, 0o600)?;
        let outcome = NativeCommand::new(SSH_KEYGEN)
            .map_err(|_| session("OpenSSH key generator is unavailable"))?
            .args(["-y", "-P", "", "-f"])
            .arg(private.as_os_str())
            .run()
            .map_err(|_| session("SSH public key recovery failed"))?;
        if outcome.exit_code != Some(0) || outcome.stdout_truncated || outcome.stderr_truncated {
            return Ok(None);
        }
        let public_key = canonical_public_key(
            &String::from_utf8(outcome.stdout)
                .map_err(|_| integrity("SSH derived public key is invalid"))?,
        );
        let Ok(public_key) = public_key else {
            return Ok(None);
        };
        let public_path = directory.join("id_ed25519.pub");
        match fs::symlink_metadata(&public_path) {
            Ok(metadata)
                if metadata.is_file()
                    && !metadata.file_type().is_symlink()
                    && metadata.len() <= MAX_PUBLIC_KEY_BYTES => {}
            Ok(_) => return Err(integrity("SSH public key path is unsafe")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return Err(storage("SSH public key inspection failed")),
        }
        if self.read_public_key(&directory).as_ref().ok() != Some(&public_key) {
            replace_private_file(&public_path, format!("{public_key}\n").as_bytes())?;
        }
        Ok(Some(public_key))
    }

    /// Create the client identity once and return only its public key.
    pub fn ensure_identity(&self, credential_ref: &RadioId) -> Result<String, RadioError> {
        let public_key = self.ensure_identity_files(credential_ref)?;
        let directory = self.directory(credential_ref);
        // A creation can be dispatched as soon as its Hub record commits.
        // Persist the key and directory entries before returning its public half,
        // including a retry after an earlier publication/sync interruption.
        for path in [
            exact_regular_file(&directory.join("id_ed25519"), Some(16 * 1024))?,
            exact_regular_file(
                &directory.join("id_ed25519.pub"),
                Some(MAX_PUBLIC_KEY_BYTES),
            )?,
            directory,
            self.root.clone(),
            self.root
                .parent()
                .ok_or_else(|| storage("SSH store parent is missing"))?
                .to_owned(),
        ] {
            fs::File::open(path)
                .and_then(|file| file.sync_all())
                .map_err(|_| storage("SSH identity persistence failed"))?;
        }
        Ok(public_key)
    }

    fn ensure_identity_files(&self, credential_ref: &RadioId) -> Result<String, RadioError> {
        let directory = self.directory(credential_ref);
        self.remove_identity_stage(credential_ref)?;
        if fs::symlink_metadata(&directory).is_ok() {
            return self.recover_identity(credential_ref)?.ok_or_else(|| {
                RadioError::new(
                    RadioErrorCode::KeyMissing,
                    false,
                    "retained SSH private key requires replacement",
                )
            });
        }

        let stage = self.staging_directory(credential_ref);
        fs::create_dir(&stage).map_err(|_| storage("SSH identity staging failed"))?;
        let result = (|| {
            set_mode(&stage, 0o700)?;
            let private_key = stage.join("id_ed25519");
            let outcome = NativeCommand::new(SSH_KEYGEN)
                .map_err(|_| session("OpenSSH key generator is unavailable"))?
                .args([
                    "-q",
                    "-t",
                    "ed25519",
                    "-N",
                    "",
                    "-C",
                    &format!("spacesuit-radio:{}", credential_ref.as_str()),
                    "-f",
                ])
                .arg(private_key.as_os_str())
                .run()
                .map_err(|_| session("OpenSSH key generation failed"))?;
            if outcome.exit_code != Some(0) || outcome.stdout_truncated || outcome.stderr_truncated
            {
                return Err(session("OpenSSH key generation failed"));
            }
            set_mode(&private_key, 0o600)?;
            set_mode(&private_key.with_extension("pub"), 0o600)?;
            let public_key = self.read_public_key(&stage)?;
            match fs::rename(&stage, &directory) {
                Ok(()) => Ok(public_key),
                Err(_) if directory.exists() => self.read_public_key(&directory),
                Err(_) => Err(storage("SSH identity publication failed")),
            }
        })();
        let cleanup = self.remove_identity_stage(credential_ref);
        match (result, cleanup) {
            (_, Err(error)) => Err(error),
            (result, Ok(())) => result,
        }
    }

    /// Pin the host key returned by the trusted runtime provider after SSH is
    /// started. Exact retries and repair of an empty interrupted write succeed;
    /// replacing a different pinned key fails closed.
    pub fn install_known_host(
        &self,
        credential_ref: &RadioId,
        host: &RadioId,
        port: u16,
        host_public_key: &str,
    ) -> Result<(), RadioError> {
        if port == 0 || !valid_host(host.as_str()) {
            return Err(session("environment SSH endpoint is invalid"));
        }
        let key = canonical_public_key(host_public_key)?;
        let directory = self.directory(credential_ref);
        self.read_public_key(&directory)?;
        let line = format!("[{}]:{} {}\n", host.as_str(), port, key);
        let known_hosts = directory.join("known_hosts");
        match fs::symlink_metadata(&known_hosts) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink()
                    || !metadata.is_file()
                    || metadata.len() > MAX_PUBLIC_KEY_BYTES
                {
                    return Err(integrity("SSH pinned host key path is unsafe"));
                }
                let current = fs::read(&known_hosts)
                    .map_err(|_| storage("SSH pinned host key cannot be read"))?;
                if current == line.as_bytes() {
                    return Ok(());
                }
                if !current.is_empty() {
                    return Err(conflict(
                        "SSH pinned host key conflicts with existing state",
                    ));
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return Err(storage("SSH pinned host key inspection failed")),
        }
        replace_private_file(&known_hosts, line.as_bytes())
    }

    /// Validate that both halves of the opaque credential bundle are present
    /// before an environment route is admitted.
    pub fn ensure_complete(&self, credential_ref: &RadioId) -> Result<(), RadioError> {
        let directory = self.directory(credential_ref);
        self.read_public_key(&directory)?;
        let _ = exact_regular_file(&directory.join("id_ed25519"), None)?;
        let known_hosts =
            exact_regular_file(&directory.join("known_hosts"), Some(MAX_PUBLIC_KEY_BYTES))?;
        let metadata = fs::metadata(known_hosts)
            .map_err(|_| storage("SSH pinned host key inspection failed"))?;
        if metadata.len() == 0 {
            return Err(storage("SSH pinned host key is missing"));
        }
        Ok(())
    }

    /// Remove one exact Hub-owned environment identity. Missing identities are
    /// successful retries; links and non-directory replacements fail closed.
    pub fn remove_identity(&self, credential_ref: &RadioId) -> Result<(), RadioError> {
        self.remove_identity_stage(credential_ref)?;
        let directory = self.directory(credential_ref);
        match fs::symlink_metadata(&directory) {
            Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {
                fs::remove_dir_all(directory).map_err(|_| storage("SSH identity removal failed"))
            }
            Ok(_) => Err(integrity("SSH identity path is unsafe")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err(storage("SSH identity inspection failed")),
        }
    }

    pub fn connect(
        &self,
        route: &HubEnvironmentSessionRoute,
    ) -> Result<HubSshConnection, RadioError> {
        if route.port == 0 || !valid_host(route.host.as_str()) || !valid_user(route.user.as_str()) {
            return Err(session("environment SSH route is invalid"));
        }
        let directory = self.directory(&route.credential_ref);
        let private_key = exact_regular_file(&directory.join("id_ed25519"), None)?;
        let known_hosts = exact_regular_file(&directory.join("known_hosts"), None)?;
        let target = format!("{}@{}", route.user.as_str(), route.host.as_str());
        let mut child = NativeCommand::new(SSH)
            .map_err(|_| session("OpenSSH client is unavailable"))?
            .args(ssh_arguments(
                route.port,
                &private_key,
                &known_hosts,
                &target,
            ))
            .spawn_piped()
            .map_err(|_| session("environment SSH connection failed"))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| session("environment SSH stdin is unavailable"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| session("environment SSH stdout is unavailable"))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| session("environment SSH stderr is unavailable"))?;
        let guard = Arc::new(SshChildGuard::new(child, stderr));
        Ok(HubSshConnection {
            reader: HubSshReader {
                inner: stdout,
                guard: Arc::clone(&guard),
            },
            writer: HubSshWriter {
                inner: stdin,
                guard,
            },
        })
    }

    fn directory(&self, credential_ref: &RadioId) -> PathBuf {
        self.root.join(credential_ref.as_str())
    }

    fn staging_directory(&self, credential_ref: &RadioId) -> PathBuf {
        self.root
            .join(format!(".{}.stage", credential_ref.as_str()))
    }

    fn remove_identity_stage(&self, credential_ref: &RadioId) -> Result<(), RadioError> {
        let stage = self.staging_directory(credential_ref);
        match fs::symlink_metadata(&stage) {
            Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {
                fs::remove_dir_all(stage)
                    .map_err(|_| storage("SSH identity staging cleanup failed"))
            }
            Ok(_) => Err(integrity("SSH identity staging path is unsafe")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err(storage("SSH identity staging inspection failed")),
        }
    }

    fn read_public_key(&self, directory: &Path) -> Result<String, RadioError> {
        let path = exact_regular_file(
            &directory.join("id_ed25519.pub"),
            Some(MAX_PUBLIC_KEY_BYTES),
        )?;
        let value = fs::read_to_string(path).map_err(|_| storage("SSH public key read failed"))?;
        canonical_public_key(&value)
    }
}

pub struct HubSshConnection {
    pub reader: HubSshReader,
    pub writer: HubSshWriter,
}

pub struct HubSshReader {
    inner: ChildStdout,
    guard: Arc<SshChildGuard>,
}

impl Read for HubSshReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let _keep_alive = &self.guard;
        self.inner.read(buffer)
    }
}

pub struct HubSshWriter {
    inner: ChildStdin,
    guard: Arc<SshChildGuard>,
}

impl Write for HubSshWriter {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let _keep_alive = &self.guard;
        self.inner.write(buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

struct SshChildGuard {
    child: Mutex<Option<Child>>,
    stderr: Mutex<Option<JoinHandle<io::Result<Vec<u8>>>>>,
}

impl SshChildGuard {
    fn new(child: Child, stderr: ChildStderr) -> Self {
        Self {
            child: Mutex::new(Some(child)),
            stderr: Mutex::new(Some(thread::spawn(move || drain_stderr(stderr)))),
        }
    }
}

impl Drop for SshChildGuard {
    fn drop(&mut self) {
        if let Ok(mut child) = self.child.lock()
            && let Some(mut child) = child.take()
        {
            if child.try_wait().ok().flatten().is_none() {
                let _ = child.kill();
            }
            let _ = child.wait();
        }
        if let Ok(mut stderr) = self.stderr.lock()
            && let Some(stderr) = stderr.take()
        {
            let _ = stderr.join();
        }
    }
}

fn ssh_arguments(port: u16, private_key: &Path, known_hosts: &Path, target: &str) -> Vec<String> {
    vec![
        "-T".into(),
        "-F".into(),
        "/dev/null".into(),
        "-p".into(),
        port.to_string(),
        "-i".into(),
        private_key.to_string_lossy().into_owned(),
        "-oBatchMode=yes".into(),
        "-oIdentitiesOnly=yes".into(),
        "-oIdentityAgent=none".into(),
        "-oStrictHostKeyChecking=yes".into(),
        format!("-oUserKnownHostsFile={}", known_hosts.to_string_lossy()),
        "-oGlobalKnownHostsFile=/dev/null".into(),
        "-oUpdateHostKeys=no".into(),
        "-oClearAllForwardings=yes".into(),
        "-oForwardAgent=no".into(),
        "-oForwardX11=no".into(),
        "-oPermitLocalCommand=no".into(),
        "-oRequestTTY=no".into(),
        "-oConnectTimeout=10".into(),
        target.into(),
    ]
}

fn canonical_public_key(value: &str) -> Result<String, RadioError> {
    let mut fields = value.split_whitespace();
    if fields.next() != Some("ssh-ed25519") {
        return Err(session("environment SSH public key type is unsupported"));
    }
    let encoded = fields
        .next()
        .ok_or_else(|| session("environment SSH public key is malformed"))?;
    if fields.next().is_some() && fields.next().is_some() {
        return Err(session("environment SSH public key is malformed"));
    }
    let decoded = STANDARD
        .decode(encoded)
        .map_err(|_| session("environment SSH public key is malformed"))?;
    let exact = decoded.len() == 51
        && decoded.get(..4) == Some(&11_u32.to_be_bytes())
        && decoded.get(4..15) == Some(b"ssh-ed25519")
        && decoded.get(15..19) == Some(&32_u32.to_be_bytes());
    if !exact {
        return Err(session("environment SSH public key is malformed"));
    }
    Ok(format!("ssh-ed25519 {encoded}"))
}

fn valid_host(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 255
        && !value.bytes().any(|byte| {
            byte.is_ascii_control() || byte.is_ascii_whitespace() || byte == b'[' || byte == b']'
        })
}

fn valid_user(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn drain_stderr(mut stderr: ChildStderr) -> io::Result<Vec<u8>> {
    let mut retained = Vec::new();
    let mut buffer = [0_u8; 4096];
    loop {
        let count = stderr.read(&mut buffer)?;
        if count == 0 {
            return Ok(retained);
        }
        let keep = (MAX_STDERR_BYTES - retained.len()).min(count);
        retained.extend_from_slice(&buffer[..keep]);
    }
}

fn ensure_private_directory(path: &Path) -> Result<(), RadioError> {
    if path.exists() {
        let metadata = fs::symlink_metadata(path)
            .map_err(|_| storage("SSH credential directory inspection failed"))?;
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Err(storage("SSH credential directory is unsafe"));
        }
    } else {
        fs::create_dir(path).map_err(|_| storage("SSH credential directory creation failed"))?;
    }
    set_mode(path, 0o700)
}

fn exact_regular_file(path: &Path, maximum: Option<u64>) -> Result<PathBuf, RadioError> {
    let metadata =
        fs::symlink_metadata(path).map_err(|_| storage("SSH credential file is missing"))?;
    if metadata.file_type().is_symlink()
        || !metadata.is_file()
        || maximum.is_some_and(|maximum| metadata.len() > maximum)
    {
        return Err(storage("SSH credential file is unsafe"));
    }
    Ok(path.to_owned())
}

fn replace_private_file(path: &Path, bytes: &[u8]) -> Result<(), RadioError> {
    let parent = path
        .parent()
        .ok_or_else(|| storage("SSH file path has no parent"))?;
    let stage = path.with_extension("stage");
    match fs::symlink_metadata(&stage) {
        Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => {
            fs::remove_file(&stage)
                .map_err(|_| storage("SSH stale staging file removal failed"))?;
        }
        Ok(_) => return Err(storage("SSH staging path is unsafe")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(storage("SSH staging path inspection failed")),
    }
    let outcome = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&stage)
            .map_err(|_| storage("SSH file staging failed"))?;
        set_mode(&stage, 0o600)?;
        file.write_all(bytes)
            .and_then(|()| file.sync_all())
            .map_err(|_| storage("SSH file staging failed"))?;
        if path.exists() {
            exact_regular_file(path, None)?;
        }
        fs::rename(&stage, path).map_err(|_| storage("SSH file publication failed"))?;
        fs::File::open(parent)
            .and_then(|directory| directory.sync_all())
            .map_err(|_| storage("SSH file publication hardening failed"))
    })();
    if outcome.is_err()
        && fs::symlink_metadata(&stage)
            .is_ok_and(|metadata| metadata.is_file() && !metadata.file_type().is_symlink())
    {
        let _ = fs::remove_file(&stage);
    }
    outcome
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> Result<(), RadioError> {
    use std::os::unix::fs::PermissionsExt as _;

    fs::set_permissions(path, fs::Permissions::from_mode(mode))
        .map_err(|_| storage("SSH credential permissions could not be restricted"))
}

fn session(message: &'static str) -> RadioError {
    RadioError::new(RadioErrorCode::DriverSession, true, message)
}

fn storage(message: &'static str) -> RadioError {
    RadioError::new(RadioErrorCode::Storage, false, message)
}

fn integrity(message: &'static str) -> RadioError {
    RadioError::new(RadioErrorCode::Integrity, false, message)
}

fn conflict(message: &'static str) -> RadioError {
    RadioError::new(RadioErrorCode::Conflict, false, message)
}

#[cfg(test)]
mod tests {
    use super::{HubSshCredentialStore, canonical_public_key, ssh_arguments};
    use crate::{RadioErrorCode, RadioId};
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use std::{fs, path::Path};

    fn public_key() -> String {
        public_key_with_byte(7)
    }

    fn public_key_with_byte(value: u8) -> String {
        let mut wire = Vec::new();
        wire.extend_from_slice(&11_u32.to_be_bytes());
        wire.extend_from_slice(b"ssh-ed25519");
        wire.extend_from_slice(&32_u32.to_be_bytes());
        wire.extend_from_slice(&[value; 32]);
        format!("ssh-ed25519 {} comment", STANDARD.encode(wire))
    }

    #[test]
    fn public_key_is_reduced_to_the_exact_supported_key() {
        let canonical = canonical_public_key(&public_key()).unwrap();
        assert!(canonical.starts_with("ssh-ed25519 "));
        assert_eq!(canonical.split_whitespace().count(), 2);
        assert!(canonical_public_key("ssh-rsa AAAA").is_err());
    }

    #[test]
    fn project_launch_repairs_public_key_and_converges_missing_private_key_replacement() {
        let root = std::env::temp_dir().join(format!(
            "spacesuit-hub-ssh-{}-identity-repair",
            std::process::id()
        ));
        fs::create_dir_all(&root).unwrap();
        let store = HubSshCredentialStore::open(&root).unwrap();
        let credential = RadioId::new("repair-credential").unwrap();
        let (original, public) = store.prepare_identity(&credential, false).unwrap();
        let private_path = store.directory(&credential).join("id_ed25519");
        let private = fs::read(&private_path).unwrap();
        fs::remove_file(store.directory(&credential).join("id_ed25519.pub")).unwrap();
        assert_eq!(
            store.prepare_identity(&credential, true).unwrap(),
            (original, public.clone())
        );
        assert_eq!(fs::read(&private_path).unwrap(), private);
        fs::remove_file(&private_path).unwrap();
        let replacement = store.prepare_identity(&credential, true).unwrap();
        assert_eq!(
            replacement.0,
            crate::environment_credential_replacement_ref(&credential).unwrap()
        );
        assert_ne!(replacement.1, public);
        assert_eq!(
            store.prepare_identity(&credential, true).unwrap(),
            replacement
        );
        assert!(store.directory(&credential).exists());
        assert!(store.directory(&replacement.0).join("id_ed25519").is_file());
        let entirely_missing = RadioId::new("lost-directory").unwrap();
        assert_ne!(
            store.prepare_identity(&entirely_missing, true).unwrap().0,
            entirely_missing
        );
        let unsafe_id = RadioId::new("unsafe-identity").unwrap();
        std::os::unix::fs::symlink(store.directory(&replacement.0), store.directory(&unsafe_id))
            .unwrap();
        assert_eq!(
            store.prepare_identity(&unsafe_id, true).unwrap_err().code,
            RadioErrorCode::Integrity
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn client_arguments_pin_identity_host_and_forwarding_policy() {
        let arguments = ssh_arguments(
            2222,
            Path::new("/secrets/id_ed25519"),
            Path::new("/secrets/known_hosts"),
            "spacesuit@environment",
        );
        for required in [
            "-oBatchMode=yes",
            "-oIdentitiesOnly=yes",
            "-oStrictHostKeyChecking=yes",
            "-oClearAllForwardings=yes",
            "-oPermitLocalCommand=no",
            "spacesuit@environment",
        ] {
            assert!(arguments.iter().any(|value| value == required));
        }
        assert!(!arguments.iter().any(|value| value == "-A" || value == "-L"));
    }

    #[cfg(unix)]
    #[test]
    fn known_host_retries_repair_empty_state_and_identity_removal_is_idempotent() {
        let root = std::env::temp_dir().join(format!(
            "spacesuit-hub-ssh-{}-known-host-retry",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let store = HubSshCredentialStore::open(&root).unwrap();
        let credential = RadioId::new("credential-1").unwrap();
        let host = RadioId::new("environment.internal").unwrap();
        let directory = store.directory(&credential);
        let original_key = store.ensure_identity(&credential).unwrap();
        let stage = store.staging_directory(&credential);
        fs::create_dir(&stage).unwrap();
        fs::write(stage.join("partial"), b"private").unwrap();
        assert_eq!(store.ensure_identity(&credential).unwrap(), original_key);
        assert!(!stage.exists());

        store
            .install_known_host(&credential, &host, 22, &public_key())
            .unwrap();
        store
            .install_known_host(&credential, &host, 22, &public_key())
            .unwrap();
        fs::write(directory.join("known_hosts"), b"").unwrap();
        fs::write(directory.join("known_hosts.stage"), b"interrupted-secret").unwrap();
        store
            .install_known_host(&credential, &host, 22, &public_key())
            .unwrap();
        assert!(!directory.join("known_hosts.stage").exists());
        assert!(
            !fs::read(directory.join("known_hosts"))
                .unwrap()
                .windows(b"interrupted-secret".len())
                .any(|window| window == b"interrupted-secret")
        );
        assert_eq!(
            store
                .install_known_host(&credential, &host, 22, &public_key_with_byte(8))
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );

        fs::create_dir(&stage).unwrap();
        fs::write(stage.join("partial"), b"private").unwrap();
        store.remove_identity(&credential).unwrap();
        assert!(!stage.exists());
        store.remove_identity(&credential).unwrap();
        assert!(!directory.exists());
        fs::remove_dir_all(&root).unwrap();
    }
}
