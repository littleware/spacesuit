use std::{
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Command as ProcessCommand, Stdio},
    thread,
    time::{Duration, Instant},
};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use clap::Args;
use getrandom::getrandom;
use serde::{Deserialize, Serialize};
use spacesuit_core::{
    configuration::{ConfigurationDocument, Digest, ProjectConfigurationOverrides, ProviderKind},
    environment::EnvironmentInstanceId,
    host_control::{
        AdmissionObservation, EnforcementState, HostControlError, ObservationLoss, WorkloadGate,
    },
    operations::{
        EnvironmentStateRecord, LifecycleState, MAX_CONTRACT_RECORD_BYTES, OperationsStore,
    },
    projections::{AuthenticationCapture, SourceVersion},
};
use spacesuit_provider_docker::{
    AppServerProcess, CodexRuntimeIdentity, DockerFoundationProvider, DockerNetworkAdmissionRecord,
    DockerResourceSet,
};
use spacesuit_runtime::RemoteTunnel;

use crate::commands::{CommandError, extensions::operations, runtime};

use super::launch::RemoteLifecycleLaunchStatus;
use super::{
    PreparedProject, ProjectOverrideArguments, RadioLaunchStatus, SessionArguments,
    activate_prepared_project, desktop_ssh, prepare_project,
};

// Persist the complete admitted binding and retain it across observation loss.
const CONTROLLER_CONTRACT_VERSION: &str = "1.11.0";
const MAX_REQUEST_BYTES: usize = 4 * 1024;
const CONTROLLER_START_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const CONTROL_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Clone, Debug, Eq, PartialEq, Args)]
pub(crate) struct NetworkControllerCommand {
    #[arg(long = "project", value_name = "PATH", value_parser = super::super::native_path::parse)]
    project_root: PathBuf,

    #[arg(long)]
    rebuild: bool,

    #[command(flatten)]
    overrides: ProjectOverrideArguments,

    #[command(flatten)]
    session: SessionArguments,
    #[arg(long, hide = true, value_parser = crate::commands::fresh::parse_id)]
    fresh_operation: Option<spacesuit_core::host_control::Id>,
}

