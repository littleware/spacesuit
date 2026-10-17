use spacesuit_runtime::ControllerAdministration;
use std::path::PathBuf;

use clap::{Args, Subcommand, ValueEnum};
use jiff::Timestamp;
use serde::Serialize;
use serde_json::json;
use spacesuit_core::{
    backend::{ProviderFailure, RuntimeResources},
    configuration::{ConfigurationDocument, Digest},
    environment::EnvironmentInstanceId,
    host_control::{
        HostControlError, Id, Journal, JournalEvent, ProviderDisposition, TerminalDisposition,
    },
    operations::{EnvironmentStateRecord, LifecycleState, OperationsStore},
    projections::{
        AuthenticationCapture, AuthenticationDelivery, AuthenticationMaterialization,
        AuthenticationSnapshot, AuthenticationWarning, ProjectionFile, SourceVersion,
        capture_authentication, compile_recorded_projection_manifest,
        configured_authentication_intent, inspect_authentication_source,
        prepare_generated_projection_files,
    },
    runtime_control::DeleteClaim,
};
use spacesuit_provider_docker::{
    DockerFoundationProvider, DockerFoundationRequest, DockerResourceSet,
};

use crate::commands::{
    CommandError,
    foundation::{self, CodexClientConnections, PreparedProject},
    radio,
    runtime::{
        self, DockerOperationRecord, invoke_foundation, load_docker_operation_record,
        persist_docker_operation_state, provider_failure, workspace_response,
    },
};

use super::{lock_unchanged_environment, selected_state};

#[derive(Clone, Debug, Args)]
pub struct ProjectCommand {
    /// Select readable output or the complete JSON response.
    #[arg(long, global = true, value_enum, default_value_t = OperationFormat::Human)]
    format: OperationFormat,

    #[command(subcommand)]
    action: ProjectAction,
}

#[derive(Clone, Debug, Subcommand)]
enum ProjectAction {
    /// Save selected inputs for later runtime launch, without creating an environment.
    Register {
        #[arg(long = "project", value_name = "PATH", value_parser = crate::commands::native_path::parse)]
        root: Option<PathBuf>,
        /// Rebuild the selected Compose image before saving the project.
        #[arg(long)]
        rebuild: bool,
        /// Explicitly refresh selected Kubernetes live sources from this host.
        #[arg(long)]
        refresh_sources: bool,
    },
    /// List projects registered with the Runtime Controller.
    List,
    /// Forget the saved launch definition; existing environments are retained.
    Unregister { project_id: String },
}

impl ProjectCommand {
    pub fn run(self) -> Result<(), CommandError> {
        use spacesuit_runtime::ControllerAdminResponse;
        let response = match self.action {
            ProjectAction::Register {
                root,
                rebuild,
                refresh_sources,
            } => {
                let root = foundation::resolve_project_root(root.as_deref())?;
                let prepared = foundation::prepare_project(&root, &Default::default())?;
                let project = crate::commands::runtime::register_prepared_project(
                    &prepared.canonical_root,
                    &prepared.configuration,
                    rebuild,
                    refresh_sources,
                )?;
                ControllerAdminResponse::ProjectRegistered { project }
            }
            ProjectAction::List => ControllerAdminResponse::Projects {
                projects: runtime::registered_projects()?,
            },
            ProjectAction::Unregister { project_id } => {
                let project_id = Id::new(project_id)?;
                runtime::unregister_project(project_id.clone())?;
                ControllerAdminResponse::ProjectUnregistered { project_id }
            }
        };
        if matches!(response, ControllerAdminResponse::Failed { .. }) {
            return Err(HostControlError::backend_rejected(
                "project operation was rejected".to_owned(),
            )
            .into());
        }
        println!("{}", render_project_response(&response, self.format)?);
        Ok(())
    }
}

fn render_project_response(
    response: &spacesuit_runtime::ControllerAdminResponse,
    format: OperationFormat,
) -> Result<String, CommandError> {
    use spacesuit_runtime::ControllerAdminResponse;

    let human = match response {
        ControllerAdminResponse::ProjectRegistered { project } => format!(
            "Registered project {}.\nSaved inputs for later launch; no environment was created.\nAfter launch, set up Codex Remote with spacesuit remote pair --session NAME or @Spacesuit /remote pair in its Slack task thread. Pairing is per environment; reuse it for more tasks.",
            project.project_id
        ),
        ControllerAdminResponse::Projects { projects } if projects.is_empty() => {
            "No registered projects.".to_owned()
        }
        ControllerAdminResponse::Projects { projects } => projects
            .iter()
            .map(|project| {
                format!(
                    "Project {} ({})",
                    project.project_id,
                    if project.available {
                        "available"
                    } else {
                        "unavailable"
                    }
                )
            })
            .collect::<Vec<_>>()
            .join("\n"),
        ControllerAdminResponse::ProjectUnregistered { project_id } => {
            format!("Unregistered project {project_id}.\nExisting environments were retained.")
        }
        _ => return Err(HostControlError::invalid("unexpected project operation response").into()),
    };
    Ok(match format {
        OperationFormat::Human => human,
        OperationFormat::Json => serde_json::to_string(response)
            .expect("validated project operation output always serializes"),
    })
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, ValueEnum)]
pub(super) enum OperationFormat {
    #[default]
    Human,
    Json,
}

#[derive(Clone, Debug, Args)]
pub struct ListCommand {
    /// Select one project from a configuration; omit all selectors for global scope.
    #[arg(long, value_parser = crate::commands::native_path::parse, conflicts_with = "project")]
    config: Option<PathBuf>,

    /// Select one recorded project ID; omit all selectors for global scope.
    #[arg(long, conflicts_with = "config")]
    project: Option<String>,

    #[arg(long, value_enum, default_value_t = OperationFormat::Human)]
    format: OperationFormat,
}

