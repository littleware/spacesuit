use std::{
    collections::BTreeSet,
    io::{self, IsTerminal as _, Write as _},
    path::PathBuf,
};

use clap::{Args, Subcommand};
use serde::Deserialize;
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
    ensure_project(&resources.environment_id, label, |method, params| {
        app_server_requests(provider, resources, process, &[(method, params)])?
            .pop()
            .ok_or_else(|| HostControlError::provider_contract_mismatch().into())
    })
}

#[derive(Deserialize)]
struct RemoteProject {
    id: Id,
    roots: Vec<RemoteProjectRoot>,
}

impl RemoteProject {
    fn validate(&self) -> Result<(), CommandError> {
        Id::new(self.id.as_str()).map_err(|_| invalid_project_response())?;
        if self
            .roots
            .iter()
            .any(|root| !root.path.starts_with('/') || root.path.chars().any(char::is_control))
        {
            return Err(invalid_project_response());
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct RemoteProjectRoot {
    path: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoteProjectPage {
    data: Vec<RemoteProject>,
    next_cursor: Option<String>,
}

#[derive(Deserialize)]
struct CreatedProject {
    project: RemoteProject,
}

fn ensure_project(
    environment: &Id,
    label: &str,
    mut request: impl FnMut(&str, serde_json::Value) -> Result<serde_json::Value, CommandError>,
) -> Result<(), CommandError> {
    let mut cursor = None;
    let mut cursors = BTreeSet::new();
    let mut ids = BTreeSet::new();
    let mut found = false;
    let mut complete = false;
    for _ in 0..10 {
        let page: RemoteProjectPage = serde_json::from_value(request(
            "project/list",
            json!({"limit":100,"cursor":cursor}),
        )?)
        .map_err(|_| invalid_project_response())?;
        if page.data.len() > 100 {
            return Err(invalid_project_response());
        }
        for project in page.data {
            project.validate()?;
            if !ids.insert(project.id) {
                return Err(invalid_project_response());
            }
            if project.roots.iter().any(|root| root.path == "/workspace") {
                if found || project.roots.len() != 1 {
                    return Err(HostControlError::invalid(
                        "Codex has ambiguous projects for /workspace; select one project before launching",
                    )
                    .into());
                }
                found = true;
            }
        }
        let Some(next) = page.next_cursor else {
            complete = true;
            break;
        };
        if next.is_empty() || next.len() > 4096 || !cursors.insert(next.clone()) {
            return Err(invalid_project_response());
        }
        cursor = Some(next);
    }
    if !complete {
        return Err(HostControlError::invalid(
            "Codex project discovery exceeded its bounded catalog; workspace registration is incomplete",
        )
        .into());
    }
    if !found {
        let created: CreatedProject = serde_json::from_value(request(
            "project/create",
            json!({
                "idempotencyKey":format!("spacesuit-project:{environment}"),
                "name":label,
                "roots":[{"path":"/workspace"}]
            }),
        )?)
        .map_err(|_| invalid_project_response())?;
        created.project.validate()?;
        if created.project.roots.len() != 1 || created.project.roots[0].path != "/workspace" {
            return Err(invalid_project_response());
        }
    }
    Ok(())
}

fn invalid_project_response() -> CommandError {
    HostControlError::invalid("Codex returned an invalid workspace project response").into()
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

    // TC-CON-CODEX-001 / TC-ACC-HOST-CONTROL-001: bounded native registration.
    #[test]
    fn workspace_registration_reuses_a_project_after_complete_paginated_discovery() {
        let mut pages = 0;
        ensure_project(&Id::new("environment").unwrap(), "new label", |method, params| {
            assert_eq!(method, "project/list");
            pages += 1;
            if pages == 1 {
                assert_eq!(params, json!({"limit":100,"cursor":null}));
                Ok(json!({"data":[{"id":"other-project","roots":[{"path":"/other"}]}],"nextCursor":"page-2"}))
            } else {
                assert_eq!(params, json!({"limit":100,"cursor":"page-2"}));
                Ok(json!({"data":[{"id":"workspace-project","name":"existing label","roots":[{"path":"/workspace"}]}],"nextCursor":null}))
            }
        })
        .unwrap();
        assert_eq!(pages, 2);
    }

    #[test]
    fn workspace_registration_creates_once_and_preserves_the_existing_name() {
        let mut project = None;
        let mut creations = 0;
        for label in ["Project (review)", "changed label"] {
            ensure_project(&Id::new("environment-review").unwrap(), label, |method, params| {
                match method {
                    "project/list" => Ok(json!({"data":project.iter().collect::<Vec<_>>(),"nextCursor":null})),
                    "project/create" => {
                        creations += 1;
                        assert_eq!(params, json!({"idempotencyKey":"spacesuit-project:environment-review","name":"Project (review)","roots":[{"path":"/workspace"}]}));
                        let created = json!({"id":"workspace-project","name":params["name"],"roots":params["roots"]});
                        project = Some(created.clone());
                        Ok(json!({"project":created}))
                    }
                    _ => panic!("unexpected project bootstrap method"),
                }
            })
            .unwrap();
        }
        assert_eq!(creations, 1);
        assert_eq!(project.unwrap()["name"], "Project (review)");
    }

    #[test]
    fn malformed_or_ambiguous_project_discovery_never_creates_a_project() {
        let workspace = json!({"id":"workspace-project","roots":[{"path":"/workspace"}]});
        for page in [
            json!({"data":{}}),
            json!({"data":[{"roots":[]}]}),
            json!({"data":[{"id":"","roots":[]}]}),
            json!({"data":[workspace.clone(), workspace.clone()]}),
            json!({"data":[workspace.clone(),{"id":"another-project","roots":[{"path":"/workspace"}]}]}),
            json!({"data":[{"id":"workspace-project","roots":[{"path":"/workspace"},{"path":"/other"}]}]}),
            json!({"data":[],"nextCursor":42}),
            json!({"data":[],"nextCursor":""}),
            json!({"data":[],"nextCursor":"x".repeat(4097)}),
            json!({"data":vec![workspace;101]}),
        ] {
            assert!(
                ensure_project(&Id::new("environment").unwrap(), "project", |method, _| {
                    assert_eq!(method, "project/list");
                    Ok(page.clone())
                })
                .is_err()
            );
        }
    }

    #[test]
    fn incomplete_or_cyclic_project_catalogs_fail_without_creation() {
        for cyclic in [false, true] {
            let mut requests = 0;
            let outcome =
                ensure_project(&Id::new("environment").unwrap(), "project", |method, _| {
                    assert_eq!(method, "project/list");
                    requests += 1;
                    let cursor = if cyclic {
                        "same".to_owned()
                    } else {
                        format!("page-{requests}")
                    };
                    Ok(json!({"data":[],"nextCursor":cursor}))
                });
            assert!(outcome.is_err());
            assert_eq!(requests, if cyclic { 2 } else { 10 });
        }
    }

    #[test]
    fn project_registration_cannot_succeed_after_request_or_creation_failure() {
        let environment = Id::new("environment").unwrap();
        let mut requests = 0;
        assert!(
            ensure_project(&environment, "project", |_, _| {
                requests += 1;
                Err(HostControlError::backend_failure(false).into())
            })
            .is_err()
        );
        assert_eq!(requests, 1);
        for result in [
            json!({}),
            json!({"project":{"id":"","roots":[{"path":"/workspace"}]}}),
            json!({"project":{"id":"project","roots":[]}}),
            json!({"project":{"id":"project","roots":[{"path":"/other"}]}}),
        ] {
            assert!(
                ensure_project(&environment, "project", |method, _| {
                    Ok(if method == "project/list" {
                        json!({"data":[],"nextCursor":null})
                    } else {
                        result.clone()
                    })
                })
                .is_err()
            );
        }
    }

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