impl NetworkControllerCommand {
    pub(crate) fn run(self) -> Result<(), CommandError> {
        let overrides = self.overrides.resolve(&self.project_root);
        let mut prepared = prepare_project(&self.project_root, &overrides)?;
        if let Some(operation) = self.fresh_operation {
            prepared = crate::commands::fresh::FreshOperation::load(
                prepared.configuration.project_id(),
                &self.session.selected(),
                &operation,
            )?
            .prepare()?;
        }
        if !prepared.configuration.network_control_enabled() {
            return Err(HostControlError::invalid(
                "the private network controller requires default-deny network control",
            )
            .into());
        }
        run_controller(prepared, &self.session.selected(), self.rebuild)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ControllerRecord {
    contract_version: String,
    controller_release: String,
    project_root: PathBuf,
    configuration_digest: Digest,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fresh_operation: Option<spacesuit_core::host_control::Id>,
    environment_instance_id: EnvironmentInstanceId,
    environment_generation: u64,
    process_id: u32,
    control_endpoint: String,
    control_token: String,
    remote_endpoint: String,
    remote_token: String,
    resources: DockerResourceSet,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    network_admission: Option<DockerNetworkAdmissionRecord>,
    runtime: CodexRuntimeIdentity,
    app_server: AppServerProcess,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    codex_update: Option<runtime::CodexUpdateResult>,
    desktop_ssh: desktop_ssh::DesktopSshRegistration,
    radio: RadioLaunchStatus,
    remote_lifecycle: RemoteLifecycleLaunchStatus,
}

pub(crate) struct ControllerHandle {
    record: ControllerRecord,
}

impl ControllerHandle {
    pub(crate) fn provider(&self) -> Result<DockerFoundationProvider, CommandError> {
        let target = runtime::selected_docker_target()?;
        if target.fingerprint() != &self.record.resources.target_fingerprint {
            return Err(HostControlError::provider_contract_mismatch().into());
        }
        let mut provider = DockerFoundationProvider::new(target);
        provider
            .borrow_admitted_work(
                &self.record.resources,
                self.record
                    .network_admission
                    .as_ref()
                    .map(|record| &record.snapshot.context.admission_nonce_digest),
            )
            .map_err(runtime::provider_failure)?;
        Ok(provider)
    }

    pub(crate) fn resources(&self) -> &DockerResourceSet {
        &self.record.resources
    }

    pub(crate) fn runtime(&self) -> &CodexRuntimeIdentity {
        &self.record.runtime
    }

    pub(crate) fn process(&self) -> &AppServerProcess {
        &self.record.app_server
    }

    pub(crate) fn codex_update(&self) -> Option<&runtime::CodexUpdateResult> {
        self.record.codex_update.as_ref()
    }

    pub(crate) fn environment_instance_id(&self) -> &EnvironmentInstanceId {
        &self.record.environment_instance_id
    }

    pub(crate) const fn environment_generation(&self) -> u64 {
        self.record.environment_generation
    }

    pub(crate) fn desktop_ssh(&self) -> &desktop_ssh::DesktopSshRegistration {
        &self.record.desktop_ssh
    }

    pub(crate) fn radio_status(&self) -> &RadioLaunchStatus {
        &self.record.radio
    }

    pub(crate) fn remote_lifecycle_status(&self) -> &RemoteLifecycleLaunchStatus {
        &self.record.remote_lifecycle
    }

    pub(crate) fn remote_endpoint(&self) -> &str {
        &self.record.remote_endpoint
    }

    pub(crate) fn remote_token(&self) -> &str {
        &self.record.remote_token
    }

    pub(crate) fn refresh_authentication(
        &self,
        state_digest: Digest,
        source_version: Option<SourceVersion>,
    ) -> Result<serde_json::Value, CommandError> {
        let response = send_control_response(&self.record.control_endpoint, ControlRequest {
            token: self.record.control_token.clone(),
            action: ControlAction::RefreshAuthentication { state_digest, source_version },
        }).map_err(|_| HostControlError::invalid(
            "authentication refresh did not complete; run spacesuit launch for the selected session and retry",
        ))?;
        response
            .authentication_refresh
            .ok_or_else(|| HostControlError::provider_contract_mismatch().into())
    }

    pub(crate) fn record_native_client(&self, release: &str) -> Result<(), CommandError> {
        send_control(
            &self.record,
            ControlRequest {
                token: self.record.control_token.clone(),
                action: ControlAction::RecordNativeClient {
                    release: release.to_owned(),
                },
            },
        )
    }

    pub(crate) fn record_remote_pairing_offer(&self) -> Result<(), CommandError> {
        send_control(
            &self.record,
            ControlRequest {
                token: self.record.control_token.clone(),
                action: ControlAction::RecordRemotePairingOffer,
            },
        )
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ControlRequest {
    token: String,
    action: ControlAction,
}

#[derive(Deserialize, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum ControlAction {
    CheckProjectionSources,
    ReconcileRadio {},
    Health,
    Shutdown,
    RecordNativeClient {
        release: String,
    },
    RecordRemotePairingOffer,
    RefreshAuthentication {
        state_digest: Digest,
        source_version: Option<SourceVersion>,
    },
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ControlResponse {
    ok: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    environment_busy: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    projection_sources_match: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    authentication_refresh: Option<serde_json::Value>,
}

struct ControllerPaths {
    root: PathBuf,
    record: PathBuf,
    lock: PathBuf,
}

/// Read the existing owner record and publish only its typed, non-secret
/// admission facts. Explicit ID selection works without a project checkout.
pub(crate) fn enforcement_observation(
    state: &EnvironmentStateRecord,
) -> Result<Option<EnforcementState>, CommandError> {
    let store = OperationsStore::for_current_user()?;
    let Some(operation) = runtime::prior_docker_operation_record(&store, Some(state))? else {
        return Ok(None);
    };
    if operation.resources().network_access
        != spacesuit_provider_docker::DockerNetworkAccess::Isolated
    {
        return Ok(None);
    }
    if let Some(recovery) = operation.recovery_enforcement(state.lifecycle, &state.updated_at)? {
        return Ok(Some(recovery));
    }
    let selected =
        selected_controller_record(operation.resources(), operation.environment_generation())?;
    let Some((path, record)) = selected.filter(|(_, record)| {
        record.network_admission.as_ref().is_some_and(|admission| {
            Some(&admission.snapshot.context.plan_fingerprint) == state.plan_fingerprint.as_ref()
        })
    }) else {
        return if state.lifecycle == LifecycleState::Ready {
            Err(HostControlError::invalid(
                "enforcement observation is unavailable: the admitted Controller record is missing",
            )
            .into())
        } else {
            Ok(None)
        };
    };
    let responding = exchange_control_with_timeout(
        &record.control_endpoint,
        &ControlRequest {
            token: record.control_token.clone(),
            action: ControlAction::Health,
        },
        Duration::from_millis(250),
    )
    .is_ok_and(|response| response.ok);
    let current = read_record(&path)?
        .filter(|current| {
            current.process_id == record.process_id
                && current.control_token == record.control_token
                && current.resources == record.resources
        })
        .unwrap_or(record);
    let mut admission = current
        .network_admission
        .ok_or_else(HostControlError::provider_contract_mismatch)?;
    if !responding
        && matches!(
            admission.snapshot.observation,
            AdmissionObservation::Healthy | AdmissionObservation::Degraded(_)
        )
    {
        admission.snapshot.observation =
            AdmissionObservation::Degraded(ObservationLoss::ControllerUnavailable);
        admission.snapshot.observed_at = spacesuit_core::operations::current_timestamp();
    }
    EnforcementState::from_admission(
        &admission.snapshot,
        ProviderKind::Docker,
        &state.environment_id,
        &admission.policy.input.governed_origins,
    )
    .map_err(Into::into)
}

fn selected_controller_record(
    resources: &DockerResourceSet,
    environment_generation: u64,
) -> Result<Option<(PathBuf, ControllerRecord)>, CommandError> {
    let entries = match fs::read_dir(controller_root()?) {
        Ok(entries) => Some(entries),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return Err(HostControlError::backend_failure(true).into()),
    };
    let mut selected = None;
    for entry in entries.into_iter().flatten() {
        let path = entry
            .map_err(|_| HostControlError::backend_failure(true))?
            .path();
        if path.extension().is_none_or(|extension| extension != "json") {
            continue;
        }
        let Some(bytes) = read_record_bytes(&path)? else {
            continue;
        };
        let Some(record) = decode_selected_record(
            &bytes,
            resources.owner_id.as_str(),
            resources.environment_id.as_str(),
        )?
        else {
            continue;
        };
        if record.contract_version != CONTROLLER_CONTRACT_VERSION
            || record.resources.compute_instance_id != resources.compute_instance_id
            || record.resources.container_ownership != resources.container_ownership
            || record.resources.target_fingerprint != resources.target_fingerprint
            || record.environment_generation != environment_generation
        {
            continue;
        }
        if selected.replace((path, record)).is_some() {
            return Err(HostControlError::invalid(
                "the selected environment has competing Controller owners",
            )
            .into());
        }
    }
    Ok(selected)
}

/// The caller holds the environment mutation lock and has completed its owned
/// deletion. Retire only the corresponding observer after fresh absence proof.
pub(crate) fn unregister_removed(
    resources: &DockerResourceSet,
    environment_generation: u64,
) -> Result<(), CommandError> {
    if resources.network_access != spacesuit_provider_docker::DockerNetworkAccess::Isolated {
        return Ok(());
    }
    let Some((path, record)) = selected_controller_record(resources, environment_generation)?
    else {
        return Ok(());
    };
    let target = runtime::selected_docker_target()?;
    if target.fingerprint() != &resources.target_fingerprint {
        return Err(HostControlError::provider_contract_mismatch().into());
    }
    let mut provider = DockerFoundationProvider::new(target);
    let mut absent = provider
        .primary_container_absent(&record.resources)
        .map_err(runtime::provider_failure)?;
    if let Some(engine) = &record.resources.private_engine {
        let id = record
            .network_admission
            .as_ref()
            .and_then(|admission| admission.private_engine_instance_id.as_ref())
            .ok_or_else(HostControlError::provider_contract_mismatch)?;
        absent &= provider
            .container_identity_absent(id, &engine.container_name)
            .map_err(runtime::provider_failure)?;
    }
    if !absent {
        return Err(HostControlError::invalid(
            "the removed environment's compute absence cannot be verified",
        )
        .into());
    }
    let shutdown_accepted = send_control(
        &record,
        ControlRequest {
            token: record.control_token.clone(),
            action: ControlAction::Shutdown,
        },
    )
    .is_ok();
    if shutdown_accepted {
        wait_for_record_removal(&path, Duration::from_secs(5));
    }
    if read_record(&path)?.is_some() {
        let _retired_listener = retired_listener(&record)?;
        remove_owned_record(&path, &record);
        if read_record(&path)?.is_some() {
            return Err(HostControlError::backend_failure(true).into());
        }
    }
    Ok(())
}

pub(crate) fn existing(
    prepared: &PreparedProject,
    environment_instance: &EnvironmentInstanceId,
) -> Result<ControllerHandle, CommandError> {
    let paths = controller_paths(&prepared.canonical_root, environment_instance)?;
    let record = read_record(&paths.record)?
        .filter(|record| record_matches(record, prepared, environment_instance))
        .ok_or_else(|| {
            HostControlError::invalid(
                "the selected strong-network session requires a current controller; run spacesuit launch for this session first",
            )
        })?;
    send_control(
        &record,
        ControlRequest {
            token: record.control_token.clone(),
            action: ControlAction::Health,
        },
    )?;
    Ok(ControllerHandle { record })
}

pub(crate) fn ensure(
    prepared: &PreparedProject,
    overrides: &ProjectConfigurationOverrides,
    environment_instance: &EnvironmentInstanceId,
    rebuild: bool,
) -> Result<ControllerHandle, CommandError> {
    let paths = controller_paths(&prepared.canonical_root, environment_instance)?;
    ensure_private_directory(&paths.root)?;
    let _lock = acquire_lock(&paths.lock)?;

    if let Some(record) = read_record(&paths.record)? {
        let responding = send_control(
            &record,
            ControlRequest {
                token: record.control_token.clone(),
                action: ControlAction::Health,
            },
        )
        .is_ok();
        if !responding {
            if rebuild
                || !record_matches(&record, prepared, environment_instance)
                || record.network_admission.is_none()
            {
                return Err(HostControlError::invalid(
                    "the admitted session's Controller is unavailable; restore its unchanged configuration before starting a replacement",
                ).into());
            }
            // Keep the original binding and control capabilities. The child
            // resumes this record with new authority closed. A fully stopped
            // boot instead needs a fresh admission, after retiring its owner.
            retire_stopped_controller(&record, &paths.record)?;
        } else {
            if !rebuild
                && record_matches(&record, prepared, environment_instance)
                && prepared.fresh.as_ref().is_some_and(|fresh| {
                    record.fresh_operation.as_ref() == Some(&fresh.claim.operation_id)
                })
            {
                let deadline = Instant::now() + CONTROLLER_START_TIMEOUT;
                while Instant::now() < deadline {
                    let current = read_record(&paths.record)?
                        .filter(|current| record_matches(current, prepared, environment_instance))
                        .ok_or_else(|| HostControlError::backend_failure(true))?;
                    if fresh_registration_ready(&current, prepared)
                        && send_control(
                            &current,
                            ControlRequest {
                                token: current.control_token.clone(),
                                action: ControlAction::Health,
                            },
                        )
                        .is_ok()
                    {
                        return reconcile_cached_radio(current, &paths.record, prepared);
                    }
                    thread::sleep(Duration::from_millis(100));
                }
                return Err(HostControlError::backend_failure(true).into());
            }
            if !rebuild
                && record_matches(&record, prepared, environment_instance)
                && fresh_registration_ready(&record, prepared)
                && send_control(
                    &record,
                    ControlRequest {
                        token: record.control_token.clone(),
                        action: ControlAction::Health,
                    },
                )
                .is_ok()
            {
                let response = send_control_response(
                    &record.control_endpoint,
                    ControlRequest {
                        token: record.control_token.clone(),
                        action: ControlAction::CheckProjectionSources,
                    },
                )?;
                if response.projection_sources_match == Some(true) {
                    return reconcile_cached_radio(record, &paths.record, prepared);
                }
            }
            // A freshly observed ordinary stop may retire the Controller
            // immediately after the projection check responds.
            if read_record(&paths.record)?.is_some() {
                let _ = send_control(
                    &record,
                    ControlRequest {
                        token: record.control_token.clone(),
                        action: ControlAction::Shutdown,
                    },
                );
            }
            wait_for_record_removal(&paths.record, Duration::from_secs(5));
            if let Some(current) = read_record(&paths.record)? {
                if current.process_id != record.process_id
                    || current.control_token != record.control_token
                {
                    return Err(HostControlError::destructive_refused().into());
                }
                retire_stopped_controller(&current, &paths.record)?;
                if read_record(&paths.record)?.is_some() {
                    return Err(HostControlError::backend_failure(true).into());
                }
            }
        }
    }

    let mut child = spawn_controller(
        &prepared.canonical_root,
        overrides,
        environment_instance,
        rebuild,
        prepared
            .fresh
            .as_ref()
            .map(|fresh| &fresh.claim.operation_id),
    )?;
    let deadline = Instant::now() + CONTROLLER_START_TIMEOUT;
    while Instant::now() < deadline {
        if let Some(record) = read_record(&paths.record)?
            && record_matches(&record, prepared, environment_instance)
            && fresh_registration_ready(&record, prepared)
            && send_control(
                &record,
                ControlRequest {
                    token: record.control_token.clone(),
                    action: ControlAction::Health,
                },
            )
            .is_ok()
        {
            return Ok(ControllerHandle { record });
        }
        if child
            .try_wait()
            .map_err(|_| HostControlError::backend_failure(true))?
            .is_some()
        {
            return Err(HostControlError::backend_failure(false).into());
        }
        thread::sleep(Duration::from_millis(100));
    }
    Err(HostControlError::backend_failure(true).into())
}

fn retire_stopped_controller(record: &ControllerRecord, path: &Path) -> Result<(), CommandError> {
    let admission = record
        .network_admission
        .as_ref()
        .ok_or_else(HostControlError::provider_contract_mismatch)?;
    if admission.snapshot.observation == AdmissionObservation::Revoked {
        let complete = admission
            .snapshot
            .quiescence
            .as_ref()
            .is_some_and(|quiescence| {
                quiescence.cutoff_program_digest.is_some()
                    && quiescence.proof.is_contained()
                    && quiescence.proof.validate_for(&quiescence.request).is_ok()
            });
        if !complete {
            return Err(HostControlError::invalid(
                "network shutdown verification incomplete; traffic cutoff and complete compute halt must both be verified before a fresh launch",
            ).into());
        }
    }
    let target = runtime::selected_docker_target()?;
    if target.fingerprint() != &record.resources.target_fingerprint {
        return Err(HostControlError::provider_contract_mismatch().into());
    }
    let stopped = DockerFoundationProvider::new(target)
        .admitted_boot_is_stopped(&record.resources, admission)
        .is_ok_and(|stopped| stopped);
    if !stopped {
        return if matches!(
            admission.snapshot.observation,
            AdmissionObservation::Stopped | AdmissionObservation::Revoked
        ) {
            Err(HostControlError::invalid(
                "the admitted compute's complete halt cannot currently be verified",
            )
            .into())
        } else {
            Ok(())
        };
    }
    let _retired_listener = retired_listener(record)?;
    runtime::persist_admitted_stop(
        &OperationsStore::for_current_user()?,
        &record.resources,
        admission,
        record.environment_generation,
    )?;
    remove_owned_record(path, record);
    if read_record(path)?.is_some() {
        return Err(HostControlError::backend_failure(true).into());
    }
    Ok(())
}

fn retired_listener(record: &ControllerRecord) -> Result<TcpListener, CommandError> {
    let endpoint = record
        .control_endpoint
        .parse::<SocketAddr>()
        .ok()
        .filter(|endpoint| endpoint.ip().is_loopback() && endpoint.port() != 0)
        .ok_or_else(HostControlError::provider_contract_mismatch)?;
    // The owner retains its listener through its final record write. Taking
    // that address prevents an exiting owner from overwriting a new boot.
    TcpListener::bind(endpoint).map_err(|_| {
        HostControlError::backend_rejected("the prior Controller is still finishing its shutdown")
            .into()
    })
}

fn reconcile_cached_radio(
    mut record: ControllerRecord,
    record_path: &Path,
    prepared: &PreparedProject,
) -> Result<ControllerHandle, CommandError> {
    if prepared.configuration.radio_enabled() {
        send_control(
            &record,
            ControlRequest {
                token: record.control_token.clone(),
                action: ControlAction::ReconcileRadio {},
            },
        )?;
        record = read_record(record_path)?
            .filter(|current| {
                record_matches(current, prepared, &record.environment_instance_id)
                    && current.process_id == record.process_id
                    && current.control_token == record.control_token
            })
            .ok_or_else(|| HostControlError::backend_failure(false))?;
    }
    Ok(ControllerHandle { record })
}

fn run_controller(
    prepared: PreparedProject,
    environment_instance: &EnvironmentInstanceId,
    rebuild: bool,
) -> Result<(), CommandError> {
    let paths = controller_paths(&prepared.canonical_root, environment_instance)?;
    ensure_private_directory(&paths.root)?;
    let retained = read_record(&paths.record)?;
    if retained
        .as_ref()
        .is_some_and(|record| rebuild || !record_matches(record, &prepared, environment_instance))
    {
        return Err(HostControlError::provider_contract_mismatch().into());
    }
    // Binding before resuming effects also refuses a second owner when the
    // original Controller is still alive but temporarily unresponsive.
    let control_address = match &retained {
        Some(record) => record
            .control_endpoint
            .parse::<SocketAddr>()
            .ok()
            .filter(|address| address.ip().is_loopback() && address.port() != 0)
            .ok_or_else(HostControlError::provider_contract_mismatch)?,
        None => SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0).into(),
    };
    let listener =
        TcpListener::bind(control_address).map_err(|_| HostControlError::backend_failure(true))?;
    listener
        .set_nonblocking(true)
        .map_err(|_| HostControlError::backend_failure(true))?;
    let configuration_digest = prepared.configuration.configuration_digest().clone();
    let canonical_root = prepared.canonical_root.clone();
    let fresh_operation = prepared
        .fresh
        .as_ref()
        .map(|fresh| fresh.claim.operation_id.clone());
    let configuration = prepared.configuration.clone();
    let mut launched = match &retained {
        Some(record) => super::LaunchedProject {
            active: runtime::resume_network_environment(
                &configuration,
                &record.resources,
                record.environment_generation,
                record
                    .network_admission
                    .as_ref()
                    .ok_or_else(HostControlError::provider_contract_mismatch)?,
                &record.runtime,
                &record.app_server,
            )?,
            runtime: record.runtime.clone(),
            process: record.app_server.clone(),
            desktop_ssh: record.desktop_ssh.clone(),
            radio: record.radio.clone(),
            remote_lifecycle: record.remote_lifecycle.clone(),
        },
        None => activate_prepared_project(prepared, environment_instance, rebuild)?,
    };
    let resources = launched.active.resources.clone();
    let network_admission = launched
        .active
        .provider
        .network_admission_record(&resources)
        .map_err(runtime::provider_failure)?;
    let tunnel = match &retained {
        Some(record) => RemoteTunnel::resume(
            launched.active.take_session_provider(),
            launched.active.resources.clone(),
            launched.process.clone(),
            canonical_root.clone(),
            &record.remote_endpoint,
            &record.remote_token,
        )?,
        None => RemoteTunnel::start(
            launched.active.take_session_provider(),
            launched.active.resources.clone(),
            launched.process.clone(),
            canonical_root.clone(),
        )?,
    };
    let control_endpoint = listener
        .local_addr()
        .map_err(|_| HostControlError::backend_failure(true))?
        .to_string();
    let control_token = match &retained {
        Some(record) => record.control_token.clone(),
        None => generate_token()?,
    };
    let codex_update = retained
        .as_ref()
        .and_then(|record| record.codex_update.clone())
        .or_else(|| launched.active.codex_update_result().cloned());
    let mut record = ControllerRecord {
        contract_version: CONTROLLER_CONTRACT_VERSION.to_owned(),
        controller_release: env!("CARGO_PKG_VERSION").to_owned(),
        project_root: canonical_root,
        configuration_digest,
        fresh_operation,
        environment_instance_id: launched.active.environment_instance_id().clone(),
        environment_generation: launched.active.environment_generation(),
        process_id: std::process::id(),
        control_endpoint,
        control_token,
        remote_endpoint: tunnel.endpoint().to_owned(),
        remote_token: tunnel.auth_token().to_owned(),
        resources: launched.active.resources.clone(),
        network_admission,
        runtime: launched.runtime.clone(),
        app_server: launched.process.clone(),
        codex_update,
        desktop_ssh: launched.desktop_ssh.clone(),
        radio: launched.radio.clone(),
        remote_lifecycle: launched.remote_lifecycle.clone(),
    };
    write_record(&paths.record, &record)?;

    let outcome = controller_loop(
        &listener,
        &mut record,
        &paths.record,
        &mut launched,
        &tunnel,
        &configuration,
    );
    drop(tunnel);
    if outcome.is_ok() {
        remove_owned_record(&paths.record, &record);
    } else {
        if let Some(permit) = launched.active.network_admission_permit() {
            permit.observation_lost(ObservationLoss::ControllerUnavailable);
        }
        persist_network_observation(&mut record, &paths.record, &launched.active)?;
    }
    outcome
}

fn controller_loop(
    listener: &TcpListener,
    record: &mut ControllerRecord,
    record_path: &Path,
    launched: &mut super::LaunchedProject,
    tunnel: &RemoteTunnel,
    configuration: &ConfigurationDocument,
) -> Result<(), CommandError> {
    let mut next_registration = Instant::now();
    let mut next_service_recovery = Instant::now();
    loop {
        persist_network_observation(record, record_path, &launched.active)?;
        if launched
            .active
            .network_admission_permit()
            .is_some_and(|permit| permit.observation() == AdmissionObservation::Stopped)
        {
            launched.active.record_admitted_stop(
                record
                    .network_admission
                    .as_ref()
                    .ok_or_else(HostControlError::provider_contract_mismatch)?,
            )?;
            return Ok(());
        }
        if !launched.active.admitted_work_is_allowed() || tunnel.check_health().is_err() {
            return Err(HostControlError::backend_failure(true).into());
        }
        if Instant::now() >= next_service_recovery {
            // Failure leaves the exact routes unavailable. The observer keeps
            // new authority closed until matching service and kernel checks pass.
            let _ = launched.active.recover_network_services();
            next_service_recovery = Instant::now() + Duration::from_secs(5);
        }
        if launched.active.fresh_claim().is_some()
            && Instant::now() >= next_registration
            && launched
                .active
                .network_admission_permit()
                .is_some_and(|permit| permit.allows(WorkloadGate::Authority))
        {
            let _ = launched.retry_fresh_registration()?;
            record.radio = launched.radio.clone();
            record.remote_lifecycle = launched.remote_lifecycle.clone();
            write_record(record_path, record)?;
            next_registration = Instant::now() + Duration::from_secs(5);
        }
        match listener.accept() {
            Ok((mut stream, peer)) if peer.ip().is_loopback() => {
                stream
                    .set_read_timeout(Some(CONTROL_TIMEOUT))
                    .map_err(|_| HostControlError::backend_failure(true))?;
                stream
                    .set_write_timeout(Some(CONTROL_TIMEOUT))
                    .map_err(|_| HostControlError::backend_failure(true))?;
                let request = read_control_request(&mut stream)?;
                if !constant_time_equal(request.token.as_bytes(), record.control_token.as_bytes()) {
                    continue;
                }
                if matches!(request.action, ControlAction::ReconcileRadio {}) {
                    let result = reconcile_controller_radio(
                        record,
                        record_path,
                        launched,
                        tunnel,
                        configuration,
                    );
                    let _ = write_control_result(
                        &mut stream,
                        &ControlResponse {
                            ok: result.is_ok(),
                            environment_busy: false,
                            projection_sources_match: None,
                            authentication_refresh: None,
                        },
                    );
                    continue;
                }
                if let ControlAction::RefreshAuthentication {
                    state_digest,
                    source_version,
                } = &request.action
                {
                    let result = refresh_controller_authentication(
                        record,
                        record_path,
                        launched,
                        tunnel,
                        configuration,
                        state_digest,
                        source_version.as_ref(),
                    );
                    // A caller that disconnects during refresh does not own
                    // the network admission or the other attached clients.
                    let _ = write_control_result(
                        &mut stream,
                        &ControlResponse {
                            ok: result.is_ok(),
                            environment_busy: false,
                            projection_sources_match: None,
                            authentication_refresh: result.ok(),
                        },
                    );
                    continue;
                }
                if matches!(request.action, ControlAction::CheckProjectionSources) {
                    let mut result = (|| {
                        let _environment_set = launched.active.lock_unchanged_environment()?;
                        let permit = launched.active.network_admission_permit();
                        launched
                            .active
                            .provider
                            .borrow_network_admission(&launched.active.resources, permit.as_ref())
                            .map_err(runtime::provider_failure)?;
                        launched
                            .active
                            .projection_sources_are_current(configuration, &record.project_root)
                    })();
                    if result.is_err()
                        && let Some(admission) = &record.network_admission
                        && launched
                            .active
                            .provider
                            .admitted_boot_is_stopped(&record.resources, admission)
                            .is_ok_and(|stopped| stopped)
                        && let Some(permit) = launched.active.network_admission_permit()
                        && permit.observation() != AdmissionObservation::Revoked
                    {
                        permit.boot_stopped();
                        result = Ok(false);
                    }
                    let _ = write_control_result(
                        &mut stream,
                        &ControlResponse {
                            ok: result.is_ok(),
                            environment_busy: matches!(
                                &result,
                                Err(CommandError::HostControl(error))
                                    if error.message == "environment state is being changed by another operation"
                            ),
                            projection_sources_match: result.ok(),
                            authentication_refresh: None,
                        },
                    );
                    continue;
                }
                let shutdown = matches!(request.action, ControlAction::Shutdown);
                if shutdown
                    && !launched
                        .active
                        .network_admission_permit()
                        .is_some_and(|permit| {
                            permit.allows(WorkloadGate::Authority)
                                || permit.observation() == AdmissionObservation::Stopped
                        })
                {
                    let _ = write_control_result(
                        &mut stream,
                        &ControlResponse {
                            ok: false,
                            environment_busy: false,
                            projection_sources_match: None,
                            authentication_refresh: None,
                        },
                    );
                    continue;
                }
                if matches!(request.action, ControlAction::RecordRemotePairingOffer) {
                    launched.active.mark_remote_pairing_offered()?;
                }
                if let ControlAction::RecordNativeClient { release } = &request.action {
                    validate_release(release)?;
                    let _environment_set = launched.active.lock_native_client_compatibility()?;
                    launched
                        .active
                        .record_native_client_compatibility(release, &launched.runtime)?;
                }
                // A read-only status caller may time out while a mutation
                // is finishing. Its connection does not own this Controller.
                if matches!(request.action, ControlAction::Health) {
                    let _ = write_control_response(&mut stream);
                    continue;
                }
                write_control_response(&mut stream)?;
                if shutdown {
                    return Ok(());
                }
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(50));
            }
            Err(_) => return Err(HostControlError::backend_failure(true).into()),
        }
    }
}

fn persist_network_observation(
    record: &mut ControllerRecord,
    path: &Path,
    active: &runtime::ActiveDockerEnvironment,
) -> Result<(), CommandError> {
    if let (Some(admission), Some(permit)) = (
        &mut record.network_admission,
        active.network_admission_permit(),
    ) {
        let snapshot = permit.snapshot()?;
        if admission.snapshot != snapshot {
            admission.snapshot = snapshot;
            write_record(path, record)?;
        }
    }
    Ok(())
}

fn reconcile_controller_radio(
    record: &mut ControllerRecord,
    record_path: &Path,
    launched: &mut super::LaunchedProject,
    tunnel: &RemoteTunnel,
    configuration: &ConfigurationDocument,
) -> Result<(), CommandError> {
    if !configuration.radio_enabled() {
        return Err(
            HostControlError::invalid("Radio is not configured for this controller").into(),
        );
    }
    let _environment_set = launched.active.lock_unchanged_environment()?;
    let permit = launched.active.network_admission_permit();
    if permit
        .as_ref()
        .is_some_and(|permit| !permit.allows(WorkloadGate::Authority))
    {
        // An unchanged launch may still reuse admitted work and the saved
        // Radio route. It cannot perform setup or deliver a new grant.
        if permit
            .as_ref()
            .is_some_and(|permit| permit.allows(WorkloadGate::Radio))
        {
            return Ok(());
        }
        return Err(HostControlError::invalid(
            "new control authority is unavailable while enforcement observation is degraded",
        )
        .into());
    }
    launched
        .active
        .provider
        .borrow_network_admission(&launched.active.resources, permit.as_ref())
        .map_err(runtime::provider_failure)?;
    record.radio = RadioLaunchStatus::unavailable(None);
    write_record(record_path, record)?;
    let result = (|| {
        let clients = super::launch::activate_clients(
            &mut launched.active,
            Some(configuration),
            &launched.runtime,
            Some(&record.project_root),
        )?;
        tunnel.retarget(clients.process.clone())?;
        launched.process = clients.process;
        launched.desktop_ssh = clients.desktop_ssh;
        launched.radio = clients.radio;
        launched.remote_lifecycle = clients.remote_lifecycle;
        if launched.active.fresh_registration().is_some() {
            launched.retry_fresh_registration_locked()?;
        }
        record.app_server = launched.process.clone();
        record.desktop_ssh = launched.desktop_ssh.clone();
        record.radio = launched.radio.clone();
        record.remote_lifecycle = launched.remote_lifecycle.clone();
        write_record(record_path, record)?;
        if record.radio != RadioLaunchStatus::ready() {
            return Err(HostControlError::backend_failure(false).into());
        }
        Ok(())
    })();
    if result.is_err() {
        record.app_server.running = false;
        record.radio = RadioLaunchStatus::unavailable(None);
        record.remote_lifecycle = RemoteLifecycleLaunchStatus::unavailable(None);
        let _ = write_record(record_path, record);
    }
    result
}

fn refresh_controller_authentication(
    record: &mut ControllerRecord,
    record_path: &Path,
    launched: &mut super::LaunchedProject,
    tunnel: &RemoteTunnel,
    configuration: &ConfigurationDocument,
    state_digest: &Digest,
    source_version: Option<&SourceVersion>,
) -> Result<serde_json::Value, CommandError> {
    let _environment_set = launched.active.lock_unchanged_environment()?;
    if launched
        .active
        .network_admission_permit()
        .as_ref()
        .is_some_and(|permit| !permit.allows(WorkloadGate::Credentials))
    {
        return Err(HostControlError::invalid(
            "credential delivery is unavailable while enforcement observation is degraded",
        )
        .into());
    }
    let prior = launched
        .active
        .authentication_refresh_source(configuration, Some(state_digest))?;
    let capture = operations::capture_refresh_authentication(
        configuration,
        launched.active.plan_fingerprint().clone(),
        prior,
    )?;
    let snapshot = match (capture, source_version) {
        (None, None) => None, // Live delivery uses the already selected binding.
        (Some(AuthenticationCapture::Available(snapshot)), Some(expected))
            if snapshot.source_version() == expected =>
        {
            Some(snapshot)
        }
        _ => {
            return Err(HostControlError::invalid(
                "the selected authentication source or mode changed before refresh; retry",
            )
            .into());
        }
    };
    let permit = launched.active.network_admission_permit();
    launched
        .active
        .provider
        .borrow_network_admission(&launched.active.resources, permit.as_ref())
        .map_err(runtime::provider_failure)?;
    // A partial refresh must not leave a reusable private-controller ready record.
    record.app_server.running = false;
    write_record(record_path, record)?;
    let result = (|| {
        let (materialization, clients) = operations::refresh_active_authentication(
            &mut launched.active,
            configuration,
            snapshot,
        )?;
        tunnel.retarget(clients.process.clone())?;
        let report =
            operations::authentication_refresh_report(&launched.active, materialization, &clients);
        launched.process = clients.process;
        launched.desktop_ssh = clients.desktop_ssh;
        launched.radio = clients.radio;
        launched.remote_lifecycle = clients.remote_lifecycle;
        record.app_server = launched.process.clone();
        record.desktop_ssh = launched.desktop_ssh.clone();
        record.radio = launched.radio.clone();
        record.remote_lifecycle = launched.remote_lifecycle.clone();
        write_record(record_path, record)?;
        Ok(report)
    })();
    if result.is_err() {
        record.app_server.running = false;
        record.radio = RadioLaunchStatus::unavailable(None);
        record.remote_lifecycle = RemoteLifecycleLaunchStatus::unavailable(None);
        let _ = write_record(record_path, record);
    }
    result
}

fn send_control(record: &ControllerRecord, request: ControlRequest) -> Result<(), CommandError> {
    send_control_response(&record.control_endpoint, request).map(|_| ())
}

fn send_control_response(
    endpoint: &str,
    request: ControlRequest,
) -> Result<ControlResponse, CommandError> {
    let deadline = Instant::now() + Duration::from_secs(45);
    loop {
        let response = exchange_control(endpoint, &request)?;
        if response.ok {
            return Ok(response);
        }
        // SSH preparation holds the environment lock while asking this loop
        // for health. Retry only this read-only check at the caller so those
        // health requests can complete and release the lock.
        if matches!(request.action, ControlAction::CheckProjectionSources)
            && response.environment_busy
            && Instant::now() < deadline
        {
            thread::sleep(Duration::from_millis(50));
            continue;
        }
        return Err(HostControlError::backend_failure(false).into());
    }
}

fn exchange_control(
    endpoint: &str,
    request: &ControlRequest,
) -> Result<ControlResponse, CommandError> {
    let timeout = if matches!(
        request.action,
        ControlAction::RefreshAuthentication { .. }
            | ControlAction::CheckProjectionSources
            | ControlAction::ReconcileRadio {}
    ) {
        Duration::from_secs(5 * 60)
    } else {
        CONTROL_TIMEOUT
    };
    exchange_control_with_timeout(endpoint, request, timeout)
}

fn exchange_control_with_timeout(
    endpoint: &str,
    request: &ControlRequest,
    timeout: Duration,
) -> Result<ControlResponse, CommandError> {
    let endpoint = endpoint
        .parse::<SocketAddr>()
        .ok()
        .filter(|endpoint| endpoint.ip().is_loopback() && endpoint.port() != 0)
        .ok_or_else(|| HostControlError::invalid("the private controller endpoint is invalid"))?;
    let mut stream = TcpStream::connect_timeout(&endpoint, timeout.min(CONTROL_TIMEOUT))
        .map_err(|_| HostControlError::backend_failure(true))?;
    stream
        .set_read_timeout(Some(timeout))
        .and_then(|()| stream.set_write_timeout(Some(timeout.min(CONTROL_TIMEOUT))))
        .map_err(|_| HostControlError::backend_failure(true))?;
    let bytes = serde_json::to_vec(request)
        .map_err(|_| HostControlError::invalid("the private controller request is invalid"))?;
    if bytes.len() > MAX_REQUEST_BYTES {
        return Err(
            HostControlError::invalid("the private controller request is too large").into(),
        );
    }
    stream
        .write_all(&bytes)
        .and_then(|()| stream.shutdown(std::net::Shutdown::Write))
        .map_err(|_| HostControlError::backend_failure(true))?;
    let mut response = Vec::new();
    stream
        .take((MAX_REQUEST_BYTES + 1) as u64)
        .read_to_end(&mut response)
        .map_err(|_| HostControlError::backend_failure(true))?;
    if response.len() > MAX_REQUEST_BYTES {
        return Err(
            HostControlError::invalid("the private controller response is too large").into(),
        );
    }
    serde_json::from_slice(&response).map_err(|_| HostControlError::backend_failure(true).into())
}

fn read_control_request(stream: &mut TcpStream) -> Result<ControlRequest, CommandError> {
    let mut bytes = Vec::new();
    stream
        .take((MAX_REQUEST_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| HostControlError::backend_failure(true))?;
    if bytes.len() > MAX_REQUEST_BYTES {
        return Err(
            HostControlError::invalid("the private controller request is too large").into(),
        );
    }
    serde_json::from_slice(&bytes)
        .map_err(|_| HostControlError::invalid("the private controller request is invalid").into())
}

fn write_control_response(stream: &mut TcpStream) -> Result<(), CommandError> {
    write_control_result(
        stream,
        &ControlResponse {
            ok: true,
            environment_busy: false,
            projection_sources_match: None,
            authentication_refresh: None,
        },
    )
}

fn write_control_result(
    stream: &mut TcpStream,
    response: &ControlResponse,
) -> Result<(), CommandError> {
    let bytes = serde_json::to_vec(response)
        .expect("the typed private controller response always serializes");
    if bytes.len() > MAX_REQUEST_BYTES {
        return Err(HostControlError::provider_contract_mismatch().into());
    }
    stream
        .write_all(&bytes)
        .map_err(|_| HostControlError::backend_failure(true).into())
}

fn record_matches(
    record: &ControllerRecord,
    prepared: &PreparedProject,
    environment_instance: &EnvironmentInstanceId,
) -> bool {
    record.contract_version == CONTROLLER_CONTRACT_VERSION
        && record.controller_release == env!("CARGO_PKG_VERSION")
        && record.project_root == prepared.canonical_root
        && record.configuration_digest == *prepared.configuration.configuration_digest()
        && &record.environment_instance_id == environment_instance
        && record.environment_generation > 0
        && record.process_id != 0
        && record.resources.running
        && record.app_server.running
}

fn fresh_registration_ready(record: &ControllerRecord, prepared: &PreparedProject) -> bool {
    prepared.fresh.as_ref().is_none_or(|fresh| {
        record.fresh_operation.as_ref() == Some(&fresh.claim.operation_id)
            && record.radio == RadioLaunchStatus::ready()
            && record.remote_lifecycle == RemoteLifecycleLaunchStatus::ready()
    })
}

fn spawn_controller(
    project_root: &Path,
    overrides: &ProjectConfigurationOverrides,
    environment_instance: &EnvironmentInstanceId,
    rebuild: bool,
    fresh_operation: Option<&spacesuit_core::host_control::Id>,
) -> Result<std::process::Child, CommandError> {
    let executable = std::env::current_exe()
        .map_err(|_| HostControlError::invalid("the Spacesuit executable is unavailable"))?;
    let mut arguments = vec![
        OsString::from("__network-controller"),
        OsString::from("--project"),
        project_root.as_os_str().to_owned(),
        OsString::from("--session"),
        OsString::from(environment_instance.as_str()),
    ];
    if rebuild {
        arguments.push(OsString::from("--rebuild"));
    }
    if let Some(operation) = fresh_operation {
        arguments.push(OsString::from("--fresh-operation"));
        arguments.push(OsString::from(operation.as_str()));
    }
    if let Some(path) = &overrides.overlay_path {
        arguments.push(OsString::from("--config-overlay"));
        arguments.push(path.as_os_str().to_owned());
    }
    for assignment in &overrides.assignments {
        arguments.push(OsString::from("--set"));
        arguments.push(OsString::from(assignment));
    }
    if let Some(repository) = &overrides.repository {
        arguments.push(OsString::from("--repo"));
        arguments.push(OsString::from(repository));
    }
    if let Some(repository_ref) = &overrides.repository_ref {
        arguments.push(OsString::from("--ref"));
        arguments.push(OsString::from(repository_ref));
    }

    let mut command = ProcessCommand::new(executable);
    command
        .args(arguments)
        .current_dir(project_root)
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
    command
        .spawn()
        .map_err(|_| HostControlError::backend_failure(true).into())
}

fn controller_paths(
    project_root: &Path,
    environment_instance: &EnvironmentInstanceId,
) -> Result<ControllerPaths, CommandError> {
    let root = controller_root()?;
    let digest = Digest::of_json(&serde_json::json!({
        "projectRoot": project_root.to_string_lossy(),
        "environmentInstance": environment_instance,
    }))?;
    let key = digest.as_str().trim_start_matches("sha256:");
    Ok(ControllerPaths {
        record: root.join(format!("{key}.json")),
        lock: root.join(format!("{key}.lock")),
        root,
    })
}

fn controller_root() -> Result<PathBuf, CommandError> {
    Ok(dirs::data_local_dir()
        .ok_or_else(|| HostControlError::invalid("the per-user data directory is unavailable"))?
        .join("spacesuit")
        .join("controllers"))
}

fn ensure_private_directory(path: &Path) -> Result<(), CommandError> {
    fs::create_dir_all(path).map_err(|_| HostControlError::backend_failure(true))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))
            .map_err(|_| HostControlError::backend_failure(true))?;
    }
    Ok(())
}

