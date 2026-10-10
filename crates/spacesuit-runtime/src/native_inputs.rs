//! Capture selected native sources once for registration and explicit refresh.
use base64::{Engine as _, engine::general_purpose};
use serde_json::Value;
use spacesuit_core::{
    configuration::ConfigurationDocument,
    process::{
        CancellationToken, NativeCommand, NativeProcessTermination, SupervisedTermination,
        SupervisionLimits,
    },
    projections::{
        ConfiguredSecretManager, PreparedGitContext, ProjectionError, SecretBytes,
        configured_git_context_declarations, prepare_git_context_checkout,
        resolve_declared_forward_secret, resolve_declared_ssh_material,
    },
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write as _,
    path::{Path, PathBuf},
    time::Duration,
};
use zeroize::Zeroizing;

pub struct NativeConfiguredSecretManager<'a> {
    configuration: &'a ConfigurationDocument,
    cache: BTreeMap<(String, String), SecretBytes>,
}

impl<'a> NativeConfiguredSecretManager<'a> {
    pub fn new(configuration: &'a ConfigurationDocument) -> Self {
        Self {
            configuration,
            cache: BTreeMap::new(),
        }
    }
}

impl ConfiguredSecretManager for NativeConfiguredSecretManager<'_> {
    fn resolve(
        &mut self,
        manager_id: &str,
        entry_id: &str,
    ) -> Result<SecretBytes, ProjectionError> {
        let cache_key = (manager_id.to_owned(), entry_id.to_owned());
        if let Some(value) = self.cache.get(&cache_key) {
            return value.try_clone();
        }
        if manager_id == "spacesuit-configuration" {
            let Some(spacesuit_core::configuration::ConfiguredSecretValue::Literal(value)) =
                self.configuration.configured_secret(entry_id)
            else {
                return Err(ProjectionError::source(
                    "the selected configuration secret is unavailable",
                ));
            };
            let value = SecretBytes::new(value.as_bytes().to_vec())?;
            self.cache.insert(cache_key, value.try_clone()?);
            return Ok(value);
        }
        let (program, arguments): (&str, Vec<&str>) = match manager_id {
            "github-cli" => ("gh", vec!["auth", "token", "--hostname", entry_id]),
            "git-config" if matches!(entry_id, "user.name" | "user.email") => {
                ("git", vec!["config", "--global", "--get", entry_id])
            }
            "one-password-cli" if entry_id.starts_with("op://") => {
                ("op", vec!["read", "--no-newline", entry_id])
            }
            _ => {
                return Err(ProjectionError::source(
                    "the selected configured secret manager is unavailable",
                ));
            }
        };
        let mut command = NativeCommand::new(program)
            .map_err(|_| ProjectionError::source("the configured secret manager is unavailable"))?
            .args(arguments);
        for name in [
            "PATH",
            "PATHEXT",
            "SystemRoot",
            "USERPROFILE",
            "HOME",
            "APPDATA",
            "LOCALAPPDATA",
            "GH_CONFIG_DIR",
        ] {
            if let Some(value) = std::env::var_os(name) {
                command = command.env(name, value);
            }
        }
        let limits = SupervisionLimits::new(1024 * 1024, 64 * 1024, Duration::from_secs(30))
            .map_err(|_| ProjectionError::source("the secret manager limits are invalid"))?;
        let outcome = command
            .run_supervised(None, limits, CancellationToken::default())
            .map_err(|_| ProjectionError::source("the configured secret manager failed"))?;
        if outcome.termination != SupervisedTermination::Natural
            || !matches!(
                outcome.process,
                NativeProcessTermination::Exit { exit_code: 0 }
            )
        {
            return Err(ProjectionError::source(
                "the configured secret manager failed",
            ));
        }
        let mut bytes = outcome.stdout;
        while bytes
            .last()
            .is_some_and(|byte| matches!(byte, b'\r' | b'\n'))
        {
            bytes.pop();
        }
        let value = SecretBytes::new(bytes)?;
        self.cache.insert(cache_key, value.try_clone()?);
        Ok(value)
    }
}

