use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use clap::{Args, ValueEnum};
use serde::{Deserialize, Serialize};
use spacesuit_core::operations::{
    DestructiveOperation, DestructivePreview, DurabilityScope, EnvironmentStateRecord,
    OperationScope, ResolvedSchemaVersions, current_timestamp,
};
use spacesuit_core::runtime_control::{
    CreateRuntimeOperation, RUNTIME_CONTROLLER_CONTRACT_VERSION, RuntimeControllerControlRequest,
    RuntimeControllerControlResponse, RuntimeControllerOperation, RuntimeControllerOutcome,
    RuntimeControllerReceipt, RuntimeControllerRemoteReceipt, RuntimeControllerRemoteRequest,
    RuntimeControllerRequest, RuntimeLaunchReceipt, RuntimeLaunchRequest, RuntimeLaunchStage,
    RuntimeOperationKind, RuntimeOperationRequest,
};
use spacesuit_core::{
    configuration::{Digest, ProjectConfigurationOverrides},
    environment::EnvironmentInstanceId,
    host_control::{HostControlError, Id},
    operations::{ContractRecordReference, EnvironmentSetGuard, LifecycleState, OperationsStore},
};
use spacesuit_provider_docker::{AppServerProcess, CodexRuntimeIdentity};
use spacesuit_provider_docker::{
    DockerControllerAdminRequest as AdminRequest, DockerControllerAdminResponse as AdminResponse,
    DockerControllerEnvironmentFence, DockerRadioHubStatus, DockerRadioSystem,
    DockerRuntimeClientConnection, DockerRuntimeClientRequest, DockerTarget,
};

use crate::commands::{CommandError, project, radio, remote, runtime};

use super::{ProjectOverrideArguments, SessionArguments, controller, desktop_ssh, native_client};

#[derive(Clone, Debug, Default, Eq, PartialEq, Args)]
pub struct LaunchCommand {
    /// Exact initialized project root; omission discovers the nearest ancestor.
    #[arg(
        long = "project",
        value_name = "PATH",
        value_parser = super::super::native_path::parse
    )]
    project_root: Option<PathBuf>,

    /// Rebuild the Compose project image once before launching.
    #[arg(long)]
    rebuild: bool,

    /// Connect the official native Codex CLI after the environment is ready.
    #[arg(short = 'c', long)]
    connect: bool,

    /// Display a fresh Codex Remote pairing code after launch.
    #[arg(long, conflicts_with = "launch_format")]
    pair: bool,

    /// Select concise human output or the complete JSON result.
    #[arg(
        long = "format",
        value_name = "FORMAT",
        value_enum,
        default_value_t = LaunchOutputFormat::Human,
        conflicts_with = "connect"
    )]
    launch_format: LaunchOutputFormat,

    #[command(flatten)]
    overrides: ProjectOverrideArguments,

    #[command(flatten)]
    session: SessionArguments,

    /// Arguments passed unchanged to the official native Codex client.
    #[arg(last = true, allow_hyphen_values = true, requires = "connect")]
    codex_arguments: Vec<OsString>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LaunchRequest {
    pub project_root: Option<PathBuf>,
    pub overrides: ProjectOverrideArguments,
    pub rebuild: bool,
    pub connect: bool,
    pub pair: bool,
    pub output_format: LaunchOutputFormat,
    pub codex_arguments: Vec<OsString>,
    pub environment_instance: spacesuit_core::environment::EnvironmentInstanceId,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, ValueEnum)]