fn acquire_lock(path: &Path) -> Result<File, CommandError> {
    reject_link_or_non_file(path)?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)
        .map_err(|_| HostControlError::backend_failure(true))?;
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(std::fs::TryLockError::WouldBlock) if Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(50));
            }
            Err(_) => return Err(HostControlError::backend_failure(true).into()),
        }
    }
}

fn read_record(path: &Path) -> Result<Option<ControllerRecord>, CommandError> {
    let Some(bytes) = read_record_bytes(path)? else {
        return Ok(None);
    };
    let record = serde_json::from_slice(&bytes)
        .map_err(|_| HostControlError::invalid("the private controller record is invalid"))?;
    Ok(Some(record))
}

fn decode_selected_record(
    bytes: &[u8],
    project_id: &str,
    environment_id: &str,
) -> Result<Option<ControllerRecord>, CommandError> {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return Ok(None);
    };
    // Other owners' records do not determine this selection's compatibility.
    if value["resources"]["ownerId"].as_str() != Some(project_id)
        || value["resources"]["environmentId"].as_str() != Some(environment_id)
    {
        return Ok(None);
    }
    serde_json::from_value(value)
        .map(Some)
        .map_err(|_| HostControlError::invalid("the selected Controller record is invalid").into())
}

fn read_record_bytes(path: &Path) -> Result<Option<Vec<u8>>, CommandError> {
    match fs::symlink_metadata(path) {
        Ok(metadata)
            if metadata.file_type().is_symlink()
                || !metadata.is_file()
                || metadata.len() > MAX_CONTRACT_RECORD_BYTES =>
        {
            return Err(HostControlError::invalid(
                "the private controller record is not a bounded regular file",
            )
            .into());
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(HostControlError::backend_failure(true).into()),
    }
    let bytes = fs::read(path).map_err(|_| HostControlError::backend_failure(true))?;
    Ok(Some(bytes))
}

fn write_record(path: &Path, record: &ControllerRecord) -> Result<(), CommandError> {
    reject_link_or_non_file(path)?;
    let bytes = serde_json::to_vec(record)
        .map_err(|_| HostControlError::invalid("the private controller record is invalid"))?;
    if bytes.len() as u64 > MAX_CONTRACT_RECORD_BYTES {
        return Err(HostControlError::invalid("the private controller record is too large").into());
    }
    let stage = path.with_extension(format!("{}.new", std::process::id()));
    remove_regular_file_if_present(&stage)?;
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options
        .open(&stage)
        .map_err(|_| HostControlError::backend_failure(true))?;
    file.write_all(&bytes)
        .and_then(|()| file.sync_all())
        .map_err(|_| HostControlError::backend_failure(true))?;
    drop(file);
    remove_regular_file_if_present(path)?;
    fs::rename(&stage, path).map_err(|_| HostControlError::backend_failure(true).into())
}

fn remove_owned_record(path: &Path, owner: &ControllerRecord) {
    if let Ok(Some(current)) = read_record(path)
        && current.process_id == owner.process_id
        && constant_time_equal(
            current.control_token.as_bytes(),
            owner.control_token.as_bytes(),
        )
    {
        let _ = fs::remove_file(path);
    }
}

fn wait_for_record_removal(path: &Path, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    while path.exists() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(50));
    }
}

