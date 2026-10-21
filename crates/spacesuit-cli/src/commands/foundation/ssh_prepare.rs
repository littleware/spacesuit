//! Prepare an owned endpoint and exit before OpenSSH connects directly.

use spacesuit_provider_docker::DockerProviderResponse as ProviderResponse;
use std::{
    net::SocketAddr,
    path::{Path, PathBuf},
};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use clap::Args;
use serde::{Deserialize, Serialize};
use spacesuit_core::{
    backend::{Provider, ProviderStatus},
    configuration::{Digest, ProjectConfigurationOverrides},
    environment::{EnvironmentInstanceId, derive_environment_id},
    host_control::{HostControlError, Id},
    operations::{LifecycleState, OperationsStore},
};
use spacesuit_provider_docker::{
    DockerFoundationProvider, DockerFoundationRequest, DockerFoundationResponse, RuntimeSshEndpoint,
};

use crate::commands::{CommandError, runtime};

use super::{controller, desktop_ssh, prepare_project};

const MAX_SELECTOR_BYTES: usize = 16 * 1024;

#[derive(Debug, Args)]
pub(crate) struct SshPrepareCommand {
    #[arg(long)]
    selector: String,
}

impl SshPrepareCommand {
    pub(crate) fn run(self) -> Result<(), CommandError> {
        let selector = ConnectionSelector::decode(&self.selector)?;
        desktop_ssh::reconcile();
        recover_endpoint(&selector)?;
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct ConnectionSelector {
    version: u8,
    project_root: Option<PathBuf>,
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
            project_root: Some(project_root.to_path_buf()),
            project_id,
            environment_id,
            session,
        };
        selector.validate()?;
        Ok(selector)
    }

    pub(super) fn registered(
        project_id: Id,
        environment_id: Id,
        session: EnvironmentInstanceId,
    ) -> Result<Self, CommandError> {
        let selector = Self {
            version: 1,
            project_root: None,
            project_id,
            environment_id,
            session,
        };
        selector.validate()?;
        Ok(selector)
    }