pub enum LaunchOutputFormat {
    #[default]
    Human,
    Json,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LaunchResult {
    kind: LaunchResultKind,
    environment_instance: spacesuit_core::environment::EnvironmentInstanceId,
    environment_id: Id,
    environment_generation: u64,
    state: LifecycleState,
    app_server_instance_id: Id,
    app_server_generation: u64,
    codex_release: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    codex_update: Option<runtime::CodexUpdateResult>,
    desktop_ssh_host: String,
    radio: RadioLaunchStatus,
    remote_lifecycle: RemoteLifecycleLaunchStatus,
    records: Vec<ContractRecordReference>,
}

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum LaunchResultKind {
    Launch,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct RadioLaunchStatus {
    state: RadioLaunchState,
    #[serde(skip_serializing_if = "Option::is_none")]
    error_code: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum RadioLaunchState {
    Disabled,
    Ready,
    Unavailable,
}

impl RadioLaunchStatus {
    pub(crate) const fn disabled() -> Self {
        Self {
            state: RadioLaunchState::Disabled,
            error_code: None,
        }
    }

    pub(crate) const fn ready() -> Self {
        Self {
            state: RadioLaunchState::Ready,
            error_code: None,
        }
    }

    pub(crate) fn unavailable(error: Option<&CommandError>) -> Self {
        let error_code = error.and_then(stable_radio_error_code).map(str::to_owned);
        Self {
            state: RadioLaunchState::Unavailable,
            error_code,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct RemoteLifecycleLaunchStatus {
    state: RemoteLifecycleLaunchState,
    #[serde(skip_serializing_if = "Option::is_none")]
    error_code: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum RemoteLifecycleLaunchState {
    Disabled,
    Ready,
    Unavailable,
}

impl RemoteLifecycleLaunchStatus {
    pub(crate) const fn disabled() -> Self {
        Self {
            state: RemoteLifecycleLaunchState::Disabled,
            error_code: None,
        }
    }

    pub(crate) const fn ready() -> Self {
        Self {
            state: RemoteLifecycleLaunchState::Ready,
            error_code: None,
        }
    }

    pub(crate) fn unavailable(error: Option<&CommandError>) -> Self {
        let error_code = error.and_then(stable_radio_error_code).map(str::to_owned);
        Self {
            state: RemoteLifecycleLaunchState::Unavailable,
            error_code,
        }
    }

    fn from_registration(result: Result<radio::RemoteLifecycleRegistration, CommandError>) -> Self {
        match result {
            Ok(radio::RemoteLifecycleRegistration::Disabled) => Self::disabled(),
            Ok(radio::RemoteLifecycleRegistration::Stopped) => Self::unavailable(None),
            Ok(radio::RemoteLifecycleRegistration::Ready) => Self::ready(),
            Err(error) => Self::unavailable(Some(&error)),
        }
    }
}

fn stable_radio_error_code(error: &CommandError) -> Option<&'static str> {
    match error {
        CommandError::HostControl(error) => Some(error.code.as_str()),
        CommandError::Radio(error) => Some(error.code.as_str()),
        _ => None,
    }
}

pub(crate) struct LaunchedProject {
    pub active: runtime::ActiveDockerEnvironment,
    pub runtime: CodexRuntimeIdentity,
    pub process: AppServerProcess,
    pub desktop_ssh: desktop_ssh::DesktopSshRegistration,
    pub radio: RadioLaunchStatus,
    pub remote_lifecycle: RemoteLifecycleLaunchStatus,
}

impl LaunchedProject {
    pub(crate) fn retry_fresh_registration(&mut self) -> Result<bool, CommandError> {
        let _environment_set = match self.active.lock_fresh_registration() {
            Ok(guard) => guard,
            Err(error) => {
                self.radio = RadioLaunchStatus::unavailable(Some(&error));
                self.remote_lifecycle = RemoteLifecycleLaunchStatus::unavailable(Some(&error));
                return Ok(false);
            }
        };
        self.retry_fresh_registration_locked()
    }

    pub(super) fn retry_fresh_registration_locked(&mut self) -> Result<bool, CommandError> {
        let Some(pending) = self.active.fresh_registration().cloned() else {
            self.radio = RadioLaunchStatus::ready();
            self.remote_lifecycle = RemoteLifecycleLaunchStatus::ready();
            return Ok(true);
        };
        match pending.register(&mut self.active) {
            Ok(radio::RemoteLifecycleRegistration::Ready) => {
                self.radio = RadioLaunchStatus::ready();
                self.remote_lifecycle = RemoteLifecycleLaunchStatus::ready();
                Ok(true)
            }
            result => {
                let error = result.err();
                self.radio = RadioLaunchStatus::unavailable(error.as_ref());
                self.remote_lifecycle = RemoteLifecycleLaunchStatus::unavailable(error.as_ref());
                Ok(false)
            }
        }
    }
}

pub(crate) struct PreparedProject {
    pub canonical_root: PathBuf,
    pub configuration: spacesuit_core::configuration::ConfigurationDocument,
    pub fresh: Option<crate::commands::fresh::FreshOperation>,
}

/// Native selection and client metadata only. Provider resources and applied
/// policy stay with the Controller; the request survives a lost admission reply.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RuntimeEnvironmentLocator {
    target: DockerTarget,
    session: spacesuit_core::environment::EnvironmentInstanceId,
    request: RuntimeLaunchRequest,
    environment_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    operation_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    launch_retry: Option<RuntimeOperationRequest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    retained_request: Option<RuntimeControllerRequest>,
    #[serde(default)]
    radio_credential_pending: bool,
    desktop_declaration: Option<runtime::DesktopDeclaration>,
    remote_pairing_offered: bool,
}

impl RuntimeEnvironmentLocator {
    fn read(
        store: &OperationsStore,
        state: &EnvironmentStateRecord,
    ) -> Result<Self, HostControlError> {
        state.validate()?;
        let reference = state
            .runtime_owner
            .as_ref()
            .ok_or_else(HostControlError::partial_state)?;
        let record: Self = serde_json::from_slice(&store.read_contract_record(reference)?)
            .map_err(|_| HostControlError::provider_contract_mismatch())?;
        record.validate(state)?;
        Ok(record)
    }

    fn validate(&self, state: &EnvironmentStateRecord) -> Result<(), HostControlError> {
        self.request
            .validate()
            .map_err(|_| HostControlError::provider_contract_mismatch())?;
        if let Some(request) = &self.launch_retry {
            request
                .validate()
                .map_err(|_| HostControlError::provider_contract_mismatch())?;
            if request.operation != RuntimeOperationKind::RetryRuntimeEnvironment
                || request.runtime_id != self.request.runtime_id
                || request.project_id != self.request.project_id
                || Some(&request.operation_id) != self.operation_id.as_ref()
            {
                return Err(HostControlError::provider_contract_mismatch());
            }
        }
        if let Some(request) = &self.retained_request {
            request
                .validate()
                .map_err(|_| HostControlError::provider_contract_mismatch())?;
            if request.runtime_id != self.request.runtime_id
                || request.project_id.as_ref() != Some(&state.project_id)
                || Some(&request.environment_id) != self.environment_id.as_ref()
                || !matches!(
                    request.operation,
                    RuntimeControllerOperation::StopEnvironment
                        | RuntimeControllerOperation::RestartEnvironment
                        | RuntimeControllerOperation::DeleteEnvironment
                )
            {
                return Err(HostControlError::provider_contract_mismatch());
            }
        }
        if (self.radio_credential_pending
            && (self.request.session_public_key.is_some()
                || self.operation_id.is_some()
                || self.environment_id.is_some()))
            || (self.operation_id.is_some() && self.environment_id.is_none())
            || self.request.project_id != state.project_id
            || self.request.runtime_id.as_str() != radio::LOCAL_RUNTIME_ID
            || state.environment_id.as_str()
                != spacesuit_core::environment::derive_environment_id(
                    state.project_id.as_str(),
                    &self.session,
                )
                .map_err(|_| HostControlError::provider_contract_mismatch())?
            || self
                .desktop_declaration
                .as_ref()
                .is_some_and(|declaration| !declaration.directory.is_absolute())
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        Ok(())
    }

    fn record_admission(
        &mut self,
        store: &OperationsStore,
        state: &mut EnvironmentStateRecord,
        receipt: &RuntimeLaunchReceipt,
    ) -> Result<(), CommandError> {
        if self
            .environment_id
            .as_ref()
            .is_some_and(|id| id != &receipt.environment_id)
            || self
                .operation_id
                .as_ref()
                .is_some_and(|id| id != &receipt.operation_id)
        {
            return Err(HostControlError::provider_contract_mismatch().into());
        }
        if self.operation_id.is_none() {
            self.environment_id = Some(receipt.environment_id.clone());
            self.operation_id = Some(receipt.operation_id.clone());
            self.save(store, state)?;
        }
        Ok(())
    }

    fn resume_launch(
        &mut self,
        store: &OperationsStore,
        state: &mut EnvironmentStateRecord,
        retry_failed: bool,
        mut admin: impl FnMut(AdminRequest) -> Result<AdminResponse, HostControlError>,
    ) -> Result<RuntimeLaunchReceipt, CommandError> {
        if self.radio_credential_pending {
            return Err(HostControlError::invalid(
                "the retained launch requires its Hub session credential before dispatch",
            )
            .into());
        }
        let initial = if self.launch_retry.is_none() {
            let response = admin(AdminRequest::LaunchRuntime {
                request: self.request.clone(),
            })
            .or_else(|_| {
                admin(AdminRequest::LaunchRuntime {
                    request: self.request.clone(),
                })
            })?;
            let receipt = runtime_launch_receipt(response)?;
            receipt.validate_for_creation(&self.request)?;
            self.record_admission(store, state, &receipt)?;
            if retry_failed && receipt.retryable {
                self.launch_retry = Some(RuntimeOperationRequest {
                    contract_version: self.request.contract_version.clone(),
                    operation: RuntimeOperationKind::RetryRuntimeEnvironment,
                    runtime_id: self.request.runtime_id.clone(),
                    project_id: self.request.project_id.clone(),
                    operation_id: receipt.operation_id,
                    idempotency_key: project::operation_key("launch-retry")?,
                });
                self.save(store, state)?;
                None
            } else {
                Some(receipt)
            }
        } else {
            None
        };
        let initial = match initial {
            Some(receipt) => receipt,
            None => {
                let request = self
                    .launch_retry
                    .as_ref()
                    .ok_or_else(HostControlError::partial_state)?;
                let response = admin(AdminRequest::RetryRuntimeLaunch {
                    request: request.clone(),
                })
                .or_else(|_| {
                    admin(AdminRequest::RetryRuntimeLaunch {
                        request: request.clone(),
                    })
                })?;
                let receipt = runtime_launch_receipt(response)?;
                receipt
                    .validate_for_operation(request, self.request.session_public_key.is_some())?;
                receipt
            }
        };
        let receipt = wait_managed_launch(&self.request.clone(), initial, admin, |receipt| {
            self.record_admission(store, state, receipt)
        })?;
        if self.launch_retry.take().is_some() {
            self.save(store, state)?;
        }
        if let Some(reason) = receipt.reason {
            return Err(HostControlError::invalid(format!(
                "runtime launch failed: {reason:?}; resolve the cause and run spacesuit launch again, or remove the environment"
            )).into());
        }
        Ok(receipt)
    }

    fn prepare_radio_credential(
        &mut self,
        store: &OperationsStore,
        state: &mut EnvironmentStateRecord,
        prepare: impl FnOnce(
            &spacesuit_radio::RadioId,
            bool,
        ) -> Result<radio::RadioEnvironmentCredential, CommandError>,
    ) -> Result<Option<radio::RadioEnvironmentCredential>, CommandError> {
        if !self.radio_credential_pending && self.request.session_public_key.is_none() {
            return Ok(None);
        }
        // Persist the chosen creation before the Hub can allocate its key. A
        // lost key reply reopens this identity, rather than allocating another.
        if self.radio_credential_pending {
            self.save(store, state)?;
        }
        let credential = managed_session_credential(&mut self.request, prepare)?;
        if self.radio_credential_pending {
            self.radio_credential_pending = false;
            self.save(store, state)?;
        }
        Ok(Some(credential))
    }

    fn save(
        &self,
        store: &OperationsStore,
        state: &mut EnvironmentStateRecord,
    ) -> Result<(), CommandError> {
        self.validate(state)?;
        let bytes =
            serde_json::to_vec(self).map_err(|_| HostControlError::provider_contract_mismatch())?;
        let reference = ContractRecordReference::new(
            "IFC-HOST-CONTROL-OPERATIONS-001",
            "5.0.0",
            "runtime-environment-locator",
            state.environment_id.as_str(),
            Digest::of_json(
                &serde_json::to_value(self)
                    .map_err(|_| HostControlError::provider_contract_mismatch())?,
            )?,
        )?;
        store.write_contract_record(&reference, &bytes)?;
        let previous = state.runtime_owner.replace(reference.clone());
        state.updated_at = current_timestamp();
        store.write_environment(state)?;
        if let Some(previous) = previous.filter(|previous| previous != &reference) {
            store.remove_contract_record(&previous)?;
        }
        Ok(())
    }

    fn retained_lifecycle(
        &mut self,
        system: &DockerRadioSystem,
        store: &OperationsStore,
        state: &mut EnvironmentStateRecord,
        operation: RuntimeControllerOperation,
    ) -> Result<RuntimeControllerReceipt, CommandError> {
        if self.retained_request.is_some() {
            self.complete_retained_request(store, state, |request| {
                system.controller_request(request)
            })?;
        }
        let environment_id = self
            .environment_id
            .as_ref()
            .ok_or_else(HostControlError::partial_state)?;
        let observed = radio::observe_controller_registration(
            system,
            radio::ReconciliationTransport::Socket,
            &state.project_id,
            environment_id,
        )?;
        let capability = observed.capability.ok_or_else(|| {
            HostControlError::invalid("the Controller no longer registers this environment")
        })?;
        let receipt = observed
            .receipt
            .ok_or_else(HostControlError::provider_contract_mismatch)?;
        let running = operation == RuntimeControllerOperation::RestartEnvironment;
        if capability.running == running {
            state.lifecycle = if running {
                LifecycleState::Ready
            } else {
                LifecycleState::Stopped
            };
            self.save(store, state)?;
            return Ok(receipt);
        }
        self.retained_request = Some(RuntimeControllerRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.into(),
            operation,
            runtime_id: self.request.runtime_id.clone(),
            project_id: Some(state.project_id.clone()),
            environment_id: environment_id.clone(),
            profile_generation: Some(capability.profile_generation),
            expected_environment_generation: Some(capability.environment_generation),
            idempotency_key: project::operation_key("lifecycle")?,
            retain_state: (!running).then_some(true),
        });
        self.save(store, state)?;
        self.complete_retained_request(store, state, |request| system.controller_request(request))
    }

    fn complete_retained_request(
        &mut self,
        store: &OperationsStore,
        state: &mut EnvironmentStateRecord,
        mut control: impl FnMut(
            &RuntimeControllerControlRequest,
        ) -> Result<RuntimeControllerControlResponse, HostControlError>,
    ) -> Result<RuntimeControllerReceipt, CommandError> {
        let request = self
            .retained_request
            .as_ref()
            .ok_or_else(HostControlError::partial_state)?;
        let control_request = RuntimeControllerControlRequest::Runtime {
            request: Box::new(RuntimeControllerRemoteRequest::Retained(request.clone())),
        };
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30 * 60);
        let receipt = loop {
            let response = control(&control_request).or_else(|_| control(&control_request))?;
            let RuntimeControllerControlResponse::Runtime { receipt } = response else {
                return Err(HostControlError::backend_failure(true).into());
            };
            let RuntimeControllerRemoteReceipt::Retained(receipt) = *receipt else {
                return Err(HostControlError::provider_contract_mismatch().into());
            };
            receipt.validate_for_request(request)?;
            if receipt.outcome != RuntimeControllerOutcome::Pending {
                break receipt;
            }
            if std::time::Instant::now() >= deadline {
                return Err(HostControlError::invalid(
                    "runtime removal is still retained; repeat the command to inspect its result",
                )
                .into());
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        };
        match receipt.outcome {
            // Retain the request until local client cleanup has also completed.
            RuntimeControllerOutcome::Deleted => return Ok(receipt),
            RuntimeControllerOutcome::StoppedRetained => state.lifecycle = LifecycleState::Stopped,
            RuntimeControllerOutcome::Restarted => state.lifecycle = LifecycleState::Ready,
            RuntimeControllerOutcome::Failed => {
                self.retained_request = None;
                self.save(store, state)?;
                return Err(HostControlError::invalid(format!(
                    "runtime lifecycle failed: {:?}",
                    receipt.error_code
                ))
                .into());
            }
            RuntimeControllerOutcome::Uncertain => {
                return Err(HostControlError::backend_failure(true).into());
            }
            _ => return Err(HostControlError::provider_contract_mismatch().into()),
        }
        self.retained_request = None;
        self.save(store, state)?;
        Ok(receipt)
    }

    fn removal_preview(
        &self,
        mut scopes: Vec<DurabilityScope>,
        mut admin: impl FnMut(AdminRequest) -> Result<AdminResponse, HostControlError>,
    ) -> Result<(Option<DockerControllerEnvironmentFence>, DestructivePreview), CommandError> {
        let environment_id = self
            .environment_id
            .as_ref()
            .ok_or_else(HostControlError::partial_state)?;
        scopes.sort();
        scopes.dedup();
        let AdminResponse::RuntimeRemovalPreview {
            runtime_id,
            fence,
            preview,
        } = admin(AdminRequest::PreviewRuntimeRemoval {
            runtime_id: self.request.runtime_id.clone(),
            project_id: self.request.project_id.clone(),
            environment_id: environment_id.clone(),
            scopes: scopes.clone(),
        })?
        else {
            return Err(HostControlError::destructive_refused().into());
        };
        if runtime_id != self.request.runtime_id
            || preview.operation != DestructiveOperation::Remove
            || preview.scope
                != (OperationScope::Environment {
                    project_id: self.request.project_id.clone(),
                    environment_id: environment_id.clone(),
                })
            || preview.selected_scopes != scopes
            || fence.as_ref().is_some_and(|fence| {
                fence.profile_generation == 0 || fence.environment_generation == 0
            })
            || (fence.is_none() && !preview.candidates.is_empty())
        {
            return Err(HostControlError::provider_contract_mismatch().into());
        }
        Ok((fence, *preview))
    }

    fn remove(
        &mut self,
        store: &OperationsStore,
        state: &mut EnvironmentStateRecord,
        expected: &DestructivePreview,
        mut admin: impl FnMut(AdminRequest) -> Result<AdminResponse, HostControlError>,
        mut control: impl FnMut(
            &RuntimeControllerControlRequest,
        ) -> Result<RuntimeControllerControlResponse, HostControlError>,
        mut detach: impl FnMut(&Self, &EnvironmentStateRecord) -> Result<(), CommandError>,
    ) -> Result<(), CommandError> {
        if self.retained_request.as_ref().is_some_and(|request| {
            request.operation != RuntimeControllerOperation::DeleteEnvironment
        }) {
            self.complete_retained_request(store, state, &mut control)?;
        }
        let (fence, current) =
            self.removal_preview(expected.selected_scopes.clone(), &mut admin)?;
        if let Some(fence) = fence {
            if current != *expected
                || current
                    .candidates
                    .iter()
                    .any(|candidate| !candidate.selected)
            {
                return Err(HostControlError::destructive_refused().into());
            }
            if self.retained_request.is_none() {
                self.retained_request = Some(RuntimeControllerRequest {
                    contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.into(),
                    operation: RuntimeControllerOperation::DeleteEnvironment,
                    runtime_id: self.request.runtime_id.clone(),
                    project_id: Some(state.project_id.clone()),
                    environment_id: self
                        .environment_id
                        .clone()
                        .ok_or_else(HostControlError::partial_state)?,
                    profile_generation: Some(fence.profile_generation),
                    expected_environment_generation: Some(fence.environment_generation),
                    idempotency_key: project::operation_key("remove")?,
                    retain_state: Some(false),
                });
                self.save(store, state)?;
            }
        }
        if self.retained_request.is_some() {
            self.complete_retained_request(store, state, &mut control)?;
        }
        detach(self, state)?;
        self.retained_request = None;
        state.lifecycle = LifecycleState::Absent;
        self.save(store, state)?;
        store.remove_runtime_locator(state)?;
        Ok(())
    }
}

pub(crate) fn managed_removal_preview(
    store: &OperationsStore,
    state: &EnvironmentStateRecord,
    scopes: Vec<DurabilityScope>,
) -> Result<DestructivePreview, CommandError> {
    let locator = RuntimeEnvironmentLocator::read(store, state)?;
    let system = DockerRadioSystem::open(locator.target.clone(), radio::radio_system_root()?)?;
    locator
        .removal_preview(scopes, |request| system.controller_admin(&request))
        .map(|(_, preview)| preview)
}

pub(crate) fn remove_managed_environment(
    store: &OperationsStore,
    state: &mut EnvironmentStateRecord,
    preview: &DestructivePreview,
) -> Result<(), CommandError> {
    if state.lifecycle == LifecycleState::Absent {
        return store.remove_runtime_locator(state).map_err(Into::into);
    }
    let mut locator = RuntimeEnvironmentLocator::read(store, state)?;
    let system = DockerRadioSystem::open(locator.target.clone(), radio::radio_system_root()?)?;
    locator.remove(
        store,
        state,
        preview,
        |request| system.controller_admin(&request),
        |request| system.controller_request(request),
        |locator, state| {
            if locator.request.session_public_key.is_some() {
                radio::unregister_managed_environment(
                    &system,
                    &state.project_id,
                    locator
                        .environment_id
                        .as_ref()
                        .ok_or_else(HostControlError::partial_state)?,
                    &managed_session_credential_ref(&locator.request)?,
                )?;
            }
            desktop_ssh::unregister(
                &state.project_id,
                &locator.session,
                &state.environment_id,
                locator.desktop_declaration.as_ref(),
            )
        },
    )
}

pub(crate) fn find_managed_environment(
    store: &OperationsStore,
    project_id: &Id,
    environment_id: &Id,
) -> Result<Option<EnvironmentStateRecord>, HostControlError> {
    let mut selected = None;
    for state in store.environment_states(project_id)? {
        if state.runtime_owner.is_some()
            && RuntimeEnvironmentLocator::read(store, &state)?
                .environment_id
                .as_ref()
                == Some(environment_id)
        {
            if selected.is_some() {
                return Err(HostControlError::provider_contract_mismatch());
            }
            selected = Some(state);
        }
    }
    Ok(selected)
}

pub(crate) struct ManagedEnvironmentStatus {
    pub session: spacesuit_core::environment::EnvironmentInstanceId,
    pub environment_id: Id,
    pub environment_generation: Option<u64>,
    pub lifecycle: LifecycleState,
}

pub(crate) fn managed_environment_status(
    store: &OperationsStore,
    state: &EnvironmentStateRecord,
) -> Result<ManagedEnvironmentStatus, CommandError> {
    let locator = RuntimeEnvironmentLocator::read(store, state)?;
    let system = DockerRadioSystem::open(locator.target.clone(), radio::radio_system_root()?)?;
    observe_managed_environment(
        &locator,
        state,
        |request| system.controller_admin(&request),
        |environment| {
            radio::observe_controller_environment(
                &system,
                radio::ReconciliationTransport::Socket,
                environment,
            )
        },
    )
}

fn observe_managed_environment(
    locator: &RuntimeEnvironmentLocator,
    state: &EnvironmentStateRecord,
    mut admin: impl FnMut(AdminRequest) -> Result<AdminResponse, HostControlError>,
    mut observe: impl FnMut(&Id) -> Result<Option<RuntimeControllerReceipt>, CommandError>,
) -> Result<ManagedEnvironmentStatus, CommandError> {
    let mut status = ManagedEnvironmentStatus {
        session: locator.session.clone(),
        environment_id: locator
            .environment_id
            .clone()
            .unwrap_or_else(|| state.environment_id.clone()),
        environment_generation: None,
        lifecycle: LifecycleState::Creating,
    };
    // Before an acknowledged admission only the local launch intent is known.
    let Some(operation_id) = &locator.operation_id else {
        return Ok(status);
    };
    let request = RuntimeOperationRequest {
        contract_version: "5.0.0".into(),
        operation: RuntimeOperationKind::ObserveOperation,
        runtime_id: locator.request.runtime_id.clone(),
        project_id: state.project_id.clone(),
        operation_id: operation_id.clone(),
        idempotency_key: locator.request.idempotency_key.clone(),
    };
    let receipt = runtime_launch_receipt(admin(AdminRequest::RuntimeLaunchStatus {
        request: request.clone(),
    })?)?;
    receipt.validate_for_operation(&request, locator.request.session_public_key.is_some())?;
    if &receipt.operation_id != operation_id || receipt.environment_id != status.environment_id {
        return Err(HostControlError::provider_contract_mismatch().into());
    }
    match receipt.stage {
        RuntimeLaunchStage::Completed => {
            if let Some(receipt) = observe(&status.environment_id)? {
                receipt.validate()?;
                if receipt.outcome != RuntimeControllerOutcome::Observed
                    || receipt.runtime_id != locator.request.runtime_id
                    || receipt.environment_id != status.environment_id
                    || receipt
                        .project_id
                        .as_ref()
                        .is_some_and(|id| id != &state.project_id)
                {
                    return Err(HostControlError::provider_contract_mismatch().into());
                }
                status.lifecycle = if receipt.project_id.is_none() {
                    LifecycleState::Absent
                } else if receipt.running == Some(true) {
                    LifecycleState::Ready
                } else {
                    LifecycleState::Stopped
                };
                status.environment_generation = receipt.environment_generation;
            } else {
                status.lifecycle = LifecycleState::Absent;
            }
        }
        RuntimeLaunchStage::FailedNoEffect
        | RuntimeLaunchStage::FailedRetained
        | RuntimeLaunchStage::Uncertain => status.lifecycle = LifecycleState::Failed,
        _ => {}
    }
    Ok(status)
}

pub(crate) fn stop_managed_environment(
    store: &OperationsStore,
    state: &mut EnvironmentStateRecord,
) -> Result<
    (
        spacesuit_core::environment::EnvironmentInstanceId,
        RuntimeControllerReceipt,
    ),
    CommandError,
> {
    let mut locator = RuntimeEnvironmentLocator::read(store, state)?;
    let system = DockerRadioSystem::open(locator.target.clone(), radio::radio_system_root()?)?;
    let receipt = locator.retained_lifecycle(
        &system,
        store,
        state,
        RuntimeControllerOperation::StopEnvironment,
    )?;
    Ok((locator.session, receipt))
}

struct ManagedProject {
    connection: DockerRuntimeClientConnection,
    desktop_ssh: desktop_ssh::DesktopSshRegistration,
    locator: RuntimeEnvironmentLocator,
    state: EnvironmentStateRecord,
    radio: RadioLaunchStatus,
}

pub(crate) fn prepare_managed_execution(
    prepared: &PreparedProject,
    instance: &EnvironmentInstanceId,
) -> Result<
    Option<(
        spacesuit_provider_docker::DockerFoundationProvider,
        DockerRuntimeClientConnection,
    )>,
    CommandError,
> {
    Ok(
        managed_project(prepared, instance, false, false)?.map(|project| {
            (
                spacesuit_provider_docker::DockerFoundationProvider::new(project.locator.target),
                project.connection,
            )
        }),
    )
}

fn managed_project(
    prepared: &PreparedProject,
    instance: &EnvironmentInstanceId,
    rebuild: bool,
    declare_desktop: bool,
) -> Result<Option<ManagedProject>, CommandError> {
    let project_id = Id::new(prepared.configuration.project_id())?;
    let local_id = Id::new(spacesuit_core::environment::derive_environment_id(
        project_id.as_str(),
        instance,
    )?)?;
    let store = OperationsStore::for_current_user()?;
    let guard = super::lock_environment_set(&store)?;
    let previous = store.read_environment(&project_id, &local_id)?;
    let existing = previous
        .as_ref()
        .filter(|state| state.runtime_owner.is_some());
    // Existing native environments keep their owner until explicit adoption.
    if existing.is_none()
        && (prepared.configuration.network_control_enabled()
            || previous.as_ref().is_some_and(|state| {
                state.lifecycle != LifecycleState::Absent
                    || state.image.is_some()
                    || !state.resources.is_empty()
            }))
    {
        return Ok(None);
    }
    if existing.is_some() && prepared.configuration.network_control_enabled() {
        return Err(HostControlError::invalid(
            "this Controller-owned environment requires an explicit ownership transition for strong networking",
        )
        .into());
    }
    let target = runtime::selected_target(&prepared.configuration)?;
    let mut existing_locator = existing
        .map(|state| RuntimeEnvironmentLocator::read(&store, state))
        .transpose()?;
    if let Some(locator) = &existing_locator {
        if locator.target != target || &locator.session != instance {
            return Err(HostControlError::invalid(
                "the native selection belongs to a different runtime target",
            )
            .into());
        }
        if (locator.radio_credential_pending || locator.request.session_public_key.is_some())
            != prepared.configuration.radio_enabled()
        {
            return Err(HostControlError::invalid(
                "changing this environment's Radio attachment requires reconfiguration",
            )
            .into());
        }
    }
    let system = DockerRadioSystem::open(target.clone(), radio::radio_system_root()?)?;
    match system.runtime_controller_status()? {
        DockerRadioHubStatus::Healthy => {}
        DockerRadioHubStatus::Absent if existing.is_none() => return Ok(None),
        _ => return Err(HostControlError::invalid(
            "the selected Runtime Controller is unavailable; native launch cannot take ownership",
        )
        .into()),
    }
    let mut admin = |command| system.controller_admin(&command);
    let mut state = match previous {
        Some(state) => state,
        None => EnvironmentStateRecord::new(
            project_id.clone(),
            local_id,
            LifecycleState::Creating,
            None,
            ResolvedSchemaVersions::current(),
            None,
            None,
            None,
            None,
            Vec::new(),
            current_timestamp(),
        )?,
    };
    let prepare_credential = |credential_ref: &spacesuit_radio::RadioId, retained| {
        radio::ensure_project_for_launch(
            &prepared.configuration,
            prepared.configuration.project_id(),
        )?;
        radio::prepare_environment_credential(
            &prepared.configuration,
            credential_ref,
            retained,
            None,
        )?
        .ok_or_else(|| HostControlError::provider_contract_mismatch().into())
    };
    let mut radio_credential = None;
    if let Some(locator) = &mut existing_locator {
        radio_credential =
            locator.prepare_radio_credential(&store, &mut state, prepare_credential)?;
        // Replay the saved creation before publishing: replacing an unclaimed
        // latest definition can collect the inputs this request still needs.
        locator.resume_launch(&store, &mut state, true, &mut admin)?;
    }
    let publication = if existing_locator.is_none()
        || prepared.configuration.project_registration_auto_update()
    {
        let publication = project::register_project(
            prepared,
            target.clone(),
            project::native_publication_mode(&prepared.configuration),
            rebuild,
            &mut admin,
        )?;
        if publication.requires_native_owner {
            return if existing_locator.is_some() {
                Err(HostControlError::invalid("this configuration requires native ownership; explicitly migrate before changing owners").into())
            } else {
                Ok(None)
            };
        }
        Some(publication.receipt)
    } else {
        // A retained launch uses its applied inputs. Opt-out must not create an
        // unclaimed launch-only publication each time the client reconnects.
        None
    };
    let new_locator = existing_locator.is_none();
    let mut locator = if let Some(locator) = existing_locator {
        locator
    } else {
        let publication = publication.ok_or_else(HostControlError::provider_contract_mismatch)?;
        RuntimeEnvironmentLocator {
            target,
            session: instance.clone(),
            request: RuntimeLaunchRequest {
                contract_version: "5.0.0".into(),
                operation: CreateRuntimeOperation::Create,
                runtime_id: publication.runtime_id,
                project_id,
                definition_revision: publication
                    .definition_revision
                    .ok_or_else(HostControlError::provider_contract_mismatch)?,
                idempotency_key: project::operation_key("launch")?,
                source_ref: None,
                session_public_key: None,
                publication_id: Some(publication.publication_id),
            },
            environment_id: None,
            operation_id: None,
            launch_retry: None,
            retained_request: None,
            radio_credential_pending: prepared.configuration.radio_enabled(),
            desktop_declaration: None,
            remote_pairing_offered: false,
        }
    };
    if new_locator {
        radio_credential =
            locator.prepare_radio_credential(&store, &mut state, prepare_credential)?;
        if radio_credential.is_none() {
            locator.save(&store, &mut state)?;
        }
        locator.resume_launch(&store, &mut state, false, &mut admin)?;
    }
    locator.retained_lifecycle(
        &system,
        &store,
        &mut state,
        RuntimeControllerOperation::RestartEnvironment,
    )?;
    let (connection, desktop_ssh) =
        attach_managed_client(&locator, &state, &prepared.canonical_root, &mut admin)?;
    let radio = if let Some(credential) = radio_credential {
        radio::register_environment(
            &credential,
            prepared.configuration.project_id(),
            &connection.resources.environment_id,
            connection.environment_generation,
            &connection.plan_fingerprint,
            &connection.runtime,
            &connection.process,
            &connection.ssh,
            locator.session.is_default(),
        )?;
        RadioLaunchStatus::ready()
    } else {
        RadioLaunchStatus::disabled()
    };
    if declare_desktop {
        let previous_declaration = locator.desktop_declaration.clone();
        super::desktop_project::register(
            desktop_ssh.host_alias(),
            prepared.configuration.project_id(),
            previous_declaration.as_ref(),
            |declaration| {
                locator.desktop_declaration = Some(declaration);
                locator.save(&store, &mut state)
            },
        );
    }
    drop(guard);
    Ok(Some(ManagedProject {
        connection,
        desktop_ssh,
        locator,
        state,
        radio,
    }))
}

fn managed_session_credential(
    request: &mut RuntimeLaunchRequest,
    prepare: impl FnOnce(
        &spacesuit_radio::RadioId,
        bool,
    ) -> Result<radio::RadioEnvironmentCredential, CommandError>,
) -> Result<radio::RadioEnvironmentCredential, CommandError> {
    let credential_ref = managed_session_credential_ref(request)?;
    let credential = prepare(&credential_ref, request.session_public_key.is_some())?;
    let public_key =
        spacesuit_core::runtime_control::normalize_ed25519_public_key(&credential.public_key)
            .ok_or_else(HostControlError::provider_contract_mismatch)?;
    if credential.credential_ref != credential_ref
        || request
            .session_public_key
            .as_ref()
            .is_some_and(|key| key != &public_key)
    {
        return Err(HostControlError::invalid(
            "the Hub's retained session credential is unavailable; recover it before retrying this launch",
        ).into());
    }
    // The locator is committed before dispatch. Replays must use that same key,
    // even if the admission reply or subsequent Hub enrollment was interrupted.
    request.session_public_key = Some(public_key);
    Ok(credential)
}

fn managed_session_credential_ref(
    request: &RuntimeLaunchRequest,
) -> Result<spacesuit_radio::RadioId, CommandError> {
    spacesuit_radio::RadioId::new(format!("creation-{}", request.idempotency_key))
        .map_err(Into::into)
}

fn wait_managed_launch(
    request: &RuntimeLaunchRequest,
    mut receipt: RuntimeLaunchReceipt,
    mut admin: impl FnMut(AdminRequest) -> Result<AdminResponse, HostControlError>,
    mut admitted: impl FnMut(&RuntimeLaunchReceipt) -> Result<(), CommandError>,
) -> Result<RuntimeLaunchReceipt, CommandError> {
    let mut selected = None;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30 * 60);
    loop {
        let identity = (receipt.operation_id.clone(), receipt.environment_id.clone());
        if selected
            .as_ref()
            .is_some_and(|expected| expected != &identity)
        {
            return Err(HostControlError::provider_contract_mismatch().into());
        }
        selected = Some(identity);
        admitted(&receipt)?;
        if receipt.stage == RuntimeLaunchStage::Completed || receipt.reason.is_some() {
            return Ok(receipt);
        }
        if std::time::Instant::now() >= deadline {
            return Err(HostControlError::invalid(
                "runtime launch is still running; run spacesuit launch again to resume waiting, or remove the environment",
            )
            .into());
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
        let observation = RuntimeOperationRequest {
            contract_version: "5.0.0".into(),
            operation: RuntimeOperationKind::ObserveOperation,
            runtime_id: request.runtime_id.clone(),
            project_id: request.project_id.clone(),
            operation_id: receipt.operation_id,
            idempotency_key: request.idempotency_key.clone(),
        };
        receipt = runtime_launch_receipt(admin(AdminRequest::RuntimeLaunchStatus {
            request: observation.clone(),
        })?)?;
        receipt.validate_for_operation(&observation, request.session_public_key.is_some())?;
    }
}

fn runtime_launch_receipt(response: AdminResponse) -> Result<RuntimeLaunchReceipt, CommandError> {
    let receipt = match response {
        AdminResponse::RuntimeLaunch { receipt } => receipt,
        AdminResponse::RuntimeLaunchFailed { reason } => {
            return Err(HostControlError::invalid(format!(
                "runtime launch is unavailable: {reason:?}; resolve the cause and run spacesuit launch again"
            ))
            .into());
        }
        _ => return Err(HostControlError::provider_contract_mismatch().into()),
    };
    Ok(receipt)
}

fn attach_managed_client(
    locator: &RuntimeEnvironmentLocator,
    state: &EnvironmentStateRecord,
    root: &Path,
    mut admin: impl FnMut(AdminRequest) -> Result<AdminResponse, HostControlError>,
) -> Result<
    (
        DockerRuntimeClientConnection,
        desktop_ssh::DesktopSshRegistration,
    ),
    CommandError,
> {
    let environment = locator
        .environment_id
        .as_ref()
        .ok_or_else(HostControlError::partial_state)?;
    let identity = desktop_ssh::prepare_identity(
        state.project_id.as_str(),
        &locator.session,
        &state.environment_id,
    )?;
    let public_key = std::str::from_utf8(identity.public_key())
        .map_err(|_| HostControlError::provider_contract_mismatch())?
        .trim()
        .to_owned();
    let AdminResponse::RuntimeClient { connection } = admin(AdminRequest::AttachRuntimeClient {
        request: DockerRuntimeClientRequest {
            contract_version: "5.0.0".into(),
            runtime_id: locator.request.runtime_id.clone(),
            project_id: state.project_id.clone(),
            environment_id: environment.clone(),
            public_key: public_key.clone(),
        },
    })?
    else {
        return Err(HostControlError::invalid(
            "the environment is ready, but client attachment did not complete",
        )
        .into());
    };
    if connection.runtime_id != locator.request.runtime_id
        || connection.resources.owner_id != state.project_id
        || &connection.resources.environment_id != environment
        || connection.public_key != public_key
        || &connection.resources.target_fingerprint != locator.target.fingerprint()
    {
        return Err(HostControlError::provider_contract_mismatch().into());
    }
    let selector = super::ssh_prepare::ConnectionSelector::new(
        root,
        state.project_id.clone(),
        state.environment_id.clone(),
        locator.session.clone(),
    )?;
    let ssh = desktop_ssh::register(&identity, connection.ssh.clone(), Some(&selector))?;
    Ok((*connection, ssh))
}

pub(super) fn managed_ssh_endpoint(
    store: &OperationsStore,
    state: &EnvironmentStateRecord,
    selector: &super::ssh_prepare::ConnectionSelector,
    root: &Path,
) -> Result<spacesuit_provider_docker::DockerDesktopSshEndpoint, CommandError> {
    let locator = RuntimeEnvironmentLocator::read(store, state)?;
    if locator.session != selector.session {
        return Err(HostControlError::provider_contract_mismatch().into());
    }
    // An authenticated existing connection needs neither Controller liveness
    // nor a comparison against current publication/configuration revisions.
    if let Some(endpoint) = desktop_ssh::verified_saved_endpoint(selector)? {
        return Ok(endpoint);
    }
    let system = DockerRadioSystem::open(locator.target.clone(), radio::radio_system_root()?)?;
    let (_, ssh) = attach_managed_client(&locator, state, root, |request| {
        system.controller_admin(&request)
    })?;
    Ok(ssh.endpoint().clone())
}

pub(crate) fn managed_app_server_requests(
    store: &OperationsStore,
    state: &EnvironmentStateRecord,
    root: &Path,
    requests: &[(&str, serde_json::Value)],
) -> Result<Vec<serde_json::Value>, CommandError> {
    let _guard = super::lock_environment_set(store)?;
    let state = store
        .read_environment(&state.project_id, &state.environment_id)?
        .ok_or_else(|| HostControlError::invalid("the selected environment is absent"))?;
    let locator = RuntimeEnvironmentLocator::read(store, &state)?;
    let selector = super::ssh_prepare::ConnectionSelector::new(
        root,
        state.project_id.clone(),
        state.environment_id.clone(),
        locator.session,
    )?;
    let endpoint = managed_ssh_endpoint(store, &state, &selector, root)?;
    let command = desktop_ssh::app_server_proxy_command(
        &desktop_ssh::selector_alias(&selector),
        &endpoint,
        &desktop_ssh::endpoint_configuration(&selector)?,
    )?;
    Ok(spacesuit_provider_docker::app_server_requests_via_proxy(
        &command, requests,
    )?)
}

fn connect_existing_managed_project(
    prepared: &PreparedProject,
    request: &LaunchRequest,
    client: &native_client::PreparedNativeClient,
) -> Result<bool, CommandError> {
    if request.rebuild {
        return Ok(false);
    }
    let store = OperationsStore::for_current_user()?;
    let guard = super::lock_environment_set(&store)?;
    let project_id = Id::new(prepared.configuration.project_id())?;
    let local_id = Id::new(spacesuit_core::environment::derive_environment_id(
        project_id.as_str(),
        &request.environment_instance,
    )?)?;
    let Some(mut state) = store
        .read_environment(&project_id, &local_id)?
        .filter(|state| state.runtime_owner.is_some())
    else {
        return Ok(false);
    };
    let mut locator = RuntimeEnvironmentLocator::read(&store, &state)?;
    let selector = super::ssh_prepare::ConnectionSelector::new(
        &prepared.canonical_root,
        project_id,
        local_id,
        locator.session.clone(),
    )?;
    let Some(endpoint) = desktop_ssh::verified_saved_endpoint(&selector)? else {
        return Ok(false);
    };
    let command = desktop_ssh::app_server_proxy_command(
        &desktop_ssh::selector_alias(&selector),
        &endpoint,
        &desktop_ssh::endpoint_configuration(&selector)?,
    )?;
    let publication = (|| {
        if prepared.configuration.project_registration_auto_update() {
            if runtime::selected_target(&prepared.configuration)? != locator.target {
                return Err(HostControlError::invalid(
                    "the selected publication runtime differs from this environment's owner",
                )
                .into());
            }
            let system =
                DockerRadioSystem::open(locator.target.clone(), radio::radio_system_root()?)?;
            project::register_project(
                prepared,
                locator.target.clone(),
                project::native_publication_mode(&prepared.configuration),
                false,
                |request| system.controller_admin(&request),
            )?;
        }
        Ok(())
    })();
    drop(guard);
    finish_managed_connection(publication, || {
        offer_managed_pairing(request, &mut locator, &mut state, |requests| {
            Ok(spacesuit_provider_docker::app_server_requests_via_proxy(
                &command, requests,
            )?)
        })?;
        client.run_with_proxy(command, prepared.canonical_root.clone())
    })?;
    Ok(true)
}

fn finish_managed_connection(
    publication: Result<(), CommandError>,
    connect: impl FnOnce() -> Result<(), CommandError>,
) -> Result<(), CommandError> {
    if let Err(error) = &publication {
        eprintln!(
            "Project publication failed: {error}. Connecting to the running environment with its applied settings."
        );
    }
    connect()?;
    // Connecting succeeds independently; the command still reports its failed
    // update instead of claiming that current settings were published/applied.
    publication
}

fn offer_managed_pairing(
    request: &LaunchRequest,
    locator: &mut RuntimeEnvironmentLocator,
    state: &mut EnvironmentStateRecord,
    app_server: impl FnMut(&[(&str, serde_json::Value)]) -> Result<Vec<serde_json::Value>, CommandError>,
) -> Result<(), CommandError> {
    if !request.can_offer_pairing() || (!request.pair && locator.remote_pairing_offered) {
        return Ok(());
    }
    let attempt = (|| {
        if remote::pair_on_connection(request.pair, request.connect, app_server)? {
            let store = OperationsStore::for_current_user()?;
            let _guard = super::lock_environment_set(&store)?;
            if store
                .read_environment(&state.project_id, &state.environment_id)?
                .as_ref()
                != Some(state)
            {
                return Err(HostControlError::partial_state().into());
            }
            locator.remote_pairing_offered = true;
            locator.save(&store, state)?;
        }
        Ok(())
    })();
    finish_pairing_attempt(attempt, request.pair)
}

impl LaunchCommand {
    #[must_use]
    pub fn normalize(self) -> LaunchRequest {
        LaunchRequest {
            project_root: self.project_root,
            overrides: self.overrides,
            rebuild: self.rebuild,
            connect: self.connect,
            pair: self.pair,
            output_format: self.launch_format,
            codex_arguments: self.codex_arguments,
            environment_instance: self.session.selected(),
        }
    }

    pub(crate) const fn output_format(&self) -> LaunchOutputFormat {
        self.launch_format
    }

    pub fn run(self) -> Result<(), CommandError> {
        let request = self.normalize();
        let project_root = resolve_project_root(request.project_root.as_deref())?;
        let overrides = request.overrides.resolve(&project_root);
        let prepared = prepare_project(&project_root, &overrides)?;
        let host_workspace = prepared.canonical_root.clone();
        let statusline = prepared.configuration.codex_statusline();
        let native_client = request
            .connect
            .then(|| {
                native_client::prepare(
                    prepared.configuration.codex_configuration(),
                    statusline,
                    &request.codex_arguments,
                )
            })
            .transpose()?;
        if let Some(client) = &native_client
            && connect_existing_managed_project(&prepared, &request, client)?
        {
            return Ok(());
        }
        runtime::validate_activation_configuration(&prepared.configuration, request.rebuild)?;
        if let Some(mut managed) = managed_project(
            &prepared,
            &request.environment_instance,
            request.rebuild,
            true,
        )? {
            let connection = &managed.connection;
            let mut provider = spacesuit_provider_docker::DockerFoundationProvider::new(
                managed.locator.target.clone(),
            );
            offer_managed_pairing(
                &request,
                &mut managed.locator,
                &mut managed.state,
                |requests| {
                    Ok(spacesuit_provider_docker::app_server_requests(
                        &mut provider,
                        &connection.resources,
                        &connection.process,
                        requests,
                    )?)
                },
            )?;
            if let Some(client) = native_client {
                return client.run_with_environment(
                    provider,
                    connection.resources.clone(),
                    connection.process.clone(),
                    host_workspace,
                );
            }
            return render_launch_result(
                &connection.resources,
                &connection.runtime,
                &connection.process,
                &managed.desktop_ssh,
                managed.radio,
                RemoteLifecycleLaunchStatus::ready(),
                None,
                request.environment_instance.clone(),
                connection.environment_generation,
                request.output_format,
            );
        }
        runtime::validate_project_radio_relaunch_transition(
            &prepared.configuration,
            &request.environment_instance,
        )?;
        if prepared.configuration.network_control_enabled() {
            desktop_ssh::reconcile();
            let controller = controller::ensure(
                &prepared,
                &overrides,
                &request.environment_instance,
                request.rebuild,
            )?;
            if request.can_offer_pairing() {
                let attempt = (|| {
                    if request.pair || !remote::pairing_was_offered(controller.resources())? {
                        let mut provider = controller.provider()?;
                        if remote::pair_on_launch(
                            &mut provider,
                            controller.resources(),
                            controller.process(),
                            request.pair,
                            request.connect,
                        )? {
                            controller.record_remote_pairing_offer()?;
                        }
                    }
                    Ok(())
                })();
                finish_pairing_attempt(attempt, request.pair)?;
            }
            if let Some(native_client) = &native_client {
                return native_client.run_with_controller(&controller, &host_workspace);
            }
            return render_launch_result(
                controller.resources(),
                controller.runtime(),
                controller.process(),
                controller.desktop_ssh(),
                controller.radio_status().clone(),
                controller.remote_lifecycle_status().clone(),
                controller.codex_update().cloned(),
                controller.environment_instance_id().clone(),
                controller.environment_generation(),
                request.output_format,
            );
        }
        let mut launched =
            activate_prepared_project(prepared, &request.environment_instance, request.rebuild)?;
        if request.can_offer_pairing() {
            let attempt = (|| {
                if (request.pair || !launched.active.remote_pairing_offered())
                    && remote::pair_on_launch(
                        &mut launched.active.provider,
                        &launched.active.resources,
                        &launched.process,
                        request.pair,
                        request.connect,
                    )?
                {
                    launched.active.mark_remote_pairing_offered()?;
                }
                Ok(())
            })();
            finish_pairing_attempt(attempt, request.pair)?;
        }
        if let Some(native_client) = &native_client {
            return native_client.run_with_launched_project(&mut launched, host_workspace);
        }
        let codex_update = launched.active.codex_update_result().cloned();
        render_launch_result(
            &launched.active.resources,
            &launched.runtime,
            &launched.process,
            &launched.desktop_ssh,
            launched.radio.clone(),
            launched.remote_lifecycle.clone(),
            codex_update,
            launched.active.environment_instance_id().clone(),
            launched.active.environment_generation(),
            request.output_format,
        )
    }
}

impl LaunchRequest {
    fn can_offer_pairing(&self) -> bool {
        let (stdin_terminal, stdout_terminal) = remote::interactive_terminal();
        remote::launch_pairing_eligible(
            self.pair,
            false,
            self.output_format == LaunchOutputFormat::Human,
            stdin_terminal,
            stdout_terminal,
        )
    }
}

fn finish_pairing_attempt(
    result: Result<(), CommandError>,
    explicit: bool,
) -> Result<(), CommandError> {
    match result {
        Err(error) if !explicit => {
            eprintln!("The environment is ready, but Remote pairing was not completed: {error}");
            Ok(())
        }
        result => result,
    }
}

#[allow(clippy::too_many_arguments)]
fn render_launch_result(
    resources: &spacesuit_provider_docker::DockerResourceSet,
    runtime: &CodexRuntimeIdentity,
    process: &AppServerProcess,
    desktop_ssh: &desktop_ssh::DesktopSshRegistration,
    radio: RadioLaunchStatus,
    remote_lifecycle: RemoteLifecycleLaunchStatus,
    codex_update: Option<runtime::CodexUpdateResult>,
    environment_instance: spacesuit_core::environment::EnvironmentInstanceId,
    environment_generation: u64,
    output_format: LaunchOutputFormat,
) -> Result<(), CommandError> {
    let resource_digest = Digest::of_json(
        &serde_json::to_value(resources).expect("the typed environment resources always serialize"),
    )?;
    let resource_record = ContractRecordReference::new(
        "IFC-BACKEND-DOCKER-PROVIDER-001",
        "1.0.0",
        "docker-resource-set",
        resources.container_ownership.resource_id.as_str(),
        resource_digest,
    )?;
    let result = LaunchResult {
        kind: LaunchResultKind::Launch,
        environment_instance,
        environment_id: resources.environment_id.clone(),
        environment_generation,
        state: LifecycleState::Ready,
        app_server_instance_id: process.app_server_instance_id.clone(),
        app_server_generation: process.process_generation,
        codex_release: runtime.release.clone(),
        codex_update,
        desktop_ssh_host: desktop_ssh.host_alias().to_owned(),
        radio,
        remote_lifecycle,
        records: vec![resource_record],
    };
    match output_format {
        LaunchOutputFormat::Human => println!(
            "{}",
            human_launch_result(&result, &resources.owner_id, &resources.container_name)
        ),
        LaunchOutputFormat::Json => println!(
            "{}",
            serde_json::to_string(&result).expect("the typed launch result always serializes")
        ),
    }
    Ok(())
}

fn human_launch_result(result: &LaunchResult, project: &Id, container: &str) -> String {
    [
        "Spacesuit environment is ready.".to_owned(),
        format!("  Project: {project}"),
        format!("  Session: {}", result.environment_instance),
        format!("  Container: {container}"),
        format!("  Codex: {}", result.codex_release),
        format!("  Desktop/Remote SSH: {}", result.desktop_ssh_host),
        format!(
            "  Slack Radio: {}",
            human_status(
                result.radio.state.as_str(),
                result.radio.error_code.as_deref()
            )
        ),
        format!(
            "  Remote lifecycle: {}",
            human_status(
                result.remote_lifecycle.state.as_str(),
                result.remote_lifecycle.error_code.as_deref(),
            )
        ),
    ]
    .join("\n")
}

fn human_status(state: &str, error_code: Option<&str>) -> String {
    match error_code {
        Some(code) => format!("{state} ({code})"),
        None => state.to_owned(),
    }
}

impl RadioLaunchState {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Ready => "ready",
            Self::Unavailable => "unavailable",
        }
    }
}

impl RemoteLifecycleLaunchState {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Ready => "ready",
            Self::Unavailable => "unavailable",
        }
    }
}

