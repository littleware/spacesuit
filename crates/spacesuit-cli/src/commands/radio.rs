use std::{
    fs,
    io::Write as _,
    path::Path,
    process::{Command as ProcessCommand, Stdio},
    time::{Duration, Instant},
};

use clap::{Args, Subcommand};
use spacesuit_core::{
    configuration::{ConfigurationDocument, ConfiguredSecretValue, Digest},
    host_control::HostControlErrorCode,
};
use spacesuit_provider_docker::{AppServerProcess, DockerHostArchitecture};
use spacesuit_radio::{
    AcceptedDriverCompatibility, ContentKeyStore, ControllerLease, ControllerRole,
    DriverArchitecture, EncryptedSpool, LocalBindingTarget, MappedAttachmentResolver,
    NativeCodexDriver, OsContentKeyStore, OsSlackCredentialStore, ProviderHealthState,
    RadioBinding, RadioController, RadioCore, RadioError, RadioErrorCode, RadioHostConfiguration,
    RadioId, RadioService, RadioServiceStep, RadioSetupStore, RadioStateStore, RadioTimestamp,
    RadioUninstallInventory, RadioUninstallScope, SlackConnection, SlackCredentialStore,
    SlackCredentials, SlackPairingPoll, SlackTransport, accepted_driver_compatibility,
};

use super::{CommandError, radio_autostart, runtime};

#[derive(Clone, Debug, Eq, PartialEq, Args)]
pub struct RadioCommand {
    #[command(subcommand)]
    action: RadioAction,
}

#[derive(Clone, Debug, Eq, PartialEq, Subcommand)]
enum RadioAction {
    /// Store host-only Slack credentials and accept the plaintext provider boundary.
    Enable(EnableCommand),
    /// Create a five-minute challenge and observe one private-channel owner message.
    PairBegin,
    /// Confirm the one locally observed immutable pairing candidate.
    PairConfirm(PairConfirmCommand),
    /// Bind the confirmed owner/thread to this exact project and environment.
    Bind(BindCommand),
    /// Remove this exact local Radio binding after it is stopped.
    Unbind(UnbindCommand),
    /// Start the user-scoped outbound-only Radio controller for this project.
    Start,
    /// Stop the user-scoped Radio controller without deleting its binding.
    Stop,
    /// Stop Radio and close workload admission until it is locally re-enabled.
    Disable,
    /// Immediately lock Radio locally and close workload admission.
    Panic,
    /// Preview or apply removal of only proven-owned Radio state.
    Uninstall(UninstallCommand),
    /// Report local Radio setup without resolving credentials or contacting Slack.
    Status,
    #[command(name = "service-run", hide = true)]
    ServiceRun(ServiceRunCommand),
}

#[derive(Clone, Debug, Eq, PartialEq, Args)]
struct EnableCommand {
    /// Opaque Windows Credential Manager or macOS Keychain handle for the app token.
    #[arg(long)]
    app_credential_handle_id: String,

    /// Opaque Windows Credential Manager or macOS Keychain handle for the bot token.
    #[arg(long)]
    bot_credential_handle_id: String,

    /// Exact acknowledgement of Slack's plaintext provider boundary.
    #[arg(long)]
    disclosure_version: String,

    /// Install an explicit current-user login autostart entry; no elevation is used.
    #[arg(long)]
    start_at_login: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Args)]
struct PairConfirmCommand {
    /// Exact one-use pairing intent printed by pair-begin.
    #[arg(long)]
    pairing_intent_id: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Args)]
struct BindCommand {
    #[arg(long)]
    pairing_id: String,
    #[arg(long)]
    binding_id: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Args)]
struct UnbindCommand {
    #[arg(long)]
    binding_id: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Args)]
struct ServiceRunCommand {
    #[arg(long)]
    generation: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Args)]
struct UninstallCommand {
    #[command(subcommand)]
    action: UninstallAction,
}

#[derive(Clone, Debug, Eq, PartialEq, Subcommand)]
enum UninstallAction {
    /// Inspect the exact credential and owned-file disposition without mutation.
    Preview,
    /// Apply the unchanged preview using its exact authorization ID.
    Apply {
        #[arg(long)]
        authorization: String,
    },
}

impl RadioCommand {
    pub fn run(self) -> Result<(), CommandError> {
        match self.action {
            RadioAction::Enable(command) => command.run(),
            RadioAction::PairBegin => pair_begin().map_err(Into::into),
            RadioAction::PairConfirm(command) => command.run().map_err(Into::into),
            RadioAction::Bind(command) => command.run(),
            RadioAction::Unbind(command) => command.run().map_err(Into::into),
            RadioAction::Start => start(),
            RadioAction::Stop => stop().map_err(Into::into),
            RadioAction::Disable => disable().map_err(Into::into),
            RadioAction::Panic => panic().map_err(Into::into),
            RadioAction::Uninstall(command) => command.run().map_err(Into::into),
            RadioAction::Status => status().map_err(Into::into),
            RadioAction::ServiceRun(command) => service_run(command.generation),
        }
    }
}

impl UninstallCommand {
    fn run(self) -> Result<(), RadioError> {
        let root = radio_root()?;
        let setup = RadioSetupStore::open(root.clone())?
            .read()?
            .ok_or_else(|| {
                RadioError::new(
                    RadioErrorCode::InvalidState,
                    false,
                    "Radio is not configured",
                )
            })?;
        if setup.service.desired_running || setup.service.process_id.is_some() {
            return Err(RadioError::new(
                RadioErrorCode::InvalidState,
                false,
                "stop Radio before previewing or applying uninstall",
            ));
        }
        let state = RadioStateStore::open(root.join("controller").join("state"))?.read()?;
        let content_key_store_id = state.as_ref().map(|core| core.binding().binding_id.clone());
        let login_autostart = if setup.start_at_login {
            radio_autostart::inspect(&current_executable()?)?.is_installed()
        } else {
            false
        };
        let scope = RadioUninstallScope {
            app_credential_handle_id: setup.app_credential_handle_id.clone(),
            bot_credential_handle_id: setup.bot_credential_handle_id.clone(),
            content_key_store_id: content_key_store_id.clone(),
            login_autostart,
        };
        let inventory = RadioUninstallInventory::inspect(root, scope)?;
        match self.action {
            UninstallAction::Preview => {
                println!(
                    "{}",
                    serde_json::to_string_pretty(inventory.preview()).map_err(|_| {
                        RadioError::new(
                            RadioErrorCode::Storage,
                            false,
                            "Radio uninstall preview could not be serialized",
                        )
                    })?
                );
                Ok(())
            }
            UninstallAction::Apply { authorization } => {
                let authorization = RadioId::new(authorization)?;
                let credentials = OsSlackCredentialStore::new(
                    &setup.app_credential_handle_id,
                    &setup.bot_credential_handle_id,
                )?;
                let content_key = content_key_store_id
                    .as_ref()
                    .map(OsContentKeyStore::new)
                    .transpose()?;
                inventory.apply(
                    &authorization,
                    || {
                        if login_autostart {
                            radio_autostart::remove(&current_executable()?)?;
                        }
                        Ok(())
                    },
                    || credentials.delete(),
                    || {
                        if let Some(content_key) = &content_key {
                            content_key.delete()?;
                        }
                        Ok(())
                    },
                )?;
                println!(
                    "Radio credentials, content key, and proven-owned local state were removed; no secure media erase is claimed."
                );
                Ok(())
            }
        }
    }
}