impl ListCommand {
    pub fn run(self) -> Result<(), CommandError> {
        let selected = match (self.config, self.project) {
            (None, None) => None,
            (Some(config), None) => Some(Id::new(
                ConfigurationDocument::from_path(config)?.project_id(),
            )?),
            (None, Some(project)) => Some(Id::new(project)?),
            (Some(_), Some(_)) => unreachable!("clap rejects conflicting project selectors"),
        };
        let report = runtime::inventory(selected)?;
        match self.format {
            OperationFormat::Json => print_json(&report),
            OperationFormat::Human => {
                if report.projects.is_empty() {
                    println!("no registered projects or environments");
                }
                for project in report.projects {
                    println!("project {}", project.project_id);
                    if let Some(entry) = project.unfinished_environment {
                        println!(
                            "  environment {} {} ({:?})",
                            entry.environment_instance,
                            if entry.removal.is_some() {
                                "removal incomplete; use remove again"
                            } else {
                                "launch unfinished; use launch or remove normally"
                            },
                            entry.launch.outcome
                        );
                    }
                    for entry in project.environments {
                        let environment = entry.environment;
                        println!(
                            "  environment {} id={} generation={} running={}",
                            entry.environment_instance,
                            environment.environment_id,
                            environment.environment_generation,
                            environment.running,
                        );
                    }
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Args)]
pub(super) struct EnvironmentSelection {
    #[arg(
        long,
        default_value = ".devcontainer/spacesuit.yaml",
        value_parser = crate::commands::native_path::parse
    )]
    pub(super) config: PathBuf,
    #[arg(long)]
    pub(super) project: Option<String>,
    #[arg(long)]
    pub(super) environment: Option<String>,
    /// Select the stable project-local session name instead of a derived environment ID.
    #[arg(long = "session", value_name = "NAME", conflicts_with = "environment")]
    pub(super) session: Option<EnvironmentInstanceId>,
}

impl EnvironmentSelection {
    pub(super) fn project_id(&self) -> Result<Id, CommandError> {
        Ok(match &self.project {
            Some(project) => Id::new(project)?,
            None => Id::new(ConfigurationDocument::from_path(&self.config)?.project_id())?,
        })
    }

    pub(super) fn runtime_environment<C: ControllerAdministration>(
        &self,
        system: &C,
    ) -> Result<
        spacesuit_runtime::EnvironmentSummary<
            <C::ResourceSet as RuntimeResources>::InventoryObservation,
        >,
        CommandError,
    > {
        use spacesuit_runtime::{ControllerAdminRequest, ControllerAdminResponse};
        let project_id = self.project_id()?;
        let ControllerAdminResponse::Inventory { environments, .. } =
            system.controller_admin(&ControllerAdminRequest::Inventory)?
        else {
            return Err(
                HostControlError::backend_rejected("Controller inventory is unavailable").into(),
            );
        };
        environments
            .into_iter()
            .find(|entry| {
                entry.environment.project_id == project_id
                    && match &self.environment {
                        Some(id) => entry.environment.environment_id.as_str() == id,
                        None => {
                            entry.environment_instance == self.session.clone().unwrap_or_default()
                        }
                    }
            })
            .ok_or_else(|| {
                HostControlError::invalid(
                    "the selected environment is not in the Controller inventory",
                )
            })
            .map_err(Into::into)
    }
}

#[derive(Clone, Debug, Args)]
pub struct StopCommand {
    #[command(flatten)]
    selection: EnvironmentSelection,
    #[arg(long, value_enum, default_value_t = OperationFormat::Human)]
    format: OperationFormat,
}

impl StopCommand {
    pub fn run(self) -> Result<(), CommandError> {
        let project = self.selection.project_id()?;
        if let Some(runtime) = runtime::kubernetes::for_project(&project)? {
            let system =
                spacesuit_runtime::KubernetesControllerAdministration::for_runtime(&runtime)?;
            return self.run_on(&system);
        }
        self.run_on(&runtime::system_for_project(&project)?)
    }

    fn run_on<C: ControllerAdministration>(self, system: &C) -> Result<(), CommandError> {
        use spacesuit_core::runtime_control::{
            RUNTIME_CONTROLLER_CONTRACT_VERSION, RuntimeControllerControlRequest,
            RuntimeControllerControlResponse, RuntimeControllerOperation, RuntimeControllerOutcome,
            RuntimeControllerRemoteReceipt, RuntimeControllerRemoteRequest,
            RuntimeControllerRequest,
        };
        let selected = self.selection.runtime_environment(system)?;
        let project_id = selected.environment.project_id.clone();
        let environment = selected.environment;
        let invocation = Digest::of_text(&format!("{}:{}", std::process::id(), Timestamp::now()));
        let request = RuntimeControllerRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            operation: RuntimeControllerOperation::StopEnvironment,
            runtime_id: environment.runtime_id.clone(),
            project_id: Some(project_id.clone()),
            environment_id: environment.environment_id.clone(),
            profile_generation: Some(environment.profile_generation),
            expected_environment_generation: Some(environment.environment_generation),
            creation_idempotency_key: None,
            idempotency_key: Id::new(format!("stop-{}", &invocation.as_str()[7..39]))?,
            retain_state: Some(true),
        };
        let response = system.controller_request(&RuntimeControllerControlRequest::Runtime {
            request: Box::new(RuntimeControllerRemoteRequest::Retained(request.clone())),
        })?;
        let RuntimeControllerControlResponse::Runtime { receipt } = response else {
            return Err(
                HostControlError::backend_rejected("Controller stop request failed").into(),
            );
        };
        let RuntimeControllerRemoteReceipt::Retained(receipt) = *receipt else {
            return Err(HostControlError::provider_contract_mismatch().into());
        };
        receipt.validate_for_request(&request)?;
        if receipt.outcome != RuntimeControllerOutcome::StoppedRetained {
            return Err(HostControlError::backend_rejected(format!(
                "Environment stop did not complete ({:?})",
                receipt.error_code,
            ))
            .into());
        }
        let generation = receipt
            .environment_generation
            .ok_or_else(HostControlError::provider_contract_mismatch)?;
        match self.format {
            OperationFormat::Human => println!(
                "environment {} id={} generation={} stopped; durable workspace and Codex session retained",
                selected.environment_instance, environment.environment_id, generation,
            ),
            OperationFormat::Json => print_json(&json!({
                "schema": "spacesuit.stop/v1", "projectId": project_id,
                "environmentInstance": selected.environment_instance,
                "environmentId": environment.environment_id,
                "environmentGeneration": generation, "lifecycle": "stopped",
            })),
        }
        Ok(())
    }
}