pub(crate) fn prepare_project(
    project_root: &std::path::Path,
    overrides: &ProjectConfigurationOverrides,
) -> Result<PreparedProject, CommandError> {
    let canonical_project_root = std::fs::canonicalize(project_root)
        .map_err(|_| HostControlError::invalid("project root cannot be resolved"))?;
    if !canonical_project_root.is_dir() {
        return Err(HostControlError::invalid("project root is not a directory").into());
    }
    if !canonical_project_root
        .join(".devcontainer/spacesuit.yaml")
        .is_file()
    {
        return Err(HostControlError::invalid(
            "the selected path is not an initialized Spacesuit project root",
        )
        .into());
    }
    let configuration =
        spacesuit_core::configuration::ConfigurationDocument::from_path_with_overrides(
            canonical_project_root.join(".devcontainer/spacesuit.yaml"),
            overrides,
        )?;
    Ok(PreparedProject {
        canonical_root: canonical_project_root,
        configuration,
        fresh: None,
    })
}

pub(crate) fn resolve_project_root(selected: Option<&Path>) -> Result<PathBuf, CommandError> {
    match selected {
        Some(path) => resolve_project_root_from(Some(path), Path::new(".")),
        None => {
            let current = std::env::current_dir()
                .map_err(|_| HostControlError::invalid("current directory is unavailable"))?;
            resolve_project_root_from(None, &current)
        }
    }
}

