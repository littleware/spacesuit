//! Bounded, provider-neutral operations contracts and safe local state.

mod contract;
mod destructive;
mod diagnostics;
mod export;
mod logs;
mod recovery;
mod runtime;
mod store;

pub use contract::{
    BackendCompatibility, CodexCompatibility, CompatibilityVerdict, ContractRecordReference,
    DoctorCheck, DoctorInspection, DurabilityDecision, DurabilityDisposition, DurabilityScope,
    EnvironmentCompatibilityReport, EnvironmentStateRecord, EnvironmentStatusObservation,
    EnvironmentStatusReport, EnvironmentStatusVerification, ImageCompatibility, LifecycleState,
    ProductBuild, ResolvedSchemaVersions, ResourceActivity, ResourceObservation, SchemaSupport,
    SessionCompatibility, SessionState, TargetArchitecture, TargetOs, VersionReport,
    current_timestamp,
};
pub use destructive::{
    DestructiveCandidate, DestructiveExecution, DestructiveExecutor, DestructiveOperation,
    DestructivePreview, DestructiveReason, DestructiveResult, OperationScope,
    ResourceMutationReceipt,
};
pub use diagnostics::{
    DiagnosticBundleResult, DiagnosticDestination, DiagnosticManifestEntry, DiagnosticPreview,
    DiagnosticRecordKind, DiagnosticSnapshot,
};
pub use export::{ExportExecution, ExportExecutor, ExportPreview, ExportReceipt, WorkspaceArchive};
pub use logs::{
    BoundedLogStore, ENVIRONMENT_LOG_BYTES, GLOBAL_LOG_BYTES, LOG_RETENTION_SECONDS,
    LOG_SEGMENT_BYTES, LogAppendDisposition, LogAppendResult, LogLevel, LogOutcome, LogRecord,
    LogSummary,
};
pub use recovery::{
    RecoveryAction, RecoveryActionKind, RecoveryApplyResult, RecoveryInspection, RecoveryReason,
};
pub use runtime::{NamedRuntime, ProjectRuntimeBinding};
pub use store::{EnvironmentSetGuard, MAX_CONTRACT_RECORD_BYTES, OperationsStore};