pub struct PreparedConfiguredGitContexts {
    pub contexts: Vec<PreparedGitContext>,
    pub forwarded_credential_ids: BTreeSet<String>,
}

enum HostGitAuthentication {
    Https {
        host: String,
        authorization_header: SecretBytes,
    },
    Ssh {
        host: String,
        private_key: SecretBytes,
        known_hosts: SecretBytes,
    },
}

struct TemporaryGitCheckout {
    temp_root: PathBuf,
    root: PathBuf,
    repository: PathBuf,
}

impl TemporaryGitCheckout {
    fn create() -> Result<Self, ProjectionError> {
        let temp_root = std::env::temp_dir();
        for _ in 0..16 {
            let mut random = [0_u8; 16];
            getrandom::getrandom(&mut random).map_err(|_| {
                ProjectionError::source("secure temporary Git context creation is unavailable")
            })?;
            let suffix = random
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>();
            let root = temp_root.join(format!("spacesuit-git-context-{suffix}"));
            match fs::create_dir(&root) {
                Ok(()) => {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt as _;
                        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).map_err(
                            |_| ProjectionError::source("temporary Git context is unavailable"),
                        )?;
                    }
                    return Ok(Self {
                        temp_root,
                        repository: root.join("repository"),
                        root,
                    });
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(_) => {
                    return Err(ProjectionError::source(
                        "temporary Git context is unavailable",
                    ));
                }
            }
        }
        Err(ProjectionError::source(
            "a unique temporary Git context could not be created",
        ))
    }

    fn install_ssh_material(
        &self,
        private_key: &SecretBytes,
        known_hosts: &SecretBytes,
    ) -> Result<(), ProjectionError> {
        let directory = self.root.join("ssh");
        fs::create_dir(&directory)
            .map_err(|_| ProjectionError::source("temporary Git SSH setup is unavailable"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&directory, fs::Permissions::from_mode(0o700))
                .map_err(|_| ProjectionError::source("temporary Git SSH setup is unavailable"))?;
        }
        write_private_git_file(&directory.join("identity"), private_key)?;
        write_private_git_file(&directory.join("known_hosts"), known_hosts)?;
        write_private_git_bytes(&directory.join("global_known_hosts"), b"")?;

        let identity = ssh_configuration_path(&directory.join("identity"))?;
        let selected_known_hosts = ssh_configuration_path(&directory.join("known_hosts"))?;
        let global_known_hosts = ssh_configuration_path(&directory.join("global_known_hosts"))?;
        let configuration = Zeroizing::new(format!(
            "Host *\n  BatchMode yes\n  IdentitiesOnly yes\n  IdentityAgent none\n  IdentityFile \"{identity}\"\n  UserKnownHostsFile \"{selected_known_hosts}\"\n  GlobalKnownHostsFile \"{global_known_hosts}\"\n  StrictHostKeyChecking yes\n  PasswordAuthentication no\n  KbdInteractiveAuthentication no\n  UpdateHostKeys no\n  ProxyCommand none\n  ProxyJump none\n"
        ));
        write_private_git_bytes(&directory.join("config"), configuration.as_bytes())
    }
}

fn write_private_git_file(path: &Path, value: &SecretBytes) -> Result<(), ProjectionError> {
    value.expose(|bytes| write_private_git_bytes(path, bytes))
}

fn write_private_git_bytes(path: &Path, bytes: &[u8]) -> Result<(), ProjectionError> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options
        .open(path)
        .map_err(|_| ProjectionError::source("temporary Git SSH setup is unavailable"))?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|_| ProjectionError::source("temporary Git SSH setup is unavailable"))
}

fn ssh_configuration_path(path: &Path) -> Result<String, ProjectionError> {
    let value = path
        .to_str()
        .ok_or_else(|| ProjectionError::source("temporary Git SSH setup is unavailable"))?
        .replace('\\', "/");
    if value.contains(['\r', '\n', '"']) {
        return Err(ProjectionError::source(
            "temporary Git SSH setup is unavailable",
        ));
    }
    Ok(value)
}

