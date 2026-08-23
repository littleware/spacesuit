//! Bounded, provider-neutral operations contracts and safe local state.

mod contract;
mod destructive;
mod diagnostics;
mod export;
mod logs;
mod recovery;
mod store;
mod update;

pub use contract::{
    BackendCompatibility, CodexCompatibility, CompatibilityVerdict, ContractRecordReference,
    DoctorCheck, DoctorInspection, DurabilityDecision, DurabilityDisposition, DurabilityScope,
    EnvironmentCompatibilityReport, EnvironmentStateRecord, ImageCompatibility, LifecycleState,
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
pub use export::{ExportExecution, ExportExecutor, ExportPreview, ExportReceipt};
pub use logs::{
    BoundedLogStore, ENVIRONMENT_LOG_BYTES, GLOBAL_LOG_BYTES, LOG_RETENTION_SECONDS,
    LOG_SEGMENT_BYTES, LogAppendDisposition, LogAppendResult, LogLevel, LogOutcome, LogRecord,
    LogSummary,
};
pub use recovery::{
    RecoveryAction, RecoveryActionKind, RecoveryApplyResult, RecoveryInspection, RecoveryReason,
};
pub use store::OperationsStore;
pub use update::{
    CurrentUpdateState, UpdateAction, UpdateCandidate, UpdateExecutor, UpdateIssue, UpdatePreview,
    UpdateReceipt, UpdateVerdict,
};