pub(super) fn resolve_project_root_from(
    selected: Option<&Path>,
    current: &Path,
) -> Result<PathBuf, CommandError> {
    let selected = match selected {
        Some(path) => {
            let root = std::fs::canonicalize(path)
                .map_err(|_| HostControlError::invalid("project root cannot be resolved"))?;
            if !root.is_dir() || !root.join(".devcontainer/spacesuit.yaml").is_file() {
                return Err(HostControlError::invalid(
                    "the selected path is not an initialized Spacesuit project root",
                )
                .into());
            }
            return Ok(root);
        }
        None => current.to_path_buf(),
    };
    let selected = std::fs::canonicalize(selected)
        .map_err(|_| HostControlError::invalid("project root cannot be resolved"))?;
    selected
        .ancestors()
        .find(|directory| directory.join(".devcontainer/spacesuit.yaml").is_file())
        .map(Path::to_path_buf)
        .ok_or_else(|| {
            HostControlError::invalid(
                "no initialized Spacesuit project was found at or above the current directory",
            )
            .into()
        })
}

pub(crate) fn activate_prepared_project(
    prepared: PreparedProject,
    environment_instance: &spacesuit_core::environment::EnvironmentInstanceId,
    rebuild: bool,
) -> Result<LaunchedProject, CommandError> {
    let store = OperationsStore::for_current_user()?;
    let environment_set = super::lock_environment_set(&store)?;
    activate_prepared_project_locked(&environment_set, prepared, environment_instance, rebuild)
}