impl PairConfirmCommand {
    fn run(self) -> Result<(), RadioError> {
        let store = RadioSetupStore::open(radio_root()?)?;
        let intent_id = RadioId::new(self.pairing_intent_id)?;
        let now = current_timestamp()?;
        let pairing = store.update(|setup| {
            require_enabled_setup(setup)?;
            setup.confirm_pairing(&intent_id, &now)
        })?;
        println!(
            "Radio paired: pairing {}; workspace {}; app {}; owner {}; channel {}.",
            pairing.pairing_id,
            pairing.provider.tenant_id,
            pairing.provider.application_id,
            pairing.owner_user_id,
            pairing.conversation_id
        );
        Ok(())
    }
}

impl BindCommand {
    fn run(self) -> Result<(), CommandError> {
        let root = radio_root()?;
        let setup_store = RadioSetupStore::open(root.clone())?;
        let setup = enabled_setup(&setup_store)?;
        let now = current_timestamp()?;
        if !setup.service_healthy(&now) {
            return Err(RadioError::new(
                RadioErrorCode::ProviderUnavailable,
                true,
                "Radio binding requires the healthy user service to be running",
            )
            .into());
        }
        let pairing_id = RadioId::new(self.pairing_id)?;
        let pairing = setup.pairing().cloned().ok_or_else(|| {
            RadioError::new(
                RadioErrorCode::Binding,
                false,
                "Radio owner and channel have not been paired",
            )
        })?;
        if pairing.pairing_id != pairing_id {
            return Err(RadioError::new(
                RadioErrorCode::Binding,
                false,
                "Radio pairing ID does not match the locally confirmed pairing",
            )
            .into());
        }
        let binding_id = RadioId::new(self.binding_id)?;
        let controller_root = root.join("controller");
        let state_store = RadioStateStore::open(controller_root.join("state"))?;
        if state_store.read()?.is_some() {
            return Err(RadioError::new(
                RadioErrorCode::Binding,
                false,
                "Radio already has a local binding; unbind it explicitly first",
            )
            .into());
        }
        let PreparedRadioRuntime { target, .. } = prepare_radio_runtime()?;
        let credentials = load_credentials(&setup)?;
        let connection = SlackTransport::new(credentials).connect()?;
        if connection.identity().team_id != pairing.provider.tenant_id {
            return Err(RadioError::new(
                RadioErrorCode::Identity,
                false,
                "Slack credentials do not match the paired workspace",
            )
            .into());
        }
        let provider_thread_id = connection.post_binding_root(
            &pairing.conversation_id,
            &format!(
                "Spacesuit Radio is ready for project {}. Reply in this thread to control Codex.",
                target.project_id
            ),
        )?;
        let binding = RadioBinding::new(
            binding_id.clone(),
            pairing.provider,
            pairing.owner_user_id,
            pairing.conversation_id,
            provider_thread_id,
            target,
            None,
            ControllerLease::new(ControllerRole::Radio, 1)?,
        )?;
        let content_key_store = OsContentKeyStore::new(&binding_id)?;
        EncryptedSpool::open(controller_root.join("spool"), &content_key_store, true)?;
        state_store.write(&RadioCore::new(binding))?;

        let generation = setup_store.update(|current| {
            require_enabled_setup(current)?;
            current.request_start()
        })?;
        let process_id = spawn_service_process(generation)?;
        println!(
            "Radio binding {binding_id} created; user service restarted as process {process_id}."
        );
        Ok(())
    }
}

impl UnbindCommand {
    fn run(self) -> Result<(), RadioError> {
        let root = radio_root()?;
        let setup = RadioSetupStore::open(root.clone())?
            .read()?
            .ok_or_else(|| {
                RadioError::new(
                    RadioErrorCode::InvalidState,
                    false,
                    "Radio is not configured",
                )
            })?;
        if setup.service.desired_running || setup.service.process_id.is_some() {
            return Err(RadioError::new(
                RadioErrorCode::InvalidState,
                false,
                "stop Radio before removing its binding",
            ));
        }
        let requested = RadioId::new(self.binding_id)?;
        let controller_root = root.join("controller");
        let state_store = RadioStateStore::open(controller_root.join("state"))?;
        let core = state_store.read()?.ok_or_else(|| {
            RadioError::new(RadioErrorCode::Binding, false, "Radio has no local binding")
        })?;
        if core.binding().binding_id != requested {
            return Err(RadioError::new(
                RadioErrorCode::Binding,
                false,
                "unbind did not name the exact local Radio binding",
            ));
        }
        if core.active_turn().is_some()
            || core.queued_job_ids().next().is_some()
            || core.pending_outbound().next().is_some()
        {
            return Err(RadioError::new(
                RadioErrorCode::InvalidState,
                false,
                "Radio binding is not quiescent",
            ));
        }
        OsContentKeyStore::new(&requested)?.delete()?;
        remove_controller_root(&root, &controller_root)?;
        println!("Radio binding {requested} and its owned local state were removed.");
        Ok(())
    }
}