pub(super) fn stop_environment(
    store: &OperationsStore,
    state: &mut EnvironmentStateRecord,
) -> Result<DockerOperationRecord, CommandError> {
    stop_environment_with_control_plane(store, state, true, None)
}

pub(super) fn stop_environment_for_removal(
    store: &OperationsStore,
    state: &mut EnvironmentStateRecord,
    delete_claim: Option<&DeleteClaim>,
) -> Result<DockerOperationRecord, CommandError> {
    stop_environment_with_control_plane(store, state, false, delete_claim)
}

fn stop_environment_with_control_plane(
    store: &OperationsStore,
    state: &mut EnvironmentStateRecord,
    fence_hub_route: bool,
    delete_claim: Option<&DeleteClaim>,
) -> Result<DockerOperationRecord, CommandError> {
    if !matches!(
        state.lifecycle,
        LifecycleState::Ready | LifecycleState::Stopped | LifecycleState::Failed
    ) {
        return Err(HostControlError::invalid(
            "stop requires a ready, stopped, or failed owned environment",
        )
        .into());
    }
    let mut record = load_docker_operation_record(store, state)?;
    if delete_claim.is_none() {
        let observation = if fence_hub_route && record.retains_radio_state() {
            radio::reconcile_environment_before_local_stop(
                &state.project_id,
                &state.environment_id,
            )?
        } else {
            radio::reconcile_controller_before_local_removal(
                &state.project_id,
                &state.environment_id,
            )?
        };
        if observation.capability.is_some() || observation.receipt.is_some() {
            crate::commands::runtime::reconcile_docker_operation_controller_state(
                store,
                state,
                &mut record,
                observation.capability.as_ref(),
                observation.receipt.as_ref(),
            )?;
        }
        radio::unregister_controller_before_local_stop(
            &state.project_id,
            &state.environment_id,
            record.environment_generation(),
            record.resources(),
        )?;
    }
    let mut provider = DockerFoundationProvider::new(record.target().clone());
    if !fence_hub_route || state.lifecycle == LifecycleState::Failed {
        let resources = provider
            .observe_cleanup_resources(record.resources())
            .map_err(provider_failure)?;
        if !resources.running
            && resources
                .private_engine
                .as_ref()
                .is_none_or(|engine| !engine.running)
        {
            let resources = if resources.pending_storage_predecessor.is_some() {
                provider
                    .complete_storage_transfer(&resources)
                    .map_err(provider_failure)?
            } else {
                resources
            };
            let mut journal =
                store.open_or_create_journal(&state.project_id, &state.environment_id)?;
            crate::commands::runtime::settle_failed_network_attempts(
                &mut journal,
                record.resources(),
            )?;
            record.replace_resources(resources)?;
            persist_docker_operation_state(store, state, &record, LifecycleState::Stopped)?;
            return Ok(record);
        }
    }
    let mut journal = store.open_or_create_journal(&state.project_id, &state.environment_id)?;
    let resources = workspace_response(invoke_foundation(
        &mut provider,
        &mut journal,
        "stop-workspace",
        record.plan(),
        DockerFoundationRequest::Stop(record.resources().clone()),
    )?)?;
    if resources.running {
        return Err(HostControlError::provider_contract_mismatch().into());
    }
    let resources = if resources.pending_storage_predecessor.is_some() {
        provider
            .complete_storage_transfer(&resources)
            .map_err(provider_failure)?
    } else {
        resources
    };
    crate::commands::runtime::settle_failed_network_attempts(&mut journal, record.resources())?;
    record.replace_resources(resources)?;
    persist_docker_operation_state(store, state, &record, LifecycleState::Stopped)?;
    Ok(record)
}

#[derive(Clone, Debug, Args)]
pub struct SyncCommand {
    #[command(flatten)]
    selection: EnvironmentSelection,
    #[arg(long, value_enum, default_value_t = OperationFormat::Human)]
    format: OperationFormat,
}

impl SyncCommand {
    pub fn run(self) -> Result<(), CommandError> {
        let project = self.selection.project_id()?;
        if let Some(runtime) = runtime::kubernetes::for_project(&project)? {
            let system =
                spacesuit_runtime::KubernetesControllerAdministration::for_runtime(&runtime)?;
            let selected = self.selection.runtime_environment(&system)?;
            return self.run_runtime(&system, selected);
        }
        let system = runtime::system_for_project(&project)?;
        let selected = self.selection.runtime_environment(&system)?;
        let catalog = OperationsStore::for_current_user()?;
        let native_strong = catalog
            .read_environment(
                &selected.environment.project_id,
                &selected.environment.environment_id,
            )?
            .filter(|state| state.image.is_some())
            .map(|state| {
                load_docker_operation_record(&catalog, &state).map(|record| {
                    record.resources().network_access
                        == spacesuit_provider_docker::DockerNetworkAccess::Isolated
                })
            })
            .transpose()?
            .unwrap_or(false);
        if !native_strong {
            return self.run_runtime(&system, selected);
        }
        let (store, mut state) = selected_environment(&self.selection)?;
        let (_environment_set, current) = lock_unchanged_environment(&store, &state)?;
        state = current;
        require_ready(&state)?;
        let record = load_docker_operation_record(&store, &state)?;
        let configuration = selected_configuration(&self.selection.config, &state, &record)?;
        let manifest = compile_recorded_projection_manifest(
            &configuration,
            record.plan_fingerprint().clone(),
            record.configuration_digest(),
        )?;
        let files = prepare_generated_projection_files(manifest)?;
        let mut provider = DockerFoundationProvider::new(record.target().clone());
        let mut journal = store.open_or_create_journal(&state.project_id, &state.environment_id)?;
        let mut receipts = Vec::with_capacity(files.len());
        for file in files {
            let intent = projection_publish_intent(&state, &file)?;
            receipts.push(journaled_provider_mutation(
                &mut journal,
                "sync-generated",
                intent,
                || provider.publish_projection_file(record.resources(), file),
            )?);
        }
        persist_docker_operation_state(&store, &mut state, &record, LifecycleState::Ready)?;
        match self.format {
            OperationFormat::Human => {
                println!("synchronized {} generated projection(s)", receipts.len())
            }
            OperationFormat::Json => print_json(&json!({
                "schema": "spacesuit.sync/v1",
                "projectId": state.project_id,
                "environmentId": state.environment_id,
                "receipts": receipts,
            })),
        }
        Ok(())
    }

