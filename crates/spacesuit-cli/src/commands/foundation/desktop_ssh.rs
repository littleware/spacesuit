use std::{
    env,
    ffi::OsString,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    time::Duration,
};

use base64::{Engine as _, engine::general_purpose};
use serde::{Deserialize, Serialize};
use spacesuit_core::{
    environment::EnvironmentInstanceId,
    host_control::HostControlError,
    process::{
        CancellationToken, NativeCommand, NativeProcessTermination, SupervisedTermination,
        SupervisionLimits,
    },
};
use spacesuit_provider_docker::{DockerDesktopSshEndpoint, DockerDesktopSshReady};

use crate::commands::CommandError;

use super::ssh_connect::ConnectionSelector;

const INCLUDE_LINE: &str = "Include ~/.ssh/spacesuit/*.conf";
const MAX_SSH_CONFIG_BYTES: u64 = 1024 * 1024;
const MAX_PUBLIC_KEY_BYTES: u64 = 1024;
const MAX_PRIVATE_KEY_BYTES: u64 = 16 * 1024;
const CONNECTION_PREFIX: &str = "# Spacesuit SSH connection: ";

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

    pub(super) fn endpoint(&self) -> &DockerDesktopSshEndpoint {
        &self.endpoint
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
    if environment_instance.is_default() {
        (project.to_owned(), format!("spacesuit-{project}"))
    } else {
        (
            environment_id.to_string(),
            format!("spacesuit-{project}-{}", environment_instance.as_str()),
        )
    }
}

pub(super) fn register(
    identity: &DesktopSshIdentity,
    ready: DockerDesktopSshReady,
    selector: Option<&ConnectionSelector>,
) -> Result<DesktopSshRegistration, CommandError> {
    let alias = identity.host_alias.clone();
    let known_hosts = identity
        .directory
        .join(format!("{}.known_hosts", identity.key_id));
    let registration = identity.directory.join(format!("{}.conf", identity.key_id));
    let previous = read_regular_file(&registration, MAX_SSH_CONFIG_BYTES)?;
    let retained_selector = previous
        .as_deref()
        .map(read_selector)
        .transpose()?
        .flatten();
    let selector = selector.or(retained_selector.as_ref());
    if selector.is_some_and(|selector| selector_alias(selector) != alias) {
        return Err(
            HostControlError::invalid("the SSH connection selector names another alias").into(),
        );
    }
    let connection = match selector {
        Some(selector) => format!("{CONNECTION_PREFIX}{}\n", selector.encode()?,),
        None => String::new(),
    };
    let proxy = match selector {
        Some(selector) => format!(
            "  ProxyCommand {} __ssh-connect --selector {}\n",
            quote_executable(
                &env::current_exe().map_err(|_| ssh_io("native executable discovery"))?
            )?,
            selector.encode()?,
        ),
        None => String::new(),
    };
    let known_host = format!("{alias} {}\n", ready.host_public_key);
    replace_file(&known_hosts, known_host.as_bytes(), Some(0o600))?;
    let configuration = format!(
        "{connection}Host {alias}\n  HostName {}\n  Port {}\n  User {}\n  HostKeyAlias {alias}\n{proxy}  IdentityFile ~/.ssh/spacesuit/{}.key\n  IdentitiesOnly yes\n  IdentityAgent none\n  PreferredAuthentications publickey\n  PasswordAuthentication no\n  KbdInteractiveAuthentication no\n  BatchMode yes\n  StrictHostKeyChecking yes\n  UserKnownHostsFile ~/.ssh/spacesuit/{}.known_hosts\n  UpdateHostKeys no\n  RequestTTY no\n  ConnectTimeout 60\n",
        ready.endpoint.host_address,
        ready.endpoint.host_port,
        ready.endpoint.runtime_user,
        identity.key_id,
        identity.key_id,
    );
    replace_file(&registration, configuration.as_bytes(), Some(0o600))?;
    verify_connection(&alias, &ready.endpoint)?;
    Ok(DesktopSshRegistration {
        host_alias: alias,
        endpoint: ready.endpoint,
    })
}

