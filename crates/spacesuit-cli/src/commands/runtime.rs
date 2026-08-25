use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write as _,
    path::{Path, PathBuf},
    time::Duration,
};

use base64::{Engine as _, engine::general_purpose};
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use spacesuit_core::{
    authority::{
        DockerDaemonMode as AuthorityDockerDaemonMode, DockerPrivateEngineFacts, HostEngineAccess,
        PrivateEngineMechanism, PrivateEngineRequirement, ReferenceCapabilityFact,
        ReferenceMechanism, ReferenceProviderSnapshot, RuntimeControl,
    },
    backend::{
        Provider, ProviderFailure, ProviderRequest, ProviderResponse, ProviderStatus, invoke,
    },
    codex::{GithubReleaseSource, VersionSelector, resolve_official_pair},
    configuration::{
        CompilationInputs, ConfigurationDocument, Digest, ObservationConsistency,
        ObservationSupport, OperationalSelector, ProviderKind, RuntimeHostNamespace,
        RuntimeSeccompConfiguration, RuntimeUserNamespaceConfiguration, compile_resolved_plan,
    },
    environment::{Platform, bind_project_build_context, prepare_environment},
    host_control::{
        HostControlError, Id, Journal, JournalEvent, OwnershipProof, ProviderDisposition,
        TerminalDisposition,
    },
    kubernetes_targets::{
        HostPathBase, HostPathSelection, KubernetesTargetDeclaration, compile_kubernetes_targets,
        kubernetes_target_claims,
    },
    operations::{
        BackendCompatibility, CodexCompatibility, CompatibilityVerdict, ContractRecordReference,
        DestructiveOperation, DestructivePreview, DurabilityDecision, DurabilityDisposition,
        DurabilityScope, EnvironmentStateRecord, ImageCompatibility, LifecycleState,
        OperationScope, OperationsStore, ResolvedSchemaVersions, ResourceActivity,
        ResourceObservation, TargetArchitecture, current_timestamp,
    },
    process::{
        CancellationToken, NativeCommand, NativeProcessTermination, SupervisedTermination,
        SupervisionLimits,
    },
    projections::{
        AuthenticationCapture, AuthenticationIntent, ConfiguredSecretManager, PreparedGitContext,
        PreparedProjectionSet, ProjectionError, SecretBytes, SourceVersion, capture_authentication,
        capture_kubeconfig, compile_projection_manifest, configured_git_context_declarations,
        prepare_git_context_checkout, prepare_projection_set_with_git_contexts_and_manager,
        projection_target_claims, resolve_declared_forward_secret, resolve_declared_ssh_material,
    },
    workspace::{GitRemoteKind, prepare_workspace},
};
use spacesuit_kubernetes_targets::{
    DockerEnvironmentCommandChannel, KubernetesTargetController, RealizedKubernetesTarget,
};
use spacesuit_provider_docker::{
    AppServerProcess, AppServerRequest, CodexInstallReceipt, ContainerImage,
    DevContainerAttachIdentity, DockerCleanupReceipt, DockerCleanupScope,
    DockerEngineAuthorityRequest, DockerEngineDurability, DockerFoundationProvider,
    DockerFoundationRequest, DockerFoundationResponse, DockerHostArchitecture,
    DockerHostEngineEndpointIdentity, DockerHostEngineRequest, DockerHostNamespace,
    DockerPrivateEnginePlan, DockerPrivateEngineRequest, DockerProduct, DockerProjectImageBuilder,
    DockerResourceSet, DockerRuntimeSecurityIntent, DockerSeccompIntent, DockerTarget,
    DockerUserNamespaceIntent, EnsureWorkspaceRequest, InstallCodexRequest, RemoveWorkspaceRequest,
};
use zeroize::Zeroizing;

use super::CommandError;

const CONFIGURATION_PATH: &str = "spacesuit.yaml";
const PRIVATE_ENGINE_IMAGE: &str = "docker.io/library/docker@sha256:5fd70e50e710078a3c8c3eaa96c0e788740ee71934f48efce17573a47db7cf4b";
const PRIVATE_ENGINE_STORAGE_DRIVER: &str = "overlayfs";
const PRIVATE_ENGINE_SNAPSHOTTER: &str = "io.containerd.snapshotter.v1";