fn remove_regular_file_if_present(path: &Path) -> Result<(), CommandError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => Err(
            HostControlError::invalid("the private controller path is not a regular file").into(),
        ),
        Ok(_) => fs::remove_file(path).map_err(|_| HostControlError::backend_failure(true).into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(HostControlError::backend_failure(true).into()),
    }
}

fn reject_link_or_non_file(path: &Path) -> Result<(), CommandError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => Err(
            HostControlError::invalid("the private controller path is not a regular file").into(),
        ),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(HostControlError::backend_failure(true).into()),
    }
}

fn generate_token() -> Result<String, CommandError> {
    let mut bytes = [0_u8; 32];
    getrandom(&mut bytes).map_err(|_| HostControlError::backend_failure(true))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn validate_release(release: &str) -> Result<(), CommandError> {
    let valid = !release.is_empty()
        && release.len() <= 64
        && release
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'+'));
    if valid {
        Ok(())
    } else {
        Err(HostControlError::invalid("the native agent release is invalid").into())
    }
}

fn constant_time_equal(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    left.iter()
        .zip(right)
        .fold(0_u8, |difference, (left, right)| {
            difference | (left ^ right)
        })
        == 0
}

#[cfg(test)]
mod tests {
    use super::{constant_time_equal, generate_token};

