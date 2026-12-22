use spacesuit_runtime::ControllerAdministration;
use std::{
    collections::BTreeSet,
    io::{self, IsTerminal as _, Write as _},
    path::PathBuf,
};

use clap::{Args, Subcommand, ValueEnum};
use spacesuit_core::{
    backend::RuntimeResources,
    configuration::{ConfigurationDocument, Digest, ProviderKind},
    environment::{EnvironmentInstanceId, derive_environment_id},
    host_control::{EnforcementState, HostControlError, Id, MachineEnvelope},
    operations::{
        BoundedLogStore, CompatibilityVerdict, DestructiveOperation, DestructivePreview,
        DiagnosticDestination, DiagnosticSnapshot, DoctorCheck, DoctorInspection, DurabilityScope,
        EnvironmentCompatibilityReport, EnvironmentSetGuard, EnvironmentStateRecord,
        EnvironmentStatusObservation, EnvironmentStatusReport, ExportPreview, LifecycleState,
        OperationScope, OperationsStore, RecoveryInspection, ResolvedSchemaVersions,
        ResourceActivity, ResourceObservation, VersionReport, current_timestamp,
    },
    runtime_control::DeleteClaim,
};
use spacesuit_provider_docker::{
    DockerFoundationProvider, DockerFoundationRequest, DockerWorkspaceExporter,
    RADIO_HUB_SYSTEM_NETWORK,
};

use crate::commands::{
    CommandError,
    foundation::{PreparedProject, ProjectOverrideArguments, activate_prepared_project_locked},
    radio, runtime,
};

macro_rules! print_json {
    ($value:expr) => {
        println!(
            "{}",
            serde_json::to_string(&$value).expect("validated operations output always serializes")
        )
    };
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, ValueEnum)]
pub enum VersionFormat {
    #[default]
    Human,
    Json,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, ValueEnum)]
enum StatusFormat {
    #[default]
    Human,
    Json,
}

pub fn render_version(format: VersionFormat) -> Result<(), HostControlError> {
    let report = VersionReport::current()?;
    match format {
        VersionFormat::Human => println!(
            "spacesuit {} build={} revision={} target={:?}-{:?} schemas=config:{} state:{} journal:{} machine:{} host-control:{}",
            report.product.product_version,
            report.product.build_id,
            report.product.source_revision,
            report.product.target_os,
            report.product.target_architecture,
            report.supported_schemas.configuration.join(","),
            report.supported_schemas.state.join(","),
            report.supported_schemas.journal.join(","),
            report.supported_schemas.machine_output.join(","),
            report.supported_schemas.host_control_contract.join(","),
        ),
        VersionFormat::Json => println!(
            "{}",
            serde_json::to_string(&report).expect("the validated version report always serializes")
        ),
    }
    Ok(())
}

#[derive(Clone, Debug, Args)]
pub struct StatusCommand {
    /// Project configuration used only to select its stable project ID.
    #[arg(
        long,
        default_value = ".devcontainer/spacesuit.yaml",
        value_parser = super::super::native_path::parse
    )]
    config: PathBuf,

    /// Select a project explicitly instead of reading spacesuit.yaml.
    #[arg(long)]
    project: Option<String>,

    /// Select an exact derived environment ID instead of the default or named session.
    #[arg(long)]
    environment: Option<String>,

    /// Select the stable project-local session name instead of a derived environment ID.
    #[arg(long = "session", value_name = "NAME", conflicts_with = "environment")]
    session: Option<EnvironmentInstanceId>,

    /// Run full compatibility and enforcement inspection.
    #[arg(long)]
    deep: bool,

    /// Select human or closed JSON status output.
    #[arg(long, value_enum, default_value_t = StatusFormat::Human)]
    format: StatusFormat,
}

impl StatusCommand {
    pub fn run(self) -> Result<(), CommandError> {
        if !self.deep {
            let (report, provider) = selected_status(
                &self.config,
                &self.project,
                &self.environment,
                &self.session,
            )?;
            return render_current_status(
                &report,
                provider,
                self.format,
                &mut io::stdout().lock(),
                &mut io::stderr().lock(),
            );
        }
        let (state, enforcement) = selected_observation(
            &self.config,
            &self.project,
            &self.environment,
            &self.session,
        )?;
        let report = EnvironmentCompatibilityReport::from_state(
            &VersionReport::current()?,
            &state,
            current_timestamp(),
        )?;
        render_status(
            &state,
            &report,
            enforcement,
            self.format,
            &mut io::stdout().lock(),
            &mut io::stderr().lock(),
        )
    }
}

fn render_current_status(
    report: &EnvironmentStatusReport,
    provider: ProviderKind,
    format: StatusFormat,
    output: &mut impl io::Write,
    error_output: &mut impl io::Write,
) -> Result<(), CommandError> {
    report.validate()?;
    let printed = match format {
        StatusFormat::Json => writeln!(
            output,
            "{}",
            serde_json::to_string(report).expect("the validated status report always serializes")
        ),
        StatusFormat::Human => {
            let observed = report.current.as_ref();
            let running = |value: Option<bool>| match value {
                Some(true) => "running",
                Some(false) => "stopped",
                None => "unknown",
            };
            writeln!(
                output,
                "environment {} project={} recorded-lifecycle={:?} generation={}",
                report.environment_id,
                report.project_id,
                report.recorded_lifecycle,
                report
                    .environment_generation
                    .map_or_else(|| "unknown".to_owned(), |value| value.to_string()),
            )
            .and_then(|()| {
                writeln!(
                    output,
                    "current compute={} app-server={} observed-at={}",
                    running(observed.map(|value| value.compute_running)),
                    running(observed.and_then(|value| value.app_server_running)),
                    observed.map_or("unknown", |value| value.observed_at.as_str()),
                )
            })
            .and_then(|()| match &report.last_verification {
                Some(value) => writeln!(
                    output,
                    "last-verification {:?} verified-at={} observed-at={}",
                    value.observation, value.verified_at, value.observed_at
                ),
                None => writeln!(output, "last-verification unknown"),
            })
        }
    };
    printed.unwrap_or_else(|error| panic!("failed printing to stdout: {error}"));
    if provider == ProviderKind::Kubernetes {
        let note = "Container-engine access is unavailable on Kubernetes; default-mode engine requests are ineffective.";
        match format {
            StatusFormat::Human => writeln!(output, "{note}"),
            StatusFormat::Json => writeln!(error_output, "{note}"),
        }
        .unwrap_or_else(|error| panic!("failed printing status note: {error}"));
    }
    Ok(())
}

fn render_status(
    state: &EnvironmentStateRecord,
    report: &EnvironmentCompatibilityReport,
    enforcement: Option<EnforcementState>,
    format: StatusFormat,
    output: &mut impl io::Write,
    error_output: &mut impl io::Write,
) -> Result<(), CommandError> {
    let stdout_error = |error| panic!("failed printing to stdout: {error}");
    let stderr_error = |error| panic!("failed printing to stderr: {error}");
    match format {
        StatusFormat::Human => writeln!(
            output,
            "environment {} project={} lifecycle={:?} compatibility={:?}",
            report.environment_id, state.project_id, state.lifecycle, report.verdict
        ),
        StatusFormat::Json => writeln!(
            output,
            "{}",
            serde_json::to_string(report)
                .expect("the validated compatibility report always serializes")
        ),
    }
    .unwrap_or_else(stdout_error);
    if report
        .backend
        .as_ref()
        .is_some_and(|backend| backend.provider == "kubernetes")
    {
        let note = "Container-engine access is unavailable on Kubernetes; default-mode engine requests are ineffective.";
        match format {
            StatusFormat::Human => writeln!(output, "{note}").unwrap_or_else(stdout_error),
            StatusFormat::Json => writeln!(error_output, "{note}").unwrap_or_else(stderr_error),
        }
    }
    if let Some(enforcement) = enforcement {
        match format {
            StatusFormat::Human => {
                writeln!(output, "{}", enforcement.summary()).unwrap_or_else(stdout_error);
            }
            StatusFormat::Json => {
                let digest = Digest::of_json(
                    &serde_json::json!({"enforcement": &enforcement, "evaluatedAt": report.evaluated_at}),
                )?;
                let envelope = MachineEnvelope::enforcement_state(
                    Id::new(format!("status:{}", &digest.as_str()[7..]))?,
                    enforcement,
                );
                writeln!(
                    error_output,
                    "{}",
                    serde_json::to_string(&envelope).expect("typed enforcement output serializes")
                )
                .unwrap_or_else(stderr_error);
            }
        }
    }
    Ok(())
}

#[derive(Clone, Debug, Args)]
pub struct DoctorCommand {
    #[command(subcommand)]
    action: DoctorAction,
}

#[derive(Clone, Debug, Subcommand)]
enum DoctorAction {
    /// Inspect native operations prerequisites without mutation.
    Inspect {
        #[arg(long, value_enum, default_value_t = StatusFormat::Human)]
        format: StatusFormat,
        #[command(flatten)]
        selection: OptionalSelection,
    },
    /// Preview the exact typed records in a local diagnostic archive.
    BundlePreview {
        #[arg(value_parser = super::super::native_path::parse)]
        destination: PathBuf,
        #[command(flatten)]
        selection: OptionalSelection,
    },
    /// Create the unchanged previewed archive using its consent ID.
    BundleCreate {
        #[arg(value_parser = super::super::native_path::parse)]
        destination: PathBuf,
        #[arg(long)]
        consent: String,
        #[command(flatten)]
        selection: OptionalSelection,
    },
}

impl DoctorCommand {
    pub fn run(self) -> Result<(), CommandError> {
        match self.action {
            DoctorAction::Inspect { format, selection } => {
                let report = doctor_inspection(&selection)?;
                match format {
                    StatusFormat::Human => {
                        println!("doctor verdict={:?}", report.verdict);
                        for check in report.checks {
                            println!("  {}: {:?}", check.component, check.verdict);
                        }
                    }
                    StatusFormat::Json => print_json!(report),
                }
                Ok(())
            }
            DoctorAction::BundlePreview {
                destination,
                selection,
            } => {
                let destination = DiagnosticDestination::new(absolute_path(destination)?)?;
                let snapshot = diagnostic_snapshot(&selection)?;
                let preview = OperationsStore::for_current_user()?.preview_diagnostics(
                    snapshot,
                    &destination,
                    &diagnostic_selection(&selection)?,
                )?;
                print_json!(preview);
                Ok(())
            }
            DoctorAction::BundleCreate {
                destination,
                consent,
                selection,
            } => {
                let destination = DiagnosticDestination::new(absolute_path(destination)?)?;
                let result = OperationsStore::for_current_user()?.create_diagnostic_bundle(
                    &destination,
                    &diagnostic_selection(&selection)?,
                    &Id::new(consent)?,
                )?;
                print_json!(result);
                Ok(())
            }
        }
    }
}

#[derive(Clone, Debug, Default, Args)]
struct OptionalSelection {
    #[arg(
        long,
        default_value = ".devcontainer/spacesuit.yaml",
        value_parser = super::super::native_path::parse
    )]
    config: PathBuf,
    #[arg(long)]
    project: Option<String>,
    #[arg(long)]
    environment: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, ValueEnum)]
enum LogFormat {
    #[default]
    Human,
    Json,
    Jsonl,
}

#[derive(Clone, Debug, Args)]
pub struct LogsCommand {
    #[arg(long)]
    environment: String,
    #[arg(long, default_value_t = 100)]
    maximum_records: usize,
    #[arg(long)]
    since: Option<String>,
    #[arg(long, value_enum, default_value_t = LogFormat::Human)]
    format: LogFormat,
}