    fn run_runtime<C: ControllerAdministration>(
        self,
        system: &C,
        selected: spacesuit_runtime::EnvironmentSummary<
            <C::ResourceSet as RuntimeResources>::InventoryObservation,
        >,
    ) -> Result<(), CommandError> {
        use spacesuit_core::runtime_control::{
            RUNTIME_CONTROLLER_CONTRACT_VERSION, RuntimeControllerOperation,
            RuntimeControllerOutcome, RuntimeControllerRequest,
        };
        use spacesuit_runtime::{ControllerAdminRequest, ControllerAdminResponse};
        let configuration = runtime::kubernetes::resolve_configuration(
            ConfigurationDocument::from_path(&self.selection.config)?,
        )?;
        let environment = selected.environment;
        if configuration.project_id() != environment.project_id.as_str() {
            return Err(HostControlError::invalid(
                "selected configuration belongs to another project",
            )
            .into());
        }
        let configuration_digest = configuration.configuration_digest().clone();
        let manifest = compile_recorded_projection_manifest(
            &configuration,
            selected.plan_fingerprint,
            &configuration_digest,
        )?;
        let files = prepare_generated_projection_files(manifest)?;
        let invocation = Digest::of_text(&format!("{}:{}", std::process::id(), Timestamp::now()));
        let request = RuntimeControllerRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            operation: RuntimeControllerOperation::SyncGenerated,
            runtime_id: environment.runtime_id,
            project_id: Some(environment.project_id.clone()),
            environment_id: environment.environment_id.clone(),
            profile_generation: Some(environment.profile_generation),
            expected_environment_generation: Some(environment.environment_generation),
            creation_idempotency_key: None,
            idempotency_key: Id::new(format!("sync-generated-{}", &invocation.as_str()[7..39]))?,
            retain_state: None,
        };
        let response = system.controller_admin(&ControllerAdminRequest::SyncGenerated {
            request: request.clone(),
            configuration_digest,
            files,
        })?;
        let ControllerAdminResponse::Synchronized {
            receipt,
            synchronized,
        } = response
        else {
            return Err(HostControlError::backend_rejected(
                "Controller generated-file sync failed",
            )
            .into());
        };
        receipt.validate_for_request(&request)?;
        if receipt.outcome != RuntimeControllerOutcome::Observed {
            return Err(HostControlError::backend_rejected(format!(
                "generated-file sync did not complete ({:?})",
                receipt.error_code
            ))
            .into());
        }
        let synchronized = synchronized.ok_or_else(HostControlError::provider_contract_mismatch)?;
        match self.format {
            OperationFormat::Human => {
                println!("synchronized {synchronized} generated projection(s)")
            }
            OperationFormat::Json => print_json(&json!({
                "schema": "spacesuit.sync/v1", "projectId": environment.project_id,
                "environmentId": environment.environment_id, "synchronized": synchronized,
                "receipt": receipt,
            })),
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Args)]
pub struct AuthCommand {
    #[command(subcommand)]
    action: AuthAction,
}

#[derive(Clone, Debug, Subcommand)]
enum AuthAction {
    /// Inspect configured source availability without reading its bytes.
    Status(AuthStatusCommand),
    /// Refresh configured authentication and restart the selected Codex app-server.
    Refresh(AuthRefreshCommand),
}

impl AuthCommand {
    pub fn run(self) -> Result<(), CommandError> {
        match self.action {
            AuthAction::Status(command) => command.run(),
            AuthAction::Refresh(command) => command.run(),
        }
    }
}

#[derive(Clone, Debug, Args)]
struct AuthStatusCommand {
    /// Inspect global scope without reading project configuration.
    #[arg(long, conflicts_with_all = ["config", "project", "environment"])]
    global: bool,
    #[arg(
        long,
        default_value = ".devcontainer/spacesuit.yaml",
        value_parser = crate::commands::native_path::parse
    )]
    config: PathBuf,
    #[arg(long)]
    project: Option<String>,
    #[arg(long)]
    environment: Option<String>,
    #[arg(long, value_enum, default_value_t = OperationFormat::Human)]
    format: OperationFormat,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AuthStatusReport {
    schema: &'static str,
    scope: &'static str,
    project_id: Option<Id>,
    environment_id: Option<Id>,
    configured: bool,
    source_state: Option<&'static str>,
    warning: Option<AuthenticationWarning>,
}