fn pair_begin() -> Result<(), RadioError> {
    let store = RadioSetupStore::open(radio_root()?)?;
    let now = current_timestamp()?;
    let intent = store.update(|setup| {
        require_enabled_setup(setup)?;
        if !setup.service_healthy(&now) {
            return Err(RadioError::new(
                RadioErrorCode::ProviderUnavailable,
                true,
                "Radio pairing requires the healthy user service to be running",
            ));
        }
        Ok(setup.begin_pairing(&now)?.clone())
    })?;
    println!(
        "Post this exact one-use challenge as a new message in the intended private Slack channel: {}",
        intent.challenge
    );
    println!("Pairing intent: {}", intent.intent_id);
    std::io::stdout()
        .flush()
        .map_err(|_| RadioError::new(RadioErrorCode::Storage, true, "pairing output failed"))?;
    loop {
        let observed_at = current_timestamp()?;
        if observed_at > intent.expires_at {
            return Err(RadioError::new(
                RadioErrorCode::Expired,
                false,
                "Radio pairing challenge expired before it was observed",
            ));
        }
        let setup = enabled_setup(&store)?;
        let current = setup
            .pairing_intent
            .as_ref()
            .filter(|current| current.intent_id == intent.intent_id)
            .ok_or_else(|| {
                RadioError::new(
                    RadioErrorCode::Conflict,
                    false,
                    "Radio pairing intent was replaced or removed",
                )
            })?;
        if let Some(candidate) = &current.candidate {
            println!(
                "Observed candidate: workspace {}; app {}; owner {}; channel {}.",
                candidate.provider.tenant_id,
                candidate.provider.application_id,
                candidate.owner_user_id,
                candidate.conversation_id
            );
            println!(
                "Review those immutable IDs, then run: spacesuit radio pair-confirm --pairing-intent-id {}",
                intent.intent_id
            );
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

impl EnableCommand {
    fn run(self) -> Result<(), CommandError> {
        let configuration =
            ConfigurationDocument::from_path(Path::new(".devcontainer/spacesuit.yaml"))?;
        if !configuration.radio_enabled() {
            return Err(RadioError::new(
                RadioErrorCode::Disabled,
                false,
                "capabilities.radio.enabled is not true in .devcontainer/spacesuit.yaml",
            )
            .into());
        }
        let configured_credentials = configuration.radio_slack_credentials().ok_or_else(|| {
            RadioError::new(
                RadioErrorCode::InvalidState,
                false,
                "capabilities.radio.slack credentials are absent from .devcontainer/spacesuit.yaml",
            )
        })?;
        let credentials = SlackCredentials::new(
            resolve_configured_secret(&configured_credentials.app_token)?,
            resolve_configured_secret(&configured_credentials.bot_token)?,
        )?;
        let app_handle = RadioId::new(self.app_credential_handle_id)?;
        let bot_handle = RadioId::new(self.bot_credential_handle_id)?;
        let setup_store = RadioSetupStore::open(radio_root()?)?;
        if let Some(current) = setup_store.read()? {
            if current.app_credential_handle_id != app_handle
                || current.bot_credential_handle_id != bot_handle
                || current.disclosure_version != self.disclosure_version
            {
                return Err(RadioError::new(
                    RadioErrorCode::InvalidState,
                    false,
                    "Radio is already configured with a different local credential boundary",
                )
                .into());
            }
            let credentials_store = OsSlackCredentialStore::new(&app_handle, &bot_handle)?;
            let previous_credentials = credentials_store.load()?;
            apply_login_autostart_change(current.start_at_login, self.start_at_login)?;
            if let Err(error) = credentials_store.store(&credentials) {
                let _ = apply_login_autostart_change(self.start_at_login, current.start_at_login);
                return Err(error.into());
            }
            if let Err(error) = setup_store.update(|existing| {
                existing.reenable(self.start_at_login);
                Ok(())
            }) {
                restore_credentials(&credentials_store, previous_credentials.as_ref());
                let _ = apply_login_autostart_change(self.start_at_login, current.start_at_login);
                return Err(error.into());
            }
            set_persisted_core_enabled(true)?;
            println!(
                "Radio re-enabled; configured Slack credentials were synchronized to the native OS credential store; login autostart {}.",
                if self.start_at_login {
                    "enabled"
                } else {
                    "disabled"
                }
            );
            return Ok(());
        }

        let mut setup = RadioHostConfiguration::enabled(
            app_handle.clone(),
            bot_handle.clone(),
            self.disclosure_version,
        )?;
        setup.configure_start_at_login(self.start_at_login)?;
        if self.start_at_login {
            radio_autostart::install(&current_executable()?)?;
        }

        let credentials_store = OsSlackCredentialStore::new(&app_handle, &bot_handle)?;
        if let Err(error) = credentials_store.store(&credentials) {
            rollback_initial_autostart(self.start_at_login);
            return Err(error.into());
        }
        if let Err(error) = setup_store.write(&setup) {
            let _ = credentials_store.delete();
            rollback_initial_autostart(self.start_at_login);
            return Err(error.into());
        }
        println!(
            "Radio enabled; Slack credentials are stored in the native OS credential store; login autostart {}.",
            if self.start_at_login {
                "enabled"
            } else {
                "disabled"
            }
        );
        Ok(())
    }
}

fn resolve_configured_secret(source: &ConfiguredSecretValue) -> Result<String, RadioError> {
    match source {
        ConfiguredSecretValue::Literal(value) => Ok(value.clone()),
        ConfiguredSecretValue::Environment(name) => std::env::var(name).map_err(|_| {
            RadioError::new(
                RadioErrorCode::ProviderUnavailable,
                false,
                "configured Radio environment secret is unavailable",
            )
        }),
        ConfiguredSecretValue::OnePassword(reference) => {
            let output = ProcessCommand::new("op")
                .arg("read")
                .arg(reference)
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .map_err(|_| {
                    RadioError::new(
                        RadioErrorCode::ProviderUnavailable,
                        false,
                        "configured 1Password Radio secret could not be resolved",
                    )
                })?;
            if !output.status.success() || output.stdout.len() > 4098 {
                return Err(RadioError::new(
                    RadioErrorCode::ProviderUnavailable,
                    false,
                    "configured 1Password Radio secret could not be resolved",
                ));
            }
            String::from_utf8(output.stdout)
                .map(|value| value.trim_end_matches(['\r', '\n']).to_owned())
                .map_err(|_| {
                    RadioError::new(
                        RadioErrorCode::ProviderUnavailable,
                        false,
                        "configured 1Password Radio secret could not be resolved",
                    )
                })
        }
    }
}

fn restore_credentials(store: &OsSlackCredentialStore, previous: Option<&SlackCredentials>) {
    if let Some(previous) = previous {
        let _ = store.store(previous);
    } else {
        let _ = store.delete();
    }
}

fn start() -> Result<(), CommandError> {
    let root = radio_root()?;
    let store = RadioSetupStore::open(root)?;
    let generation = store.update(|setup| {
        require_enabled_setup(setup)?;
        setup.request_start()
    })?;
    let process_id = match spawn_service_process(generation) {
        Ok(process_id) => process_id,
        Err(error) => {
            store
                .update(|setup| setup.record_service_exit(generation, Some(error.code.as_str())))?;
            return Err(error.into());
        }
    };
    println!("Radio user service started as process {process_id}.");
    Ok(())
}

fn service_run(generation: u64) -> Result<(), CommandError> {
    let root = radio_root()?;
    let store = RadioSetupStore::open(root)?;
    let process_id = std::process::id();
    store.update(|setup| {
        require_enabled_setup(setup)?;
        setup.record_service_process(generation, process_id, current_timestamp()?)
    })?;
    let state_store = RadioStateStore::open(radio_root()?.join("controller").join("state"))?;
    let result = if state_store.read()?.is_some() {
        run_bound_service(generation, process_id)
    } else {
        run_setup_service(generation, process_id).map_err(Into::into)
    };
    if store.read()?.is_some() {
        let error_code = result.as_ref().err().map(|error| match error {
            CommandError::Radio(error) => error.code.as_str(),
            _ => RadioErrorCode::InvalidState.as_str(),
        });
        store.update(|setup| setup.record_service_exit(generation, error_code))?;
    }
    result
}

fn run_setup_service(generation: u64, process_id: u32) -> Result<(), RadioError> {
    let store = RadioSetupStore::open(radio_root()?)?;
    let mut last_heartbeat = Instant::now()
        .checked_sub(Duration::from_secs(3))
        .unwrap_or_else(Instant::now);
    let health = ProviderHealthRecorder::new(&store, generation, process_id);
    let Some(mut connection) = connect_slack_service(health, &mut last_heartbeat)? else {
        return Ok(());
    };
    health.online()?;
    let mut retry_backoff = ProviderRetryBackoff::default();
    loop {
        if !setup_service_generation_is_current(
            &store,
            generation,
            process_id,
            &mut last_heartbeat,
        )? {
            return Ok(());
        }
        let setup = enabled_setup(&store)?;
        let challenge = setup
            .pairing_intent
            .as_ref()
            .map_or("SPACESUIT-NO-PAIRING-INTENT", |intent| {
                intent.challenge.as_str()
            });
        let reconnect_error = match connection.poll_pairing(challenge) {
            Ok(SlackPairingPoll::Candidate(observation)) => {
                let observed_at = current_timestamp()?;
                store.update(|current| {
                    require_enabled_setup(current)?;
                    let intent_id = current
                        .pairing_intent
                        .as_ref()
                        .filter(|intent| intent.challenge == challenge)
                        .map(|intent| intent.intent_id.clone())
                        .ok_or_else(|| {
                            RadioError::new(
                                RadioErrorCode::Conflict,
                                false,
                                "Radio pairing candidate has no current local intent",
                            )
                        })?;
                    current.record_pairing_candidate(
                        &intent_id,
                        observation.candidate.clone(),
                        &observed_at,
                    )
                })?;
                connection.acknowledge(&observation.delivery_id)?;
                retry_backoff.reset();
                None
            }
            Ok(SlackPairingPoll::Idle) => {
                retry_backoff.reset();
                None
            }
            Ok(SlackPairingPoll::Disconnect) => Some(None),
            Err(error) if retryable_provider_failure(&error) => Some(Some(error)),
            Err(error) => return Err(error),
        };
        if let Some(mut retry_error) = reconnect_error {
            health.retry(retry_error.as_ref())?;
            loop {
                let delay = retry_backoff.next_delay(retry_error.as_ref());
                if !wait_for_provider_retry(delay, || {
                    setup_service_generation_is_current(
                        &store,
                        generation,
                        process_id,
                        &mut last_heartbeat,
                    )
                })? {
                    return Ok(());
                }
                health.connecting()?;
                match connection.reconnect() {
                    Ok(()) => {
                        health.online()?;
                        retry_backoff.reset();
                        break;
                    }
                    Err(error) if retryable_provider_failure(&error) => {
                        health.retry(Some(&error))?;
                        retry_error = Some(error);
                    }
                    Err(error) => return Err(error),
                }
            }
        }
    }
}

fn setup_service_generation_is_current(
    store: &RadioSetupStore,
    generation: u64,
    process_id: u32,
    last_heartbeat: &mut Instant,
) -> Result<bool, RadioError> {
    let Some(setup) = store.read()? else {
        return Ok(false);
    };
    if setup.service.generation != generation
        || !setup.service.desired_running
        || !setup.enabled
        || setup.service.panic_locked
    {
        return Ok(false);
    }
    if last_heartbeat.elapsed() >= Duration::from_secs(2) {
        match store.update(|current| {
            current.record_service_heartbeat(generation, process_id, current_timestamp()?)
        }) {
            Ok(()) => {}
            Err(error) if error.code == RadioErrorCode::Lease => return Ok(false),
            Err(error) => return Err(error),
        }
        *last_heartbeat = Instant::now();
    }
    Ok(true)
}

struct PreparedRadioRuntime {
    active: runtime::ActiveDockerEnvironment,
    compatibility: AcceptedDriverCompatibility,
    process: AppServerProcess,
    target: LocalBindingTarget,
}

fn prepare_radio_runtime() -> Result<PreparedRadioRuntime, CommandError> {
    let mut active = runtime::activate_persistent()?;
    if !active.radio_enabled() {
        return Err(RadioError::new(
            RadioErrorCode::Disabled,
            false,
            "capabilities.radio.enabled is not true in .devcontainer/spacesuit.yaml",
        )
        .into());
    }
    let runtime = active.activate_codex_runtime()?;
    finish_radio_runtime(active, runtime.release, runtime.runtime_digest)
}

fn restore_radio_runtime(
    accepted_target: &LocalBindingTarget,
) -> Result<PreparedRadioRuntime, CommandError> {
    let restored = runtime::restore_accepted_radio_environment(
        accepted_target.project_id.as_str(),
        accepted_target.environment_id.as_str(),
        accepted_target.primary_container_id.as_str(),
        &accepted_target.plan_fingerprint,
    )
    .map_err(map_radio_restore_error)?;
    finish_radio_runtime(restored.0, restored.1.release, restored.1.runtime_digest)
}

fn map_radio_restore_error(error: CommandError) -> CommandError {
    if let CommandError::HostControl(host) = &error
        && host.code == HostControlErrorCode::BackendFailure
    {
        return RadioError::new(
            RadioErrorCode::ProviderUnavailable,
            host.retryable,
            "the accepted Radio environment provider is unavailable",
        )
        .into();
    }
    RadioError::new(
        RadioErrorCode::PlanDrift,
        false,
        "the accepted Radio environment or plan has changed",
    )
    .into()
}

fn finish_radio_runtime(
    mut active: runtime::ActiveDockerEnvironment,
    release: String,
    runtime_digest: Digest,
) -> Result<PreparedRadioRuntime, CommandError> {
    let architecture = match active.host_architecture() {
        DockerHostArchitecture::Amd64 => DriverArchitecture::LinuxAmd64,
        DockerHostArchitecture::Arm64 => DriverArchitecture::LinuxArm64,
    };
    let compatibility = accepted_driver_compatibility(&release, &runtime_digest, architecture)?;
    let compatibility_digest = compatibility.digest()?;
    let process = active.start_app_server(runtime_digest)?;
    let target = LocalBindingTarget {
        project_id: RadioId::new(active.project_id().as_str())?,
        environment_id: RadioId::new(active.resources.environment_id.as_str())?,
        primary_container_id: RadioId::new(
            active.resources.container_ownership.resource_id.as_str(),
        )?,
        stable_app_server_id: RadioId::new(process.app_server_instance_id.as_str())?,
        app_server_process_generation: process.process_generation,
        plan_fingerprint: active.plan_fingerprint()?.clone(),
        driver_compatibility_key: compatibility_digest,
    };
    Ok(PreparedRadioRuntime {
        active,
        compatibility,
        process,
        target,
    })
}

fn run_bound_service(generation: u64, process_id: u32) -> Result<(), CommandError> {
    let setup_store = RadioSetupStore::open(radio_root()?)?;
    let setup = enabled_setup(&setup_store)?;
    let pairing = setup.pairing().cloned().ok_or_else(|| {
        RadioError::new(
            RadioErrorCode::Binding,
            false,
            "Radio owner and channel have not been paired",
        )
    })?;

    let controller_root = radio_root()?.join("controller");
    let state_store = RadioStateStore::open(controller_root.join("state"))?;
    let mut core = state_store.read()?.ok_or_else(|| {
        RadioError::new(
            RadioErrorCode::Binding,
            false,
            "Radio has not been locally bound to this project",
        )
    })?;
    let PreparedRadioRuntime {
        mut active,
        compatibility,
        process,
        target,
    } = restore_radio_runtime(&core.binding().target)?;

    let mut initial_heartbeat = Instant::now()
        .checked_sub(Duration::from_secs(3))
        .unwrap_or_else(Instant::now);
    let health = ProviderHealthRecorder::new(&setup_store, generation, process_id);
    let Some(connection) = connect_slack_service(health, &mut initial_heartbeat)? else {
        return Ok(());
    };
    if connection.identity().team_id != pairing.provider.tenant_id {
        return Err(RadioError::new(
            RadioErrorCode::Identity,
            false,
            "Slack credentials do not match the paired workspace",
        )
        .into());
    }

    let binding_id = core.binding().binding_id.clone();
    let content_key_store = OsContentKeyStore::new(&binding_id)?;
    let spool = EncryptedSpool::open(controller_root.join("spool"), &content_key_store, true)?;
    let slack_statusline = active.radio_slack_statusline().cloned();
    let driver = NativeCodexDriver::connect_docker(
        active.take_session_provider(),
        active.resources.clone(),
        process,
        compatibility,
        Box::<MappedAttachmentResolver>::default(),
        controller_root.join("results"),
    )?;
    let statusline = driver
        .status_handshake()
        .ok_or_else(|| {
            RadioError::new(
                RadioErrorCode::DriverIncompatible,
                false,
                "app-server status handshake is unavailable",
            )
        })?
        .render_statusline(slack_statusline.as_ref())?;
    let binding = core.binding();
    let stored_generation = binding.target.app_server_process_generation;
    if binding.provider != pairing.provider
        || binding.owner_user_id != pairing.owner_user_id
        || binding.conversation_id != pairing.conversation_id
        || !binding.target.same_stable_target(&target)
        || target.app_server_process_generation < stored_generation
    {
        return Err(RadioError::new(
            RadioErrorCode::PlanDrift,
            false,
            "existing Radio binding does not match this project and accepted plan",
        )
        .into());
    }
    if target.app_server_process_generation > stored_generation {
        core.advance_app_server_process_generation(target.app_server_process_generation)?;
    }
    if !core.enabled() {
        core.enable();
    }
    state_store.write(&core)?;
    let mut controller =
        RadioController::restore(state_store, spool, controller_root.join("staging"), driver)?;
    controller.set_statusline(statusline);
    let mut service = RadioService::new(controller, connection);
    health.reconciling()?;
    let recovered = recover_bound_service(&mut service, generation, process_id)?;
    run_connected_service(&mut service, generation, process_id, recovered)
}

fn recover_bound_service<D>(
    service: &mut RadioService<D, spacesuit_radio::SlackConnection>,
    generation: u64,
    process_id: u32,
) -> Result<usize, CommandError>
where
    D: spacesuit_radio::CodexDriverPort,
{
    let setup_store = RadioSetupStore::open(radio_root()?)?;
    let health = ProviderHealthRecorder::new(&setup_store, generation, process_id);
    let mut last_heartbeat = Instant::now()
        .checked_sub(Duration::from_secs(3))
        .unwrap_or_else(Instant::now);
    let mut retry_backoff = ProviderRetryBackoff::default();
    let mut retry_error = match service.recover(current_timestamp()?) {
        Ok(recovered) => {
            health.online()?;
            return Ok(recovered);
        }
        Err(error) if retryable_provider_failure(&error) => error,
        Err(error) => return Err(error.into()),
    };
    health.retry(Some(&retry_error))?;
    loop {
        let delay = retry_backoff.next_delay(Some(&retry_error));
        if !wait_for_provider_retry(delay, || {
            service_generation_is_current(
                &setup_store,
                service,
                generation,
                process_id,
                &mut last_heartbeat,
            )
        })? {
            return Ok(0);
        }
        health.connecting()?;
        match service.reconnect_provider() {
            Ok(()) => {
                health.reconciling()?;
                match service.recover(current_timestamp()?) {
                    Ok(recovered) => {
                        health.online()?;
                        return Ok(recovered);
                    }
                    Err(error) if retryable_provider_failure(&error) => {
                        health.retry(Some(&error))?;
                        retry_error = error;
                    }
                    Err(error) => return Err(error.into()),
                }
            }
            Err(error) if retryable_provider_failure(&error) => {
                health.retry(Some(&error))?;
                retry_error = error;
            }
            Err(error) => return Err(error.into()),
        }
    }
}

fn run_connected_service<D>(
    service: &mut RadioService<D, spacesuit_radio::SlackConnection>,
    generation: u64,
    process_id: u32,
    recovered: usize,
) -> Result<(), CommandError>
where
    D: spacesuit_radio::CodexDriverPort,
{
    let setup_store = RadioSetupStore::open(radio_root()?)?;
    let health = ProviderHealthRecorder::new(&setup_store, generation, process_id);
    let mut last_heartbeat = Instant::now()
        .checked_sub(Duration::from_secs(3))
        .unwrap_or_else(Instant::now);
    let _ = recovered;
    let mut retry_backoff = ProviderRetryBackoff::default();
    loop {
        if !service_generation_is_current(
            &setup_store,
            service,
            generation,
            process_id,
            &mut last_heartbeat,
        )? {
            return Ok(());
        }
        let reconnect_error = match service.step(current_timestamp()?) {
            Ok(RadioServiceStep::ProviderDisconnected) => Some(None),
            Ok(_) => {
                retry_backoff.reset();
                continue;
            }
            Err(error) if retryable_provider_failure(&error) => Some(Some(error)),
            Err(error) => return Err(error.into()),
        };
        let Some(mut retry_error) = reconnect_error else {
            continue;
        };
        eprintln!("Radio lost Slack connectivity; reconnecting.");
        health.retry(retry_error.as_ref())?;
        loop {
            let delay = retry_backoff.next_delay(retry_error.as_ref());
            if !wait_for_provider_retry(delay, || {
                service_generation_is_current(
                    &setup_store,
                    service,
                    generation,
                    process_id,
                    &mut last_heartbeat,
                )
            })? {
                return Ok(());
            }
            health.connecting()?;
            match service.reconnect_provider() {
                Ok(()) => {
                    health.reconciling()?;
                    match service.recover(current_timestamp()?) {
                        Ok(recovered) => {
                            eprintln!(
                                "Radio reconnected; recovered {recovered} pending Slack presentations."
                            );
                            health.online()?;
                            retry_backoff.reset();
                            break;
                        }
                        Err(error) if retryable_provider_failure(&error) => {
                            health.retry(Some(&error))?;
                            retry_error = Some(error);
                        }
                        Err(error) => return Err(error.into()),
                    }
                }
                Err(error) if retryable_provider_failure(&error) => {
                    health.retry(Some(&error))?;
                    retry_error = Some(error);
                }
                Err(error) => return Err(error.into()),
            }
        }
    }
}

#[derive(Default)]
struct ProviderRetryBackoff {
    attempt: u32,
}

impl ProviderRetryBackoff {
    fn next_delay(&mut self, error: Option<&RadioError>) -> Duration {
        let mut random = [0_u8; 2];
        let sample = if getrandom::getrandom(&mut random).is_ok() {
            u16::from_le_bytes(random)
        } else {
            (std::process::id() as u16).wrapping_add(self.attempt as u16)
        };
        self.next_delay_with_sample(error, sample)
    }

    fn next_delay_with_sample(&mut self, error: Option<&RadioError>, sample: u16) -> Duration {
        const MAX_BACKOFF_MILLISECONDS: u64 = 30_000;
        let nominal = 1_000_u64
            .checked_shl(self.attempt.min(5))
            .unwrap_or(MAX_BACKOFF_MILLISECONDS)
            .min(MAX_BACKOFF_MILLISECONDS);
        self.attempt = self.attempt.saturating_add(1);
        let floor = nominal.saturating_mul(3) / 4;
        let jitter = (nominal - floor).saturating_mul(u64::from(sample)) / u64::from(u16::MAX);
        let jittered = floor.saturating_add(jitter);
        let provider_minimum = error
            .and_then(RadioError::retry_after_seconds)
            .and_then(|seconds| seconds.checked_mul(1_000))
            .unwrap_or_default();
        Duration::from_millis(jittered.max(provider_minimum))
    }

    fn reset(&mut self) {
        self.attempt = 0;
    }
}

fn wait_for_provider_retry(
    delay: Duration,
    mut generation_is_current: impl FnMut() -> Result<bool, RadioError>,
) -> Result<bool, RadioError> {
    let started = Instant::now();
    loop {
        if !generation_is_current()? {
            return Ok(false);
        }
        let remaining = delay.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            return Ok(true);
        }
        std::thread::sleep(remaining.min(Duration::from_millis(250)));
    }
}

fn retryable_provider_failure(error: &RadioError) -> bool {
    error.retryable
        && matches!(
            error.code,
            RadioErrorCode::ProviderUnavailable
                | RadioErrorCode::ProviderRateLimit
                | RadioErrorCode::ProviderDelivery
        )
}

fn provider_state_for_error(error: &RadioError) -> ProviderHealthState {
    match error.code {
        RadioErrorCode::ProviderRateLimit => ProviderHealthState::RateLimited,
        RadioErrorCode::ProviderUnauthorized => ProviderHealthState::Unauthorized,
        _ => ProviderHealthState::Offline,
    }
}

#[derive(Clone, Copy)]
struct ProviderHealthRecorder<'a> {
    store: &'a RadioSetupStore,
    generation: u64,
    process_id: u32,
}

impl<'a> ProviderHealthRecorder<'a> {
    const fn new(store: &'a RadioSetupStore, generation: u64, process_id: u32) -> Self {
        Self {
            store,
            generation,
            process_id,
        }
    }

    fn record(
        self,
        state: ProviderHealthState,
        error: Option<&RadioError>,
    ) -> Result<(), RadioError> {
        let observed_at = current_timestamp()?;
        self.store.update(|setup| {
            setup.record_provider_health(
                self.generation,
                self.process_id,
                state,
                observed_at,
                error.map(|value| value.code.as_str()),
                error.and_then(RadioError::retry_after_seconds),
            )
        })
    }

    fn connecting(self) -> Result<(), RadioError> {
        self.record(ProviderHealthState::Connecting, None)
    }

    fn online(self) -> Result<(), RadioError> {
        self.record(ProviderHealthState::Online, None)
    }

    fn reconciling(self) -> Result<(), RadioError> {
        self.record(ProviderHealthState::Reconciling, None)
    }

    fn retry(self, error: Option<&RadioError>) -> Result<(), RadioError> {
        self.record(
            error.map_or(ProviderHealthState::Offline, provider_state_for_error),
            error,
        )
    }
}

fn retry_provider_connect<C>(
    mut connect: impl FnMut() -> Result<C, RadioError>,
    mut observe: impl FnMut(ProviderHealthState, Option<&RadioError>) -> Result<(), RadioError>,
    mut wait: impl FnMut(Duration) -> Result<bool, RadioError>,
) -> Result<Option<C>, RadioError> {
    let mut retry_backoff = ProviderRetryBackoff::default();
    loop {
        observe(ProviderHealthState::Connecting, None)?;
        match connect() {
            Ok(connection) => return Ok(Some(connection)),
            Err(error) if retryable_provider_failure(&error) => {
                observe(provider_state_for_error(&error), Some(&error))?;
                if !wait(retry_backoff.next_delay(Some(&error)))? {
                    return Ok(None);
                }
            }
            Err(error) => {
                observe(provider_state_for_error(&error), Some(&error))?;
                return Err(error);
            }
        }
    }
}

fn connect_slack_service(
    health: ProviderHealthRecorder<'_>,
    last_heartbeat: &mut Instant,
) -> Result<Option<SlackConnection>, RadioError> {
    retry_provider_connect(
        || {
            let setup = enabled_setup(health.store)?;
            let credentials = load_credentials(&setup)?;
            SlackTransport::new(credentials).connect()
        },
        |state, error| health.record(state, error),
        |delay| {
            wait_for_provider_retry(delay, || {
                setup_service_generation_is_current(
                    health.store,
                    health.generation,
                    health.process_id,
                    last_heartbeat,
                )
            })
        },
    )
}

fn spawn_service_process(generation: u64) -> Result<u32, RadioError> {
    let executable = std::env::current_exe().map_err(|_| {
        RadioError::new(
            RadioErrorCode::Storage,
            true,
            "Radio service executable path is unavailable",
        )
    })?;
    let working_directory = std::env::current_dir().map_err(|_| {
        RadioError::new(
            RadioErrorCode::Storage,
            true,
            "Radio service working directory is unavailable",
        )
    })?;
    let mut command = ProcessCommand::new(executable);
    command
        .args([
            "radio",
            "service-run",
            "--generation",
            &generation.to_string(),
        ])
        .current_dir(working_directory)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt as _;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        command.process_group(0);
    }
    command.spawn().map(|child| child.id()).map_err(|_| {
        RadioError::new(
            RadioErrorCode::Storage,
            true,
            "Radio user service could not be started",
        )
    })
}

