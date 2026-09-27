use std::{
    io::{self, IsTerminal as _, Write as _},
    path::PathBuf,
};

use clap::{Args, Subcommand};
use serde_json::json;
use spacesuit_core::{
    codex::{RemotePairing, RemoteStatus},
    configuration::{Digest, ProjectConfigurationOverrides},
    environment::derive_environment_id,
    host_control::{HostControlError, Id},
    operations::OperationsStore,
};
use spacesuit_provider_docker::{
    AppServerProcess, AppServerRequest, DockerFoundationProvider, DockerFoundationRequest,
    DockerFoundationResponse, DockerNetworkAccess, DockerResourceSet, app_server_requests,
    ensure_app_server_project,
};

use super::{
    CommandError,
    foundation::{SessionArguments, prepare_project, resolve_project_root},
    runtime,
};

#[derive(Debug, Args)]
pub struct RemoteCommand {
    #[command(subcommand)]
    action: RemoteAction,
}

#[derive(Debug, Subcommand)]
enum RemoteAction {
    /// Create a short-lived manual code for the phone's Add device screen.
    Pair(RemoteTarget),
    /// Read the running app-server's direct Remote connection status.
    Status(RemoteTarget),
    /// Disable direct Remote access without stopping the app-server.
    Disable(RemoteTarget),
}

#[derive(Debug, Args)]
struct RemoteTarget {
    /// Exact initialized project root; omission discovers the nearest ancestor.
    #[arg(long = "project", value_name = "PATH", value_parser = super::native_path::parse)]
    project_root: Option<PathBuf>,
    #[command(flatten)]
    session: SessionArguments,
}

impl RemoteCommand {
    pub fn run(self) -> Result<(), CommandError> {
        let target = match &self.action {
            RemoteAction::Pair(target)
            | RemoteAction::Status(target)
            | RemoteAction::Disable(target) => target,
        };
        let root = resolve_project_root(target.project_root.as_deref())?;
        let prepared = prepare_project(&root, &ProjectConfigurationOverrides::default())?;
        let project_id = Id::new(prepared.configuration.project_id())?;
        let environment_id = Id::new(derive_environment_id(
            project_id.as_str(),
            &target.session.selected(),
        )?)?;
        let store = OperationsStore::for_current_user()?;
        let state = store
            .read_environment(&project_id, &environment_id)?
            .ok_or_else(|| {
                HostControlError::invalid("launch the selected session before using Remote")
            })?;
        let record = runtime::load_docker_operation_record(&store, &state)?;
        let generation = record.app_server_process_generation().ok_or_else(|| {
            HostControlError::invalid("the selected session has no running app-server")
        })?;
        let identity = record.codex_runtime().ok_or_else(|| {
            HostControlError::invalid("the selected session has no Codex runtime")
        })?;
        let mut provider = if record.resources().network_access == DockerNetworkAccess::Isolated {
            super::foundation::existing_network_controller(&prepared, &target.session.selected())?
                .provider()?
        } else {
            DockerFoundationProvider::new(record.target().clone())
        };
        let mut journal = store.open_or_create_journal(&project_id, &environment_id)?;
        let inspection = AppServerRequest::new(
            record.resources().clone(),
            Id::new(format!("app-server-{environment_id}"))?,
            generation,
            identity.runtime_digest.clone(),
        )?;
        let response = runtime::invoke_foundation(
            &mut provider,
            &mut journal,
            "inspect-remote-app-server",
            Digest::of_text("inspect-remote-app-server"),
            DockerFoundationRequest::InspectAppServer(inspection),
        )?;
        let DockerFoundationResponse::AppServer(process) = response.payload else {
            return Err(HostControlError::provider_contract_mismatch().into());
        };
        let requests = match self.action {
            RemoteAction::Pair(_) => vec![
                ("remoteControl/enable", json!({})),
                ("remoteControl/pairing/start", json!({"manualCode":true})),
            ],
            RemoteAction::Status(_) => vec![("remoteControl/status/read", json!({}))],
            RemoteAction::Disable(_) => vec![("remoteControl/disable", json!({}))],
        };
        let mut results =
            app_server_requests(&mut provider, record.resources(), &process, &requests)?;
        let result = results
            .pop()
            .ok_or_else(HostControlError::provider_contract_mismatch)?;
        match self.action {
            RemoteAction::Pair(_) => display_pairing(&RemotePairing::from_response(&result)?),
            RemoteAction::Status(_) | RemoteAction::Disable(_) => {
                let status = RemoteStatus::from_response(&result)?;
                println!("Codex Remote: {}", status.state());
            }
        }
        Ok(())
    }
}

fn display_pairing(pairing: &RemotePairing) {
    println!("On your phone, open Codex Remote, add a device, and choose Enter code.");
    println!("Pairing code: {}", pairing.manual_code());
    if let Ok(expires) = jiff::Timestamp::from_second(pairing.expires_at()) {
        println!("Expires: {expires} (UTC)");
    }
    println!("After pairing, this container remains reachable while running.");
}

pub(crate) fn pairing_was_offered(resources: &DockerResourceSet) -> Result<bool, CommandError> {
    let store = OperationsStore::for_current_user()?;
    let state = store
        .read_environment(&resources.owner_id, &resources.environment_id)?
        .ok_or_else(HostControlError::provider_contract_mismatch)?;
    let record = runtime::load_docker_operation_record(&store, &state)?;
    Ok(record.remote_pairing_offered())
}

pub(crate) fn launch_pairing_eligible(
    explicit: bool,
    already_offered: bool,
    human_output: bool,
    stdin_terminal: bool,
    stdout_terminal: bool,
) -> bool {
    human_output && (explicit || (!already_offered && stdin_terminal && stdout_terminal))
}

