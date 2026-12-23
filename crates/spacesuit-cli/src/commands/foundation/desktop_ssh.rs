#[cfg(test)]
use spacesuit_runtime::ControllerAdministration;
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
    backend::{RuntimeResources, RuntimeTarget},
    environment::EnvironmentInstanceId,
    host_control::{HostControlError, Id},
    operations::{EnvironmentSetGuard, OperationsStore},
    process::{
        CancellationToken, NativeCommand, NativeProcessTermination, SupervisedTermination,
        SupervisionLimits,
    },
};
use spacesuit_provider_docker::{DockerFoundationProvider, RuntimeSshEndpoint, RuntimeSshReady};

use crate::commands::{
    CommandError,
    runtime::{self, DesktopDeclaration, DesktopDeclarationOwnership},
};

use super::ssh_prepare::ConnectionSelector;

const INCLUDE_LINE: &str = "Include ~/.ssh/spacesuit/*.conf";
const MAX_SSH_CONFIG_BYTES: u64 = 1024 * 1024;
const MAX_PUBLIC_KEY_BYTES: u64 = 1024;
const MAX_PRIVATE_KEY_BYTES: u64 = 16 * 1024;
const CONNECTION_PREFIX: &str = "# Spacesuit SSH connection: ";
const CLIENT_STATE_PREFIX: &str = "# Spacesuit client registration: ";

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct ClientRegistration {
    pub declaration: Option<DesktopDeclaration>,
    pub pairing_offered: bool,
    container: Option<ConnectionContainer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    kubernetes: Option<spacesuit_provider_kubernetes::KubernetesResourceSet>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_client: Option<super::native_client::NativeClientObservation>,
}

pub(super) fn native_client_observation<R: RuntimeResources>(
    resources: &R,
) -> Result<Option<super::native_client::NativeClientObservation>, CommandError> {
    let (key, _) = identity_names(
        resources.project_id().as_str(),
        resources.environment_instance_id(),
        resources.environment_id(),
    );
    let home = dirs::home_dir().ok_or_else(|| ssh_io("native user home discovery"))?;
    let path = home.join(".ssh/spacesuit").join(format!("{key}.conf"));
    let Some(bytes) = read_regular_file(&path, MAX_SSH_CONFIG_BYTES)? else {
        return Ok(None);
    };
    let selector =
        read_selector(&bytes)?.ok_or_else(|| ssh_io("SSH connection selector is missing"))?;
    if selector.project_id != *resources.project_id()
        || selector.environment_id != *resources.environment_id()
    {
        return Err(HostControlError::provider_contract_mismatch().into());
    }
    Ok(read_client_registration(&bytes)?.native_client)
}

/// Connection cleanup facts only; the Controller owns environment lifecycle.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ConnectionContainer {
    target: spacesuit_provider_docker::DockerTarget,
    id: Id,
    name: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct DesktopSshRegistration {
    host_alias: String,
    endpoint: RuntimeSshEndpoint,
}

impl DesktopSshRegistration {
    pub(crate) fn host_alias(&self) -> &str {
        &self.host_alias
    }