pub(super) fn verify_connection(
    alias: &str,
    endpoint: &DockerDesktopSshEndpoint,
) -> Result<(), CommandError> {
    super::ssh_connect::socket_address(endpoint)?;
    let ssh = find_ssh_program("ssh")?;
    let outcome = ssh_command(&ssh)
        .args([
            "-T",
            "-o",
            "BatchMode=yes",
            "-o",
            "ProxyCommand=none",
            "-o",
            "ProxyJump=none",
            "-o",
            &format!("HostName={}", endpoint.host_address),
            "-p",
            &endpoint.host_port.to_string(),
            "-o",
            &format!("HostKeyAlias={alias}"),
            "-o",
            "StrictHostKeyChecking=yes",
            "-o",
            "ConnectionAttempts=1",
            "-o",
            "ConnectTimeout=10",
            "-o",
            "ControlMaster=no",
            "-o",
            "ControlPath=none",
            "-o",
            "ClearAllForwardings=yes",
            "-o",
            "PermitLocalCommand=no",
            alias,
            "codex app-server proxy </dev/null >/dev/null && printf spacesuit-ssh-ready",
        ])
        .run_supervised(
            None,
            SupervisionLimits::new(4096, 4096, Duration::from_secs(15))?,
            CancellationToken::default(),
        )?;
    if outcome.termination != SupervisedTermination::Natural
        || outcome.process != (NativeProcessTermination::Exit { exit_code: 0 })
        || outcome.stdout != b"spacesuit-ssh-ready"
    {
        return Err(HostControlError::invalid(
            "Desktop SSH authentication or execution failed; the environment is not ready for SSH clients",
        )
        .into());
    }
    Ok(())
}

pub(super) fn selector_alias(selector: &ConnectionSelector) -> String {
    identity_names(
        selector.project_id.as_str(),
        &selector.session,
        &selector.environment_id,
    )
    .1
}

pub(super) fn saved_endpoint(
    selector: &ConnectionSelector,
) -> Result<Option<DockerDesktopSshEndpoint>, CommandError> {
    let (key_id, _) = identity_names(
        selector.project_id.as_str(),
        &selector.session,
        &selector.environment_id,
    );
    let home = dirs::home_dir()
        .ok_or_else(|| HostControlError::invalid("the native user home is unavailable"))?;
    let path = home.join(".ssh/spacesuit").join(format!("{key_id}.conf"));
    let Some(bytes) = read_regular_file(&path, MAX_SSH_CONFIG_BYTES)? else {
        return Ok(None);
    };
    if read_selector(&bytes)?.as_ref() != Some(selector) {
        return Err(HostControlError::invalid(
            "the SSH registration changed; reconnect using its current alias",
        )
        .into());
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| ssh_io("SSH configuration decoding"))?;
    let field = |key: &str| -> Result<&str, CommandError> {
        let mut values = text
            .lines()
            .filter_map(|line| line.trim().strip_prefix(key));
        let value = values.next().ok_or_else(|| ssh_io("SSH endpoint field"))?;
        if values.next().is_some() {
            return Err(ssh_io("duplicate SSH endpoint field").into());
        }
        Ok(value.trim())
    };
    Ok(Some(DockerDesktopSshEndpoint {
        host_address: field("HostName ")?.to_owned(),
        host_port: field("Port ")?
            .parse()
            .map_err(|_| ssh_io("SSH endpoint port"))?,
        runtime_user: spacesuit_core::host_control::Id::new(field("User ")?)?,
    }))
}