pub(crate) fn activate_prepared_project_locked(
    environment_set: &EnvironmentSetGuard,
    mut prepared: PreparedProject,
    environment_instance: &spacesuit_core::environment::EnvironmentInstanceId,
    rebuild: bool,
) -> Result<LaunchedProject, CommandError> {
    desktop_ssh::reconcile_locked(environment_set);
    if let Some(fresh) = &prepared.fresh {
        prepared = fresh.prepare()?;
    }
    let radio_configuration = prepared
        .configuration
        .radio_enabled()
        .then(|| prepared.configuration.clone());
    let private_control_ingress =
        radio::private_control_ingress_for_activation(radio_configuration.is_some())?;
    let mut active = runtime::activate_fresh_or_retained_locked(
        environment_set,
        &prepared.canonical_root,
        prepared.configuration,
        environment_instance,
        rebuild,
        private_control_ingress,
        prepared.fresh,
    )?;
    let runtime = active.activate_codex_runtime()?;
    let clients = activate_clients(
        &mut active,
        radio_configuration.as_ref(),
        &runtime,
        Some(&prepared.canonical_root),
    )?;
    let mut launched = LaunchedProject {
        active,
        runtime,
        process: clients.process,
        desktop_ssh: clients.desktop_ssh,
        radio: clients.radio,
        remote_lifecycle: clients.remote_lifecycle,
    };
    if launched.active.fresh_registration().is_some() {
        let _ = launched.retry_fresh_registration_locked()?;
    }
    Ok(launched)
}

/// The existing official-client endpoints for one realized app-server.
pub(crate) struct CodexClientConnections {
    pub process: AppServerProcess,
    pub desktop_ssh: desktop_ssh::DesktopSshRegistration,
    pub radio: RadioLaunchStatus,
    pub remote_lifecycle: RemoteLifecycleLaunchStatus,
}

impl CodexClientConnections {
    pub(crate) fn require_ready(&self) -> Result<(), CommandError> {
        if !self.process.running
            || (self.radio != RadioLaunchStatus::ready()
                && self.radio != RadioLaunchStatus::disabled())
            || (self.remote_lifecycle != RemoteLifecycleLaunchStatus::ready()
                && self.remote_lifecycle != RemoteLifecycleLaunchStatus::disabled())
        {
            return Err(HostControlError::invalid(
                "Codex authentication was published but client reconnection is incomplete; run spacesuit launch before retrying",
            ).into());
        }
        Ok(())
    }
}

