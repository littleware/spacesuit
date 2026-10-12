mod bindings;
mod canonical;
mod document;
mod error;
mod kubernetes;
mod plan;
mod project;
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
    ConfigurationDocument, ConfiguredSecretValue, GpuFunctionConfiguration, GpuGrantConfiguration,
    GpuSelectionConfiguration, GpuVendorConfiguration, LinuxCapabilityConfiguration,
    ProjectConfigurationOverrides, RadioSlackCredentialConfiguration,
    RuntimeDebuggingConfiguration, RuntimeHostNamespace, RuntimeSeccompConfiguration,
    RuntimeSecurityConfiguration, RuntimeUserNamespaceConfiguration, StatuslineConfiguration,
    StorageConfiguration, StorageMode,
};
pub use error::{ConfigurationError, ErrorCode};
pub use kubernetes::{
    KubernetesBackendConfiguration, KubernetesNamespaceBinding, KubernetesProviderBinding,
};
pub use plan::{
    BackendCapabilityInput, CapabilityObservation, CapabilityPath, CapabilityRealization,
    CompilationInputs, ComponentKind, ComponentPlan, ObservationConsistency, ObservationSupport,
    OperationalSelector, PlanDiff, PlanScope, PolicyReport, ProviderKind, RealizedState,
    RequiredEvidence, ResolvedPlan, StaleGrantRemoval, VerificationKind, VerificationRequirement,
    VerifiedState, compile_resolved_plan, prepare_plan_acceptance,
};
pub use targets::{
    CaseMode, RedactedTargetClaim, TargetAccess, TargetClaim, TargetCollision,
    TargetCollisionClass, TargetKind, compile_target_claims,
};

#[cfg(test)]
pub(crate) use plan::{compile_test_plan, compile_test_plan_with_claims};

/// The project-facing configuration schema embedded in every Spacesuit binary.
pub const PUBLIC_SCHEMA: &str = include_str!("../../../../schemas/spacesuit.project.schema.json");

/// Internal compiler and policy-plan bundle. This is not a project file schema.
pub(crate) const PLAN_SCHEMA: &str = include_str!("../../../../schemas/spacesuit.schema.json");