fn read_selector(bytes: &[u8]) -> Result<Option<ConnectionSelector>, CommandError> {
    let text = std::str::from_utf8(bytes).map_err(|_| ssh_io("SSH configuration decoding"))?;
    let mut encoded = text
        .lines()
        .filter_map(|line| line.strip_prefix(CONNECTION_PREFIX));
    let selector = encoded.next().map(ConnectionSelector::decode).transpose()?;
    if encoded.next().is_some() {
        return Err(
            HostControlError::invalid("the SSH registration contains multiple selectors").into(),
        );
    }
    Ok(selector)
}

fn quote_executable(path: &Path) -> Result<String, CommandError> {
    let text = path
        .to_str()
        .filter(|text| !text.contains(['\r', '\n', '\0']))
        .ok_or_else(|| HostControlError::invalid("the native SSH helper path is invalid"))?;
    let text = if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text.replace('\\', "\\\\")
            .replace('$', "\\$")
            .replace('`', "\\`")
    };
    Ok(format!(
        "\"{}\"",
        text.replace('"', "\\\"").replace('%', "%%")
    ))
}

fn ensure_key_pair(
    private_key: &Path,
    public_key: &Path,
    project: &str,
) -> Result<String, CommandError> {
    let keygen = find_ssh_program("ssh-keygen")?;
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
    let outcome = ssh_command(&keygen)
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
    let outcome = ssh_command(executable)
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

pub(super) fn ssh_command(executable: &Path) -> NativeCommand {
    let mut command = NativeCommand::new(executable.as_os_str())
        .expect("the discovered native client helper has a nonempty path");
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

fn find_ssh_program(program: &str) -> Result<PathBuf, CommandError> {
    let path = env::var_os("PATH")
        .ok_or_else(|| HostControlError::invalid("native PATH is unavailable"))?;
    let names = if cfg!(windows) {
        vec![format!("{program}.exe"), program.to_owned()]
    } else {
        vec![program.to_owned()]
    };
    for directory in env::split_paths(&path) {
        for name in &names {
            let candidate = directory.join(name);
            if let Ok(candidate) = candidate.canonicalize()
                && candidate.is_file()
            {
                return Ok(candidate);
            }
        }
    }
    Err(HostControlError::invalid(format!(
        "OpenSSH {program} was not found on PATH; install the native OpenSSH client before launching Desktop SSH",
    ))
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

pub(super) fn replace_file(
    path: &Path,
    contents: &[u8],
    unix_mode: Option<u32>,
) -> Result<(), CommandError> {
    if let Some(metadata) = optional_metadata(path)?
        && (!metadata.is_file() || metadata.file_type().is_symlink())
    {
        return Err(HostControlError::invalid("an SSH target is not a regular file").into());
    }
    let suffix = random_suffix()?;
    let stage = path.with_extension(format!("spacesuit-new-{suffix}"));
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
    // The stage is on the same filesystem. Rename replaces the destination
    // on both supported hosts without a gap where the prior file is missing.
    if fs::rename(&stage, path).is_err() {
        let _ = fs::remove_file(&stage);
        return Err(ssh_io("SSH file publish").into());
    }
    Ok(())
}

pub(super) fn ensure_directory(path: &Path, private: bool) -> Result<(), CommandError> {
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

pub(super) fn read_regular_file(
    path: &Path,
    maximum: u64,
) -> Result<Option<Vec<u8>>, CommandError> {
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

pub(super) fn regular_file(path: &Path, maximum: u64) -> Result<bool, CommandError> {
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
    fn default_ssh_names_are_readable_and_named_instances_are_disjoint() {
        let project = "project-a";
        let default = identity_names(
            project,
            &EnvironmentInstanceId::default(),
            &Id::new("env-default").unwrap(),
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
            default,
            ("project-a".to_owned(), "spacesuit-project-a".to_owned())
        );
        assert_ne!(default, isolated);
        assert_ne!(isolated, other);
        assert_eq!(isolated.0, "env-review-a");
        assert_eq!(isolated.1, "spacesuit-project-a-review-a");
    }
}