    pub(super) fn endpoint(&self) -> &RuntimeSshEndpoint {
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
    pub(super) fn host_alias(&self) -> &str {
        &self.host_alias
    }
    pub(crate) fn public_key(&self) -> &[u8] {
        &self.public_key
    }

    pub(super) fn client_registration(&self) -> Result<ClientRegistration, CommandError> {
        let path = self.directory.join(format!("{}.conf", self.key_id));
        let Some(bytes) = read_regular_file(&path, MAX_SSH_CONFIG_BYTES)? else {
            return Ok(ClientRegistration::default());
        };
        read_client_registration(&bytes)
    }

    pub(super) fn record_container(
        &self,
        target: &spacesuit_provider_docker::DockerTarget,
        resources: &spacesuit_provider_docker::DockerResourceSet,
    ) -> Result<(), CommandError> {
        let (key, _) = identity_names(
            resources.owner_id.as_str(),
            &resources.environment_instance_id,
            &resources.environment_id,
        );
        if key != self.key_id {
            return Err(HostControlError::provider_contract_mismatch().into());
        }
        let mut state = self.client_registration()?;
        state.container = Some(ConnectionContainer {
            target: target.clone(),
            id: resources
                .compute_instance_id
                .clone()
                .ok_or_else(HostControlError::provider_contract_mismatch)?,
            name: resources.container_name.clone(),
        });
        state.kubernetes = None;
        self.record_client_registration(&state)
    }

    pub(super) fn record_client_registration(
        &self,
        state: &ClientRegistration,
    ) -> Result<(), CommandError> {
        let path = self.directory.join(format!("{}.conf", self.key_id));
        let bytes = read_regular_file(&path, MAX_SSH_CONFIG_BYTES)?
            .ok_or_else(|| ssh_io("SSH registration is missing"))?;
        let text =
            std::str::from_utf8(&bytes).map_err(|_| ssh_io("SSH registration is invalid"))?;
        let mut updated = client_registration_prefix(state)?;
        for line in text
            .lines()
            .filter(|line| !line.starts_with(CLIENT_STATE_PREFIX))
        {
            updated.push_str(line);
            updated.push('\n');
        }
        if bytes != updated.as_bytes() {
            replace_file(&path, updated.as_bytes(), Some(0o600))?;
        }
        Ok(())
    }

    pub(super) fn record_pairing_offered(
        &self,
        state: &ClientRegistration,
    ) -> Result<(), CommandError> {
        let Some(resources) = state.kubernetes.as_ref() else {
            return self.record_client_registration(state);
        };
        let _environment_set = lock_kubernetes_registration(resources)?;
        let mut current = self.client_registration()?;
        if current.kubernetes.as_ref() != Some(resources) {
            return Err(HostControlError::invalid(
                "the Kubernetes client registration changed while Remote pairing completed",
            )
            .into());
        }
        current.pairing_offered = true;
        self.record_client_registration(&current)
    }
}

pub(super) fn lock_kubernetes_registration(
    resources: &spacesuit_provider_kubernetes::KubernetesResourceSet,
) -> Result<EnvironmentSetGuard, CommandError> {
    let store = OperationsStore::for_current_user()?;
    lock_kubernetes_registration_at(&store, resources.project_id(), resources.target())
}

fn lock_kubernetes_registration_at(
    store: &OperationsStore,
    project: &Id,
    expected: &spacesuit_provider_kubernetes::KubernetesTarget,
) -> Result<EnvironmentSetGuard, CommandError> {
    let guard = super::lock_environment_set(store)?;
    let changed = || {
        HostControlError::invalid(
            "the Kubernetes registration changed before native client publication",
        )
    };
    let runtime = spacesuit_runtime::registration::registered_runtime::<
        spacesuit_provider_kubernetes::KubernetesTarget,
    >(store, project)?
    .ok_or_else(changed)?;
    if runtime.runtime_id != *expected.runtime_id()
        || runtime.target.fingerprint() != expected.fingerprint()
    {
        return Err(changed().into());
    }
    // Removal saves ready=false before effects and retains this record on
    // incomplete cleanup. Matching project bindings alone cannot authorize a
    // delayed launch to republish its connections in that interval.
    let installation =
        spacesuit_runtime::installation::load(store, &runtime.name)?.ok_or_else(changed)?;
    let current =
        spacesuit_provider_kubernetes::KubernetesTarget::new(installation.deployment()?, None)
            .map_err(HostControlError::from)?;
    if current.fingerprint() != expected.fingerprint() {
        return Err(changed().into());
    }
    Ok(guard)
}

pub(crate) fn prepare_identity(
    project: &str,
    environment_instance: &EnvironmentInstanceId,
    environment_id: &spacesuit_core::host_control::Id,
) -> Result<DesktopSshIdentity, CommandError> {
    validate_project(project)?;
    let home = dirs::home_dir()
        .ok_or_else(|| HostControlError::invalid("the native user home is unavailable"))?;
    prepare_identity_at(&home, project, environment_instance, environment_id)
}

fn prepare_identity_at(
    home: &Path,
    project: &str,
    environment_instance: &EnvironmentInstanceId,
    environment_id: &Id,
) -> Result<DesktopSshIdentity, CommandError> {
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

fn read_client_registration(bytes: &[u8]) -> Result<ClientRegistration, CommandError> {
    let text = std::str::from_utf8(bytes).map_err(|_| ssh_io("SSH registration is invalid"))?;
    let mut records = text
        .lines()
        .filter_map(|line| line.strip_prefix(CLIENT_STATE_PREFIX));
    let state = records
        .next()
        .map(serde_json::from_str)
        .transpose()
        .map_err(|_| ssh_io("client registration is invalid"))?
        .unwrap_or_default();
    if records.next().is_some() {
        return Err(ssh_io("client registration is duplicated").into());
    }
    Ok(state)
}

pub(crate) fn saved_kubernetes_resources(
    project: &Id,
    instance: &EnvironmentInstanceId,
) -> Result<Option<spacesuit_provider_kubernetes::KubernetesResourceSet>, CommandError> {
    let environment = Id::new(spacesuit_core::environment::derive_environment_id(
        project.as_str(),
        instance,
    )?)?;
    let (key, _) = identity_names(project.as_str(), instance, &environment);
    let home = dirs::home_dir().ok_or_else(|| ssh_io("native user home discovery"))?;
    let path = home.join(".ssh/spacesuit").join(format!("{key}.conf"));
    let Some(bytes) = read_regular_file(&path, MAX_SSH_CONFIG_BYTES)? else {
        return Ok(None);
    };
    let state = read_client_registration(&bytes)?;
    let Some(resources) = state.kubernetes else {
        return Ok(None);
    };
    let selector =
        read_selector(&bytes)?.ok_or_else(|| ssh_io("SSH connection selector is missing"))?;
    if state.container.is_some()
        || selector.project_id != *project
        || selector.environment_id != environment
        || selector.session != *instance
        || resources.project_id() != project
        || resources.environment_id() != &environment
        || resources.environment_instance_id() != instance
        || !resources.running()
    {
        return Err(ssh_io("SSH connection does not identify the selected admitted boot").into());
    }
    Ok(Some(resources))
}

fn validate_project(project: &str) -> Result<(), CommandError> {
    if project.is_empty()
        || project.len() > 64
        || !project
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    {
        return Err(HostControlError::invalid("the Desktop SSH project name is invalid").into());
    }
    Ok(())
}

/// The optional native worker uses the same reconciliation as activation.
/// A concurrent launch/removal owns the lock and takes priority.
pub(crate) fn reconcile() {
    let attempt = || -> Result<(), CommandError> {
        let store = OperationsStore::for_current_user()?;
        let guard = match store.lock_environment_set() {
            Ok(guard) => guard,
            Err(error)
                if error.message == "environment state is being changed by another operation" =>
            {
                return Ok(());
            }
            Err(error) => return Err(error.into()),
        };
        reconcile_locked(&guard);
        Ok(())
    };
    if let Err(error) = attempt() {
        eprintln!("Spacesuit registration cleanup deferred: {error}");
    }
}

pub(super) fn reconcile_locked(_environment_set: &EnvironmentSetGuard) {
    let attempt = || -> Result<(), CommandError> {
        let home = dirs::home_dir().ok_or_else(|| ssh_io("native user home discovery"))?;
        let ssh = home.join(".ssh");
        if !existing_directory(&ssh)? || !existing_directory(&ssh.join("spacesuit"))? {
            return Ok(());
        }
        let store = OperationsStore::for_current_user()?;
        let directory = ssh.join("spacesuit");
        let mut provider: Option<DockerFoundationProvider> = None;
        for entry in fs::read_dir(&directory).map_err(|_| ssh_io("SSH directory inspection"))? {
            let path = entry
                .map_err(|_| ssh_io("SSH directory inspection"))?
                .path();
            if path.extension().is_none_or(|extension| extension != "conf") {
                continue;
            }
            let Some(bytes) = read_regular_file(&path, MAX_SSH_CONFIG_BYTES)? else {
                continue;
            };
            let Some(selector) = read_selector(&bytes)? else {
                continue;
            };
            let (key, _) = identity_names(
                selector.project_id.as_str(),
                &selector.session,
                &selector.environment_id,
            );
            if path != directory.join(format!("{key}.conf")) {
                continue;
            }
            let registration = read_client_registration(&bytes)?;
            let Some(container) = registration.container else {
                continue;
            };
            let provider = match &mut provider {
                Some(provider) => provider,
                slot @ None => slot.insert(DockerFoundationProvider::new(
                    runtime::selected_docker_target()?,
                )),
            };
            if provider.target() == &container.target
                && provider
                    .container_identity_absent(&container.id, &container.name)
                    .map_err(runtime::provider_failure)?
            {
                unregister(
                    &selector.project_id,
                    &selector.session,
                    &selector.environment_id,
                    registration.declaration.as_ref(),
                )?;
            }
        }
        // Strong-mode registration retains its native ownership proof.
        for project in store.project_ids()? {
            for environment in store.environment_ids(&project)? {
                let Some(mut state) = store.read_environment(&project, &environment)? else {
                    continue;
                };
                if state.image.is_none() || runtime::absent_docker_cleanup_is_staged(&state) {
                    continue;
                }
                let record = runtime::load_docker_operation_record(&store, &state)?;
                if record.resources().network_access
                    != spacesuit_provider_docker::DockerNetworkAccess::Isolated
                {
                    continue;
                }
                validate_project(project.as_str())?;
                let (key, _) = identity_names(
                    project.as_str(),
                    record.environment_instance_id(),
                    &environment,
                );
                if key.contains(':') {
                    continue;
                }
                if read_regular_file(
                    &ssh.join("spacesuit").join(format!("{key}.conf")),
                    MAX_SSH_CONFIG_BYTES,
                )?
                .is_none()
                    && record.desktop_declaration().is_none()
                {
                    continue;
                }
                let provider = match &mut provider {
                    Some(provider) => provider,
                    slot @ None => slot.insert(DockerFoundationProvider::new(
                        runtime::selected_docker_target()?,
                    )),
                };
                if provider.target() != record.target() {
                    continue;
                }
                if provider
                    .primary_container_absent(record.resources())
                    .map_err(runtime::provider_failure)?
                {
                    unregister(
                        &project,
                        record.environment_instance_id(),
                        &environment,
                        record.desktop_declaration(),
                    )?;
                    runtime::retire_desktop_declaration(&store, &mut state, record)?;
                }
            }
        }
        Ok(())
    };
    if let Err(error) = attempt() {
        // Unavailable Docker, corrupt metadata or a changed registration cannot
        // authorize removal, and must not prevent another environment's launch.
        eprintln!("Spacesuit registration cleanup deferred: {error}");
    }
}

pub(crate) fn unregister(
    project: &Id,
    environment_instance: &EnvironmentInstanceId,
    environment_id: &Id,
    declaration: Option<&DesktopDeclaration>,
) -> Result<(), CommandError> {
    let home = dirs::home_dir()
        .ok_or_else(|| HostControlError::invalid("the native user home is unavailable"))?;
    let ssh = home.join(".ssh");
    existing_directory(&ssh)?;
    validate_project(project.as_str())?;
    let (key, _) = identity_names(project.as_str(), environment_instance, environment_id);
    if key.contains(':') {
        return Err(HostControlError::invalid("the SSH identity filename is unsafe").into());
    }
    let saved = if declaration.is_none() {
        read_regular_file(
            &ssh.join("spacesuit").join(format!("{key}.conf")),
            MAX_SSH_CONFIG_BYTES,
        )?
        .map(|bytes| read_client_registration(&bytes))
        .transpose()?
        .and_then(|registration| registration.declaration)
    } else {
        None
    };
    let declaration = declaration.or(saved.as_ref());
    let desktop_directory = match declaration {
        Some(declaration) => declaration.directory.clone(),
        None => super::desktop_project::codex_home()?.join("codex-app"),
    };
    if let Some(parent) = desktop_directory.parent() {
        existing_directory(parent)?;
    }
    if unregister_at(
        &ssh.join("spacesuit"),
        &desktop_directory,
        project,
        environment_instance,
        environment_id,
        declaration.map(|declaration| declaration.ownership),
        None,
    )? {
        let (_, alias) = identity_names(project.as_str(), environment_instance, environment_id);
        removed_registration_notice(&alias);
    }
    Ok(())
}

fn removed_registration_notice(alias: &str) {
    eprintln!(
        "Removed Spacesuit-owned SSH/setup registrations for {alias}; reused or unproven Desktop declarations are preserved. If Codex Desktop still shows it, delete the saved connection in Settings > Connections; its importer has no automatic removal operation."
    );
}

/// Retire this machine's connections only after the selected installation has
/// completed removal. Saved namespace identities distinguish a replacement
/// installation, even when its runtime or project names are reused.
pub(crate) fn unregister_kubernetes_runtime(
    runtime: &Id,
    namespaces: &[spacesuit_provider_kubernetes::NamespaceBinding],
) -> Result<(), CommandError> {
    let home = dirs::home_dir().ok_or_else(|| ssh_io("native user home discovery"))?;
    let ssh = home.join(".ssh");
    if !existing_directory(&ssh)? {
        return Ok(());
    }
    unregister_kubernetes_runtime_at(&ssh.join("spacesuit"), runtime, namespaces)
}

fn unregister_kubernetes_runtime_at(
    directory: &Path,
    runtime: &Id,
    namespaces: &[spacesuit_provider_kubernetes::NamespaceBinding],
) -> Result<(), CommandError> {
    if !existing_directory(directory)? {
        return Ok(());
    }
    for entry in fs::read_dir(directory).map_err(|_| ssh_io("SSH directory inspection"))? {
        let path = entry
            .map_err(|_| ssh_io("SSH directory inspection"))?
            .path();
        if path.extension().is_none_or(|extension| extension != "conf") {
            continue;
        }
        let Some(bytes) = read_regular_file(&path, MAX_SSH_CONFIG_BYTES)? else {
            continue;
        };
        let Some(selector) = read_selector(&bytes)? else {
            continue;
        };
        let registration = read_client_registration(&bytes)?;
        let Some(resources) = registration.kubernetes.as_ref() else {
            continue;
        };
        let target = resources.target();
        if target.runtime_id() != runtime
            || !namespaces.iter().eq([
                target.system_namespace(),
                target.workload_namespace(),
                target.engine_namespace(),
            ])
        {
            continue;
        }
        let (key, alias) = identity_names(
            selector.project_id.as_str(),
            &selector.session,
            &selector.environment_id,
        );
        if registration.container.is_some()
            || selector.project_id != *resources.project_id()
            || selector.session != *resources.environment_instance_id()
            || selector.environment_id != *resources.environment_id()
            || path != directory.join(format!("{key}.conf"))
        {
            return Err(HostControlError::invalid(
                "the SSH registration does not identify its recorded Kubernetes environment",
            )
            .into());
        }
        let declaration = registration.declaration.as_ref();
        let desktop_directory = match declaration {
            Some(declaration) => declaration.directory.clone(),
            None => super::desktop_project::codex_home()?.join("codex-app"),
        };
        if let Some(parent) = desktop_directory.parent() {
            existing_directory(parent)?;
        }
        if unregister_at(
            directory,
            &desktop_directory,
            &selector.project_id,
            &selector.session,
            &selector.environment_id,
            declaration.map(|declaration| declaration.ownership),
            Some(&bytes),
        )? {
            removed_registration_notice(&alias);
        }
    }
    Ok(())
}

fn unregister_at(
    directory: &Path,
    desktop_directory: &Path,
    project: &Id,
    environment_instance: &EnvironmentInstanceId,
    environment_id: &Id,
    ownership: Option<DesktopDeclarationOwnership>,
    selected_registration: Option<&[u8]>,
) -> Result<bool, CommandError> {
    validate_project(project.as_str())?;
    let (key_id, alias) = identity_names(project.as_str(), environment_instance, environment_id);
    if key_id.contains(':') {
        return Err(HostControlError::invalid("the SSH identity filename is unsafe").into());
    }
    existing_directory(directory)?;
    let path = directory.join(format!("{key_id}.conf"));
    let previous = read_regular_file(&path, MAX_SSH_CONFIG_BYTES)?;
    if selected_registration.is_some_and(|selected| previous.as_deref() != Some(selected)) {
        return Err(HostControlError::invalid(
            "the SSH registration changed after runtime removal selected it",
        )
        .into());
    }
    let endpoint_path = directory.join(format!("{key_id}.endpoint"));
    let previous_endpoint = read_regular_file(&endpoint_path, MAX_SSH_CONFIG_BYTES)?;
    if let Some(bytes) = &previous {
        let selector = read_selector(bytes)?;
        let text = std::str::from_utf8(bytes).map_err(|_| ssh_io("SSH configuration decoding"))?;
        let hosts = text
            .lines()
            .filter_map(|line| {
                let mut fields = line.split_whitespace();
                fields
                    .next()
                    .filter(|field| field.eq_ignore_ascii_case("Host"))?;
                Some(fields.collect::<Vec<_>>())
            })
            .collect::<Vec<_>>();
        if selector.as_ref().is_none_or(|selector| {
            selector.project_id != *project
                || selector.environment_id != *environment_id
                || selector.session != *environment_instance
        }) || hosts != vec![vec![alias.as_str()]]
        {
            return Err(HostControlError::invalid(
                "the SSH registration no longer belongs to the selected environment",
            )
            .into());
        }
    }
    if let Some(bytes) = &previous_endpoint {
        let selector = read_selector(bytes)?;
        if selector.as_ref().is_none_or(|selector| {
            selector.project_id != *project
                || selector.environment_id != *environment_id
                || selector.session != *environment_instance
        }) {
            return Err(HostControlError::invalid(
                "the SSH endpoint include no longer belongs to the selected environment",
            )
            .into());
        }
    }
    let changed = super::desktop_project::unregister_at(desktop_directory, &alias, ownership)?;
    for (path, snapshot) in [(&endpoint_path, &previous_endpoint), (&path, &previous)] {
        if snapshot.is_some() {
            // Keep the alias until the declaration and include are removed,
            // so a failure can retry. Do not delete an intervening edit.
            if &read_regular_file(path, MAX_SSH_CONFIG_BYTES)? != snapshot {
                return Err(HostControlError::invalid(
                    "the SSH registration changed during cleanup",
                )
                .into());
            }
            remove_owned_file(path)?;
        }
    }
    // The key pair and pinned host key belong to this environment alone; a
    // later launch of the same environment creates new ones.
    let mut removed_keys = false;
    for suffix in ["known_hosts", "key.pub", "key"] {
        let key_path = directory.join(format!("{key_id}.{suffix}"));
        if optional_metadata(&key_path)?.is_some() {
            remove_owned_file(&key_path)?;
            removed_keys = true;
        }
    }
    Ok(changed || previous.is_some() || previous_endpoint.is_some() || removed_keys)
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

// Native setup and package managers install bin/spacesuit. Check the link
// destination too, but keep the entry point so upgrades can replace the target.
fn installed_spacesuit() -> Result<PathBuf, CommandError> {
    let name = if cfg!(windows) {
        "spacesuit.exe"
    } else {
        "spacesuit"
    };
    // A pending Kubernetes registration must keep the installation that
    // OpenSSH invoked, even if the client's PATH selects a different CLI.
    if let Some(invoked) = env::args_os().next().map(PathBuf::from)
        && invoked
            .file_name()
            .is_some_and(|file| file.eq_ignore_ascii_case(name))
        && let Some(target) = installation_target(&invoked)
        && env::current_exe()
            .and_then(fs::canonicalize)
            .is_ok_and(|current| current == target)
    {
        return Ok(invoked);
    }
    // A build outside the installation uses the native PATH at publication.
    let path = env::var_os("PATH").unwrap_or_default();
    if let Some(installed) = env::split_paths(&path)
        .map(|directory| directory.join(name))
        .find(|candidate| installation_target(candidate).is_some())
    {
        return Ok(installed);
    }
    Err(HostControlError::invalid(
        "SSH registration requires an installed Spacesuit executable. Add its bin directory to PATH and retry launch",
    ).into())
}

fn installation_target(path: &Path) -> Option<PathBuf> {
    let in_bin = |file: &Path| {
        let Some(bin) = file.parent() else {
            return false;
        };
        // Git worktrees have a .git file, including when a local bin entry
        // points out of the worktree to an otherwise durable installation.
        bin.file_name()
            .is_some_and(|dir| dir.eq_ignore_ascii_case("bin"))
            && !bin.ancestors().any(|root| root.join(".git").is_file())
    };
    if !path.is_absolute() {
        return None;
    }
    let target = path.canonicalize().ok()?;
    let metadata = target.metadata().ok()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o111 == 0 {
            return None;
        }
    }
    (metadata.is_file() && in_bin(path) && (path == target || in_bin(&target))).then_some(target)
}

pub(super) fn register(
    identity: &DesktopSshIdentity,
    ready: RuntimeSshReady,
    selector: Option<&ConnectionSelector>,
) -> Result<DesktopSshRegistration, CommandError> {
    let clients = identity.client_registration()?;
    register_transport(
        identity,
        ready,
        selector,
        None,
        &clients,
        Some(&installed_spacesuit()?),
    )
}

pub(super) fn register_kubernetes(
    identity: &DesktopSshIdentity,
    ready: RuntimeSshReady,
    selector: &ConnectionSelector,
    resources: &spacesuit_provider_kubernetes::KubernetesResourceSet,
) -> Result<DesktopSshRegistration, CommandError> {
    let (key, _) = identity_names(
        resources.project_id().as_str(),
        resources.environment_instance_id(),
        resources.environment_id(),
    );
    if key != identity.key_id || !resources.running() {
        return Err(HostControlError::provider_contract_mismatch().into());
    }
    let mut clients = identity.client_registration()?;
    clients.container = None;
    clients.kubernetes = Some(resources.clone());
    let installed = installed_spacesuit()?;
    let proxy = kubernetes_proxy(&installed, selector)?;
    register_transport(
        identity,
        ready,
        Some(selector),
        Some(&proxy),
        &clients,
        Some(&installed),
    )
}

fn kubernetes_proxy(
    executable: &Path,
    selector: &ConnectionSelector,
) -> Result<String, CommandError> {
    let executable = executable
        .to_str()
        .filter(|value| !value.contains(['\r', '\n', '\0', '"']))
        .ok_or_else(|| ssh_io("native executable path"))?;
    let quote = |value: &str| {
        let value = value.replace('%', "%%");
        if cfg!(windows) {
            format!("\"{}\"", value.replace('\\', "/"))
        } else {
            format!("'{}'", value.replace('\'', "'\\''"))
        }
    };
    Ok(format!(
        "{} ssh-proxy --registered-project {} --session {}",
        quote(executable),
        quote(selector.project_id.as_str()),
        quote(selector.session.as_str())
    ))
}

pub(super) fn declare_pending_docker(
    identity: &DesktopSshIdentity,
    selector: &ConnectionSelector,
    target: &spacesuit_provider_docker::DockerTarget,
    resources: &spacesuit_provider_docker::DockerResourceSet,
) -> Result<(), CommandError> {
    let mut clients = identity.client_registration()?;
    clients.container = Some(ConnectionContainer {
        target: target.clone(),
        id: resources
            .compute_instance_id
            .clone()
            .ok_or_else(HostControlError::provider_contract_mismatch)?,
        name: resources.container_name.clone(),
    });
    clients.kubernetes = None;
    declare_pending(identity, selector, &clients, &installed_spacesuit()?)
}

pub(super) fn declare_pending_kubernetes(
    identity: &DesktopSshIdentity,
    selector: &ConnectionSelector,
    resources: &spacesuit_provider_kubernetes::KubernetesResourceSet,
) -> Result<(), CommandError> {
    let _environment_set = lock_kubernetes_registration(resources)?;
    let mut clients = identity.client_registration()?;
    clients.container = None;
    clients.kubernetes = Some(resources.clone());
    declare_pending(identity, selector, &clients, &installed_spacesuit()?)
}

fn declare_pending(
    identity: &DesktopSshIdentity,
    selector: &ConnectionSelector,
    clients: &ClientRegistration,
    installed: &Path,
) -> Result<(), CommandError> {
    if selector_alias(selector) != identity.host_alias {
        return Err(HostControlError::provider_contract_mismatch().into());
    }
    let configuration = connection_wrapper(identity, Some(selector), clients, Some(installed))?;
    // No old endpoint may satisfy the first preparation of this launch.
    let endpoint = identity
        .directory
        .join(format!("{}.endpoint", identity.key_id));
    if read_regular_file(&endpoint, MAX_SSH_CONFIG_BYTES)?.is_some() {
        fs::remove_file(&endpoint).map_err(|_| ssh_io("pending SSH endpoint removal"))?;
    }
    replace_file(
        &identity.directory.join(format!("{}.conf", identity.key_id)),
        configuration.as_bytes(),
        Some(0o600),
    )?;
    Ok(())
}

/// OpenSSH holds the static wrapper while preparation runs. Publish only the
/// verified endpoint/host key and retain its exact recorded cleanup identity.
pub(super) fn complete_preparation(
    identity: &DesktopSshIdentity,
    selector: &ConnectionSelector,
    ready: RuntimeSshReady,
    kubernetes: bool,
) -> Result<DesktopSshRegistration, CommandError> {
    let clients = identity.client_registration()?;
    let proxy = kubernetes
        .then(|| kubernetes_proxy(&installed_spacesuit()?, selector))
        .transpose()?;
    register_transport(
        identity,
        ready,
        Some(selector),
        proxy.as_deref(),
        &clients,
        None,
    )
}

fn connection_wrapper(
    identity: &DesktopSshIdentity,
    selector: Option<&ConnectionSelector>,
    clients: &ClientRegistration,
    prepare_with: Option<&Path>,
) -> Result<String, CommandError> {
    let alias = &identity.host_alias;
    let connection = selector
        .map(|selector| {
            selector
                .encode()
                .map(|encoded| format!("{CONNECTION_PREFIX}{encoded}\n"))
        })
        .transpose()?
        .unwrap_or_default();
    let (preparation, failed_preparation) = match selector.zip(prepare_with) {
        Some((selector, executable)) => {
            let command = preparation_command(executable, selector)?;
            (
                format!("Match originalhost {alias} exec {command}\n"),
                failed_preparation_cleanup(&command),
            )
        }
        None => (String::new(), String::new()),
    };
    Ok(format!(
        "{}{connection}Host {alias}\n{preparation}  Include ~/.ssh/spacesuit/{}.endpoint\nMatch originalhost {alias}\n  HostName spacesuit-unavailable.invalid\n{failed_preparation}",
        client_registration_prefix(clients)?,
        identity.key_id,
    ))
}

fn register_transport(
    identity: &DesktopSshIdentity,
    ready: RuntimeSshReady,
    selector: Option<&ConnectionSelector>,
    proxy: Option<&str>,
    clients: &ClientRegistration,
    publish_with: Option<&Path>,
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
    let endpoint_path = identity
        .directory
        .join(format!("{}.endpoint", identity.key_id));
    let configuration = if let Some(installed) = publish_with {
        let prepare = proxy.is_none()
            || clients
                .kubernetes
                .as_ref()
                .is_some_and(|resources| !resources.defers_runtime_activation());
        Some(connection_wrapper(
            identity,
            selector,
            clients,
            prepare.then_some(installed),
        )?)
    } else {
        None
    };
    let known_host = format!("{alias} {}\n", ready.host_public_key);
    if read_regular_file(&known_hosts, MAX_SSH_CONFIG_BYTES)?.as_deref()
        != Some(known_host.as_bytes())
    {
        replace_file(&known_hosts, known_host.as_bytes(), Some(0o600))?;
    }
    let endpoint_configuration = format!(
        "{connection}  HostName {}\n  Port {}\n  User {}\n  HostKeyAlias {alias}\n  ProxyCommand {}\n  ProxyJump none\n  IdentityFile ~/.ssh/spacesuit/{}.key\n  IdentitiesOnly yes\n  IdentityAgent none\n  PreferredAuthentications publickey\n  PasswordAuthentication no\n  KbdInteractiveAuthentication no\n  BatchMode yes\n  StrictHostKeyChecking yes\n  UserKnownHostsFile ~/.ssh/spacesuit/{}.known_hosts\n  UpdateHostKeys no\n  RequestTTY no\n  ConnectTimeout 60\n",
        ready.endpoint.host_address,
        ready.endpoint.host_port,
        ready.endpoint.runtime_user,
        proxy.unwrap_or("none"),
        identity.key_id,
        identity.key_id,
    );
    // During recovery OpenSSH holds the wrapper open. Publish only the
    // endpoint and host key, preserving the original preparation command.
    if let Some(configuration) = configuration
        && previous.as_deref() != Some(configuration.as_bytes())
    {
        replace_file(&registration, configuration.as_bytes(), Some(0o600))?;
    }
    if read_regular_file(&endpoint_path, MAX_SSH_CONFIG_BYTES)?.as_deref()
        != Some(endpoint_configuration.as_bytes())
    {
        replace_file(
            &endpoint_path,
            endpoint_configuration.as_bytes(),
            Some(0o600),
        )?;
    }
    verify_transport(&alias, &ready.endpoint, &endpoint_path, proxy.is_some())?;
    Ok(DesktopSshRegistration {
        host_alias: alias,
        endpoint: ready.endpoint,
    })
}

fn client_registration_prefix(state: &ClientRegistration) -> Result<String, CommandError> {
    // OpenSSH may hold the wrapper open while its preparation command runs.
    // Include client state on first publication so a retained launch does
    // not need to replace an otherwise identical wrapper on Windows.
    Ok(format!(
        "{CLIENT_STATE_PREFIX}{}\n",
        serde_json::to_string(state).map_err(|_| ssh_io("client registration encoding"))?
    ))
}

pub(super) fn verify_connection(
    alias: &str,
    endpoint: &RuntimeSshEndpoint,
    configuration: &Path,
) -> Result<(), CommandError> {
    verify_transport(alias, endpoint, configuration, false)
}

fn verify_transport(
    alias: &str,
    endpoint: &RuntimeSshEndpoint,
    configuration: &Path,
    proxy: bool,
) -> Result<(), CommandError> {
    if !proxy {
        super::ssh_prepare::socket_address(endpoint)?;
    }
    let ssh = find_ssh_program("ssh")?;
    let outcome = ssh_command(&ssh)
        .args([OsString::from("-F"), configuration.as_os_str().to_owned()])
        .args(if proxy {
            Vec::<&str>::new()
        } else {
            vec!["-o", "ProxyCommand=none", "-o", "ProxyJump=none"]
        })
        .args([
            "-T",
            "-o",
            "BatchMode=yes",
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
    let failure = match (outcome.termination, outcome.process) {
        (SupervisedTermination::TimedOut, _) => "Desktop SSH verification timed out",
        (SupervisedTermination::Cancelled, _) => "Desktop SSH verification was cancelled",
        (SupervisedTermination::Backpressure(_), _) => {
            "Desktop SSH verification exceeded its output limit"
        }
        (SupervisedTermination::Natural, NativeProcessTermination::Signal { .. }) => {
            "Desktop SSH verification process was terminated by a signal"
        }
        (SupervisedTermination::Natural, NativeProcessTermination::Exit { exit_code: 0 }) => {
            if outcome.stdout == b"spacesuit-ssh-ready" {
                return Ok(());
            }
            "Desktop SSH verification returned an unexpected readiness response"
        }
        (SupervisedTermination::Natural, NativeProcessTermination::Exit { .. }) => {
            "Desktop SSH verification process exited unsuccessfully"
        }
    };
    Err(HostControlError::invalid(failure).into())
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
) -> Result<Option<RuntimeSshEndpoint>, CommandError> {
    let path = endpoint_configuration(selector)?;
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
    Ok(Some(RuntimeSshEndpoint {
        host_address: field("HostName ")?.to_owned(),
        host_port: field("Port ")?
            .parse()
            .map_err(|_| ssh_io("SSH endpoint port"))?,
        runtime_user: spacesuit_core::host_control::Id::new(field("User ")?)?,
    }))
}

pub(super) fn endpoint_configuration(
    selector: &ConnectionSelector,
) -> Result<PathBuf, CommandError> {
    let (key_id, _) = identity_names(
        selector.project_id.as_str(),
        &selector.session,
        &selector.environment_id,
    );
    let home = dirs::home_dir()
        .ok_or_else(|| HostControlError::invalid("the native user home is unavailable"))?;
    Ok(home
        .join(".ssh/spacesuit")
        .join(format!("{key_id}.endpoint")))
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

fn preparation_command(path: &Path, selector: &ConnectionSelector) -> Result<String, CommandError> {
    let text = path
        .to_str()
        .filter(|text| !text.contains(['\r', '\n', '\0']))
        .ok_or_else(|| HostControlError::invalid("the native SSH helper path is invalid"))?;
    let selector = selector.encode()?;
    let command = if cfg!(windows) {
        // Windows Match exec uses cmd.exe. Encode the PowerShell invocation so
        // literal executable paths never undergo cmd percent expansion.
        let script = format!(
            "$ErrorActionPreference = 'Stop'; & '{}' __ssh-prepare --selector '{selector}'; exit $LASTEXITCODE",
            text.replace('\'', "''"),
        );
        let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
        format!(
            "%SystemRoot%/System32/WindowsPowerShell/v1.0/powershell.exe -NoProfile -NonInteractive -EncodedCommand {}",
            general_purpose::STANDARD.encode(bytes),
        )
    } else {
        // Older OpenSSH Match parsers do not support nested double quotes or
        // backslash-escaped quotes. Keep shell quoting inside the outer SSH
        // quotes and emit literal quote/backslash characters with printf.
        let executable: String = text
            .chars()
            .map(|character| match character {
                '\'' => "'$(printf '\\047')'".to_owned(),
                '"' => "'$(printf '\\042')'".to_owned(),
                '\\' => "'$(printf '\\134')'".to_owned(),
                character => character.to_string(),
            })
            .collect();
        format!("'{executable}' __ssh-prepare --selector {selector}")
    };
    Ok(format!("\"{}\"", command.replace('%', "%%")))
}

fn failed_preparation_cleanup(command: &str) -> String {
    // Windows keeps the alias file open during Match exec. On a failed actual
    // connection, repeat the finite command after parsing closes that file so
    // deletion cleanup can finish. It never relays bytes; a successful first
    // preparation selects ProxyCommand none from the endpoint include.
    if cfg!(windows) {
        format!("  ProxyCommand cmd.exe /c {command}\n")
    } else {
        String::new()
    }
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

pub(super) fn existing_directory(path: &Path) -> Result<bool, CommandError> {
    match optional_metadata(path)? {
        None => Ok(false),
        Some(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => Ok(true),
        Some(_) => {
            Err(HostControlError::invalid("an SSH or Desktop directory path is unsafe").into())
        }
    }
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
    let Some(expected) = read_regular_file(path, MAX_SSH_CONFIG_BYTES)? else {
        return Ok(());
    };
    let mut retries = 0;
    loop {
        match fs::remove_file(path) {
            Ok(()) => return Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            // Windows readers can briefly deny deletion while reading SSH config.
            Err(error) if cfg!(windows) && error.raw_os_error() == Some(32) && retries < 40 => {
                retries += 1;
                std::thread::sleep(Duration::from_millis(50));
                let Some(current) = read_regular_file(path, MAX_SSH_CONFIG_BYTES)? else {
                    return Ok(());
                };
                if current != expected {
                    return Err(HostControlError::invalid(
                        "the owned SSH file changed during cleanup",
                    )
                    .into());
                }
            }
            Err(_) => return Err(ssh_io("SSH file removal").into()),
        }
    }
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
    use spacesuit_core::environment::derive_environment_id;

    use super::*;

    #[test]
    fn prepared_default_identity_is_reused_without_publishing_an_endpoint() {
        let fixture = Fixture::new();
        let instance = EnvironmentInstanceId::default();
        let environment = Id::new(derive_environment_id("project-a", &instance).unwrap()).unwrap();
        let identity =
            prepare_identity_at(&fixture.0, "project-a", &instance, &environment).unwrap();
        let private = identity.directory.join(format!("{}.key", identity.key_id));
        let before = fs::read(&private).unwrap();
        let repeated =
            prepare_identity_at(&fixture.0, "project-a", &instance, &environment).unwrap();
        assert_eq!(identity.public_key, repeated.public_key);
        assert_eq!(fs::read(&private).unwrap(), before);
        assert_eq!(
            fs::read_to_string(fixture.0.join(".ssh/config"))
                .unwrap()
                .matches(INCLUDE_LINE)
                .count(),
            1
        );
        let names = fs::read_dir(&identity.directory)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        assert_eq!(names.len(), 2);
        assert!(
            names
                .iter()
                .all(|name| name.ends_with(".key") || name.ends_with(".key.pub"))
        );
    }

    // TC-ACC-HOST-CONTROL-001, FR-HOST-CONTROL-006-OPERATIONS AC-11.
    #[cfg(unix)]
    #[test]
    fn ssh_registration_survives_removing_the_launch_build() {
        use std::{os::unix::fs::symlink, process::Command};

        // Isolate PATH from parallel tests. The fixture's port and PATH prevent
        // the post-publication probes from reaching any actual environment.
        if let Some(root) = env::var_os("SPACESUIT_TEST_SSH_ROOT") {
            let directory = PathBuf::from(root).join("ssh");
            let identity = DesktopSshIdentity {
                key_id: "project-a".into(),
                host_alias: "spacesuit-project-a".into(),
                directory,
                public_key: Vec::new(),
            };
            let wrapper = identity.directory.join("project-a.conf");
            let selector = read_selector(&fs::read(&wrapper).unwrap())
                .unwrap()
                .unwrap();
            let ready = RuntimeSshReady {
                endpoint: RuntimeSshEndpoint {
                    host_address: "127.0.0.1".into(),
                    host_port: 0,
                    runtime_user: Id::new("developer").unwrap(),
                },
                radio_endpoint: None,
                host_public_key: "fixture key".into(),
            };
            let error = register(&identity, ready.clone(), Some(&selector)).unwrap_err();
            if env::var_os("SPACESUIT_TEST_MISSING_INSTALL").is_some() {
                assert!(error.to_string().contains("installed Spacesuit"));
                return;
            }
            assert!(error.to_string().contains("nonzero loopback port"));
            assert!(
                complete_preparation(&identity, &selector, ready, true)
                    .unwrap_err()
                    .to_string()
                    .contains("OpenSSH ssh was not found")
            );
            return;
        }

        let fixture = Fixture::new();
        let worktree = fixture.0.join("worktree");
        let build = worktree.join("target/release");
        let bin = fixture.0.join("installed cli/bin");
        let installed = bin.join("spacesuit");
        fs::create_dir_all(&build).unwrap();
        fs::create_dir_all(&bin).unwrap();
        let launch = build.join("spacesuit");
        symlink(env::current_exe().unwrap(), &launch).unwrap();
        let local_bin = worktree.join("tools/bin");
        fs::create_dir_all(&local_bin).unwrap();
        fs::write(worktree.join(".git"), "worktree fixture").unwrap();
        symlink(&installed, local_bin.join("spacesuit")).unwrap();
        let mut command = Command::new(&launch);
        command
            .arg("ssh_registration_survives_removing_the_launch_build")
            .env("SPACESUIT_TEST_SSH_ROOT", &fixture.0)
            .env("PATH", env::join_paths([&build, &local_bin, &bin]).unwrap());
        let publish = |command: &mut Command| {
            let result = command.output().unwrap();
            assert!(result.status.success(), "{result:?}");
        };
        let selector = fixture.selector(EnvironmentInstanceId::default());
        let wrapper = fixture.declare(&selector);
        let endpoint = wrapper.with_extension("endpoint");
        let pin = wrapper.with_extension("known_hosts");
        fs::write(&pin, "retained pin").unwrap();
        let snapshot = || [&wrapper, &endpoint, &pin].map(|path| fs::read(path).unwrap());
        let before = snapshot();
        // A bin link into a build directory is not an installation either.
        symlink(&launch, &installed).unwrap();
        publish(command.env("SPACESUIT_TEST_MISSING_INSTALL", "1"));
        assert_eq!(snapshot(), before);

        let first = fixture.0.join("version-1/bin/spacesuit");
        fs::create_dir_all(first.parent().unwrap()).unwrap();
        fs::write(&first, "#!/bin/sh\nexit 1\n").unwrap();
        set_private_permissions(&first, 0o700).unwrap();
        fs::remove_file(&installed).unwrap();
        symlink(&first, &installed).unwrap();
        publish(command.env_remove("SPACESUIT_TEST_MISSING_INSTALL"));
        fs::remove_dir_all(worktree).unwrap();
        fs::remove_file(&installed).unwrap();
        fs::write(
            &installed,
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$MARKER\"\n",
        )
        .unwrap();
        set_private_permissions(&installed, 0o700).unwrap();

        let endpoint = fs::read_to_string(endpoint).unwrap();
        assert!(endpoint.contains(&format!(
            "ProxyCommand '{}' ssh-proxy ",
            installed.display()
        )));
        let marker = fixture.0.join("arguments");
        // A separate config avoids reading any real user's endpoint include.
        let config = fs::read_to_string(&wrapper).unwrap().replace(
            "Include ~/.ssh/spacesuit/project-a.endpoint",
            "HostName 127.0.0.1",
        );
        fs::write(&wrapper, config).unwrap();
        let output = Command::new(find_ssh_program("ssh").unwrap())
            .arg("-F")
            .arg(&wrapper)
            .args(["-G", "spacesuit-project-a"])
            .env("PATH", "/usr/bin:/bin")
            .env("MARKER", &marker)
            .output()
            .unwrap();
        assert!(output.status.success());
        assert_eq!(
            fs::read_to_string(marker).unwrap(),
            format!(
                "__ssh-prepare\n--selector\n{}\n",
                selector.encode().unwrap()
            )
        );
    }

    #[test]
    fn pending_connection_removes_old_endpoint_and_preparation_preserves_open_wrapper() {
        let fixture = Fixture::new();
        let selector = fixture.selector(EnvironmentInstanceId::default());
        let (key_id, host_alias) =
            identity_names("project-a", &selector.session, &selector.environment_id);
        let identity = DesktopSshIdentity {
            key_id,
            host_alias,
            directory: fixture.0.join("ssh"),
            public_key: Vec::new(),
        };
        let wrapper = identity.directory.join(format!("{}.conf", identity.key_id));
        let endpoint = wrapper.with_extension("endpoint");
        fs::write(&endpoint, b"stale endpoint").unwrap();
        let clients = ClientRegistration::default();
        let installed = fixture.0.join("bin/spacesuit");
        declare_pending(&identity, &selector, &clients, &installed).unwrap();
        assert!(!endpoint.exists());
        assert!(!wrapper.with_extension("known_hosts").exists());
        let before = fs::read(&wrapper).unwrap();
        assert_eq!(read_selector(&before).unwrap(), Some(selector.clone()));
        assert!(std::str::from_utf8(&before).unwrap().contains(&format!(
            "Match originalhost {} exec {}",
            identity.host_alias,
            preparation_command(&installed, &selector).unwrap()
        )));
        #[cfg(windows)]
        let _reader = {
            use std::os::windows::fs::OpenOptionsExt;
            OpenOptions::new()
                .read(true)
                .share_mode(1)
                .open(&wrapper)
                .unwrap()
        };
        let result = register_transport(
            &identity,
            RuntimeSshReady {
                endpoint: RuntimeSshEndpoint {
                    host_address: "127.0.0.1".into(),
                    host_port: 0,
                    runtime_user: Id::new("developer").unwrap(),
                },
                host_public_key: "fixture key".into(),
                radio_endpoint: None,
            },
            Some(&selector),
            None,
            &clients,
            None,
        );
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("nonzero loopback port")
        );
        assert_eq!(fs::read(&wrapper).unwrap(), before);
        let endpoint = fs::read_to_string(&endpoint).unwrap();
        assert!(endpoint.contains("StrictHostKeyChecking yes"));
        assert!(endpoint.contains("PasswordAuthentication no"));
    }

    #[allow(dead_code)]
    mod kubernetes_fixture {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../spacesuit-provider-kubernetes/tests/support/mod.rs"
        ));
    }

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            let root = env::temp_dir().join(format!(
                "spacesuit-ssh-cleanup-{}",
                random_suffix().unwrap()
            ));
            fs::create_dir(&root).unwrap();
            fs::create_dir(root.join("ssh")).unwrap();
            fs::create_dir(root.join("codex-app")).unwrap();
            Self(root)
        }

        fn selector(&self, session: EnvironmentInstanceId) -> ConnectionSelector {
            ConnectionSelector::new(
                &self.0,
                Id::new("project-a").unwrap(),
                Id::new(derive_environment_id("project-a", &session).unwrap()).unwrap(),
                session,
            )
            .unwrap()
        }

        fn declare(&self, selector: &ConnectionSelector) -> PathBuf {
            let (key, alias) = identity_names(
                selector.project_id.as_str(),
                &selector.session,
                &selector.environment_id,
            );
            let path = self.0.join("ssh").join(format!("{key}.conf"));
            fs::write(&path, registration_text(selector)).unwrap();
            fs::write(
                path.with_extension("endpoint"),
                format!(
                    "{CONNECTION_PREFIX}{}\n  HostName 127.0.0.1\n  Port 2222\n",
                    selector.encode().unwrap()
                ),
            )
            .unwrap();
            fs::write(self.0.join("codex-app/config.json"), serde_json::to_vec(&serde_json::json!({
                "version": 1,
                "remoteConnections": [{"sshAlias": alias, "projects": [{"remotePath": "/workspace"}]}]
            })).unwrap()).unwrap();
            path
        }

        fn remove(&self, selector: &ConnectionSelector) -> Result<bool, CommandError> {
            unregister_at(
                &self.0.join("ssh"),
                &self.0.join("codex-app"),
                &selector.project_id,
                &selector.session,
                &selector.environment_id,
                Some(DesktopDeclarationOwnership::Connection),
                None,
            )
        }

        fn declare_kubernetes(
            &self,
            selector: &ConnectionSelector,
            resources: spacesuit_provider_kubernetes::KubernetesResourceSet,
            ownership: DesktopDeclarationOwnership,
        ) -> PathBuf {
            let path = self.declare(selector);
            let registration = ClientRegistration {
                declaration: Some(DesktopDeclaration {
                    directory: self.0.join("codex-app"),
                    ownership,
                }),
                kubernetes: Some(resources),
                ..Default::default()
            };
            fs::write(
                &path,
                format!(
                    "{CLIENT_STATE_PREFIX}{}\n{}",
                    serde_json::to_string(&registration).unwrap(),
                    registration_text(selector)
                ),
            )
            .unwrap();
            path
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    fn registration_text(selector: &ConnectionSelector) -> String {
        format!(
            "{CONNECTION_PREFIX}{}\nHost {}\n",
            selector.encode().unwrap(),
            selector_alias(selector)
        )
    }

    fn kubernetes_resources(
        selector: &ConnectionSelector,
        runtime: &str,
    ) -> spacesuit_provider_kubernetes::KubernetesResourceSet {
        let namespace = |name, number| {
            serde_json::json!({"name":name,
            "uid":format!("00000000-0000-0000-0000-{number:012}")})
        };
        let workload = namespace("workloads", 2);
        let handles: Vec<_> = [
            ("Pod", "", "compute"),
            ("StatefulSet", "apps", "compute"),
            ("PersistentVolumeClaim", "", "environment"),
            ("Service", "", "session-service"),
        ].into_iter().enumerate().map(|(index, (kind, group, scope))| serde_json::json!({
            "runtimeId":runtime,"namespaceUid":workload["uid"],"apiGroup":group,
            "kind":kind,"scope":scope,"name":format!("owned-{index}"),
            "uid":format!("00000000-0000-0000-0000-{:012}", index + 10),"resourceVersion":"1",
            "intentDigest":spacesuit_core::configuration::Digest::of_text("SSH registration fixture"),
            "owner":{"projectId":selector.project_id,"environmentId":selector.environment_id,
                "generation":1}
        })).collect();
        serde_json::from_value(serde_json::json!({
            "target":{"runtimeId":runtime,"systemNamespace":namespace("system", 1),
                "workloadNamespace":workload,"engineNamespace":namespace("engine", 3)},
            "environmentInstanceId":selector.session,"workspaceId":"workspace",
            "creationNonce":"created","image":format!("registry.example.test/image@sha256:{}", "a".repeat(64)),
            "runtimeUser":"developer","mode":"default","resources":handles,
            "termination":"unknown","applicationReady":false
        })).unwrap()
    }

    fn namespaces(
        resources: &spacesuit_provider_kubernetes::KubernetesResourceSet,
    ) -> Vec<spacesuit_provider_kubernetes::NamespaceBinding> {
        let target = resources.target();
        vec![
            target.system_namespace().clone(),
            target.workload_namespace().clone(),
            target.engine_namespace().clone(),
        ]
    }

    #[test]
    fn kubernetes_publication_requires_the_locked_ready_original_installation() {
        use std::sync::mpsc;

        // K27: a delayed native launch cannot recreate client declarations
        // after removal, publish during pending cleanup, or adopt a successor.
        let fixture = Fixture::new();
        let store = OperationsStore::open(fixture.0.join("state")).unwrap();
        let selected = fixture.selector(EnvironmentInstanceId::default());
        let resources = kubernetes_resources(&selected, "selected-runtime");
        let path = fixture.declare_kubernetes(
            &selected,
            resources.clone(),
            DesktopDeclarationOwnership::Connection,
        );
        let ssh_before = fs::read(&path).unwrap();
        let config_path = fixture.0.join("codex-app/config.json");
        let desktop_before = fs::read(&config_path).unwrap();
        let target = resources.target();
        let mut deployment = kubernetes_fixture::deployment();
        deployment["runtimeId"] = serde_json::json!(target.runtime_id());
        deployment["systemNamespace"] = serde_json::json!(target.system_namespace());
        deployment["workloadNamespace"] = serde_json::json!(target.workload_namespace());
        deployment["networkEngine"]["namespace"] = serde_json::json!(target.engine_namespace());
        let deployment: spacesuit_provider_kubernetes::Deployment =
            serde_json::from_value(deployment).unwrap();
        let connection = spacesuit_provider_kubernetes::RuntimeConnection::new(
            target.runtime_id().clone(),
            &fixture.0.join("not-read-kubeconfig"),
            "selected".into(),
        )
        .unwrap();
        let runtime = spacesuit_core::operations::NamedRuntime {
            name: Id::new("selected").unwrap(),
            runtime_id: target.runtime_id().clone(),
            target: spacesuit_provider_kubernetes::KubernetesTarget::new(
                &deployment,
                Some(connection.clone()),
            )
            .unwrap(),
        };
        let installation = serde_json::json!({"name":runtime.name,"connection":connection,
            "system":target.system_namespace(),"workload":target.workload_namespace(),
            "engine":target.engine_namespace(),"deployment":deployment,"ready":true});
        store.write_runtime(&runtime).unwrap();
        store
            .write_project_runtime(&runtime.bind_project(selected.project_id.clone()))
            .unwrap();
        store
            .write_runtime_installation(&runtime.name, &installation)
            .unwrap();

        let mut incomplete = installation.clone();
        incomplete["ready"] = serde_json::json!(false);
        store
            .write_runtime_installation(&runtime.name, &incomplete)
            .unwrap();
        assert!(lock_kubernetes_registration_at(&store, &selected.project_id, target).is_err());
        let mut replacement = installation.clone();
        let replacement_uid = serde_json::json!("00000000-0000-0000-0000-000000000099");
        replacement["system"]["uid"] = replacement_uid.clone();
        replacement["deployment"]["systemNamespace"]["uid"] = replacement_uid;
        store
            .write_runtime_installation(&runtime.name, &replacement)
            .unwrap();
        assert!(lock_kubernetes_registration_at(&store, &selected.project_id, target).is_err());
        let mut rebound = runtime.clone();
        rebound.target = spacesuit_provider_kubernetes::KubernetesTarget::new(
            &serde_json::from_value(replacement["deployment"].clone()).unwrap(),
            runtime.target.connection().cloned(),
        )
        .unwrap();
        store.write_runtime(&rebound).unwrap();
        store
            .write_project_runtime(&rebound.bind_project(selected.project_id.clone()))
            .unwrap();
        assert!(lock_kubernetes_registration_at(&store, &selected.project_id, target).is_err());

        store.write_runtime(&runtime).unwrap();
        store
            .write_project_runtime(&runtime.bind_project(selected.project_id.clone()))
            .unwrap();
        store
            .write_runtime_installation(&runtime.name, &installation)
            .unwrap();
        for remove_while_waiting in [false, true] {
            let contender = store.lock_environment_set().unwrap();
            let (started_tx, started_rx) = mpsc::channel();
            let (result_tx, result_rx) = mpsc::channel();
            std::thread::scope(|scope| {
                scope.spawn(|| {
                    started_tx.send(()).unwrap();
                    result_tx
                        .send(lock_kubernetes_registration_at(
                            &store,
                            &selected.project_id,
                            target,
                        ))
                        .unwrap();
                });
                started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
                assert!(matches!(
                    result_rx.recv_timeout(Duration::from_millis(150)),
                    Err(mpsc::RecvTimeoutError::Timeout)
                ));
                if remove_while_waiting {
                    store.forget_runtime(&runtime, &installation).unwrap();
                }
                drop(contender);
                let result = result_rx.recv_timeout(Duration::from_secs(5)).unwrap();
                if remove_while_waiting {
                    assert!(matches!(
                        result,
                        Err(CommandError::HostControl(error))
                            if error.message == "the Kubernetes registration changed before native client publication"
                    ));
                } else {
                    let publication = result.unwrap();
                    assert!(store.lock_environment_set().is_err());
                    drop(publication);
                }
            });
        }
        assert_eq!(fs::read(path).unwrap(), ssh_before);
        assert_eq!(fs::read(config_path).unwrap(), desktop_before);
    }

    #[test]
    fn runtime_cleanup_matches_runtime_and_each_namespace_and_preserves_foreign_connections() {
        // K27 / TC-ACC-HOST-CONTROL-001: a removed installation retires only
        // its proven local clients, including when another installation remains.
        let fixture = Fixture::new();
        let selected = fixture.selector(EnvironmentInstanceId::default());
        let other = fixture.selector(EnvironmentInstanceId::new("other").unwrap());
        let resources = kubernetes_resources(&selected, "removed-runtime");
        let runtime = resources.target().runtime_id().clone();
        let selected_namespaces = namespaces(&resources);
        let path = fixture.declare_kubernetes(
            &selected,
            resources,
            DesktopDeclarationOwnership::Connection,
        );
        let other_path = fixture.declare_kubernetes(
            &other,
            kubernetes_resources(&other, "retained-runtime"),
            DesktopDeclarationOwnership::Connection,
        );
        let foreign = fs::read(&other_path).unwrap();
        let manual = fixture.0.join("ssh/manual.conf");
        fs::write(&manual, "Host manual\n  HostName manual.example.test\n").unwrap();
        for suffix in ["key", "key.pub", "known_hosts"] {
            fs::write(path.with_extension(suffix), b"selected key fixture").unwrap();
            fs::write(other_path.with_extension(suffix), b"other key fixture").unwrap();
        }
        let config_path = fixture.0.join("codex-app/config.json");
        let other_connection = serde_json::json!({"sshAlias":selector_alias(&other), "projects":[{"remotePath":"/workspace"}]});
        let manual_connection =
            serde_json::json!({"sshAlias":"manual", "projects":[{"remotePath":"/manual"}]});
        let config = serde_json::json!({"version":1,"remoteConnections":[
            {"sshAlias":selector_alias(&selected), "projects":[{"remotePath":"/workspace"}]},
            other_connection, manual_connection
        ]});
        fs::write(&config_path, serde_json::to_vec(&config).unwrap()).unwrap();
        let selected_bytes = fs::read(&path).unwrap();
        unregister_kubernetes_runtime_at(
            &fixture.0.join("ssh"),
            &Id::new("another-runtime").unwrap(),
            &selected_namespaces,
        )
        .unwrap();
        for index in 0..selected_namespaces.len() {
            let mut replacement = selected_namespaces.clone();
            replacement[index].uid = spacesuit_provider_kubernetes::ObjectUid::new(
                "00000000-0000-0000-0000-000000000099",
            )
            .unwrap();
            unregister_kubernetes_runtime_at(&fixture.0.join("ssh"), &runtime, &replacement)
                .unwrap();
        }
        let mut renamed = selected_namespaces.clone();
        renamed[0].name = spacesuit_provider_kubernetes::ObjectName::new("renamed-system").unwrap();
        unregister_kubernetes_runtime_at(&fixture.0.join("ssh"), &runtime, &renamed).unwrap();
        assert_eq!(fs::read(&path).unwrap(), selected_bytes);
        for suffix in ["key", "key.pub", "known_hosts"] {
            assert_eq!(
                fs::read(path.with_extension(suffix)).unwrap(),
                b"selected key fixture"
            );
        }
        assert_eq!(
            fs::read(&config_path).unwrap(),
            serde_json::to_vec(&config).unwrap()
        );
        for _ in 0..2 {
            unregister_kubernetes_runtime_at(
                &fixture.0.join("ssh"),
                &runtime,
                &selected_namespaces,
            )
            .unwrap();
        }
        assert!(!path.exists());
        assert!(!path.with_extension("endpoint").exists());
        assert_eq!(fs::read(&other_path).unwrap(), foreign);
        assert!(other_path.with_extension("endpoint").exists());
        for suffix in ["key", "key.pub", "known_hosts"] {
            assert!(!path.with_extension(suffix).exists());
            assert_eq!(
                fs::read(other_path.with_extension(suffix)).unwrap(),
                b"other key fixture"
            );
        }
        assert_eq!(
            fs::read_to_string(manual).unwrap(),
            "Host manual\n  HostName manual.example.test\n"
        );
        let config: serde_json::Value =
            serde_json::from_slice(&fs::read(config_path).unwrap()).unwrap();
        assert_eq!(
            config["remoteConnections"],
            serde_json::json!([other_connection, manual_connection])
        );
    }

    #[test]
    fn runtime_cleanup_preserves_manual_projects_and_reused_desktop_declarations() {
        for ownership in [
            DesktopDeclarationOwnership::Workspace,
            DesktopDeclarationOwnership::Reused,
        ] {
            let fixture = Fixture::new();
            let selected = fixture.selector(EnvironmentInstanceId::new("review").unwrap());
            let resources = kubernetes_resources(&selected, "removed-runtime");
            let runtime = resources.target().runtime_id().clone();
            let selected_namespaces = namespaces(&resources);
            let path = fixture.declare_kubernetes(&selected, resources, ownership);
            let config_path = fixture.0.join("codex-app/config.json");
            let config = serde_json::json!({"version":1,"remoteConnections":[
                {"sshAlias":selector_alias(&selected),"projects":[{"remotePath":"/workspace"},{"remotePath":"/manual"}]}
            ]});
            fs::write(&config_path, serde_json::to_vec(&config).unwrap()).unwrap();
            unregister_kubernetes_runtime_at(
                &fixture.0.join("ssh"),
                &runtime,
                &selected_namespaces,
            )
            .unwrap();
            assert!(!path.exists());
            let remaining: serde_json::Value =
                serde_json::from_slice(&fs::read(config_path).unwrap()).unwrap();
            if ownership == DesktopDeclarationOwnership::Reused {
                assert_eq!(remaining, config);
            } else {
                assert_eq!(
                    remaining["remoteConnections"][0]["projects"],
                    serde_json::json!([{"remotePath":"/manual"}])
                );
            }
        }
    }

    #[test]
    fn runtime_cleanup_refuses_mismatched_selector_and_noncanonical_filename() {
        for wrong_filename in [false, true] {
            let fixture = Fixture::new();
            let selected = fixture.selector(EnvironmentInstanceId::default());
            let other = fixture.selector(EnvironmentInstanceId::new("other").unwrap());
            let resources = kubernetes_resources(
                if wrong_filename { &selected } else { &other },
                "removed-runtime",
            );
            let runtime = resources.target().runtime_id().clone();
            let selected_namespaces = namespaces(&resources);
            let mut path = fixture.declare_kubernetes(
                &selected,
                resources,
                DesktopDeclarationOwnership::Connection,
            );
            if wrong_filename {
                let destination = path.with_file_name("unproven.conf");
                fs::rename(&path, &destination).unwrap();
                path = destination;
            }
            let before = fs::read(&path).unwrap();
            let config_path = fixture.0.join("codex-app/config.json");
            let config = fs::read(&config_path).unwrap();
            assert!(
                unregister_kubernetes_runtime_at(
                    &fixture.0.join("ssh"),
                    &runtime,
                    &selected_namespaces
                )
                .is_err()
            );
            assert_eq!(fs::read(path).unwrap(), before);
            assert_eq!(fs::read(config_path).unwrap(), config);
        }
    }

    #[test]
    fn runtime_cleanup_preserves_registration_replaced_after_selection() {
        let fixture = Fixture::new();
        let selected = fixture.selector(EnvironmentInstanceId::default());
        let path = fixture.declare_kubernetes(
            &selected,
            kubernetes_resources(&selected, "removed-runtime"),
            DesktopDeclarationOwnership::Connection,
        );
        let original = fs::read(&path).unwrap();
        fixture.declare_kubernetes(
            &selected,
            kubernetes_resources(&selected, "replacement-runtime"),
            DesktopDeclarationOwnership::Connection,
        );
        let replacement = fs::read(&path).unwrap();
        let config_path = fixture.0.join("codex-app/config.json");
        let config = fs::read(&config_path).unwrap();
        assert!(
            unregister_at(
                &fixture.0.join("ssh"),
                &fixture.0.join("codex-app"),
                &selected.project_id,
                &selected.session,
                &selected.environment_id,
                Some(DesktopDeclarationOwnership::Connection),
                Some(&original)
            )
            .is_err()
        );
        assert_eq!(fs::read(path).unwrap(), replacement);
        assert_eq!(fs::read(config_path).unwrap(), config);
    }

    #[test]
    fn failed_verification_leaves_published_kubernetes_ownership_for_exact_cleanup() {
        // K27: verification failure after file publication must not orphan the
        // generated connection before its Kubernetes ownership is recorded.
        let fixture = Fixture::new();
        let selected = fixture.selector(EnvironmentInstanceId::default());
        let other = fixture.selector(EnvironmentInstanceId::new("other").unwrap());
        let other_path = fixture.declare(&other);
        let other_before = fs::read(&other_path).unwrap();
        let config_path = fixture.0.join("codex-app/config.json");
        let desktop_before = fs::read(&config_path).unwrap();
        let resources = kubernetes_resources(&selected, "removed-runtime");
        let (key_id, host_alias) = identity_names(
            selected.project_id.as_str(),
            &selected.session,
            &selected.environment_id,
        );
        let directory = fixture.0.join("ssh");
        let path = directory.join(format!("{key_id}.conf"));
        let key_path = directory.join(format!("{key_id}.key"));
        fs::write(&key_path, b"reusable identity fixture").unwrap();
        fs::write(key_path.with_extension("key.pub"), b"public key fixture").unwrap();
        let identity = DesktopSshIdentity {
            key_id,
            host_alias,
            directory: directory.clone(),
            public_key: Vec::new(),
        };
        let clients = ClientRegistration {
            kubernetes: Some(resources.clone()),
            ..Default::default()
        };
        // The common writer publishes first. This invalid local port makes its
        // verifier fail before discovering or executing an external SSH client.
        let ready = RuntimeSshReady {
            endpoint: RuntimeSshEndpoint {
                host_address: "127.0.0.1".into(),
                host_port: 0,
                runtime_user: Id::new("developer").unwrap(),
            },
            radio_endpoint: None,
            host_public_key: "unused fixture key".into(),
        };
        let invalid_endpoint =
            "OPS_INVALID_REQUEST: the SSH endpoint must use a nonzero loopback port";
        assert_eq!(
            register_transport(
                &identity,
                ready.clone(),
                Some(&selected),
                None,
                &clients,
                Some(&fixture.0.join("bin/spacesuit"))
            )
            .unwrap_err()
            .to_string(),
            invalid_endpoint
        );
        let published = fs::read(&path).unwrap();
        let recorded = read_client_registration(&published).unwrap();
        assert_eq!(recorded.kubernetes.as_ref(), Some(&resources));
        assert!(recorded.container.is_none());
        assert_eq!(read_selector(&published).unwrap().as_ref(), Some(&selected));
        assert!(path.with_extension("endpoint").is_file());
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;

            // K06: retained connection files stay usable while OpenSSH reads them.
            let paths = [
                path.with_extension("known_hosts"),
                path.with_extension("endpoint"),
            ];
            let snapshots: Vec<_> = paths.iter().map(|path| fs::read(path).unwrap()).collect();
            let readers: Vec<_> = paths
                .iter()
                .map(|path| {
                    OpenOptions::new()
                        .read(true)
                        .share_mode(1)
                        .open(path)
                        .unwrap()
                })
                .collect();
            assert_eq!(
                register_transport(
                    &identity,
                    ready,
                    Some(&selected),
                    None,
                    &clients,
                    Some(&fixture.0.join("bin/spacesuit"))
                )
                .unwrap_err()
                .to_string(),
                invalid_endpoint
            );
            assert_eq!(fs::read(&path).unwrap(), published);
            for (path, snapshot) in paths.iter().zip(snapshots) {
                assert_eq!(fs::read(path).unwrap(), snapshot);
            }
            drop(readers);
        }
        assert_eq!(fs::read(&key_path).unwrap(), b"reusable identity fixture");
        assert!(
            unregister_at(
                &directory,
                &fixture.0.join("codex-app"),
                &selected.project_id,
                &selected.session,
                &selected.environment_id,
                None,
                Some(&published)
            )
            .unwrap()
        );
        assert!(!path.exists());
        assert!(!path.with_extension("endpoint").exists());
        for suffix in ["key", "key.pub", "known_hosts"] {
            assert!(!path.with_extension(suffix).exists());
        }
        assert_eq!(fs::read(other_path).unwrap(), other_before);
        assert_eq!(fs::read(config_path).unwrap(), desktop_before);
    }

    #[cfg(windows)]
    #[test]
    fn initial_client_registration_stays_unchanged_while_openssh_reads_it() {
        use std::os::windows::fs::OpenOptionsExt;

        let fixture = Fixture::new();
        let selector = fixture.selector(EnvironmentInstanceId::default());
        let (key_id, host_alias) = identity_names(
            selector.project_id.as_str(),
            &selector.session,
            &selector.environment_id,
        );
        let directory = fixture.0.join("ssh");
        let path = directory.join(format!("{key_id}.conf"));
        let prefix = client_registration_prefix(&ClientRegistration::default()).unwrap();
        let contents = format!("{prefix}{}", registration_text(&selector));
        fs::write(&path, &contents).unwrap();
        let endpoint = path.with_extension("endpoint");
        let endpoint_before = format!(
            "{CONNECTION_PREFIX}{}\n  HostName 127.0.0.1\n  Port 2222\n",
            selector.encode().unwrap()
        );
        fs::write(&endpoint, &endpoint_before).unwrap();
        // Match the OpenSSH reader: another reader is allowed, replacement is not.
        let reader = OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&path)
            .unwrap();
        let identity = DesktopSshIdentity {
            key_id,
            host_alias,
            directory,
            public_key: Vec::new(),
        };
        identity
            .record_client_registration(&ClientRegistration::default())
            .unwrap();
        assert_eq!(
            client_registration_prefix(&read_client_registration(contents.as_bytes()).unwrap())
                .unwrap(),
            prefix
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), contents);
        let clients = ClientRegistration {
            kubernetes: Some(kubernetes_resources(&selector, "replacement-runtime")),
            ..Default::default()
        };
        let ready = RuntimeSshReady {
            endpoint: RuntimeSshEndpoint {
                host_address: "127.0.0.1".into(),
                host_port: 0,
                runtime_user: Id::new("developer").unwrap(),
            },
            radio_endpoint: None,
            host_public_key: "unused fixture key".into(),
        };
        // Windows must refuse the changed wrapper before advancing its endpoint.
        // The invalid port also prevents external SSH if publication regresses.
        assert!(
            register_transport(
                &identity,
                ready,
                Some(&selector),
                None,
                &clients,
                Some(&fixture.0.join("bin/spacesuit"))
            )
            .is_err()
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), contents);
        assert_eq!(fs::read_to_string(&endpoint).unwrap(), endpoint_before);
        drop(reader);
    }