impl AuthStatusCommand {
    fn run(self) -> Result<(), CommandError> {
        let report = if self.global {
            AuthStatusReport {
                schema: "spacesuit.auth-status/v1",
                scope: "global",
                project_id: None,
                environment_id: None,
                configured: false,
                source_state: None,
                warning: None,
            }
        } else {
            let configuration = ConfigurationDocument::from_path(&self.config)?;
            let configured_project = Id::new(configuration.project_id())?;
            if let Some(project) = &self.project
                && Id::new(project.clone())? != configured_project
            {
                return Err(HostControlError::invalid(
                    "authentication status project does not match its configuration",
                )
                .into());
            }
            let (scope, environment_id, plan_fingerprint) = if self.environment.is_some() {
                if let Some(runtime) = runtime::kubernetes::for_project(&configured_project)? {
                    let system =
                        spacesuit_runtime::KubernetesControllerAdministration::for_runtime(
                            &runtime,
                        )?;
                    let selected = EnvironmentSelection {
                        config: self.config.clone(),
                        project: self.project.clone(),
                        environment: self.environment.clone(),
                        session: None,
                    }
                    .runtime_environment(&system)?;
                    (
                        "environment",
                        Some(selected.environment.environment_id),
                        selected.plan_fingerprint,
                    )
                } else if configuration.network_control_enabled() {
                    let (_store, state) =
                        selected_state(&self.config, &self.project, &self.environment, &None)?;
                    (
                        "environment",
                        Some(state.environment_id),
                        state.plan_fingerprint.unwrap_or_else(|| {
                            Digest::of_text("authentication-status-without-plan")
                        }),
                    )
                } else {
                    let selected = EnvironmentSelection {
                        config: self.config.clone(),
                        project: self.project.clone(),
                        environment: self.environment.clone(),
                        session: None,
                    }
                    .runtime_environment(&radio::radio_system()?)?;
                    (
                        "environment",
                        Some(selected.environment.environment_id),
                        selected.plan_fingerprint,
                    )
                }
            } else {
                (
                    "project",
                    None,
                    Digest::of_text("authentication-status-without-plan"),
                )
            };
            let intent = configured_authentication_intent(&configuration, plan_fingerprint)?;
            let (configured, source_state, warning) = match intent {
                None => (false, None, None),
                Some(intent) => match inspect_authentication_source(&intent) {
                    Ok(()) => (true, Some("available"), None),
                    Err(warning) => (true, Some("unavailable"), Some(warning)),
                },
            };
            AuthStatusReport {
                schema: "spacesuit.auth-status/v1",
                scope,
                project_id: Some(configured_project),
                environment_id,
                configured,
                source_state,
                warning,
            }
        };
        match self.format {
            OperationFormat::Json => print_json(&report),
            OperationFormat::Human => {
                println!(
                    "authentication scope={} configured={} source={} warning={:?}",
                    report.scope,
                    report.configured,
                    report.source_state.unwrap_or("not-selected"),
                    report.warning
                )
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Args)]
struct AuthRefreshCommand {
    #[command(flatten)]
    selection: EnvironmentSelection,
    #[arg(long, value_enum, default_value_t = OperationFormat::Human)]
    format: OperationFormat,
}

impl AuthRefreshCommand {
    fn run(self) -> Result<(), CommandError> {
        let configuration = runtime::kubernetes::resolve_configuration(
            ConfigurationDocument::from_path(&self.selection.config)?,
        )?;
        if let Some(runtime) = runtime::kubernetes::for_configuration(&configuration)? {
            let system =
                spacesuit_runtime::KubernetesControllerAdministration::for_runtime(&runtime)?;
            return self.run_runtime_on(configuration, &system);
        }
        if !configuration.network_control_enabled() {
            return self.run_runtime(configuration);
        }
        let (store, state) = selected_environment(&self.selection)?;
        let (environment_set, state) = lock_unchanged_environment(&store, &state)?;
        require_ready(&state)?;
        let record = load_docker_operation_record(&store, &state)?;
        let configuration = selected_configuration(&self.selection.config, &state, &record)?;
        let snapshot = match capture_refresh_authentication(
            &configuration,
            record.plan_fingerprint().clone(),
            record.authentication_source_version()?,
        )? {
            Some(AuthenticationCapture::Unavailable(decision)) => {
                self.report_unavailable(&state.project_id, &state.environment_id, decision);
                return Ok(());
            }
            Some(AuthenticationCapture::Available(snapshot)) => Some(snapshot),
            None => None,
        };
        let report = {
            let config_path = self.selection.config.canonicalize().map_err(|_| {
                HostControlError::invalid("the selected configuration is unavailable")
            })?;
            let project_root = config_path.parent().filter(|directory| directory.file_name().is_some_and(|name| name == ".devcontainer"))
                .and_then(std::path::Path::parent)
                .ok_or_else(|| HostControlError::invalid("restricted-network authentication refresh requires the initialized project configuration"))?;
            let prepared = PreparedProject {
                canonical_root: project_root.to_path_buf(),
                configuration,
                fresh: None,
            };
            let controller = foundation::existing_network_controller(
                &prepared,
                record.environment_instance_id(),
            )?;
            let mut provider = controller.provider()?;
            let unchanged = snapshot
                .as_ref()
                .map(|snapshot| {
                    unchanged_authentication_report(&mut provider, controller.resources(), snapshot)
                })
                .transpose()?
                .flatten();
            if let Some(report) = unchanged {
                report
            } else {
                let state_digest = Digest::of_json(&json!(state))?;
                let source_version = snapshot
                    .as_ref()
                    .map(|snapshot| snapshot.source_version().clone());
                drop(snapshot);
                drop(environment_set);
                controller.refresh_authentication(state_digest, source_version)?
            }
        };
        match self.format {
            OperationFormat::Json => print_json(&report),
            OperationFormat::Human
                if report.get("unchanged").and_then(serde_json::Value::as_bool) == Some(true) =>
            {
                println!("authentication unchanged; Codex and connected clients were left running")
            }
            OperationFormat::Human => println!(
                "authentication refreshed and Codex restarted; reconnect any open Codex clients"
            ),
        }
        Ok(())
    }
}

impl AuthRefreshCommand {
    fn report_unavailable(
        &self,
        project: &Id,
        environment: &Id,
        decision: spacesuit_core::projections::RefreshDecision,
    ) {
        match self.format {
            OperationFormat::Json => print_json(&json!({
                "schema": "spacesuit.auth-refresh/v1", "projectId": project,
                "environmentId": environment, "decision": decision,
            })),
            OperationFormat::Human => println!(
                "authentication source unavailable; no target or running Codex process was changed"
            ),
        }
    }

    fn run_runtime(self, configuration: ConfigurationDocument) -> Result<(), CommandError> {
        let system = runtime::system_for_project(&Id::new(configuration.project_id())?)?;
        self.run_runtime_on(configuration, &system)
    }

    fn run_runtime_on<C: ControllerAdministration>(
        self,
        configuration: ConfigurationDocument,
        system: &C,
    ) -> Result<(), CommandError> {
        use spacesuit_core::runtime_control::{
            RUNTIME_CONTROLLER_CONTRACT_VERSION, RuntimeControllerOperation,
            RuntimeControllerOutcome, RuntimeControllerRequest,
        };
        use spacesuit_runtime::{ControllerAdminRequest, ControllerAdminResponse};
        let selected = self.selection.runtime_environment(system)?;
        let environment = selected.environment;
        if environment.project_id.as_str() != configuration.project_id() || !environment.running {
            return Err(HostControlError::invalid(
                "authentication refresh requires the selected running project environment",
            )
            .into());
        }
        let authentication = match capture_refresh_authentication(
            &configuration,
            selected.plan_fingerprint,
            selected.authentication_source_version,
        )? {
            None => None,
            Some(AuthenticationCapture::Available(snapshot)) => Some(snapshot),
            Some(AuthenticationCapture::Unavailable(decision)) => {
                self.report_unavailable(
                    &environment.project_id,
                    &environment.environment_id,
                    decision,
                );
                return Ok(());
            }
        };
        let invocation = Digest::of_text(&format!("{}:{}", std::process::id(), Timestamp::now()));
        let request = RuntimeControllerRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            operation: RuntimeControllerOperation::RefreshAuthentication,
            runtime_id: environment.runtime_id,
            project_id: Some(environment.project_id.clone()),
            environment_id: environment.environment_id.clone(),
            profile_generation: Some(environment.profile_generation),
            expected_environment_generation: Some(environment.environment_generation),
            creation_idempotency_key: None,
            idempotency_key: Id::new(format!("auth-refresh-{}", &invocation.as_str()[7..39]))?,
            retain_state: None,
        };
        let response = system.controller_admin(&ControllerAdminRequest::RefreshAuthentication {
            request: request.clone(),
            authentication,
        })?;
        let ControllerAdminResponse::AuthenticationRefresh { receipt } = response else {
            return Err(HostControlError::backend_rejected(
                "Controller authentication refresh failed",
            )
            .into());
        };
        receipt.validate_for_request(&request)?;
        if receipt.outcome != RuntimeControllerOutcome::Observed {
            return Err(HostControlError::backend_rejected(format!(
                "authentication refresh did not complete ({:?})",
                receipt.error_code
            ))
            .into());
        }
        let unchanged = receipt.app_server_process_generation
            == Some(environment.app_server_process_generation);
        match self.format {
            OperationFormat::Json => print_json(&json!({
                "schema": "spacesuit.auth-refresh/v1", "projectId": environment.project_id,
                "environmentId": environment.environment_id, "unchanged": unchanged,
                "codexRestarted": !unchanged, "appServerGeneration": receipt.app_server_process_generation,
            })),
            OperationFormat::Human if unchanged => {
                println!("authentication unchanged; Codex and connected clients were left running")
            }
            OperationFormat::Human => println!(
                "authentication refreshed and Codex restarted; reconnect any open Codex clients"
            ),
        }
        Ok(())
    }
}

fn unchanged_authentication_report(
    provider: &mut DockerFoundationProvider,
    resources: &DockerResourceSet,
    snapshot: &AuthenticationSnapshot,
) -> Result<Option<serde_json::Value>, CommandError> {
    Ok(provider
        .codex_authentication_matches(resources, snapshot)
        .map_err(provider_failure)?
        .then(|| {
            json!({
                "schema": "spacesuit.auth-refresh/v1",
                "projectId": resources.owner_id,
                "environmentId": resources.environment_id,
                "unchanged": true,
                "codexRestarted": false,
            })
        }))
}

pub(crate) fn capture_refresh_authentication(
    configuration: &ConfigurationDocument,
    plan: Digest,
    prior: Option<SourceVersion>,
) -> Result<Option<AuthenticationCapture>, CommandError> {
    let intent = configured_authentication_intent(configuration, plan)?.ok_or_else(|| {
        HostControlError::invalid("the accepted configuration has no authentication projection")
    })?;
    Ok((intent.delivery() == AuthenticationDelivery::Copy)
        .then(|| capture_authentication(intent, prior)))
}

// Implements TC-ACC-HOST-CONTROL-001: never publish while the old process can
// overwrite the snapshot, and never treat publication as successful activation.
fn replace_cached_authentication<C, M, R>(
    context: &mut C,
    stop: impl FnOnce(&mut C) -> Result<(), CommandError>,
    publish: impl FnOnce(&mut C) -> Result<M, CommandError>,
    reconnect: impl FnOnce(&mut C) -> Result<R, CommandError>,
) -> Result<(M, R), CommandError> {
    stop(context)?;
    let materialization = publish(context)?;
    let ready = reconnect(context)?;
    Ok((materialization, ready))
}

pub(crate) fn refresh_active_authentication(
    active: &mut crate::commands::runtime::ActiveDockerEnvironment,
    configuration: &ConfigurationDocument,
    snapshot: Option<AuthenticationSnapshot>,
) -> Result<
    (
        Option<AuthenticationMaterialization>,
        CodexClientConnections,
    ),
    CommandError,
> {
    let runtime = active.inspect_codex_runtime()?;
    let radio_configuration = configuration.radio_enabled().then_some(configuration);
    replace_cached_authentication(
        active,
        |active| {
            let reconciled = if radio_configuration.is_some() {
                let reconciled =
                    radio::reconcile_remote_lifecycle(configuration.project_id(), active)?;
                reconciled.prepare_local_app_server_start(active)?;
                reconciled.app_server_process_generation
            } else {
                None
            };
            active.stop_app_server_for_authentication(runtime.runtime_digest.clone(), reconciled)
        },
        |active| {
            snapshot
                .map(|snapshot| active.publish_refreshed_authentication(snapshot))
                .transpose()
        },
        |active| {
            let clients =
                foundation::activate_clients(active, radio_configuration, &runtime, None)?;
            clients.require_ready()?;
            Ok(clients)
        },
    )
}

pub(crate) fn authentication_refresh_report(
    active: &crate::commands::runtime::ActiveDockerEnvironment,
    materialization: Option<AuthenticationMaterialization>,
    clients: &CodexClientConnections,
) -> serde_json::Value {
    let mut report = json!({
        "schema": "spacesuit.auth-refresh/v1",
        "projectId": active.resources.owner_id,
        "environmentId": active.resources.environment_id,
        "codexRestarted": true,
        "appServerGeneration": clients.process.process_generation,
        "radio": clients.radio,
        "remoteLifecycle": clients.remote_lifecycle,
    });
    if let Some(materialization) = materialization {
        report["materialization"] = json!(materialization);
    }
    report
}

fn selected_environment(
    selection: &EnvironmentSelection,
) -> Result<(OperationsStore, EnvironmentStateRecord), CommandError> {
    selected_state(
        &selection.config,
        &selection.project,
        &selection.environment,
        &selection.session,
    )
    .map_err(Into::into)
}

fn selected_configuration(
    path: &PathBuf,
    state: &EnvironmentStateRecord,
    record: &DockerOperationRecord,
) -> Result<ConfigurationDocument, CommandError> {
    let configuration = ConfigurationDocument::from_path(path)?;
    if configuration.project_id() != state.project_id.as_str()
        || configuration.configuration_digest() != record.configuration_digest()
    {
        return Err(HostControlError::invalid(
            "the selected configuration is not the environment's accepted configuration",
        )
        .into());
    }
    Ok(configuration)
}

fn require_ready(state: &EnvironmentStateRecord) -> Result<(), CommandError> {
    if state.lifecycle != LifecycleState::Ready {
        Err(HostControlError::invalid("operation requires a ready environment").into())
    } else {
        Ok(())
    }
}

fn projection_publish_intent(
    state: &EnvironmentStateRecord,
    file: &ProjectionFile,
) -> Result<Digest, CommandError> {
    Digest::of_json(&json!({
        "kind": "sync-generated-projection",
        "projectId": state.project_id,
        "environmentId": state.environment_id,
        "planFingerprint": state.plan_fingerprint,
        "projectionId": file.projection_id(),
        "targetPath": file.target_path(),
        "permissions": file.permissions(),
        "integrityDigest": file.integrity_digest(),
    }))
    .map_err(Into::into)
}

pub(crate) fn journaled_provider_mutation<T: Serialize>(
    journal: &mut Journal,
    kind: &str,
    intent_digest: Digest,
    mutation: impl FnOnce() -> Result<T, ProviderFailure>,
) -> Result<T, CommandError> {
    let operation_id = Id::new(format!("{kind}-{}", journal.records().len()))?;
    let idempotency_key = Id::new(format!("{operation_id}-key"))?;
    journal.append(
        Timestamp::now().to_string(),
        JournalEvent::Intent {
            operation_id: operation_id.clone(),
            idempotency_key,
            intent_digest,
        },
    )?;
    match mutation() {
        Ok(receipt) => {
            let receipt_digest =
                Digest::of_json(&serde_json::to_value(&receipt).map_err(|_| {
                    HostControlError::invalid("provider receipt could not be serialized")
                })?)?;
            journal.append(
                Timestamp::now().to_string(),
                JournalEvent::ProviderObserved {
                    operation_id: operation_id.clone(),
                    disposition: ProviderDisposition::Succeeded,
                    receipt_digest: Some(receipt_digest),
                },
            )?;
            journal.append(
                Timestamp::now().to_string(),
                JournalEvent::Terminal {
                    operation_id,
                    disposition: TerminalDisposition::Succeeded,
                },
            )?;
            Ok(receipt)
        }
        Err(failure) => {
            let provider_disposition = if failure.may_have_mutated {
                ProviderDisposition::Partial
            } else {
                ProviderDisposition::Failed
            };
            let terminal_disposition = if failure.may_have_mutated {
                TerminalDisposition::Partial
            } else {
                TerminalDisposition::Failed
            };
            journal.append(
                Timestamp::now().to_string(),
                JournalEvent::ProviderObserved {
                    operation_id: operation_id.clone(),
                    disposition: provider_disposition,
                    receipt_digest: None,
                },
            )?;
            journal.append(
                Timestamp::now().to_string(),
                JournalEvent::Terminal {
                    operation_id,
                    disposition: terminal_disposition,
                },
            )?;
            Err(provider_failure(failure))
        }
    }
}

fn print_json(value: &impl Serialize) {
    println!(
        "{}",
        serde_json::to_string(value).expect("validated operation output always serializes")
    );
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use crate::commands::Cli;

    // TC-CON-HOST-CONTROL-001: native human and machine renderings share typed outcomes.
    #[test]
    fn project_commands_default_to_human_and_accept_explicit_json() {
        for action in [
            vec!["register"],
            vec!["list"],
            vec!["unregister", "example"],
        ] {
            for format in [None, Some("human"), Some("json")] {
                let mut arguments = vec!["spacesuit", "project"];
                arguments.extend(action.iter().copied());
                if let Some(format) = format {
                    arguments.extend(["--format", format]);
                }
                let cli = Cli::try_parse_from(arguments).unwrap();
                let Some(crate::commands::Command::Project(command)) = cli.command else {
                    panic!("expected project command");
                };
                assert_eq!(
                    command.format,
                    if format == Some("json") {
                        super::OperationFormat::Json
                    } else {
                        super::OperationFormat::Human
                    }
                );
            }
        }
    }

    #[test]
    fn project_output_renders_registration_inventory_and_removal() {
        use super::{OperationFormat, render_project_response};
        use serde_json::json;
        use spacesuit_runtime::ControllerAdminResponse;

        let project = json!({
            "projectId": "example", "templateId": "example",
            "templateRevision": format!("sha256:{}", "1".repeat(64)),
            "projectQuota": {"maxEnvironments": 2, "maxRunningEnvironments": 1},
            "configuredRef": {"kind": "branch", "value": "main"}
        });
        let registered: ControllerAdminResponse = serde_json::from_value(json!({
            "kind": "project-registered", "project": project
        }))
        .unwrap();
        let registration = render_project_response(&registered, OperationFormat::Human).unwrap();
        assert!(registration.starts_with("Registered project example.\nSaved inputs for later launch; no environment was created."));
        assert!(registration.contains("spacesuit remote pair --session NAME"));
        assert!(registration.contains("@Spacesuit /remote pair"));

        let empty = ControllerAdminResponse::Projects { projects: vec![] };
        assert_eq!(
            render_project_response(&empty, OperationFormat::Human).unwrap(),
            "No registered projects."
        );
        let mut available = project.clone();
        available["launchMode"] = json!("runtime");
        available["available"] = json!(true);
        let mut unavailable = available.clone();
        unavailable["projectId"] = json!("other");
        unavailable["available"] = json!(false);
        let listed: ControllerAdminResponse = serde_json::from_value(json!({
            "kind": "projects", "projects": [available, unavailable]
        }))
        .unwrap();
        assert_eq!(
            render_project_response(&listed, OperationFormat::Human).unwrap(),
            "Project example (available)\nProject other (unavailable)"
        );

        let removed = ControllerAdminResponse::ProjectUnregistered {
            project_id: super::Id::new("example").unwrap(),
        };
        assert_eq!(
            render_project_response(&removed, OperationFormat::Human).unwrap(),
            "Unregistered project example.\nExisting environments were retained."
        );
        for response in [registered, empty, listed, removed] {
            let json: serde_json::Value = serde_json::from_str(
                &render_project_response(&response, OperationFormat::Json).unwrap(),
            )
            .unwrap();
            assert_eq!(json, serde_json::to_value(response).unwrap());
        }
    }

    // TC-ACC-HOST-CONTROL-001: a cached login changes only after stop,
    // publication and successful client reconnection; every failure stops work.
    #[test]
    fn authentication_activation_requires_the_complete_sequence() {
        struct CachedLogin {
            file: &'static str,
            running: Option<&'static str>,
            calls: Vec<&'static str>,
        }
        for failure in [Some("stop"), Some("publish"), Some("reconnect"), None] {
            let mut login = CachedLogin {
                file: "account-a",
                running: Some("account-a"),
                calls: Vec::new(),
            };
            let result = super::replace_cached_authentication(
                &mut login,
                |login| {
                    login.calls.push("stop");
                    if failure == Some("stop") {
                        return Err(super::HostControlError::backend_failure(false).into());
                    }
                    login.running = None;
                    Ok(())
                },
                |login| {
                    assert!(
                        login.running.is_none(),
                        "the old process could overwrite the new snapshot"
                    );
                    login.calls.push("publish");
                    if failure == Some("publish") {
                        return Err(super::HostControlError::backend_failure(true).into());
                    }
                    login.file = "account-b";
                    Ok("publication receipt")
                },
                |login| {
                    login.calls.push("reconnect");
                    if failure == Some("reconnect") {
                        return Err(super::HostControlError::backend_failure(true).into());
                    }
                    login.running = Some(login.file);
                    Ok("clients ready")
                },
            );
            assert_eq!(result.is_ok(), failure.is_none());
            match failure {
                Some("stop") => {
                    assert_eq!(login.calls, ["stop"]);
                    assert_eq!(login.running, Some("account-a"));
                    assert_eq!(login.file, "account-a");
                }
                Some("publish") => {
                    assert_eq!(login.calls, ["stop", "publish"]);
                    assert_eq!(login.running, None);
                    assert_eq!(login.file, "account-a");
                }
                Some("reconnect") => {
                    assert_eq!(login.calls, ["stop", "publish", "reconnect"]);
                    assert_eq!(login.running, None);
                    assert_eq!(login.file, "account-b");
                }
                None => {
                    assert_eq!(login.calls, ["stop", "publish", "reconnect"]);
                    assert_eq!(login.running, Some("account-b"));
                }
                _ => unreachable!(),
            }
        }
    }

    #[test]
    fn ordinary_project_operations_are_registered_without_token_arguments() {
        assert!(Cli::try_parse_from(["spacesuit", "list"]).is_ok());
        assert!(Cli::try_parse_from(["spacesuit", "stop"]).is_ok());
        assert!(Cli::try_parse_from(["spacesuit", "stop", "--session", "review-2"]).is_ok());
        assert!(
            Cli::try_parse_from([
                "spacesuit",
                "stop",
                "--environment",
                "environment-1",
                "--session",
                "review-2"
            ])
            .is_err()
        );
        assert!(Cli::try_parse_from(["spacesuit", "sync"]).is_ok());
        assert!(Cli::try_parse_from(["spacesuit", "auth", "status"]).is_ok());
        assert!(Cli::try_parse_from(["spacesuit", "auth", "refresh"]).is_ok());
        assert!(
            Cli::try_parse_from(["spacesuit", "auth", "refresh", "--token", "sentinel"]).is_err()
        );
    }
}