impl Drop for TemporaryGitCheckout {
    fn drop(&mut self) {
        let safe_name = self
            .root
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("spacesuit-git-context-"));
        let safe_parent = self.root.parent() == Some(self.temp_root.as_path());
        let safe_type = fs::symlink_metadata(&self.root)
            .is_ok_and(|metadata| metadata.is_dir() && !metadata.file_type().is_symlink());
        if safe_name && safe_parent && safe_type {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}

pub fn prepare_configured_git_contexts(
    configuration: &ConfigurationDocument,
    project_root: &Path,
    manager: &mut dyn ConfiguredSecretManager,
) -> Result<PreparedConfiguredGitContexts, ProjectionError> {
    let declarations = configured_git_context_declarations(configuration);
    let mut contexts = Vec::new();
    let mut forwarded_credential_ids = BTreeSet::new();
    for declaration in &declarations {
        let remote_url = declaration
            .get("remoteUrl")
            .and_then(Value::as_str)
            .ok_or_else(|| ProjectionError::contract("a Git context remote is absent"))?;
        let authentication =
            if let Some(authentication) = declaration.get("hostFetchAuthentication") {
                let credential_id = authentication
                    .pointer("/credential/id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        ProjectionError::contract("a Git context credential handle is absent")
                    })?;
                if let Some(authority) = https_remote_authority(remote_url) {
                    let (consumer, token) = resolve_declared_forward_secret(
                        configuration,
                        credential_id,
                        project_root,
                        manager,
                    )?;
                    if !consumer.eq_ignore_ascii_case(authority) {
                        return Err(ProjectionError::context(
                            "a Git context credential is not scoped to its exact host",
                        ));
                    }
                    forwarded_credential_ids.insert(credential_id.to_owned());
                    Some(git_https_authentication(authority, token)?)
                } else if let Some(authority) = ssh_remote_authority_text(remote_url) {
                    let (private_key, known_hosts) =
                        resolve_declared_ssh_material(configuration, credential_id, project_root)?;
                    Some(HostGitAuthentication::Ssh {
                        host: authority.to_owned(),
                        private_key,
                        known_hosts,
                    })
                } else {
                    return Err(ProjectionError::contract(
                        "a Git context remote is unsupported",
                    ));
                }
            } else if https_remote_authority(remote_url).is_some() {
                None
            } else {
                return Err(ProjectionError::contract(
                    "an SSH Git context requires explicit selected SSH authentication",
                ));
            };
        let checkout = fetch_git_context(declaration, remote_url, authentication.as_ref())?;
        let resolved_commit =
            resolve_git_context_commit(declaration, &checkout, authentication.as_ref())?;
        contexts.push(prepare_git_context_checkout(
            declaration,
            &checkout.repository,
            project_root,
            &resolved_commit,
        )?);
    }
    Ok(PreparedConfiguredGitContexts {
        contexts,
        forwarded_credential_ids,
    })
}

fn git_https_authentication(
    host: &str,
    token: SecretBytes,
) -> Result<HostGitAuthentication, ProjectionError> {
    let token = token.into_zeroizing();
    let mut basic = Zeroizing::new(b"x-access-token:".to_vec());
    basic.extend_from_slice(&token);
    let encoded = Zeroizing::new(general_purpose::STANDARD.encode(&basic));
    let mut header = Zeroizing::new(b"Authorization: Basic ".to_vec());
    header.extend_from_slice(encoded.as_bytes());
    Ok(HostGitAuthentication::Https {
        host: host.to_owned(),
        authorization_header: SecretBytes::new(header.to_vec())?,
    })
}

fn https_remote_authority(remote_url: &str) -> Option<&str> {
    remote_url
        .strip_prefix("https://")?
        .split_once('/')
        .map(|(authority, _)| authority)
}