    fn validate(&self) -> Result<(), CommandError> {
        if self.version != 1
            || self
                .project_root
                .as_ref()
                .is_some_and(|root| !root.is_absolute())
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

fn recover_endpoint(selector: &ConnectionSelector) -> Result<RuntimeSshEndpoint, CommandError> {
    if let Some(runtime) = runtime::kubernetes::for_project(&selector.project_id)? {
        use spacesuit_core::backend::RuntimeResources;
        let saved =
            desktop_ssh::saved_kubernetes_resources(&selector.project_id, &selector.session)?
                .ok_or_else(|| invalid("the SSH connection has no exact Kubernetes boot"))?;
        if let Some(endpoint) = desktop_ssh::saved_endpoint(selector)? {
            // The actual proxy revalidates the boot and supervisor, and SSH
            // authenticates the saved host key. Healthy attachment needs no owner.
            return Ok(endpoint);
        }
        let system = spacesuit_runtime::KubernetesControllerAdministration::for_runtime(&runtime)?;
        let current = runtime::kubernetes::connection(
            &system,
            &selector.project_id,
            &selector.environment_id,
        )?;
        spacesuit_core::host_control::require_exact_ownership(
            saved.primary_ownership(),
            current.resources.primary_ownership(),
        )?;
        if saved.compute_instance_id() != current.resources.compute_instance_id()
            || saved.target_fingerprint() != current.resources.target_fingerprint()
        {
            return Err(invalid(
                "the pending SSH environment changed; run spacesuit launch",
            ));
        }
        let identity = desktop_ssh::prepare_identity(
            selector.project_id.as_str(),
            &selector.session,
            &selector.environment_id,
        )?;
        return Ok(
            desktop_ssh::complete_preparation(&identity, selector, current.ssh, true)?
                .endpoint()
                .clone(),
        );
    }
    let prepared = selector
        .project_root
        .as_ref()
        .map(|root| prepare_project(root, &ProjectConfigurationOverrides::default()))
        .transpose()?;
    if prepared
        .as_ref()
        .is_some_and(|prepared| prepared.configuration.project_id() != selector.project_id.as_str())
    {
        return Err(invalid(
            "the SSH alias no longer identifies the selected project",
        ));
    }
    if prepared
        .as_ref()
        .is_none_or(|prepared| !prepared.configuration.network_control_enabled())
    {
        if let Some(endpoint) = desktop_ssh::saved_endpoint(selector)?
            && desktop_ssh::verify_connection(
                &desktop_ssh::selector_alias(selector),
                &endpoint,
                &desktop_ssh::endpoint_configuration(selector)?,
            )
            .is_ok()
        {
            return Ok(endpoint);
        }
        let current = runtime::runtime_environment_connection(
            &selector.project_id,
            &selector.environment_id,
        )?;
        if !current.resources.running
            || current.resources.environment_instance_id != selector.session
        {
            return Err(invalid(
                "the selected SSH environment is not running; run spacesuit launch",
            ));
        }
        let identity = {
            let store = OperationsStore::for_current_user()?;
            // Match-exec must not wait while OpenSSH holds the configuration open.
            let _environment_set = store.lock_environment_set()?;
            desktop_ssh::prepare_identity(
                selector.project_id.as_str(),
                &selector.session,
                &selector.environment_id,
            )?
        };
        let registration =
            desktop_ssh::complete_preparation(&identity, selector, current.ssh, false)?;
        identity.record_container(
            &runtime::runtime_for_project(&selector.project_id)?.target,
            &current.resources,
        )?;
        return Ok(registration.endpoint().clone());
    }
    let store = OperationsStore::for_current_user()?;
    // OpenSSH holds its configuration open during preparation. A remover may
    // own the environment lock while waiting to delete that same file.
    let environment_set = store.lock_environment_set()?;
    desktop_ssh::reconcile_locked(&environment_set);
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
        record.plan(),
        DockerFoundationRequest::Inspect(record.resources().clone()),
    )?)?;
    if !inspected.running || inspected.compute_instance_id != record.resources().compute_instance_id
    {
        return Err(invalid(
            "the retained SSH container is stopped or replaced; run spacesuit launch explicitly",
        ));
    }
    let controller = controller::existing(
        prepared.as_ref().expect("native strong checkout selected"),
        &selector.session,
    )?;
    let endpoint = controller.desktop_ssh().endpoint().clone();
    socket_address(&endpoint)?;
    Ok(endpoint)
}

fn inspect(
    provider: &mut DockerFoundationProvider,
    plan: &spacesuit_core::configuration::ResolvedPlan,
    payload: DockerFoundationRequest,
) -> Result<ProviderResponse<DockerFoundationResponse>, CommandError> {
    let intent_digest = match &payload {
        DockerFoundationRequest::Inspect(resources) => {
            Digest::of_json(&serde_json::json!(resources))?
        }
        _ => return Err(HostControlError::provider_contract_mismatch().into()),
    };
    let suffix = &intent_digest.as_str()[7..31];
    let request = payload.bind(
        provider.target(),
        plan,
        Id::new(format!("inspect-ssh-{suffix}"))?,
        Id::new(format!("inspect-ssh-{suffix}-key"))?,
    )?;
    let response = provider
        .invoke(request)
        .map_err(runtime::provider_failure)?;
    if response.envelope.status != ProviderStatus::Succeeded {
        return Err(HostControlError::provider_contract_mismatch().into());
    }
    Ok(response)
}

pub(super) fn socket_address(endpoint: &RuntimeSshEndpoint) -> Result<SocketAddr, CommandError> {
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
    fn direct_endpoints_require_a_nonzero_loopback_port() {
        for (host, port, accepted) in [
            ("127.0.0.1", 2222, true),
            ("::1", 2222, true),
            ("127.0.0.1", 0, false),
            ("192.0.2.1", 2222, false),
            ("example.test", 2222, false),
        ] {
            let endpoint = RuntimeSshEndpoint {
                host_address: host.to_owned(),
                host_port: port,
                runtime_user: Id::new("developer").unwrap(),
            };
            assert_eq!(socket_address(&endpoint).is_ok(), accepted);
        }
    }
}