    #[test]
    fn enforcement_observation_checks_only_the_selected_owners_record_contract() {
        for (project, environment, selected) in [
            ("other-project", "environment-1", false),
            ("selected-project", "other-environment", false),
            ("selected-project", "environment-1", true),
        ] {
            let bytes = serde_json::to_vec(&serde_json::json!({
                "resources": {"ownerId": project, "environmentId": environment},
                "unrecognizedRecord": true,
            }))
            .unwrap();
            let result = super::decode_selected_record(&bytes, "selected-project", "environment-1");
            if selected {
                assert!(result.is_err());
            } else {
                assert!(result.unwrap().is_none());
            }
        }
    }

    // Concurrent native clients may briefly own the environment lock. Only
    // the read-only source check can retry an explicit contention response.
    #[test]
    fn source_check_retries_only_explicit_lock_contention() {
        use std::{
            net::{Ipv4Addr, TcpListener},
            sync::{
                Arc,
                atomic::{AtomicBool, Ordering},
            },
            thread,
            time::{Duration, Instant},
        };

        use super::{
            ControlAction, ControlRequest, ControlResponse, read_control_request,
            send_control_response, write_control_result,
        };

        for (action, busy, succeeds, expected_requests) in [
            (ControlAction::CheckProjectionSources, true, true, 2),
            (ControlAction::CheckProjectionSources, false, false, 1),
            (ControlAction::RecordRemotePairingOffer, true, false, 1),
        ] {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
            listener.set_nonblocking(true).unwrap();
            let endpoint = listener.local_addr().unwrap().to_string();
            let request = ControlRequest {
                token: "test-control-token".to_owned(),
                action,
            };
            let expected_request = serde_json::to_value(&request).unwrap();
            let finished = Arc::new(AtomicBool::new(false));
            let server_finished = Arc::clone(&finished);
            let server = thread::spawn(move || {
                let deadline = Instant::now() + super::CONTROL_TIMEOUT;
                let mut received = 0;
                while !server_finished.load(Ordering::Acquire) && Instant::now() < deadline {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            stream.set_nonblocking(false).unwrap();
                            stream
                                .set_read_timeout(Some(super::CONTROL_TIMEOUT))
                                .unwrap();
                            let observed = read_control_request(&mut stream).unwrap();
                            assert_eq!(serde_json::to_value(observed).unwrap(), expected_request);
                            received += 1;
                            write_control_result(
                                &mut stream,
                                &ControlResponse {
                                    ok: received > 1,
                                    environment_busy: received == 1 && busy,
                                    projection_sources_match: (received > 1).then_some(true),
                                    authentication_refresh: None,
                                },
                            )
                            .unwrap();
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(1));
                        }
                        Err(error) => panic!("control fixture accept failed: {error}"),
                    }
                }
                received
            });
            let result = send_control_response(&endpoint, request);
            finished.store(true, Ordering::Release);
            let received = server.join().unwrap();
            assert_eq!(result.is_ok(), succeeds);
            assert_eq!(received, expected_requests);
            if let Ok(response) = result {
                assert_eq!(response.projection_sources_match, Some(true));
            }
        }
    }

    // TC-ACC-HOST-CONTROL-001: the private refresh command carries only
    // selection fences, and cannot become a credential transport.
    #[test]
    fn private_authentication_refresh_rejects_credential_fields() {
        let request = serde_json::json!({
            "token": "control-token-sentinel",
            "action": {
                "kind": "refreshAuthentication",
                "stateDigest": spacesuit_core::configuration::Digest::of_text("selected-state"),
                "sourceVersion": "auth-source-0123456789abcdef0123456789abcdef",
            }
        });
        assert!(serde_json::from_value::<super::ControlRequest>(request.clone()).is_ok());
        for field in ["auth", "credentials", "source_path"] {
            let mut crossed = request.clone();
            crossed["action"][field] = serde_json::json!("private-sentinel");
            assert!(serde_json::from_value::<super::ControlRequest>(crossed).is_err());
        }
        let response = serde_json::to_value(super::ControlResponse {
            ok: false,
            environment_busy: false,
            projection_sources_match: None,
            authentication_refresh: None,
        })
        .unwrap();
        assert_eq!(response, serde_json::json!({"ok": false}));
    }

    #[test]
    fn private_radio_reconciliation_accepts_no_credentials_or_target_authority() {
        let request = serde_json::to_value(super::ControlRequest {
            token: "private-controller-token".to_owned(),
            action: super::ControlAction::ReconcileRadio {},
        })
        .unwrap();
        assert_eq!(
            request["action"],
            serde_json::json!({"kind": "reconcileRadio"})
        );
        assert!(serde_json::from_value::<super::ControlRequest>(request.clone()).is_ok());
        for field in [
            "credentials",
            "projectId",
            "environmentId",
            "channelId",
            "sourcePath",
        ] {
            let mut crossed = request.clone();
            crossed["action"][field] = serde_json::json!("caller-supplied-authority");
            assert!(serde_json::from_value::<super::ControlRequest>(crossed).is_err());
        }
    }

    #[test]
    fn controller_tokens_are_random_and_url_safe() {
        let first = generate_token().unwrap();
        let second = generate_token().unwrap();
        assert_eq!(first.len(), 43);
        assert_ne!(first, second);
        assert!(
            first
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        );
        assert!(constant_time_equal(first.as_bytes(), first.as_bytes()));
        assert!(!constant_time_equal(first.as_bytes(), second.as_bytes()));
    }
}