impl LogsCommand {
    pub fn run(self) -> Result<(), HostControlError> {
        let environment_id = Id::new(self.environment)?;
        let store = BoundedLogStore::for_current_user()?;
        let records =
            store.records(&environment_id, self.maximum_records, self.since.as_deref())?;
        match self.format {
            LogFormat::Human => {
                for record in records {
                    println!(
                        "{} {:?} {} {} operation={:?} outcome={:?} reference={:?}",
                        record.timestamp,
                        record.level,
                        record.component,
                        record.event,
                        record.operation_id,
                        record.outcome,
                        record.reference
                    );
                }
            }
            LogFormat::Json => print_json!(serde_json::json!({
                "schema": "spacesuit.logs/v1",
                "summary": store.summary(&environment_id)?,
                "records": records,
            })),
            LogFormat::Jsonl => {
                for record in records {
                    print_json!(record);
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Args)]
pub struct RecoverCommand {
    #[command(subcommand)]
    action: RecoverAction,
}

#[derive(Clone, Debug, Subcommand)]
enum RecoverAction {
    Inspect {
        #[command(flatten)]
        selection: RequiredSelection,
        #[arg(long, value_enum, default_value_t = StatusFormat::Human)]
        format: StatusFormat,
    },
    Apply {
        #[command(flatten)]
        selection: RequiredSelection,
        #[arg(long)]
        recovery_action: String,
        #[arg(long)]
        authorization: String,
    },
}

impl RecoverCommand {
    pub fn run(self) -> Result<(), HostControlError> {
        match self.action {
            RecoverAction::Inspect { selection, format } => {
                let (store, state) = selected_state(
                    &selection.config,
                    &selection.project,
                    &selection.environment,
                    &selection.session,
                )?;
                let plan = state.plan_fingerprint.clone().ok_or_else(|| {
                    HostControlError::invalid(
                        "recovery requires the selected environment's accepted plan",
                    )
                })?;
                let records = store.journal_records(&state.project_id, &state.environment_id)?;
                let inspection = RecoveryInspection::inspect_records(&records, plan)?;
                match format {
                    StatusFormat::Json => print_json!(inspection),
                    StatusFormat::Human => {
                        if inspection.actions.is_empty() {
                            println!("no interrupted operations require recovery");
                        }
                        for action in inspection.actions {
                            println!(
                                "{} operation={} kind={:?} applicable={} authorization={:?}",
                                action.action_id,
                                action.operation_id,
                                action.kind,
                                action.applicable,
                                action.destructive_authorization_id
                            );
                        }
                    }
                }
                Ok(())
            }
            RecoverAction::Apply {
                selection,
                recovery_action,
                authorization,
            } => {
                let (store, state) = selected_state(
                    &selection.config,
                    &selection.project,
                    &selection.environment,
                    &selection.session,
                )?;
                let plan = state.plan_fingerprint.clone().ok_or_else(|| {
                    HostControlError::invalid(
                        "recovery requires the selected environment's accepted plan",
                    )
                })?;
                let mut journal = store
                    .open_existing_journal(&state.project_id, &state.environment_id)?
                    .ok_or_else(|| HostControlError::invalid("no operation journal exists"))?;
                let inspection = RecoveryInspection::inspect(&journal, plan)?;
                let result = inspection.apply(
                    &mut journal,
                    &Id::new(recovery_action)?,
                    &Id::new(authorization)?,
                )?;
                print_json!(result);
                Ok(())
            }
        }
    }
}

use project::EnvironmentSelection as RequiredSelection;

#[derive(Clone, Debug, Args)]
pub struct ExportCommand {
    #[command(flatten)]
    selection: RequiredSelection,
    /// New local archive path; existing files are never overwritten.
    #[arg(long, value_parser = super::super::native_path::parse)]
    destination: PathBuf,
}

impl ExportCommand {
    pub fn run(self) -> Result<(), CommandError> {
        use spacesuit_runtime::{ControllerAdminRequest, ControllerAdminResponse};
        let (project_id, environment_id) = selected_identity(
            &self.selection.config,
            &self.selection.project,
            &self.selection.environment,
            &self.selection.session,
        )?;
        if let Some(saved) = runtime::kubernetes::for_project(&project_id)? {
            let system =
                spacesuit_runtime::KubernetesControllerAdministration::for_runtime(&saved)?;
            let ControllerAdminResponse::ExportSource {
                target,
                resources,
                plan_fingerprint,
            } = system.controller_admin(&ControllerAdminRequest::ExportSource {
                project_id: project_id.clone(),
                environment_id: environment_id.clone(),
            })?
            else {
                return Err(HostControlError::provider_contract_mismatch().into());
            };
            if resources.project_id() != &project_id
                || resources.environment_id() != &environment_id
                || resources.target() != &target
            {
                return Err(HostControlError::provider_contract_mismatch().into());
            }
            let destination = absolute_path(self.destination)?;
            let destination_handle = Id::new(format!(
                "destination-{}",
                &Digest::of_text(&destination.to_string_lossy()).as_str()[7..39]
            ))?;
            let mut exporter = spacesuit_provider_kubernetes::KubernetesWorkspaceExporter::new(
                runtime::kubernetes::provider(&system)?,
                *resources,
                destination,
            )?;
            let observations = exporter.observations()?;
            let preview = ExportPreview::create(
                OperationScope::Environment {
                    project_id: project_id.clone(),
                    environment_id: environment_id.clone(),
                },
                plan_fingerprint,
                destination_handle,
                &observations,
            )?;
            let store = OperationsStore::for_current_user()?;
            let mut journal = store.open_or_create_journal(&project_id, &environment_id)?;
            print_json!(
                preview
                    .execution(&observations, &mut journal)
                    .apply(&mut exporter)?
            );
            return Ok(());
        }
        let store = OperationsStore::for_current_user()?;
        let native = store
            .read_environment(&project_id, &environment_id)?
            .filter(|state| state.image.is_some())
            .map(|state| {
                runtime::load_docker_operation_record(&store, &state).map(|record| (state, record))
            })
            .transpose()?
            .filter(|(_, record)| {
                record.resources().network_access
                    == spacesuit_provider_docker::DockerNetworkAccess::Isolated
            });
        // Only the native strong-network environment has a host lifecycle owner.
        // Default-allow export never reads or writes an authoritative host record.
        let mut native_guard = None;
        let (target, resources, plan) = if let Some((state, mut record)) = native {
            let (guard, mut state) = lock_unchanged_environment(&store, &state)?;
            native_guard = Some(guard);
            if !matches!(
                state.lifecycle,
                LifecycleState::Ready | LifecycleState::Stopped
            ) {
                return Err(HostControlError::invalid(
                    "export requires a ready or stopped environment",
                )
                .into());
            }
            let mut provider = DockerFoundationProvider::new(record.target().clone());
            let mut inspection_journal =
                store.open_or_create_journal(&project_id, &environment_id)?;
            let inspection = runtime::workspace_response(runtime::invoke_foundation(
                &mut provider,
                &mut inspection_journal,
                "inspect-workspace-export",
                record.plan(),
                DockerFoundationRequest::Inspect(record.resources().clone()),
            )?)?;
            let lifecycle = if inspection.running {
                LifecycleState::Ready
            } else {
                LifecycleState::Stopped
            };
            record.replace_resources(inspection)?;
            runtime::persist_docker_operation_state(&store, &mut state, &record, lifecycle)?;
            let plan = state.plan_fingerprint.clone().ok_or_else(|| {
                HostControlError::invalid(
                    "export requires the selected environment's accepted plan",
                )
            })?;
            (record.target().clone(), record.resources().clone(), plan)
        } else {
            let system = radio::radio_system()?;
            let transport = radio::controller_reconciliation_transport(&system)?;
            let ControllerAdminResponse::ExportSource {
                target,
                resources,
                plan_fingerprint,
            } = radio::controller_admin_via(
                &system,
                transport,
                &ControllerAdminRequest::ExportSource {
                    project_id: project_id.clone(),
                    environment_id: environment_id.clone(),
                },
            )?
            else {
                return Err(HostControlError::backend_rejected(
                    "Controller export source is unavailable",
                )
                .into());
            };
            if resources.owner_id != project_id || resources.environment_id != environment_id {
                return Err(HostControlError::provider_contract_mismatch().into());
            }
            (target, *resources, plan_fingerprint)
        };
        let destination = absolute_path(self.destination)?;
        let destination_handle = Id::new(format!(
            "destination-{}",
            &Digest::of_text(&destination.to_string_lossy()).as_str()[7..39]
        ))?;
        let observations = spacesuit_provider_docker::lifecycle::resource_observations(&resources)?;
        let preview = ExportPreview::create(
            OperationScope::Environment {
                project_id: project_id.clone(),
                environment_id: environment_id.clone(),
            },
            plan,
            destination_handle,
            &observations,
        )?;
        let mut exporter = DockerWorkspaceExporter::new(target, resources, destination)?;
        // This journal records only the host file export. No lifecycle state or
        // Controller operation is reconstructed locally.
        let mut journal = store.open_or_create_journal(&project_id, &environment_id)?;
        let receipt = preview
            .execution(&observations, &mut journal)
            .apply(&mut exporter)?;
        drop(native_guard);
        print_json!(receipt);
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
enum GarbageScope {
    Compute,
    Workspace,
    CodexSession,
    Credentials,
    Caches,
    CopiedInput,
    RuntimeOverlay,
    ServiceState,
    ControllerJournal,
    Engine,
    RadioState,
    RadioSpool,
    RadioStaging,
}

impl From<GarbageScope> for DurabilityScope {
    fn from(value: GarbageScope) -> Self {
        match value {
            GarbageScope::Compute => Self::Compute,
            GarbageScope::Workspace => Self::Workspace,
            GarbageScope::CodexSession => Self::CodexSession,
            GarbageScope::Credentials => Self::Credentials,
            GarbageScope::Caches => Self::Caches,
            GarbageScope::CopiedInput => Self::CopiedInput,
            GarbageScope::RuntimeOverlay => Self::RuntimeOverlay,
            GarbageScope::ServiceState => Self::ServiceState,
            GarbageScope::ControllerJournal => Self::ControllerJournal,
            GarbageScope::Engine => Self::Engine,
            GarbageScope::RadioState => Self::RadioState,
            GarbageScope::RadioSpool => Self::RadioSpool,
            GarbageScope::RadioStaging => Self::RadioStaging,
        }
    }
}

#[derive(Clone, Debug, Args)]
struct DestructiveArguments {
    #[command(flatten)]
    target: RequiredSelection,
    #[arg(long = "scope", value_enum, value_delimiter = ',', required = true)]
    scopes: Vec<GarbageScope>,
    /// Inspect the exact candidate set without mutation.
    #[arg(long)]
    dry_run: bool,
    /// Authorization ID returned by the unchanged dry-run preview.
    #[arg(long)]
    authorization: Option<String>,
}

fn run_destructive(
    operation: DestructiveOperation,
    arguments: DestructiveArguments,
    recreate_overrides: Option<ProjectOverrideArguments>,
) -> Result<(), CommandError> {
    let project = arguments.target.project_id()?;
    if let Some(runtime) = runtime::kubernetes::for_project(&project)? {
        let system = spacesuit_runtime::KubernetesControllerAdministration::for_runtime(&runtime)?;
        let selected = arguments.target.runtime_environment(&system)?;
        return run_runtime_cleanup(operation, arguments, recreate_overrides, &system, selected);
    }
    let system = runtime::system_for_project(&project)?;
    let selected = arguments.target.runtime_environment(&system)?;
    if selected.environment.restart_supported {
        return run_runtime_cleanup(operation, arguments, recreate_overrides, &system, selected);
    }
    let (store, mut state) = selected_state(
        &arguments.target.config,
        &arguments.target.project,
        &arguments.target.environment,
        &arguments.target.session,
    )?;
    let preview_resources = inactive_resources(&state);
    let preview = DestructivePreview::new(
        operation,
        OperationScope::Environment {
            project_id: state.project_id.clone(),
            environment_id: state.environment_id.clone(),
        },
        if operation == DestructiveOperation::GarbageCollection {
            None
        } else {
            Some(state.plan_fingerprint.clone().ok_or_else(|| {
                HostControlError::invalid(
                    "destructive environment operation requires the accepted plan",
                )
            })?)
        },
        arguments.scopes.into_iter().map(Into::into).collect(),
        &preview_resources,
    )?;
    if arguments.dry_run {
        if arguments.authorization.is_some() {
            return Err(HostControlError::invalid(
                "a destructive dry run does not accept authorization",
            )
            .into());
        }
        print_json!(preview);
        return Ok(());
    }
    let authorization = arguments.authorization.ok_or_else(|| {
        HostControlError::invalid(
            "destructive apply requires the authorization from the unchanged dry run",
        )
    })?;
    if preview.destructive_authorization_id != Id::new(authorization)? {
        return Err(HostControlError::destructive_refused().into());
    }
    let recreate = if let Some(overrides) = recreate_overrides {
        let (project_root, configuration) =
            recreate_configuration(arguments.target.config, overrides)?;
        let record = runtime::load_docker_operation_record(&store, &state)?;
        if configuration.project_id() != state.project_id.as_str()
            || configuration.configuration_digest() != record.configuration_digest()
        {
            return Err(HostControlError::invalid(
                "recreate configuration and overrides do not match the selected environment",
            )
            .into());
        }
        runtime::validate_radio_relaunch_transition(configuration.radio_enabled(), Some(&record))?;
        Some((
            project_root.to_path_buf(),
            configuration,
            record.environment_instance_id().clone(),
        ))
    } else {
        None
    };
    let (environment_set, current) = lock_unchanged_environment(&store, &state)?;
    state = current;
    project::stop_environment(&store, &mut state)?;
    require_stopped_destructive_state(&state)?;
    let receipt = runtime::apply_docker_cleanup(
        &store,
        &mut state,
        &preview,
        &preview.destructive_authorization_id,
    )?;
    if let Some((project_root, configuration, environment_instance)) = recreate {
        let launched = activate_prepared_project_locked(
            &environment_set,
            PreparedProject {
                canonical_root: project_root,
                configuration,
                fresh: None,
            },
            &environment_instance,
            false,
        )?;
        print_json!(serde_json::json!({
            "schema": "spacesuit.recreate/v1",
            "cleanup": receipt,
            "environmentId": launched.active.resources.environment_id,
            "appServerInstanceId": launched.process.app_server_instance_id,
            "codexRelease": launched.runtime.release,
        }));
    } else {
        print_json!(receipt);
    }
    Ok(())
}

fn recreate_configuration(
    config: PathBuf,
    overrides: ProjectOverrideArguments,
) -> Result<(PathBuf, ConfigurationDocument), CommandError> {
    let config = absolute_path(config)?;
    let devcontainer = config.parent().ok_or_else(|| {
        HostControlError::invalid("recreate configuration has no project directory")
    })?;
    if config.file_name().and_then(|name| name.to_str()) != Some("spacesuit.yaml")
        || devcontainer.file_name().and_then(|name| name.to_str()) != Some(".devcontainer")
    {
        return Err(HostControlError::invalid(
            "recreate requires <project>/.devcontainer/spacesuit.yaml",
        )
        .into());
    }
    let project_root = devcontainer
        .parent()
        .ok_or_else(|| HostControlError::invalid("recreate configuration has no project root"))?;
    let overrides = overrides.resolve(project_root);
    let configuration = ConfigurationDocument::from_path_with_overrides(&config, &overrides)?;
    Ok((
        project_root.to_path_buf(),
        runtime::kubernetes::resolve_configuration(configuration)?,
    ))
}

fn run_runtime_cleanup<C: ControllerAdministration>(
    operation: DestructiveOperation,
    arguments: DestructiveArguments,
    recreate_overrides: Option<ProjectOverrideArguments>,
    system: &C,
    selected: spacesuit_runtime::EnvironmentSummary<
        <C::ResourceSet as RuntimeResources>::InventoryObservation,
    >,
) -> Result<(), CommandError> {
    use spacesuit_core::runtime_control::{
        RUNTIME_CONTROLLER_CONTRACT_VERSION, RuntimeControllerOperation, RuntimeControllerOutcome,
        RuntimeControllerRequest,
    };
    use spacesuit_runtime::{ControllerAdminRequest, ControllerAdminResponse};

    let ControllerAdminResponse::RemovalPreview {
        environment,
        preview,
    } = system.controller_admin(&ControllerAdminRequest::PreviewRemoval {
        operation,
        project_id: selected.environment.project_id.clone(),
        environment_id: selected.environment.environment_id.clone(),
        components: arguments.scopes.into_iter().map(Into::into).collect(),
    })?
    else {
        return Err(HostControlError::backend_rejected(
            "Controller cleanup preview is unavailable",
        )
        .into());
    };
    if environment.environment != selected.environment || preview.operation != operation {
        return Err(HostControlError::destructive_refused().into());
    }
    if arguments.dry_run {
        if arguments.authorization.is_some() {
            return Err(HostControlError::invalid(
                "a destructive dry run does not accept authorization",
            )
            .into());
        }
        print_json!(preview);
        return Ok(());
    }
    let authorization = arguments.authorization.ok_or_else(|| {
        HostControlError::invalid(
            "destructive apply requires the authorization from the unchanged dry run",
        )
    })?;
    if preview.destructive_authorization_id != Id::new(authorization)? {
        return Err(HostControlError::destructive_refused().into());
    }
    let selected = environment.environment;
    let invocation = Digest::of_text(&format!(
        "{}:{}",
        std::process::id(),
        jiff::Timestamp::now()
    ));
    let request = RuntimeControllerRequest {
        contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
        operation: RuntimeControllerOperation::DeleteEnvironment,
        runtime_id: selected.runtime_id,
        project_id: Some(selected.project_id),
        environment_id: selected.environment_id,
        profile_generation: Some(selected.profile_generation),
        expected_environment_generation: Some(selected.environment_generation),
        creation_idempotency_key: None,
        idempotency_key: Id::new(format!("cleanup-{}", &invocation.as_str()[7..39]))?,
        retain_state: Some(false),
    };
    if let Some(overrides) = recreate_overrides {
        let (_, configuration) = recreate_configuration(arguments.target.config, overrides)?;
        let key_digest = request.digest()?;
        let key = Id::new(format!("recreate-launch-{}", &key_digest.as_str()[7..39]))?;
        let response = system.controller_admin(&ControllerAdminRequest::RecreateEnvironment {
            request: request.clone(),
            preview,
            configuration_digest: configuration.configuration_digest().clone(),
        })?;
        let launched =
            runtime::await_runtime_launch(system, key, request.environment_id, response)?;
        print_json!(serde_json::json!({
            "schema": "spacesuit.recreate/v1",
            "environmentId": launched.resources.environment_id(),
            "appServerInstanceId": launched.process.app_server_instance_id,
            "codexRelease": launched.runtime.release,
        }));
        return Ok(());
    }
    let ControllerAdminResponse::ComponentRemoval {
        receipt,
        remaining_resources,
    } = system.controller_admin(&ControllerAdminRequest::RemoveComponents {
        request: request.clone(),
        preview: preview.clone(),
    })?
    else {
        return Err(HostControlError::backend_rejected("Controller cleanup failed").into());
    };
    receipt.validate_for_component_removal(&request)?;
    if receipt.outcome != RuntimeControllerOutcome::Observed {
        return Err(HostControlError::backend_rejected(format!(
            "Environment cleanup did not complete ({:?})",
            receipt.error_code
        ))
        .into());
    }
    for resource in &remaining_resources {
        resource.validate()?;
        if resource.observed_ownership.as_ref() != Some(&resource.recorded_ownership)
            || !preview.candidates.iter().any(|candidate| {
                !candidate.selected && candidate.ownership == resource.recorded_ownership
            })
        {
            return Err(HostControlError::provider_contract_mismatch().into());
        }
    }
    print_json!(receipt);
    Ok(())
}

macro_rules! destructive_command {
    ($name:ident, $operation:expr) => {
        #[derive(Clone, Debug, Args)]
        pub struct $name {
            #[command(flatten)]
            arguments: DestructiveArguments,
        }

        impl $name {
            pub fn run(self) -> Result<(), CommandError> {
                run_destructive($operation, self.arguments, None)
            }
        }
    };
}

destructive_command!(ResetCommand, DestructiveOperation::Reset);

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, ValueEnum, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
enum RemoveComponent {
    Compute,
    Workspace,
    CodexSession,
    Engine,
}

impl RemoveComponent {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Compute => "compute",
            Self::Workspace => "workspace",
            Self::CodexSession => "codex-session",
            Self::Engine => "engine",
        }
    }
}

impl From<RemoveComponent> for DurabilityScope {
    fn from(value: RemoveComponent) -> Self {
        match value {
            RemoveComponent::Compute => Self::Compute,
            RemoveComponent::Workspace => Self::Workspace,
            RemoveComponent::CodexSession => Self::CodexSession,
            RemoveComponent::Engine => Self::Engine,
        }
    }
}

const ALL_REMOVE_COMPONENTS: [RemoveComponent; 4] = [
    RemoveComponent::Compute,
    RemoveComponent::Workspace,
    RemoveComponent::CodexSession,
    RemoveComponent::Engine,
];

#[derive(Clone, Debug, Subcommand)]
enum RemoveTarget {
    /// Uninstall a named Kubernetes runtime and all its installation-owned data.
    Runtime {
        name: String,
        /// Stop compute and preserve exact state bindings for later reinstall.
        #[arg(long)]
        retain_state: bool,
    },
    /// Remove the Radio Hub runtime but retain its configuration and credentials.
    Hub,
    /// Remove the Runtime Controller runtime but retain its installation state.
    Controller,
    /// Remove every project environment plus the Hub and Runtime Controller runtimes.
    All,
}

#[derive(Clone, Debug, Args)]
pub struct RemoveCommand {
    /// Remove one installation-scoped service or every Spacesuit runtime.
    #[command(subcommand)]
    target: Option<RemoveTarget>,

    /// Select a registered project name instead of the current project.
    #[arg(long, value_name = "NAME")]
    project: Option<String>,

    /// Select one session directly; omit to choose environments interactively.
    #[arg(long, value_name = "NAME")]
    session: Option<EnvironmentInstanceId>,

    /// Remove only the selected components; omission selects all four.
    #[arg(short = 'c', long = "component", value_enum, value_delimiter = ',')]
    components: Vec<RemoveComponent>,

    /// Show the exact selected resources without changing them.
    #[arg(long, global = true)]
    dry_run: bool,

    /// Skip confirmation after environment selection; does not choose environments.
    #[arg(short = 'y', long, global = true, conflicts_with = "dry_run")]
    yes: bool,

    /// Select human or closed JSON output.
    #[arg(long, value_enum, default_value_t = project::OperationFormat::Human, global = true)]
    format: project::OperationFormat,
}

impl RemoveCommand {
    pub fn run(self) -> Result<(), CommandError> {
        if self.target.is_some()
            && (self.project.is_some() || self.session.is_some() || !self.components.is_empty())
        {
            return Err(HostControlError::invalid(
                "installation removal does not accept project, session, or component selectors",
            )
            .into());
        }
        match self.target {
            Some(RemoveTarget::Runtime { name, retain_state }) => {
                run_runtime_remove(name, retain_state, self.dry_run, self.yes, self.format)
            }
            Some(RemoveTarget::Hub) => {
                run_system_remove("hub", self.dry_run, self.yes, self.format)
            }
            Some(RemoveTarget::Controller) => {
                run_system_remove("controller", self.dry_run, self.yes, self.format)
            }
            Some(RemoveTarget::All) => run_remove_all(self.dry_run, self.yes, self.format),
            None => run_project_remove(
                self.project,
                self.session,
                self.components,
                self.dry_run,
                self.yes,
                self.format,
            ),
        }
    }
}

fn run_runtime_remove(
    name: String,
    retain_state: bool,
    dry_run: bool,
    yes: bool,
    format: project::OperationFormat,
) -> Result<(), CommandError> {
    use spacesuit_runtime::installation::{self, RemovalStage};
    let name = Id::new(name)?;
    let store = OperationsStore::for_current_user()?;
    let preview = installation::preview_removal(&store, &name, retain_state)?;
    let value = serde_json::json!({"schema":"spacesuit.remove-preview/v1", "mode":"runtime", "installation":preview});
    let mut human = if retain_state {
        format!(
            "Stop runtime {name} and preserve its environment disks, service state, credentials, registrations and shared-source copies for reinstall."
        )
    } else {
        format!(
            "Permanently uninstall runtime {name}. Delete all its environment disks, service state, credentials, registrations and installation copies of shared sources."
        )
    };
    for environment in &preview.environments {
        human.push_str(&format!(
            "\n  Environment {}/{} ({} owned resources)",
            environment
                .request
                .project_id
                .as_ref()
                .expect("validated removal project"),
            environment.session,
            environment.resources.len()
        ));
    }
    for object in &preview.installation.objects {
        human.push_str(&format!(
            "\n  {} {}/{}",
            object.resource.kind,
            object
                .namespace
                .as_ref()
                .map(|namespace| namespace.name.as_str())
                .unwrap_or("cluster"),
            object.name.as_str()
        ));
    }
    human.push_str("\nThe Kubernetes cluster and original external source files are preserved.");
    if dry_run {
        return render_remove(format, &value, &human);
    }
    render_remove_before_apply(format, &value, &human)?;
    let question = if retain_state {
        "Stop this runtime and retain its state?"
    } else {
        "Permanently uninstall this runtime and delete all its owned data?"
    };
    if !yes && !confirm_remove(question)? {
        return render_remove_cancelled(format);
    }
    installation::remove(&store, &preview, |stage| {
        if stage == RemovalStage::Complete {
            // Keep the completed installation record and its bindings until
            // exact native client cleanup succeeds, so an error can be retried.
            crate::commands::foundation::unregister_kubernetes_desktop(
                &preview.runtime_id,
                &preview.namespaces,
            )
            .map_err(|error| match error {
                CommandError::HostControl(error) => error,
                error => HostControlError::backend_rejected(format!(
                    "native client registration cleanup is incomplete: {error}"
                )),
            })?;
        }
        if matches!(format, project::OperationFormat::Human) {
            let text = match stage {
                RemovalStage::ClosingAdmission => {
                    "Closing admission and rechecking the selected resources"
                }
                RemovalStage::Environments => "Removing or stopping the selected environments",
                RemovalStage::SystemServices => "Stopping the Controller and Hub writers",
                RemovalStage::Claims => "Reclaiming installation-owned storage",
                RemovalStage::NodeFiles => "Removing installation files from the nodes",
                RemovalStage::Engine => "Stopping the node engine",
                RemovalStage::Namespaces => "Removing installation resources and namespaces",
                RemovalStage::StorageConfiguration => "Retiring installation storage configuration",
                RemovalStage::Complete | RemovalStage::Retained => return Ok(()),
            };
            eprintln!("{text}…");
        }
        Ok(())
    })?;
    let human = if retain_state {
        format!("Runtime {name} is stopped. Its state is retained for reinstall.")
    } else {
        format!("Runtime {name} and its owned data were removed.")
    };
    render_remove(
        format,
        &serde_json::json!({"schema":"spacesuit.remove/v1", "mode":"runtime", "name":name,
        "runtimeId":preview.runtime_id, "retainState":retain_state, "complete":true}),
        &human,
    )
}

fn run_project_remove(
    project: Option<String>,
    session: Option<EnvironmentInstanceId>,
    components: Vec<RemoveComponent>,
    dry_run: bool,
    yes: bool,
    format: project::OperationFormat,
) -> Result<(), CommandError> {
    let project_id = match project {
        Some(project) => Id::new(project)?,
        None => Id::new(
            ConfigurationDocument::from_path(current_project_configuration()?)
                .map_err(|_| {
                    HostControlError::invalid(
                        "remove could not read the current project's configuration",
                    )
                })?
                .project_id(),
        )?,
    };
    let store = OperationsStore::for_current_user()?;
    let sessions = match session {
        Some(session) => vec![session],
        None => {
            let choices = project_removal_choices(&store, &project_id)?;
            if choices.is_empty() {
                return render_remove(
                    format,
                    &serde_json::json!({
                        "schema": if dry_run { "spacesuit.remove-preview/v1" } else { "spacesuit.remove/v1" },
                        "mode": "project", "projectId": project_id, "environments": [],
                        "changed": false, "sharedServices": "retained",
                    }),
                    &format!("Project '{project_id}' has no environments to remove."),
                );
            }
            choose_removal_sessions(&project_id, &choices)?
        }
    };
    if sessions.is_empty() {
        return render_remove_cancelled(format);
    }
    let (full_removal, components) = remove_component_selection(components);
    let mut selections = sessions
        .into_iter()
        .map(|session| {
            prepare_project_removal(&store, &project_id, session, full_removal, &components)
        })
        .collect::<Result<Vec<_>, _>>()?;
    // An unfinished launch holds the Controller's existing reservation.
    selections.sort_by_key(|selection| {
        !matches!(&selection.owner, ProjectRemovalOwner::Runtime { request, .. }
            if request.creation_idempotency_key.is_some())
    });
    let preview = if selections.len() == 1 {
        selections[0].preview.clone()
    } else {
        serde_json::json!({
            "schema": "spacesuit.remove-preview/v1", "mode": "project",
            "projectId": project_id,
            "environments": selections.iter().map(|selection| &selection.preview).collect::<Vec<_>>(),
            "sharedServices": "retained",
        })
    };
    let human = selections
        .iter()
        .map(|selection| selection.human.as_str())
        .collect::<Vec<_>>()
        .join("\n\n");
    if dry_run {
        return render_remove(format, &preview, &human);
    }
    render_remove_before_apply(format, &preview, &human)?;
    if !yes && !confirm_remove("Permanently remove these selected resources?")? {
        return render_remove_cancelled(format);
    }
    let mut results = Vec::new();
    for selection in selections {
        let result =
            apply_project_removal(&store, &project_id, &selection, full_removal, &components);
        match result {
            Ok(result) => {
                eprintln!("Removal completed for {project_id}/{}.", selection.session);
                results.push(result);
            }
            Err(error) => {
                eprintln!(
                    "Removal stopped at {project_id}/{}; {} selected environment(s) completed.",
                    selection.session,
                    results.len()
                );
                return Err(error);
            }
        }
    }
    let count = results.len();
    let result = if count == 1 {
        results.pop().expect("one removal result")
    } else {
        serde_json::json!({
            "schema": "spacesuit.remove/v1", "mode": "project", "projectId": project_id,
            "environments": results, "preview": preview, "sharedServices": "retained",
        })
    };
    let human = if full_removal {
        format!("Removed {count} selected environment(s); shared services retained.")
    } else {
        format!(
            "Selected components removed from {count} environment(s); environment registrations and shared services retained."
        )
    };
    render_remove(format, &result, &human)
}

#[derive(Debug, Eq, PartialEq)]
struct RemovalChoice {
    session: EnvironmentInstanceId,
    environment_id: Id,
    state: String,
}

fn runtime_removal_choices<R: spacesuit_core::backend::RuntimeResources>(
    project_id: &Id,
    response: &spacesuit_runtime::ControllerAdminResponse<R>,
) -> Result<Vec<RemovalChoice>, HostControlError> {
    use spacesuit_runtime::ControllerAdminResponse;
    let ControllerAdminResponse::Inventory {
        environments,
        unfinished_environment,
        ..
    } = response
    else {
        return Err(HostControlError::backend_rejected(
            "Controller inventory is unavailable",
        ));
    };
    let mut choices = environments
        .iter()
        .filter(|entry| &entry.environment.project_id == project_id)
        .map(|entry| RemovalChoice {
            session: entry.environment_instance.clone(),
            environment_id: entry.environment.environment_id.clone(),
            state: if entry.environment.running {
                "running"
            } else {
                "stopped"
            }
            .to_owned(),
        })
        .collect::<Vec<_>>();
    if let Some(entry) = unfinished_environment
        .as_ref()
        .filter(|entry| &entry.launch.project_id == project_id)
    {
        choices.push(RemovalChoice {
            session: entry.environment_instance.clone(),
            environment_id: entry
                .launch
                .environment_id
                .clone()
                .ok_or_else(HostControlError::provider_contract_mismatch)?,
            state: if entry.removal.is_some() {
                "removal incomplete"
            } else {
                "launch unfinished"
            }
            .to_owned(),
        });
    }
    Ok(choices)
}

fn project_removal_choices(
    store: &OperationsStore,
    project_id: &Id,
) -> Result<Vec<RemovalChoice>, CommandError> {
    use spacesuit_runtime::ControllerAdminRequest;
    if let Some(runtime) = runtime::kubernetes::for_project(project_id)? {
        let system = spacesuit_runtime::KubernetesControllerAdministration::for_runtime(&runtime)?;
        let response = system.controller_admin(&ControllerAdminRequest::Inventory)?;
        let mut choices = runtime_removal_choices(project_id, &response)?;
        choices.sort_by(|left, right| left.session.cmp(&right.session));
        return Ok(choices);
    }
    let system = runtime::system_for_project(project_id)?;
    let transport = radio::controller_reconciliation_transport(&system)?;
    let response =
        radio::controller_admin_via(&system, transport, &ControllerAdminRequest::Inventory)?;
    let mut choices = runtime_removal_choices(project_id, &response)?;
    for state in store
        .all_environment_states()?
        .into_iter()
        .filter(|state| &state.project_id == project_id && state.image.is_some())
    {
        let record = runtime::load_docker_operation_record(store, &state)?;
        if record.resources().network_access
            != spacesuit_provider_docker::DockerNetworkAccess::Isolated
        {
            continue;
        }
        let choice = RemovalChoice {
            session: record.environment_instance_id().clone(),
            environment_id: state.environment_id,
            state: format!("{:?}", state.lifecycle).to_ascii_lowercase(),
        };
        if let Some(existing) = choices
            .iter_mut()
            .find(|entry| entry.environment_id == choice.environment_id)
        {
            if existing.session != choice.session {
                return Err(HostControlError::provider_contract_mismatch().into());
            }
            *existing = choice;
        } else {
            choices.push(choice);
        }
    }
    choices.sort_by(|left, right| left.session.cmp(&right.session));
    if choices
        .windows(2)
        .any(|pair| pair[0].session == pair[1].session)
    {
        return Err(HostControlError::provider_contract_mismatch().into());
    }
    Ok(choices)
}

fn choose_removal_sessions(
    project_id: &Id,
    choices: &[RemovalChoice],
) -> Result<Vec<EnvironmentInstanceId>, CommandError> {
    if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        return Err(HostControlError::invalid(format!(
            "Choose an environment interactively with 'spacesuit remove --project {project_id}', or pass '--session NAME'. --yes skips confirmation, not environment selection."
        )).into());
    }
    let items = choices
        .iter()
        .map(|choice| {
            format!(
                "{}  [{}]  {}",
                choice.session, choice.state, choice.environment_id
            )
        })
        .collect::<Vec<_>>();
    eprintln!("Up/Down: move  Space: check/uncheck  Enter: continue  Esc: cancel");
    let terminal = dialoguer::console::Term::stderr();
    let selected = dialoguer::MultiSelect::new()
        .with_prompt(format!("Environments in project '{project_id}'"))
        .items(&items)
        .max_length(10)
        .report(false)
        .interact_on_opt(&terminal);
    // The prompt restores the cursor on success; restore it on input/output errors too.
    let restored = terminal.show_cursor().and_then(|()| terminal.flush());
    let selected = selected.map_err(|_| {
        HostControlError::invalid("Environment selection failed; nothing was removed.")
    })?;
    restored.map_err(|_| {
        HostControlError::invalid("Terminal restoration failed; nothing was removed.")
    })?;
    Ok(selected
        .unwrap_or_default()
        .into_iter()
        .map(|index| choices[index].session.clone())
        .collect())
}

fn missing_removal_session(project_id: &Id, session: &EnvironmentInstanceId) -> HostControlError {
    HostControlError::invalid(format!(
        "Project '{project_id}' has no environment for session '{session}'. Run 'spacesuit remove --project {project_id}' to choose an environment, or 'spacesuit list --project {project_id}' and pass '--session NAME'."
    ))
}

struct ProjectRemovalSelection {
    session: EnvironmentInstanceId,
    environment_id: Id,
    preview: serde_json::Value,
    human: String,
    owner: ProjectRemovalOwner,
}

enum ProjectRemovalOwner {
    Native {
        state: Box<EnvironmentStateRecord>,
        ownership: DestructivePreview,
    },
    Runtime {
        request: Box<spacesuit_core::runtime_control::RuntimeControllerRequest>,
        ownership: Option<DestructivePreview>,
    },
}

fn prepare_project_removal(
    store: &OperationsStore,
    project_id: &Id,
    selected_session: EnvironmentInstanceId,
    full_removal: bool,
    components: &BTreeSet<RemoveComponent>,
) -> Result<ProjectRemovalSelection, CommandError> {
    let environment_id = Id::new(
        derive_environment_id(project_id.as_str(), &selected_session).map_err(|_| {
            HostControlError::invalid("selected session could not be mapped to an environment")
        })?,
    )?;
    if runtime::kubernetes::for_project(project_id)?.is_some() {
        return prepare_runtime_removal(
            project_id.clone(),
            environment_id,
            selected_session,
            full_removal,
            components,
        );
    }
    let local = store.read_environment(project_id, &environment_id)?;
    let native_strong = local
        .as_ref()
        .filter(|state| state.image.is_some())
        .map(|state| {
            runtime::load_docker_operation_record(store, state).map(|record| {
                record.resources().network_access
                    == spacesuit_provider_docker::DockerNetworkAccess::Isolated
            })
        })
        .transpose()?
        .unwrap_or(false);
    if !native_strong {
        return prepare_runtime_removal(
            project_id.clone(),
            environment_id,
            selected_session,
            full_removal,
            components,
        );
    }
    let state = local.ok_or_else(|| {
        HostControlError::invalid("the selected project session has no recorded environment")
    })?;
    validate_removal_state(&state, components)?;
    let removal_preview = environment_remove_preview(&state, components)?;
    let selected_resource_count = removal_preview.selected_candidates().count();
    let retained_resources = removal_preview.candidates.len() - selected_resource_count;
    let preview = serde_json::json!({
        "schema": "spacesuit.remove-preview/v1",
        "mode": "environment",
        "projectId": state.project_id,
        "environmentId": state.environment_id,
        "lifecycle": state.lifecycle,
        "session": selected_session,
        "fullRemoval": full_removal,
        "components": components,
        "ownership": removal_preview,
        "sharedServices": "retained"
    });
    let preview_human = environment_remove_human_preview(
        &state.project_id,
        &selected_session,
        components,
        &removal_preview,
        retained_resources,
    );
    Ok(ProjectRemovalSelection {
        session: selected_session,
        environment_id,
        preview,
        human: preview_human,
        owner: ProjectRemovalOwner::Native {
            state: Box::new(state),
            ownership: removal_preview,
        },
    })
}

fn prepare_runtime_removal(
    project_id: Id,
    environment_id: Id,
    session: EnvironmentInstanceId,
    full_removal: bool,
    components: &BTreeSet<RemoveComponent>,
) -> Result<ProjectRemovalSelection, CommandError> {
    if let Some(runtime) = runtime::kubernetes::for_project(&project_id)? {
        let system = spacesuit_runtime::KubernetesControllerAdministration::for_runtime(&runtime)?;
        return prepare_runtime_removal_on(
            &system,
            project_id,
            environment_id,
            session,
            full_removal,
            components,
        );
    }
    let system = runtime::system_for_project(&project_id)?;
    let transport = radio::controller_reconciliation_transport(&system)?;
    prepare_runtime_removal_on(
        &radio::ControllerReconciliation {
            system: &system,
            transport,
        },
        project_id,
        environment_id,
        session,
        full_removal,
        components,
    )
}

fn prepare_runtime_removal_on<C: ControllerAdministration>(
    system: &C,
    project_id: Id,
    environment_id: Id,
    session: EnvironmentInstanceId,
    full_removal: bool,
    components: &BTreeSet<RemoveComponent>,
) -> Result<ProjectRemovalSelection, CommandError> {
    use spacesuit_core::runtime_control::RuntimeControllerControlFailure;
    use spacesuit_runtime::{ControllerAdminRequest, ControllerAdminResponse};
    let response = system.controller_admin(&ControllerAdminRequest::PreviewRemoval {
        operation: DestructiveOperation::Remove,
        project_id: project_id.clone(),
        environment_id: environment_id.clone(),
        components: components
            .iter()
            .copied()
            .map(DurabilityScope::from)
            .collect(),
    })?;
    if matches!(
        response,
        ControllerAdminResponse::Failed {
            failure: RuntimeControllerControlFailure::Invalid,
        }
    ) {
        let inventory = system.controller_admin(&ControllerAdminRequest::Inventory)?;
        let choices = runtime_removal_choices(&project_id, &inventory)?;
        if !choices
            .iter()
            .any(|choice| choice.environment_id == environment_id)
        {
            return Err(missing_removal_session(&project_id, &session).into());
        }
    }
    let selection = runtime_removal_selection(
        &project_id,
        &environment_id,
        &session,
        full_removal,
        components,
        response,
    )?;
    Ok(ProjectRemovalSelection {
        session,
        environment_id,
        preview: selection.preview,
        human: selection.human,
        owner: ProjectRemovalOwner::Runtime {
            request: Box::new(selection.request),
            ownership: selection.ownership,
        },
    })
}

fn apply_project_removal(
    store: &OperationsStore,
    project_id: &Id,
    selection: &ProjectRemovalSelection,
    full_removal: bool,
    components: &BTreeSet<RemoveComponent>,
) -> Result<serde_json::Value, CommandError> {
    let remaining = match &selection.owner {
        ProjectRemovalOwner::Native { state, ownership } => {
            let (_environment_set, mut current) = lock_unchanged_environment(store, state)?;
            remove_environment(store, &mut current, ownership, full_removal, None)?;
            current.resources
        }
        ProjectRemovalOwner::Runtime { request, ownership } => {
            let ownership = if full_removal {
                None
            } else {
                ownership.clone()
            };
            let remaining = if let Some(runtime) = runtime::kubernetes::for_project(project_id)? {
                let system =
                    spacesuit_runtime::KubernetesControllerAdministration::for_runtime(&runtime)?;
                apply_runtime_removal(&system, request, ownership)?
            } else {
                let system = runtime::system_for_project(project_id)?;
                let transport = radio::controller_reconciliation_transport(&system)?;
                apply_runtime_removal(
                    &radio::ControllerReconciliation {
                        system: &system,
                        transport,
                    },
                    request,
                    ownership,
                )?
            };
            if full_removal {
                crate::commands::foundation::unregister_desktop(
                    project_id,
                    &selection.session,
                    &selection.environment_id,
                    None,
                )?;
            }
            remaining
        }
    };
    Ok(serde_json::json!({
        "schema": "spacesuit.remove/v1", "mode": "environment",
        "projectId": project_id, "environmentId": selection.environment_id,
        "fullRemoval": full_removal, "components": components, "preview": selection.preview,
        "remainingResources": remaining, "sharedServices": "retained",
    }))
}

struct RuntimeRemovalSelection {
    request: spacesuit_core::runtime_control::RuntimeControllerRequest,
    ownership: Option<DestructivePreview>,
    preview: serde_json::Value,
    human: String,
    session: EnvironmentInstanceId,
}

fn runtime_removal_selection<R: spacesuit_core::backend::RuntimeResources>(
    project_id: &Id,
    environment_id: &Id,
    session: &EnvironmentInstanceId,
    full_removal: bool,
    components: &BTreeSet<RemoveComponent>,
    response: spacesuit_runtime::ControllerAdminResponse<R>,
) -> Result<RuntimeRemovalSelection, CommandError> {
    use spacesuit_core::runtime_control::{
        RUNTIME_CONTROLLER_CONTRACT_VERSION, RuntimeControllerOperation, RuntimeControllerRequest,
    };
    use spacesuit_runtime::ControllerAdminResponse;
    let make_request = |runtime_id,
                        profile_generation,
                        expected_environment_generation,
                        creation_idempotency_key: Option<Id>| {
        let invocation = if full_removal {
            Digest::of_json(&serde_json::json!({
                "operation": "remove-environment", "runtimeId": runtime_id,
                "projectId": project_id, "environmentId": environment_id,
                "registrationGeneration": profile_generation,
                "environmentGeneration": expected_environment_generation,
                "creationKey": creation_idempotency_key,
            }))
            .map_err(|_| HostControlError::provider_contract_mismatch())?
        } else {
            Digest::of_text(&format!(
                "{}:{}",
                std::process::id(),
                jiff::Timestamp::now()
            ))
        };
        Ok::<_, HostControlError>(RuntimeControllerRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            operation: RuntimeControllerOperation::DeleteEnvironment,
            runtime_id,
            project_id: Some(project_id.clone()),
            environment_id: environment_id.clone(),
            profile_generation,
            expected_environment_generation,
            creation_idempotency_key,
            idempotency_key: Id::new(format!("remove-{}", &invocation.as_str()[7..39]))?,
            retain_state: Some(false),
        })
    };
    let (request, ownership, preview, human) = match response {
        ControllerAdminResponse::RemovalPreview {
            environment,
            preview: ownership,
        } => {
            if environment.environment.project_id != *project_id
                || environment.environment.environment_id != *environment_id
                || environment.environment_instance != *session
                || !environment.environment.delete_supported
                || full_removal
                    && ownership.selected_candidates().count() != ownership.candidates.len()
            {
                return Err(HostControlError::destructive_refused().into());
            }
            let retained_count =
                ownership.candidates.len() - ownership.selected_candidates().count();
            let preview = serde_json::json!({
                "schema": "spacesuit.remove-preview/v1", "mode": "environment",
                "projectId": project_id, "environmentId": environment_id,
                "lifecycle": if environment.environment.running { "ready" } else { "stopped" },
                "session": session, "fullRemoval": full_removal, "components": components,
                "ownership": ownership, "sharedServices": "retained",
            });
            let human = environment_remove_human_preview(
                project_id,
                session,
                components,
                &ownership,
                retained_count,
            );
            let selected = environment.environment;
            (
                make_request(
                    selected.runtime_id,
                    Some(selected.profile_generation),
                    Some(selected.environment_generation),
                    None,
                )?,
                Some(ownership),
                preview,
                human,
            )
        }
        ControllerAdminResponse::UnfinishedRemovalPreview {
            environment,
            resources,
        } => {
            let launch = environment.launch;
            launch.validate()?;
            if !full_removal
                || launch.project_id != *project_id
                || launch.environment_id.as_ref() != Some(environment_id)
                || environment.environment_instance != *session
                || resources.iter().any(|proof| proof.owner_id != *project_id)
            {
                return Err(HostControlError::destructive_refused().into());
            }
            let preview = serde_json::json!({
                "schema": "spacesuit.remove-preview/v1", "mode": "environment",
                "projectId": project_id, "environmentId": environment_id,
                "lifecycle": "unfinished", "session": session, "fullRemoval": true,
                "components": components, "ownedResources": resources, "sharedServices": "retained",
            });
            let mut human = format!(
                "Remove unfinished environment {project_id}/{session} and all {} owned resources:",
                resources.len()
            );
            for resource in &resources {
                human.push_str(&format!("\n  {}", resource.resource_id));
            }
            human.push_str(
                "\nProject registration, host mount sources and shared services are retained.",
            );
            (
                match environment.removal {
                    Some(request)
                        if request.runtime_id == launch.runtime_id
                            && request.project_id.as_ref() == Some(project_id)
                            && request.environment_id == *environment_id
                            && request.creation_idempotency_key.as_ref()
                                == Some(&launch.creation_idempotency_key) =>
                    {
                        request
                    }
                    Some(_) => return Err(HostControlError::provider_contract_mismatch().into()),
                    None => make_request(
                        launch.runtime_id,
                        None,
                        None,
                        Some(launch.creation_idempotency_key),
                    )?,
                },
                None,
                preview,
                human,
            )
        }
        _ => {
            return Err(HostControlError::backend_rejected(
                "Controller removal preview is unavailable",
            )
            .into());
        }
    };
    request
        .validate()
        .map_err(|_| HostControlError::provider_contract_mismatch())?;
    Ok(RuntimeRemovalSelection {
        request,
        ownership,
        preview,
        human,
        session: session.clone(),
    })
}

fn apply_runtime_removal<C: ControllerAdministration>(
    system: &C,
    request: &spacesuit_core::runtime_control::RuntimeControllerRequest,
    ownership: Option<DestructivePreview>,
) -> Result<Vec<ResourceObservation>, CommandError> {
    use spacesuit_core::runtime_control::{
        RuntimeControllerControlRequest, RuntimeControllerControlResponse,
        RuntimeControllerOutcome, RuntimeControllerRemoteReceipt, RuntimeControllerRemoteRequest,
    };
    use spacesuit_runtime::{ControllerAdminRequest, ControllerAdminResponse};
    let full_removal = ownership.is_none();
    let (receipt, remaining) = if full_removal {
        let response = system.controller_request(&RuntimeControllerControlRequest::Runtime {
            request: Box::new(RuntimeControllerRemoteRequest::Retained(request.clone())),
        })?;
        let RuntimeControllerControlResponse::Runtime { receipt } = response else {
            return Err(
                HostControlError::backend_rejected("Controller removal request failed").into(),
            );
        };
        let RuntimeControllerRemoteReceipt::Retained(receipt) = *receipt else {
            return Err(HostControlError::provider_contract_mismatch().into());
        };
        receipt.validate_for_request(request)?;
        (receipt, Vec::new())
    } else {
        let ownership = ownership.ok_or_else(HostControlError::destructive_refused)?;
        let response = system.controller_admin(&ControllerAdminRequest::RemoveComponents {
            request: request.clone(),
            preview: ownership.clone(),
        })?;
        let ControllerAdminResponse::ComponentRemoval {
            receipt,
            remaining_resources,
        } = response
        else {
            return Err(
                HostControlError::backend_rejected("Controller component removal failed").into(),
            );
        };
        receipt.validate_for_component_removal(request)?;
        for resource in &remaining_resources {
            resource.validate()?;
            if resource.observed_ownership.as_ref() != Some(&resource.recorded_ownership)
                || !ownership.candidates.iter().any(|candidate| {
                    !candidate.selected && candidate.ownership == resource.recorded_ownership
                })
            {
                return Err(HostControlError::provider_contract_mismatch().into());
            }
        }
        (receipt, remaining_resources)
    };
    let completed = if full_removal {
        RuntimeControllerOutcome::Deleted
    } else {
        RuntimeControllerOutcome::Observed
    };
    if receipt.outcome != completed {
        return Err(HostControlError::backend_rejected(format!(
            "Environment removal did not complete ({:?})",
            receipt.error_code
        ))
        .into());
    }
    Ok(remaining)
}

fn runtime_remove_all_selections<C: ControllerAdministration>(
    system: &C,
    native: &[EnvironmentStateRecord],
) -> Result<Vec<RuntimeRemovalSelection>, CommandError> {
    use spacesuit_runtime::{ControllerAdminRequest, ControllerAdminResponse};
    let ControllerAdminResponse::Inventory {
        environments,
        unfinished_environment,
        ..
    } = system.controller_admin(&ControllerAdminRequest::Inventory)?
    else {
        return Err(
            HostControlError::backend_rejected("Controller inventory is unavailable").into(),
        );
    };
    let mut targets = environments
        .into_iter()
        .map(|entry| {
            (
                entry.environment.project_id,
                entry.environment.environment_id,
                entry.environment_instance,
            )
        })
        .collect::<Vec<_>>();
    if let Some(entry) = unfinished_environment {
        targets.push((
            entry.launch.project_id,
            entry
                .launch
                .environment_id
                .ok_or_else(HostControlError::provider_contract_mismatch)?,
            entry.environment_instance,
        ));
    }
    targets.sort();
    let components = ALL_REMOVE_COMPONENTS.into_iter().collect::<BTreeSet<_>>();
    let mut selections = targets
        .into_iter()
        .filter(|(project, environment, _)| {
            !native
                .iter()
                .any(|state| &state.project_id == project && &state.environment_id == environment)
        })
        .map(|(project, environment, session)| {
            let response = system.controller_admin(&ControllerAdminRequest::PreviewRemoval {
                operation: DestructiveOperation::Remove,
                project_id: project.clone(),
                environment_id: environment.clone(),
                components: components
                    .iter()
                    .copied()
                    .map(DurabilityScope::from)
                    .collect(),
            })?;
            runtime_removal_selection(
                &project,
                &environment,
                &session,
                true,
                &components,
                response,
            )
        })
        .collect::<Result<Vec<_>, CommandError>>()?;
    // The unfinished creation holds the existing Controller reservation.
    // Resolve it first, before requesting deletion of completed environments.
    selections.sort_by_key(|selection| selection.request.creation_idempotency_key.is_none());
    Ok(selections)
}

fn run_remove_all(
    dry_run: bool,
    yes: bool,
    format: project::OperationFormat,
) -> Result<(), CommandError> {
    let system = radio::NativeRadioSystem::selected(None)?;
    match &system {
        radio::NativeRadioSystem::Docker(administration) => run_remove_all_on(
            &system,
            administration,
            radio::controller_reconciliation_transport(administration)?,
            dry_run,
            yes,
            format,
        ),
        radio::NativeRadioSystem::Kubernetes(administration) => {
            let maintenance = administration
                .client()
                .controller_in_maintenance(administration.deployment())
                .map_err(HostControlError::from)?;
            if maintenance && !dry_run {
                // Resume an interrupted cleanup without reopening admission.
                administration
                    .client()
                    .start_controller_maintenance(administration.deployment())
                    .map_err(HostControlError::from)?;
            } else if !dry_run {
                administration.ensure_controller()?;
            }
            run_remove_all_on(
                &system,
                administration.as_ref(),
                if maintenance {
                    radio::ReconciliationTransport::OneShot
                } else {
                    radio::ReconciliationTransport::Socket
                },
                dry_run,
                yes,
                format,
            )
        }
    }
}

fn native_removal_states(
    system: &radio::NativeRadioSystem,
    store: &OperationsStore,
) -> Result<Vec<EnvironmentStateRecord>, HostControlError> {
    match system {
        radio::NativeRadioSystem::Docker(system) => Ok(store
            .all_environment_states()?
            .into_iter()
            .filter(|state| {
                state.backend.as_ref().is_none_or(|backend| {
                    backend.target_fingerprint == *system.target().fingerprint()
                })
            })
            .collect()),
        // Kubernetes lifecycle state belongs exclusively to its Controller.
        radio::NativeRadioSystem::Kubernetes(_) => Ok(Vec::new()),
    }
}

fn run_remove_all_on<C: ControllerAdministration>(
    system: &radio::NativeRadioSystem,
    administration: &C,
    transport: radio::ReconciliationTransport,
    dry_run: bool,
    yes: bool,
    format: project::OperationFormat,
) -> Result<(), CommandError> {
    use spacesuit_runtime::{ControllerAdminRequest, ControllerAdminResponse};
    let store = OperationsStore::for_current_user()?;
    let mut states = native_removal_states(system, &store)?;
    let components = ALL_REMOVE_COMPONENTS.into_iter().collect::<BTreeSet<_>>();
    for state in &states {
        validate_removal_state(state, &components)?;
        if state.image.is_some()
            && runtime::load_docker_operation_record(&store, state)?
                .resources()
                .network_access
                != spacesuit_provider_docker::DockerNetworkAccess::Isolated
        {
            return Err(HostControlError::destructive_refused().into());
        }
    }
    let environment_previews = states
        .iter()
        .map(|state| environment_remove_preview(state, &components))
        .collect::<Result<Vec<_>, _>>()?;
    let initial = radio::ControllerReconciliation {
        system: administration,
        transport,
    };
    let selected_runtime = runtime_remove_all_selections(&initial, &states)?;
    let shared_network = match system {
        radio::NativeRadioSystem::Docker(_) => Some(RADIO_HUB_SYSTEM_NETWORK),
        radio::NativeRadioSystem::Kubernetes(_) => None,
    };
    let preview = serde_json::json!({
        "schema": "spacesuit.remove-preview/v1", "mode": "all",
        "installationId": system.runtime_id(),
        "nativeEnvironments": environment_previews,
        "runtimeEnvironments": selected_runtime.iter().map(|selection| &selection.preview).collect::<Vec<_>>(),
        "systemRuntimes": ["hub", "controller"],
        "sharedSystemNetwork": shared_network,
        "retained": ["installation-configuration", "installation-credentials",
            "provider-registrations", "project-registrations", "images"]
    });
    let selected = states
        .iter()
        .map(|state| format!("{}/{}", state.project_id, state.environment_id))
        .chain(selected_runtime.iter().map(|selection| {
            format!(
                "{}/{}",
                selection
                    .request
                    .project_id
                    .as_ref()
                    .expect("validated removal project"),
                selection.session
            )
        }))
        .collect::<Vec<_>>()
        .join(", ");
    let installation = system
        .runtime_id()
        .map(|id| format!(" in installation {id}"))
        .unwrap_or_default();
    let network = shared_network
        .map(|name| format!("; shared system network {name}"))
        .unwrap_or_default();
    let preview_human = format!(
        "Remove all preview{installation}: project environments [{selected}]; Radio Hub runtime; Runtime Controller runtime{network}. The Controller will close admission before cleanup. Installation configuration and credentials will be retained."
    );
    if dry_run {
        return render_remove(format, &preview, &preview_human);
    }
    render_remove_before_apply(format, &preview, &preview_human)?;
    if !yes && !confirm_remove_all()? {
        return render_remove_cancelled(format);
    }
    let _environment_set = store.lock_environment_set()?;
    let current = native_removal_states(system, &store)?;
    require_unchanged_environment_set(&states, &current)?;
    states = current;
    // Close remote admission. The same Controller owner now runs one request
    // at a time, using its retained journal and the existing one-shot client.
    match system {
        radio::NativeRadioSystem::Docker(system) => system.stop_runtime_controller()?,
        radio::NativeRadioSystem::Kubernetes(system) => {
            system
                .client()
                .set_installation_removing(system.deployment(), true)
                .map_err(HostControlError::from)?;
            system
                .client()
                .start_controller_maintenance(system.deployment())
                .map_err(HostControlError::from)?;
        }
    }
    let maintenance = radio::ControllerReconciliation {
        system: administration,
        transport: radio::ReconciliationTransport::OneShot,
    };
    let current_runtime = runtime_remove_all_selections(&maintenance, &states)?;
    if selected_runtime.len() != current_runtime.len()
        || selected_runtime
            .iter()
            .zip(&current_runtime)
            .any(|(expected, current)| {
                let mut request = current.request.clone();
                request.idempotency_key = expected.request.idempotency_key.clone();
                request != expected.request || current.preview != expected.preview
            })
    {
        return Err(HostControlError::invalid(
            "environment selection changed before cleanup; Controller admission is closed, repeat remove all to review the current selection",
        ).into());
    }
    for selection in &current_runtime {
        apply_runtime_removal(&maintenance, &selection.request, None)?;
        crate::commands::foundation::unregister_desktop(
            selection
                .request
                .project_id
                .as_ref()
                .ok_or_else(HostControlError::destructive_refused)?,
            &selection.session,
            &selection.request.environment_id,
            None,
        )?;
    }
    for (state, removal_preview) in states.iter_mut().zip(&environment_previews) {
        remove_environment(&store, state, removal_preview, true, None)?;
    }
    let inventory = maintenance.controller_admin(&ControllerAdminRequest::Inventory)?;
    if !native_removal_states(system, &store)?.is_empty()
        || !matches!(inventory, ControllerAdminResponse::Inventory {
            environments, unfinished_environment: None, .. } if environments.is_empty())
    {
        return Err(HostControlError::invalid(
            "environment cleanup is incomplete; shared services were retained",
        )
        .into());
    }
    match system {
        radio::NativeRadioSystem::Docker(system) => system.remove_all_runtimes()?,
        radio::NativeRadioSystem::Kubernetes(system) => {
            system
                .client()
                .stop_hub(system.deployment())
                .map_err(HostControlError::from)?;
            system
                .client()
                .stop_controller(system.deployment())
                .map_err(HostControlError::from)?;
            system
                .client()
                .set_installation_removing(system.deployment(), false)
                .map_err(HostControlError::from)?;
        }
    }
    let result = serde_json::json!({
        "schema": "spacesuit.remove/v1", "mode": "all",
        "removedEnvironments": states.len() + current_runtime.len(), "preview": preview,
        "sharedSystemNetworkRemoved": shared_network,
        "systemRuntimesRemoved": ["hub", "controller"], "systemStateRetained": true
    });
    render_remove(
        format,
        &result,
        "All project environments, the Radio Hub runtime, and the Runtime Controller runtime were removed; installation configuration and credentials were retained.",
    )
}

fn run_system_remove(
    target: &'static str,
    dry_run: bool,
    yes: bool,
    format: project::OperationFormat,
) -> Result<(), CommandError> {
    let system = radio::NativeRadioSystem::selected(None)?;
    let scope = system
        .runtime_id()
        .map(|id| format!(" in installation {id}"))
        .unwrap_or_default();
    let preview = serde_json::json!({
        "schema": "spacesuit.remove-preview/v1",
        "mode": target,
        "runtime": target,
        "installationId": system.runtime_id(),
        "installationState": "retained"
    });
    if dry_run {
        return render_remove(
            format,
            &preview,
            &format!(
                "Would remove the {target} runtime{scope}; installation state would be retained."
            ),
        );
    }
    render_remove_before_apply(
        format,
        &preview,
        &format!("Remove the {target} runtime{scope}; installation state will be retained."),
    )?;
    if !yes && !confirm_remove(&format!("Remove the {target} runtime?"))? {
        return render_remove_cancelled(format);
    }
    crate::commands::radio::with_installation_mutation_lock(|| match target {
        "hub" => system.remove_hub(),
        "controller" => system.remove_controller(),
        _ => Err(HostControlError::destructive_refused().into()),
    })?;
    let result = serde_json::json!({
        "schema": "spacesuit.remove/v1",
        "mode": target,
        "preview": preview,
        "runtimeRemoved": target,
        "installationState": "retained"
    });
    render_remove(
        format,
        &result,
        &format!("The {target} runtime was removed; installation state was retained."),
    )
}

/// The native worker supplies a Controller-authenticated frozen claim. This
/// uses the ordinary removal lock, preview, cleanup, and finalization path.
pub(crate) fn remove_claimed_environment(
    claim: &DeleteClaim,
    target: &Digest,
) -> Result<(), CommandError> {
    claim.validate()?;
    let project = claim
        .request
        .project_id
        .as_ref()
        .ok_or_else(HostControlError::destructive_refused)?;
    let store = OperationsStore::for_current_user()?;
    let _environment_set = store.lock_environment_set()?;
    let Some(mut state) = store.read_environment(project, &claim.request.environment_id)? else {
        return radio::require_deleted_environment_unregistered(claim);
    };
    if runtime::absent_docker_cleanup_is_staged(&state) || state.image.is_none() {
        radio::require_deleted_environment_unregistered(claim)?;
        reconcile_absent_environment(&store, &mut state)?;
        store.remove_inert_environment(&state)?;
        return Ok(());
    }
    let capability = radio::claimed_delete_capability(claim)?;
    runtime::reconcile_docker_delete_claim(&store, &mut state, claim, target, capability.as_ref())?;
    let (_, components) = remove_component_selection(Vec::new());
    validate_removal_state(&state, &components)?;
    let preview = environment_remove_preview(&state, &components)?;
    remove_environment(&store, &mut state, &preview, true, Some(claim))?;
    radio::require_deleted_environment_unregistered(claim)
}

fn remove_environment(
    store: &OperationsStore,
    state: &mut EnvironmentStateRecord,
    preview: &DestructivePreview,
    full_removal: bool,
    delete_claim: Option<&DeleteClaim>,
) -> Result<(), CommandError> {
    if state.lifecycle == LifecycleState::Absent {
        require_current_remove_preview(state, preview)?;
        if full_removal {
            reconcile_absent_environment(store, state).map_err(shared_service_cleanup_pending)?;
            store.remove_inert_environment(state)?;
        }
        return Ok(());
    }
    if matches!(
        state.lifecycle,
        LifecycleState::Ready | LifecycleState::Stopped | LifecycleState::Failed
    ) {
        if full_removal {
            project::stop_environment_for_removal(store, state, delete_claim)?;
        } else {
            project::stop_environment(store, state)?;
        }
    }
    if state.lifecycle != LifecycleState::Stopped {
        return Err(HostControlError::invalid(
            "removal requires a ready, stopped, failed, or already absent environment",
        )
        .into());
    }
    require_current_remove_preview(state, preview)?;
    if preview.selected_candidates().next().is_none() {
        return Ok(());
    }
    runtime::apply_docker_cleanup(store, state, preview, &preview.destructive_authorization_id)?;
    if full_removal && state.lifecycle == LifecycleState::Absent {
        reconcile_absent_environment(store, state).map_err(shared_service_cleanup_pending)?;
        store.remove_inert_environment(state)?;
    }
    Ok(())
}

fn remove_component_selection(
    components: Vec<RemoveComponent>,
) -> (bool, BTreeSet<RemoveComponent>) {
    let full_removal = components.is_empty();
    let components = if full_removal {
        ALL_REMOVE_COMPONENTS.into_iter().collect()
    } else {
        components.into_iter().collect()
    };
    (full_removal, components)
}

fn reconcile_absent_environment(
    store: &OperationsStore,
    state: &mut EnvironmentStateRecord,
) -> Result<(), CommandError> {
    if state.lifecycle != LifecycleState::Absent || !state.resources.is_empty() {
        return Err(HostControlError::invalid(
            "external cleanup reconciliation requires an absent environment",
        )
        .into());
    }
    if state.image.is_none() {
        return Ok(());
    }
    if !runtime::absent_docker_cleanup_is_staged(state) {
        let record = runtime::load_docker_operation_record(store, state)?;
        let credential_ref =
            radio_cleanup_credential(record.radio_credential_ref(), record.retains_radio_state())?;
        {
            radio::unregister_removed_environment(
                &state.project_id,
                &state.environment_id,
                record.environment_generation(),
                credential_ref,
                record.superseded_radio_credential_ref(),
                record.resources(),
            )?;
        }
        crate::commands::foundation::unregister_desktop(
            &state.project_id,
            record.environment_instance_id(),
            &state.environment_id,
            record.desktop_declaration(),
        )?;
        crate::commands::foundation::unregister_removed_network_controller(
            record.resources(),
            record.environment_generation(),
        )?;
        runtime::stage_absent_docker_cleanup_finalization(store, state)?;
    }
    runtime::finalize_absent_docker_cleanup(store, state)
}

fn radio_cleanup_credential(
    credential_ref: Option<&Id>,
    retains_radio_state: bool,
) -> Result<Option<&Id>, CommandError> {
    match (credential_ref, retains_radio_state) {
        (Some(credential_ref), true) => Ok(Some(credential_ref)),
        (None, false) => Ok(None),
        (Some(_), false) | (None, true) => {
            Err(HostControlError::provider_contract_mismatch().into())
        }
    }
}

fn environment_remove_preview(
    state: &EnvironmentStateRecord,
    components: &BTreeSet<RemoveComponent>,
) -> Result<DestructivePreview, CommandError> {
    // Confirmation must precede the stop. Bind the recorded immutable resource
    // identities to their required stopped state; the Docker provider observes
    // and proves those exact identities again immediately before deletion.
    let observations = inactive_resources(state);
    let preview = DestructivePreview::new(
        DestructiveOperation::Remove,
        OperationScope::Environment {
            project_id: state.project_id.clone(),
            environment_id: state.environment_id.clone(),
        },
        state.plan_fingerprint.clone(),
        components
            .iter()
            .copied()
            .map(DurabilityScope::from)
            .collect(),
        &observations,
    )?;
    let requested = observations
        .iter()
        .filter(|resource| {
            resource_component(resource).is_some_and(|value| components.contains(&value))
        })
        .count();
    if preview.selected_candidates().count() != requested {
        return Err(HostControlError::destructive_refused().into());
    }
    Ok(preview)
}

fn require_current_remove_preview(
    state: &EnvironmentStateRecord,
    expected: &DestructivePreview,
) -> Result<(), CommandError> {
    // Stopping changes activity only. Every immutable identity must still
    // reproduce the preview that the owner confirmed.
    let observations = inactive_resources(state);
    let current = DestructivePreview::new(
        DestructiveOperation::Remove,
        OperationScope::Environment {
            project_id: state.project_id.clone(),
            environment_id: state.environment_id.clone(),
        },
        state.plan_fingerprint.clone(),
        expected.selected_scopes.clone(),
        &observations,
    )?;
    if current.preview_digest != expected.preview_digest
        || current.destructive_authorization_id != expected.destructive_authorization_id
    {
        return Err(HostControlError::destructive_refused().into());
    }
    Ok(())
}

fn inactive_resources(state: &EnvironmentStateRecord) -> Vec<ResourceObservation> {
    let mut resources = state.resources.clone();
    for resource in &mut resources {
        resource.activity = ResourceActivity::Inactive;
    }
    resources
}

fn require_unchanged_remove_state(
    expected: &EnvironmentStateRecord,
    current: &EnvironmentStateRecord,
) -> Result<(), CommandError> {
    if current != expected {
        return Err(HostControlError::destructive_refused().into());
    }
    Ok(())
}

fn lock_unchanged_environment(
    store: &OperationsStore,
    expected: &EnvironmentStateRecord,
) -> Result<(EnvironmentSetGuard, EnvironmentStateRecord), CommandError> {
    let environment_set = store.lock_environment_set()?;
    let current = store
        .read_environment(&expected.project_id, &expected.environment_id)?
        .ok_or_else(HostControlError::destructive_refused)?;
    require_unchanged_remove_state(expected, &current)?;
    Ok((environment_set, current))
}

fn require_unchanged_environment_set(
    expected: &[EnvironmentStateRecord],
    current: &[EnvironmentStateRecord],
) -> Result<(), CommandError> {
    if current != expected {
        return Err(HostControlError::destructive_refused().into());
    }
    Ok(())
}

fn require_stopped_destructive_state(state: &EnvironmentStateRecord) -> Result<(), CommandError> {
    if state.lifecycle != LifecycleState::Stopped {
        return Err(HostControlError::invalid(
            "destructive apply requires the selected environment to be stopped",
        )
        .into());
    }
    Ok(())
}

fn validate_removal_state(
    state: &EnvironmentStateRecord,
    components: &BTreeSet<RemoveComponent>,
) -> Result<(), CommandError> {
    if state.lifecycle == LifecycleState::Absent {
        return Ok(());
    }
    if !matches!(
        state.lifecycle,
        LifecycleState::Ready | LifecycleState::Stopped | LifecycleState::Failed
    ) {
        return Err(HostControlError::invalid(
            "removal requires a ready, stopped, failed, or already absent environment",
        )
        .into());
    }
    let has_compute = state
        .resources
        .iter()
        .any(|resource| resource.durability.scope == DurabilityScope::Compute);
    if has_compute && !components.contains(&RemoveComponent::Compute) {
        return Err(HostControlError::invalid(
            "remove compute before removing a component mounted by the environment container",
        )
        .into());
    }
    let has_engine = state
        .resources
        .iter()
        .any(|resource| resource.durability.scope == DurabilityScope::Engine);
    if has_compute && has_engine && !components.contains(&RemoveComponent::Engine) {
        return Err(HostControlError::invalid(
            "an environment with a private engine must remove compute and engine together",
        )
        .into());
    }
    Ok(())
}

fn resource_component(
    resource: &spacesuit_core::operations::ResourceObservation,
) -> Option<RemoveComponent> {
    match resource.durability.scope {
        DurabilityScope::Compute => Some(RemoveComponent::Compute),
        DurabilityScope::Workspace => Some(RemoveComponent::Workspace),
        DurabilityScope::CodexSession => Some(RemoveComponent::CodexSession),
        DurabilityScope::Engine => Some(RemoveComponent::Engine),
        _ => None,
    }
}

fn current_project_configuration() -> Result<PathBuf, CommandError> {
    let current = std::env::current_dir()
        .map_err(|_| HostControlError::invalid("current directory is unavailable"))?;
    for directory in current.ancestors() {
        let candidate = directory.join(".devcontainer/spacesuit.yaml");
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    Err(HostControlError::invalid(
        "no current Spacesuit project was found; select one with --project NAME",
    )
    .into())
}

fn render_remove(
    format: project::OperationFormat,
    value: &serde_json::Value,
    human: &str,
) -> Result<(), CommandError> {
    match format {
        project::OperationFormat::Human => println!("{human}"),
        project::OperationFormat::Json => print_json!(value),
    }
    Ok(())
}

fn render_remove_before_apply(
    format: project::OperationFormat,
    value: &serde_json::Value,
    human: &str,
) -> Result<(), CommandError> {
    match format {
        project::OperationFormat::Human => println!("{human}"),
        project::OperationFormat::Json => eprintln!(
            "{}",
            serde_json::to_string(value).expect("the validated removal preview always serializes")
        ),
    }
    Ok(())
}

fn render_remove_cancelled(format: project::OperationFormat) -> Result<(), CommandError> {
    render_remove(
        format,
        &serde_json::json!({
            "schema": "spacesuit.remove/v1",
            "cancelled": true,
            "changed": false
        }),
        "Removal cancelled; nothing was changed.",
    )
}

fn component_names(components: &BTreeSet<RemoveComponent>) -> String {
    components
        .iter()
        .map(|component| component.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

fn shared_service_cleanup_pending(error: CommandError) -> HostControlError {
    HostControlError::backend_rejected(format!(
        "local project resources were removed, but registration cleanup remains pending; run the same remove command again ({error})"
    ))
}

fn environment_remove_human_preview(
    project_id: &Id,
    session: &EnvironmentInstanceId,
    components: &BTreeSet<RemoveComponent>,
    preview: &DestructivePreview,
    retained_resources: usize,
) -> String {
    let selected = preview
        .selected_candidates()
        .map(|candidate| {
            let kind = match candidate.resource_kind.as_str() {
                "primary-container" => "Container",
                "environment-network" => "Network",
                "workspace-volume" => "Workspace volume",
                "codex-session-volume" => "Codex session volume",
                "private-engine-container" => "Private engine container",
                "private-engine-state-volume" => "Private engine state volume",
                "private-engine-socket-volume" => "Private engine socket volume",
                other => other,
            };
            format!("    - {kind}: {}", candidate.ownership.resource_id)
        })
        .collect::<Vec<_>>();
    let resources = if selected.is_empty() {
        "    - None".to_owned()
    } else {
        selected.join("\n")
    };
    format!(
        "Remove Spacesuit environment\n\n  Project: {}\n  Session: {}\n  Components: {}\n  Resources to remove:\n{}\n  Resources retained: {}\n  Shared services: retained",
        project_id,
        session,
        component_names(components),
        resources,
        retained_resources
    )
}

fn confirm_remove(question: &str) -> Result<bool, CommandError> {
    if !io::stdin().is_terminal() {
        return Err(HostControlError::invalid(
            "removal requires an interactive confirmation or --yes",
        )
        .into());
    }
    eprintln!("{question}");
    eprint!("Continue? [y/N] ");
    io::stderr()
        .flush()
        .map_err(|_| HostControlError::invalid("removal confirmation output failed"))?;
    let mut response = String::new();
    io::stdin()
        .read_line(&mut response)
        .map_err(|_| HostControlError::invalid("removal confirmation input failed"))?;
    Ok(confirmation_is_yes(&response))
}

fn confirm_remove_all() -> Result<bool, CommandError> {
    if !io::stdin().is_terminal() {
        return Err(HostControlError::invalid(
            "remove all requires typing `remove all` interactively or passing --yes",
        )
        .into());
    }
    eprintln!(
        "This removes every Spacesuit project environment and all project Codex session history, plus the Hub and Runtime Controller runtimes. Installation configuration and credentials are retained."
    );
    eprint!("Type `remove all` to continue: ");
    io::stderr()
        .flush()
        .map_err(|_| HostControlError::invalid("removal confirmation output failed"))?;
    let mut response = String::new();
    io::stdin()
        .read_line(&mut response)
        .map_err(|_| HostControlError::invalid("removal confirmation input failed"))?;
    Ok(confirmation_is_remove_all(&response))
}

fn confirmation_is_remove_all(response: &str) -> bool {
    response.trim() == "remove all"
}

fn confirmation_is_yes(response: &str) -> bool {
    matches!(response.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

#[derive(Clone, Debug, Args)]
pub struct RecreateCommand {
    #[command(flatten)]
    arguments: DestructiveArguments,
    #[command(flatten)]
    overrides: ProjectOverrideArguments,
}

impl RecreateCommand {
    pub fn run(self) -> Result<(), CommandError> {
        run_destructive(
            DestructiveOperation::Recreate,
            self.arguments,
            Some(self.overrides),
        )
    }
}

#[derive(Clone, Debug, Args)]
pub struct GarbageCollectionCommand {
    #[command(subcommand)]
    action: GarbageAction,
}

#[derive(Clone, Debug, Subcommand)]
enum GarbageAction {
    Preview(GarbageSelection),
    Apply {
        #[command(flatten)]
        selection: GarbageSelection,
        #[arg(long)]
        authorization: String,
    },
}

#[derive(Clone, Debug, Args)]
struct GarbageSelection {
    #[command(flatten)]
    target: RequiredSelection,
    #[arg(long = "scope", value_enum, value_delimiter = ',', required = true)]
    scopes: Vec<GarbageScope>,
}

impl GarbageCollectionCommand {
    pub fn run(self) -> Result<(), CommandError> {
        let (selection, authorization) = match self.action {
            GarbageAction::Preview(selection) => (selection, None),
            GarbageAction::Apply {
                selection,
                authorization,
            } => (selection, Some(authorization)),
        };
        run_destructive(
            DestructiveOperation::GarbageCollection,
            DestructiveArguments {
                target: selection.target,
                scopes: selection.scopes,
                dry_run: authorization.is_none(),
                authorization,
            },
            None,
        )
    }
}

fn doctor_inspection(selection: &OptionalSelection) -> Result<DoctorInspection, CommandError> {
    let version = VersionReport::current()?;
    let selected = selected_doctor_observation(selection)?;
    let selected_state = selected.as_ref().map(|(state, _)| state);
    let environment = selected
        .as_ref()
        .map(|(state, _)| {
            EnvironmentCompatibilityReport::from_state(&version, state, current_timestamp())
        })
        .transpose()?;
    let selected_backend = selected_state.and_then(|state| state.backend.as_ref());
    let selected_image = selected_state.and_then(|state| state.image.as_ref());
    let selected_codex = selected_state.and_then(|state| state.codex.as_ref());
    DoctorInspection::new(
        version.product,
        vec![
            DoctorCheck::new("native-host", CompatibilityVerdict::Compatible, None)?,
            DoctorCheck::new(
                "operations-state",
                if OperationsStore::for_current_user().is_ok() {
                    CompatibilityVerdict::Compatible
                } else {
                    CompatibilityVerdict::Incompatible
                },
                None,
            )?,
            DoctorCheck::new(
                "bounded-logs",
                if BoundedLogStore::for_current_user().is_ok() {
                    CompatibilityVerdict::Compatible
                } else {
                    CompatibilityVerdict::Incompatible
                },
                None,
            )?,
            DoctorCheck::new(
                "diagnostics-local-only",
                CompatibilityVerdict::Compatible,
                None,
            )?,
            DoctorCheck::new(
                "selected-backend",
                selected_backend
                    .map(|value| value.verdict)
                    .unwrap_or(CompatibilityVerdict::Unverified),
                selected_backend.map(|value| value.evidence.clone()),
            )?,
            DoctorCheck::new(
                "selected-environment",
                environment
                    .as_ref()
                    .map(|value| value.verdict)
                    .unwrap_or(CompatibilityVerdict::Unverified),
                None,
            )?,
            DoctorCheck::new(
                "selected-image",
                selected_image
                    .map(|value| value.verdict)
                    .unwrap_or(CompatibilityVerdict::Unverified),
                selected_image.map(|value| value.evidence.clone()),
            )?,
            DoctorCheck::new(
                "selected-codex-pair",
                selected_codex
                    .map(|value| value.verdict)
                    .unwrap_or(CompatibilityVerdict::Unverified),
                selected_codex.map(|value| value.evidence.clone()),
            )?,
        ],
        current_timestamp(),
    )
    .map_err(Into::into)
}

fn selected_doctor_observation(
    selection: &OptionalSelection,
) -> Result<Option<(EnvironmentStateRecord, Option<EnforcementState>)>, CommandError> {
    use spacesuit_runtime::{ControllerAdminRequest, ControllerAdminResponse};
    fn environment_ids<C: ControllerAdministration>(
        system: &C,
        project: &Id,
    ) -> Result<BTreeSet<Id>, CommandError> {
        let ControllerAdminResponse::Inventory {
            environments,
            unfinished_environment,
            ..
        } = system.controller_admin(&ControllerAdminRequest::Inventory)?
        else {
            return Err(
                HostControlError::backend_rejected("Controller inventory is unavailable").into(),
            );
        };
        let mut ids = environments
            .into_iter()
            .filter(|entry| entry.environment.project_id == *project)
            .map(|entry| entry.environment.environment_id)
            .collect::<BTreeSet<_>>();
        if let Some(entry) =
            unfinished_environment.filter(|entry| entry.launch.project_id == *project)
            && let Some(id) = entry.launch.environment_id
        {
            ids.insert(id);
        }
        Ok(ids)
    }
    if selection.environment.is_some() {
        return selected_observation(
            &selection.config,
            &selection.project,
            &selection.environment,
            &None,
        )
        .map(Some);
    }
    if selection.project.is_none() && !selection.config.is_file() {
        return Ok(None);
    }
    let (project_id, _) = selected_identity(&selection.config, &selection.project, &None, &None)?;
    let kubernetes = runtime::kubernetes::for_project(&project_id)?;
    let mut environments = if let Some(runtime) = &kubernetes {
        environment_ids(
            &spacesuit_runtime::KubernetesControllerAdministration::for_runtime(runtime)?,
            &project_id,
        )?
    } else {
        let system = runtime::system_for_project(&project_id)?;
        let transport = radio::controller_reconciliation_transport(&system)?;
        environment_ids(
            &radio::ControllerReconciliation {
                system: &system,
                transport,
            },
            &project_id,
        )?
    };
    let store = OperationsStore::for_current_user()?;
    for id in if kubernetes.is_none() {
        store.environment_ids(&project_id)?
    } else {
        Vec::new()
    } {
        if let Some(state) = store.read_environment(&project_id, &id)?
            && state.image.is_some()
            && runtime::load_docker_operation_record(&store, &state)?
                .resources()
                .network_access
                == spacesuit_provider_docker::DockerNetworkAccess::Isolated
        {
            environments.insert(id);
        }
    }
    if environments.len() > 1 {
        return Err(HostControlError::invalid(
            "doctor requires --environment when more than one environment is registered",
        )
        .into());
    }
    environments
        .into_iter()
        .next()
        .map(|environment| {
            selected_observation(
                &selection.config,
                &Some(project_id.to_string()),
                &Some(environment.to_string()),
                &None,
            )
        })
        .transpose()
}

fn diagnostic_selection(selection: &OptionalSelection) -> Result<Digest, HostControlError> {
    let config = absolute_path(selection.config.clone())?;
    Digest::of_json(&serde_json::json!({
        "config": config.as_os_str().as_encoded_bytes(),
        "project": selection.project,
        "environment": selection.environment,
    }))
    .map_err(|_| HostControlError::invalid("diagnostic selection could not be canonicalized"))
}

fn diagnostic_snapshot(selection: &OptionalSelection) -> Result<DiagnosticSnapshot, CommandError> {
    let version = VersionReport::current()?;
    let mut snapshot = DiagnosticSnapshot::new();
    snapshot.add_version(&version)?;
    snapshot.add_doctor(&doctor_inspection(selection)?)?;
    if let Some((state, enforcement)) = selected_doctor_observation(selection)? {
        let report =
            EnvironmentCompatibilityReport::from_state(&version, &state, current_timestamp())?;
        snapshot.add_environment(&report)?;
        if let Some(enforcement) = enforcement {
            snapshot.add_enforcement(&state.environment_id, &enforcement)?;
        }
        for resource in &state.resources {
            snapshot.add_ownership(&resource.recorded_ownership)?;
        }
        snapshot.add_log_summary(
            &BoundedLogStore::for_current_user()?.summary(&state.environment_id)?,
        )?;
    }
    Ok(snapshot)
}

fn selected_identity(
    config: &PathBuf,
    project: &Option<String>,
    environment: &Option<String>,
    session: &Option<EnvironmentInstanceId>,
) -> Result<(Id, Id), HostControlError> {
    if environment.is_some() && session.is_some() {
        return Err(HostControlError::invalid(
            "--session conflicts with exact --environment selection",
        ));
    }
    let project_id = match project {
        Some(value) => Id::new(value)?,
        None => Id::new(
            ConfigurationDocument::from_path(config)
                .map_err(|_| {
                    HostControlError::invalid(
                        "operation could not read a valid selected project configuration",
                    )
                })?
                .project_id(),
        )?,
    };
    let environment_id = match environment {
        Some(value) => Id::new(value)?,
        None => {
            let selected_session = session.clone().unwrap_or_default();
            Id::new(
                derive_environment_id(project_id.as_str(), &selected_session).map_err(|_| {
                    HostControlError::invalid(
                        "selected session could not be mapped to an environment identity",
                    )
                })?,
            )?
        }
    };
    Ok((project_id, environment_id))
}

/// Read committed owner facts, then observe only the selected compute and process.
fn selected_status(
    config: &PathBuf,
    project: &Option<String>,
    environment: &Option<String>,
    session: &Option<EnvironmentInstanceId>,
) -> Result<(EnvironmentStatusReport, ProviderKind), CommandError> {
    use spacesuit_runtime::ControllerAdminRequest;
    let (project_id, environment_id) = selected_identity(config, project, environment, session)?;
    if let Some(runtime) = runtime::kubernetes::for_project(&project_id)? {
        let system = spacesuit_runtime::KubernetesControllerAdministration::for_runtime(&runtime)?;
        let response = system.controller_admin(&ControllerAdminRequest::EnvironmentStatus {
            project_id: project_id.clone(),
            environment_id: environment_id.clone(),
        })?;
        let report = controller_status(response, &project_id, &environment_id, |target| {
            runtime::kubernetes::provider(&system)
                .ok()?
                .observe_environment_status(target)
                .ok()
        })?;
        return Ok((report, ProviderKind::Kubernetes));
    }
    let system = radio::radio_system()?;
    let response = system.controller_admin(&ControllerAdminRequest::EnvironmentStatus {
        project_id: project_id.clone(),
        environment_id: environment_id.clone(),
    })?;
    let report = controller_status(response, &project_id, &environment_id, |target| {
        DockerFoundationProvider::new(system.target().clone())
            .observe_environment_status(target)
            .ok()
    })?;
    Ok((report, ProviderKind::Docker))
}

fn controller_status<R: RuntimeResources>(
    response: spacesuit_runtime::ControllerAdminResponse<R>,
    project_id: &Id,
    environment_id: &Id,
    observe: impl FnOnce(
        &spacesuit_core::backend::AppServerRequest<R>,
    ) -> Option<EnvironmentStatusObservation>,
) -> Result<EnvironmentStatusReport, CommandError> {
    let spacesuit_runtime::ControllerAdminResponse::EnvironmentStatus { mut report, target } =
        response
    else {
        return Err(HostControlError::backend_rejected(
            "Controller environment status is unavailable",
        )
        .into());
    };
    report.validate()?;
    if &report.project_id != project_id
        || &report.environment_id != environment_id
        || target.as_ref().is_some_and(|target| {
            target.resources.project_id() != project_id
                || target.resources.environment_id() != environment_id
                || target.process_generation == 0
        })
    {
        return Err(HostControlError::provider_contract_mismatch().into());
    }
    report.current = target.as_deref().and_then(observe);
    report.validate()?;
    Ok(*report)
}

/// Select full read-only inspection for explicit deep status and diagnostics.
fn selected_observation(
    config: &PathBuf,
    project: &Option<String>,
    environment: &Option<String>,
    session: &Option<EnvironmentInstanceId>,
) -> Result<(EnvironmentStateRecord, Option<EnforcementState>), CommandError> {
    use spacesuit_runtime::ControllerAdminRequest;
    let (project_id, environment_id) = selected_identity(config, project, environment, session)?;
    if let Some(runtime) = runtime::kubernetes::for_project(&project_id)? {
        let system = spacesuit_runtime::KubernetesControllerAdministration::for_runtime(&runtime)?;
        let response = system.controller_admin(&ControllerAdminRequest::InspectEnvironment {
            project_id: project_id.clone(),
            environment_id: environment_id.clone(),
        })?;
        let (mut state, enforcement) = controller_observation(
            response,
            ProviderKind::Kubernetes,
            &project_id,
            &environment_id,
        )?;
        crate::commands::foundation::observe_native_compatibility(&system, &mut state)?;
        return Ok((state, enforcement));
    }
    let store = OperationsStore::for_current_user()?;
    if let Some(state) = store.read_environment(&project_id, &environment_id)?
        && state.image.is_some()
        && runtime::load_docker_operation_record(&store, &state)?
            .resources()
            .network_access
            == spacesuit_provider_docker::DockerNetworkAccess::Isolated
    {
        let enforcement = crate::commands::foundation::enforcement_observation(&state)?;
        return Ok((state, enforcement));
    }
    let system = radio::radio_system()?;
    let transport = radio::controller_reconciliation_transport(&system)?;
    let response = radio::controller_admin_via(
        &system,
        transport,
        &ControllerAdminRequest::InspectEnvironment {
            project_id: project_id.clone(),
            environment_id: environment_id.clone(),
        },
    )?;
    let (mut state, enforcement) =
        controller_observation(response, ProviderKind::Docker, &project_id, &environment_id)?;
    crate::commands::foundation::observe_native_compatibility(
        &radio::ControllerReconciliation {
            system: &system,
            transport,
        },
        &mut state,
    )?;
    Ok((state, enforcement))
}

fn controller_observation<R: RuntimeResources>(
    response: spacesuit_runtime::ControllerAdminResponse<R>,
    provider: ProviderKind,
    project_id: &Id,
    environment_id: &Id,
) -> Result<(EnvironmentStateRecord, Option<EnforcementState>), CommandError> {
    let spacesuit_runtime::ControllerAdminResponse::EnvironmentInspection {
        state,
        admission,
        governed_origins,
    } = response
    else {
        return Err(HostControlError::backend_rejected(
            "Controller environment inspection is unavailable",
        )
        .into());
    };
    state.validate()?;
    if &state.project_id != project_id || &state.environment_id != environment_id {
        return Err(HostControlError::provider_contract_mismatch().into());
    }
    let enforcement = if let Some(admission) = admission {
        admission.validate()?;
        if state.plan_fingerprint.as_ref() != Some(&admission.context.plan_fingerprint) {
            return Err(HostControlError::provider_contract_mismatch().into());
        }
        EnforcementState::from_admission(&admission, provider, environment_id, &governed_origins)?
    } else if provider == ProviderKind::Docker {
        crate::commands::foundation::enforcement_observation(&state)?
    } else {
        None
    };
    Ok((*state, enforcement))
}

pub(super) fn selected_state(
    config: &PathBuf,
    project: &Option<String>,
    environment: &Option<String>,
    session: &Option<EnvironmentInstanceId>,
) -> Result<(OperationsStore, EnvironmentStateRecord), HostControlError> {
    let (project_id, environment_id) = selected_identity(config, project, environment, session)?;
    let store = OperationsStore::for_current_user()?;
    let state = store
        .read_environment(&project_id, &environment_id)?
        .map_or_else(
            || {
                EnvironmentStateRecord::new(
                    project_id,
                    environment_id,
                    LifecycleState::Absent,
                    None,
                    ResolvedSchemaVersions::current(),
                    None,
                    None,
                    None,
                    None,
                    Vec::new(),
                    current_timestamp(),
                )
            },
            Ok,
        )?;
    Ok((store, state))
}

fn absolute_path(path: PathBuf) -> Result<PathBuf, HostControlError> {
    if path.is_absolute() {
        Ok(path)
    } else {
        std::env::current_dir()
            .map(|directory| directory.join(path))
            .map_err(|_| HostControlError::invalid("current directory is unavailable"))
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    use clap::Parser;
    use spacesuit_core::{
        configuration::Digest,
        environment::EnvironmentInstanceId,
        host_control::{Id, OwnershipProof},
        operations::{
            DestructiveOperation, DestructivePreview, DurabilityDecision, DurabilityDisposition,
            DurabilityScope, EnvironmentStateRecord, LifecycleState, OperationScope,
            OperationsStore, ProductBuild, ResolvedSchemaVersions, ResourceActivity,
            ResourceObservation, SchemaSupport, TargetArchitecture, TargetOs, VersionReport,
        },
    };

    use super::super::super::Cli;
    use super::{
        ALL_REMOVE_COMPONENTS, RemovalChoice, RemoveComponent, choose_removal_sessions,
        confirmation_is_remove_all, confirmation_is_yes, environment_remove_human_preview,
        environment_remove_preview, inactive_resources, lock_unchanged_environment,
        missing_removal_session, radio_cleanup_credential, remove_component_selection,
        remove_environment, require_stopped_destructive_state, require_unchanged_environment_set,
        require_unchanged_remove_state, runtime_removal_choices,
    };
    use crate::commands::CommandError;

    fn status_version() -> VersionReport {
        let build = ProductBuild::new(
            "0.1.0",
            "test-status",
            "0".repeat(40),
            TargetOs::Macos,
            TargetArchitecture::Arm64,
        )
        .unwrap();
        VersionReport::new(build, SchemaSupport::current()).unwrap()
    }

    #[test]
    fn controller_inspection_preserves_degraded_admission_without_current_proof() {
        use spacesuit_core::{
            configuration::ProviderKind,
            host_control::{
                AdmissionGateState, AdmissionObservation, AdmissionSnapshot,
                CurrentAdmissionContext, InstallerDisposition, NetworkNamespaceAdmissionBinding,
                ObservationLoss, WorkloadNetworkAuthority,
            },
            network_control::{GovernedOrigin, NetworkId, NetworkProvider, OriginClass},
            operations::{CompatibilityVerdict, EnvironmentCompatibilityReport},
        };
        use spacesuit_runtime::ControllerAdminResponse;

        let project = Id::new("project-status").unwrap();
        let environment = Id::new("env-project-status").unwrap();
        let context = CurrentAdmissionContext {
            plan_fingerprint: Digest::of_text("plan"),
            primary_container_identity_digest: Digest::of_text("primary"),
            network_receipt_id: Id::new("network-receipt").unwrap(),
            installer_receipt_id: Id::new("installer-receipt").unwrap(),
            verification_id: Id::new("verification").unwrap(),
            network_namespace_identity_digest: Digest::of_text("namespace"),
            admission_nonce_digest: Digest::of_text("nonce"),
            supervisor_identity_digest: Digest::of_text("supervisor"),
            topology_digest: Digest::of_text("topology"),
            kernel_program_digest: Digest::of_text("kernel"),
            gateway_identity_digest: Digest::of_text("gateway"),
            resolver_identity_digest: Digest::of_text("resolver"),
        };
        let binding = NetworkNamespaceAdmissionBinding {
            binding_id: Id::new("binding-status").unwrap(),
            network_namespace_identity_digest: context.network_namespace_identity_digest.clone(),
            admission_nonce_digest: context.admission_nonce_digest.clone(),
            supervisor_identity_digest: context.supervisor_identity_digest.clone(),
            topology_digest: context.topology_digest.clone(),
            kernel_program_digest: context.kernel_program_digest.clone(),
            gateway_identity_digest: context.gateway_identity_digest.clone(),
            resolver_identity_digest: context.resolver_identity_digest.clone(),
            installer_receipt_id: context.installer_receipt_id.clone(),
            installer_disposition: InstallerDisposition::NamespaceProgramInstalled,
            workload_authority: WorkloadNetworkAuthority {
                net_admin: false,
                net_raw: false,
                bpf: false,
                sys_admin: false,
                host_namespace: false,
                unmediated_devices: false,
                raw_host_engine_endpoint: false,
            },
            gate_state: AdmissionGateState::Open,
            bound_at: "2026-10-13T06:00:00Z".to_owned(),
        };
        let state = EnvironmentStateRecord::new(
            project.clone(),
            environment.clone(),
            LifecycleState::Unknown,
            Some(context.plan_fingerprint.clone()),
            ResolvedSchemaVersions::current(),
            None,
            None,
            None,
            None,
            Vec::new(),
            "2026-10-13T06:02:00Z",
        )
        .unwrap();
        let response = ControllerAdminResponse::<
            spacesuit_provider_kubernetes::KubernetesResourceSet,
        >::EnvironmentInspection {
            state: Box::new(state),
            admission: Some(Box::new(AdmissionSnapshot {
                context,
                binding: binding.clone(),
                observation: AdmissionObservation::Degraded(ObservationLoss::ApiUnavailable),
                verified_at: "2026-10-13T06:01:00Z".to_owned(),
                observed_at: "2026-10-13T06:02:00Z".to_owned(),
                quiescence: None,
            })),
            governed_origins: vec![GovernedOrigin {
                origin_id: NetworkId::new("primary").unwrap(),
                class: OriginClass::PrimaryRuntime,
                provider: NetworkProvider::KubernetesHosting,
                ownership_id: NetworkId::new("owner").unwrap(),
                control_handle: NetworkId::new("primary-control").unwrap(),
            }],
        };
        let wire = serde_json::to_vec(&response).unwrap();
        let response = serde_json::from_slice(&wire).unwrap();
        let (state, enforcement) = super::controller_observation::<
            spacesuit_provider_kubernetes::KubernetesResourceSet,
        >(
            response, ProviderKind::Kubernetes, &project, &environment
        )
        .unwrap();
        let version = status_version();
        let report = EnvironmentCompatibilityReport::from_state(
            &version,
            &state,
            "2026-10-13T06:02:00Z".to_owned(),
        )
        .unwrap();
        assert_eq!(report.verdict, CompatibilityVerdict::Unverified);
        assert!(report.backend.is_none());
        assert!(report.image.is_none());
        let enforcement = serde_json::to_value(enforcement.unwrap()).unwrap();
        assert_eq!(enforcement["state"], "degraded");
        assert_eq!(enforcement["provider"], "kubernetes");
        assert_eq!(enforcement["cause"], "api-unavailable");
        assert_eq!(enforcement["environmentId"], environment.as_str());
        assert_eq!(
            enforcement["lastVerifiedAdmission"],
            serde_json::to_value(binding).unwrap()
        );
        assert_eq!(enforcement["gates"]["starts"], "closed");
        assert_eq!(enforcement["gates"]["attachments"], "same-admitted-boot");
        assert_eq!(enforcement["gates"]["credentials"], "closed");
        assert_eq!(enforcement["origins"][0]["state"], "unverified");
        assert!(enforcement.get("currentDenialProof").is_none());
        assert!(enforcement.get("recoveryVerification").is_none());

        for lifecycle in [LifecycleState::Unknown, LifecycleState::Stopped] {
            let mut without_history: ControllerAdminResponse<
                spacesuit_provider_kubernetes::KubernetesResourceSet,
            > = serde_json::from_slice(&wire).unwrap();
            let ControllerAdminResponse::EnvironmentInspection {
                state, admission, ..
            } = &mut without_history
            else {
                panic!("expected environment inspection");
            };
            *admission = None;
            state.lifecycle = lifecycle;
            let (state, enforcement) = super::controller_observation(
                without_history,
                ProviderKind::Kubernetes,
                &project,
                &environment,
            )
            .unwrap();
            assert_eq!(state.lifecycle, lifecycle);
            assert!(enforcement.is_none());
            assert_eq!(
                EnvironmentCompatibilityReport::from_state(
                    &version,
                    &state,
                    "2026-10-13T06:02:00Z",
                )
                .unwrap()
                .verdict,
                CompatibilityVerdict::Unverified,
            );
        }

        for mismatch in ["environment", "plan"] {
            let mut response: ControllerAdminResponse<
                spacesuit_provider_kubernetes::KubernetesResourceSet,
            > = serde_json::from_slice(&wire).unwrap();
            let ControllerAdminResponse::EnvironmentInspection { state, .. } = &mut response else {
                panic!("expected environment inspection");
            };
            if mismatch == "environment" {
                state.environment_id = Id::new("different-environment").unwrap();
            } else {
                state.plan_fingerprint = Some(Digest::of_text("different-plan"));
            }
            assert!(
                super::controller_observation(
                    response,
                    ProviderKind::Kubernetes,
                    &project,
                    &environment
                )
                .is_err()
            );
        }
    }

    // TC-CON-HOST-CONTROL-001: exercise real keyboard selection across terminal pages.
    #[test]
    #[ignore = "requires a terminal; check session-01 and session-30, then press Enter"]
    fn removal_checkboxes_select_exact_sessions_across_pages() {
        let choices = (1..=30)
            .map(|number| RemovalChoice {
                session: EnvironmentInstanceId::new(format!("session-{number:02}")).unwrap(),
                environment_id: Id::new(format!("environment-{number:02}")).unwrap(),
                state: "running".to_owned(),
            })
            .collect::<Vec<_>>();
        let selected = choose_removal_sessions(&Id::new("checkbox-check").unwrap(), &choices)
            .expect("terminal selection succeeds");
        assert_eq!(
            selected,
            vec![choices[0].session.clone(), choices[29].session.clone()]
        );
    }

    #[test]
    fn removal_inventory_filters_projects_and_includes_unfinished_environments() {
        use spacesuit_core::runtime_control::RuntimeControllerEnvironmentCapability;
        use spacesuit_runtime::{ControllerAdminResponse, EnvironmentSummary};

        let environment = |project: &str, session: &str, running| EnvironmentSummary {
            provider_observation: None,
            plan_fingerprint: Digest::of_text("plan"),
            authentication_source_version: None,
            environment: RuntimeControllerEnvironmentCapability {
                runtime_id: Id::new("runtime-1").unwrap(),
                project_id: Id::new(project).unwrap(),
                environment_id: Id::new(format!("{project}-{session}")).unwrap(),
                profile_id: Id::new(format!("profile-{project}-{session}")).unwrap(),
                profile_generation: 1,
                environment_generation: 1,
                app_server_process_generation: 1,
                running,
                restart_supported: true,
                delete_supported: true,
            },
            environment_instance: EnvironmentInstanceId::new(session).unwrap(),
        };
        let response: ControllerAdminResponse = ControllerAdminResponse::Inventory {
            projects: Vec::new(),
            environments: vec![
                environment("project-1", "default", true),
                environment("project-2", "other", true),
                environment("project-1", "review", false),
            ],
            unfinished_environment: Some(serde_json::from_value(serde_json::json!({
                "launch": {
                    "contractVersion": spacesuit_core::runtime_control::RUNTIME_CONTROLLER_CONTRACT_VERSION,
                    "operation": "create-fresh-environment", "idempotencyKey": "create-pending",
                    "runtimeId": "runtime-1", "projectId": "project-1", "outcome": "pending",
                    "creationIdempotencyKey": "create-pending", "environmentId": "project-1-pending"
                },
                "environmentInstance": "pending", "removal": null
            })).unwrap()),
        };
        let choices = runtime_removal_choices(&Id::new("project-1").unwrap(), &response).unwrap();
        let displayed = choices
            .iter()
            .map(|choice| (choice.session.as_str(), choice.state.as_str()))
            .collect::<Vec<_>>();
        assert_eq!(
            displayed,
            vec![
                ("default", "running"),
                ("review", "stopped"),
                ("pending", "launch unfinished")
            ]
        );
        let other = runtime_removal_choices(&Id::new("project-2").unwrap(), &response).unwrap();
        assert_eq!(other.len(), 1);
        assert_eq!(other[0].session.as_str(), "other");
        assert!(
            runtime_removal_choices(&Id::new("empty-project").unwrap(), &response)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn unavailable_removal_inventory_is_not_reported_as_an_empty_project() {
        use spacesuit_core::{
            host_control::HostControlErrorCode, runtime_control::RuntimeControllerControlFailure,
        };
        use spacesuit_runtime::ControllerAdminResponse;
        for failure in [
            RuntimeControllerControlFailure::Invalid,
            RuntimeControllerControlFailure::Unavailable,
        ] {
            let error = runtime_removal_choices::<spacesuit_provider_docker::DockerResourceSet>(
                &Id::new("project-1").unwrap(),
                &ControllerAdminResponse::Failed { failure },
            )
            .unwrap_err();
            assert_eq!(error.code, HostControlErrorCode::BackendFailure);
        }
    }

    #[test]
    fn absent_removal_session_names_the_selection_and_how_to_choose_another() {
        for session in ["default", "review"] {
            let error = missing_removal_session(
                &Id::new("project-1").unwrap(),
                &EnvironmentInstanceId::new(session).unwrap(),
            );
            assert_eq!(
                error.code,
                spacesuit_core::host_control::HostControlErrorCode::InvalidRequest
            );
            assert!(error.message.contains(&format!(
                "Project 'project-1' has no environment for session '{session}'"
            )));
            assert!(
                error
                    .message
                    .contains("spacesuit remove --project project-1")
            );
            assert!(error.message.contains("--session NAME"));
        }
    }

    #[test]
    fn full_removal_reconciles_recorded_radio_state_without_relying_on_current_ingress() {
        let credential = Id::new("credential-1").unwrap();
        assert_eq!(
            radio_cleanup_credential(Some(&credential), true).unwrap(),
            Some(&credential)
        );
        assert!(radio_cleanup_credential(None, false).unwrap().is_none());
        assert!(radio_cleanup_credential(None, true).is_err());
        assert!(radio_cleanup_credential(Some(&credential), false).is_err());
    }

    #[test]
    fn project_remove_preview_is_structured_for_human_review() {
        let ownership = OwnershipProof {
            owner_id: Id::new("project-1").unwrap(),
            resource_id: Id::new("spacesuit-project-1-a1b2c3").unwrap(),
            provider_id: Id::new("docker").unwrap(),
            creation_nonce: Id::new("nonce-1").unwrap(),
            receipt_digest: Digest::of_text("container"),
        };
        let state = EnvironmentStateRecord::new(
            Id::new("project-1").unwrap(),
            Id::new("environment-1").unwrap(),
            LifecycleState::Ready,
            Some(Digest::of_text("plan")),
            ResolvedSchemaVersions::current(),
            None,
            None,
            None,
            None,
            vec![ResourceObservation {
                contained_scopes: Vec::new(),
                resource_kind: Id::new("primary-container").unwrap(),
                recorded_ownership: ownership.clone(),
                observed_ownership: Some(ownership),
                durability: DurabilityDecision::new(
                    DurabilityScope::Compute,
                    DurabilityDisposition::Replaceable,
                    true,
                )
                .unwrap(),
                activity: ResourceActivity::Active,
                retained_dependency: false,
                estimated_bytes: None,
            }],
            "2026-09-02T00:00:00Z",
        )
        .unwrap();
        let components = [RemoveComponent::Compute].into_iter().collect();
        let preview = environment_remove_preview(&state, &components).unwrap();

        assert_eq!(
            environment_remove_human_preview(
                &state.project_id,
                &EnvironmentInstanceId::default(),
                &components,
                &preview,
                0,
            ),
            "Remove Spacesuit environment\n\n  Project: project-1\n  Session: default\n  Components: compute\n  Resources to remove:\n    - Container: spacesuit-project-1-a1b2c3\n  Resources retained: 0\n  Shared services: retained"
        );
    }

    #[test]
    fn removal_rejects_state_drift_before_the_locked_apply() {
        let expected = EnvironmentStateRecord::new(
            Id::new("project-1").unwrap(),
            Id::new("environment-1").unwrap(),
            LifecycleState::Absent,
            None,
            ResolvedSchemaVersions::current(),
            None,
            None,
            None,
            None,
            Vec::new(),
            "2026-09-02T00:00:00Z",
        )
        .unwrap();
        let mut current = expected.clone();
        current.updated_at = "2026-09-02T00:00:01Z".to_owned();

        let error = require_unchanged_remove_state(&expected, &current).unwrap_err();
        assert!(matches!(
            error,
            CommandError::HostControl(error)
                if error.code.as_str() == "OPS_DESTRUCTIVE_REFUSED"
        ));
    }

    #[test]
    fn mutating_command_lock_excludes_remove_all_and_rejects_stale_state() {
        let root = std::env::temp_dir().join(format!(
            "spacesuit-mutating-command-lock-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let store = OperationsStore::open(&root).unwrap();
        let expected = EnvironmentStateRecord::new(
            Id::new("project-1").unwrap(),
            Id::new("environment-1").unwrap(),
            LifecycleState::Ready,
            None,
            ResolvedSchemaVersions::current(),
            None,
            None,
            None,
            None,
            Vec::new(),
            "2026-09-02T00:00:00Z",
        )
        .unwrap();
        store.write_environment(&expected).unwrap();

        let (environment_set, _) = lock_unchanged_environment(&store, &expected).unwrap();
        assert!(store.lock_environment_set().is_err());
        drop(environment_set);

        let mut drifted = expected.clone();
        drifted.updated_at = "2026-09-02T00:00:01Z".to_owned();
        store.write_environment(&drifted).unwrap();
        assert!(lock_unchanged_environment(&store, &expected).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn remove_all_rejects_environment_set_drift_after_confirmation() {
        let first = EnvironmentStateRecord::new(
            Id::new("project-1").unwrap(),
            Id::new("environment-1").unwrap(),
            LifecycleState::Absent,
            None,
            ResolvedSchemaVersions::current(),
            None,
            None,
            None,
            None,
            Vec::new(),
            "2026-09-02T00:00:00Z",
        )
        .unwrap();
        let mut changed = first.clone();
        changed.updated_at = "2026-09-02T00:00:01Z".to_owned();

        assert!(
            require_unchanged_environment_set(
                std::slice::from_ref(&first),
                std::slice::from_ref(&first)
            )
            .is_ok()
        );
        let error = require_unchanged_environment_set(std::slice::from_ref(&first), &[changed])
            .unwrap_err();
        assert!(matches!(
            error,
            CommandError::HostControl(error)
                if error.code.as_str() == "OPS_DESTRUCTIVE_REFUSED"
        ));
        assert!(require_unchanged_environment_set(&[], &[first]).is_err());
    }

    #[test]
    fn scoped_destructive_apply_still_requires_a_stopped_environment() {
        let mut state = EnvironmentStateRecord::new(
            Id::new("project-1").unwrap(),
            Id::new("environment-1").unwrap(),
            LifecycleState::Ready,
            Some(spacesuit_core::configuration::Digest::of_text("plan")),
            ResolvedSchemaVersions::current(),
            None,
            None,
            None,
            None,
            Vec::new(),
            "2026-09-02T00:00:00Z",
        )
        .unwrap();

        assert!(require_stopped_destructive_state(&state).is_err());
        state.lifecycle = LifecycleState::Stopped;
        assert!(require_stopped_destructive_state(&state).is_ok());
    }

    #[test]
    fn ready_reset_recreate_and_gc_authorization_survives_the_required_stop() {
        let ownership = OwnershipProof {
            owner_id: Id::new("project-1").unwrap(),
            resource_id: Id::new("compute-1").unwrap(),
            provider_id: Id::new("docker").unwrap(),
            creation_nonce: Id::new("nonce-1").unwrap(),
            receipt_digest: Digest::of_text("compute-1"),
        };
        let mut state = EnvironmentStateRecord::new(
            Id::new("project-1").unwrap(),
            Id::new("environment-1").unwrap(),
            LifecycleState::Ready,
            Some(Digest::of_text("plan")),
            ResolvedSchemaVersions::current(),
            None,
            None,
            None,
            None,
            vec![ResourceObservation {
                contained_scopes: Vec::new(),
                resource_kind: Id::new("docker-container").unwrap(),
                recorded_ownership: ownership.clone(),
                observed_ownership: Some(ownership),
                durability: DurabilityDecision::new(
                    DurabilityScope::Compute,
                    DurabilityDisposition::Replaceable,
                    true,
                )
                .unwrap(),
                activity: ResourceActivity::Active,
                retained_dependency: false,
                estimated_bytes: None,
            }],
            "2026-09-02T00:00:00Z",
        )
        .unwrap();
        let scope = OperationScope::Environment {
            project_id: state.project_id.clone(),
            environment_id: state.environment_id.clone(),
        };

        for operation in [
            DestructiveOperation::Reset,
            DestructiveOperation::Recreate,
            DestructiveOperation::GarbageCollection,
        ] {
            let plan = (operation != DestructiveOperation::GarbageCollection)
                .then(|| state.plan_fingerprint.clone().unwrap());
            let authorized = DestructivePreview::new(
                operation,
                scope.clone(),
                plan.clone(),
                vec![DurabilityScope::Compute],
                &inactive_resources(&state),
            )
            .unwrap();

            state.lifecycle = LifecycleState::Stopped;
            state.resources[0].activity = ResourceActivity::Inactive;
            let applied = DestructivePreview::new(
                operation,
                scope.clone(),
                plan,
                vec![DurabilityScope::Compute],
                &state.resources,
            )
            .unwrap();

            assert_eq!(
                authorized.destructive_authorization_id,
                applied.destructive_authorization_id
            );
            state.lifecycle = LifecycleState::Ready;
            state.resources[0].activity = ResourceActivity::Active;
        }
    }

    #[test]
    fn explicit_all_components_remains_granular() {
        let (full_removal, omitted) = remove_component_selection(Vec::new());
        assert!(full_removal);
        assert_eq!(omitted.len(), ALL_REMOVE_COMPONENTS.len());

        let (full_removal, explicit) = remove_component_selection(ALL_REMOVE_COMPONENTS.to_vec());
        assert!(!full_removal);
        assert_eq!(
            explicit,
            ALL_REMOVE_COMPONENTS
                .into_iter()
                .collect::<std::collections::BTreeSet<RemoveComponent>>()
        );
    }

    #[test]
    fn granular_exhaustion_retains_the_local_environment_record() {
        let root = std::env::temp_dir().join(format!(
            "spacesuit-granular-remove-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let store = OperationsStore::open(&root).unwrap();
        let mut state = EnvironmentStateRecord::new(
            Id::new("project-1").unwrap(),
            Id::new("environment-1").unwrap(),
            LifecycleState::Absent,
            None,
            ResolvedSchemaVersions::current(),
            None,
            None,
            None,
            None,
            Vec::new(),
            "2026-09-02T00:00:00Z",
        )
        .unwrap();
        store.write_environment(&state).unwrap();
        let (_, components) = remove_component_selection(ALL_REMOVE_COMPONENTS.to_vec());
        let preview = environment_remove_preview(&state, &components).unwrap();

        remove_environment(&store, &mut state, &preview, false, None).unwrap();

        assert!(
            store
                .read_environment(&state.project_id, &state.environment_id)
                .unwrap()
                .is_some()
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn global_version_accepts_human_and_json_without_a_project() {
        assert!(Cli::try_parse_from(["spacesuit", "--version"]).is_ok());
        assert!(Cli::try_parse_from(["spacesuit", "--version", "--format", "json"]).is_ok());
        assert!(Cli::try_parse_from(["spacesuit", "--format", "json"]).is_ok());
    }

    #[test]
    fn status_has_an_explicit_absent_environment_form() {
        assert!(
            Cli::try_parse_from([
                "spacesuit",
                "status",
                "--project",
                "project-1",
                "--environment",
                "environment-1",
                "--format",
                "json",
            ])
            .is_ok()
        );
    }

    #[test]
    fn status_routes_engine_limitation_only_for_observed_kubernetes() {
        use super::{StatusFormat, render_status};
        use spacesuit_core::operations::{
            BackendCompatibility, CompatibilityVerdict, ContractRecordReference,
            EnvironmentCompatibilityReport,
        };

        let note = "Container-engine access is unavailable on Kubernetes; default-mode engine requests are ineffective.";
        let version = status_version();
        let mut state = EnvironmentStateRecord::new(
            Id::new("project-status").unwrap(),
            Id::new("environment-status").unwrap(),
            LifecycleState::Absent,
            None,
            ResolvedSchemaVersions::current(),
            None,
            None,
            None,
            None,
            Vec::new(),
            "2026-10-14T00:00:00Z",
        )
        .unwrap();
        for (provider, format, stdout_notes, stderr_notes) in [
            (None, StatusFormat::Human, 0, 0),
            (None, StatusFormat::Json, 0, 0),
            (Some("docker"), StatusFormat::Human, 0, 0),
            (Some("docker"), StatusFormat::Json, 0, 0),
            (Some("kubernetes"), StatusFormat::Human, 1, 0),
            (Some("kubernetes"), StatusFormat::Json, 0, 1),
        ] {
            state.backend = provider.map(|provider| BackendCompatibility {
                provider: provider.to_owned(),
                runtime_name: Id::new("runtime-status").unwrap(),
                runtime_version: "1.36.2".to_owned(),
                target_fingerprint: Digest::of_text("status-target"),
                evidence: ContractRecordReference::new(
                    "IFC-HOST-CONTROL-OPERATIONS-001",
                    "1.0.0",
                    "runtime-resource-inspection",
                    "environment-status",
                    Digest::of_text("status-inspection"),
                )
                .unwrap(),
                verdict: CompatibilityVerdict::Compatible,
            });
            let report = EnvironmentCompatibilityReport::from_state(
                &version,
                &state,
                "2026-10-14T00:00:01Z",
            )
            .unwrap();
            let (mut output, mut error_output) = (Vec::new(), Vec::new());
            render_status(
                &state,
                &report,
                None,
                format,
                &mut output,
                &mut error_output,
            )
            .unwrap();
            let stdout = std::str::from_utf8(&output).unwrap();
            let stderr = std::str::from_utf8(&error_output).unwrap();
            assert_eq!(
                stdout.lines().filter(|line| *line == note).count(),
                stdout_notes
            );
            assert_eq!(
                stderr.lines().filter(|line| *line == note).count(),
                stderr_notes
            );
            if format == StatusFormat::Json {
                let parsed: EnvironmentCompatibilityReport =
                    serde_json::from_slice(&output).unwrap();
                parsed.validate(&version.supported_schemas).unwrap();
                assert_eq!(parsed, report);
            } else {
                assert_eq!(
                    stdout.lines().next(),
                    Some(
                        "environment environment-status project=project-status lifecycle=Absent compatibility=Unverified"
                    )
                );
            }
        }
    }

    #[test]
    fn ordinary_status_preserves_unknown_current_facts_and_historical_verification() {
        use spacesuit_core::{
            configuration::ProviderKind,
            host_control::AdmissionObservation,
            operations::{EnvironmentStatusReport, EnvironmentStatusVerification},
        };
        use spacesuit_runtime::ControllerAdminResponse;
        type Response = ControllerAdminResponse<spacesuit_provider_docker::DockerResourceSet>;
        let project = Id::new("project-status").unwrap();
        let environment = Id::new("environment-status").unwrap();
        let mut report = EnvironmentStatusReport::absent(project.clone(), environment.clone());
        report.recorded_lifecycle = LifecycleState::Ready;
        report.last_verification = Some(EnvironmentStatusVerification {
            verified_at: "2026-10-14T00:00:01Z".to_owned(),
            observed_at: "2026-10-14T00:00:02Z".to_owned(),
            observation: AdmissionObservation::Healthy,
        });
        let observed = super::controller_status(
            Response::EnvironmentStatus {
                report: Box::new(report.clone()),
                target: None,
            },
            &project,
            &environment,
            |_| panic!("no recorded target may be probed"),
        )
        .unwrap();
        assert_eq!(observed, report);
        assert!(super::controller_status(Response::Failed {
            failure: spacesuit_core::runtime_control::RuntimeControllerControlFailure::Unavailable,
        }, &project, &environment, |_| None).is_err());
        assert!(
            super::controller_status(
                Response::EnvironmentStatus {
                    report: Box::new(report.clone()),
                    target: None,
                },
                &Id::new("different-project").unwrap(),
                &environment,
                |_| None
            )
            .is_err()
        );
        for provider in [ProviderKind::Docker, ProviderKind::Kubernetes] {
            let (mut output, mut error_output) = (Vec::new(), Vec::new());
            super::render_current_status(
                &report,
                provider,
                super::StatusFormat::Json,
                &mut output,
                &mut error_output,
            )
            .unwrap();
            assert_eq!(
                serde_json::from_slice::<EnvironmentStatusReport>(&output).unwrap(),
                report
            );
            assert_eq!(error_output.is_empty(), provider == ProviderKind::Docker);
            output.clear();
            error_output.clear();
            super::render_current_status(
                &report,
                provider,
                super::StatusFormat::Human,
                &mut output,
                &mut error_output,
            )
            .unwrap();
            let rendered = String::from_utf8(output).unwrap();
            assert!(rendered.contains("recorded-lifecycle=Ready"));
            assert!(
                rendered.contains("current compute=unknown app-server=unknown observed-at=unknown")
            );
            assert!(rendered.contains("last-verification Healthy verified-at=2026-10-14T00:00:01Z observed-at=2026-10-14T00:00:02Z"));
        }
    }

    #[test]
    fn status_and_removal_accept_named_sessions() {
        assert!(Cli::try_parse_from(["spacesuit", "status", "--session", "review-a"]).is_ok());
        assert!(Cli::try_parse_from(["spacesuit", "status", "--deep", "--format", "json"]).is_ok());
        assert!(
            Cli::try_parse_from([
                "spacesuit",
                "remove",
                "--session",
                "review-a",
                "--component",
                "compute,engine",
                "--dry-run",
            ])
            .is_ok()
        );
        assert!(
            Cli::try_parse_from([
                "spacesuit",
                "status",
                "--session",
                "review-a",
                "--environment",
                "environment-1",
            ])
            .is_err()
        );
        assert!(
            Cli::try_parse_from([
                "spacesuit",
                "remove",
                "--session",
                "review-a",
                "--environment",
                "environment-1",
            ])
            .is_err()
        );
    }

    #[test]
    fn doctor_accepts_project_and_environment_selection() {
        assert!(
            Cli::try_parse_from([
                "spacesuit",
                "doctor",
                "inspect",
                "--project",
                "project-1",
                "--environment",
                "environment-1",
                "--format",
                "json",
            ])
            .is_ok()
        );
    }

    #[test]
    fn export_requires_an_explicit_destination() {
        assert!(
            Cli::try_parse_from([
                "spacesuit",
                "export",
                "--project",
                "project-1",
                "--environment",
                "environment-1",
                "--destination",
                "workspace.tar",
            ])
            .is_ok()
        );
        assert!(
            Cli::try_parse_from([
                "spacesuit",
                "export",
                "--project",
                "project-1",
                "--environment",
                "environment-1",
            ])
            .is_err()
        );
    }

    #[test]
    fn remove_has_distinct_environment_system_and_global_forms() {
        for arguments in [
            vec!["spacesuit", "remove", "--dry-run"],
            vec![
                "spacesuit",
                "remove",
                "--project",
                "project-1",
                "--session",
                "review-a",
                "--component",
                "compute,engine",
                "--format",
                "json",
                "--dry-run",
            ],
            vec!["spacesuit", "remove", "hub", "--dry-run"],
            vec!["spacesuit", "remove", "--dry-run", "hub"],
            vec!["spacesuit", "remove", "controller", "--yes"],
            vec![
                "spacesuit",
                "remove",
                "all",
                "--format",
                "json",
                "--dry-run",
            ],
            vec![
                "spacesuit",
                "remove",
                "--format",
                "json",
                "--dry-run",
                "all",
            ],
        ] {
            assert!(Cli::try_parse_from(arguments).is_ok());
        }
        for arguments in [
            vec!["spacesuit", "remove", "all", "--session", "review-a"],
            vec!["spacesuit", "remove", "all", "--project", "project-1"],
            vec!["spacesuit", "remove", "hub", "--component", "compute"],
        ] {
            assert!(Cli::try_parse_from(arguments).is_err());
        }
        assert!(
            Cli::try_parse_from(["spacesuit", "remove", "--project", "project-1", "all",])
                .unwrap()
                .run()
                .is_err()
        );
    }

    #[test]
    fn reset_and_recreate_still_require_exact_scopes() {
        for command in ["reset", "recreate"] {
            assert!(
                Cli::try_parse_from([
                    "spacesuit",
                    command,
                    "--project",
                    "project-1",
                    "--environment",
                    "environment-1",
                    "--scope",
                    "compute,caches",
                    "--dry-run",
                ])
                .is_ok()
            );
        }
        for command in ["reset", "recreate"] {
            assert!(
                Cli::try_parse_from([
                    "spacesuit",
                    command,
                    "--project",
                    "project-1",
                    "--environment",
                    "environment-1",
                    "--dry-run",
                ])
                .is_err()
            );
        }
    }

    #[test]
    fn full_removal_confirmation_accepts_only_an_explicit_yes() {
        for accepted in ["y", "Y", "yes", " YES "] {
            assert!(confirmation_is_yes(accepted));
        }
        for refused in ["", "n", "no", "true", "yes please"] {
            assert!(!confirmation_is_yes(refused));
        }
    }

    #[test]
    fn remove_all_confirmation_requires_the_exact_phrase() {
        for accepted in ["remove all", " remove all\r\n"] {
            assert!(confirmation_is_remove_all(accepted));
        }
        for refused in ["", "yes", "remove", "REMOVE ALL", "remove all now"] {
            assert!(!confirmation_is_remove_all(refused));
        }
    }
}
mod project;

pub use project::{AuthCommand, ListCommand, ProjectCommand, StopCommand, SyncCommand};
pub(crate) use project::{
    authentication_refresh_report, capture_refresh_authentication, journaled_provider_mutation,
    refresh_active_authentication,
};