/// Register the selected workspace through the existing Remote bootstrap
/// connection. The app-server owns the project; no local catalog is retained.
pub(crate) fn register_project(
    provider: &mut DockerFoundationProvider,
    resources: &DockerResourceSet,
    process: &AppServerProcess,
    label: &str,
) -> Result<(), CommandError> {
    ensure_app_server_project(&resources.environment_id, label, |method, params| {
        app_server_requests(provider, resources, process, &[(method, params)])?
            .pop()
            .ok_or_else(|| HostControlError::provider_contract_mismatch().into())
    })
}

/// Return whether an offer was shown or an existing pairing made one unnecessary.
pub(crate) fn pair_on_launch(
    provider: &mut DockerFoundationProvider,
    resources: &DockerResourceSet,
    process: &AppServerProcess,
    explicit: bool,
    connect: bool,
) -> Result<bool, CommandError> {
    if !explicit {
        let available = automatic_pairing_available(provider, resources, process);
        match available {
            Ok(Some(true)) => return Ok(true),
            Ok(Some(false)) => {}
            Ok(None) | Err(_) => return Ok(false),
        }
        print!("Pair a phone for Codex Remote now? [y/N] ");
        io::stdout()
            .flush()
            .map_err(|_| HostControlError::invalid("the pairing prompt could not be displayed"))?;
        let mut answer = String::new();
        io::stdin()
            .read_line(&mut answer)
            .map_err(|_| HostControlError::invalid("the pairing answer could not be read"))?;
        if !matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
            println!("You can pair later with spacesuit remote pair or /remote pair in Slack.");
            return Ok(true);
        }
    }
    let result = app_server_requests(
        provider,
        resources,
        process,
        &[
            ("remoteControl/enable", json!({})),
            ("remoteControl/pairing/start", json!({"manualCode":true})),
        ],
    )
    .map_err(CommandError::from)
    .and_then(|responses| {
        RemotePairing::from_response(
            responses
                .last()
                .ok_or_else(HostControlError::provider_contract_mismatch)?,
        )
        .map_err(CommandError::from)
    });
    match result {
        Ok(pairing) => {
            display_pairing(&pairing);
            if connect && interactive_terminal() == (true, true) {
                print!("Press Enter to continue to Codex CLI. ");
                io::stdout().flush().map_err(|_| {
                    HostControlError::invalid("the pairing prompt could not be displayed")
                })?;
                let mut answer = String::new();
                io::stdin().read_line(&mut answer).map_err(|_| {
                    HostControlError::invalid("the pairing answer could not be read")
                })?;
            }
        }
        Err(error) if explicit => return Err(error),
        Err(error) => eprintln!(
            "Remote pairing was not completed: {error}. You can retry with spacesuit remote pair."
        ),
    }
    Ok(true)
}

// None: cannot offer; Some(true): already paired; Some(false): offer now.
fn automatic_pairing_available(
    provider: &mut DockerFoundationProvider,
    resources: &DockerResourceSet,
    process: &AppServerProcess,
) -> Result<Option<bool>, CommandError> {
    let responses = app_server_requests(
        provider,
        resources,
        process,
        &[
            ("account/read", json!({"refreshToken":false})),
            ("remoteControl/status/read", json!({})),
        ],
    )?;
    if !can_pair_account(&responses[0]) {
        return Ok(None);
    }
    let status = RemoteStatus::from_response(&responses[1])?;
    let Some(environment_id) = status.environment_id() else {
        return Ok(Some(false));
    };
    let clients = app_server_requests(
        provider,
        resources,
        process,
        &[(
            "remoteControl/client/list",
            json!({"environmentId":environment_id,"limit":1}),
        )],
    )?;
    let data = clients[0]
        .get("data")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| HostControlError::invalid("Codex returned an invalid paired-device list"))?;
    Ok(Some(!data.is_empty()))
}

fn can_pair_account(response: &serde_json::Value) -> bool {
    response
        .pointer("/account/type")
        .and_then(serde_json::Value::as_str)
        == Some("chatgpt")
}

pub(crate) fn interactive_terminal() -> (bool, bool) {
    (io::stdin().is_terminal(), io::stdout().is_terminal())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn automatic_offer_is_first_interactive_human_launch_only() {
        assert!(launch_pairing_eligible(false, false, true, true, true));
        assert!(!launch_pairing_eligible(false, true, true, true, true));
        assert!(!launch_pairing_eligible(false, false, false, true, true));
        assert!(!launch_pairing_eligible(false, false, true, false, true));
        assert!(!launch_pairing_eligible(false, false, true, true, false));
        assert!(launch_pairing_eligible(true, true, true, false, false));
        assert!(!launch_pairing_eligible(true, false, false, false, false));
    }

    #[test]
    fn remote_commands_select_existing_project_and_session() {
        for action in ["pair", "status", "disable"] {
            assert!(
                super::super::Cli::try_parse_from([
                    "spacesuit",
                    "remote",
                    action,
                    "--project",
                    "D:/Project",
                    "--session",
                    "review"
                ])
                .is_ok()
            );
        }
    }

    #[test]
    fn remote_offer_requires_chatgpt_authentication() {
        assert!(can_pair_account(&json!({"account":{"type":"chatgpt"}})));
        assert!(!can_pair_account(&json!({"account":{"type":"apiKey"}})));
        assert!(!can_pair_account(&json!({"account":null})));
        assert!(!can_pair_account(&json!({})));
    }
}