fn ssh_remote_authority_text(remote_url: &str) -> Option<&str> {
    if let Some(authority) = remote_url.strip_prefix("ssh://") {
        let authority = authority.split_once('/')?.0;
        let authority = authority
            .rsplit_once('@')
            .map_or(authority, |(_, host)| host);
        return Some(
            authority
                .split_once(':')
                .map_or(authority, |(host, _)| host),
        );
    }
    let authority = remote_url.split_once(':')?.0;
    Some(
        authority
            .rsplit_once('@')
            .map_or(authority, |(_, host)| host),
    )
}

fn fetch_git_context(
    declaration: &Value,
    remote_url: &str,
    authentication: Option<&HostGitAuthentication>,
) -> Result<TemporaryGitCheckout, ProjectionError> {
    let checkout = TemporaryGitCheckout::create()?;
    if let Some(HostGitAuthentication::Ssh {
        private_key,
        known_hosts,
        ..
    }) = authentication
    {
        checkout.install_ssh_material(private_key, known_hosts)?;
    }
    run_host_git(
        &checkout.root,
        None,
        None,
        &[
            "init",
            "--quiet",
            "--initial-branch=spacesuit",
            "repository",
        ],
    )?;
    let exact_ref = declaration
        .get("exactRef")
        .ok_or_else(|| ProjectionError::contract("a Git context exact ref is absent"))?;
    let kind = exact_ref
        .get("kind")
        .and_then(Value::as_str)
        .ok_or_else(|| ProjectionError::contract("a Git context ref kind is absent"))?;
    let value = exact_ref
        .get("value")
        .and_then(Value::as_str)
        .ok_or_else(|| ProjectionError::contract("a Git context ref value is absent"))?;
    let refspec = match kind {
        "branch" => format!("+refs/heads/{value}:refs/spacesuit/context"),
        "tag" => format!("+refs/tags/{value}:refs/spacesuit/context"),
        "commit" => format!("+{value}:refs/spacesuit/context"),
        _ => {
            return Err(ProjectionError::contract(
                "a Git context ref kind is unsupported",
            ));
        }
    };
    run_host_git(
        &checkout.repository,
        Some(remote_url),
        authentication,
        &[
            "fetch",
            "--quiet",
            "--force",
            "--no-tags",
            "--no-recurse-submodules",
            "--depth=1",
            "origin",
            &refspec,
        ],
    )?;
    run_host_git(
        &checkout.repository,
        None,
        None,
        &[
            "checkout",
            "--quiet",
            "--detach",
            "--force",
            "refs/spacesuit/context^{commit}",
        ],
    )?;
    Ok(checkout)
}

fn resolve_git_context_commit(
    _declaration: &Value,
    checkout: &TemporaryGitCheckout,
    _authentication: Option<&HostGitAuthentication>,
) -> Result<String, ProjectionError> {
    let outcome = run_host_git(
        &checkout.repository,
        None,
        None,
        &["rev-parse", "--verify", "HEAD^{commit}"],
    )?;
    let value = std::str::from_utf8(trim_ascii_bytes(&outcome.stdout))
        .map_err(|_| ProjectionError::context("a Git context commit is invalid"))?;
    let valid = matches!(value.len(), 40 | 64)
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    if valid {
        Ok(value.to_owned())
    } else {
        Err(ProjectionError::context("a Git context commit is invalid"))
    }
}