    // TC-ACC-HOST-CONTROL-001: cleanup uses retained ownership, not a live SSH
    // connection, removes the environment's own key pair and pinned host key,
    // and preserves other sessions.
    #[test]
    fn cleanup_removes_the_environment_keys_preserves_other_sessions_and_repeats() {
        let fixture = Fixture::new();
        let default = fixture.selector(EnvironmentInstanceId::default());
        let other = fixture.selector(EnvironmentInstanceId::new("review").unwrap());
        let other_path = fixture.declare(&other);
        let selected_path = fixture.declare(&default);
        let key_files = |path: &Path| {
            ["key", "key.pub", "known_hosts"].map(|suffix| path.with_extension(suffix))
        };
        for path in key_files(&selected_path)
            .into_iter()
            .chain(key_files(&other_path))
        {
            fs::write(path, b"test identity").unwrap();
        }
        assert!(fixture.remove(&default).unwrap());
        assert!(!selected_path.exists());
        assert!(!selected_path.with_extension("endpoint").exists());
        assert!(key_files(&selected_path).iter().all(|path| !path.exists()));
        assert!(other_path.with_extension("endpoint").exists());
        assert_eq!(
            fs::read_to_string(&other_path).unwrap(),
            registration_text(&other)
        );
        assert!(key_files(&other_path).iter().all(|path| path.exists()));
        assert!(!fixture.remove(&default).unwrap());
        assert!(fixture.remove(&other).unwrap());
        assert!(!other_path.exists());
        assert!(!other_path.with_extension("endpoint").exists());
        assert!(key_files(&other_path).iter().all(|path| !path.exists()));
    }

