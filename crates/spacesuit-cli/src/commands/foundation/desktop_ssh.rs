use std::{
    env,
    ffi::OsString,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

use base64::{Engine as _, engine::general_purpose};
use serde::{Deserialize, Serialize};
use spacesuit_core::{
    environment::EnvironmentInstanceId, host_control::HostControlError, process::NativeCommand,
};
use spacesuit_provider_docker::{DockerDesktopSshEndpoint, DockerDesktopSshReady};

use crate::commands::CommandError;

const INCLUDE_LINE: &str = "Include ~/.ssh/spacesuit/*.conf";
const MAX_SSH_CONFIG_BYTES: u64 = 1024 * 1024;
const MAX_PUBLIC_KEY_BYTES: u64 = 1024;
const MAX_PRIVATE_KEY_BYTES: u64 = 16 * 1024;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct DesktopSshRegistration {
    host_alias: String,
    endpoint: DockerDesktopSshEndpoint,
}

impl DesktopSshRegistration {
    pub(crate) fn host_alias(&self) -> &str {
        &self.host_alias
    }
}

pub(crate) struct DesktopSshIdentity {
    key_id: String,
    host_alias: String,
    directory: PathBuf,
    public_key: Vec<u8>,
}

impl DesktopSshIdentity {
    pub(crate) fn public_key(&self) -> &[u8] {
        &self.public_key
    }
}

pub(crate) fn prepare_identity(
    project: &str,
    environment_instance: &EnvironmentInstanceId,
    environment_id: &spacesuit_core::host_control::Id,
) -> Result<DesktopSshIdentity, CommandError> {
    if project.is_empty()
        || project.len() > 64
        || !project
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    {
        return Err(HostControlError::invalid("the Desktop SSH project name is invalid").into());
    }
    let home = dirs::home_dir()
        .ok_or_else(|| HostControlError::invalid("the native user home is unavailable"))?;
    let ssh = home.join(".ssh");
    ensure_directory(&ssh, false)?;
    let directory = ssh.join("spacesuit");
    ensure_directory(&directory, true)?;
    ensure_include(&ssh.join("config"))?;

    let (key_id, host_alias) = identity_names(project, environment_instance, environment_id);
    let private_key = directory.join(format!("{key_id}.key"));
    let public_key_path = directory.join(format!("{key_id}.key.pub"));
    let public_key = ensure_key_pair(&private_key, &public_key_path, &key_id)?;
    Ok(DesktopSshIdentity {
        key_id,
        host_alias,
        directory,
        public_key: format!("{public_key}\n").into_bytes(),
    })
}

fn identity_names(
    project: &str,
    environment_instance: &EnvironmentInstanceId,
    environment_id: &spacesuit_core::host_control::Id,
) -> (String, String) {
    if environment_instance.is_primary() {
        (project.to_owned(), format!("spacesuit-{project}"))
    } else {
        (
            environment_id.to_string(),
            format!("spacesuit-{project}-{}", environment_instance.as_str()),
        )
    }
}

pub(crate) fn register(
    identity: &DesktopSshIdentity,
    ready: DockerDesktopSshReady,
) -> Result<DesktopSshRegistration, CommandError> {
    let alias = identity.host_alias.clone();
    let known_hosts = identity
        .directory
        .join(format!("{}.known_hosts", identity.key_id));
    let registration = identity.directory.join(format!("{}.conf", identity.key_id));
    let known_host = format!(
        "[{}]:{} {}\n",
        ready.endpoint.host_address, ready.endpoint.host_port, ready.host_public_key
    );
    replace_file(&known_hosts, known_host.as_bytes(), Some(0o600))?;
    let configuration = format!(
        "Host {alias}\n  HostName {}\n  Port {}\n  User {}\n  IdentityFile ~/.ssh/spacesuit/{}.key\n  IdentitiesOnly yes\n  IdentityAgent none\n  PreferredAuthentications publickey\n  PasswordAuthentication no\n  KbdInteractiveAuthentication no\n  BatchMode yes\n  StrictHostKeyChecking yes\n  UserKnownHostsFile ~/.ssh/spacesuit/{}.known_hosts\n  UpdateHostKeys no\n  RequestTTY no\n  ConnectTimeout 10\n",
        ready.endpoint.host_address,
        ready.endpoint.host_port,
        ready.endpoint.runtime_user,
        identity.key_id,
        identity.key_id,
    );
    replace_file(&registration, configuration.as_bytes(), Some(0o600))?;
    Ok(DesktopSshRegistration {
        host_alias: alias,
        endpoint: ready.endpoint,
    })
}

fn ensure_key_pair(
    private_key: &Path,
    public_key: &Path,
    project: &str,
) -> Result<String, CommandError> {
    let keygen = find_ssh_keygen()?;
    let existing_public = read_regular_file(public_key, MAX_PUBLIC_KEY_BYTES)?
        .and_then(|bytes| normalize_ed25519_public_key(&bytes));
    let existing_private = regular_file(private_key, MAX_PRIVATE_KEY_BYTES)?;
    if existing_private
        && let Some(public) = existing_public
        && derive_public_key(&keygen, private_key)?.as_deref() == Some(public.as_str())
    {
        return Ok(public);
    }
    remove_owned_file(private_key)?;
    remove_owned_file(public_key)?;

    let suffix = random_suffix()?;
    let stage = private_key.with_extension(format!("key.new-{suffix}"));
    let stage_public = PathBuf::from(format!("{}.pub", stage.display()));
    let outcome = keygen_command(&keygen)
        .args([
            OsString::from("-q"),
            OsString::from("-t"),
            OsString::from("ed25519"),
            OsString::from("-N"),
            OsString::new(),
            OsString::from("-C"),
            OsString::from(format!("spacesuit-{project}")),
            OsString::from("-f"),
            stage.as_os_str().to_owned(),
        ])
        .run()?;
    if outcome.exit_code != Some(0) || outcome.stdout_truncated || outcome.stderr_truncated {
        let _ = remove_owned_file(&stage);
        let _ = remove_owned_file(&stage_public);
        return Err(HostControlError::invalid(
            "the dedicated Desktop SSH key could not be generated",
        )
        .into());
    }
    let generated = read_regular_file(&stage_public, MAX_PUBLIC_KEY_BYTES)?
        .and_then(|bytes| normalize_ed25519_public_key(&bytes))
        .ok_or_else(|| HostControlError::invalid("the generated Desktop SSH key is invalid"))?;
    set_private_permissions(&stage, 0o600)?;
    set_private_permissions(&stage_public, 0o644)?;
    fs::rename(&stage, private_key).map_err(|_| ssh_io("Desktop SSH private-key publish"))?;
    if fs::rename(&stage_public, public_key).is_err() {
        let _ = remove_owned_file(private_key);
        let _ = remove_owned_file(&stage_public);
        return Err(ssh_io("Desktop SSH public-key publish").into());
    }
    Ok(generated)
}

fn derive_public_key(
    executable: &Path,
    private_key: &Path,
) -> Result<Option<String>, CommandError> {
    let outcome = keygen_command(executable)
        .args([
            OsString::from("-y"),
            OsString::from("-f"),
            private_key.as_os_str().to_owned(),
        ])
        .run()?;
    if outcome.exit_code != Some(0)
        || outcome.stdout_truncated
        || outcome.stderr_truncated
        || outcome.stdout.len() > MAX_PUBLIC_KEY_BYTES as usize
    {
        return Ok(None);
    }
    Ok(normalize_ed25519_public_key(&outcome.stdout))
}

fn keygen_command(executable: &Path) -> NativeCommand {
    let mut command = NativeCommand::new(executable.as_os_str())
        .expect("the discovered SSH key generator has a nonempty path");
    for name in [
        "PATH",
        "PATHEXT",
        "SystemRoot",
        "WINDIR",
        "HOME",
        "USERPROFILE",
        "TEMP",
        "TMP",
        "ProgramData",
    ] {
        if let Some(value) = env::var_os(name) {
            command = command.env(name, value);
        }
    }
    command
}

fn find_ssh_keygen() -> Result<PathBuf, CommandError> {
    let path = env::var_os("PATH")
        .ok_or_else(|| HostControlError::invalid("native PATH is unavailable"))?;
    let names: &[&str] = if cfg!(windows) {
        &["ssh-keygen.exe", "ssh-keygen"]
    } else {
        &["ssh-keygen"]
    };
    for directory in env::split_paths(&path) {
        for name in names {
            let candidate = directory.join(name);
            if let Ok(candidate) = candidate.canonicalize()
                && candidate.is_file()
            {
                return Ok(candidate);
            }
        }
    }
    Err(HostControlError::invalid(
        "OpenSSH ssh-keygen was not found on PATH; install the native OpenSSH client before launching Desktop SSH",
    )
    .into())
}

fn ensure_include(config: &Path) -> Result<(), CommandError> {
    let existing = read_regular_file(config, MAX_SSH_CONFIG_BYTES)?.unwrap_or_default();
    let text = std::str::from_utf8(&existing)
        .map_err(|_| HostControlError::invalid("the native SSH config is not UTF-8"))?;
    if text.lines().any(|line| line.trim() == INCLUDE_LINE) {
        return Ok(());
    }
    let mut updated = String::with_capacity(INCLUDE_LINE.len() + existing.len() + 3);
    updated.push_str(INCLUDE_LINE);
    updated.push_str("\n\n");
    updated.push_str(text);
    replace_file(config, updated.as_bytes(), Some(0o600))
}

fn replace_file(path: &Path, contents: &[u8], unix_mode: Option<u32>) -> Result<(), CommandError> {
    if let Some(metadata) = optional_metadata(path)?
        && (!metadata.is_file() || metadata.file_type().is_symlink())
    {
        return Err(HostControlError::invalid("an SSH target is not a regular file").into());
    }
    let suffix = random_suffix()?;
    let stage = path.with_extension(format!("spacesuit-new-{suffix}"));
    let backup = path.with_extension(format!("spacesuit-backup-{suffix}"));
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&stage)
        .map_err(|_| ssh_io("SSH staging file creation"))?;
    file.write_all(contents)
        .and_then(|()| file.sync_all())
        .map_err(|_| ssh_io("SSH staging file write"))?;
    drop(file);
    if let Some(mode) = unix_mode {
        set_private_permissions(&stage, mode)?;
    }
    let existed = path.exists();
    if existed {
        fs::rename(path, &backup).map_err(|_| ssh_io("SSH file backup"))?;
    }
    if fs::rename(&stage, path).is_err() {
        if existed {
            let _ = fs::rename(&backup, path);
        }
        let _ = fs::remove_file(&stage);
        return Err(ssh_io("SSH file publish").into());
    }
    if existed {
        fs::remove_file(&backup).map_err(|_| ssh_io("SSH file backup cleanup"))?;
    }
    Ok(())
}