fn run_host_git(
    current_directory: &Path,
    remote_url: Option<&str>,
    authentication: Option<&HostGitAuthentication>,
    arguments: &[&str],
) -> Result<spacesuit_core::process::NativeProcessOutcome, ProjectionError> {
    let null_path = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let hooks_path = if cfg!(windows) {
        "core.hooksPath=NUL"
    } else {
        "core.hooksPath=/dev/null"
    };
    let mut command = NativeCommand::new("git")
        .map_err(|_| ProjectionError::source("the native Git client is unavailable"))?
        .args([
            "-c",
            "credential.helper=",
            "-c",
            "core.askPass=",
            "-c",
            hooks_path,
            "-c",
            "http.followRedirects=false",
        ])
        .current_dir(current_directory)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "Never")
        .env("GIT_LFS_SKIP_SMUDGE", "1")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", null_path);
    for name in ["PATH", "PATHEXT", "SystemRoot"] {
        if let Some(value) = std::env::var_os(name) {
            command = command.env(name, value);
        }
    }
    if let Some(remote_url) = remote_url {
        command = command
            .arg("--config-env=remote.origin.url=SPACESUIT_GIT_CONTEXT_REMOTE")
            .env("SPACESUIT_GIT_CONTEXT_REMOTE", remote_url);
    }
    if let Some(authentication) = authentication {
        match authentication {
            HostGitAuthentication::Https {
                host,
                authorization_header,
            } => {
                let expected = remote_url.and_then(https_remote_authority).ok_or_else(|| {
                    ProjectionError::contract("Git context authentication has no HTTPS remote")
                })?;
                if !host.eq_ignore_ascii_case(expected) {
                    return Err(ProjectionError::context(
                        "Git context authentication is scoped to another host",
                    ));
                }
                let key = format!("http.https://{expected}/.extraHeader");
                command = command.arg(format!(
                    "--config-env={key}=SPACESUIT_GIT_CONTEXT_AUTHORIZATION"
                ));
                let header = authorization_header
                    .expose(|bytes| std::str::from_utf8(bytes).map(str::to_owned))
                    .map_err(|_| {
                        ProjectionError::source("Git context authentication is invalid")
                    })?;
                command = command.env("SPACESUIT_GIT_CONTEXT_AUTHORIZATION", header);
            }
            HostGitAuthentication::Ssh { host, .. } => {
                let expected = remote_url
                    .and_then(ssh_remote_authority_text)
                    .ok_or_else(|| {
                        ProjectionError::contract("Git context authentication has no SSH remote")
                    })?;
                if !host.eq_ignore_ascii_case(expected) {
                    return Err(ProjectionError::context(
                        "Git context authentication is scoped to another host",
                    ));
                }
                command = command
                    .env("GIT_SSH_COMMAND", "ssh -F ../ssh/config")
                    .env("GIT_SSH_VARIANT", "ssh");
            }
        }
    }
    command = command.args(arguments.iter().copied());
    let limits = SupervisionLimits::new(16 * 1024 * 1024, 1024 * 1024, Duration::from_secs(120))
        .map_err(|_| ProjectionError::source("Git context process limits are invalid"))?;
    let outcome = command
        .run_supervised(None, limits, CancellationToken::default())
        .map_err(|_| ProjectionError::source("the selected Git context could not be fetched"))?;
    if outcome.termination != SupervisedTermination::Natural
        || !matches!(
            outcome.process,
            NativeProcessTermination::Exit { exit_code: 0 }
        )
    {
        return Err(ProjectionError::source(
            "the selected Git context could not be fetched",
        ));
    }
    Ok(spacesuit_core::process::NativeProcessOutcome {
        exit_code: Some(0),
        stdout: outcome.stdout,
        stderr: outcome.stderr,
        stdout_truncated: false,
        stderr_truncated: false,
    })
}