pub(crate) fn activate_clients(
    active: &mut runtime::ActiveDockerEnvironment,
    radio_configuration: Option<&spacesuit_core::configuration::ConfigurationDocument>,
    runtime: &CodexRuntimeIdentity,
    project_root: Option<&Path>,
) -> Result<CodexClientConnections, CommandError> {
    let project = active.resources.owner_id.as_str().to_owned();
    if let Some(configuration) = radio_configuration {
        radio::ensure_project_for_launch(configuration, &project)?;
    }
    activate_environment_clients(active, radio_configuration, runtime, project_root)
}

// Cached-controller launch completes project setup using the caller's current
// credentials before entering this same environment reconciliation path.
pub(super) fn activate_environment_clients(
    active: &mut runtime::ActiveDockerEnvironment,
    radio_configuration: Option<&spacesuit_core::configuration::ConfigurationDocument>,
    runtime: &CodexRuntimeIdentity,
    project_root: Option<&Path>,
) -> Result<CodexClientConnections, CommandError> {
    let project = active.resources.owner_id.as_str().to_owned();
    let remote_reconciliation = match active.discover_running_app_server(&runtime.runtime_digest)? {
        Some(_) => {
            if radio_configuration.is_some() {
                radio::reconcile_session_route(&project, active)?
            } else {
                radio::RemoteLifecycleReconciliation::default()
            }
        }
        None => {
            // Starting a missing process changes runtime state. Connecting to
            // an existing one above never consults lifecycle registration.
            if radio_configuration.is_some() {
                radio::reconcile_remote_lifecycle(&project, active)?
            } else {
                radio::reconcile_remote_only_lifecycle(active)?
            }
        }
    };
    let project_label = if active.environment_instance_id().is_default() {
        project.clone()
    } else {
        format!("{project} ({})", active.environment_instance_id().as_str())
    };
    let process = active.realize_launch_services(
        &runtime.runtime_digest,
        remote_reconciliation.app_server_process_generation,
        &project_label,
        |resources, generation| {
            remote_reconciliation.prepare_local_app_server_start(resources, generation)
        },
    )?;
    let identity = desktop_ssh::prepare_identity(
        &project,
        active.environment_instance_id(),
        &active.resources.environment_id,
    )?;
    enum RadioPreparation {
        Disabled,
        Ready(radio::RadioEnvironmentCredential),
    }

    let mut radio_preparation = match radio_configuration.as_ref() {
        None => RadioPreparation::Disabled,
        Some(configuration) => {
            // Finish the journaled replacement even if rollback replaced
            // compute again before registration settled. Its public key is
            // installed with the current environment generation below.
            let pending_credential = active
                .launch_radio_credential_ref()
                .map(|id| spacesuit_radio::RadioId::new(id.as_str().to_owned()))
                .transpose()?;
            let credential_ref = radio::owned_environment_credential_ref(
                &active.resources.environment_id,
                active.environment_generation(),
                pending_credential
                    .as_ref()
                    .or(remote_reconciliation.retained_credential_ref.as_ref()),
            )?;
            let retained = active
                .current_radio_credential_ref()
                .is_some_and(|id| id.as_str() == credential_ref.as_str())
                || remote_reconciliation.retained_credential_ref.as_ref() == Some(&credential_ref);
            active.record_radio_credential_ref(Id::new(credential_ref.as_str().to_owned())?)?;
            match radio::prepare_environment_credential(
                configuration,
                &credential_ref,
                retained,
                None,
            )? {
                Some(credential) => {
                    if credential.credential_ref != credential_ref {
                        active.record_radio_credential_repair(
                            &Id::new(credential_ref.as_str().to_owned())?,
                            Id::new(credential.credential_ref.as_str().to_owned())?,
                        )?;
                    }
                    RadioPreparation::Ready(credential)
                }
                None => return Err(HostControlError::backend_failure(false).into()),
            }
        }
    };
    let mut ready = match &radio_preparation {
        RadioPreparation::Ready(credential) => active.start_environment_ssh(
            &process,
            identity.public_key(),
            Some((&credential.public_key, active.environment_generation())),
        )?,
        RadioPreparation::Disabled => active.start_desktop_ssh(&process, identity.public_key())?,
    };
    if let RadioPreparation::Ready(credential) = &mut radio_preparation {
        let configuration =
            radio_configuration.ok_or_else(|| HostControlError::backend_failure(false))?;
        let checked = radio::prepare_environment_credential(
            configuration,
            &credential.credential_ref,
            true,
            Some(&ready),
        )?
        .ok_or_else(|| HostControlError::backend_failure(false))?;
        if checked.credential_ref != credential.credential_ref
            || checked.public_key != credential.public_key
        {
            if checked.credential_ref != credential.credential_ref {
                active.record_radio_credential_repair(
                    &Id::new(credential.credential_ref.as_str())?,
                    Id::new(checked.credential_ref.as_str())?,
                )?;
            }
            ready = active.start_environment_ssh(
                &process,
                identity.public_key(),
                Some((&checked.public_key, active.environment_generation())),
            )?;
            *credential = checked;
        }
    }
    let selector = project_root
        .map(|root| {
            super::ssh_prepare::ConnectionSelector::new(
                root,
                active.resources.owner_id.clone(),
                active.resources.environment_id.clone(),
                active.environment_instance_id().clone(),
            )
        })
        .transpose()?;
    let desktop_ssh = desktop_ssh::register(&identity, ready.clone(), selector.as_ref())?;
    let previous_declaration = active.desktop_declaration().cloned();
    super::desktop_project::register(
        desktop_ssh.host_alias(),
        &project_label,
        previous_declaration.as_ref(),
        |declaration| active.record_desktop_declaration(declaration),
    );
    let (radio, remote_lifecycle) = match radio_preparation {
        RadioPreparation::Disabled => (
            RadioLaunchStatus::disabled(),
            RemoteLifecycleLaunchStatus::from_registration(
                radio::register_remote_only_lifecycle_profile(
                    &project,
                    active,
                    &process,
                    identity.public_key(),
                    &ready,
                    runtime,
                ),
            ),
        ),
        RadioPreparation::Ready(credential) if active.fresh_claim().is_some() => {
            active.record_fresh_registration(crate::commands::fresh::FreshRegistration {
                credential,
                desktop_public_key: identity.public_key().to_vec(),
                ssh: ready.clone(),
                runtime: runtime.clone(),
                process: process.clone(),
            })?;
            (
                RadioLaunchStatus::unavailable(None),
                RemoteLifecycleLaunchStatus::unavailable(None),
            )
        }
        RadioPreparation::Ready(credential) => {
            let prior_environment_generation = active.environment_generation();
            let remote_lifecycle = radio::register_remote_lifecycle_profile(
                &credential,
                &project,
                active,
                &process,
                identity.public_key(),
                &ready,
                runtime,
            );
            if active.environment_generation() != prior_environment_generation {
                ready = active.start_environment_ssh(
                    &process,
                    identity.public_key(),
                    Some((&credential.public_key, active.environment_generation())),
                )?;
            }
            radio::register_environment(
                &credential,
                &project,
                &active.resources.environment_id,
                active.environment_generation(),
                active.plan_fingerprint(),
                runtime,
                &process,
                &ready,
                active.environment_instance_id().is_default(),
            )?;
            if remote_lifecycle.is_ok()
                && let Some(retired) = active.superseded_radio_credential_ref().cloned()
                && radio::retire_superseded_environment_credential(
                    &project,
                    &active.resources.environment_id,
                    active.environment_generation(),
                    &credential.credential_ref,
                    &retired,
                )?
            {
                active.complete_radio_credential_replacement(
                    &retired,
                    &Id::new(credential.credential_ref.as_str().to_owned())?,
                )?;
            }
            (
                RadioLaunchStatus::ready(),
                RemoteLifecycleLaunchStatus::from_registration(remote_lifecycle),
            )
        }
    };
    Ok(CodexClientConnections {
        process,
        desktop_ssh,
        radio,
        remote_lifecycle,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use spacesuit_core::{
        environment::EnvironmentInstanceId,
        host_control::{HostControlError, Id},
        operations::LifecycleState,
    };
    use spacesuit_radio::{RadioError, RadioErrorCode};

    use crate::commands::radio;

    use super::{
        CommandError, LaunchResult, LaunchResultKind, RadioLaunchStatus,
        RemoteLifecycleLaunchStatus, human_launch_result,
    };

    #[test]
    fn client_connection_is_independent_of_publication_success() {
        for failed_publication in [false, true] {
            let mut connected = false;
            let publication = if failed_publication {
                Err(HostControlError::invalid("publication unavailable").into())
            } else {
                Ok(())
            };
            let result = super::finish_managed_connection(publication, || {
                connected = true;
                Ok(())
            });
            assert!(connected);
            assert_eq!(result.is_err(), failed_publication);
        }
        assert!(
            super::finish_managed_connection(Ok(()), || {
                Err(HostControlError::invalid("connection unavailable").into())
            })
            .is_err()
        );
    }

    fn managed_fixture() -> (
        super::super::tests::TestDirectory,
        super::OperationsStore,
        super::EnvironmentStateRecord,
        super::RuntimeEnvironmentLocator,
    ) {
        use super::*;
        let directory = super::super::tests::TestDirectory::new();
        let root = directory.path().join("state");
        let store = OperationsStore::open(&root).unwrap();
        let project = Id::new("fixture-project").unwrap();
        let session = EnvironmentInstanceId::default();
        let local_id = Id::new(
            spacesuit_core::environment::derive_environment_id(project.as_str(), &session).unwrap(),
        )
        .unwrap();
        let mut state = EnvironmentStateRecord::new(
            project.clone(),
            local_id,
            LifecycleState::Creating,
            None,
            ResolvedSchemaVersions::current(),
            None,
            None,
            None,
            None,
            Vec::new(),
            current_timestamp(),
        )
        .unwrap();
        let locator = RuntimeEnvironmentLocator {
            target: DockerTarget::new(
                spacesuit_provider_docker::DockerProduct::DockerDesktop,
                "default",
            )
            .unwrap(),
            session,
            request: RuntimeLaunchRequest {
                contract_version: "5.0.0".into(),
                operation: CreateRuntimeOperation::Create,
                runtime_id: Id::new(radio::LOCAL_RUNTIME_ID).unwrap(),
                project_id: project,
                definition_revision: 1,
                idempotency_key: Id::new("fixture-launch").unwrap(),
                source_ref: None,
                session_public_key: None,
                publication_id: Some(Id::new("published-inputs").unwrap()),
            },
            environment_id: None,
            operation_id: None,
            launch_retry: None,
            retained_request: None,
            radio_credential_pending: false,
            desktop_declaration: None,
            remote_pairing_offered: false,
        };
        locator.save(&store, &mut state).unwrap();
        (directory, store, state, locator)
    }

    // TC-INT-HOST-CONTROL-001 I09 / TC-SEC-HOST-CONTROL-001 S09:
    // a native launch retains the Hub's public key before dispatch, and a
    // restart recovers that exact identity without receiving private material.
    #[test]
    fn managed_radio_launch_replays_the_retained_hub_identity() {
        use super::*;
        use base64::Engine as _;
        let (directory, store, mut state, mut locator) = managed_fixture();
        locator.radio_credential_pending = true;
        let key = |byte| {
            let mut bytes = b"\0\0\0\x0bssh-ed25519\0\0\0\x20".to_vec();
            bytes.extend([byte; 32]);
            format!(
                "ssh-ed25519 {}",
                base64::engine::general_purpose::STANDARD.encode(bytes)
            )
        };
        let original_key = key(7);
        let credential = radio::RadioEnvironmentCredential {
            credential_ref: managed_session_credential_ref(&locator.request).unwrap(),
            public_key: format!("{original_key} fixture\n").into_bytes(),
        };
        // Failure to persist intent must prevent credential allocation.
        let blocked_root = directory.path().join("blocked-state");
        let blocked_store = OperationsStore::open(&blocked_root).unwrap();
        std::fs::write(&blocked_root, b"unavailable store").unwrap();
        assert!(
            locator
                .prepare_radio_credential(&blocked_store, &mut state, |_, _| panic!(
                    "credential allocation requires durable intent"
                ),)
                .is_err()
        );

        let project = state.project_id.clone();
        let environment = state.environment_id.clone();
        // The Hub may allocate the key even when its acknowledgement is lost.
        assert!(
            locator
                .prepare_radio_credential(&store, &mut state, |reference, retained| {
                    let saved = store
                        .read_environment(&project, &environment)
                        .unwrap()
                        .unwrap();
                    let pending = RuntimeEnvironmentLocator::read(&store, &saved).unwrap();
                    assert!(pending.radio_credential_pending);
                    assert!(pending.request.session_public_key.is_none());
                    assert_eq!(
                        &managed_session_credential_ref(&pending.request).unwrap(),
                        reference
                    );
                    assert_eq!(reference, &credential.credential_ref);
                    assert!(!retained);
                    Err(HostControlError::backend_failure(true).into())
                })
                .is_err()
        );
        let mut reopened = RuntimeEnvironmentLocator::read(&store, &state).unwrap();
        assert!(
            reopened
                .resume_launch(&store, &mut state, true, |_| {
                    panic!("launch cannot precede retained credential preparation")
                })
                .is_err()
        );
        let recovered = reopened
            .prepare_radio_credential(&store, &mut state, |reference, retained| {
                assert_eq!(reference, &credential.credential_ref);
                assert!(!retained);
                Ok(credential.clone())
            })
            .unwrap();
        assert_eq!(recovered, Some(credential.clone()));
        let mut reopened = RuntimeEnvironmentLocator::read(&store, &state).unwrap();
        assert!(!reopened.radio_credential_pending);
        assert_eq!(
            reopened.request.session_public_key.as_deref(),
            Some(original_key.as_str())
        );
        let original_request = reopened.request.clone();
        let recovered = managed_session_credential(&mut reopened.request, |reference, retained| {
            assert!(retained);
            assert_eq!(reference, &credential.credential_ref);
            Ok(credential.clone())
        })
        .unwrap();
        assert_eq!(recovered, credential);
        assert_eq!(reopened.request, original_request);
        for replacement in [
            radio::RadioEnvironmentCredential {
                credential_ref: credential.credential_ref.clone(),
                public_key: key(8).into_bytes(),
            },
            radio::RadioEnvironmentCredential {
                credential_ref: spacesuit_radio::RadioId::new("different-credential").unwrap(),
                public_key: original_key.as_bytes().to_vec(),
            },
        ] {
            assert!(
                managed_session_credential(&mut reopened.request, |_, _| Ok(replacement)).is_err()
            );
            assert_eq!(reopened.request, original_request);
        }
        assert!(
            managed_session_credential(&mut reopened.request, |_, _| {
                Err(HostControlError::backend_failure(true).into())
            })
            .is_err()
        );
        assert_eq!(
            RuntimeEnvironmentLocator::read(&store, &state)
                .unwrap()
                .request,
            original_request
        );
    }

    // C11/I03/I13: native restarts replay the retained request, including a
    // lost acknowledgement; the local locator never grants native ownership.
    #[test]
    fn managed_requests_survive_client_exit_and_preserve_controller_identity() {
        use super::*;
        use spacesuit_core::runtime_control::{RuntimeLaunchDisposition, RuntimeLaunchOperation};
        let (directory, store, state, locator) = managed_fixture();
        let root = directory.path().join("state");
        assert_eq!(
            observe_managed_environment(
                &locator,
                &state,
                |_| panic!("an unacknowledged intent cannot be observed by admitting it"),
                |_| panic!("an unacknowledged intent has no environment to inspect"),
            )
            .unwrap()
            .lifecycle,
            LifecycleState::Creating
        );
        drop(store);
        let store = OperationsStore::open(&root).unwrap();
        let mut state = store
            .read_environment(&state.project_id, &state.environment_id)
            .unwrap()
            .unwrap();
        let mut reopened = RuntimeEnvironmentLocator::read(&store, &state).unwrap();
        assert_eq!(reopened.request, locator.request);
        let complete = RuntimeLaunchReceipt {
            contract_version: "5.0.0".into(),
            operation: RuntimeLaunchOperation::CreateRuntimeEnvironment,
            runtime_id: locator.request.runtime_id.clone(),
            project_id: locator.request.project_id.clone(),
            idempotency_key: locator.request.idempotency_key.clone(),
            operation_id: Id::new("runtime-operation").unwrap(),
            environment_id: Id::new("runtime-environment").unwrap(),
            definition_revision: 1,
            stage: RuntimeLaunchStage::Completed,
            attempt: 1,
            cancellation_requested: false,
            disposition: RuntimeLaunchDisposition::Retained,
            retryable: false,
            reason: None,
            session_endpoint: None,
        };
        let mut calls = 0;
        let creation = reopened.request.clone();
        let result = reopened
            .resume_launch(&store, &mut state, true, |request| {
                calls += 1;
                match request {
                    AdminRequest::LaunchRuntime { request } => {
                        assert_eq!(request, creation);
                        if calls == 1 {
                            return Err(HostControlError::backend_failure(true));
                        }
                        let mut admitted = complete.clone();
                        admitted.stage = RuntimeLaunchStage::Admitted;
                        admitted.disposition = RuntimeLaunchDisposition::Reserved;
                        Ok(AdminResponse::RuntimeLaunch { receipt: admitted })
                    }
                    AdminRequest::RuntimeLaunchStatus { request } => {
                        assert_eq!(request.operation_id, complete.operation_id);
                        assert_eq!(request.project_id, creation.project_id);
                        let mut observed = complete.clone();
                        observed.operation = RuntimeLaunchOperation::ObserveOperation;
                        Ok(AdminResponse::RuntimeLaunch { receipt: observed })
                    }
                    _ => panic!("unexpected owner operation"),
                }
            })
            .unwrap();
        assert_eq!(calls, 3);
        assert_eq!(result.environment_id, complete.environment_id);
        let mut resumed = RuntimeEnvironmentLocator::read(&store, &state).unwrap();
        assert_eq!(resumed.request, creation);
        assert_eq!(
            resumed
                .resume_launch(&store, &mut state, true, |request| {
                    let AdminRequest::LaunchRuntime { request } = request else {
                        panic!("completed creation must replay its saved request")
                    };
                    assert_eq!(request, creation);
                    Ok(AdminResponse::RuntimeLaunch {
                        receipt: complete.clone(),
                    })
                })
                .unwrap(),
            complete
        );
        let mut crossed = complete.clone();
        crossed.project_id = Id::new("another-project").unwrap();
        assert!(
            reopened
                .resume_launch(&store, &mut state, true, |_| Ok(
                    AdminResponse::RuntimeLaunch {
                        receipt: crossed.clone()
                    }
                ))
                .is_err()
        );
        assert_eq!(reopened.operation_id.as_ref(), Some(&complete.operation_id));
        assert_eq!(
            find_managed_environment(&store, &state.project_id, &complete.environment_id)
                .unwrap()
                .unwrap(),
            state
        );
        assert!(
            find_managed_environment(
                &store,
                &state.project_id,
                &Id::new("unrelated-environment").unwrap()
            )
            .unwrap()
            .is_none()
        );
        for (operation, lifecycle, outcome, running) in [
            (
                RuntimeControllerOperation::StopEnvironment,
                LifecycleState::Stopped,
                RuntimeControllerOutcome::StoppedRetained,
                false,
            ),
            (
                RuntimeControllerOperation::RestartEnvironment,
                LifecycleState::Ready,
                RuntimeControllerOutcome::Restarted,
                true,
            ),
        ] {
            let request = RuntimeControllerRequest {
                contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.into(),
                operation,
                runtime_id: reopened.request.runtime_id.clone(),
                project_id: Some(state.project_id.clone()),
                environment_id: complete.environment_id.clone(),
                profile_generation: Some(1),
                expected_environment_generation: Some(1),
                idempotency_key: project::operation_key("fixture-lifecycle").unwrap(),
                retain_state: (!running).then_some(true),
            };
            reopened.retained_request = Some(request.clone());
            reopened.save(&store, &mut state).unwrap();
            assert!(
                reopened
                    .complete_retained_request(&store, &mut state, |_| Err(
                        HostControlError::backend_failure(true)
                    ))
                    .is_err()
            );
            let mut reopened = RuntimeEnvironmentLocator::read(&store, &state).unwrap();
            assert_eq!(reopened.retained_request.as_ref(), Some(&request));
            let receipt = RuntimeControllerReceipt {
                contract_version: request.contract_version.clone(),
                idempotency_key: request.idempotency_key.clone(),
                outcome,
                runtime_id: request.runtime_id.clone(),
                project_id: request.project_id.clone(),
                environment_id: request.environment_id.clone(),
                environment_generation: Some(if running { 2 } else { 1 }),
                app_server_process_generation: Some(1),
                running: Some(running),
                retained_workspace: Some(true),
                retained_codex_home: Some(true),
                ownership_fingerprint: Some(Digest::of_text("owned resources")),
                error_code: None,
                retryable: None,
            };
            reopened
                .complete_retained_request(&store, &mut state, |sent| {
                    assert_eq!(
                        sent,
                        &RuntimeControllerControlRequest::Runtime {
                            request: Box::new(RuntimeControllerRemoteRequest::Retained(
                                request.clone()
                            )),
                        }
                    );
                    Ok(RuntimeControllerControlResponse::Runtime {
                        receipt: Box::new(RuntimeControllerRemoteReceipt::Retained(
                            receipt.clone(),
                        )),
                    })
                })
                .unwrap();
            let observed = observe_managed_environment(
                &reopened,
                &state,
                |request| {
                    let AdminRequest::RuntimeLaunchStatus { request } = request else {
                        panic!("status must not create or mutate")
                    };
                    assert_eq!(Some(&request.operation_id), reopened.operation_id.as_ref());
                    let mut observed = complete.clone();
                    observed.operation = RuntimeLaunchOperation::ObserveOperation;
                    Ok(AdminResponse::RuntimeLaunch { receipt: observed })
                },
                |environment| {
                    assert_eq!(environment, &complete.environment_id);
                    let mut current = receipt.clone();
                    current.outcome = RuntimeControllerOutcome::Observed;
                    Ok(Some(current))
                },
            )
            .unwrap();
            assert_eq!(observed.lifecycle, lifecycle);
            assert_eq!(observed.environment_id, complete.environment_id);
            assert_eq!(
                observed.environment_generation,
                receipt.environment_generation
            );
            let saved = store
                .read_environment(&state.project_id, &state.environment_id)
                .unwrap()
                .unwrap();
            assert_eq!(saved.lifecycle, lifecycle);
            assert!(
                RuntimeEnvironmentLocator::read(&store, &saved)
                    .unwrap()
                    .retained_request
                    .is_none()
            );
        }
        assert!(
            observe_managed_environment(
                &reopened,
                &state,
                |_| Err(HostControlError::backend_failure(true)),
                |_| panic!("unavailable creation status cannot establish readiness"),
            )
            .is_err()
        );
        let mut failed = complete.clone();
        failed.operation = RuntimeLaunchOperation::ObserveOperation;
        failed.stage = RuntimeLaunchStage::FailedRetained;
        failed.reason = Some(spacesuit_core::runtime_control::RuntimeLaunchReason::FailedRetained);
        failed.retryable = true;
        let observed = observe_managed_environment(
            &reopened,
            &state,
            |_| {
                Ok(AdminResponse::RuntimeLaunch {
                    receipt: failed.clone(),
                })
            },
            |_| panic!("an unfinished creation has no retained registration"),
        )
        .unwrap();
        assert_eq!(observed.lifecycle, LifecycleState::Failed);
        assert_eq!(observed.environment_generation, None);
        let mut absent = state.clone();
        absent.lifecycle = LifecycleState::Absent;
        assert!(store.remove_inert_environment(&absent).is_err());
        let mut native_graph = state;
        native_graph.image = Some(spacesuit_core::operations::ImageCompatibility {
            digest: Digest::of_text("image"),
            architecture: spacesuit_core::operations::TargetArchitecture::Amd64,
            evidence: native_graph.runtime_owner.clone().unwrap(),
            verdict: spacesuit_core::operations::CompatibilityVerdict::Compatible,
        });
        assert!(native_graph.validate().is_err());
    }

    // TC-INT-HOST-CONTROL-001 I03/I05/I13: another launch resumes failed
    // creation, and lost replies retain one request and environment identity.
    #[test]
    fn managed_launch_retries_reported_failure_and_replays_lost_reply() {
        use super::*;
        use spacesuit_core::runtime_control::{
            RuntimeLaunchDisposition, RuntimeLaunchOperation, RuntimeLaunchReason,
        };
        let (_directory, store, mut state, mut locator) = managed_fixture();
        let local_id = state.environment_id.clone();
        let mut failed = RuntimeLaunchReceipt {
            contract_version: "5.0.0".into(),
            operation: RuntimeLaunchOperation::CreateRuntimeEnvironment,
            runtime_id: locator.request.runtime_id.clone(),
            project_id: locator.request.project_id.clone(),
            idempotency_key: locator.request.idempotency_key.clone(),
            operation_id: Id::new("runtime-operation").unwrap(),
            environment_id: Id::new("runtime-environment").unwrap(),
            definition_revision: 1,
            stage: RuntimeLaunchStage::FailedRetained,
            attempt: 1,
            cancellation_requested: false,
            disposition: RuntimeLaunchDisposition::Retained,
            retryable: true,
            reason: Some(RuntimeLaunchReason::FailedRetained),
            session_endpoint: None,
        };
        let error = locator
            .resume_launch(&store, &mut state, false, |request| {
                assert!(matches!(request, AdminRequest::LaunchRuntime { .. }));
                Ok(AdminResponse::RuntimeLaunch {
                    receipt: failed.clone(),
                })
            })
            .unwrap_err();
        assert!(error.to_string().contains("run spacesuit launch again"));
        for successful in [false, true] {
            let mut pending = None;
            let mut locator = RuntimeEnvironmentLocator::read(&store, &state).unwrap();
            assert!(
                locator
                    .resume_launch(&store, &mut state, true, |request| {
                        match request {
                            AdminRequest::LaunchRuntime { .. } => {
                                Ok(AdminResponse::RuntimeLaunch {
                                    receipt: failed.clone(),
                                })
                            }
                            AdminRequest::RetryRuntimeLaunch { request } => {
                                assert_eq!(request.operation_id, failed.operation_id);
                                let saved = store
                                    .read_environment(&failed.project_id, &local_id)
                                    .unwrap()
                                    .unwrap();
                                assert_eq!(
                                    RuntimeEnvironmentLocator::read(&store, &saved)
                                        .unwrap()
                                        .launch_retry
                                        .as_ref(),
                                    Some(&request)
                                );
                                if let Some(previous) = &pending {
                                    assert_eq!(&request, previous);
                                }
                                pending = Some(request);
                                Err(HostControlError::backend_failure(true))
                            }
                            _ => panic!("unexpected launch request"),
                        }
                    })
                    .is_err()
            );
            let request = pending.unwrap();
            let mut locator = RuntimeEnvironmentLocator::read(&store, &state).unwrap();
            let mut completed = failed.clone();
            completed.attempt = failed.attempt + 1;
            let result = locator.resume_launch(&store, &mut state, true, |sent| match sent {
                AdminRequest::RetryRuntimeLaunch { request: sent } => {
                    assert_eq!(sent, request);
                    let mut receipt = completed.clone();
                    receipt.operation = RuntimeLaunchOperation::RetryRuntimeEnvironment;
                    receipt.idempotency_key = request.idempotency_key.clone();
                    receipt.stage = RuntimeLaunchStage::Admitted;
                    receipt.disposition = RuntimeLaunchDisposition::Reserved;
                    receipt.reason = None;
                    receipt.retryable = false;
                    Ok(AdminResponse::RuntimeLaunch { receipt })
                }
                AdminRequest::RuntimeLaunchStatus { request } => {
                    completed.operation = RuntimeLaunchOperation::ObserveOperation;
                    completed.idempotency_key = request.idempotency_key;
                    if successful {
                        completed.stage = RuntimeLaunchStage::Completed;
                        completed.reason = None;
                        completed.retryable = false;
                    }
                    Ok(AdminResponse::RuntimeLaunch {
                        receipt: completed.clone(),
                    })
                }
                _ => panic!("waiting for one attempt cannot start another"),
            });
            assert_eq!(result.is_ok(), successful);
            let saved = RuntimeEnvironmentLocator::read(&store, &state).unwrap();
            assert!(saved.launch_retry.is_none());
            assert_eq!(saved.environment_id.as_ref(), Some(&failed.environment_id));
            failed.attempt = completed.attempt;
        }
    }

    // TC-INT-HOST-CONTROL-001 I08/I13: consent and the original deletion
    // survive lost replies and interrupted client/metadata cleanup.
    #[test]
    fn managed_removal_rechecks_consent_and_retries_local_cleanup() {
        use super::*;
        let (_directory, store, mut state, mut locator) = managed_fixture();
        locator.environment_id = Some(Id::new("runtime-environment").unwrap());
        state.lifecycle = LifecycleState::Ready;
        locator.save(&store, &mut state).unwrap();
        let mut neighbor = state.clone();
        neighbor.environment_id = Id::new("another-environment").unwrap();
        neighbor.runtime_owner = None;
        store.write_environment(&neighbor).unwrap();
        let preview = DestructivePreview::new(
            DestructiveOperation::Remove,
            OperationScope::Environment {
                project_id: state.project_id.clone(),
                environment_id: locator.environment_id.clone().unwrap(),
            },
            Some(Digest::of_text("confirmed-plan")),
            vec![
                DurabilityScope::Compute,
                DurabilityScope::Workspace,
                DurabilityScope::CodexSession,
                DurabilityScope::Engine,
            ],
            &[],
        )
        .unwrap();
        let present = AdminResponse::RuntimeRemovalPreview {
            runtime_id: locator.request.runtime_id.clone(),
            fence: Some(DockerControllerEnvironmentFence {
                profile_id: Id::new("runtime-profile").unwrap(),
                profile_generation: 1,
                environment_generation: 1,
            }),
            preview: Box::new(preview.clone()),
        };
        let mut changed = preview.clone();
        changed.plan_fingerprint = Some(Digest::of_text("changed-plan"));
        assert!(
            locator
                .remove(
                    &store,
                    &mut state,
                    &changed,
                    |_| Ok(present.clone()),
                    |_| panic!("changed consent cannot delete"),
                    |_, _| panic!("changed consent cannot detach"),
                )
                .is_err()
        );
        assert!(locator.retained_request.is_none());
        assert!(
            locator
                .remove(
                    &store,
                    &mut state,
                    &preview,
                    |_| Ok(present.clone()),
                    |_| Err(HostControlError::backend_failure(true)),
                    |_, _| panic!("unknown deletion cannot detach"),
                )
                .is_err()
        );
        let request = locator.retained_request.clone().unwrap();
        let response = RuntimeControllerControlResponse::Runtime {
            receipt: Box::new(RuntimeControllerRemoteReceipt::Retained(
                RuntimeControllerReceipt {
                    contract_version: request.contract_version.clone(),
                    idempotency_key: request.idempotency_key.clone(),
                    outcome: RuntimeControllerOutcome::Deleted,
                    runtime_id: request.runtime_id.clone(),
                    project_id: request.project_id.clone(),
                    environment_id: request.environment_id.clone(),
                    environment_generation: request.expected_environment_generation,
                    app_server_process_generation: None,
                    running: Some(false),
                    retained_workspace: Some(false),
                    retained_codex_home: Some(false),
                    ownership_fingerprint: None,
                    error_code: None,
                    retryable: None,
                },
            )),
        };
        let empty = DestructivePreview::new(
            DestructiveOperation::Remove,
            preview.scope.clone(),
            None,
            preview.selected_scopes.clone(),
            &[],
        )
        .unwrap();
        let absent = AdminResponse::RuntimeRemovalPreview {
            runtime_id: locator.request.runtime_id.clone(),
            fence: None,
            preview: Box::new(empty.clone()),
        };
        let original = RuntimeControllerControlRequest::Runtime {
            request: Box::new(RuntimeControllerRemoteRequest::Retained(request.clone())),
        };
        for detach_succeeds in [false, true] {
            let mut reopened = RuntimeEnvironmentLocator::read(&store, &state).unwrap();
            assert_eq!(reopened.retained_request.as_ref(), Some(&request));
            let result = reopened.remove(
                &store,
                &mut state,
                &empty,
                |_| Ok(absent.clone()),
                |sent| {
                    assert_eq!(sent, &original);
                    Ok(response.clone())
                },
                |_, saved| {
                    assert_eq!(saved.lifecycle, LifecycleState::Ready);
                    if detach_succeeds {
                        Ok(())
                    } else {
                        Err(HostControlError::backend_failure(true).into())
                    }
                },
            );
            assert_eq!(result.is_ok(), detach_succeeds);
            assert_eq!(
                store
                    .read_environment(&state.project_id, &state.environment_id)
                    .unwrap()
                    .is_none(),
                detach_succeeds
            );
        }
        assert_eq!(
            store
                .read_environment(&neighbor.project_id, &neighbor.environment_id)
                .unwrap(),
            Some(neighbor)
        );

        // Resume the final metadata step even if its immutable record was
        // removed before an interrupted state-file deletion.
        locator.retained_request = None;
        locator.save(&store, &mut state).unwrap();
        store
            .remove_contract_record(state.runtime_owner.as_ref().unwrap())
            .unwrap();
        remove_managed_environment(&store, &mut state, &empty).unwrap();
        assert!(
            store
                .read_environment(&state.project_id, &state.environment_id)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn human_launch_output_is_concise_and_explains_degraded_services() {
        let result = LaunchResult {
            kind: LaunchResultKind::Launch,
            environment_instance: EnvironmentInstanceId::default(),
            environment_id: Id::new("environment-1").unwrap(),
            environment_generation: 1,
            state: LifecycleState::Ready,
            app_server_instance_id: Id::new("app-server-1").unwrap(),
            app_server_generation: 1,
            codex_release: "0.151.0".to_owned(),
            codex_update: None,
            desktop_ssh_host: "spacesuit-example".to_owned(),
            radio: RadioLaunchStatus::unavailable(Some(&CommandError::from(
                HostControlError::backend_failure(true),
            ))),
            remote_lifecycle: RemoteLifecycleLaunchStatus::ready(),
            records: Vec::new(),
        };

        assert_eq!(
            human_launch_result(
                &result,
                &Id::new("example").unwrap(),
                "spacesuit-example-a1b2c3",
            ),
            "Spacesuit environment is ready.\n  Project: example\n  Session: default\n  Container: spacesuit-example-a1b2c3\n  Codex: 0.151.0\n  Desktop/Remote SSH: spacesuit-example\n  Slack Radio: unavailable (OPS_BACKEND_FAILURE)\n  Remote lifecycle: ready"
        );
    }

    #[test]
    fn radio_launch_status_is_typed_and_content_free() {
        assert_eq!(
            serde_json::to_value(RadioLaunchStatus::disabled()).unwrap(),
            json!({ "state": "disabled" })
        );
        assert_eq!(
            serde_json::to_value(RadioLaunchStatus::ready()).unwrap(),
            json!({ "state": "ready" })
        );

        let error = CommandError::from(RadioError::new(
            RadioErrorCode::ProviderUnavailable,
            true,
            "provider details must not enter launch output",
        ));
        assert_eq!(
            serde_json::to_value(RadioLaunchStatus::unavailable(Some(&error))).unwrap(),
            json!({
                "state": "unavailable",
                "errorCode": "RAD_PROVIDER_UNAVAILABLE"
            })
        );
    }

    #[test]
    fn optional_lifecycle_status_is_explicit_without_changing_radio_status() {
        let radio = RadioLaunchStatus::ready();
        assert_eq!(
            serde_json::to_value(radio).unwrap(),
            json!({ "state": "ready" })
        );

        let status = RemoteLifecycleLaunchStatus::from_registration(Err(CommandError::from(
            HostControlError::backend_failure(false),
        )));
        assert_eq!(
            serde_json::to_value(status).unwrap(),
            json!({ "state": "unavailable", "errorCode": "OPS_BACKEND_FAILURE" })
        );
        assert_eq!(
            serde_json::to_value(RemoteLifecycleLaunchStatus::from_registration(Ok(
                radio::RemoteLifecycleRegistration::Disabled,
            )))
            .unwrap(),
            json!({ "state": "disabled" })
        );
        assert_eq!(
            serde_json::to_value(RemoteLifecycleLaunchStatus::from_registration(Ok(
                radio::RemoteLifecycleRegistration::Stopped,
            )))
            .unwrap(),
            json!({ "state": "unavailable" })
        );
        assert_eq!(
            serde_json::to_value(RemoteLifecycleLaunchStatus::from_registration(Ok(
                radio::RemoteLifecycleRegistration::Ready,
            )))
            .unwrap(),
            json!({ "state": "ready" })
        );
    }
}