fn ensure_directory(path: &Path, private: bool) -> Result<(), CommandError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {}
        Ok(_) => return Err(HostControlError::invalid("an SSH directory path is unsafe").into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir_all(path).map_err(|_| ssh_io("SSH directory creation"))?
        }
        Err(_) => return Err(ssh_io("SSH directory inspection").into()),
    }
    if private {
        set_private_permissions(path, 0o700)?;
    }
    Ok(())
}

fn read_regular_file(path: &Path, maximum: u64) -> Result<Option<Vec<u8>>, CommandError> {
    let Some(metadata) = optional_metadata(path)? else {
        return Ok(None);
    };
    if !metadata.is_file() || metadata.file_type().is_symlink() || metadata.len() > maximum {
        return Err(HostControlError::invalid("an SSH file is unsafe or oversized").into());
    }
    fs::read(path)
        .map(Some)
        .map_err(|_| ssh_io("SSH file read").into())
}

fn regular_file(path: &Path, maximum: u64) -> Result<bool, CommandError> {
    let Some(metadata) = optional_metadata(path)? else {
        return Ok(false);
    };
    if !metadata.is_file() || metadata.file_type().is_symlink() || metadata.len() > maximum {
        return Err(HostControlError::invalid("an SSH key file is unsafe or oversized").into());
    }
    Ok(true)
}

