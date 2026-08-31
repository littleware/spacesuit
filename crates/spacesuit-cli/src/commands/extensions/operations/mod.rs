use std::path::PathBuf;

use clap::{Args, Subcommand, ValueEnum};
use spacesuit_core::{
    configuration::ConfigurationDocument,
    environment::{EnvironmentInstanceId, derive_environment_id},
    host_control::{HostControlError, Id},
    operations::{
        BoundedLogStore, CompatibilityVerdict, DestructiveOperation, DestructivePreview,
        DiagnosticDestination, DiagnosticPreview, DiagnosticSnapshot, DoctorCheck,
        DoctorInspection, DurabilityScope, EnvironmentCompatibilityReport, EnvironmentStateRecord,
        ExportPreview, LifecycleState, OperationScope, OperationsStore, RecoveryInspection,
        ResolvedSchemaVersions, VersionReport, current_timestamp,
    },
};
use spacesuit_provider_docker::{
    DockerFoundationProvider, DockerFoundationRequest, DockerWorkspaceExporter,
};

use crate::commands::{CommandError, foundation::ProjectOverrideArguments, runtime};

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

    /// Select human or closed JSON compatibility output.
    #[arg(long, value_enum, default_value_t = StatusFormat::Human)]
    format: StatusFormat,
}