    #[test]
    fn cleanup_resumes_after_either_registration_is_already_absent() {
        let fixture = Fixture::new();
        let selected = fixture.selector(EnvironmentInstanceId::default());
        let path = fixture.declare(&selected);
        super::super::desktop_project::unregister_at(
            &fixture.0.join("codex-app"),
            &selector_alias(&selected),
            Some(DesktopDeclarationOwnership::Connection),
        )
        .unwrap();
        assert!(fixture.remove(&selected).unwrap());
        assert!(!path.exists());
        let path = fixture.declare(&selected);
        fs::remove_file(path).unwrap();
        assert!(fixture.remove(&selected).unwrap());
        let config: serde_json::Value =
            serde_json::from_slice(&fs::read(fixture.0.join("codex-app/config.json")).unwrap())
                .unwrap();
        assert_eq!(config["remoteConnections"], serde_json::json!([]));
    }

    // TC-ACC-HOST-CONTROL-001: a transient Windows reader must not leave
    // successful environment removal reported as failed local cleanup.
    #[cfg(windows)]
    #[test]
    fn cleanup_retries_a_transient_windows_sharing_violation() {
        use std::os::windows::fs::OpenOptionsExt as _;

        let fixture = Fixture::new();
        let selected = fixture.selector(EnvironmentInstanceId::default());
        let path = fixture.declare(&selected);
        let reader = fs::OpenOptions::new()
            .read(true)
            .share_mode(1 | 2) // Share reads/writes, but hold deletion.
            .open(&path)
            .unwrap();
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(600));
            drop(reader);
        });
        let result = fixture.remove(&selected);
        release.join().unwrap();
        assert!(result.unwrap());
        assert!(!path.exists());
        assert!(!path.with_extension("endpoint").exists());
    }

    #[cfg(windows)]
    #[test]
    fn cleanup_preserves_a_persistently_locked_windows_registration() {
        use std::os::windows::fs::OpenOptionsExt as _;

        let fixture = Fixture::new();
        let selected = fixture.selector(EnvironmentInstanceId::default());
        let path = fixture.declare(&selected);
        let reader = fs::OpenOptions::new()
            .read(true)
            .share_mode(1 | 2)
            .open(&path)
            .unwrap();
        assert!(fixture.remove(&selected).is_err());
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            registration_text(&selected)
        );
        drop(reader);
        assert!(fixture.remove(&selected).unwrap());
        assert!(!path.exists());
    }

    #[test]
    fn mismatched_or_unsafe_registration_preserves_both_files() {
        let fixture = Fixture::new();
        let selected = fixture.selector(EnvironmentInstanceId::default());
        let other = fixture.selector(EnvironmentInstanceId::new("other").unwrap());
        let path = fixture.declare(&selected);
        let config_path = fixture.0.join("codex-app/config.json");
        let config = fs::read(&config_path).unwrap();
        for text in [
            registration_text(&other),
            format!("{}Host unrelated\n", registration_text(&selected)),
            format!("Host {}\n", selector_alias(&selected)),
        ] {
            fs::write(&path, &text).unwrap();
            assert!(fixture.remove(&selected).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
            assert_eq!(fs::read(&config_path).unwrap(), config);
        }
        fs::write(&path, registration_text(&selected)).unwrap();
        fs::write(&config_path, b"invalid configuration").unwrap();
        assert!(fixture.remove(&selected).is_err());
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            registration_text(&selected)
        );
        assert_eq!(fs::read(&config_path).unwrap(), b"invalid configuration");
    }

    #[test]
    fn cleanup_preserves_unproven_endpoint_includes_and_the_registration() {
        let fixture = Fixture::new();
        let selected = fixture.selector(EnvironmentInstanceId::default());
        let other = fixture.selector(EnvironmentInstanceId::new("other").unwrap());
        let path = fixture.declare(&selected);
        let endpoint = path.with_extension("endpoint");
        let declaration = fixture.0.join("codex-app/config.json");
        let before = fs::read(&declaration).unwrap();
        for contents in [
            "HostName manual.example\n".to_owned(),
            format!("{CONNECTION_PREFIX}{}\n", other.encode().unwrap()),
        ] {
            fs::write(&endpoint, &contents).unwrap();
            assert!(fixture.remove(&selected).is_err());
            assert_eq!(fs::read_to_string(&endpoint).unwrap(), contents);
            assert_eq!(
                fs::read_to_string(&path).unwrap(),
                registration_text(&selected)
            );
            assert_eq!(fs::read(&declaration).unwrap(), before);
        }
    }

    #[cfg(unix)]
    #[test]
    fn cleanup_rejects_linked_registration_and_directories() {
        let fixture = Fixture::new();
        let selected = fixture.selector(EnvironmentInstanceId::default());
        let path = fixture.declare(&selected);
        let outside = fixture.0.join("keep.conf");
        fs::rename(&path, &outside).unwrap();
        std::os::unix::fs::symlink(&outside, &path).unwrap();
        assert!(fixture.remove(&selected).is_err());
        assert_eq!(
            fs::read_to_string(&outside).unwrap(),
            registration_text(&selected)
        );
        fs::remove_file(&path).unwrap();
        fs::remove_file(path.with_extension("endpoint")).unwrap();
        fs::remove_dir(fixture.0.join("ssh")).unwrap();
        std::os::unix::fs::symlink(&fixture.0, fixture.0.join("ssh")).unwrap();
        assert!(fixture.remove(&selected).is_err());
    }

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

    // TC-ACC-HOST-CONTROL-001: exercise OpenSSH's parser and the native shell,
    // including literal paths and failure before endpoint configuration loads.
    #[test]
    fn preparation_selects_only_its_alias_and_gates_the_endpoint() {
        let fixture = Fixture::new();
        let selector = fixture.selector(EnvironmentInstanceId::default());
        let alias = selector_alias(&selector);
        let marker = fixture.0.join("arguments");
        let helper = fixture.0.join(if cfg!(windows) {
            "native %PATH% $() & ; (Ã¥) ' helper.ps1"
        } else {
            "native %PATH% $() & ; (Ã¥) '\"\\ helper"
        });
        let script = if cfg!(windows) {
            format!(
                "[System.IO.File]::WriteAllLines('{}', $args)\nexit 0\n",
                marker.to_str().unwrap().replace('\'', "''"),
            )
        } else {
            format!(
                "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\n",
                marker.to_str().unwrap().replace('\'', "'\"'\"'"),
            )
        };
        fs::write(&helper, script).unwrap();
        set_private_permissions(&helper, 0o700).unwrap();
        let config = fixture.0.join("connection.conf");
        fs::write(
            &config,
            format!(
                "Host {alias}\nMatch originalhost {alias} exec {}\n  HostName 127.0.0.1\n  ProxyCommand none\nMatch originalhost {alias}\n  HostName spacesuit-unavailable.invalid\n{}",
                preparation_command(&helper, &selector).unwrap(),
                failed_preparation_cleanup(&preparation_command(&helper, &selector).unwrap()),
            ),
        )
        .unwrap();
        let settings = |host: &str| {
            let output = std::process::Command::new(find_ssh_program("ssh").unwrap())
                .arg("-F")
                .arg(&config)
                .args(["-G", "-T", host])
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "OpenSSH settings failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            String::from_utf8(output.stdout).unwrap()
        };
        assert!(
            settings(&alias)
                .lines()
                .any(|line| line == "hostname 127.0.0.1")
        );
        assert_eq!(
            fs::read_to_string(&marker)
                .unwrap()
                .lines()
                .collect::<Vec<_>>(),
            ["__ssh-prepare", "--selector", &selector.encode().unwrap()]
        );
        fs::remove_file(&marker).unwrap();
        assert!(
            settings("unrelated.invalid")
                .lines()
                .any(|line| line == "hostname unrelated.invalid")
        );
        assert!(!marker.exists());
        fs::write(
            &helper,
            if cfg!(windows) {
                "exit 1\n"
            } else {
                "#!/bin/sh\nexit 1\n"
            },
        )
        .unwrap();
        assert!(
            settings(&alias)
                .lines()
                .any(|line| line == "hostname spacesuit-unavailable.invalid")
        );
        fs::remove_file(&helper).unwrap();
        assert!(
            settings(&alias)
                .lines()
                .any(|line| line == "hostname spacesuit-unavailable.invalid")
        );
        if cfg!(windows) {
            fs::write(
                &helper,
                format!(
                    "Remove-Item -LiteralPath '{}'\nexit 1\n",
                    config.to_str().unwrap().replace('\'', "''"),
                ),
            )
            .unwrap();
            let output = std::process::Command::new(find_ssh_program("ssh").unwrap())
                .arg("-F")
                .arg(&config)
                .args(["-T", &alias])
                .output()
                .unwrap();
            assert!(!output.status.success());
            assert!(
                !config.exists(),
                "failed connection finishes deletion cleanup"
            );
        }
    }

    // TC-ACC-HOST-CONTROL-001: use one explicitly supplied disposable project,
    // local image, initialized runtime and CLI binary. Desktop setup uses a temporary home.
    #[test]
    #[ignore = "requires SPACESUIT_DESKTOP_CLEANUP_PROJECT and SPACESUIT_DESKTOP_CLEANUP_EXE"]
    fn removal_retires_registrations_after_stop_component_and_external_deletion() {
        use spacesuit_core::configuration::ConfigurationDocument;
        use spacesuit_runtime::{ControllerAdminRequest, ControllerAdminResponse};

        let root = PathBuf::from(env::var("SPACESUIT_DESKTOP_CLEANUP_PROJECT").unwrap());
        let executable = PathBuf::from(env::var("SPACESUIT_DESKTOP_CLEANUP_EXE").unwrap());
        let configuration =
            ConfigurationDocument::from_path(root.join(".devcontainer/spacesuit.yaml")).unwrap();
        assert!(!configuration.radio_enabled());
        assert!(!configuration.network_control_enabled());
        let project = Id::new(configuration.project_id()).unwrap();
        let session = EnvironmentInstanceId::default();
        let environment =
            Id::new(derive_environment_id(project.as_str(), &session).unwrap()).unwrap();
        let selector =
            ConnectionSelector::new(&root, project.clone(), environment.clone(), session.clone())
                .unwrap();
        let registered = || {
            let system = crate::commands::radio::radio_system().unwrap();
            let ControllerAdminResponse::Inventory {
                environments,
                unfinished_environment,
                ..
            } = system
                .controller_admin(&ControllerAdminRequest::Inventory)
                .unwrap()
            else {
                panic!("Controller inventory is unavailable");
            };
            environments
                .iter()
                .any(|entry| entry.environment.environment_id == environment)
                || unfinished_environment
                    .as_ref()
                    .is_some_and(|entry| entry.launch.environment_id.as_ref() == Some(&environment))
        };
        let ssh_path = dirs::home_dir()
            .unwrap()
            .join(".ssh/spacesuit")
            .join(format!("{project}.conf"));
        let fixture = Fixture::new();
        let config_path = fixture.0.join("codex-app/config.json");
        let cli = |arguments: &[&str]| {
            let output = std::process::Command::new(&executable)
                .args(arguments)
                .env("CODEX_HOME", &fixture.0)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "native operation {arguments:?} failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        };

        for mode in ["full", "component", "external"] {
            assert!(!registered());
            assert!(
                !ssh_path.exists(),
                "the fixture must not replace an existing SSH alias"
            );
            cli(&[
                "launch",
                "--project",
                root.to_str().unwrap(),
                "--format",
                "json",
            ]);
            let launched = runtime::runtime_environment_connection(&project, &environment).unwrap();
            let container = launched.resources.container_name.clone();
            let volumes: Vec<_> = [
                &launched.resources.volume_name,
                &launched.resources.codex_session_volume_name,
            ]
            .into_iter()
            .flatten()
            .cloned()
            .collect();
            let alias_before = fs::read_to_string(&ssh_path).unwrap();
            let config_before = fs::read(&config_path).unwrap();

            cli(&[
                "remove",
                "--project",
                project.as_str(),
                "--dry-run",
                "--format",
                "json",
            ]);
            assert_eq!(fs::read_to_string(&ssh_path).unwrap(), alias_before);
            assert_eq!(fs::read(&config_path).unwrap(), config_before);
            if mode == "external" {
                let output = std::process::Command::new("docker")
                    .args(["container", "rm", "--force", &container])
                    .output()
                    .unwrap();
                assert!(
                    output.status.success(),
                    "owned fixture container deletion failed"
                );
                // Switching Docker context is not proof of deletion.
                let output = std::process::Command::new(&executable)
                    .args(["__ssh-prepare", "--selector", &selector.encode().unwrap()])
                    .env("CODEX_HOME", &fixture.0)
                    .env("DOCKER_CONTEXT", "spacesuit-unselected-test-context")
                    .output()
                    .unwrap();
                assert!(!output.status.success());
                assert!(ssh_path.is_file());
                assert_eq!(fs::read(&config_path).unwrap(), config_before);

                // A reconnect retires registrations without a remove command,
                // even when the host project checkout is no longer available.
                let deleted_checkout = ConnectionSelector::new(
                    &root.join("absent-checkout"),
                    project.clone(),
                    environment.clone(),
                    session.clone(),
                )
                .unwrap();
                let clients = read_client_registration(alias_before.as_bytes()).unwrap();
                fs::write(
                    &ssh_path,
                    format!(
                        "{CLIENT_STATE_PREFIX}{}\n{}Match originalhost {} exec {}\n  HostName 127.0.0.1\n  ProxyCommand none\nMatch originalhost {}\n  HostName spacesuit-unavailable.invalid\n{}",
                        serde_json::to_string(&clients).unwrap(),
                        registration_text(&selector),
                        selector_alias(&selector),
                        preparation_command(&executable, &deleted_checkout).unwrap(),
                        selector_alias(&selector),
                        failed_preparation_cleanup(&preparation_command(&executable, &deleted_checkout).unwrap()),
                    ),
                )
                .unwrap();
                let output = std::process::Command::new(find_ssh_program("ssh").unwrap())
                    .arg("-F")
                    .arg(&ssh_path)
                    .args([
                        "-T",
                        "-o",
                        "BatchMode=yes",
                        "-o",
                        "ConnectTimeout=10",
                        &selector_alias(&selector),
                    ])
                    .env("CODEX_HOME", fixture.0.join("another-client-home"))
                    .output()
                    .unwrap();
                assert!(!output.status.success());
                assert!(
                    !ssh_path.exists(),
                    "reconnect must retire the deleted environment's alias"
                );
                let config: serde_json::Value =
                    serde_json::from_slice(&fs::read(&config_path).unwrap()).unwrap();
                assert_eq!(config["remoteConnections"], serde_json::json!([]));
                assert!(registered());
                assert_eq!(
                    volumes.len(),
                    2,
                    "this acceptance fixture requires retained workspace and Codex volumes"
                );
                for volume in &volumes {
                    assert!(
                        std::process::Command::new("docker")
                            .args(["volume", "inspect", "--format", "{{.Name}}", volume])
                            .output()
                            .unwrap()
                            .status
                            .success()
                    );
                }
                // A later manual declaration using this alias is not ours.
                fs::write(&config_path, serde_json::to_vec(&serde_json::json!({
                    "version": 1,
                    "remoteConnections": [{"sshAlias": selector_alias(&selector), "projects": [{"remotePath": "/manual"}]}]
                })).unwrap()).unwrap();
            } else {
                cli(&["stop", "--project", project.as_str(), "--format", "json"]);
                assert_eq!(fs::read_to_string(&ssh_path).unwrap(), alias_before);
                assert_eq!(fs::read(&config_path).unwrap(), config_before);
                let output = std::process::Command::new(&executable)
                    .args(["__ssh-prepare", "--selector", &selector.encode().unwrap()])
                    .env("CODEX_HOME", &fixture.0)
                    .output()
                    .unwrap();
                assert!(!output.status.success());
                assert!(ssh_path.is_file(), "a stopped container retains its alias");
                assert_eq!(fs::read(&config_path).unwrap(), config_before);
                if mode == "component" {
                    cli(&[
                        "remove",
                        "--project",
                        project.as_str(),
                        "--component",
                        "compute",
                        "--component",
                        "workspace",
                        "--component",
                        "codex-session",
                        "--yes",
                        "--format",
                        "json",
                    ]);
                    assert!(ssh_path.is_file());
                    assert_eq!(fs::read(&config_path).unwrap(), config_before);
                }
            }
            cli(&[
                "remove",
                "--project",
                project.as_str(),
                "--yes",
                "--format",
                "json",
            ]);
            assert!(!ssh_path.exists());
            let config: serde_json::Value =
                serde_json::from_slice(&fs::read(&config_path).unwrap()).unwrap();
            if mode == "external" {
                assert_eq!(
                    config["remoteConnections"],
                    serde_json::json!([
                        {"sshAlias": selector_alias(&selector), "projects": [{"remotePath": "/manual"}]}
                    ])
                );
            } else {
                assert_eq!(config["remoteConnections"], serde_json::json!([]));
            }
            assert!(!registered());
        }
    }
}
