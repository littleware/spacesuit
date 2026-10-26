use std::{
    io::{self, IsTerminal as _, Write as _},
    path::PathBuf,
};

use clap::{Args, Subcommand};
use serde_json::json;
use spacesuit_core::{
    codex::{CodexError, CodexErrorCode, RemoteSetupUpdate, RemoteStatus},
    configuration::ProjectConfigurationOverrides,
    environment::derive_environment_id,
    host_control::{HostControlError, Id},
    operations::OperationsStore,
};
use spacesuit_provider_docker::{
    AppServerProcess, DockerFoundationProvider, DockerNetworkAccess, DockerResourceSet,
};
use spacesuit_runtime::{app_server_requests, pair_remote};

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
    /// Set up this environment's Remote connection, including required sign-in.
    Pair(RemotePairArguments),
    /// Read the running app-server's direct Remote connection status.
    Status(RemoteTarget),
    /// Disable direct Remote access without stopping the app-server.
    Disable(RemoteTarget),
}

#[derive(Debug, Args)]
struct RemotePairArguments {
    #[command(flatten)]
    target: RemoteTarget,
    /// Create a code for another device even when this environment is paired.
    #[arg(long)]
    new_device: bool,
}

#[derive(Debug, Args)]
struct RemoteTarget {
    /// Exact initialized project root; omission discovers the nearest ancestor.
    #[arg(long = "project", value_name = "PATH", value_parser = super::native_path::parse, conflicts_with = "registered_project")]
    project_root: Option<PathBuf>,
    /// Use the saved project and session without a local checkout.
    #[arg(long, value_name = "PROJECT_ID", value_parser = crate::commands::fresh::parse_id)]
    registered_project: Option<Id>,
    #[command(flatten)]
    session: SessionArguments,
}

impl RemoteCommand {
    pub fn run(self) -> Result<(), CommandError> {
        let target = match &self.action {
            RemoteAction::Pair(arguments) => &arguments.target,
            RemoteAction::Status(target) | RemoteAction::Disable(target) => target,
        };
        let prepared = if target.registered_project.is_none() {
            let root = resolve_project_root(target.project_root.as_deref())?;
            Some(prepare_project(
                &root,
                &ProjectConfigurationOverrides::default(),
            )?)
        } else {
            None
        };
        let project_id = match &target.registered_project {
            Some(project) => project.clone(),
            None => Id::new(
                prepared
                    .as_ref()
                    .expect("checkout selected")
                    .configuration
                    .project_id(),
            )?,
        };
        let instance = target.session.selected();
        let environment_id = Id::new(derive_environment_id(
            project_id.as_str(),
            &target.session.selected(),
        )?)?;
        if let Some(runtime) = runtime::kubernetes::for_project(&project_id)? {
            let system =
                spacesuit_runtime::KubernetesControllerAdministration::for_runtime(&runtime)?;
            let connection =
                runtime::kubernetes::connection(&system, &project_id, &environment_id)?;
            return self.run_on(
                runtime::kubernetes::provider(&system)?,
                connection,
                &project_id,
                &instance,
            );
        }
        let connection = runtime::runtime_environment_connection(&project_id, &environment_id)?;
        let provider = if let Some(prepared) = &prepared
            && connection.resources.network_access == DockerNetworkAccess::Isolated
        {
            super::foundation::existing_network_controller(prepared, &instance)?.provider()?
        } else {
            DockerFoundationProvider::new(runtime::runtime_for_project(&project_id)?.target)
        };
        self.run_on(provider, connection, &project_id, &instance)
    }

    fn run_on<P: spacesuit_core::backend::RuntimeProvider>(
        self,
        mut provider: P,
        connection: spacesuit_runtime::LaunchedEnvironment<P::ResourceSet>,
        project_id: &Id,
        instance: &spacesuit_core::environment::EnvironmentInstanceId,
    ) -> Result<(), CommandError> {
        if let RemoteAction::Pair(arguments) = &self.action {
            println!(
                "Codex Remote setup for project {}, session {}. Pairing covers this environment's tasks.",
                project_id, instance
            );
            pair_remote(
                &mut provider,
                &connection.resources,
                &connection.process,
                arguments.new_device,
                display_setup,
            )?;
            return Ok(());
        }
        let requests = match self.action {
            RemoteAction::Pair(_) => unreachable!(),
            RemoteAction::Status(_) => vec![("remoteControl/status/read", json!({}))],
            RemoteAction::Disable(_) => vec![("remoteControl/disable", json!({}))],
        };
        let mut results = app_server_requests(
            &mut provider,
            &connection.resources,
            &connection.process,
            &requests,
        )?;
        let result = results
            .pop()
            .ok_or_else(HostControlError::provider_contract_mismatch)?;
        let status = RemoteStatus::from_response(&result)?;
        println!("Codex Remote: {}", status.state());
        Ok(())
    }
}