pub(crate) struct ActiveDockerEnvironment {
    pub provider: DockerFoundationProvider,
    pub resources: DockerResourceSet,
    journal: Journal,
    store: OperationsStore,
    state: EnvironmentStateRecord,
    host_architecture: DockerHostArchitecture,
    radio_enabled: bool,
    codex_version: String,
    authentication: Option<AuthenticationIntent>,
    operation_record: DockerOperationRecord,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct DockerOperationRecord {
    contract_version: String,
    configuration_digest: Digest,
    plan_fingerprint: Digest,
    target: DockerTarget,
    resources: DockerResourceSet,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    kubernetes_targets: Vec<RecordedKubernetesTarget>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    authentication_source_version: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct RecordedKubernetesTarget {
    pub(crate) declaration: KubernetesTargetDeclaration,
    pub(crate) realized: RealizedKubernetesTarget,
}

impl DockerOperationRecord {
    fn new(
        configuration_digest: Digest,
        plan_fingerprint: Digest,
        target: DockerTarget,
        resources: DockerResourceSet,
        authentication_source_version: Option<String>,
    ) -> Result<Self, HostControlError> {
        let record = Self {
            contract_version: "1.0.0".to_owned(),
            configuration_digest,
            plan_fingerprint,
            target,
            resources,
            kubernetes_targets: Vec::new(),
            authentication_source_version,
        };
        record.validate()?;
        Ok(record)
    }

    fn validate(&self) -> Result<(), HostControlError> {
        let unique_kubernetes_targets = self
            .kubernetes_targets
            .iter()
            .map(|target| target.declaration.target_id.as_str())
            .collect::<BTreeSet<_>>()
            .len()
            == self.kubernetes_targets.len();
        if self.contract_version != "1.0.0"
            || self.target.fingerprint() != &self.resources.target_fingerprint
            || self.resources.owner_id != self.resources.container_ownership.owner_id
            || self.resources.creation_nonce != self.resources.container_ownership.creation_nonce
            || !unique_kubernetes_targets
            || self.kubernetes_targets.iter().any(|target| {
                target.declaration.plan_fingerprint != self.plan_fingerprint
                    || target.declaration.source.base != HostPathBase::Absolute
                    || target
                        .declaration
                        .allowed_referenced_roots
                        .iter()
                        .any(|root| root.base != HostPathBase::Absolute)
                    || target.realized.target.target_id != target.declaration.target_id
                    || target.realized.project_kubeconfig_path != target.declaration.target_path
                    || target.realized.resources.iter().any(|resource| {
                        resource.target_id != target.declaration.target_id
                            || resource.plan_fingerprint != self.plan_fingerprint
                    })
            })
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        if let Some(version) = &self.authentication_source_version {
            SourceVersion::parse(version.clone())
                .map_err(|_| HostControlError::provider_contract_mismatch())?;
        }
        Ok(())
    }

    #[must_use]
    pub(crate) fn target(&self) -> &DockerTarget {
        &self.target
    }

    #[must_use]
    pub(crate) fn resources(&self) -> &DockerResourceSet {
        &self.resources
    }

    #[must_use]
    pub(crate) fn kubernetes_targets(&self) -> &[RecordedKubernetesTarget] {
        &self.kubernetes_targets
    }

    pub(crate) fn replace_kubernetes_targets(
        &mut self,
        targets: Vec<RecordedKubernetesTarget>,
    ) -> Result<(), HostControlError> {
        self.kubernetes_targets = targets;
        self.validate()
    }

    pub(crate) fn replace_resources(
        &mut self,
        resources: DockerResourceSet,
    ) -> Result<(), HostControlError> {
        self.resources = resources;
        self.validate()
    }

    #[must_use]
    pub(crate) fn configuration_digest(&self) -> &Digest {
        &self.configuration_digest
    }

    #[must_use]
    pub(crate) fn plan_fingerprint(&self) -> &Digest {
        &self.plan_fingerprint
    }

    pub(crate) fn authentication_source_version(
        &self,
    ) -> Result<Option<SourceVersion>, ProjectionError> {
        self.authentication_source_version
            .as_ref()
            .map(|value| SourceVersion::parse(value.clone()))
            .transpose()
    }

    pub(crate) fn set_authentication_source_version(&mut self, version: &SourceVersion) {
        self.authentication_source_version = Some(version.as_str().to_owned());
    }
}

pub(crate) struct InstalledCodex {
    pub receipt: CodexInstallReceipt,
    pub cache_root: std::path::PathBuf,
    pub native_client_path: std::path::PathBuf,
    pub native_digest: Digest,
    pub runtime_digest: Digest,
    pub release: String,
}

pub(crate) struct AcceptedCodexRuntime {
    pub runtime_digest: Digest,
    pub release: String,
}

#[derive(Default)]
struct NativeConfiguredSecretManager {
    cache: BTreeMap<(String, String), SecretBytes>,
}

impl ConfiguredSecretManager for NativeConfiguredSecretManager {
    fn resolve(
        &mut self,
        manager_id: &str,
        entry_id: &str,
    ) -> Result<SecretBytes, ProjectionError> {
        let cache_key = (manager_id.to_owned(), entry_id.to_owned());
        if let Some(value) = self.cache.get(&cache_key) {
            return value.try_clone();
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

struct PreparedConfiguredGitContexts {
    contexts: Vec<PreparedGitContext>,
    forwarded_credential_ids: BTreeSet<String>,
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

fn prepare_configured_git_contexts(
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

fn selected_workspace_ssh_material(
    projection_files: &[spacesuit_core::projections::ProjectionFile],
    handle: &str,
) -> Result<(SecretBytes, SecretBytes), ProjectionError> {
    let selected = projection_files
        .iter()
        .filter(|file| file.projection_id().as_str() == handle)
        .collect::<Vec<_>>();
    if selected.is_empty() || selected.iter().any(|file| file.permissions() != 0o400) {
        return Err(ProjectionError::context(
            "the selected SSH context must contain read-only files",
        ));
    }
    let known_hosts = selected
        .iter()
        .copied()
        .filter(|file| file.target_path().ends_with("/.ssh/known_hosts"))
        .collect::<Vec<_>>();
    let private_keys = selected
        .iter()
        .copied()
        .filter(|file| {
            let Some((parent, name)) = file.target_path().rsplit_once('/') else {
                return false;
            };
            parent.ends_with("/.ssh")
                && name != "known_hosts"
                && name != "config"
                && !name.ends_with(".pub")
        })
        .collect::<Vec<_>>();
    if known_hosts.len() != 1 || private_keys.len() != 1 {
        return Err(ProjectionError::context(
            "the selected SSH context must contain one key and one known_hosts file",
        ));
    }
    Ok((
        private_keys[0].try_clone_content()?,
        known_hosts[0].try_clone_content()?,
    ))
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

impl ActiveDockerEnvironment {
    pub fn install_codex(&mut self) -> Result<InstalledCodex, CommandError> {
        let cache_root = dirs::cache_dir()
            .ok_or_else(|| HostControlError::invalid("native user cache directory is unavailable"))?
            .join("spacesuit")
            .join("codex");
        let selector = VersionSelector::parse(&self.codex_version)?;
        let resolved_at = Timestamp::now().to_string();
        let mut source = GithubReleaseSource::new(&cache_root)?;
        let resolved = resolve_official_pair(&mut source, &selector, &resolved_at)?;
        let package_digest = resolved.pair.environment_runtime().digest().clone();
        let runtime_digest = resolved.linux_runtime_digest.clone();
        let native_digest = resolved.native_client_digest.clone();
        let release = resolved.pair.pair_key().release().as_str().to_owned();
        let intent = Digest::of_json(&json!({
            "kind": "install-codex",
            "resources": &self.resources,
            "pair": &resolved.pair,
        }))?;
        let response = invoke_foundation(
            &mut self.provider,
            &mut self.journal,
            "install-codex",
            intent,
            DockerFoundationRequest::InstallCodex(InstallCodexRequest::new(
                self.resources.clone(),
                cache_root.clone(),
                resolved.linux_package_archive_path,
                package_digest,
                resolved.linux_package_files,
                runtime_digest.clone(),
                release.clone(),
                resolved.linux_target,
            )?),
        )?;
        let receipt = match response.payload {
            DockerFoundationResponse::CodexInstall(receipt) => receipt,
            _ => return Err(HostControlError::provider_contract_mismatch().into()),
        };
        let mut published_authentication_source_version = None;
        if let Some(intent) = self.authentication.take() {
            let snapshot = match capture_authentication(intent, None) {
                AuthenticationCapture::Available(snapshot) => snapshot,
                AuthenticationCapture::Unavailable(_) => {
                    return Err(ProjectionError::authentication_unavailable().into());
                }
            };
            published_authentication_source_version = Some(snapshot.source_version().clone());
            self.provider
                .publish_codex_authentication(&self.resources, snapshot)
                .map_err(provider_failure)?;
        }
        let evidence_digest = Digest::of_json(&json!({
            "pair": &resolved.pair,
            "receipt": &receipt,
        }))?;
        let mut next_state = self.state.clone();
        next_state.codex = Some(CodexCompatibility {
            native_client_version: release.clone(),
            environment_runtime_version: release.clone(),
            native_client_digest: native_digest.clone(),
            environment_runtime_digest: runtime_digest.clone(),
            evidence: ContractRecordReference::new(
                "IFC-CODEX-SESSION-001",
                "1.0.0",
                "codex-install",
                format!("codex-{}", self.resources.environment_id),
                evidence_digest,
            )?,
            verdict: CompatibilityVerdict::Compatible,
        });
        if let Some(version) = published_authentication_source_version {
            self.operation_record
                .set_authentication_source_version(&version);
            let evidence = store_docker_operation_record(&self.store, &self.operation_record)?;
            next_state
                .image
                .as_mut()
                .expect("an active environment always has image compatibility")
                .evidence = evidence;
        }
        next_state.updated_at = current_timestamp();
        next_state.validate()?;
        self.store.write_environment(&next_state)?;
        remove_replaced_operation_record(&self.store, Some(&self.state), &next_state)?;
        self.state = next_state;
        Ok(InstalledCodex {
            receipt,
            cache_root,
            native_client_path: resolved.native_client_path,
            native_digest,
            runtime_digest,
            release,
        })
    }

    pub fn start_app_server(
        &mut self,
        runtime_digest: Digest,
    ) -> Result<AppServerProcess, CommandError> {
        let instance_id = Id::new(format!("app-server-{}", self.resources.environment_id))?;
        let known_generation = successful_app_server_generation(&self.journal);
        let inspected_generation = known_generation.unwrap_or(1);
        let inspection = AppServerRequest::new(
            self.resources.clone(),
            instance_id.clone(),
            inspected_generation,
            runtime_digest.clone(),
        )?;
        let inspection_intent = Digest::of_json(&json!({
            "kind": "inspect-app-server",
            "environment": self.resources.environment_id,
            "instance": inspection.instance_id,
            "generation": inspection.process_generation,
            "runtime": inspection.runtime_digest,
        }))?;
        let response = invoke_foundation(
            &mut self.provider,
            &mut self.journal,
            "inspect-app-server",
            inspection_intent,
            DockerFoundationRequest::InspectAppServer(inspection),
        )?;
        let inspected = match response.payload {
            DockerFoundationResponse::AppServer(process) => process,
            _ => return Err(HostControlError::provider_contract_mismatch().into()),
        };
        if inspected.running {
            return Ok(inspected);
        }

        let generation = match known_generation {
            Some(generation) => generation.checked_add(1).ok_or_else(|| {
                HostControlError::invalid("app-server process generation is exhausted")
            })?,
            None => 1,
        };
        let request = AppServerRequest::new(
            self.resources.clone(),
            instance_id,
            generation,
            runtime_digest,
        )?;
        let intent = Digest::of_json(&json!({
            "kind": "start-app-server",
            "environment": self.resources.environment_id,
            "instance": request.instance_id,
            "generation": request.process_generation,
            "runtime": request.runtime_digest,
        }))?;
        let response = invoke_foundation(
            &mut self.provider,
            &mut self.journal,
            &format!("start-app-server-generation-{generation}"),
            intent,
            DockerFoundationRequest::StartAppServer(request),
        )?;
        match response.payload {
            DockerFoundationResponse::AppServer(process) => Ok(process),
            _ => Err(HostControlError::provider_contract_mismatch().into()),
        }
    }

    #[must_use]
    pub const fn project_id(&self) -> &Id {
        &self.state.project_id
    }

    pub fn plan_fingerprint(&self) -> Result<&Digest, CommandError> {
        self.state
            .plan_fingerprint
            .as_ref()
            .ok_or_else(|| HostControlError::provider_contract_mismatch().into())
    }

    #[must_use]
    pub const fn host_architecture(&self) -> DockerHostArchitecture {
        self.host_architecture
    }

    #[must_use]
    pub const fn radio_enabled(&self) -> bool {
        self.radio_enabled
    }
}

fn successful_app_server_generation(journal: &Journal) -> Option<u64> {
    successful_app_server_generation_from_events(
        journal.records().iter().map(|record| &record.event),
    )
}

fn successful_app_server_generation_from_events<'a>(
    events: impl Iterator<Item = &'a JournalEvent>,
) -> Option<u64> {
    events
        .filter_map(|event| match event {
            JournalEvent::ProviderObserved {
                operation_id,
                disposition: ProviderDisposition::Succeeded,
                receipt_digest: Some(_),
            }
            | JournalEvent::Terminal {
                operation_id,
                disposition: TerminalDisposition::Succeeded,
            } => app_server_generation_from_operation_id(operation_id),
            _ => None,
        })
        .max()
}

fn app_server_generation_from_operation_id(operation_id: &Id) -> Option<u64> {
    const GENERATION_PREFIX: &str = "start-app-server-generation-";
    const LEGACY_PREFIX: &str = "start-app-server-";

    if let Some(remainder) = operation_id.as_str().strip_prefix(GENERATION_PREFIX) {
        return remainder
            .split_once('-')
            .and_then(|(generation, _)| generation.parse::<u64>().ok())
            .filter(|generation| *generation > 0);
    }
    operation_id.as_str().strip_prefix(LEGACY_PREFIX).map(|_| 1)
}

pub(crate) fn activate() -> Result<ActiveDockerEnvironment, CommandError> {
    let project_root = std::env::current_dir()
        .map_err(|_| HostControlError::invalid("the native host workspace is unavailable"))?;
    activate_for_project(&project_root)
}

pub(crate) fn activate_for_project(
    project_root: &Path,
) -> Result<ActiveDockerEnvironment, CommandError> {
    let configuration = ConfigurationDocument::from_path(project_root.join(CONFIGURATION_PATH))?;
    let target = selected_target(&configuration)?;
    let runtime_security = configured_runtime_security(&configuration, &target)?;
    let private_engine_plan = configured_private_engine_plan(&configuration)?;
    let local_project_root = fs::canonicalize(project_root)
        .map_err(|_| HostControlError::invalid("project root cannot be resolved"))?;
    let mut secret_manager = NativeConfiguredSecretManager::default();
    let PreparedConfiguredGitContexts {
        contexts: prepared_git_contexts,
        forwarded_credential_ids: git_context_credential_ids,
    } = prepare_configured_git_contexts(&configuration, &local_project_root, &mut secret_manager)?;
    let git_context_resolutions = prepared_git_contexts
        .iter()
        .map(PreparedGitContext::resolution)
        .collect::<Vec<_>>();
    let radio_enabled = configuration.radio_enabled();
    let mut provider = DockerFoundationProvider::new(target.clone());
    let (discovery, observed_at) = discover(&mut provider, &target)?;
    let valid_until = (observed_at + SignedDuration::from_mins(5)).to_string();
    let observed_at = observed_at.to_string();
    let backend = backend_observations(&configuration, &discovery, &observed_at, &valid_until)?;
    let selector = OperationalSelector::policy_for_project(configuration.project_id())?;
    let mut target_claims = projection_target_claims(&configuration)?;
    target_claims.extend(kubernetes_target_claims(&configuration)?);
    let kubernetes_backend =
        kubernetes_backend_observations(&configuration, &observed_at, &valid_until)?;
    let plan = compile_resolved_plan(
        &configuration,
        &CompilationInputs {
            selector: &selector,
            backend: &backend,
            kubernetes_targets_backend: kubernetes_backend.as_ref(),
            target_claims: &target_claims,
            reserved_target_claims: &[],
            observed_now: &observed_at,
            host_engine_mediation: None,
            git_context_resolutions: &git_context_resolutions,
            owner_command_bindings: &[],
            owner_command_consents: &[],
        },
    )?;
    let mut kubernetes_declarations = compile_kubernetes_targets(&configuration, &plan)?;
    let host_home = bind_kubernetes_host_paths(&mut kubernetes_declarations, &local_project_root)?;
    let projection_manifest = compile_projection_manifest(&configuration, &plan)?;
    let bound_git_contexts = prepared_git_contexts
        .into_iter()
        .map(|context| context.bind(plan.fingerprint().clone()))
        .collect();
    let PreparedProjectionSet {
        mounts: projection_mounts,
        environment: projection_environment,
        files: projection_files,
        mut forwarded_secrets,
        authentication,
    } = prepare_projection_set_with_git_contexts_and_manager(
        projection_manifest,
        &local_project_root,
        bound_git_contexts,
        &mut secret_manager,
    )?;
    let workspace = prepare_workspace(&configuration, &plan)?;
    if let Some(intent) = workspace.remote_intent() {
        match intent.repository().canonical_remote().kind() {
            GitRemoteKind::Https => {
                if let Some(handle) = intent.repository().credential_handle() {
                    let position = forwarded_secrets
                        .iter()
                        .position(|secret| secret.projection_id().as_str() == handle)
                        .ok_or_else(|| {
                            ProjectionError::source(
                                "the selected workspace credential is unavailable",
                            )
                        })?;
                    let (projection_id, _claim, consumer, value) =
                        forwarded_secrets.remove(position).into_parts();
                    provider.configure_workspace_https_credential(
                        projection_id,
                        consumer,
                        value,
                    )?;
                }
            }
            GitRemoteKind::Ssh => {
                let handle = intent.repository().credential_handle().ok_or_else(|| {
                    ProjectionError::contract(
                        "an SSH workspace requires an explicit selected SSH context",
                    )
                })?;
                let (private_key, known_hosts) =
                    selected_workspace_ssh_material(&projection_files, handle)?;
                let host = ssh_remote_authority_text(intent.repository().canonical_remote().url())
                    .ok_or_else(|| {
                        ProjectionError::contract("an SSH workspace remote is invalid")
                    })?;
                provider.configure_workspace_ssh_credential(
                    Id::new(handle)?,
                    host.to_owned(),
                    private_key,
                    known_hosts,
                )?;
            }
        }
    }
    for credential_id in git_context_credential_ids {
        if let Some(position) = forwarded_secrets
            .iter()
            .position(|secret| secret.projection_id().as_str() == credential_id)
        {
            let _ = forwarded_secrets.remove(position);
        }
    }
    if !forwarded_secrets.is_empty() {
        return Err(ProjectionError::contract(
            "an opaque forwarded secret has no selected runtime consumer",
        )
        .into());
    }
    let build_context = bind_project_build_context(&configuration, &local_project_root)?;
    let environment = prepare_environment(&configuration, &plan, build_context.as_ref())?;
    let owner_id = Id::new(configuration.project_id())?;
    let environment_id = Id::new(environment.environment_id())?;
    let store = OperationsStore::for_current_user()?;
    let prior_state = store.read_environment(&owner_id, &environment_id)?;
    let prior_operation_record = prior_docker_operation_record(&store, prior_state.as_ref())?;
    if let Some(prior) = prior_operation_record.as_ref()
        && !prior.kubernetes_targets.is_empty()
        && (prior.configuration_digest != *configuration.configuration_digest()
            || prior.target != target
            || !same_kubernetes_declarations(&kubernetes_declarations, &prior.kubernetes_targets))
    {
        return Err(HostControlError::invalid(
            "stop the ready environment before changing its active Kubernetes target declaration",
        )
        .into());
    }
    let prior_replaceable_compute = prior_replaceable_compute_ownership(
        prior_state.as_ref(),
        &owner_id,
        &environment_id,
        &target,
    );
    let creation_nonce = creation_nonce(
        &owner_id,
        &environment_id,
        workspace.workspace_id(),
        target.fingerprint(),
    )?;
    let image = if let Some((reference, digest)) = configuration.prebuilt_image() {
        ContainerImage::new(format!("{reference}@{digest}"))?
    } else {
        let context = build_context.as_ref().ok_or_else(|| {
            HostControlError::invalid("the custom image build has no bound project context")
        })?;
        let build_plan = environment.image_build_plan().ok_or_else(|| {
            HostControlError::invalid("the custom image build has no compiled build plan")
        })?;
        let platform = match discovery.runtime.host_architecture {
            DockerHostArchitecture::Amd64 => Platform::LinuxAmd64,
            DockerHostArchitecture::Arm64 => Platform::LinuxArm64,
        };
        DockerProjectImageBuilder::new(target.clone())
            .build(context, build_plan, platform)?
            .image()
            .clone()
    };
    let mut ensure = EnsureWorkspaceRequest::new(
        owner_id.clone(),
        environment_id.clone(),
        creation_nonce,
        image,
        environment.runtime_user(),
        workspace,
    )?
    .with_dev_container_attach(DevContainerAttachIdentity::for_project_root(project_root)?)
    .with_projections(projection_mounts, projection_environment)?
    .with_runtime_resources(environment.resources().clone())?;
    if let Some(ownership) = prior_replaceable_compute {
        ensure = ensure.with_prior_replaceable_compute_ownership(ownership);
    }
    if configuration.network_control_enabled() {
        return Err(HostControlError::backend_unsupported().into());
    }
    ensure = ensure
        .with_unrestricted_network()
        .with_runtime_security(runtime_security)?;
    ensure = configure_engine_authority(ensure, &configuration, &target, private_engine_plan)?;

    let mut journal = store.open_or_create_journal(&owner_id, &environment_id)?;
    let ensure_intent = Digest::of_json(&json!({
        "kind": "ensure-workspace",
        "configuration": configuration.configuration_digest(),
        "target": target.fingerprint(),
        "environment": environment.environment_id(),
        "devContainerAttach": Digest::of_json(&json!(
            ensure
                .dev_container_attach
                .as_ref()
                .expect("the project activation always binds Dev Containers attach identity")
        ))?,
    }))?;
    let response = invoke_foundation(
        &mut provider,
        &mut journal,
        "ensure-workspace",
        ensure_intent,
        DockerFoundationRequest::EnsureWorkspace(ensure),
    )?;
    let resources = workspace_response(response)?;
    let resources = if resources.running {
        resources
    } else {
        let start_intent = Digest::of_json(&json!({
            "kind": "start-workspace",
            "resources": &resources,
        }))?;
        workspace_response(invoke_foundation(
            &mut provider,
            &mut journal,
            "start-workspace",
            start_intent,
            DockerFoundationRequest::Start(resources),
        )?)?
    };
    for file in projection_files {
        provider
            .publish_projection_file(&resources, file)
            .map_err(provider_failure)?;
    }

    let prior_kubernetes_targets = prior_operation_record
        .as_ref()
        .filter(|record| {
            record.configuration_digest == *configuration.configuration_digest()
                && record.target == target
                && same_kubernetes_declarations(
                    &kubernetes_declarations,
                    &record.kubernetes_targets,
                )
        })
        .map(|record| record.kubernetes_targets.clone())
        .unwrap_or_default();
    let (kubernetes_targets, created_kubernetes_targets) = activate_kubernetes_targets(
        &mut provider,
        &resources,
        &kubernetes_declarations,
        &local_project_root,
        host_home.as_deref().unwrap_or(&local_project_root),
        &prior_kubernetes_targets,
    )?;
    let accepted_plan_fingerprint = prior_operation_record
        .as_ref()
        .filter(|record| {
            !prior_kubernetes_targets.is_empty()
                && kubernetes_targets == prior_kubernetes_targets
                && record.configuration_digest == *configuration.configuration_digest()
                && record.target == target
        })
        .map_or_else(
            || plan.fingerprint().clone(),
            |record| record.plan_fingerprint.clone(),
        );

    let prior_authentication_source_version = prior_operation_record
        .as_ref()
        .filter(|record| {
            record.configuration_digest == *configuration.configuration_digest()
                && record.plan_fingerprint == accepted_plan_fingerprint
                && record.target == target
        })
        .and_then(|record| record.authentication_source_version.clone());
    let mut operation_record = DockerOperationRecord::new(
        configuration.configuration_digest().clone(),
        accepted_plan_fingerprint.clone(),
        target,
        resources.clone(),
        prior_authentication_source_version,
    )?;
    operation_record.replace_kubernetes_targets(kubernetes_targets)?;
    let resource_evidence = match store_docker_operation_record(&store, &operation_record) {
        Ok(evidence) => evidence,
        Err(error) => {
            let cleanup = remove_recorded_kubernetes_targets(
                &mut provider,
                &resources,
                &created_kubernetes_targets,
                &local_project_root,
                host_home.as_deref().unwrap_or(&local_project_root),
            );
            return cleanup.map_or_else(Err, |()| Err(error));
        }
    };

    let state = match environment_state(
        &discovery,
        &resources,
        accepted_plan_fingerprint,
        resource_evidence.clone(),
        current_timestamp(),
    ) {
        Ok(state) => state,
        Err(error) => {
            remove_recorded_kubernetes_targets(
                &mut provider,
                &resources,
                &created_kubernetes_targets,
                &local_project_root,
                host_home.as_deref().unwrap_or(&local_project_root),
            )?;
            if prior_state
                .as_ref()
                .and_then(|state| state.image.as_ref())
                .is_none_or(|image| image.evidence != resource_evidence)
            {
                store.remove_contract_record(&resource_evidence)?;
            }
            return Err(error);
        }
    };
    if let Err(error) = store.write_environment(&state) {
        remove_recorded_kubernetes_targets(
            &mut provider,
            &resources,
            &created_kubernetes_targets,
            &local_project_root,
            host_home.as_deref().unwrap_or(&local_project_root),
        )?;
        if prior_state
            .as_ref()
            .and_then(|state| state.image.as_ref())
            .is_none_or(|image| image.evidence != resource_evidence)
        {
            store.remove_contract_record(&resource_evidence)?;
        }
        return Err(error.into());
    }
    remove_replaced_operation_record(&store, prior_state.as_ref(), &state)?;

    Ok(ActiveDockerEnvironment {
        provider,
        resources,
        journal,
        store,
        state,
        host_architecture: discovery.runtime.host_architecture,
        radio_enabled,
        codex_version: configuration.codex_version().to_owned(),
        authentication,
        operation_record,
    })
}

/// Reopen the exact accepted environment for a Radio service restart.
/// Recompiling here would create a new plan from fresh provider observations;
/// a changed plan requires an explicit local rebind instead.
pub(crate) fn restore_accepted_radio_environment(
    expected_project_id: &str,
    expected_environment_id: &str,
    expected_primary_container_id: &str,
    expected_plan_fingerprint: &Digest,
) -> Result<(ActiveDockerEnvironment, AcceptedCodexRuntime), CommandError> {
    let project_root = std::env::current_dir()
        .map_err(|_| HostControlError::invalid("the native host workspace is unavailable"))?;
    let configuration = ConfigurationDocument::from_path(project_root.join(CONFIGURATION_PATH))?;
    if !configuration.radio_enabled() {
        return Err(
            HostControlError::invalid("the accepted environment no longer enables Radio").into(),
        );
    }
    let owner_id = Id::new(configuration.project_id())?;
    let environment_id = Id::new(expected_environment_id)?;
    if owner_id.as_str() != expected_project_id {
        return Err(
            HostControlError::invalid("the accepted Radio project identity has changed").into(),
        );
    }

    let target = selected_target(&configuration)?;
    let store = OperationsStore::for_current_user()?;
    let state = store
        .read_environment(&owner_id, &environment_id)?
        .ok_or_else(|| {
            HostControlError::invalid("the accepted Radio environment is unavailable")
        })?;
    let operation_record = load_docker_operation_record(&store, &state)?;
    if state.lifecycle != LifecycleState::Ready
        || state.plan_fingerprint.as_ref() != Some(expected_plan_fingerprint)
        || operation_record.configuration_digest != *configuration.configuration_digest()
        || operation_record.plan_fingerprint != *expected_plan_fingerprint
        || operation_record.target != target
        || operation_record
            .resources
            .container_ownership
            .resource_id
            .as_str()
            != expected_primary_container_id
        || !operation_record.resources.running
    {
        return Err(HostControlError::invalid(
            "the accepted Radio environment or plan has changed",
        )
        .into());
    }

    let mut provider = DockerFoundationProvider::new(target.clone());
    let (discovery, _) = discover(&mut provider, &target)?;
    let discovery_digest = Digest::of_json(
        &serde_json::to_value(&discovery)
            .expect("a typed Docker discovery result always serializes"),
    )?;
    let backend = state.backend.as_ref().ok_or_else(|| {
        HostControlError::invalid("the accepted Radio backend record is unavailable")
    })?;
    let runtime_name = match discovery.runtime.product {
        DockerProduct::DockerDesktop => "docker-desktop",
        DockerProduct::OrbStack => "orbstack",
    };
    if backend.verdict != CompatibilityVerdict::Compatible
        || backend.runtime_name.as_str() != runtime_name
        || backend.runtime_version != discovery.runtime.version
        || backend.target_fingerprint != *target.fingerprint()
        || backend.evidence.record_digest != discovery_digest
    {
        return Err(
            HostControlError::invalid("the accepted Radio backend facts have changed").into(),
        );
    }

    let codex = state.codex.as_ref().ok_or_else(|| {
        HostControlError::invalid("the accepted Radio Codex runtime is unavailable")
    })?;
    if codex.verdict != CompatibilityVerdict::Compatible
        || codex.native_client_version != codex.environment_runtime_version
    {
        return Err(
            HostControlError::invalid("the accepted Radio Codex runtime is incompatible").into(),
        );
    }
    let accepted_codex = AcceptedCodexRuntime {
        runtime_digest: codex.environment_runtime_digest.clone(),
        release: codex.environment_runtime_version.clone(),
    };

    let mut journal = store.open_or_create_journal(&owner_id, &environment_id)?;
    let inspect_intent = Digest::of_json(&json!({
        "kind": "restore-radio-environment",
        "plan": expected_plan_fingerprint,
        "resources": &operation_record.resources,
    }))?;
    let response = invoke_foundation(
        &mut provider,
        &mut journal,
        &format!(
            "restore-radio-environment-{}",
            &expected_plan_fingerprint.as_str()[7..31]
        ),
        inspect_intent,
        DockerFoundationRequest::Inspect(operation_record.resources.clone()),
    )?;
    if workspace_response(response)? != operation_record.resources {
        return Err(HostControlError::provider_contract_mismatch().into());
    }

    let active = ActiveDockerEnvironment {
        provider,
        resources: operation_record.resources.clone(),
        journal,
        store,
        state,
        host_architecture: discovery.runtime.host_architecture,
        radio_enabled: true,
        codex_version: configuration.codex_version().to_owned(),
        authentication: None,
        operation_record,
    };
    Ok((active, accepted_codex))
}

fn prior_replaceable_compute_ownership(
    state: Option<&EnvironmentStateRecord>,
    owner_id: &Id,
    environment_id: &Id,
    target: &DockerTarget,
) -> Option<OwnershipProof> {
    let state = state?;
    let backend = state.backend.as_ref()?;
    if &state.project_id != owner_id
        || &state.environment_id != environment_id
        || state.session.is_some()
        || !matches!(
            state.lifecycle,
            LifecycleState::Ready | LifecycleState::Stopped
        )
        || backend.provider != "docker"
        || backend.target_fingerprint != *target.fingerprint()
    {
        return None;
    }

    let mut primary = state.resources.iter().filter(|resource| {
        resource.resource_kind.as_str() == "primary-container"
            && resource.durability.scope == DurabilityScope::Compute
            && resource.durability.disposition == DurabilityDisposition::Replaceable
            && resource.observed_ownership.as_ref() == Some(&resource.recorded_ownership)
    });
    let ownership = primary.next()?.recorded_ownership.clone();
    if primary.next().is_some() || &ownership.owner_id != owner_id {
        return None;
    }
    Some(ownership)
}

fn creation_nonce(
    owner_id: &Id,
    environment_id: &Id,
    workspace_id: &str,
    target_fingerprint: &Digest,
) -> Result<Id, CommandError> {
    let identity = Digest::of_json(&json!({
        "owner": owner_id,
        "environment": environment_id,
        "workspace": workspace_id,
        "target": target_fingerprint,
    }))?;
    Id::new(format!("creation-{}", &identity.as_str()[7..31])).map_err(Into::into)
}

pub(crate) fn store_docker_operation_record(
    store: &OperationsStore,
    record: &DockerOperationRecord,
) -> Result<ContractRecordReference, CommandError> {
    record.validate()?;
    let value =
        serde_json::to_value(record).map_err(|_| HostControlError::provider_contract_mismatch())?;
    let reference = ContractRecordReference::new(
        "IFC-HOST-CONTROL-OPERATIONS-001",
        "1.0.0",
        "docker-operation-record",
        record.resources.container_ownership.resource_id.as_str(),
        Digest::of_json(&value)?,
    )?;
    let bytes =
        serde_json::to_vec(&value).map_err(|_| HostControlError::provider_contract_mismatch())?;
    store.write_contract_record(&reference, &bytes)?;
    Ok(reference)
}

pub(crate) fn load_docker_operation_record(
    store: &OperationsStore,
    state: &EnvironmentStateRecord,
) -> Result<DockerOperationRecord, CommandError> {
    let reference = &state
        .image
        .as_ref()
        .ok_or_else(|| HostControlError::invalid("selected environment has no image record"))?
        .evidence;
    if reference.interface_id.as_str() != "IFC-HOST-CONTROL-OPERATIONS-001"
        || reference.contract_version != "1.0.0"
        || reference.record_type.as_str() != "docker-operation-record"
    {
        return Err(HostControlError::invalid(
            "selected environment must be started once by this build before the operation",
        )
        .into());
    }
    let bytes = store.read_contract_record(reference)?;
    let record: DockerOperationRecord = serde_json::from_slice(&bytes)
        .map_err(|_| HostControlError::provider_contract_mismatch())?;
    record.validate()?;
    let backend = state.backend.as_ref().ok_or_else(|| {
        HostControlError::invalid("selected environment has no backend compatibility record")
    })?;
    let image = state.image.as_ref().expect("image presence was checked");
    if state.project_id != record.resources.owner_id
        || state.environment_id != record.resources.environment_id
        || state.plan_fingerprint.as_ref() != Some(&record.plan_fingerprint)
        || backend.target_fingerprint != record.resources.target_fingerprint
        || image.digest != record.resources.image.digest()
        || reference.record_id != record.resources.container_ownership.resource_id
    {
        return Err(HostControlError::provider_contract_mismatch().into());
    }
    Ok(record)
}

fn prior_docker_operation_record(
    store: &OperationsStore,
    state: Option<&EnvironmentStateRecord>,
) -> Result<Option<DockerOperationRecord>, CommandError> {
    let Some(state) = state else {
        return Ok(None);
    };
    let Some(reference) = state.image.as_ref().map(|image| &image.evidence) else {
        return Ok(None);
    };
    if reference.record_type.as_str() != "docker-operation-record"
        || reference.interface_id.as_str() != "IFC-HOST-CONTROL-OPERATIONS-001"
    {
        return Ok(None);
    }
    load_docker_operation_record(store, state).map(Some)
}

fn environment_state(
    discovery: &spacesuit_provider_docker::DockerDiscovery,
    resources: &DockerResourceSet,
    plan_fingerprint: Digest,
    resource_evidence: ContractRecordReference,
    updated_at: String,
) -> Result<EnvironmentStateRecord, CommandError> {
    let discovery_evidence = ContractRecordReference::new(
        "IFC-BACKEND-DOCKER-PROVIDER-001",
        "1.0.0",
        "docker-discovery",
        discovery.target.target_id().as_str(),
        Digest::of_json(
            &serde_json::to_value(discovery)
                .expect("a typed Docker discovery result always serializes"),
        )?,
    )?;
    let runtime_name = match discovery.runtime.product {
        DockerProduct::DockerDesktop => "docker-desktop",
        DockerProduct::OrbStack => "orbstack",
    };
    let architecture = match discovery.runtime.host_architecture {
        DockerHostArchitecture::Arm64 => TargetArchitecture::Arm64,
        DockerHostArchitecture::Amd64 => TargetArchitecture::Amd64,
    };
    let observations = resource_observations(resources)?;
    EnvironmentStateRecord::new(
        resources.owner_id.clone(),
        resources.environment_id.clone(),
        LifecycleState::Ready,
        Some(plan_fingerprint),
        ResolvedSchemaVersions::current(),
        Some(BackendCompatibility {
            provider: "docker".to_owned(),
            runtime_name: Id::new(runtime_name)?,
            runtime_version: discovery.runtime.version.clone(),
            target_fingerprint: resources.target_fingerprint.clone(),
            evidence: discovery_evidence,
            verdict: CompatibilityVerdict::Compatible,
        }),
        Some(ImageCompatibility {
            digest: resources.image.digest(),
            architecture,
            evidence: resource_evidence,
            verdict: CompatibilityVerdict::Compatible,
        }),
        None,
        None,
        observations,
        updated_at,
    )
    .map_err(Into::into)
}

fn resource_observations(
    resources: &DockerResourceSet,
) -> Result<Vec<ResourceObservation>, CommandError> {
    let mut observations = vec![
        resource_observation(
            "primary-container",
            &resources.container_ownership,
            DurabilityScope::Compute,
            DurabilityDisposition::Replaceable,
            resources.running,
        )?,
        resource_observation(
            "workspace-volume",
            &resources.volume_ownership,
            DurabilityScope::Workspace,
            DurabilityDisposition::Durable,
            resources.running,
        )?,
        resource_observation(
            "codex-session-volume",
            &resources.codex_session_volume_ownership,
            DurabilityScope::CodexSession,
            DurabilityDisposition::Durable,
            resources.running,
        )?,
    ];
    if let Some(ownership) = &resources.network_ownership {
        observations.push(resource_observation(
            "environment-network",
            ownership,
            DurabilityScope::Compute,
            DurabilityDisposition::Replaceable,
            resources.running,
        )?);
    }
    if let Some(engine) = &resources.private_engine {
        let disposition = match resources.engine_authority.private().durability() {
            DockerEngineDurability::Durable => DurabilityDisposition::Durable,
            DockerEngineDurability::Replaceable => DurabilityDisposition::Replaceable,
            DockerEngineDurability::Ephemeral => DurabilityDisposition::Ephemeral,
            DockerEngineDurability::NotApplicable => {
                return Err(HostControlError::provider_contract_mismatch().into());
            }
        };
        for (kind, ownership) in [
            ("private-engine-container", &engine.container_ownership),
            (
                "private-engine-state-volume",
                &engine.state_volume_ownership,
            ),
            (
                "private-engine-socket-volume",
                &engine.socket_volume_ownership,
            ),
        ] {
            observations.push(resource_observation(
                kind,
                ownership,
                DurabilityScope::Engine,
                disposition,
                engine.running,
            )?);
        }
    }
    Ok(observations)
}

pub(crate) fn persist_docker_operation_state(
    store: &OperationsStore,
    state: &mut EnvironmentStateRecord,
    record: &DockerOperationRecord,
    lifecycle: LifecycleState,
) -> Result<(), CommandError> {
    record.validate()?;
    if state.project_id != record.resources.owner_id
        || state.environment_id != record.resources.environment_id
        || state.plan_fingerprint.as_ref() != Some(&record.plan_fingerprint)
        || (lifecycle == LifecycleState::Ready) != record.resources.running
    {
        return Err(HostControlError::provider_contract_mismatch().into());
    }
    let previous_evidence = state.image.as_ref().map(|image| image.evidence.clone());
    let evidence = store_docker_operation_record(store, record)?;
    state.lifecycle = lifecycle;
    state
        .image
        .as_mut()
        .ok_or_else(HostControlError::provider_contract_mismatch)?
        .evidence = evidence;
    state.resources = resource_observations(&record.resources)?;
    state.updated_at = current_timestamp();
    state.validate()?;
    store.write_environment(state)?;
    if let Some(previous) = previous_evidence
        && previous.record_type.as_str() == "docker-operation-record"
        && previous.record_digest
            != state
                .image
                .as_ref()
                .expect("image was checked")
                .evidence
                .record_digest
    {
        store.remove_contract_record(&previous)?;
    }
    Ok(())
}

pub(crate) fn remove_docker_environment(
    store: &OperationsStore,
    state: &mut EnvironmentStateRecord,
    preview: &DestructivePreview,
    authorization: &Id,
) -> Result<DockerCleanupReceipt, CommandError> {
    if state.lifecycle != LifecycleState::Stopped {
        return Err(HostControlError::invalid(
            "Docker cleanup requires the selected environment to be stopped",
        )
        .into());
    }
    let scope = OperationScope::Environment {
        project_id: state.project_id.clone(),
        environment_id: state.environment_id.clone(),
    };
    let current = DestructivePreview::new(
        DestructiveOperation::Remove,
        scope,
        state.plan_fingerprint.clone(),
        preview.selected_scopes.clone(),
        &state.resources,
    )?;
    if preview.operation != DestructiveOperation::Remove
        || preview.preview_digest != current.preview_digest
        || preview.destructive_authorization_id != *authorization
        || current.destructive_authorization_id != *authorization
    {
        return Err(HostControlError::destructive_refused().into());
    }

    let record = load_docker_operation_record(store, state)?;
    if record.resources().running {
        return Err(HostControlError::provider_contract_mismatch().into());
    }
    let recorded_observations = resource_observations(record.resources())?;
    let recorded = DestructivePreview::new(
        DestructiveOperation::Remove,
        current.scope.clone(),
        state.plan_fingerprint.clone(),
        current.selected_scopes.clone(),
        &recorded_observations,
    )?;
    if recorded.preview_digest != current.preview_digest
        || recorded.candidates.iter().any(|candidate| {
            current
                .selected_scopes
                .contains(&candidate.durability.scope)
                && !candidate.is_selected()
        })
    {
        return Err(HostControlError::destructive_refused().into());
    }

    let mut docker_scopes = BTreeSet::new();
    for scope in &current.selected_scopes {
        docker_scopes.insert(match scope {
            DurabilityScope::Compute => DockerCleanupScope::Compute,
            DurabilityScope::Workspace => DockerCleanupScope::Workspace,
            DurabilityScope::CodexSession => DockerCleanupScope::CodexSession,
            DurabilityScope::Engine => DockerCleanupScope::Engine,
            _ => return Err(HostControlError::backend_unsupported().into()),
        });
    }
    let request = RemoveWorkspaceRequest::new(
        record.resources().clone(),
        authorization.clone(),
        docker_scopes.clone(),
    )?;
    let mut provider = DockerFoundationProvider::new(record.target().clone());
    let mut journal = store
        .open_existing_journal(&state.project_id, &state.environment_id)?
        .ok_or_else(|| {
            HostControlError::invalid("selected environment has no operation journal")
        })?;
    let response = invoke_foundation(
        &mut provider,
        &mut journal,
        "remove-workspace",
        current.preview_digest.clone(),
        DockerFoundationRequest::Remove(request),
    )?;
    let receipt = match response.payload {
        DockerFoundationResponse::Cleanup(receipt) => receipt,
        _ => return Err(HostControlError::provider_contract_mismatch().into()),
    };
    let selected: BTreeSet<_> = current
        .selected_candidates()
        .map(|candidate| candidate.ownership.resource_id.clone())
        .collect();
    let removed: BTreeSet<_> = receipt
        .removed_resources
        .iter()
        .map(|ownership| ownership.resource_id.clone())
        .collect();
    if receipt.destructive_authorization_id != *authorization
        || receipt.authorized_scopes != docker_scopes
        || selected != removed
        || receipt.target_fingerprint != *record.target().fingerprint()
        || receipt.owner_id != state.project_id
        || receipt.environment_id != state.environment_id
    {
        return Err(HostControlError::provider_contract_mismatch().into());
    }

    state
        .resources
        .retain(|resource| !removed.contains(&resource.recorded_ownership.resource_id));
    state.lifecycle = if state.resources.is_empty() {
        LifecycleState::Absent
    } else {
        LifecycleState::Stopped
    };
    state.codex = None;
    state.session = None;
    state.updated_at = current_timestamp();
    let removed_record = if state.resources.is_empty() {
        let reference = state.image.as_ref().map(|image| image.evidence.clone());
        state.plan_fingerprint = None;
        state.backend = None;
        state.image = None;
        reference
    } else {
        None
    };
    state.validate()?;
    store.write_environment(state)?;
    if let Some(reference) = removed_record {
        store.remove_contract_record(&reference)?;
    }
    Ok(receipt)
}

fn remove_replaced_operation_record(
    store: &OperationsStore,
    previous: Option<&EnvironmentStateRecord>,
    current: &EnvironmentStateRecord,
) -> Result<(), CommandError> {
    let Some(previous) = previous.and_then(|state| state.image.as_ref()) else {
        return Ok(());
    };
    let Some(current) = current.image.as_ref() else {
        return Ok(());
    };
    if previous.evidence.record_type.as_str() == "docker-operation-record"
        && previous.evidence.record_digest != current.evidence.record_digest
    {
        store.remove_contract_record(&previous.evidence)?;
    }
    Ok(())
}

fn resource_observation(
    resource_kind: &str,
    ownership: &spacesuit_core::host_control::OwnershipProof,
    scope: DurabilityScope,
    disposition: DurabilityDisposition,
    active: bool,
) -> Result<ResourceObservation, CommandError> {
    Ok(ResourceObservation {
        resource_kind: Id::new(resource_kind)?,
        recorded_ownership: ownership.clone(),
        observed_ownership: Some(ownership.clone()),
        durability: DurabilityDecision::new(scope, disposition, true)?,
        activity: if active {
            ResourceActivity::Active
        } else {
            ResourceActivity::Inactive
        },
        retained_dependency: false,
        estimated_bytes: None,
    })
}

fn configured_runtime_security(
    configuration: &ConfigurationDocument,
    target: &DockerTarget,
) -> Result<DockerRuntimeSecurityIntent, CommandError> {
    if configuration.host_engine_access() == "mediated"
        || configuration.private_registries_requested()
        || configuration.gpus_requested()
        || (configuration.private_engine_access() == "allow"
            && target.product() != DockerProduct::DockerDesktop)
    {
        return Err(HostControlError::backend_unsupported().into());
    }
    let runtime = configuration.runtime_security();
    let seccomp = match runtime.seccomp {
        RuntimeSeccompConfiguration::RuntimeDefault => DockerSeccompIntent::RuntimeDefault,
        RuntimeSeccompConfiguration::Unconfined { acknowledged } => {
            DockerSeccompIntent::Unconfined { acknowledged }
        }
        RuntimeSeccompConfiguration::Custom { .. } => {
            return Err(HostControlError::backend_unsupported().into());
        }
    };
    let user_namespace = match runtime.user_namespace {
        RuntimeUserNamespaceConfiguration::RuntimeDefault => {
            DockerUserNamespaceIntent::RuntimeDefault
        }
        RuntimeUserNamespaceConfiguration::Host => DockerUserNamespaceIntent::Host,
        RuntimeUserNamespaceConfiguration::Private => {
            return Err(HostControlError::backend_unsupported().into());
        }
    };
    let host_namespaces = runtime
        .host_namespaces
        .into_iter()
        .map(|namespace| match namespace {
            RuntimeHostNamespace::Network => DockerHostNamespace::Network,
            RuntimeHostNamespace::Pid => DockerHostNamespace::Pid,
            RuntimeHostNamespace::Ipc => DockerHostNamespace::Ipc,
            RuntimeHostNamespace::Uts => DockerHostNamespace::Uts,
            RuntimeHostNamespace::Cgroup => DockerHostNamespace::Cgroup,
        })
        .collect();
    let intent = DockerRuntimeSecurityIntent {
        privileged: runtime.privileged,
        no_new_privileges: runtime.no_new_privileges,
        capability_add: runtime.linux_capabilities.add.into_iter().collect(),
        capability_drop: runtime.linux_capabilities.drop.into_iter().collect(),
        seccomp,
        user_namespace,
        host_namespaces,
        sys_ptrace: runtime.debugging.sys_ptrace,
    };
    intent.validate()?;
    Ok(intent)
}

fn configure_engine_authority(
    ensure: EnsureWorkspaceRequest,
    configuration: &ConfigurationDocument,
    target: &DockerTarget,
    private_engine_plan: Option<DockerPrivateEnginePlan>,
) -> Result<EnsureWorkspaceRequest, CommandError> {
    let host = match configuration.host_engine_access() {
        "deny" => DockerHostEngineRequest::deny(),
        "raw" => {
            DockerHostEngineRequest::raw(DockerHostEngineEndpointIdentity::selected_backend(target))
        }
        "mediated" => return Err(HostControlError::backend_unsupported().into()),
        _ => return Err(HostControlError::provider_contract_mismatch().into()),
    };
    match configuration.private_engine_access() {
        "deny" => {
            if private_engine_plan.is_some() {
                return Err(HostControlError::provider_contract_mismatch().into());
            }
            ensure
                .with_engine_authority(
                    target,
                    DockerEngineAuthorityRequest::new(
                        host,
                        DockerPrivateEngineRequest::deny(),
                        target,
                    )?,
                )
                .map_err(Into::into)
        }
        "allow" => {
            let durability = match configuration.private_engine_durability() {
                "durable" => DockerEngineDurability::Durable,
                "replaceable" => DockerEngineDurability::Replaceable,
                "ephemeral" => DockerEngineDurability::Ephemeral,
                _ => return Err(HostControlError::provider_contract_mismatch().into()),
            };
            let plan =
                private_engine_plan.ok_or_else(HostControlError::provider_contract_mismatch)?;
            ensure
                .with_private_engine(target, host, durability, plan)
                .map_err(Into::into)
        }
        _ => Err(HostControlError::provider_contract_mismatch().into()),
    }
}

fn configured_private_engine_plan(
    configuration: &ConfigurationDocument,
) -> Result<Option<DockerPrivateEnginePlan>, CommandError> {
    match configuration.private_engine_access() {
        "deny" => Ok(None),
        "allow" => {
            let resources = configuration
                .private_engine_resources()
                .ok_or_else(HostControlError::provider_contract_mismatch)?;
            let plan = DockerPrivateEnginePlan::docker_desktop_rootless_dind(
                ContainerImage::new(PRIVATE_ENGINE_IMAGE)?,
                PRIVATE_ENGINE_STORAGE_DRIVER,
                Some(PRIVATE_ENGINE_SNAPSHOTTER.to_owned()),
            )?
            .with_runtime_resources(resources)?;
            Ok(Some(plan))
        }
        _ => Err(HostControlError::provider_contract_mismatch().into()),
    }
}

fn private_engine_mechanism(
    configuration: &ConfigurationDocument,
) -> Result<PrivateEngineMechanism, CommandError> {
    match configuration.private_engine_access() {
        "deny" => Ok(PrivateEngineMechanism::Denied),
        "allow" => Ok(PrivateEngineMechanism::Available(
            DockerPrivateEngineFacts::new(
                AuthorityDockerDaemonMode::Rootless,
                PRIVATE_ENGINE_STORAGE_DRIVER,
                Some(PRIVATE_ENGINE_SNAPSHOTTER.to_owned()),
                [
                    PrivateEngineRequirement::Privileged,
                    PrivateEngineRequirement::NoNewPrivilegesDisabled,
                    PrivateEngineRequirement::SeccompUnconfined,
                ],
            )?,
        )),
        _ => Err(HostControlError::provider_contract_mismatch().into()),
    }
}

fn selected_target(configuration: &ConfigurationDocument) -> Result<DockerTarget, CommandError> {
    let product = match configuration.docker_product() {
        "docker-desktop" => DockerProduct::DockerDesktop,
        "orbstack" => DockerProduct::OrbStack,
        _ => return Err(HostControlError::provider_contract_mismatch().into()),
    };
    DockerTarget::new(product, configuration.docker_context()).map_err(Into::into)
}

fn discover(
    provider: &mut DockerFoundationProvider,
    target: &DockerTarget,
) -> Result<(spacesuit_provider_docker::DockerDiscovery, Timestamp), CommandError> {
    let observed_at = Timestamp::now();
    let response = provider
        .invoke(ProviderRequest {
            operation_id: Id::new(format!(
                "discover-{}",
                &target.fingerprint().as_str()[7..31]
            ))?,
            idempotency_key: Id::new(format!(
                "discover-{}-key",
                &target.fingerprint().as_str()[7..31]
            ))?,
            intent_digest: Digest::of_json(&json!({
                "kind": "discover",
                "target": target.fingerprint(),
            }))?,
            payload: DockerFoundationRequest::Discover,
        })
        .map_err(provider_failure)?;
    require_success(&response)?;
    match response.payload {
        DockerFoundationResponse::Discovery(discovery) => Ok((discovery, observed_at)),
        _ => Err(HostControlError::provider_contract_mismatch().into()),
    }
}

fn backend_observations(
    configuration: &ConfigurationDocument,
    discovery: &spacesuit_provider_docker::DockerDiscovery,
    observed_at: &str,
    valid_until: &str,
) -> Result<spacesuit_core::configuration::BackendCapabilityInput, CommandError> {
    let evidence = Digest::of_json(
        &serde_json::to_value(discovery)
            .expect("a typed Docker discovery result always serializes"),
    )?;
    let host_access = match configuration.host_engine_access() {
        "deny" => HostEngineAccess::Deny,
        "mediated" => HostEngineAccess::Mediated,
        "raw" => HostEngineAccess::Raw,
        _ => return Err(HostControlError::provider_contract_mismatch().into()),
    };
    let host_support = if host_access == HostEngineAccess::Mediated {
        ObservationSupport::Unsupported
    } else {
        ObservationSupport::Supported
    };
    let mut facts = vec![
        ReferenceCapabilityFact::new(
            configuration,
            "capabilities.engines.host",
            host_support,
            ObservationConsistency::Consistent,
            ReferenceMechanism::DockerHostEngine(host_access),
            evidence.clone(),
        )?,
        ReferenceCapabilityFact::new(
            configuration,
            "capabilities.engines.private",
            ObservationSupport::Supported,
            ObservationConsistency::Consistent,
            ReferenceMechanism::DockerPrivateEngine(private_engine_mechanism(configuration)?),
            evidence,
        )?,
    ];
    for capability in [
        "capabilities.hostInputs.copied",
        "capabilities.hostInputs.generated",
        "capabilities.hostInputs.liveReadOnly",
        "capabilities.hostInputs.liveReadWrite",
        "capabilities.hostInputs.environment",
        "capabilities.hostInputs.contexts",
        "capabilities.credentials.secrets",
    ] {
        facts.push(ReferenceCapabilityFact::new(
            configuration,
            capability,
            ObservationSupport::Supported,
            ObservationConsistency::Consistent,
            ReferenceMechanism::DockerNative,
            Digest::of_json(&json!({
                "discovery": discovery,
                "mechanism": "docker-native-projection",
                "capability": capability,
            }))?,
        )?);
    }
    for (capability, control) in [
        (
            "capabilities.privilege.runtime.privileged",
            RuntimeControl::Privileged,
        ),
        (
            "capabilities.privilege.runtime.noNewPrivileges",
            RuntimeControl::NoNewPrivileges,
        ),
        (
            "capabilities.privilege.runtime.linuxCapabilities",
            RuntimeControl::LinuxCapabilities,
        ),
        (
            "capabilities.privilege.runtime.seccomp",
            RuntimeControl::Seccomp,
        ),
        (
            "capabilities.privilege.runtime.userNamespace",
            RuntimeControl::UserNamespace,
        ),
        (
            "capabilities.privilege.runtime.hostNamespaces",
            RuntimeControl::HostNamespaces,
        ),
        (
            "capabilities.privilege.runtime.debugging.sysPtrace",
            RuntimeControl::SysPtrace,
        ),
    ] {
        facts.push(ReferenceCapabilityFact::new(
            configuration,
            capability,
            ObservationSupport::Supported,
            ObservationConsistency::Consistent,
            ReferenceMechanism::DockerRuntime(control),
            Digest::of_json(&json!({
                "discovery": discovery,
                "mechanism": "docker-runtime-security",
                "capability": capability,
            }))?,
        )?);
    }
    ReferenceProviderSnapshot::new(ProviderKind::Docker, observed_at, valid_until, facts)?
        .into_backend_input()
        .map_err(Into::into)
}

fn kubernetes_backend_observations(
    configuration: &ConfigurationDocument,
    observed_at: &str,
    valid_until: &str,
) -> Result<Option<spacesuit_core::configuration::BackendCapabilityInput>, CommandError> {
    if !configuration.kubernetes_identity_enabled() {
        return Ok(None);
    }
    let evidence = Digest::of_json(&json!({
        "interface": "IFC-KUBERNETES-TARGETS-ACCESS-001",
        "contractVersion": "1.0.0",
        "adapter": env!("CARGO_PKG_VERSION"),
    }))?;
    let fact = ReferenceCapabilityFact::new(
        configuration,
        "capabilities.kubernetesIdentity",
        ObservationSupport::Supported,
        ObservationConsistency::Consistent,
        ReferenceMechanism::KubernetesTarget,
        evidence,
    )?;
    ReferenceProviderSnapshot::new(
        ProviderKind::KubernetesTargets,
        observed_at,
        valid_until,
        vec![fact],
    )?
    .into_backend_input()
    .map(Some)
    .map_err(Into::into)
}

fn bind_kubernetes_host_paths(
    declarations: &mut [KubernetesTargetDeclaration],
    project_root: &Path,
) -> Result<Option<PathBuf>, CommandError> {
    if declarations.is_empty() {
        return Ok(None);
    }
    let host_home = dirs::home_dir()
        .ok_or_else(|| HostControlError::invalid("native user home directory is unavailable"))?;
    for declaration in declarations {
        let source = declaration.source.resolve(project_root, &host_home)?;
        declaration.source = HostPathSelection {
            base: HostPathBase::Absolute,
            path: source.to_string_lossy().into_owned(),
        };
        declaration.allowed_referenced_roots = declaration
            .allowed_referenced_roots
            .iter()
            .map(|root| {
                root.resolve(project_root, &host_home)
                    .map(|path| HostPathSelection {
                        base: HostPathBase::Absolute,
                        path: path.to_string_lossy().into_owned(),
                    })
            })
            .collect::<Result<Vec<_>, _>>()?;
    }
    Ok(Some(host_home))
}

fn same_kubernetes_declarations(
    current: &[KubernetesTargetDeclaration],
    recorded: &[RecordedKubernetesTarget],
) -> bool {
    current.len() == recorded.len()
        && current.iter().all(|declaration| {
            recorded.iter().any(|recorded| {
                let mut rebound = declaration.clone();
                rebound.plan_fingerprint = recorded.declaration.plan_fingerprint.clone();
                rebound == recorded.declaration
            })
        })
}

fn activate_kubernetes_targets(
    provider: &mut DockerFoundationProvider,
    resources: &DockerResourceSet,
    declarations: &[KubernetesTargetDeclaration],
    project_root: &Path,
    host_home: &Path,
    prior: &[RecordedKubernetesTarget],
) -> Result<(Vec<RecordedKubernetesTarget>, Vec<RecordedKubernetesTarget>), CommandError> {
    for recorded in prior {
        inspect_recorded_kubernetes_target(provider, resources, recorded, project_root, host_home)?;
    }

    let mut result = Vec::with_capacity(declarations.len());
    let mut created = Vec::new();
    for declaration in declarations {
        if let Some(recorded) = prior.iter().find(|recorded| {
            let mut rebound = declaration.clone();
            rebound.plan_fingerprint = recorded.declaration.plan_fingerprint.clone();
            rebound == recorded.declaration
        }) {
            result.push(recorded.clone());
            continue;
        }
        let recorded = match create_recorded_kubernetes_target(
            provider,
            resources,
            declaration,
            project_root,
            host_home,
        ) {
            Ok(recorded) => recorded,
            Err(error) => {
                return match remove_recorded_kubernetes_targets(
                    provider,
                    resources,
                    &created,
                    project_root,
                    host_home,
                ) {
                    Ok(()) => Err(error),
                    Err(cleanup_error) => Err(cleanup_error),
                };
            }
        };
        created.push(recorded.clone());
        result.push(recorded);
    }
    if result.len() != declarations.len() {
        remove_recorded_kubernetes_targets(provider, resources, &created, project_root, host_home)?;
        return Err(HostControlError::provider_contract_mismatch().into());
    }
    Ok((result, created))
}

fn create_recorded_kubernetes_target(
    provider: &mut DockerFoundationProvider,
    resources: &DockerResourceSet,
    declaration: &KubernetesTargetDeclaration,
    project_root: &Path,
    host_home: &Path,
) -> Result<RecordedKubernetesTarget, CommandError> {
    let snapshot = capture_kubeconfig(declaration, project_root, host_home)?;
    let channel = DockerEnvironmentCommandChannel::new(provider, resources.clone());
    let mut controller = KubernetesTargetController::new(channel, declaration.clone());
    let prepared = controller.prepare(snapshot)?;
    let realized = controller.realize(prepared)?;
    let recorded = RecordedKubernetesTarget {
        declaration: declaration.clone(),
        realized,
    };
    Ok(recorded)
}

fn inspect_recorded_kubernetes_target(
    provider: &mut DockerFoundationProvider,
    resources: &DockerResourceSet,
    recorded: &RecordedKubernetesTarget,
    project_root: &Path,
    host_home: &Path,
) -> Result<(), CommandError> {
    let snapshot = capture_kubeconfig(&recorded.declaration, project_root, host_home)?;
    let channel = DockerEnvironmentCommandChannel::new(provider, resources.clone());
    let mut controller = KubernetesTargetController::new(channel, recorded.declaration.clone());
    let prepared = controller.prepare(snapshot)?;
    let inspection =
        controller.inspect(&recorded.realized, &prepared, Timestamp::now().to_string());
    let discarded = controller.discard(prepared);
    match (inspection, discarded) {
        (Ok(_), Ok(())) => Ok(()),
        (Err(error), Ok(())) => Err(error.into()),
        _ => Err(
            spacesuit_core::kubernetes_targets::KubernetesTargetError::partial(
                "Kubernetes inspection left ambiguous staged controller credentials",
            )
            .into(),
        ),
    }
}

pub(crate) fn remove_recorded_kubernetes_targets(
    provider: &mut DockerFoundationProvider,
    resources: &DockerResourceSet,
    targets: &[RecordedKubernetesTarget],
    project_root: &Path,
    host_home: &Path,
) -> Result<(), CommandError> {
    for recorded in targets.iter().rev() {
        let snapshot = capture_kubeconfig(&recorded.declaration, project_root, host_home)?;
        let channel = DockerEnvironmentCommandChannel::new(provider, resources.clone());
        let mut controller = KubernetesTargetController::new(channel, recorded.declaration.clone());
        let prepared = controller.prepare(snapshot)?;
        controller.remove(recorded.realized.clone(), prepared)?;
    }
    Ok(())
}

pub(crate) fn invoke_foundation(
    provider: &mut DockerFoundationProvider,
    journal: &mut Journal,
    kind: &str,
    intent_digest: Digest,
    payload: DockerFoundationRequest,
) -> Result<ProviderResponse<DockerFoundationResponse>, CommandError> {
    let sequence = journal.records().len();
    let operation_id = Id::new(format!("{kind}-{sequence}"))?;
    let timestamp = Timestamp::now().to_string();
    let response = invoke(
        provider,
        journal,
        &timestamp,
        &timestamp,
        ProviderRequest {
            idempotency_key: Id::new(format!("{operation_id}-key"))?,
            operation_id,
            intent_digest,
            payload,
        },
    )?;
    if let DockerFoundationResponse::Rejected(rejection) = &response.payload {
        return Err(HostControlError::backend_rejected(rejection.message.clone()).into());
    }
    require_success(&response)?;
    Ok(response)
}

fn require_success<T>(response: &ProviderResponse<T>) -> Result<(), CommandError> {
    match response.status {
        ProviderStatus::Succeeded => Ok(()),
        ProviderStatus::Unsupported => Err(HostControlError::backend_unsupported().into()),
        ProviderStatus::Failed => Err(HostControlError::backend_failure(false).into()),
        ProviderStatus::Partial => Err(HostControlError::partial_state().into()),
    }
}

pub(crate) fn workspace_response(
    response: ProviderResponse<DockerFoundationResponse>,
) -> Result<DockerResourceSet, CommandError> {
    match response.payload {
        DockerFoundationResponse::Workspace(resources) => Ok(*resources),
        _ => Err(HostControlError::provider_contract_mismatch().into()),
    }
}

pub(crate) fn provider_failure(failure: ProviderFailure) -> CommandError {
    if failure.may_have_mutated {
        HostControlError::partial_state().into()
    } else {
        HostControlError::backend_failure(failure.retryable).into()
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{
        HostGitAuthentication, JournalEvent, ProviderDisposition, TerminalDisposition,
        app_server_generation_from_operation_id, creation_nonce, fetch_git_context,
        prepare_git_context_checkout, resolve_git_context_commit, ssh_remote_authority_text,
        successful_app_server_generation_from_events,
    };
    use serde_json::json;
    use spacesuit_core::configuration::Digest;
    use spacesuit_core::host_control::Id;
    use spacesuit_core::projections::SecretBytes;

    fn terminal(operation_id: &str, disposition: TerminalDisposition) -> JournalEvent {
        JournalEvent::Terminal {
            operation_id: Id::new(operation_id).unwrap(),
            disposition,
        }
    }

    fn observed(operation_id: &str, disposition: ProviderDisposition) -> JournalEvent {
        JournalEvent::ProviderObserved {
            operation_id: Id::new(operation_id).unwrap(),
            disposition,
            receipt_digest: Some(Digest::of_text(operation_id)),
        }
    }

    #[test]
    fn successful_app_server_generation_recovers_new_and_legacy_operations() {
        let events = [
            observed("start-app-server-12", ProviderDisposition::Succeeded),
            observed(
                "start-app-server-generation-2-24",
                ProviderDisposition::Succeeded,
            ),
            observed(
                "start-app-server-generation-4-36",
                ProviderDisposition::Failed,
            ),
            observed("inspect-app-server-40", ProviderDisposition::Succeeded),
            terminal(
                "start-app-server-generation-3-44",
                TerminalDisposition::Succeeded,
            ),
        ];

        assert_eq!(
            successful_app_server_generation_from_events(events.iter()),
            Some(3)
        );
    }

    #[test]
    fn generation_operation_id_parser_rejects_invalid_encoded_generations() {
        assert_eq!(
            app_server_generation_from_operation_id(
                &Id::new("start-app-server-generation-7-20").unwrap()
            ),
            Some(7)
        );
        assert_eq!(
            app_server_generation_from_operation_id(
                &Id::new("start-app-server-generation-0-20").unwrap()
            ),
            None
        );
        assert_eq!(
            app_server_generation_from_operation_id(&Id::new("inspect-app-server-20").unwrap()),
            None
        );
    }

    #[test]
    fn creation_nonce_is_stable_for_one_owned_workspace() {
        let owner = Id::new("owner-1").unwrap();
        let environment = Id::new("environment-1").unwrap();
        let target = Digest::of_text("target");
        let first = creation_nonce(&owner, &environment, "workspace-1", &target).unwrap();
        let second = creation_nonce(&owner, &environment, "workspace-1", &target).unwrap();
        assert_eq!(first, second);
        assert_ne!(
            first,
            creation_nonce(&owner, &environment, "workspace-2", &target).unwrap()
        );
    }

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