fn remove_owned_file(path: &Path) -> Result<(), CommandError> {
    let Some(metadata) = optional_metadata(path)? else {
        return Ok(());
    };
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err(HostControlError::invalid("an owned SSH path is not a regular file").into());
    }
    fs::remove_file(path).map_err(|_| ssh_io("SSH file removal").into())
}

fn optional_metadata(path: &Path) -> Result<Option<fs::Metadata>, CommandError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(Some(metadata)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(ssh_io("SSH path inspection").into()),
    }
}

fn normalize_ed25519_public_key(bytes: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(bytes).ok()?.trim();
    if text.is_empty()
        || text.len() > MAX_PUBLIC_KEY_BYTES as usize
        || text.chars().any(char::is_control)
    {
        return None;
    }
    let mut fields = text.split_ascii_whitespace();
    if fields.next()? != "ssh-ed25519" {
        return None;
    }
    let encoded = fields.next()?;
    let decoded = general_purpose::STANDARD.decode(encoded).ok()?;
    let exact = decoded.len() == 51
        && decoded.get(..4) == Some(&[0, 0, 0, 11])
        && decoded.get(4..15) == Some(b"ssh-ed25519")
        && decoded.get(15..19) == Some(&[0, 0, 0, 32]);
    exact.then(|| format!("ssh-ed25519 {encoded}"))
}