fn service_generation_is_current<D>(
    store: &RadioSetupStore,
    service: &mut RadioService<D, spacesuit_radio::SlackConnection>,
    generation: u64,
    process_id: u32,
    last_heartbeat: &mut Instant,
) -> Result<bool, RadioError>
where
    D: spacesuit_radio::CodexDriverPort,
{
    let Some(setup) = store.read()? else {
        service.set_controller_enabled(false)?;
        return Ok(false);
    };
    if setup.service.generation != generation
        || !setup.service.desired_running
        || !setup.enabled
        || setup.service.panic_locked
    {
        if setup.service.panic_locked {
            let _ = service.panic_controller()?;
        } else if !setup.enabled {
            service.set_controller_enabled(false)?;
        }
        return Ok(false);
    }
    if last_heartbeat.elapsed() >= Duration::from_secs(2) {
        match store.update(|current| {
            current.record_service_heartbeat(generation, process_id, current_timestamp()?)
        }) {
            Ok(()) => {}
            Err(error) if error.code == RadioErrorCode::Lease => return Ok(false),
            Err(error) => return Err(error),
        }
        *last_heartbeat = Instant::now();
    }
    Ok(true)
}

fn stop() -> Result<(), RadioError> {
    let store = RadioSetupStore::open(radio_root()?)?;
    store.update(RadioHostConfiguration::request_stop)?;
    println!("Radio stop requested; its binding and durable state were retained.");
    Ok(())
}

