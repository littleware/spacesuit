mod bindings;
mod canonical;
mod document;
mod error;
mod plan;
mod schema;
mod semantics;
mod strict_yaml;
mod targets;

pub use bindings::{
    CommandConsentPreview, GitContextResolution, OwnerCommandBinding, OwnerCommandConsent,
    PlanAcceptancePreview,
};
pub use canonical::{Digest, canonical_json_bytes};
pub use document::{
    ConfigurationDocument, ConfiguredSecretValue, LinuxCapabilityConfiguration,
    RadioSlackCredentialConfiguration, RuntimeDebuggingConfiguration, RuntimeHostNamespace,
    RuntimeSeccompConfiguration, RuntimeSecurityConfiguration, RuntimeUserNamespaceConfiguration,
};
pub use error::{ConfigurationError, ErrorCode};
pub use plan::{
    BackendCapabilityInput, CapabilityObservation, CapabilityPath, CapabilityRealization,
    CompilationInputs, ComponentKind, ComponentPlan, HostEngineMediation, ObservationConsistency,
    ObservationSupport, OperationalSelector, PlanDiff, PlanScope, PolicyReport, ProviderKind,
    RealizedState, RequiredEvidence, ResolvedPlan, StaleGrantRemoval, VerificationKind,
    VerificationRequirement, VerifiedState, compile_resolved_plan, prepare_plan_acceptance,
};
pub use targets::{
    CaseMode, RedactedTargetClaim, TargetAccess, TargetClaim, TargetCollision,
    TargetCollisionClass, TargetKind, compile_target_claims,
};

#[cfg(test)]
pub(crate) use plan::{compile_test_plan, compile_test_plan_at, compile_test_plan_with_claims};

/// The public configuration schema embedded in every Spacesuit binary.
pub const PUBLIC_SCHEMA: &str = include_str!("../../../../schemas/spacesuit.schema.json");