impl StatusCommand {
    pub fn run(self) -> Result<(), HostControlError> {
        let (_store, state) = selected_state(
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
        match self.format {
            StatusFormat::Human => println!(
                "environment {} project={} lifecycle={:?} compatibility={:?}",
                report.environment_id, state.project_id, state.lifecycle, report.verdict
            ),
            StatusFormat::Json => println!(
                "{}",
                serde_json::to_string(&report)
                    .expect("the validated compatibility report always serializes")
            ),
        }
        Ok(())
    }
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
    pub fn run(self) -> Result<(), HostControlError> {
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
                let preview = DiagnosticPreview::create(&snapshot, &destination)?;
                print_json!(preview);
                Ok(())
            }
            DoctorAction::BundleCreate {
                destination,
                consent,
                selection,
            } => {
                let destination = DiagnosticDestination::new(absolute_path(destination)?)?;
                let snapshot = diagnostic_snapshot(&selection)?;
                let preview = DiagnosticPreview::create(&snapshot, &destination)?;
                let result = preview.write_bundle(&snapshot, &destination, &Id::new(consent)?)?;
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

#[derive(Clone, Debug, Args)]
struct RequiredSelection {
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
    /// Select the stable project-local session name instead of a derived environment ID.
    #[arg(long = "session", value_name = "NAME", conflicts_with = "environment")]
    session: Option<EnvironmentInstanceId>,
}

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
        let (store, mut state) = selected_state(
            &self.selection.config,
            &self.selection.project,
            &self.selection.environment,
            &self.selection.session,
        )?;
        if !matches!(
            state.lifecycle,
            LifecycleState::Ready | LifecycleState::Stopped
        ) {
            return Err(HostControlError::invalid(
                "export requires a ready or stopped environment",
            )
            .into());
        }
        let mut record = runtime::load_docker_operation_record(&store, &state)?;
        let mut provider = DockerFoundationProvider::new(record.target().clone());
        let mut inspection_journal =
            store.open_or_create_journal(&state.project_id, &state.environment_id)?;
        let inspection = runtime::workspace_response(runtime::invoke_foundation(
            &mut provider,
            &mut inspection_journal,
            "inspect-workspace-export",
            spacesuit_core::configuration::Digest::of_text("inspect-workspace-export"),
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
            HostControlError::invalid("export requires the selected environment's accepted plan")
        })?;
        let destination = absolute_path(self.destination)?;
        let destination_handle = Id::new(format!(
            "destination-{}",
            &spacesuit_core::configuration::Digest::of_text(&destination.to_string_lossy())
                .as_str()[7..39]
        ))?;
        let preview = ExportPreview::create(
            OperationScope::Environment {
                project_id: state.project_id.clone(),
                environment_id: state.environment_id.clone(),
            },
            plan,
            destination_handle,
            &state.resources,
        )?;
        let mut exporter = DockerWorkspaceExporter::new(
            record.target().clone(),
            record.resources().clone(),
            destination,
        )?;
        let mut journal = store.open_or_create_journal(&state.project_id, &state.environment_id)?;
        let receipt = preview
            .execution(&state.resources, &mut journal)
            .apply(&mut exporter)?;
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
    let (store, mut state) = selected_state(
        &arguments.target.config,
        &arguments.target.project,
        &arguments.target.environment,
        &arguments.target.session,
    )?;
    let preview = DestructivePreview::new(
        operation,
        OperationScope::Environment {
            project_id: state.project_id.clone(),
            environment_id: state.environment_id.clone(),
        },
        Some(state.plan_fingerprint.clone().ok_or_else(|| {
            HostControlError::invalid(
                "destructive environment operation requires the accepted plan",
            )
        })?),
        arguments.scopes.into_iter().map(Into::into).collect(),
        &state.resources,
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
        let config = absolute_path(arguments.target.config)?;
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
        let project_root = devcontainer.parent().ok_or_else(|| {
            HostControlError::invalid("recreate configuration has no project root")
        })?;
        let overrides = overrides.resolve(project_root);
        let configuration = ConfigurationDocument::from_path_with_overrides(&config, &overrides)?;
        let record = runtime::load_docker_operation_record(&store, &state)?;
        if configuration.project_id() != state.project_id.as_str()
            || configuration.configuration_digest() != record.configuration_digest()
        {
            return Err(HostControlError::invalid(
                "recreate configuration and overrides do not match the selected environment",
            )
            .into());
        }
        Some((
            project_root.to_path_buf(),
            configuration,
            record.environment_instance_id().clone(),
        ))
    } else {
        None
    };
    let receipt = runtime::apply_docker_cleanup(
        &store,
        &mut state,
        &preview,
        &preview.destructive_authorization_id,
    )?;
    if let Some((project_root, configuration, environment_instance)) = recreate {
        let mut active = runtime::activate_persistent_for_project_instance_with_configuration(
            &project_root,
            configuration,
            &environment_instance,
            false,
            None,
        )?;
        let codex = active.activate_codex_runtime()?;
        let app_server = active.start_app_server(codex.runtime_digest.clone())?;
        print_json!(serde_json::json!({
            "schema": "spacesuit.recreate/v1",
            "cleanup": receipt,
            "environmentId": active.resources.environment_id,
            "appServerInstanceId": app_server.app_server_instance_id,
            "codexRelease": codex.release,
        }));
    } else {
        print_json!(receipt);
    }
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

destructive_command!(RemoveCommand, DestructiveOperation::Remove);
destructive_command!(ResetCommand, DestructiveOperation::Reset);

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
        let (store, mut state) = selected_state(
            &selection.target.config,
            &selection.target.project,
            &selection.target.environment,
            &selection.target.session,
        )?;
        let preview = DestructivePreview::new(
            DestructiveOperation::GarbageCollection,
            OperationScope::Environment {
                project_id: state.project_id.clone(),
                environment_id: state.environment_id.clone(),
            },
            None,
            selection.scopes.into_iter().map(Into::into).collect(),
            &state.resources,
        )?;
        if let Some(authorization) = authorization {
            if preview.destructive_authorization_id != Id::new(authorization)? {
                return Err(HostControlError::destructive_refused().into());
            }
            let receipt = runtime::apply_docker_cleanup(
                &store,
                &mut state,
                &preview,
                &preview.destructive_authorization_id,
            )?;
            print_json!(receipt);
            return Ok(());
        }
        print_json!(preview);
        Ok(())
    }
}

fn doctor_inspection(selection: &OptionalSelection) -> Result<DoctorInspection, HostControlError> {
    let version = VersionReport::current()?;
    let selected = selected_doctor_state(selection)?;
    let environment = selected
        .as_ref()
        .map(|state| {
            EnvironmentCompatibilityReport::from_state(&version, state, current_timestamp())
        })
        .transpose()?;
    let selected_backend = selected.as_ref().and_then(|state| state.backend.as_ref());
    let selected_image = selected.as_ref().and_then(|state| state.image.as_ref());
    let selected_codex = selected.as_ref().and_then(|state| state.codex.as_ref());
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
}

fn selected_doctor_state(
    selection: &OptionalSelection,
) -> Result<Option<EnvironmentStateRecord>, HostControlError> {
    if selection.environment.is_some() {
        return selected_state(
            &selection.config,
            &selection.project,
            &selection.environment,
            &None,
        )
        .map(|(_, state)| Some(state));
    }
    if selection.config.is_file() {
        let (_, matches) = states_matching_configuration(&selection.config, &selection.project)?;
        return match matches.as_slice() {
            [only] => Ok(Some(only.clone())),
            [] => Ok(None),
            _ => Err(HostControlError::invalid(
                "more than one environment matches the selected configuration; select --environment",
            )),
        };
    }
    let Some(project) = &selection.project else {
        return Ok(None);
    };
    let project_id = Id::new(project)?;
    let store = OperationsStore::for_current_user()?;
    match store.environment_ids(&project_id)?.as_slice() {
        [only] => store.read_environment(&project_id, only),
        [] => Ok(None),
        _ => Err(HostControlError::invalid(
            "doctor requires --environment when more than one environment is recorded",
        )),
    }
}

pub(super) fn states_matching_configuration(
    config: &PathBuf,
    project: &Option<String>,
) -> Result<(OperationsStore, Vec<EnvironmentStateRecord>), HostControlError> {
    let configuration = ConfigurationDocument::from_path(config).map_err(|_| {
        HostControlError::invalid("operation could not read a valid selected project configuration")
    })?;
    let project_id = Id::new(configuration.project_id())?;
    if let Some(selected) = project
        && Id::new(selected)? != project_id
    {
        return Err(HostControlError::invalid(
            "selected project does not match its configuration",
        ));
    }
    let store = OperationsStore::for_current_user()?;
    let mut matches = Vec::new();
    for environment_id in store.environment_ids(&project_id)? {
        let Some(state) = store.read_environment(&project_id, &environment_id)? else {
            continue;
        };
        if state
            .image
            .as_ref()
            .is_none_or(|image| image.evidence.record_type.as_str() != "docker-operation-record")
        {
            continue;
        }
        let record = runtime::load_docker_operation_record(&store, &state)?;
        if record.configuration_digest() == configuration.configuration_digest() {
            matches.push(state);
        }
    }
    Ok((store, matches))
}

fn diagnostic_snapshot(
    selection: &OptionalSelection,
) -> Result<DiagnosticSnapshot, HostControlError> {
    let version = VersionReport::current()?;
    let mut snapshot = DiagnosticSnapshot::new();
    snapshot.add_version(&version)?;
    snapshot.add_doctor(&doctor_inspection(selection)?)?;
    if let Some(state) = selected_doctor_state(selection)? {
        let report =
            EnvironmentCompatibilityReport::from_state(&version, &state, current_timestamp())?;
        snapshot.add_environment(&report)?;
        for resource in &state.resources {
            snapshot.add_ownership(&resource.recorded_ownership)?;
        }
        snapshot.add_log_summary(
            &BoundedLogStore::for_current_user()?.summary(&state.environment_id)?,
        )?;
    }
    Ok(snapshot)
}

pub(super) fn selected_state(
    config: &PathBuf,
    project: &Option<String>,
    environment: &Option<String>,
    session: &Option<EnvironmentInstanceId>,
) -> Result<(OperationsStore, EnvironmentStateRecord), HostControlError> {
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
    let store = OperationsStore::for_current_user()?;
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
    use clap::Parser;

    use super::super::super::Cli;

    #[test]
    fn global_version_accepts_human_and_json_without_a_project() {
        assert!(Cli::try_parse_from(["spacesuit", "--version"]).is_ok());
        assert!(Cli::try_parse_from(["spacesuit", "--version", "--format", "json"]).is_ok());
        assert!(Cli::try_parse_from(["spacesuit", "--format", "json"]).is_err());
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
    fn status_and_removal_accept_sessions_but_not_ambiguous_selectors() {
        assert!(Cli::try_parse_from(["spacesuit", "status", "--session", "review-a"]).is_ok());
        assert!(
            Cli::try_parse_from([
                "spacesuit",
                "remove",
                "--session",
                "review-a",
                "--scope",
                "compute",
                "--dry-run",
            ])
            .is_ok()
        );
        for command in ["status", "remove"] {
            let mut arguments = vec![
                "spacesuit",
                command,
                "--session",
                "review-a",
                "--environment",
                "environment-1",
            ];
            if command == "remove" {
                arguments.extend(["--scope", "compute", "--dry-run"]);
            }
            assert!(Cli::try_parse_from(arguments).is_err());
        }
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
    fn destructive_commands_require_explicit_scopes() {
        for command in ["remove", "reset", "recreate"] {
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
        assert!(
            Cli::try_parse_from([
                "spacesuit",
                "remove",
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
mod project;

pub use project::{AuthCommand, ListCommand, StopCommand, SyncCommand};