fn disable() -> Result<(), RadioError> {
    let store = RadioSetupStore::open(radio_root()?)?;
    let remove_autostart = store.read()?.is_some_and(|setup| setup.start_at_login);
    store.update(RadioHostConfiguration::disable)?;
    set_persisted_core_enabled(false)?;
    if remove_autostart {
        radio_autostart::remove(&current_executable()?)?;
    }
    println!("Radio disabled; ordinary local Spacesuit operation is unchanged.");
    Ok(())
}

fn panic() -> Result<(), RadioError> {
    let store = RadioSetupStore::open(radio_root()?)?;
    let remove_autostart = store.read()?.is_some_and(|setup| setup.start_at_login);
    store.update(RadioHostConfiguration::panic_lock)?;
    set_persisted_core_enabled(false)?;
    if remove_autostart {
        radio_autostart::remove(&current_executable()?)?;
    }
    println!("Radio panic lock engaged; local re-enable is required.");
    Ok(())
}

fn set_persisted_core_enabled(enabled: bool) -> Result<(), RadioError> {
    let state_store = RadioStateStore::open(radio_root()?.join("controller").join("state"))?;
    if let Some(mut core) = state_store.read()? {
        if enabled {
            core.finalize_applied_panic_interrupt()?;
            core.enable();
        } else {
            core.disable();
        }
        state_store.write(&core)?;
    }
    Ok(())
}

