use std::path::PathBuf;

use clap::{Args, Subcommand, ValueEnum};
use jiff::Timestamp;
use serde::Serialize;
use serde_json::json;
use spacesuit_core::{
    backend::ProviderFailure,
    configuration::{ConfigurationDocument, Digest},
    environment::EnvironmentInstanceId,
    host_control::{
        HostControlError, Id, Journal, JournalEvent, ProviderDisposition, TerminalDisposition,
    },
    operations::{EnvironmentStateRecord, LifecycleState, OperationsStore},
    projections::{
        AuthenticationCapture, AuthenticationMaterialization, AuthenticationSnapshot,
        AuthenticationWarning, ProjectionFile, SourceVersion, capture_authentication,
        compile_recorded_projection_manifest, configured_authentication_intent,
        inspect_authentication_source, prepare_generated_projection_files,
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
        DockerOperationRecord, invoke_foundation, load_docker_operation_record,
        persist_docker_operation_state, provider_failure, workspace_response,
    },
};

use super::{lock_unchanged_environment, selected_state};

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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ListedEnvironment {
    #[serde(skip_serializing_if = "Option::is_none")]
    environment_instance: Option<EnvironmentInstanceId>,
    environment_id: Id,
    #[serde(skip_serializing_if = "Option::is_none")]
    environment_generation: Option<u64>,
    lifecycle: LifecycleState,
    updated_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ListedProject {
    project_id: Id,
    environments: Vec<ListedEnvironment>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ListReport {
    schema: &'static str,
    scope: &'static str,
    projects: Vec<ListedProject>,
}

impl ListCommand {
    pub fn run(self) -> Result<(), CommandError> {
        let store = OperationsStore::for_current_user()?;
        let (scope, project_ids) = match (self.config, self.project) {
            (None, None) => ("global", store.project_ids()?),
            (Some(config), None) => (
                "project",
                vec![Id::new(
                    ConfigurationDocument::from_path(config)
                        .map_err(|_| {
                            HostControlError::invalid(
                                "list could not read a valid selected project configuration",
                            )
                        })?
                        .project_id(),
                )?],
            ),
            (None, Some(project)) => {
                let project_id = Id::new(project)?;
                if !store.project_ids()?.contains(&project_id) {
                    return Err(HostControlError::invalid(
                        "the selected project has no recorded environment",
                    )
                    .into());
                }
                ("project", vec![project_id])
            }
            (Some(_), Some(_)) => unreachable!("clap rejects conflicting project selectors"),
        };
        let mut projects = Vec::new();
        for project_id in project_ids {
            let mut environments = Vec::new();
            for environment_id in store.environment_ids(&project_id)? {
                let state = store
                    .read_environment(&project_id, &environment_id)?
                    .ok_or_else(|| {
                        HostControlError::invalid(
                            "listed environment state disappeared during inspection",
                        )
                    })?;
                if state.runtime_owner.is_some() {
                    let status = foundation::managed_environment_status(&store, &state)?;
                    environments.push(ListedEnvironment {
                        environment_instance: Some(status.session),
                        environment_id: status.environment_id,
                        environment_generation: status.environment_generation,
                        lifecycle: status.lifecycle,
                        updated_at: spacesuit_core::operations::current_timestamp(),
                    });
                    continue;
                }
                let record = if state.lifecycle == LifecycleState::Absent {
                    None
                } else {
                    Some(load_docker_operation_record(&store, &state)?)
                };
                environments.push(ListedEnvironment {
                    environment_instance: record
                        .as_ref()
                        .map(|record| record.environment_instance_id().clone()),
                    environment_id,
                    environment_generation: record
                        .as_ref()
                        .map(DockerOperationRecord::environment_generation),
                    lifecycle: state.lifecycle,
                    updated_at: state.updated_at,
                });
            }
            projects.push(ListedProject {
                project_id,
                environments,
            });
        }
        let report = ListReport {
            schema: "spacesuit.list/v1",
            scope,
            projects,
        };
        match self.format {
            OperationFormat::Json => print_json(&report),
            OperationFormat::Human => {
                if report.projects.is_empty() {
                    println!("no recorded projects");
                }
                for project in report.projects {
                    println!("project {}", project.project_id);
                    for environment in project.environments {
                        if let (Some(instance), Some(generation)) = (
                            environment.environment_instance,
                            environment.environment_generation,
                        ) {
                            println!(
                                "  environment {instance} id={} generation={generation} lifecycle={:?} updated={}",
                                environment.environment_id,
                                environment.lifecycle,
                                environment.updated_at
                            );
                        } else {
                            println!(
                                "  environment id={} lifecycle={:?} updated={}",
                                environment.environment_id,
                                environment.lifecycle,
                                environment.updated_at
                            );
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Args)]
struct EnvironmentSelection {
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
    /// Select the stable project-local session name instead of a derived environment ID.
    #[arg(long = "session", value_name = "NAME", conflicts_with = "environment")]
    session: Option<EnvironmentInstanceId>,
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
        let (store, selected) = selected_environment(&self.selection)?;
        let _environment_set = store.lock_environment_set()?;
        let mut state = store
            .read_environment(&selected.project_id, &selected.environment_id)?
            .ok_or_else(|| {
                HostControlError::invalid("the selected environment no longer exists")
            })?;
        let (instance, environment_id, generation) = if state.runtime_owner.is_some() {
            let (instance, receipt) =
                crate::commands::foundation::stop_managed_environment(&store, &mut state)?;
            (
                instance,
                receipt.environment_id,
                receipt
                    .environment_generation
                    .ok_or_else(HostControlError::provider_contract_mismatch)?,
            )
        } else {
            let record = stop_environment(&store, &mut state)?;
            (
                record.environment_instance_id().clone(),
                state.environment_id.clone(),
                record.environment_generation(),
            )
        };
        match self.format {
            OperationFormat::Human => println!(
                "environment {} id={} generation={} stopped; durable workspace and Codex session retained",
                instance, environment_id, generation,
            ),
            OperationFormat::Json => print_json(&json!({
                "schema": "spacesuit.stop/v1",
                "projectId": state.project_id,
                "environmentInstance": instance,
                "environmentId": environment_id,
                "environmentGeneration": generation,
                "lifecycle": "stopped",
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
    let intent = Digest::of_json(&json!({
        "kind": "stop-workspace",
        "planFingerprint": record.plan_fingerprint(),
        "resources": record.resources(),
    }))?;
    let resources = workspace_response(invoke_foundation(
        &mut provider,
        &mut journal,
        "stop-workspace",
        intent,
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
                let (_store, state) =
                    selected_state(&self.config, &self.project, &self.environment, &None)?;
                (
                    "environment",
                    Some(state.environment_id),
                    state
                        .plan_fingerprint
                        .unwrap_or_else(|| Digest::of_text("authentication-status-without-plan")),
                )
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
        let (store, state) = selected_environment(&self.selection)?;
        let (environment_set, state) = lock_unchanged_environment(&store, &state)?;
        require_ready(&state)?;
        let record = load_docker_operation_record(&store, &state)?;
        let configuration = selected_configuration(&self.selection.config, &state, &record)?;
        if record.resources().has_live_codex_authentication() {
            let intent = configured_authentication_intent(
                &configuration,
                record.plan_fingerprint().clone(),
            )?
            .ok_or_else(|| {
                HostControlError::invalid("live authentication has no selected source")
            })?;
            let binding = spacesuit_core::projections::prepare_authentication_mount(&intent)?
                .ok_or_else(|| {
                    HostControlError::invalid(
                        "authentication delivery differs from the applied live binding",
                    )
                })?;
            let mut active = crate::commands::runtime::reopen_ready_environment(store, state)?;
            if configuration.network_control_enabled() {
                let config_path = self.selection.config.canonicalize().map_err(|_| {
                    HostControlError::invalid("the selected configuration is unavailable")
                })?;
                let project_root = config_path.parent()
                    .filter(|path| path.file_name().is_some_and(|name| name == ".devcontainer"))
                    .and_then(std::path::Path::parent)
                    .ok_or_else(|| HostControlError::invalid("restricted-network authentication refresh requires the initialized project configuration"))?;
                let prepared = PreparedProject {
                    canonical_root: project_root.to_owned(),
                    configuration,
                    fresh: None,
                };
                let controller = foundation::existing_network_controller(
                    &prepared,
                    record.environment_instance_id(),
                )?;
                active.provider = controller.provider()?;
            }
            if !active
                .provider
                .live_codex_authentication_binding_matches(&active.resources, &binding)
                .map_err(provider_failure)?
            {
                return Err(HostControlError::invalid(
                    "live authentication source is unavailable or was replaced; explicitly reconfigure the environment to rebind it",
                ).into());
            }
            match self.format {
                OperationFormat::Json => print_json(&json!({
                    "schema": "spacesuit.auth-refresh/v1", "projectId": active.resources.owner_id,
                    "environmentId": active.resources.environment_id, "mode": "live",
                    "unchanged": true, "codexRestarted": false,
                })),
                OperationFormat::Human => println!(
                    "live authentication binding verified; Codex and connected clients were left running"
                ),
            }
            return Ok(());
        }
        let snapshot = match capture_refresh_authentication(
            &configuration,
            record.plan_fingerprint().clone(),
            record.authentication_source_version()?,
        )? {
            AuthenticationCapture::Unavailable(decision) => {
                match self.format {
                    OperationFormat::Json => print_json(&json!({
                        "schema": "spacesuit.auth-refresh/v1",
                        "projectId": state.project_id,
                        "environmentId": state.environment_id,
                        "decision": decision,
                    })),
                    OperationFormat::Human => println!(
                        "authentication source unavailable; no target or running Codex process was changed"
                    ),
                }
                return Ok(());
            }
            AuthenticationCapture::Available(snapshot) => snapshot,
        };
        let report = if configuration.network_control_enabled() {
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
            if let Some(report) =
                unchanged_authentication_report(&mut provider, controller.resources(), &snapshot)?
            {
                report
            } else {
                let state_digest = Digest::of_json(&json!(state))?;
                let source_version = snapshot.source_version().as_str().to_owned();
                drop(snapshot);
                drop(environment_set);
                controller.refresh_authentication(state_digest, source_version)?
            }
        } else {
            let mut active = crate::commands::runtime::reopen_ready_environment(store, state)?;
            active.authentication_refresh_source(&configuration, None)?;
            if let Some(report) =
                unchanged_authentication_report(&mut active.provider, &active.resources, &snapshot)?
            {
                report
            } else {
                let (materialization, clients) =
                    refresh_active_authentication(&mut active, &configuration, snapshot)?;
                authentication_refresh_report(&active, materialization, &clients)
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
) -> Result<AuthenticationCapture, CommandError> {
    let intent = configured_authentication_intent(configuration, plan)?.ok_or_else(|| {
        HostControlError::invalid("the accepted configuration has no authentication projection")
    })?;
    Ok(capture_authentication(intent, prior))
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
    snapshot: AuthenticationSnapshot,
) -> Result<(AuthenticationMaterialization, CodexClientConnections), CommandError> {
    if active.resources.has_live_codex_authentication() {
        return Err(HostControlError::invalid(
            "live authentication does not accept snapshot refresh",
        )
        .into());
    }
    let runtime = active.inspect_codex_runtime()?;
    let radio_configuration = configuration.radio_enabled().then_some(configuration);
    replace_cached_authentication(
        active,
        |active| {
            let reconciled = if radio_configuration.is_some() {
                let reconciled =
                    radio::reconcile_remote_lifecycle(configuration.project_id(), active)?;
                reconciled.prepare_local_app_server_start(
                    &active.resources,
                    active.environment_generation(),
                )?;
                reconciled.app_server_process_generation
            } else {
                None
            };
            active.stop_app_server_for_authentication(runtime.runtime_digest.clone(), reconciled)
        },
        |active| active.publish_refreshed_authentication(snapshot),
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
    materialization: AuthenticationMaterialization,
    clients: &CodexClientConnections,
) -> serde_json::Value {
    json!({
        "schema": "spacesuit.auth-refresh/v1",
        "projectId": active.resources.owner_id,
        "environmentId": active.resources.environment_id,
        "materialization": materialization,
        "codexRestarted": true,
        "appServerGeneration": clients.process.process_generation,
        "radio": clients.radio,
        "remoteLifecycle": clients.remote_lifecycle,
    })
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
