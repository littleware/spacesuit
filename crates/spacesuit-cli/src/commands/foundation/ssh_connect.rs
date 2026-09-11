//! Recover an owned SSH endpoint, then carry the native client's encrypted bytes.

use std::{
    io::{self, Read, Write},
    net::{Shutdown, SocketAddr, TcpStream},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use clap::Args;
use serde::{Deserialize, Serialize};
use spacesuit_core::{
    backend::{Provider, ProviderRequest, ProviderResponse, ProviderStatus},
    configuration::{Digest, ProjectConfigurationOverrides},
    environment::{EnvironmentInstanceId, derive_environment_id},
    host_control::{HostControlError, Id},
    operations::{EnvironmentSetGuard, LifecycleState, OperationsStore},
};
use spacesuit_provider_docker::{
    AppServerRequest, DockerDesktopSshEndpoint, DockerFoundationProvider, DockerFoundationRequest,
    DockerFoundationResponse,
};

use crate::commands::{CommandError, runtime};

use super::{activate_prepared_project_locked, controller, desktop_ssh, prepare_project};

const MAX_SELECTOR_BYTES: usize = 16 * 1024;
const LOCK_TIMEOUT: Duration = Duration::from_secs(45);

#[derive(Debug, Args)]
pub(crate) struct SshConnectCommand {
    #[arg(long)]
    selector: String,
}

impl SshConnectCommand {
    pub(crate) fn run(self) -> Result<(), CommandError> {
        let selector = ConnectionSelector::decode(&self.selector)?;
        let endpoint = recover_endpoint(&selector)?;
        let mut socket =
            TcpStream::connect_timeout(&socket_address(&endpoint)?, Duration::from_secs(10))
                .map_err(|_| invalid("the recovered SSH endpoint is unavailable"))?;
        let mut writer = socket
            .try_clone()
            .map_err(|_| invalid("the SSH connection could not be opened"))?;
        // Do not join a thread blocked on stdin after the peer has disconnected.
        // This private command exits with the SSH connection and owns no daemon.
        thread::spawn(move || {
            let _ = io::copy(&mut io::stdin().lock(), &mut writer);
            let _ = writer.shutdown(Shutdown::Write);
        });
        let result = copy_to_client(&mut socket, &mut io::stdout().lock());
        let _ = socket.shutdown(Shutdown::Both);
        result
            .map(|_| ())
            .map_err(|_| invalid("the SSH connection closed"))
    }
}

fn copy_to_client(reader: &mut impl Read, writer: &mut impl Write) -> io::Result<()> {
    let mut buffer = [0; 16 * 1024];
    loop {
        let count = match reader.read(&mut buffer) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            result => result?,
        };
        if count == 0 {
            return Ok(());
        }
        writer.write_all(&buffer[..count])?;
        // Stdout is line buffered; SSH packets need not contain a newline.
        writer.flush()?;
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct ConnectionSelector {
    version: u8,
    project_root: PathBuf,
    pub(super) project_id: Id,
    pub(super) environment_id: Id,
    pub(super) session: EnvironmentInstanceId,
}

impl ConnectionSelector {
    pub(super) fn new(
        project_root: &Path,
        project_id: Id,
        environment_id: Id,
        session: EnvironmentInstanceId,
    ) -> Result<Self, CommandError> {
        let selector = Self {
            version: 1,
            project_root: project_root.to_path_buf(),
            project_id,
            environment_id,
            session,
        };
        selector.validate()?;
        Ok(selector)
    }

    fn validate(&self) -> Result<(), CommandError> {
        if self.version != 1
            || !self.project_root.is_absolute()
            || self.environment_id.as_str()
                != derive_environment_id(self.project_id.as_str(), &self.session)?
        {
            return Err(invalid("the SSH connection selector is invalid"));
        }
        Ok(())
    }

    pub(super) fn encode(&self) -> Result<String, CommandError> {
        self.validate()?;
        let bytes = serde_json::to_vec(self)
            .map_err(|_| invalid("the SSH connection selector could not be encoded"))?;
        let encoded = URL_SAFE_NO_PAD.encode(bytes);
        if encoded.len() > MAX_SELECTOR_BYTES {
            return Err(invalid("the SSH connection selector is oversized"));
        }
        Ok(encoded)
    }

    pub(super) fn decode(encoded: &str) -> Result<Self, CommandError> {
        if encoded.is_empty() || encoded.len() > MAX_SELECTOR_BYTES {
            return Err(invalid(
                "the SSH connection selector is missing or oversized",
            ));
        }
        let bytes = URL_SAFE_NO_PAD
            .decode(encoded)
            .map_err(|_| invalid("the SSH connection selector encoding is invalid"))?;
        let selector: Self = serde_json::from_slice(&bytes)
            .map_err(|_| invalid("the SSH connection selector schema is invalid"))?;
        selector.validate()?;
        Ok(selector)
    }
}

fn recover_endpoint(
    selector: &ConnectionSelector,
) -> Result<DockerDesktopSshEndpoint, CommandError> {
    let store = OperationsStore::for_current_user()?;
    let environment_set = lock_environment_set(&store)?;
    let prepared = prepare_project(
        &selector.project_root,
        &ProjectConfigurationOverrides::default(),
    )?;
    if prepared.configuration.project_id() != selector.project_id.as_str() {
        return Err(invalid(
            "the SSH alias no longer identifies the selected project",
        ));
    }
    let state = store
        .read_environment(&selector.project_id, &selector.environment_id)?
        .ok_or_else(|| invalid("the SSH environment is absent; run spacesuit launch explicitly"))?;
    if state.lifecycle != LifecycleState::Ready {
        return Err(invalid(
            "the SSH environment is not ready; run spacesuit launch explicitly",
        ));
    }
    let record = runtime::load_docker_operation_record(&store, &state)?;
    if record.environment_instance_id() != &selector.session
        || record.target() != &runtime::selected_docker_target()?
    {
        return Err(invalid("the SSH environment selection has changed"));
    }
    let mut provider = DockerFoundationProvider::new(record.target().clone());
    let inspected = runtime::workspace_response(inspect(
        &mut provider,
        DockerFoundationRequest::Inspect(record.resources().clone()),
    )?)?;
    if !inspected.running || inspected.compute_instance_id != record.resources().compute_instance_id
    {
        return Err(invalid(
            "the retained SSH container is stopped or replaced; run spacesuit launch explicitly",
        ));
    }
    if prepared.configuration.network_control_enabled() {
        return controller::existing(&prepared, &selector.session)
            .map(|controller| controller.desktop_ssh().endpoint().clone());
    }

    // Ordinary SSH commands only verify and reuse the current session. A failed
    // transport or missing app-server enters the existing retained launch path.
    if prepared.configuration.configuration_digest() == record.configuration_digest()
        && let (Some(runtime), Some(generation)) = (
            record.codex_runtime(),
            record.app_server_process_generation(),
        )
    {
        let request = AppServerRequest::new(
            inspected,
            Id::new(format!("app-server-{}", selector.environment_id))?,
            generation,
            runtime.runtime_digest.clone(),
        )?;
        if let DockerFoundationResponse::AppServer(process) = inspect(
            &mut provider,
            DockerFoundationRequest::InspectAppServer(request),
        )?
        .payload
            && process.running
            && runtime::reopen_ready_environment(store, state)?
                .projection_sources_are_current(&prepared.configuration, &prepared.canonical_root)?
            && let Some(endpoint) = desktop_ssh::saved_endpoint(selector)?
            && desktop_ssh::verify_connection(&desktop_ssh::selector_alias(selector), &endpoint)
                .is_ok()
        {
            return Ok(endpoint);
        }
    }
    let launched =
        activate_prepared_project_locked(&environment_set, prepared, &selector.session, false)?;
    if launched.active.resources.compute_instance_id != record.resources().compute_instance_id {
        return Err(invalid(
            "SSH recovery did not retain the selected container",
        ));
    }
    Ok(launched.desktop_ssh.endpoint().clone())
}

fn inspect(
    provider: &mut DockerFoundationProvider,
    payload: DockerFoundationRequest,
) -> Result<ProviderResponse<DockerFoundationResponse>, CommandError> {
    let intent_digest = match &payload {
        DockerFoundationRequest::Inspect(resources) => {
            Digest::of_json(&serde_json::json!(resources))?
        }
        DockerFoundationRequest::InspectAppServer(request) => {
            Digest::of_json(&serde_json::json!({
                "resources": request.resources,
                "instance": request.instance_id,
                "generation": request.process_generation,
                "runtime": request.runtime_digest,
            }))?
        }
        _ => return Err(HostControlError::provider_contract_mismatch().into()),
    };
    let suffix = &intent_digest.as_str()[7..31];
    let response = provider
        .invoke(ProviderRequest {
            operation_id: Id::new(format!("inspect-ssh-{suffix}"))?,
            idempotency_key: Id::new(format!("inspect-ssh-{suffix}-key"))?,
            intent_digest,
            payload,
        })
        .map_err(runtime::provider_failure)?;
    if response.status != ProviderStatus::Succeeded {
        return Err(HostControlError::provider_contract_mismatch().into());
    }
    Ok(response)
}

fn lock_environment_set(store: &OperationsStore) -> Result<EnvironmentSetGuard, CommandError> {
    let deadline = Instant::now() + LOCK_TIMEOUT;
    loop {
        match store.lock_environment_set() {
            Ok(guard) => return Ok(guard),
            Err(error)
                if error.message == "environment state is being changed by another operation"
                    && Instant::now() < deadline =>
            {
                thread::sleep(Duration::from_millis(50));
            }
            Err(error) => return Err(error.into()),
        }
    }
}

pub(super) fn socket_address(
    endpoint: &DockerDesktopSshEndpoint,
) -> Result<SocketAddr, CommandError> {
    let address = endpoint
        .host_address
        .parse()
        .map(|host| SocketAddr::new(host, endpoint.host_port))
        .map_err(|_| invalid("the SSH endpoint address is invalid"))?;
    if !address.ip().is_loopback() || address.port() == 0 {
        return Err(invalid("the SSH endpoint must use a nonzero loopback port"));
    }
    Ok(address)
}

fn invalid(message: &str) -> CommandError {
    HostControlError::invalid(message).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selectors_preserve_special_paths_and_named_sessions_without_shell_syntax() {
        let root = std::env::temp_dir().join("Project with spaces & % () ' Unicode-å");
        let session = EnvironmentInstanceId::new("review").unwrap();
        let selector = ConnectionSelector::new(
            &root,
            Id::new("example").unwrap(),
            Id::new(derive_environment_id("example", &session).unwrap()).unwrap(),
            session,
        )
        .unwrap();
        let encoded = selector.encode().unwrap();
        assert!(
            encoded
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        );
        assert_eq!(ConnectionSelector::decode(&encoded).unwrap(), selector);
        for bad in [
            String::new(),
            "$(touch example)".to_owned(),
            "A".repeat(MAX_SELECTOR_BYTES + 1),
        ] {
            assert!(ConnectionSelector::decode(&bad).is_err());
        }
        for (field, value) in [
            ("version", serde_json::json!(2)),
            ("projectRoot", serde_json::json!("relative/path")),
            ("environmentId", serde_json::json!("another-environment")),
            ("unknown", serde_json::json!(true)),
        ] {
            let mut value_with_invalid_field = serde_json::to_value(&selector).unwrap();
            value_with_invalid_field[field] = value;
            assert!(
                ConnectionSelector::decode(
                    &URL_SAFE_NO_PAD.encode(serde_json::to_vec(&value_with_invalid_field).unwrap())
                )
                .is_err()
            );
        }
    }

    #[test]
    fn only_loopback_endpoints_can_receive_ssh_bytes() {
        for (host, port, accepted) in [
            ("127.0.0.1", 2222, true),
            ("::1", 2222, true),
            ("127.0.0.1", 0, false),
            ("192.0.2.1", 2222, false),
            ("example.test", 2222, false),
        ] {
            let endpoint = DockerDesktopSshEndpoint {
                host_address: host.to_owned(),
                host_port: port,
                runtime_user: Id::new("developer").unwrap(),
            };
            assert_eq!(socket_address(&endpoint).is_ok(), accepted);
        }
    }
}