fn trim_ascii_bytes(mut value: &[u8]) -> &[u8] {
    while value.first().is_some_and(u8::is_ascii_whitespace) {
        value = &value[1..];
    }
    while value.last().is_some_and(u8::is_ascii_whitespace) {
        value = &value[..value.len() - 1];
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    #[ignore = "requires the public Git network fixture"]
    fn public_git_context_fetch_resolves_and_selects_exact_content() {
        let declaration = json!({
            "id": "public-readme",
            "kind": "git-files",
            "remoteUrl": "https://github.com/octocat/Hello-World.git",
            "exactRef": {"kind": "branch", "value": "master"},
            "target": {"base": "workspace", "path": ".spacesuit/context"},
            "includes": ["README"],
            "excludes": [],
            "precedence": 10,
            "localOverlays": [],
            "authoritySource": "host-owner-configuration-only",
            "cacheMode": "immutable-by-commit-and-content-digest",
            "driftPolicy": "fail-closed",
            "refresh": "explicit"
        });
        let checkout = fetch_git_context(
            &declaration,
            declaration["remoteUrl"].as_str().unwrap(),
            None,
        )
        .unwrap();
        let commit = resolve_git_context_commit(&declaration, &checkout, None).unwrap();
        let context = prepare_git_context_checkout(
            &declaration,
            &checkout.repository,
            &checkout.root,
            &commit,
        )
        .unwrap();
        assert_eq!(context.projection_id().as_str(), "public-readme");
        let _ = context.resolution();
    }

    #[test]
    #[ignore = "requires a disposable native SSH Git fixture"]
    fn native_ssh_git_context_fetch_uses_selected_key_and_known_hosts() {
        let remote = std::env::var("SPACESUIT_WP008_SSH_CONTEXT_REMOTE")
            .expect("SPACESUIT_WP008_SSH_CONTEXT_REMOTE is required");
        let branch = std::env::var("SPACESUIT_WP008_SSH_CONTEXT_BRANCH")
            .unwrap_or_else(|_| "main".to_owned());
        let private_key = fs::read(
            std::env::var("SPACESUIT_WP008_SSH_PRIVATE_KEY_FILE")
                .expect("SPACESUIT_WP008_SSH_PRIVATE_KEY_FILE is required"),
        )
        .unwrap();
        let known_hosts = fs::read(
            std::env::var("SPACESUIT_WP008_SSH_KNOWN_HOSTS_FILE")
                .expect("SPACESUIT_WP008_SSH_KNOWN_HOSTS_FILE is required"),
        )
        .unwrap();
        let mut wrong_known_hosts = known_hosts.clone();
        let changed = wrong_known_hosts
            .iter_mut()
            .rev()
            .find(|byte| byte.is_ascii_alphanumeric())
            .expect("the fixture known-host key is nonempty");
        *changed = if *changed == b'A' { b'B' } else { b'A' };
        let declaration = json!({
            "id": "ssh-context",
            "kind": "git-files",
            "remoteUrl": remote,
            "exactRef": {"kind": "branch", "value": branch},
            "target": {"base": "workspace", "path": ".spacesuit/context"},
            "includes": ["context.txt"],
            "excludes": [],
            "precedence": 10,
            "localOverlays": [],
            "authoritySource": "host-owner-configuration-only",
            "cacheMode": "immutable-by-commit-and-content-digest",
            "driftPolicy": "fail-closed",
            "refresh": "explicit"
        });
        let authentication = HostGitAuthentication::Ssh {
            host: ssh_remote_authority_text(&remote).unwrap().to_owned(),
            private_key: SecretBytes::new(private_key).unwrap(),
            known_hosts: SecretBytes::new(known_hosts).unwrap(),
        };

        let checkout = fetch_git_context(&declaration, &remote, Some(&authentication)).unwrap();
        let commit = resolve_git_context_commit(&declaration, &checkout, None).unwrap();
        let context = prepare_git_context_checkout(
            &declaration,
            &checkout.repository,
            &checkout.root,
            &commit,
        )
        .unwrap();
        assert_eq!(context.projection_id().as_str(), "ssh-context");
        let _ = context.resolution();

        let rejected = HostGitAuthentication::Ssh {
            host: ssh_remote_authority_text(&remote).unwrap().to_owned(),
            private_key: SecretBytes::new(
                fs::read(
                    std::env::var("SPACESUIT_WP008_SSH_PRIVATE_KEY_FILE")
                        .expect("SPACESUIT_WP008_SSH_PRIVATE_KEY_FILE is required"),
                )
                .unwrap(),
            )
            .unwrap(),
            known_hosts: SecretBytes::new(wrong_known_hosts).unwrap(),
        };
        assert!(fetch_git_context(&declaration, &remote, Some(&rejected)).is_err());
    }
}