fn load_credentials(setup: &RadioHostConfiguration) -> Result<SlackCredentials, RadioError> {
    OsSlackCredentialStore::new(
        &setup.app_credential_handle_id,
        &setup.bot_credential_handle_id,
    )?
    .load()?
    .ok_or_else(|| {
        RadioError::new(
            RadioErrorCode::ProviderUnauthorized,
            false,
            "Slack credentials are missing from the native OS credential store",
        )
    })
}

fn status() -> Result<(), RadioError> {
    let root = radio_root()?;
    let setup = RadioSetupStore::open(root.clone())?.read()?;
    let Some(setup) = setup else {
        println!("Radio is not enabled.");
        return Ok(());
    };
    let observed_at = current_timestamp()?;
    let lifecycle = radio_service_lifecycle(&setup, &observed_at);
    let state = RadioStateStore::open(root.join("controller").join("state"))?.read()?;
    let provider_state = provider_health_state(
        &setup,
        &observed_at,
        state
            .as_ref()
            .is_some_and(spacesuit_radio::RadioCore::reconciliation_gap),
    );
    let login_autostart = if setup.start_at_login {
        if radio_autostart::inspect(&current_executable()?)?.is_installed() {
            "enabled"
        } else {
            "missing"
        }
    } else {
        "disabled"
    };
    println!(
        "Radio {lifecycle}; disclosure {}; paired {}; process {}; login autostart {login_autostart}.",
        setup.disclosure_version,
        if setup.pairing().is_some() {
            "yes"
        } else {
            "no"
        },
        setup
            .service
            .process_id
            .map_or_else(|| "none".to_owned(), |value| value.to_string())
    );
    println!(
        "Provider {}; observed {}; retry after {}; error {}.",
        provider_state.as_str(),
        setup
            .service
            .provider_state_at
            .as_ref()
            .map_or("never", RadioTimestamp::as_str),
        setup
            .service
            .provider_retry_after_seconds
            .map_or_else(|| "none".to_owned(), |seconds| format!("{seconds}s")),
        setup.service.last_error_code.as_deref().unwrap_or("none")
    );
    if let Some(core) = state {
        let binding = core.binding();
        println!(
            "Binding {}; project {}; environment {}; app-server generation {}.",
            binding.binding_id,
            binding.target.project_id,
            binding.target.environment_id,
            binding.target.app_server_process_generation
        );
        println!(
            "Admission {}; enforcement {}; reconciliation {} at {}; Codex {}; queued {}/{}; pending delivery {}.",
            if core.workload_admission_open() {
                "open"
            } else {
                "closed"
            },
            if core.enforcement_healthy() {
                "healthy"
            } else {
                "unhealthy"
            },
            if core.reconciliation_gap() {
                "degraded-gap"
            } else if core.last_reconciled_at().is_some() {
                "complete"
            } else {
                "pending"
            },
            core.last_reconciled_at()
                .map_or("never", RadioTimestamp::as_str),
            if core.active_turn().is_some() {
                "active"
            } else {
                "idle"
            },
            core.queued_job_ids().count(),
            spacesuit_radio::MAX_QUEUED_JOBS,
            core.pending_outbound().count()
        );
    } else {
        println!("Radio has no local binding yet.");
    }
    Ok(())
}