fn random_suffix() -> Result<String, CommandError> {
    let mut bytes = [0_u8; 8];
    getrandom::getrandom(&mut bytes)
        .map_err(|_| HostControlError::invalid("secure SSH staging randomness is unavailable"))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn ssh_io(action: &str) -> HostControlError {
    HostControlError::invalid(format!("{action} failed"))
}

#[cfg(unix)]
fn set_private_permissions(path: &Path, mode: u32) -> Result<(), CommandError> {
    use std::os::unix::fs::PermissionsExt as _;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
        .map_err(|_| ssh_io("SSH file permissions"))?;
    Ok(())
}

#[cfg(not(unix))]
fn set_private_permissions(_path: &Path, _mode: u32) -> Result<(), CommandError> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use spacesuit_core::{environment::EnvironmentInstanceId, host_control::Id};

    use super::identity_names;

    #[test]
    fn primary_ssh_names_remain_compatible_and_named_instances_are_disjoint() {
        let project = "project-a";
        let primary = identity_names(
            project,
            &EnvironmentInstanceId::default(),
            &Id::new("env-primary").unwrap(),
        );
        let isolated = identity_names(
            project,
            &EnvironmentInstanceId::new("review-a").unwrap(),
            &Id::new("env-review-a").unwrap(),
        );
        let other = identity_names(
            project,
            &EnvironmentInstanceId::new("review-b").unwrap(),
            &Id::new("env-review-b").unwrap(),
        );

        assert_eq!(
            primary,
            ("project-a".to_owned(), "spacesuit-project-a".to_owned())
        );
        assert_ne!(primary, isolated);
        assert_ne!(isolated, other);
        assert_eq!(isolated.0, "env-review-a");
        assert_eq!(isolated.1, "spacesuit-project-a-review-a");
    }
}