fn display_setup(update: RemoteSetupUpdate) -> Result<(), CodexError> {
    let mut output = io::stdout().lock();
    let result = (|| -> io::Result<()> {
        match update {
            RemoteSetupUpdate::SignIn(login) => {
                writeln!(output, "Remote setup needs a ChatGPT sign-in with MFA.")?;
                writeln!(
                    output,
                    "Open: {}\nSign-in code: {}",
                    login.verification_url(),
                    login.user_code()
                )?;
                writeln!(
                    output,
                    "Complete sign-in and MFA on OpenAI's page. Signing in updates this environment's Codex credentials; configured live sharing also updates the selected host auth file."
                )?;
                writeln!(
                    output,
                    "Waiting up to 10 minutes. Pairing will continue automatically."
                )?;
            }
            RemoteSetupUpdate::Pairing(pairing) => {
                writeln!(
                    output,
                    "On your phone, open Codex Remote, add a device, and choose Enter code."
                )?;
                writeln!(output, "Pairing code: {}", pairing.manual_code())?;
                if let Ok(expires) = jiff::Timestamp::from_second(pairing.expires_at()) {
                    writeln!(output, "Expires: {expires} (UTC)")?;
                }
                writeln!(
                    output,
                    "After pairing, open this environment's project. Reused tasks share that connection while this environment is running."
                )?;
            }
            RemoteSetupUpdate::AlreadyPaired => {
                writeln!(
                    output,
                    "This environment already has a paired device. Open its project in Codex Remote."
                )?;
                writeln!(
                    output,
                    "To add another device, use spacesuit remote pair --new-device with the same project/session selection, or @Spacesuit /remote pair new in its Slack task thread."
                )?;
            }
        }
        output.flush()
    })();
    result.map_err(|_| {
        CodexError::new(
            CodexErrorCode::TransportLost,
            false,
            "The private Remote setup instructions could not be displayed",
        )
    })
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

/// The pairing decision retained for this launch invocation.
#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum LaunchPairing {
    Offer,
    Accepted,
    Explicit,
}

impl LaunchPairing {
    fn accepted(
        self,
        already_paired: impl FnOnce() -> Result<bool, CommandError>,
        offer: impl FnOnce() -> Result<bool, CommandError>,
    ) -> Result<bool, CommandError> {
        if self != Self::Offer {
            return Ok(true);
        }
        match already_paired() {
            Ok(true) => return Ok(false),
            Ok(false) => {}
            Err(_) => eprintln!(
                "Remote pairing could not be checked. Setup can check sign-in and pairing now."
            ),
        }
        offer()
    }
}

pub(crate) fn offer_pairing() -> Result<bool, CommandError> {
    print!("Set up Codex Remote pairing when ready? [y/N] ");
    io::stdout()
        .flush()
        .map_err(|_| HostControlError::invalid("the pairing prompt could not be displayed"))?;
    let mut answer = String::new();
    io::stdin()
        .read_line(&mut answer)
        .map_err(|_| HostControlError::invalid("the pairing answer could not be read"))?;
    let accepted = matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes");
    if !accepted {
        println!("You can pair later with spacesuit remote pair or /remote pair in Slack.");
    }
    Ok(accepted)
}

/// Return whether an offer was shown or an existing pairing made one unnecessary.
pub(crate) fn pair_on_launch<P: spacesuit_core::backend::RuntimeProvider>(
    provider: &mut P,
    resources: &P::ResourceSet,
    process: &AppServerProcess,
    pairing: LaunchPairing,
    connect: bool,
) -> Result<bool, CommandError> {
    if !pairing.accepted(
        || already_paired(provider, resources, process),
        offer_pairing,
    )? {
        return Ok(true);
    }
    let result =
        pair_remote(provider, resources, process, false, display_setup).map_err(CommandError::from);
    match result {
        Ok(()) => {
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
        Err(error) if pairing == LaunchPairing::Explicit => return Err(error),
        Err(error) => eprintln!(
            "Remote pairing was not completed: {error}. You can retry with spacesuit remote pair."
        ),
    }
    Ok(true)
}

fn already_paired<P: spacesuit_core::backend::RuntimeProvider>(
    provider: &mut P,
    resources: &P::ResourceSet,
    process: &AppServerProcess,
) -> Result<bool, CommandError> {
    let responses = app_server_requests(
        provider,
        resources,
        process,
        &[("remoteControl/status/read", json!({}))],
    )?;
    let status = RemoteStatus::from_response(&responses[0])?;
    let Some(environment_id) = status.environment_id() else {
        return Ok(false);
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
        .filter(|data| {
            data.len() <= 1
                && data.iter().all(|client| {
                    client
                        .get("clientId")
                        .and_then(serde_json::Value::as_str)
                        .is_some_and(|id| {
                            !id.is_empty() && id.len() <= 4096 && !id.chars().any(char::is_control)
                        })
                })
        })
        .ok_or_else(|| HostControlError::invalid("Codex returned an invalid paired-device list"))?;
    Ok(!data.is_empty())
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
    fn accepted_and_explicit_pairing_do_not_ask_again() {
        for pairing in [LaunchPairing::Accepted, LaunchPairing::Explicit] {
            assert!(
                pairing
                    .accepted(
                        || panic!("accepted setup checks enrollment through pair_remote"),
                        || panic!("accepted setup must not ask again"),
                    )
                    .unwrap()
            );
        }
    }

    #[test]
    fn automatic_pairing_requires_acceptance_unless_already_paired() {
        assert!(
            !LaunchPairing::Offer
                .accepted(|| Ok(true), || panic!("already paired launch must not ask"))
                .unwrap()
        );
        for answer in [false, true] {
            assert_eq!(
                LaunchPairing::Offer
                    .accepted(|| Ok(false), || Ok(answer))
                    .unwrap(),
                answer,
            );
        }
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
    fn additional_device_is_an_explicit_pair_option() {
        assert!(
            super::super::Cli::try_parse_from([
                "spacesuit",
                "remote",
                "pair",
                "--new-device",
                "--session",
                "review"
            ])
            .is_ok()
        );
        for action in ["status", "disable"] {
            assert!(
                super::super::Cli::try_parse_from(["spacesuit", "remote", action, "--new-device"])
                    .is_err()
            );
        }
    }
}