fn radio_service_lifecycle(
    setup: &RadioHostConfiguration,
    observed_at: &RadioTimestamp,
) -> &'static str {
    if setup.service.panic_locked {
        "panic-locked"
    } else if !setup.enabled {
        "disabled"
    } else if setup.service_healthy(observed_at) {
        "running"
    } else if setup.service.desired_running && setup.service.heartbeat_at.is_none() {
        "starting"
    } else if setup.service.desired_running {
        "unhealthy"
    } else {
        "stopped"
    }
}

fn provider_health_state(
    setup: &RadioHostConfiguration,
    observed_at: &RadioTimestamp,
    reconciliation_gap: bool,
) -> ProviderHealthState {
    if !setup.enabled || setup.service.panic_locked {
        ProviderHealthState::Disabled
    } else if setup.service.provider_state == ProviderHealthState::Unauthorized {
        ProviderHealthState::Unauthorized
    } else if reconciliation_gap {
        ProviderHealthState::DegradedGap
    } else if !setup.service.desired_running {
        ProviderHealthState::Offline
    } else if setup.service.process_id.is_none() {
        ProviderHealthState::Connecting
    } else if !setup.service_healthy(observed_at) {
        ProviderHealthState::Offline
    } else if setup.service.provider_state == ProviderHealthState::Disabled {
        ProviderHealthState::Connecting
    } else {
        setup.service.provider_state
    }
}

fn enabled_setup(store: &RadioSetupStore) -> Result<RadioHostConfiguration, RadioError> {
    let setup = store.read()?.ok_or_else(|| {
        RadioError::new(RadioErrorCode::InvalidState, false, "Radio is not enabled")
    })?;
    require_enabled_setup(&setup)?;
    Ok(setup)
}

fn require_enabled_setup(setup: &RadioHostConfiguration) -> Result<(), RadioError> {
    if !setup.enabled || setup.service.panic_locked {
        return Err(RadioError::new(
            RadioErrorCode::Disabled,
            false,
            "Radio is disabled or panic-locked",
        ));
    }
    Ok(())
}

fn current_timestamp() -> Result<RadioTimestamp, RadioError> {
    RadioTimestamp::new(jiff::Timestamp::now().to_string())
}

fn current_executable() -> Result<std::path::PathBuf, RadioError> {
    std::env::current_exe().map_err(|_| {
        RadioError::new(
            RadioErrorCode::Storage,
            true,
            "Radio executable path is unavailable",
        )
    })
}

fn apply_login_autostart_change(current: bool, requested: bool) -> Result<(), RadioError> {
    if current == requested {
        return Ok(());
    }
    let executable = current_executable()?;
    if requested {
        radio_autostart::install(&executable)
    } else {
        radio_autostart::remove(&executable)
    }
}

fn rollback_initial_autostart(enabled: bool) {
    if enabled && let Ok(executable) = current_executable() {
        let _ = radio_autostart::remove(&executable);
    }
}

fn radio_root() -> Result<std::path::PathBuf, RadioError> {
    dirs::data_local_dir()
        .map(|root| root.join("spacesuit").join("radio"))
        .ok_or_else(|| {
            RadioError::new(
                RadioErrorCode::Storage,
                false,
                "native user data directory is unavailable",
            )
        })
}

fn remove_controller_root(
    radio_root: &std::path::Path,
    controller_root: &std::path::Path,
) -> Result<(), RadioError> {
    if !radio_root.is_absolute()
        || controller_root != radio_root.join("controller")
        || controller_root.parent() != Some(radio_root)
    {
        return Err(RadioError::new(
            RadioErrorCode::Storage,
            false,
            "Radio controller cleanup target is not exact",
        ));
    }
    let metadata = fs::symlink_metadata(controller_root).map_err(|_| {
        RadioError::new(
            RadioErrorCode::Storage,
            true,
            "Radio controller state could not be inspected",
        )
    })?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(RadioError::new(
            RadioErrorCode::Integrity,
            false,
            "Radio controller state is not an owned regular directory",
        ));
    }
    fs::remove_dir_all(controller_root).map_err(|_| {
        RadioError::new(
            RadioErrorCode::Storage,
            true,
            "Radio controller state could not be removed",
        )
    })
}

#[cfg(test)]
mod tests {
    use std::{collections::VecDeque, time::Duration};

    use clap::Parser as _;
    use spacesuit_core::{configuration::ConfiguredSecretValue, host_control::HostControlError};
    use spacesuit_radio::{
        ProviderHealthState, RadioError, RadioErrorCode, RadioHostConfiguration, RadioId,
        RadioTimestamp,
    };

    use super::{
        ProviderRetryBackoff, map_radio_restore_error, provider_health_state,
        radio_service_lifecycle, resolve_configured_secret, retry_provider_connect,
    };
    use crate::commands::{Cli, Command, CommandError};

    #[test]
    fn radio_restore_distinguishes_provider_outage_from_plan_drift() {
        let unavailable = map_radio_restore_error(HostControlError::backend_failure(true).into());
        let CommandError::Radio(unavailable) = unavailable else {
            panic!("backend failure must map to a Radio error");
        };
        assert_eq!(unavailable.code, RadioErrorCode::ProviderUnavailable);
        assert!(unavailable.retryable);

        let drift =
            map_radio_restore_error(HostControlError::invalid("changed accepted state").into());
        let CommandError::Radio(drift) = drift else {
            panic!("accepted-state mismatch must map to a Radio error");
        };
        assert_eq!(drift.code, RadioErrorCode::PlanDrift);
        assert!(!drift.retryable);
    }

