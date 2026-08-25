use std::path::PathBuf;

use clap::{Args, Subcommand, ValueEnum};
use spacesuit_core::{
    configuration::ConfigurationDocument,
    host_control::{HostControlError, Id},
    operations::{
        BoundedLogStore, CompatibilityVerdict, DestructiveOperation, DestructivePreview,
        DiagnosticDestination, DiagnosticPreview, DiagnosticSnapshot, DoctorCheck,
        DoctorInspection, DurabilityScope, EnvironmentCompatibilityReport, EnvironmentStateRecord,
        ExportPreview, LifecycleState, OperationScope, OperationsStore, RecoveryInspection,
        ResolvedSchemaVersions, VersionReport, current_timestamp,
    },
};

use crate::commands::{CommandError, runtime};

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
        default_value = "spacesuit.yaml",
        value_parser = super::super::native_path::parse
    )]
    config: PathBuf,

    /// Select a project explicitly instead of reading spacesuit.yaml.
    #[arg(long)]
    project: Option<String>,

    /// Select an environment explicitly; otherwise exactly one recorded environment is required.
    #[arg(long)]
    environment: Option<String>,

    /// Select human or closed JSON compatibility output.
    #[arg(long, value_enum, default_value_t = StatusFormat::Human)]
    format: StatusFormat,
}

impl StatusCommand {
    pub fn run(self) -> Result<(), HostControlError> {
        let (_store, state) = selected_state(&self.config, &self.project, &self.environment)?;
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
            DoctorAction::Inspect { format } => {
                let report = doctor_inspection()?;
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
        default_value = "spacesuit.yaml",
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
        default_value = "spacesuit.yaml",
        value_parser = super::super::native_path::parse
    )]
    config: PathBuf,
    #[arg(long)]
    project: Option<String>,
    #[arg(long)]
    environment: Option<String>,
}

#[derive(Clone, Debug, Args)]
pub struct ExportCommand {
    #[command(flatten)]
    selection: RequiredSelection,
    /// Opaque owner-selected destination resolved by the installed provider.
    #[arg(long)]
    destination_handle: String,
}

impl ExportCommand {
    pub fn run(self) -> Result<(), HostControlError> {
        let (_store, state) = selected_state(
            &self.selection.config,
            &self.selection.project,
            &self.selection.environment,
        )?;
        let plan = state.plan_fingerprint.clone().ok_or_else(|| {
            HostControlError::invalid("export requires the selected environment's accepted plan")
        })?;
        let _preview = ExportPreview::create(
            OperationScope::Environment {
                project_id: state.project_id,
                environment_id: state.environment_id,
            },
            plan,
            Id::new(self.destination_handle)?,
            &state.resources,
        )?;
        Err(HostControlError::provider_unavailable())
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
    Registry,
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
            GarbageScope::Registry => Self::Registry,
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
) -> Result<(), CommandError> {
    let (store, mut state) = selected_state(
        &arguments.target.config,
        &arguments.target.project,
        &arguments.target.environment,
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
    if operation == DestructiveOperation::Remove {
        let receipt = runtime::remove_docker_environment(
            &store,
            &mut state,
            &preview,
            &preview.destructive_authorization_id,
        )?;
        print_json!(receipt);
        Ok(())
    } else {
        Err(HostControlError::provider_unavailable().into())
    }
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
                run_destructive($operation, self.arguments)
            }
        }
    };
}

destructive_command!(RemoveCommand, DestructiveOperation::Remove);
destructive_command!(ResetCommand, DestructiveOperation::Reset);
destructive_command!(RecreateCommand, DestructiveOperation::Recreate);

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
    pub fn run(self) -> Result<(), HostControlError> {
        let (selection, authorization) = match self.action {
            GarbageAction::Preview(selection) => (selection, None),
            GarbageAction::Apply {
                selection,
                authorization,
            } => (selection, Some(authorization)),
        };
        let (_store, state) = selected_state(
            &selection.target.config,
            &selection.target.project,
            &selection.target.environment,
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
                return Err(HostControlError::destructive_refused());
            }
            return Err(HostControlError::provider_unavailable());
        }
        print_json!(preview);
        Ok(())
    }
}

#[derive(Clone, Debug, Args)]
pub struct UpdateCommand {
    #[command(subcommand)]
    action: UpdateCliAction,
}

#[derive(Clone, Debug, Subcommand)]
enum UpdateCliAction {
    Preview { release: Option<String> },
    Apply { release: Option<String> },
    Rollback { release: Option<String> },
}

impl UpdateCommand {
    pub fn run(self) -> Result<(), HostControlError> {
        let _release = match self.action {
            UpdateCliAction::Preview { release }
            | UpdateCliAction::Apply { release }
            | UpdateCliAction::Rollback { release } => release,
        };
        Err(HostControlError::verified_update_unavailable())
    }
}

fn doctor_inspection() -> Result<DoctorInspection, HostControlError> {
    let version = VersionReport::current()?;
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
            DoctorCheck::new("selected-backend", CompatibilityVerdict::Unverified, None)?,
            DoctorCheck::new(
                "selected-codex-pair",
                CompatibilityVerdict::Unverified,
                None,
            )?,
        ],
        current_timestamp(),
    )
}

fn diagnostic_snapshot(
    selection: &OptionalSelection,
) -> Result<DiagnosticSnapshot, HostControlError> {
    let version = VersionReport::current()?;
    let mut snapshot = DiagnosticSnapshot::new();
    snapshot.add_version(&version)?;
    snapshot.add_doctor(&doctor_inspection()?)?;
    if selection.project.is_some() || selection.environment.is_some() {
        let (_store, state) = selected_state(
            &selection.config,
            &selection.project,
            &selection.environment,
        )?;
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
) -> Result<(OperationsStore, EnvironmentStateRecord), HostControlError> {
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
        None => match store.environment_ids(&project_id)?.as_slice() {
            [only] => only.clone(),
            [] => {
                return Err(HostControlError::invalid(
                    "operation requires --environment when no environment state is recorded",
                ));
            }
            _ => {
                return Err(HostControlError::invalid(
                    "operation requires --environment when more than one environment is recorded",
                ));
            }
        },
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
    fn export_requires_an_explicit_opaque_destination_handle() {
        assert!(
            Cli::try_parse_from([
                "spacesuit",
                "export",
                "--project",
                "project-1",
                "--environment",
                "environment-1",
                "--destination-handle",
                "owner-destination-1",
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