    #[test]
    fn enable_requires_explicit_handles_and_disclosure() {
        let cli = Cli::try_parse_from([
            "spacesuit",
            "radio",
            "enable",
            "--app-credential-handle-id",
            "app-handle",
            "--bot-credential-handle-id",
            "bot-handle",
            "--disclosure-version",
            spacesuit_radio::SLACK_DISCLOSURE_VERSION,
        ])
        .unwrap();
        assert!(matches!(cli.command, Some(Command::Radio(_))));
        assert!(Cli::try_parse_from(["spacesuit", "radio", "enable"]).is_err());
        assert!(
            Cli::try_parse_from([
                "spacesuit",
                "radio",
                "pair-confirm",
                "--pairing-intent-id",
                "pair-intent-1",
            ])
            .is_ok()
        );
        assert!(
            Cli::try_parse_from([
                "spacesuit",
                "radio",
                "bind",
                "--pairing-id",
                "pairing-1",
                "--binding-id",
                "project-main",
            ])
            .is_ok()
        );
        assert!(
            Cli::try_parse_from([
                "spacesuit",
                "radio",
                "unbind",
                "--binding-id",
                "project-main",
            ])
            .is_ok()
        );
        assert!(Cli::try_parse_from(["spacesuit", "radio", "uninstall", "preview"]).is_ok());
        assert!(
            Cli::try_parse_from([
                "spacesuit",
                "radio",
                "uninstall",
                "apply",
                "--authorization",
                "radio-uninstall:abc",
            ])
            .is_ok()
        );
        assert!(Cli::try_parse_from(["spacesuit", "radio", "uninstall", "apply"]).is_err());
    }

    #[test]
    fn literal_radio_secret_resolution_is_noninteractive() {
        let value = "xapp-test-credential-value".to_owned();
        assert_eq!(
            resolve_configured_secret(&ConfiguredSecretValue::Literal(value.clone())).unwrap(),
            value
        );
    }

    #[test]
    fn status_lifecycle_uses_observed_service_health() {
        let id = |value| RadioId::new(value).unwrap();
        let mut setup = RadioHostConfiguration::enabled(
            id("app-handle"),
            id("bot-handle"),
            spacesuit_radio::SLACK_DISCLOSURE_VERSION,
        )
        .unwrap();
        let now = RadioTimestamp::new("2026-08-24T08:00:00Z").unwrap();
        assert_eq!(radio_service_lifecycle(&setup, &now), "stopped");
        let generation = setup.request_start().unwrap();
        assert_eq!(radio_service_lifecycle(&setup, &now), "starting");
        setup
            .record_service_process(generation, 42, now.clone())
            .unwrap();
        assert_eq!(radio_service_lifecycle(&setup, &now), "running");
        let stale = RadioTimestamp::new("2026-08-24T08:00:07Z").unwrap();
        assert_eq!(radio_service_lifecycle(&setup, &stale), "unhealthy");
    }

    #[test]
    fn provider_retry_backoff_is_exponential_jittered_and_bounded() {
        let mut backoff = ProviderRetryBackoff::default();
        let maximum_sample = u16::MAX;
        let delays: Vec<_> = (0..7)
            .map(|_| backoff.next_delay_with_sample(None, maximum_sample))
            .collect();
        assert_eq!(delays, [1, 2, 4, 8, 16, 30, 30].map(Duration::from_secs));

        backoff.reset();
        assert_eq!(
            backoff.next_delay_with_sample(None, 0),
            Duration::from_millis(750)
        );
        assert_eq!(
            backoff.next_delay_with_sample(None, 0),
            Duration::from_millis(1_500)
        );
    }

    #[test]
    fn provider_retry_guidance_is_a_minimum_and_reset_restarts_backoff() {
        let error = RadioError::new(
            RadioErrorCode::ProviderRateLimit,
            true,
            "provider rate limit",
        )
        .with_retry_after_seconds(17);
        let mut backoff = ProviderRetryBackoff::default();
        assert_eq!(
            backoff.next_delay_with_sample(Some(&error), 0),
            Duration::from_secs(17)
        );
        let _ = backoff.next_delay_with_sample(None, u16::MAX);
        backoff.reset();
        assert_eq!(
            backoff.next_delay_with_sample(None, u16::MAX),
            Duration::from_secs(1)
        );
    }

    #[test]
    fn initial_provider_connection_retries_transient_failures_and_surfaces_state() {
        let mut attempts = VecDeque::from([
            Err(RadioError::new(
                RadioErrorCode::ProviderUnavailable,
                true,
                "provider unavailable",
            )),
            Err(RadioError::new(
                RadioErrorCode::ProviderRateLimit,
                true,
                "provider rate limit",
            )
            .with_retry_after_seconds(17)),
            Ok(42_u8),
        ]);
        let mut observed = Vec::new();
        let mut waits = Vec::new();
        let connected = retry_provider_connect(
            || attempts.pop_front().expect("bounded connection attempt"),
            |state, error| {
                observed.push((state, error.map(|value| value.code)));
                Ok(())
            },
            |delay| {
                waits.push(delay);
                Ok(true)
            },
        )
        .unwrap();

        assert_eq!(connected, Some(42));
        assert_eq!(
            observed,
            [
                (ProviderHealthState::Connecting, None),
                (
                    ProviderHealthState::Offline,
                    Some(RadioErrorCode::ProviderUnavailable)
                ),
                (ProviderHealthState::Connecting, None),
                (
                    ProviderHealthState::RateLimited,
                    Some(RadioErrorCode::ProviderRateLimit)
                ),
                (ProviderHealthState::Connecting, None),
            ]
        );
        assert!((Duration::from_millis(750)..=Duration::from_secs(1)).contains(&waits[0]));
        assert_eq!(waits[1], Duration::from_secs(17));
    }

    #[test]
    fn initial_provider_connection_does_not_retry_unauthorized_credentials() {
        let mut observed = Vec::new();
        let error = retry_provider_connect(
            || {
                Err::<(), _>(RadioError::new(
                    RadioErrorCode::ProviderUnauthorized,
                    false,
                    "provider unauthorized",
                ))
            },
            |state, error| {
                observed.push((state, error.map(|value| value.code)));
                Ok(())
            },
            |_| panic!("unauthorized connection must not wait or retry"),
        )
        .unwrap_err();

        assert_eq!(error.code, RadioErrorCode::ProviderUnauthorized);
        assert_eq!(
            observed,
            [
                (ProviderHealthState::Connecting, None),
                (
                    ProviderHealthState::Unauthorized,
                    Some(RadioErrorCode::ProviderUnauthorized)
                ),
            ]
        );
    }

    #[test]
    fn provider_health_derives_disabled_gap_and_stale_offline_states() {
        let id = |value| RadioId::new(value).unwrap();
        let mut setup = RadioHostConfiguration::enabled(
            id("app-handle"),
            id("bot-handle"),
            spacesuit_radio::SLACK_DISCLOSURE_VERSION,
        )
        .unwrap();
        let now = RadioTimestamp::new("2026-08-24T08:00:00Z").unwrap();
        assert_eq!(
            provider_health_state(&setup, &now, false),
            ProviderHealthState::Offline
        );

        let generation = setup.request_start().unwrap();
        setup
            .record_service_process(generation, 42, now.clone())
            .unwrap();
        setup
            .record_provider_health(
                generation,
                42,
                ProviderHealthState::Online,
                now.clone(),
                None,
                None,
            )
            .unwrap();
        assert_eq!(
            provider_health_state(&setup, &now, true),
            ProviderHealthState::DegradedGap
        );
        let stale = RadioTimestamp::new("2026-08-24T08:00:07Z").unwrap();
        assert_eq!(
            provider_health_state(&setup, &stale, false),
            ProviderHealthState::Offline
        );
        setup.disable().unwrap();
        assert_eq!(
            provider_health_state(&setup, &now, false),
            ProviderHealthState::Disabled
        );
    }
}
