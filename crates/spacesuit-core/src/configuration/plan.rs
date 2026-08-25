use std::collections::{BTreeMap, BTreeSet};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::bindings::{
    GitContextResolution, OwnerCommandBinding, OwnerCommandConsent, PlanAcceptancePreview,
    PreparedProjectionBindings, prepare_projection_bindings,
};
use super::{
    ConfigurationDocument, ConfigurationError, Digest, RedactedTargetClaim, TargetClaim,
    canonical_json_bytes, compile_target_claims, schema,
};
use crate::configuration::error::ErrorCode;

const CONTRACT_VERSION: &str = "1.0.0";

/// One closed canonical capability path from the frozen interface.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(transparent)]
pub struct CapabilityPath(&'static str);

impl CapabilityPath {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.0
    }

    fn parse(value: &str) -> Option<Self> {
        DESCRIPTORS
            .iter()
            .find(|descriptor| descriptor.path.0 == value)
            .map(|descriptor| descriptor.path)
    }

    pub fn from_name(value: &str) -> Result<Self, ConfigurationError> {
        Self::parse(value).ok_or_else(|| {
            ConfigurationError::schema("/capability", "value is not a canonical capability path")
        })
    }

    /// Digest of the exact canonical parameters a provider must evaluate.
    pub fn parameter_digest(
        self,
        configuration: &ConfigurationDocument,
    ) -> Result<Digest, ConfigurationError> {
        Ok(draft(&resolve_capabilities(configuration)?, self.as_str())
            .parameter_digest
            .clone())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderKind {
    Docker,
    KubernetesTargets,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CapabilityObservation {
    pub observation_id: String,
    pub capability: String,
    pub parameter_digest: Digest,
    pub support: ObservationSupport,
    pub consistency: ObservationConsistency,
    pub mechanism: String,
    pub observed_at: String,
    pub valid_until: String,
    pub evidence_digest: Digest,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ObservationSupport {
    Supported,
    Unsupported,
    Unverifiable,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ObservationConsistency {
    Consistent,
    Contradictory,
    Ambiguous,
}

/// A provider's immutable, bounded, read-only capability snapshot.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BackendCapabilityInput {
    pub provider: ProviderKind,
    pub provider_contract_version: String,
    pub observation_set_digest: Digest,
    pub observed_at: String,
    pub valid_until: String,
    pub observations: Vec<CapabilityObservation>,
}

impl BackendCapabilityInput {
    pub fn new(
        provider: ProviderKind,
        provider_contract_version: impl Into<String>,
        observed_at: impl Into<String>,
        valid_until: impl Into<String>,
        observations: Vec<CapabilityObservation>,
    ) -> Result<Self, ConfigurationError> {
        let observation_set_digest =
            Digest::of_json(&serde_json::to_value(&observations).map_err(|_| {
                ConfigurationError::schema(
                    "/backendCapabilityInput/observations",
                    "observations could not be serialized",
                )
            })?)?;
        let input = Self {
            provider,
            provider_contract_version: provider_contract_version.into(),
            observation_set_digest,
            observed_at: observed_at.into(),
            valid_until: valid_until.into(),
            observations,
        };
        input.validate_schema()?;
        Ok(input)
    }

    pub fn from_json(value: Value) -> Result<Self, ConfigurationError> {
        schema::validate_backend_input(&value)?;
        serde_json::from_value(value).map_err(|_| {
            ConfigurationError::schema(
                "/backendCapabilityInput",
                "backend capability input is not typed correctly",
            )
        })
    }

    fn validate_schema(&self) -> Result<(), ConfigurationError> {
        let value = serde_json::to_value(self).map_err(|_| {
            ConfigurationError::schema(
                "/backendCapabilityInput",
                "backend capability input could not be serialized",
            )
        })?;
        schema::validate_backend_input(&value)
    }

    /// Revalidate the immutable snapshot and its validity interval at the
    /// instant it will authorize policy evaluation or mutation.
    pub fn validate_at(&self, observed_now: &str) -> Result<(), ConfigurationError> {
        validate_observations(self, observed_now)
    }
}

/// A validated operational selector. It can select intent but contains no grant surface.
#[derive(Clone)]
pub struct OperationalSelector {
    value: Value,
}

impl OperationalSelector {
    pub fn from_json(value: Value) -> Result<Self, ConfigurationError> {
        schema::validate_operational_selector(&value)?;
        Ok(Self { value })
    }

    pub fn policy_for_project(project_id: &str) -> Result<Self, ConfigurationError> {
        Self::from_json(json!({
            "operation": "policy",
            "scope": {"kind": "project", "projectId": project_id},
            "output": "json"
        }))
    }

    fn redacted(&self) -> Value {
        let scope = &self.value["scope"];
        let redacted_scope = match scope["kind"].as_str() {
            Some("global") => json!({"kind": "global"}),
            Some("environment") => json!({
                "kind": "environment",
                "projectIdDigest": Digest::of_text(scope["projectId"].as_str().unwrap_or_default()),
                "environmentIdDigest": Digest::of_text(scope["environmentId"].as_str().unwrap_or_default()),
            }),
            _ => json!({
                "kind": "project",
                "projectIdDigest": Digest::of_text(scope["projectId"].as_str().unwrap_or_default()),
            }),
        };
        let mut result = json!({
            "operation": self.value["operation"],
            "scope": redacted_scope,
            "output": self.value["output"],
        });
        if let Some(action) = self.value.get("action") {
            result["action"] = action.clone();
        }
        if let Some(authorization) = self
            .value
            .get("destructiveAuthorizationId")
            .and_then(Value::as_str)
        {
            result["destructiveAuthorizationDigest"] =
                serde_json::to_value(Digest::of_text(authorization)).expect("digest serializes");
        }
        if let Some(workspace) = self.value.get("workspace") {
            result["workspace"] = if workspace["kind"] == "local-only" {
                json!({"kind": "local-only"})
            } else {
                json!({
                    "kind": "remote-ref",
                    "selectorDigest": Digest::of_json(workspace).expect("JSON values serialize"),
                })
            };
        }
        result
    }
}

/// Closed evidence required only when host-engine access is mediated.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostEngineMediation {
    contract_version: &'static str,
    provider_id_digest: Digest,
    policy_digest: Digest,
    raw_transports_reachable: bool,
    docker_compatible_api: bool,
    child_admission: &'static str,
    verification_evidence_digest: Digest,
}

impl HostEngineMediation {
    #[must_use]
    pub fn verified(
        provider_id: impl Into<String>,
        policy_digest: Digest,
        verification_evidence_id: impl Into<String>,
    ) -> Self {
        Self {
            contract_version: "spacesuit.host-engine-mediation/v1",
            provider_id_digest: Digest::of_text(&provider_id.into()),
            policy_digest,
            raw_transports_reachable: false,
            docker_compatible_api: false,
            child_admission: "validate-enroll-then-start",
            verification_evidence_digest: Digest::of_text(&verification_evidence_id.into()),
        }
    }
}

pub struct CompilationInputs<'a> {
    pub selector: &'a OperationalSelector,
    pub backend: &'a BackendCapabilityInput,
    pub kubernetes_targets_backend: Option<&'a BackendCapabilityInput>,
    pub target_claims: &'a [TargetClaim],
    pub reserved_target_claims: &'a [TargetClaim],
    pub observed_now: &'a str,
    pub host_engine_mediation: Option<&'a HostEngineMediation>,
    pub git_context_resolutions: &'a [GitContextResolution],
    pub owner_command_bindings: &'a [OwnerCommandBinding],
    pub owner_command_consents: &'a [OwnerCommandConsent],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum AuthorityDecision {
    Absent,
    Disabled,
    Enabled,
    Allow,
    Deny,
    Suppressed,
}

impl AuthorityDecision {
    const fn is_grant(self) -> bool {
        matches!(self, Self::Enabled | Self::Allow)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
struct AuthorityState {
    decision: AuthorityDecision,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum SourceKind {
    Configuration,
    Derived,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct RedactedProvenance {
    source_kind: SourceKind,
    source_id_digest: Digest,
    pointer_digest: Digest,
    value_digest: Digest,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct RedactedSuppressionProvenance {
    ancestor_capability_digest: Digest,
    source_provenance: Vec<RedactedProvenance>,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
enum RecordComponent {
    Configuration,
    Workspace,
    Projections,
    Codex,
    Environment,
    Network,
    KubernetesTargets,
    Backend,
    Radio,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum RedactionClass {
    None,
    CredentialIdentity,
    Mixed,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct CapabilityPathAuthorityRecord {
    order: usize,
    path: CapabilityPath,
    parent_path: Option<CapabilityPath>,
    component: RecordComponent,
    configured: AuthorityState,
    requested: AuthorityState,
    effective: AuthorityState,
    parameter_digest: Digest,
    component_plan_digest: Digest,
    redaction_class: RedactionClass,
    source_provenance: Vec<RedactedProvenance>,
    suppressing_ancestor_provenance: Option<RedactedSuppressionProvenance>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct RedactedRequestedAuthority {
    configuration_digest: Digest,
    selector: Value,
    capability_records: Vec<CapabilityPathAuthorityRecord>,
    redacted: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct ResolvedHostEngineEndpointIdentity {
    kind: String,
    target_digest: Digest,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct ResolvedHostEngineDecision {
    requested_access: String,
    effective_access: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    requested_endpoint: Option<ResolvedHostEngineEndpointIdentity>,
    #[serde(skip_serializing_if = "Option::is_none")]
    effective_endpoint: Option<ResolvedHostEngineEndpointIdentity>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mediation: Option<HostEngineMediation>,
    source_provenance: Vec<RedactedProvenance>,
    suppressing_ancestor_digest: Option<Digest>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct ResolvedPrivateEngineDecision {
    requested_access: String,
    effective_access: String,
    requested_durability: String,
    effective_durability: String,
    source_provenance: Vec<RedactedProvenance>,
    suppressing_ancestor_digest: Option<Digest>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
struct ResolvedEngineAuthority {
    host: ResolvedHostEngineDecision,
    private: ResolvedPrivateEngineDecision,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PlanScope {
    Configuration,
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
    Network,
    Transport,
    Backend,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum VerificationKind {
    Inspection,
    NegativeProbe,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VerificationRequirement {
    requirement_id: String,
    kind: VerificationKind,
    scope: PlanScope,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentPlan {
    component: &'static str,
    interface_id: &'static str,
    contract_version: &'static str,
    plan_digest: Digest,
    capability_paths: Vec<CapabilityPath>,
    target_claim_digests: Vec<Digest>,
    affected_scopes: Vec<PlanScope>,
    verification_requirements: Vec<VerificationRequirement>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct ComponentPlans {
    workspace: ComponentPlan,
    projections: ComponentPlan,
    codex: ComponentPlan,
    environment: ComponentPlan,
    network: ComponentPlan,
    kubernetes_targets: ComponentPlan,
    backend: ComponentPlan,
    radio: ComponentPlan,
}

/// One of the closed component bindings in a resolved plan.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ComponentKind {
    Workspace,
    Projections,
    Codex,
    Environment,
    Network,
    KubernetesTargets,
    Backend,
    Radio,
}

impl VerificationRequirement {
    #[must_use]
    pub fn requirement_id(&self) -> &str {
        &self.requirement_id
    }

    #[must_use]
    pub const fn kind(&self) -> VerificationKind {
        self.kind
    }

    #[must_use]
    pub const fn scope(&self) -> PlanScope {
        self.scope
    }
}

impl ComponentPlan {
    #[must_use]
    pub fn component(&self) -> &str {
        self.component
    }

    #[must_use]
    pub fn interface_id(&self) -> &str {
        self.interface_id
    }

    #[must_use]
    pub fn contract_version(&self) -> &str {
        self.contract_version
    }

    #[must_use]
    pub fn plan_digest(&self) -> &Digest {
        &self.plan_digest
    }

    #[must_use]
    pub fn capability_paths(&self) -> &[CapabilityPath] {
        &self.capability_paths
    }

    #[must_use]
    pub fn target_claim_digests(&self) -> &[Digest] {
        &self.target_claim_digests
    }

    #[must_use]
    pub fn affected_scopes(&self) -> &[PlanScope] {
        &self.affected_scopes
    }

    #[must_use]
    pub fn verification_requirements(&self) -> &[VerificationRequirement] {
        &self.verification_requirements
    }
}

/// The immutable public plan shared by every later Spacesuit component.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedPlan {
    contract_version: &'static str,
    plan_id: String,
    fingerprint: Digest,
    requested: RedactedRequestedAuthority,
    engine_authority: ResolvedEngineAuthority,
    target_claims: Vec<RedactedTargetClaim>,
    component_plans: ComponentPlans,
    redacted: bool,
}

impl ResolvedPlan {
    /// True only when this immutable plan was compiled from this exact
    /// canonical configuration document.
    #[must_use]
    pub fn binds_configuration(&self, configuration: &ConfigurationDocument) -> bool {
        self.requested.configuration_digest == *configuration.configuration_digest()
    }

    #[must_use]
    pub fn contract_version(&self) -> &str {
        self.contract_version
    }

    #[must_use]
    pub fn plan_id(&self) -> &str {
        &self.plan_id
    }

    #[must_use]
    pub fn fingerprint(&self) -> &Digest {
        &self.fingerprint
    }

    #[must_use]
    pub fn target_claims(&self) -> &[RedactedTargetClaim] {
        &self.target_claims
    }

    #[must_use]
    pub fn component_plan(&self, component: ComponentKind) -> &ComponentPlan {
        match component {
            ComponentKind::Workspace => &self.component_plans.workspace,
            ComponentKind::Projections => &self.component_plans.projections,
            ComponentKind::Codex => &self.component_plans.codex,
            ComponentKind::Environment => &self.component_plans.environment,
            ComponentKind::Network => &self.component_plans.network,
            ComponentKind::KubernetesTargets => &self.component_plans.kubernetes_targets,
            ComponentKind::Backend => &self.component_plans.backend,
            ComponentKind::Radio => &self.component_plans.radio,
        }
    }

    #[must_use]
    pub fn component_plans(&self) -> [&ComponentPlan; 8] {
        [
            self.component_plan(ComponentKind::Workspace),
            self.component_plan(ComponentKind::Projections),
            self.component_plan(ComponentKind::Codex),
            self.component_plan(ComponentKind::Environment),
            self.component_plan(ComponentKind::Network),
            self.component_plan(ComponentKind::KubernetesTargets),
            self.component_plan(ComponentKind::Backend),
            self.component_plan(ComponentKind::Radio),
        ]
    }

    /// Return the exact parameter digest bound to one canonical capability.
    #[must_use]
    pub fn capability_parameter_digest(&self, capability: CapabilityPath) -> &Digest {
        &self
            .requested
            .capability_records
            .iter()
            .find(|record| record.path == capability)
            .expect("every canonical capability is present in a resolved plan")
            .parameter_digest
    }

    /// Whether the immutable effective plan grants this canonical capability.
    #[must_use]
    pub fn effectively_grants(&self, capability: CapabilityPath) -> bool {
        self.requested
            .capability_records
            .iter()
            .find(|record| record.path == capability)
            .expect("every canonical capability is present in a resolved plan")
            .effective
            .decision
            .is_grant()
    }

    pub fn canonical_bytes(&self) -> Result<Vec<u8>, ConfigurationError> {
        let value = serde_json::to_value(self).map_err(|_| {
            ConfigurationError::schema("/resolvedPlan", "resolved plan could not be serialized")
        })?;
        canonical_json_bytes(&value)
    }

    pub fn diff(&self, candidate: &Self) -> Result<PlanDiff, ConfigurationError> {
        build_plan_diff(self, candidate)
    }

    pub fn policy_report(
        &self,
        generated_at: impl Into<String>,
        realizations: &[CapabilityRealization],
    ) -> Result<PolicyReport, ConfigurationError> {
        build_policy_report(self, generated_at.into(), realizations)
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
enum ChangeAction {
    Hot,
    Restart,
    Recreate,
    Rebuild,
    Immutable,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
enum MaximumAction {
    None,
    Hot,
    Restart,
    Recreate,
    Rebuild,
    Immutable,
}

impl From<ChangeAction> for MaximumAction {
    fn from(value: ChangeAction) -> Self {
        match value {
            ChangeAction::Hot => Self::Hot,
            ChangeAction::Restart => Self::Restart,
            ChangeAction::Recreate => Self::Recreate,
            ChangeAction::Rebuild => Self::Rebuild,
            ChangeAction::Immutable => Self::Immutable,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
enum RedactedPlanChangePath {
    Capability { path: CapabilityPath },
    Structural { path: String },
    Digest { path_digest: Digest },
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
struct RedactedProvenanceDelta {
    before: Vec<RedactedProvenance>,
    after: Vec<RedactedProvenance>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum GrantState {
    NotPresent,
    Granted,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum RemovalDeadline {
    None,
    Mutation,
    Attachment,
    CredentialDelivery,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RequiredEvidence {
    NotApplicable,
    Inspection,
    NegativeProbe,
    InspectionAndProbe,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StaleGrantRemoval {
    removal_id_digest: Digest,
    capability: CapabilityPath,
    required: bool,
    state_before: GrantState,
    must_complete_before: RemovalDeadline,
    required_evidence: RequiredEvidence,
    redacted: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct PlanChange {
    path: RedactedPlanChangePath,
    action: ChangeAction,
    provenance: RedactedProvenanceDelta,
    affected_scopes: Vec<PlanScope>,
    stale_grant_removal: StaleGrantRemoval,
    redacted: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanDiff {
    from_fingerprint: Digest,
    to_fingerprint: Digest,
    changes: Vec<PlanChange>,
    affected_scopes: Vec<PlanScope>,
    stale_grant_removals: Vec<StaleGrantRemoval>,
    maximum_action: MaximumAction,
    redacted: bool,
}

impl PlanDiff {
    pub fn canonical_bytes(&self) -> Result<Vec<u8>, ConfigurationError> {
        let value = serde_json::to_value(self).map_err(|_| {
            ConfigurationError::schema("/planDiff", "plan diff could not be serialized")
        })?;
        canonical_json_bytes(&value)
    }

    #[must_use]
    pub fn from_fingerprint(&self) -> &Digest {
        &self.from_fingerprint
    }

    #[must_use]
    pub fn to_fingerprint(&self) -> &Digest {
        &self.to_fingerprint
    }

    #[must_use]
    pub fn stale_grant_removals(&self) -> &[StaleGrantRemoval] {
        &self.stale_grant_removals
    }
}

impl StaleGrantRemoval {
    #[must_use]
    pub fn removal_id_digest(&self) -> &Digest {
        &self.removal_id_digest
    }

    #[must_use]
    pub const fn capability(&self) -> CapabilityPath {
        self.capability
    }

    #[must_use]
    pub const fn required_evidence(&self) -> RequiredEvidence {
        self.required_evidence
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RealizedState {
    Granted,
    Denied,
    Partial,
    Unknown,
    NotApplicable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum VerifiedState {
    Verified,
    Failed,
    Unverifiable,
    NotApplicable,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CapabilityRealization {
    plan_fingerprint: Digest,
    capability: CapabilityPath,
    realized: RealizedState,
    verified: VerifiedState,
    observed_at: String,
    valid_until: String,
    observation_ids: Vec<String>,
}

impl CapabilityRealization {
    pub fn new(
        plan_fingerprint: Digest,
        capability: &str,
        realized: RealizedState,
        verified: VerifiedState,
        observed_at: impl Into<String>,
        valid_until: impl Into<String>,
        observation_ids: Vec<String>,
    ) -> Result<Self, ConfigurationError> {
        if observation_ids.iter().any(|value| value.trim().is_empty()) {
            return Err(ConfigurationError::schema(
                "/policyReport/observationIds",
                "observation identifiers must be non-empty",
            ));
        }
        Ok(Self {
            plan_fingerprint,
            capability: CapabilityPath::from_name(capability)?,
            realized,
            verified,
            observed_at: observed_at.into(),
            valid_until: valid_until.into(),
            observation_ids,
        })
    }

    #[must_use]
    pub fn plan_fingerprint(&self) -> &Digest {
        &self.plan_fingerprint
    }

    #[must_use]
    pub const fn capability(&self) -> CapabilityPath {
        self.capability
    }

    #[must_use]
    pub const fn realized(&self) -> RealizedState {
        self.realized
    }

    #[must_use]
    pub const fn verified(&self) -> VerifiedState {
        self.verified
    }

    #[must_use]
    pub fn observation_ids(&self) -> &[String] {
        &self.observation_ids
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
enum ResidualAuthorityKind {
    HostInput,
    Credential,
    Network,
    HostEngine,
    PrivateEngine,
    Privilege,
    Device,
    KubernetesIdentity,
    SharedCache,
    BuildCacheImport,
    ServiceNetwork,
    ProviderMechanism,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
enum ResidualPublicCode {
    ConfiguredHostEngine,
    ConfiguredPrivateEngine,
    ConfiguredNetworkRoute,
    ConfiguredPrivilege,
    ConfiguredDevice,
    ConfiguredKubernetesIdentity,
    ConfiguredSharingGrant,
    ProviderRuntime,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
enum ResidualAuthoritySource {
    Public { code: ResidualPublicCode },
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
enum ResidualReason {
    ExplicitBroadGrant,
    OuterBoundaryExpanded,
    EnforcementUnverifiable,
    RealizationPartial,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "camelCase")]
struct ResidualAuthority {
    scope: PlanScope,
    authority_kind: ResidualAuthorityKind,
    source: ResidualAuthoritySource,
    reason: ResidualReason,
    redacted: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum PolicyReason {
    ConfiguredAllow,
    ConfiguredDeny,
    AncestorSuppressed,
    OmittedDefaultDeny,
    ProviderUnverifiable,
    RealizationMatched,
    RealizationMismatch,
    EvidenceMissing,
    NotApplicable,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct CapabilityDecisionReport {
    capability: CapabilityPath,
    requested: bool,
    effective: bool,
    realized: RealizedState,
    verified: VerifiedState,
    residual: Vec<ResidualAuthority>,
    source_provenance: Vec<RedactedProvenance>,
    suppressing_ancestor_provenance: Option<RedactedSuppressionProvenance>,
    observation_id_digests: Vec<Digest>,
    reason: PolicyReason,
    redacted: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PolicyReport {
    plan_fingerprint: Digest,
    generated_at: String,
    decisions: Vec<CapabilityDecisionReport>,
    assurance_expansions: Vec<ResidualAuthority>,
    redacted: bool,
}

impl PolicyReport {
    #[must_use]
    pub fn plan_fingerprint(&self) -> &Digest {
        &self.plan_fingerprint
    }

    pub fn canonical_bytes(&self) -> Result<Vec<u8>, ConfigurationError> {
        let value = serde_json::to_value(self).map_err(|_| {
            ConfigurationError::schema("/policyReport", "policy report could not be serialized")
        })?;
        canonical_json_bytes(&value)
    }

    pub fn canonical_digest(&self) -> Result<Digest, ConfigurationError> {
        Ok(Digest::of_bytes(&self.canonical_bytes()?))
    }
}

#[derive(Clone, Copy)]
struct CapabilityDescriptor {
    path: CapabilityPath,
    parent: Option<CapabilityPath>,
    pointer: &'static str,
    component: RecordComponent,
}

const fn path(value: &'static str) -> CapabilityPath {
    CapabilityPath(value)
}

const DESCRIPTORS: &[CapabilityDescriptor] = &[
    descriptor(
        "capabilities",
        None,
        "/capabilities",
        RecordComponent::Configuration,
    ),
    descriptor(
        "capabilities.hostInputs",
        Some("capabilities"),
        "/capabilities/hostInputs",
        RecordComponent::Projections,
    ),
    descriptor(
        "capabilities.hostInputs.copied",
        Some("capabilities.hostInputs"),
        "/capabilities/hostInputs/copied",
        RecordComponent::Projections,
    ),
    descriptor(
        "capabilities.hostInputs.generated",
        Some("capabilities.hostInputs"),
        "/capabilities/hostInputs/generated",
        RecordComponent::Projections,
    ),
    descriptor(
        "capabilities.hostInputs.liveReadOnly",
        Some("capabilities.hostInputs"),
        "/capabilities/hostInputs/liveReadOnly",
        RecordComponent::Projections,
    ),
    descriptor(
        "capabilities.hostInputs.liveReadWrite",
        Some("capabilities.hostInputs"),
        "/capabilities/hostInputs/liveReadWrite",
        RecordComponent::Projections,
    ),
    descriptor(
        "capabilities.hostInputs.environment",
        Some("capabilities.hostInputs"),
        "/capabilities/hostInputs/environment",
        RecordComponent::Projections,
    ),
    descriptor(
        "capabilities.hostInputs.contexts",
        Some("capabilities.hostInputs"),
        "/capabilities/hostInputs/contexts",
        RecordComponent::Projections,
    ),
    descriptor(
        "capabilities.credentials",
        Some("capabilities"),
        "/capabilities/credentials",
        RecordComponent::Projections,
    ),
    descriptor(
        "capabilities.credentials.secrets",
        Some("capabilities.credentials"),
        "/capabilities/credentials/secrets",
        RecordComponent::Projections,
    ),
    descriptor(
        "capabilities.credentials.authentication",
        Some("capabilities.credentials"),
        "/capabilities/credentials/authentication",
        RecordComponent::Codex,
    ),
    descriptor(
        "capabilities.network",
        Some("capabilities"),
        "/capabilities/network",
        RecordComponent::Network,
    ),
    descriptor(
        "capabilities.network.dns",
        Some("capabilities.network"),
        "/capabilities/network/dns",
        RecordComponent::Network,
    ),
    descriptor(
        "capabilities.network.egress",
        Some("capabilities.network"),
        "/capabilities/network/egress",
        RecordComponent::Network,
    ),
    descriptor(
        "capabilities.network.ingress",
        Some("capabilities.network"),
        "/capabilities/network/ingress",
        RecordComponent::Network,
    ),
    descriptor(
        "capabilities.engines",
        Some("capabilities"),
        "/capabilities/engines",
        RecordComponent::Backend,
    ),
    descriptor(
        "capabilities.engines.host",
        Some("capabilities.engines"),
        "/capabilities/engines/host",
        RecordComponent::Backend,
    ),
    descriptor(
        "capabilities.engines.private",
        Some("capabilities.engines"),
        "/capabilities/engines/private",
        RecordComponent::Backend,
    ),
    descriptor(
        "capabilities.engines.private.registries",
        Some("capabilities.engines.private"),
        "/capabilities/engines/private/registries",
        RecordComponent::Backend,
    ),
    descriptor(
        "capabilities.privilege",
        Some("capabilities"),
        "/capabilities/privilege",
        RecordComponent::Backend,
    ),
    descriptor(
        "capabilities.privilege.runtime",
        Some("capabilities.privilege"),
        "/capabilities/privilege/runtime",
        RecordComponent::Backend,
    ),
    descriptor(
        "capabilities.privilege.runtime.privileged",
        Some("capabilities.privilege.runtime"),
        "/capabilities/privilege/runtime/privileged",
        RecordComponent::Backend,
    ),
    descriptor(
        "capabilities.privilege.runtime.noNewPrivileges",
        Some("capabilities.privilege.runtime"),
        "/capabilities/privilege/runtime/noNewPrivileges",
        RecordComponent::Backend,
    ),
    descriptor(
        "capabilities.privilege.runtime.linuxCapabilities",
        Some("capabilities.privilege.runtime"),
        "/capabilities/privilege/runtime/linuxCapabilities",
        RecordComponent::Backend,
    ),
    descriptor(
        "capabilities.privilege.runtime.seccomp",
        Some("capabilities.privilege.runtime"),
        "/capabilities/privilege/runtime/seccomp",
        RecordComponent::Backend,
    ),
    descriptor(
        "capabilities.privilege.runtime.userNamespace",
        Some("capabilities.privilege.runtime"),
        "/capabilities/privilege/runtime/userNamespace",
        RecordComponent::Backend,
    ),
    descriptor(
        "capabilities.privilege.runtime.hostNamespaces",
        Some("capabilities.privilege.runtime"),
        "/capabilities/privilege/runtime/hostNamespaces",
        RecordComponent::Backend,
    ),
    descriptor(
        "capabilities.privilege.runtime.debugging",
        Some("capabilities.privilege.runtime"),
        "/capabilities/privilege/runtime/debugging",
        RecordComponent::Backend,
    ),
    descriptor(
        "capabilities.privilege.runtime.debugging.sysPtrace",
        Some("capabilities.privilege.runtime.debugging"),
        "/capabilities/privilege/runtime/debugging/sysPtrace",
        RecordComponent::Backend,
    ),
    descriptor(
        "capabilities.devices",
        Some("capabilities"),
        "/capabilities/devices",
        RecordComponent::Backend,
    ),
    descriptor(
        "capabilities.devices.gpus",
        Some("capabilities.devices"),
        "/capabilities/devices/gpus",
        RecordComponent::Backend,
    ),
    descriptor(
        "capabilities.kubernetesIdentity",
        Some("capabilities"),
        "/capabilities/kubernetesIdentity",
        RecordComponent::KubernetesTargets,
    ),
    descriptor(
        "capabilities.sharing",
        Some("capabilities"),
        "/capabilities/sharing",
        RecordComponent::Backend,
    ),
    descriptor(
        "capabilities.sharing.caches",
        Some("capabilities.sharing"),
        "/capabilities/sharing/caches",
        RecordComponent::Backend,
    ),
    descriptor(
        "capabilities.sharing.buildCacheImports",
        Some("capabilities.sharing"),
        "/capabilities/sharing/buildCacheImports",
        RecordComponent::Backend,
    ),
    descriptor(
        "capabilities.sharing.serviceNetworks",
        Some("capabilities.sharing"),
        "/capabilities/sharing/serviceNetworks",
        RecordComponent::Backend,
    ),
    descriptor(
        "capabilities.radio",
        Some("capabilities"),
        "/capabilities/radio",
        RecordComponent::Radio,
    ),
];

const fn descriptor(
    value: &'static str,
    parent: Option<&'static str>,
    pointer: &'static str,
    component: RecordComponent,
) -> CapabilityDescriptor {
    CapabilityDescriptor {
        path: path(value),
        parent: match parent {
            Some(parent) => Some(path(parent)),
            None => None,
        },
        pointer,
        component,
    }
}

#[derive(Clone)]
struct DecisionDraft {
    descriptor: CapabilityDescriptor,
    configured: AuthorityDecision,
    requested: AuthorityDecision,
    effective: AuthorityDecision,
    parameter_digest: Digest,
    source: RedactedProvenance,
    suppressing: Option<(CapabilityPath, RedactedProvenance)>,
}

pub fn compile_resolved_plan(
    configuration: &ConfigurationDocument,
    inputs: &CompilationInputs<'_>,
) -> Result<ResolvedPlan, ConfigurationError> {
    let mut prepared = prepare_compilation(configuration, inputs)?;
    if let Some(consent_digest) = prepared.projection_bindings.consent_digest(
        &prepared.plan_id,
        inputs.observed_now,
        inputs.owner_command_consents,
    )? {
        bind_projection_consent(&mut prepared.component_plans, &consent_digest)?;
    }
    let component_digests = component_digest_map(configuration, &prepared.component_plans);
    let requested = RedactedRequestedAuthority {
        configuration_digest: configuration.configuration_digest().clone(),
        selector: inputs.selector.redacted(),
        capability_records: build_capability_records(prepared.drafts, &component_digests),
        redacted: true,
    };
    let fingerprint = Digest::of_json(&json!({
        "contractVersion": CONTRACT_VERSION,
        "planId": prepared.plan_id,
        "requested": requested,
        "engineAuthority": prepared.engine_authority,
        "targetClaims": prepared.target_claims,
        "componentPlans": prepared.component_plans,
        "redacted": true,
    }))?;
    let plan = ResolvedPlan {
        contract_version: CONTRACT_VERSION,
        plan_id: prepared.plan_id,
        fingerprint,
        requested,
        engine_authority: prepared.engine_authority,
        target_claims: prepared.target_claims,
        component_plans: prepared.component_plans,
        redacted: true,
    };
    let value = serde_json::to_value(&plan).map_err(|_| {
        ConfigurationError::schema("/resolvedPlan", "resolved plan could not be serialized")
    })?;
    schema::validate_resolved_plan(&value)?;
    Ok(plan)
}

#[cfg(test)]
pub(crate) fn compile_test_plan(configuration: &ConfigurationDocument) -> ResolvedPlan {
    compile_test_plan_with_claims(configuration, &[])
}

#[cfg(test)]
pub(crate) fn compile_test_plan_with_claims(
    configuration: &ConfigurationDocument,
    target_claims: &[TargetClaim],
) -> ResolvedPlan {
    compile_test_plan_at_with_claims(
        configuration,
        target_claims,
        "2026-08-22T00:00:00Z",
        "2026-08-22T01:00:00Z",
        "2026-08-22T00:30:00Z",
    )
}

#[cfg(test)]
pub(crate) fn compile_test_plan_at(
    configuration: &ConfigurationDocument,
    observed_at: &str,
    valid_until: &str,
    observed_now: &str,
) -> ResolvedPlan {
    compile_test_plan_at_with_claims(configuration, &[], observed_at, valid_until, observed_now)
}

#[cfg(test)]
fn compile_test_plan_at_with_claims(
    configuration: &ConfigurationDocument,
    target_claims: &[TargetClaim],
    observed_at: &str,
    valid_until: &str,
    observed_now: &str,
) -> ResolvedPlan {
    let drafts = resolve_capabilities(configuration).expect("test configuration resolves");
    let observations: Vec<_> = DESCRIPTORS
        .iter()
        .filter(|descriptor| {
            (is_leaf(descriptor.path) || descriptor.path.0 == "capabilities.engines.private")
                && !matches!(
                    descriptor.component,
                    RecordComponent::Configuration
                        | RecordComponent::Workspace
                        | RecordComponent::Codex
                        | RecordComponent::KubernetesTargets
                )
        })
        .map(|descriptor| CapabilityObservation {
            observation_id: format!("obs-{}", descriptor.path.as_str().replace('.', "-")),
            capability: descriptor.path.as_str().to_owned(),
            parameter_digest: draft(&drafts, descriptor.path.as_str())
                .parameter_digest
                .clone(),
            support: ObservationSupport::Supported,
            consistency: ObservationConsistency::Consistent,
            mechanism: "typed-test-fixture".to_owned(),
            observed_at: observed_at.to_owned(),
            valid_until: valid_until.to_owned(),
            evidence_digest: Digest::of_text(descriptor.path.as_str()),
        })
        .collect();
    let kubernetes_observations: Vec<_> = DESCRIPTORS
        .iter()
        .filter(|descriptor| {
            descriptor.component == RecordComponent::KubernetesTargets
                && draft(&drafts, descriptor.path.as_str()).configured != AuthorityDecision::Absent
        })
        .map(|descriptor| CapabilityObservation {
            observation_id: format!("obs-{}", descriptor.path.as_str().replace('.', "-")),
            capability: descriptor.path.as_str().to_owned(),
            parameter_digest: draft(&drafts, descriptor.path.as_str())
                .parameter_digest
                .clone(),
            support: ObservationSupport::Supported,
            consistency: ObservationConsistency::Consistent,
            mechanism: "typed-test-fixture".to_owned(),
            observed_at: observed_at.to_owned(),
            valid_until: valid_until.to_owned(),
            evidence_digest: Digest::of_text(descriptor.path.as_str()),
        })
        .collect();
    let selector = OperationalSelector::policy_for_project(configuration.project_id())
        .expect("test selector is valid");
    let backend = BackendCapabilityInput::new(
        ProviderKind::Docker,
        CONTRACT_VERSION,
        observed_at,
        valid_until,
        observations,
    )
    .expect("test observations are valid");
    let kubernetes_backend = (!kubernetes_observations.is_empty())
        .then(|| {
            BackendCapabilityInput::new(
                ProviderKind::KubernetesTargets,
                CONTRACT_VERSION,
                observed_at,
                valid_until,
                kubernetes_observations,
            )
        })
        .transpose()
        .expect("test Kubernetes observations are valid");
    compile_resolved_plan(
        configuration,
        &CompilationInputs {
            selector: &selector,
            backend: &backend,
            kubernetes_targets_backend: kubernetes_backend.as_ref(),
            target_claims,
            reserved_target_claims: &[],
            observed_now,
            host_engine_mediation: None,
            git_context_resolutions: &[],
            owner_command_bindings: &[],
            owner_command_consents: &[],
        },
    )
    .expect("test plan compiles")
}

/// Prepare the immutable plan identity and any exact local command preview.
/// This performs no source reads, command execution, provider mutation, or
/// secret delivery. Callers then provide one-use consent to compilation.
pub fn prepare_plan_acceptance(
    configuration: &ConfigurationDocument,
    inputs: &CompilationInputs<'_>,
) -> Result<PlanAcceptancePreview, ConfigurationError> {
    let prepared = prepare_compilation(configuration, inputs)?;
    Ok(prepared.projection_bindings.preview(prepared.plan_id))
}

struct PreparedCompilation {
    plan_id: String,
    drafts: Vec<DecisionDraft>,
    engine_authority: ResolvedEngineAuthority,
    target_claims: Vec<RedactedTargetClaim>,
    component_plans: ComponentPlans,
    projection_bindings: PreparedProjectionBindings,
}

fn prepare_compilation(
    configuration: &ConfigurationDocument,
    inputs: &CompilationInputs<'_>,
) -> Result<PreparedCompilation, ConfigurationError> {
    validate_observations(inputs.backend, inputs.observed_now)?;
    if inputs.backend.provider != ProviderKind::Docker {
        return Err(ConfigurationError::new(
            ErrorCode::BackendUnsupported,
            "/backendCapabilityInput/provider",
            "the primary environment requires Docker provider observations",
            false,
        ));
    }
    if let Some(kubernetes) = inputs.kubernetes_targets_backend {
        validate_observations(kubernetes, inputs.observed_now)?;
        if kubernetes.provider != ProviderKind::KubernetesTargets {
            return Err(ConfigurationError::new(
                ErrorCode::BackendUnsupported,
                "/kubernetesTargetsBackend/provider",
                "external Kubernetes targets require Kubernetes-target observations",
                false,
            ));
        }
    }
    let target_claims = compile_target_claims(inputs.target_claims, inputs.reserved_target_claims)?;
    let drafts = resolve_capabilities(configuration)?;
    require_exact_backend_support(&drafts, inputs.backend, inputs.kubernetes_targets_backend)?;
    let projection_bindings = prepare_projection_bindings(
        configuration,
        effective_grant(&drafts, "capabilities.hostInputs.contexts"),
        effective_grant(&drafts, "capabilities.credentials.secrets"),
        inputs.git_context_resolutions,
        inputs.owner_command_bindings,
    )?;
    let component_plans = build_component_plans(
        configuration,
        &drafts,
        &target_claims,
        &projection_bindings.binding_digest,
        inputs.backend,
        inputs.kubernetes_targets_backend,
    )?;
    let component_digests = component_digest_map(configuration, &component_plans);
    let records = build_capability_records(drafts.clone(), &component_digests);
    let engine_authority =
        build_engine_authority(configuration, &drafts, inputs.host_engine_mediation)?;
    let requested = RedactedRequestedAuthority {
        configuration_digest: configuration.configuration_digest().clone(),
        selector: inputs.selector.redacted(),
        capability_records: records,
        redacted: true,
    };

    let seed = json!({
        "contractVersion": CONTRACT_VERSION,
        "requested": requested,
        "engineAuthority": engine_authority,
        "targetClaims": target_claims,
        "componentPlans": component_plans,
        "redacted": true,
    });
    let seed_digest = Digest::of_json(&seed)?;
    let plan_id = format!("plan-{}", &seed_digest.as_str()[7..31]);
    Ok(PreparedCompilation {
        plan_id,
        engine_authority,
        target_claims,
        component_plans,
        drafts,
        projection_bindings,
    })
}

fn effective_grant(drafts: &[DecisionDraft], capability: &str) -> bool {
    drafts
        .iter()
        .find(|draft| draft.descriptor.path.as_str() == capability)
        .is_some_and(|draft| draft.effective.is_grant())
}

fn bind_projection_consent(
    component_plans: &mut ComponentPlans,
    consent_digest: &Digest,
) -> Result<(), ConfigurationError> {
    component_plans.projections.plan_digest = Digest::of_json(&json!({
        "basePlanDigest": component_plans.projections.plan_digest,
        "ownerCommandConsentDigest": consent_digest,
    }))?;
    Ok(())
}

fn validate_observations(
    backend: &BackendCapabilityInput,
    observed_now: &str,
) -> Result<(), ConfigurationError> {
    backend.validate_schema()?;
    if backend.provider_contract_version != CONTRACT_VERSION {
        return Err(ConfigurationError::new(
            ErrorCode::ObservationInvalid,
            "/backendCapabilityInput/providerContractVersion",
            "backend observation set uses an unsupported contract version",
            false,
        ));
    }
    let now = parse_timestamp(observed_now, "/observedNow")?;
    let parent_observed =
        parse_timestamp(&backend.observed_at, "/backendCapabilityInput/observedAt")?;
    let parent_valid = parse_timestamp(&backend.valid_until, "/backendCapabilityInput/validUntil")?;
    if parent_observed > now || parent_valid < now || parent_valid < parent_observed {
        return Err(ConfigurationError::new(
            ErrorCode::ObservationInvalid,
            "/backendCapabilityInput",
            "backend observation set is stale or has an invalid validity interval",
            true,
        ));
    }
    let expected_digest = Digest::of_json(
        &serde_json::to_value(&backend.observations).expect("observations serialize"),
    )?;
    if backend.observation_set_digest != expected_digest {
        return Err(ConfigurationError::new(
            ErrorCode::ObservationInvalid,
            "/backendCapabilityInput/observationSetDigest",
            "observation-set digest does not match its records",
            true,
        ));
    }

    let mut ids = BTreeSet::new();
    let mut capabilities = BTreeSet::new();
    for (index, observation) in backend.observations.iter().enumerate() {
        if !ids.insert(&observation.observation_id) || !capabilities.insert(&observation.capability)
        {
            return Err(ConfigurationError::new(
                ErrorCode::ObservationInvalid,
                format!("/backendCapabilityInput/observations/{index}"),
                "observation identifiers and capability paths must be unique",
                true,
            ));
        }
        if CapabilityPath::parse(&observation.capability).is_none() {
            return Err(ConfigurationError::new(
                ErrorCode::ObservationInvalid,
                format!("/backendCapabilityInput/observations/{index}/capability"),
                "observation uses an unknown capability path",
                true,
            ));
        }
        let observed = parse_timestamp(
            &observation.observed_at,
            &format!("/backendCapabilityInput/observations/{index}/observedAt"),
        )?;
        let valid = parse_timestamp(
            &observation.valid_until,
            &format!("/backendCapabilityInput/observations/{index}/validUntil"),
        )?;
        if observed > now
            || valid < now
            || valid < observed
            || observed < parent_observed
            || valid > parent_valid
        {
            return Err(ConfigurationError::new(
                ErrorCode::ObservationInvalid,
                format!("/backendCapabilityInput/observations/{index}"),
                "capability observation is stale or outside its set's validity interval",
                true,
            ));
        }
    }
    Ok(())
}

fn parse_timestamp(value: &str, pointer: &str) -> Result<Timestamp, ConfigurationError> {
    value.parse().map_err(|_| {
        ConfigurationError::new(
            ErrorCode::ObservationInvalid,
            pointer,
            "timestamp is not a valid RFC 3339 instant",
            true,
        )
    })
}

fn resolve_capabilities(
    configuration: &ConfigurationDocument,
) -> Result<Vec<DecisionDraft>, ConfigurationError> {
    let mut decisions = BTreeMap::new();
    let mut drafts = Vec::with_capacity(DESCRIPTORS.len());
    for descriptor in DESCRIPTORS {
        let value = configuration.value().pointer(descriptor.pointer);
        let authored = value.is_some();
        let configured = configured_decision(descriptor.path, value);
        let requested = requested_decision(descriptor.path, configured);
        let suppressing = descriptor.parent.and_then(|parent| {
            decisions.get(&parent).and_then(|draft: &DecisionDraft| {
                if draft.effective.is_grant() {
                    None
                } else {
                    Some((
                        draft
                            .suppressing
                            .as_ref()
                            .map_or(parent, |(ancestor, _)| *ancestor),
                        draft
                            .suppressing
                            .as_ref()
                            .map_or_else(|| draft.source.clone(), |(_, source)| source.clone()),
                    ))
                }
            })
        });
        let effective = if suppressing.is_some() {
            AuthorityDecision::Suppressed
        } else {
            requested
        };
        let value = value.cloned().unwrap_or(Value::Null);
        let parameter_value = resolved_capability_parameters(configuration, descriptor, &value);
        let source = provenance(
            if authored {
                SourceKind::Configuration
            } else {
                SourceKind::Derived
            },
            configuration.configuration_digest(),
            descriptor.pointer,
            &value,
        )?;
        let draft = DecisionDraft {
            descriptor: *descriptor,
            configured,
            requested,
            effective,
            parameter_digest: Digest::of_json(&parameter_value)?,
            source,
            suppressing,
        };
        decisions.insert(descriptor.path, draft.clone());
        drafts.push(draft);
    }
    Ok(drafts)
}

fn resolved_capability_parameters(
    configuration: &ConfigurationDocument,
    descriptor: &CapabilityDescriptor,
    authored: &Value,
) -> Value {
    let path = descriptor.path.as_str();
    if path == "capabilities.privilege.runtime" {
        return resolved_runtime_security(configuration);
    }
    if let Some(field) = path.strip_prefix("capabilities.privilege.runtime.") {
        let runtime = resolved_runtime_security(configuration);
        let pointer = format!("/{}", field.replace('.', "/"));
        return runtime.pointer(&pointer).cloned().unwrap_or(Value::Null);
    }
    if path == "capabilities.devices.gpus" {
        return resolved_gpus(configuration);
    }
    configuration
        .resolved_value()
        .pointer(descriptor.pointer)
        .cloned()
        .unwrap_or_else(|| authored.clone())
}

fn configured_decision(path: CapabilityPath, value: Option<&Value>) -> AuthorityDecision {
    match path.0 {
        "capabilities.engines.host" | "capabilities.engines.private" => {
            match value
                .and_then(|value| value.get("access"))
                .and_then(Value::as_str)
            {
                Some("raw" | "mediated" | "allow") => AuthorityDecision::Allow,
                Some("deny") => AuthorityDecision::Deny,
                _ => AuthorityDecision::Absent,
            }
        }
        "capabilities.privilege.runtime.privileged"
        | "capabilities.privilege.runtime.debugging.sysPtrace" => {
            value.map_or(AuthorityDecision::Deny, |value| bool_authority(Some(value)))
        }
        "capabilities.privilege.runtime.noNewPrivileges" => match value.and_then(Value::as_bool) {
            Some(true) => AuthorityDecision::Deny,
            Some(false) => AuthorityDecision::Allow,
            None => AuthorityDecision::Deny,
        },
        "capabilities.privilege.runtime.linuxCapabilities" => {
            if value
                .and_then(|value| value.get("add"))
                .and_then(Value::as_array)
                .is_some_and(|values| !values.is_empty())
            {
                AuthorityDecision::Allow
            } else {
                AuthorityDecision::Deny
            }
        }
        "capabilities.privilege.runtime.seccomp" => match value
            .and_then(|value| value.get("mode"))
            .and_then(Value::as_str)
        {
            Some("unconfined" | "custom") => AuthorityDecision::Allow,
            Some(_) => AuthorityDecision::Deny,
            None => AuthorityDecision::Deny,
        },
        "capabilities.privilege.runtime.userNamespace" => match value.and_then(Value::as_str) {
            Some("host") => AuthorityDecision::Allow,
            Some(_) => AuthorityDecision::Deny,
            None => AuthorityDecision::Deny,
        },
        "capabilities.privilege.runtime.hostNamespaces" => match value.and_then(Value::as_array) {
            Some(values) if !values.is_empty() => AuthorityDecision::Allow,
            Some(_) => AuthorityDecision::Deny,
            None => AuthorityDecision::Deny,
        },
        "capabilities.privilege.runtime.debugging" | "capabilities.privilege.runtime" => {
            AuthorityDecision::Enabled
        }
        _ => match value {
            Some(Value::Object(object)) => match object.get("enabled").and_then(Value::as_bool) {
                Some(true) => AuthorityDecision::Enabled,
                Some(false) => AuthorityDecision::Disabled,
                None => AuthorityDecision::Enabled,
            },
            Some(Value::Bool(true)) => AuthorityDecision::Enabled,
            Some(Value::Bool(false)) => AuthorityDecision::Disabled,
            Some(_) => AuthorityDecision::Enabled,
            None => AuthorityDecision::Absent,
        },
    }
}

fn bool_authority(value: Option<&Value>) -> AuthorityDecision {
    match value.and_then(Value::as_bool) {
        Some(true) => AuthorityDecision::Allow,
        Some(false) => AuthorityDecision::Deny,
        None => AuthorityDecision::Absent,
    }
}

fn requested_decision(path: CapabilityPath, configured: AuthorityDecision) -> AuthorityDecision {
    if configured != AuthorityDecision::Absent {
        return configured;
    }
    if path.0 == "capabilities.engines.private" {
        AuthorityDecision::Deny
    } else {
        AuthorityDecision::Disabled
    }
}

fn provenance(
    kind: SourceKind,
    source_digest: &Digest,
    pointer: &str,
    value: &Value,
) -> Result<RedactedProvenance, ConfigurationError> {
    Ok(RedactedProvenance {
        source_kind: kind,
        source_id_digest: source_digest.clone(),
        pointer_digest: Digest::of_text(pointer),
        value_digest: Digest::of_json(value)?,
    })
}

fn is_leaf(path: CapabilityPath) -> bool {
    !DESCRIPTORS
        .iter()
        .any(|descriptor| descriptor.parent == Some(path))
}

fn require_exact_backend_support(
    drafts: &[DecisionDraft],
    docker: &BackendCapabilityInput,
    kubernetes_targets: Option<&BackendCapabilityInput>,
) -> Result<(), ConfigurationError> {
    for draft in drafts
        .iter()
        .filter(|draft| needs_backend_observation(draft))
    {
        let backend = if required_provider(draft.descriptor.path) == ProviderKind::Docker {
            Some(docker)
        } else {
            kubernetes_targets
        };
        let Some(backend) = backend else {
            return Err(ConfigurationError::new(
                ErrorCode::ObservationInvalid,
                draft.descriptor.path.as_str(),
                "fresh observations from the selected provider are required",
                true,
            ));
        };
        let observations: BTreeMap<_, _> = backend
            .observations
            .iter()
            .map(|observation| (observation.capability.as_str(), observation))
            .collect();
        let Some(observation) = observations.get(draft.descriptor.path.as_str()) else {
            return Err(ConfigurationError::new(
                ErrorCode::ObservationInvalid,
                draft.descriptor.path.as_str(),
                "fresh provider observation is required for this terminal capability",
                true,
            ));
        };
        if observation.parameter_digest != draft.parameter_digest {
            return Err(ConfigurationError::new(
                ErrorCode::ObservationInvalid,
                draft.descriptor.path.as_str(),
                "provider observation is bound to different capability parameters",
                true,
            ));
        }
        if observation.support != ObservationSupport::Supported
            || observation.consistency != ObservationConsistency::Consistent
        {
            return Err(ConfigurationError::new(
                ErrorCode::BackendUnsupported,
                draft.descriptor.path.as_str(),
                "provider cannot realize the requested decision exactly",
                false,
            ));
        }
    }
    Ok(())
}

fn requires_backend_observation(descriptor: CapabilityDescriptor) -> bool {
    (is_leaf(descriptor.path) || descriptor.path.0 == "capabilities.engines.private")
        && matches!(
            descriptor.component,
            RecordComponent::Projections
                | RecordComponent::Environment
                | RecordComponent::Network
                | RecordComponent::KubernetesTargets
                | RecordComponent::Backend
        )
}

fn needs_backend_observation(draft: &DecisionDraft) -> bool {
    if !requires_backend_observation(draft.descriptor)
        || draft.effective == AuthorityDecision::Suppressed
    {
        return false;
    }
    draft.configured != AuthorityDecision::Absent
        || draft
            .descriptor
            .path
            .0
            .starts_with("capabilities.privilege.runtime.")
}

fn required_provider(capability: CapabilityPath) -> ProviderKind {
    if capability.0.starts_with("capabilities.kubernetesIdentity") {
        ProviderKind::KubernetesTargets
    } else {
        ProviderKind::Docker
    }
}

fn build_component_plans(
    configuration: &ConfigurationDocument,
    drafts: &[DecisionDraft],
    claims: &[RedactedTargetClaim],
    projection_binding_digest: &Digest,
    docker: &BackendCapabilityInput,
    kubernetes_targets: Option<&BackendCapabilityInput>,
) -> Result<ComponentPlans, ConfigurationError> {
    let mut backends = vec![docker];
    backends.extend(kubernetes_targets);
    let backend_bindings = backend_component_binding_digests(drafts, &backends)?;
    Ok(ComponentPlans {
        workspace: component_plan(
            "workspace",
            "IFC-WORKSPACE-MANAGED-STATE-001",
            RecordComponent::Workspace,
            &[PlanScope::Workspace],
            configuration,
            drafts,
            claims,
            None,
            backend_bindings.get(&RecordComponent::Workspace),
        )?,
        projections: component_plan(
            "projections",
            "IFC-PROJECTIONS-MATERIALIZATION-001",
            RecordComponent::Projections,
            &[
                PlanScope::Credentials,
                PlanScope::CopiedInput,
                PlanScope::RuntimeOverlay,
            ],
            configuration,
            drafts,
            claims,
            Some(projection_binding_digest),
            backend_bindings.get(&RecordComponent::Projections),
        )?,
        codex: component_plan(
            "codex",
            "IFC-CODEX-SESSION-001",
            RecordComponent::Codex,
            &[PlanScope::CodexSession],
            configuration,
            drafts,
            claims,
            None,
            backend_bindings.get(&RecordComponent::Codex),
        )?,
        environment: component_plan(
            "environment",
            "IFC-ENVIRONMENT-DEFINITION-001",
            RecordComponent::Environment,
            &[
                PlanScope::Compute,
                PlanScope::Caches,
                PlanScope::ServiceState,
                PlanScope::ControllerJournal,
            ],
            configuration,
            drafts,
            claims,
            None,
            backend_bindings.get(&RecordComponent::Environment),
        )?,
        network: component_plan(
            "network",
            "IFC-NETWORK-CONTROL-ENFORCEMENT-001",
            RecordComponent::Network,
            &[PlanScope::Network, PlanScope::Transport],
            configuration,
            drafts,
            claims,
            None,
            backend_bindings.get(&RecordComponent::Network),
        )?,
        kubernetes_targets: component_plan(
            "kubernetes-targets",
            "IFC-KUBERNETES-TARGETS-ACCESS-001",
            RecordComponent::KubernetesTargets,
            &[PlanScope::Backend],
            configuration,
            drafts,
            &[],
            None,
            backend_bindings.get(&RecordComponent::KubernetesTargets),
        )?,
        backend: component_plan(
            "backend",
            "IFC-BACKEND-DOCKER-PROVIDER-001",
            RecordComponent::Backend,
            &[PlanScope::Backend, PlanScope::Engine, PlanScope::Registry],
            configuration,
            drafts,
            claims,
            None,
            backend_bindings.get(&RecordComponent::Backend),
        )?,
        radio: component_plan(
            "radio",
            "IFC-RADIO-PROVIDER-001",
            RecordComponent::Radio,
            &[PlanScope::Transport],
            configuration,
            drafts,
            claims,
            None,
            backend_bindings.get(&RecordComponent::Radio),
        )?,
    })
}

#[allow(clippy::too_many_arguments)]
fn component_plan(
    component: &'static str,
    interface_id: &'static str,
    record_component: RecordComponent,
    scopes: &[PlanScope],
    configuration: &ConfigurationDocument,
    drafts: &[DecisionDraft],
    claims: &[RedactedTargetClaim],
    private_binding_digest: Option<&Digest>,
    backend_binding_digest: Option<&Digest>,
) -> Result<ComponentPlan, ConfigurationError> {
    let capability_paths: Vec<_> = drafts
        .iter()
        .filter(|draft| draft.descriptor.component == record_component)
        .map(|draft| draft.descriptor.path)
        .collect();
    let target_claim_digests: Vec<_> = claims
        .iter()
        .filter(|claim| claim.owner_module == component)
        .map(|claim| claim.claim_id_digest.clone())
        .collect();
    let verification_requirements = drafts
        .iter()
        .filter(|draft| {
            draft.descriptor.component == record_component && is_leaf(draft.descriptor.path)
        })
        .map(|draft| VerificationRequirement {
            requirement_id: format!(
                "verify-{}",
                &Digest::of_text(draft.descriptor.path.as_str()).as_str()[7..23]
            ),
            kind: if draft.effective.is_grant() {
                VerificationKind::Inspection
            } else {
                VerificationKind::NegativeProbe
            },
            scope: scopes.first().copied().unwrap_or(PlanScope::Configuration),
        })
        .collect::<Vec<_>>();
    let mut material = json!({
        "configuration": component_configuration(configuration, component),
        "component": component,
        "capabilityPaths": capability_paths,
        "targetClaimDigests": target_claim_digests,
        "affectedScopes": scopes,
        "verificationRequirements": verification_requirements,
    });
    if let Some(private_binding_digest) = private_binding_digest {
        material["privateBindingDigest"] =
            serde_json::to_value(private_binding_digest).expect("digest serialization cannot fail");
    }
    if let Some(backend_binding_digest) = backend_binding_digest {
        material["backendBindingDigest"] =
            serde_json::to_value(backend_binding_digest).expect("digest serialization cannot fail");
    }
    Ok(ComponentPlan {
        component,
        interface_id,
        contract_version: CONTRACT_VERSION,
        plan_digest: Digest::of_json(&material)?,
        capability_paths,
        target_claim_digests,
        affected_scopes: scopes.to_vec(),
        verification_requirements,
    })
}

fn backend_component_binding_digests(
    drafts: &[DecisionDraft],
    backends: &[&BackendCapabilityInput],
) -> Result<BTreeMap<RecordComponent, Digest>, ConfigurationError> {
    let active: BTreeMap<_, _> = drafts
        .iter()
        .filter(|draft| needs_backend_observation(draft))
        .map(|draft| {
            (
                draft.descriptor.path.as_str(),
                (
                    draft.descriptor.component,
                    required_provider(draft.descriptor.path),
                ),
            )
        })
        .collect();
    let mut grouped: BTreeMap<RecordComponent, Vec<Value>> = BTreeMap::new();
    for backend in backends {
        for observation in &backend.observations {
            let Some((component, provider)) = active.get(observation.capability.as_str()) else {
                continue;
            };
            if *provider != backend.provider {
                continue;
            }
            grouped.entry(*component).or_default().push(json!({
                "provider": backend.provider,
                "providerContractVersion": backend.provider_contract_version,
                "observationSetDigest": backend.observation_set_digest,
                "setObservedAt": backend.observed_at,
                "setValidUntil": backend.valid_until,
                "capability": observation.capability,
                "parameterDigest": observation.parameter_digest,
                "support": observation.support,
                "consistency": observation.consistency,
                "mechanism": observation.mechanism,
                "observedAt": observation.observed_at,
                "validUntil": observation.valid_until,
                "evidenceDigest": observation.evidence_digest,
            }));
        }
    }
    let mut result = BTreeMap::new();
    for (component, mut observations) in grouped {
        observations.sort_by(|left, right| {
            left["capability"]
                .as_str()
                .cmp(&right["capability"].as_str())
        });
        result.insert(
            component,
            Digest::of_json(&json!({"observations": observations}))?,
        );
    }
    Ok(result)
}

fn component_configuration(configuration: &ConfigurationDocument, component: &str) -> Value {
    let value = configuration.resolved_value();
    match component {
        "workspace" => value.pointer("/workspace").cloned().unwrap_or(Value::Null),
        "projections" => json!({
            "hostInputs": value.pointer("/capabilities/hostInputs"),
            "credentials": value.pointer("/capabilities/credentials"),
        }),
        "codex" => json!({
            "codex": value.pointer("/codex"),
            "authentication": value.pointer("/capabilities/credentials/authentication"),
        }),
        "environment" => json!({
            "environment": value.pointer("/environment"),
            "lifecycle": value.pointer("/lifecycle"),
            "concurrency": value.pointer("/concurrency"),
        }),
        "network" => value
            .pointer("/capabilities/network")
            .cloned()
            .unwrap_or(Value::Null),
        "kubernetes-targets" => value
            .pointer("/capabilities/kubernetesIdentity")
            .cloned()
            .unwrap_or(Value::Null),
        "backend" => json!({
            "backend": value.pointer("/backend"),
            "engines": value.pointer("/capabilities/engines"),
            "privilege": value.pointer("/capabilities/privilege"),
            "runtimeSecurity": resolved_runtime_security(configuration),
            "devices": value.pointer("/capabilities/devices"),
            "gpus": resolved_gpus(configuration),
            "sharing": value.pointer("/capabilities/sharing"),
        }),
        "radio" => value
            .pointer("/capabilities/radio")
            .cloned()
            .unwrap_or(Value::Null),
        _ => Value::Null,
    }
}

fn resolved_runtime_security(configuration: &ConfigurationDocument) -> Value {
    let authored = configuration.value();
    let enabled = authored
        .pointer("/capabilities/enabled")
        .and_then(Value::as_bool)
        == Some(true)
        && authored
            .pointer("/capabilities/privilege/enabled")
            .and_then(Value::as_bool)
            == Some(true);
    if enabled && let Some(runtime) = authored.pointer("/capabilities/privilege/runtime") {
        return runtime.clone();
    }
    json!({
        "privileged": false,
        "noNewPrivileges": true,
        "linuxCapabilities": {"add": [], "drop": ["ALL"]},
        "seccomp": {"mode": "runtime-default"},
        "userNamespace": "runtime-default",
        "hostNamespaces": [],
        "debugging": {"sysPtrace": false},
    })
}

fn resolved_gpus(configuration: &ConfigurationDocument) -> Value {
    let authored = configuration.value();
    let enabled = authored
        .pointer("/capabilities/enabled")
        .and_then(Value::as_bool)
        == Some(true)
        && authored
            .pointer("/capabilities/devices/enabled")
            .and_then(Value::as_bool)
            == Some(true)
        && authored
            .pointer("/capabilities/devices/gpus/enabled")
            .and_then(Value::as_bool)
            == Some(true);
    if enabled {
        authored
            .pointer("/capabilities/devices/gpus")
            .cloned()
            .unwrap_or_else(|| json!({"enabled": false, "grants": []}))
    } else {
        json!({"enabled": false, "grants": []})
    }
}

fn component_digest_map(
    configuration: &ConfigurationDocument,
    plans: &ComponentPlans,
) -> BTreeMap<RecordComponent, Digest> {
    BTreeMap::from([
        (
            RecordComponent::Configuration,
            configuration.configuration_digest().clone(),
        ),
        (
            RecordComponent::Workspace,
            plans.workspace.plan_digest.clone(),
        ),
        (
            RecordComponent::Projections,
            plans.projections.plan_digest.clone(),
        ),
        (RecordComponent::Codex, plans.codex.plan_digest.clone()),
        (
            RecordComponent::Environment,
            plans.environment.plan_digest.clone(),
        ),
        (RecordComponent::Network, plans.network.plan_digest.clone()),
        (
            RecordComponent::KubernetesTargets,
            plans.kubernetes_targets.plan_digest.clone(),
        ),
        (RecordComponent::Backend, plans.backend.plan_digest.clone()),
        (RecordComponent::Radio, plans.radio.plan_digest.clone()),
    ])
}

fn build_capability_records(
    drafts: Vec<DecisionDraft>,
    component_digests: &BTreeMap<RecordComponent, Digest>,
) -> Vec<CapabilityPathAuthorityRecord> {
    drafts
        .into_iter()
        .enumerate()
        .map(|(order, draft)| CapabilityPathAuthorityRecord {
            order,
            path: draft.descriptor.path,
            parent_path: draft.descriptor.parent,
            component: draft.descriptor.component,
            configured: AuthorityState {
                decision: draft.configured,
            },
            requested: AuthorityState {
                decision: draft.requested,
            },
            effective: AuthorityState {
                decision: draft.effective,
            },
            parameter_digest: draft.parameter_digest,
            component_plan_digest: component_digests[&draft.descriptor.component].clone(),
            redaction_class: redaction_class(draft.descriptor.path),
            source_provenance: vec![draft.source],
            suppressing_ancestor_provenance: draft.suppressing.map(|(ancestor, source)| {
                RedactedSuppressionProvenance {
                    ancestor_capability_digest: Digest::of_text(ancestor.as_str()),
                    source_provenance: vec![source],
                }
            }),
        })
        .collect()
}

fn redaction_class(path: CapabilityPath) -> RedactionClass {
    if path.0.starts_with("capabilities.credentials") {
        RedactionClass::CredentialIdentity
    } else if path.0.starts_with("capabilities.hostInputs") {
        RedactionClass::Mixed
    } else {
        RedactionClass::None
    }
}

fn build_engine_authority(
    configuration: &ConfigurationDocument,
    drafts: &[DecisionDraft],
    mediation: Option<&HostEngineMediation>,
) -> Result<ResolvedEngineAuthority, ConfigurationError> {
    let host_draft = draft(drafts, "capabilities.engines.host");
    let private_draft = draft(drafts, "capabilities.engines.private");
    let host = configuration
        .value()
        .pointer("/capabilities/engines/host")
        .expect("host engine decision is schema-required");
    let requested_access = host["access"].as_str().expect("validated access");
    let effective_access = if host_draft.effective == AuthorityDecision::Suppressed {
        "deny"
    } else {
        requested_access
    };
    let requested_endpoint = host.get("endpoint").map(endpoint_identity).transpose()?;
    let effective_endpoint = if effective_access == "deny" {
        None
    } else {
        requested_endpoint.clone()
    };
    let mediation = match (effective_access, mediation) {
        ("mediated", Some(value)) => {
            let provider_id = host
                .pointer("/endpoint/provider/id")
                .and_then(Value::as_str)
                .expect("mediated endpoint has a validated provider identity");
            if value.provider_id_digest != Digest::of_text(provider_id) {
                return Err(ConfigurationError::new(
                    ErrorCode::ObservationInvalid,
                    "capabilities.engines.host",
                    "mediation evidence is bound to a different provider identity",
                    false,
                ));
            }
            Some(value.clone())
        }
        ("mediated", None) => {
            return Err(ConfigurationError::new(
                ErrorCode::BackendUnsupported,
                "capabilities.engines.host",
                "mediated access requires verified closed mediation evidence",
                false,
            ));
        }
        (_, Some(_)) => {
            return Err(ConfigurationError::capability(
                "capabilities.engines.host",
                "mediation evidence is invalid for non-mediated access",
            ));
        }
        (_, None) => None,
    };

    let private = configuration
        .value()
        .pointer("/capabilities/engines/private");
    let requested_private_access = private
        .and_then(|value| value.get("access"))
        .and_then(Value::as_str)
        .unwrap_or("deny");
    let requested_durability = private
        .and_then(|value| value.get("durability"))
        .and_then(Value::as_str)
        .unwrap_or("not-applicable");
    let private_suppressed = private_draft.effective == AuthorityDecision::Suppressed;

    Ok(ResolvedEngineAuthority {
        host: ResolvedHostEngineDecision {
            requested_access: requested_access.to_owned(),
            effective_access: effective_access.to_owned(),
            requested_endpoint,
            effective_endpoint,
            mediation,
            source_provenance: vec![host_draft.source.clone()],
            suppressing_ancestor_digest: host_draft
                .suppressing
                .as_ref()
                .map(|(ancestor, _)| Digest::of_text(ancestor.as_str())),
        },
        private: ResolvedPrivateEngineDecision {
            requested_access: requested_private_access.to_owned(),
            effective_access: if private_suppressed {
                "deny".to_owned()
            } else {
                requested_private_access.to_owned()
            },
            requested_durability: requested_durability.to_owned(),
            effective_durability: if private_suppressed {
                "not-applicable".to_owned()
            } else {
                requested_durability.to_owned()
            },
            source_provenance: vec![private_draft.source.clone()],
            suppressing_ancestor_digest: private_draft
                .suppressing
                .as_ref()
                .map(|(ancestor, _)| Digest::of_text(ancestor.as_str())),
        },
    })
}

fn endpoint_identity(
    value: &Value,
) -> Result<ResolvedHostEngineEndpointIdentity, ConfigurationError> {
    Ok(ResolvedHostEngineEndpointIdentity {
        kind: value["kind"]
            .as_str()
            .expect("validated endpoint kind")
            .to_owned(),
        target_digest: Digest::of_json(value)?,
    })
}

fn draft<'a>(drafts: &'a [DecisionDraft], path: &str) -> &'a DecisionDraft {
    drafts
        .iter()
        .find(|draft| draft.descriptor.path.as_str() == path)
        .expect("every canonical capability has a draft")
}

fn build_plan_diff(
    current: &ResolvedPlan,
    candidate: &ResolvedPlan,
) -> Result<PlanDiff, ConfigurationError> {
    let before_records: BTreeMap<_, _> = current
        .requested
        .capability_records
        .iter()
        .map(|record| (record.path, record))
        .collect();
    let after_records: BTreeMap<_, _> = candidate
        .requested
        .capability_records
        .iter()
        .map(|record| (record.path, record))
        .collect();
    let mut changes = Vec::new();
    let mut affected_scopes = BTreeSet::new();

    for descriptor in DESCRIPTORS {
        let before = before_records[&descriptor.path];
        let after = after_records[&descriptor.path];
        if before.parameter_digest == after.parameter_digest
            && before.requested == after.requested
            && before.effective == after.effective
        {
            continue;
        }
        let action = action_for_capability(descriptor.path);
        let scope = scope_for_component(descriptor.component);
        affected_scopes.insert(scope);
        changes.push(PlanChange {
            path: RedactedPlanChangePath::Capability {
                path: descriptor.path,
            },
            action,
            provenance: RedactedProvenanceDelta {
                before: before.source_provenance.clone(),
                after: after.source_provenance.clone(),
            },
            affected_scopes: vec![scope],
            stale_grant_removal: stale_grant_removal(
                descriptor.path,
                before.effective.decision.is_grant(),
                after.effective.decision.is_grant(),
                before.parameter_digest != after.parameter_digest,
                &current.fingerprint,
                &candidate.fingerprint,
            ),
            redacted: true,
        });
    }

    for (name, before, after, action, scope) in component_pairs(current, candidate) {
        if before.plan_digest == after.plan_digest {
            continue;
        }
        affected_scopes.insert(scope);
        let structural_path = format!("componentPlans.{name}");
        let capability = component_anchor(name);
        changes.push(PlanChange {
            path: RedactedPlanChangePath::Structural {
                path: structural_path.clone(),
            },
            action,
            provenance: RedactedProvenanceDelta {
                before: vec![plan_provenance(
                    &current.fingerprint,
                    &structural_path,
                    &before.plan_digest,
                )],
                after: vec![plan_provenance(
                    &candidate.fingerprint,
                    &structural_path,
                    &after.plan_digest,
                )],
            },
            affected_scopes: vec![scope],
            stale_grant_removal: stale_grant_removal(
                capability,
                false,
                false,
                false,
                &current.fingerprint,
                &candidate.fingerprint,
            ),
            redacted: true,
        });
    }

    if current.requested.selector != candidate.requested.selector {
        affected_scopes.insert(PlanScope::Configuration);
        let before_digest = Digest::of_json(&current.requested.selector)?;
        let after_digest = Digest::of_json(&candidate.requested.selector)?;
        changes.push(PlanChange {
            path: RedactedPlanChangePath::Structural {
                path: "selector".to_owned(),
            },
            action: ChangeAction::Hot,
            provenance: RedactedProvenanceDelta {
                before: vec![plan_provenance(
                    &current.fingerprint,
                    "selector",
                    &before_digest,
                )],
                after: vec![plan_provenance(
                    &candidate.fingerprint,
                    "selector",
                    &after_digest,
                )],
            },
            affected_scopes: vec![PlanScope::Configuration],
            stale_grant_removal: stale_grant_removal(
                path("capabilities"),
                false,
                false,
                false,
                &current.fingerprint,
                &candidate.fingerprint,
            ),
            redacted: true,
        });
    }

    if current.engine_authority != candidate.engine_authority {
        affected_scopes.insert(PlanScope::Engine);
        let before_digest = Digest::of_json(
            &serde_json::to_value(&current.engine_authority).expect("engine authority serializes"),
        )?;
        let after_digest = Digest::of_json(
            &serde_json::to_value(&candidate.engine_authority)
                .expect("engine authority serializes"),
        )?;
        changes.push(PlanChange {
            path: RedactedPlanChangePath::Structural {
                path: "engineAuthority".to_owned(),
            },
            action: ChangeAction::Recreate,
            provenance: RedactedProvenanceDelta {
                before: vec![plan_provenance(
                    &current.fingerprint,
                    "engineAuthority",
                    &before_digest,
                )],
                after: vec![plan_provenance(
                    &candidate.fingerprint,
                    "engineAuthority",
                    &after_digest,
                )],
            },
            affected_scopes: vec![PlanScope::Engine],
            stale_grant_removal: stale_grant_removal(
                path("capabilities.engines"),
                false,
                false,
                false,
                &current.fingerprint,
                &candidate.fingerprint,
            ),
            redacted: true,
        });
    }

    if current.target_claims != candidate.target_claims {
        affected_scopes.insert(PlanScope::Backend);
        let stale_target_exists = current
            .target_claims
            .iter()
            .any(|claim| !candidate.target_claims.contains(claim));
        let before_digest = Digest::of_json(
            &serde_json::to_value(&current.target_claims).expect("target claims serialize"),
        )?;
        let after_digest = Digest::of_json(
            &serde_json::to_value(&candidate.target_claims).expect("target claims serialize"),
        )?;
        changes.push(PlanChange {
            path: RedactedPlanChangePath::Digest {
                path_digest: Digest::of_text("targetClaims"),
            },
            action: ChangeAction::Recreate,
            provenance: RedactedProvenanceDelta {
                before: vec![plan_provenance(
                    &current.fingerprint,
                    "targetClaims",
                    &before_digest,
                )],
                after: vec![plan_provenance(
                    &candidate.fingerprint,
                    "targetClaims",
                    &after_digest,
                )],
            },
            affected_scopes: vec![PlanScope::Backend],
            stale_grant_removal: stale_grant_removal(
                path("capabilities"),
                stale_target_exists,
                false,
                false,
                &current.fingerprint,
                &candidate.fingerprint,
            ),
            redacted: true,
        });
    }

    if changes.is_empty()
        && current.requested.configuration_digest != candidate.requested.configuration_digest
    {
        affected_scopes.insert(PlanScope::Configuration);
        changes.push(PlanChange {
            path: RedactedPlanChangePath::Digest {
                path_digest: Digest::of_text("configuration-unclassified"),
            },
            action: ChangeAction::Immutable,
            provenance: RedactedProvenanceDelta {
                before: vec![plan_provenance(
                    &current.fingerprint,
                    "configuration",
                    &current.requested.configuration_digest,
                )],
                after: vec![plan_provenance(
                    &candidate.fingerprint,
                    "configuration",
                    &candidate.requested.configuration_digest,
                )],
            },
            affected_scopes: vec![PlanScope::Configuration],
            stale_grant_removal: stale_grant_removal(
                path("capabilities"),
                false,
                false,
                false,
                &current.fingerprint,
                &candidate.fingerprint,
            ),
            redacted: true,
        });
    }

    let maximum_action = changes
        .iter()
        .map(|change| MaximumAction::from(change.action))
        .max()
        .unwrap_or(MaximumAction::None);
    let stale_grant_removals = changes
        .iter()
        .filter(|change| change.stale_grant_removal.required)
        .map(|change| change.stale_grant_removal.clone())
        .collect();
    let diff = PlanDiff {
        from_fingerprint: current.fingerprint.clone(),
        to_fingerprint: candidate.fingerprint.clone(),
        changes,
        affected_scopes: affected_scopes.into_iter().collect(),
        stale_grant_removals,
        maximum_action,
        redacted: true,
    };
    let value = serde_json::to_value(&diff).map_err(|_| {
        ConfigurationError::schema("/planDiff", "plan diff could not be serialized")
    })?;
    schema::validate_plan_diff(&value)?;
    Ok(diff)
}

fn component_pairs<'a>(
    current: &'a ResolvedPlan,
    candidate: &'a ResolvedPlan,
) -> Vec<(
    &'static str,
    &'a ComponentPlan,
    &'a ComponentPlan,
    ChangeAction,
    PlanScope,
)> {
    vec![
        (
            "workspace",
            &current.component_plans.workspace,
            &candidate.component_plans.workspace,
            ChangeAction::Recreate,
            PlanScope::Workspace,
        ),
        (
            "projections",
            &current.component_plans.projections,
            &candidate.component_plans.projections,
            ChangeAction::Restart,
            PlanScope::RuntimeOverlay,
        ),
        (
            "codex",
            &current.component_plans.codex,
            &candidate.component_plans.codex,
            ChangeAction::Restart,
            PlanScope::CodexSession,
        ),
        (
            "environment",
            &current.component_plans.environment,
            &candidate.component_plans.environment,
            ChangeAction::Rebuild,
            PlanScope::Compute,
        ),
        (
            "network",
            &current.component_plans.network,
            &candidate.component_plans.network,
            ChangeAction::Recreate,
            PlanScope::Network,
        ),
        (
            "kubernetesTargets",
            &current.component_plans.kubernetes_targets,
            &candidate.component_plans.kubernetes_targets,
            ChangeAction::Recreate,
            PlanScope::Backend,
        ),
        (
            "backend",
            &current.component_plans.backend,
            &candidate.component_plans.backend,
            ChangeAction::Recreate,
            PlanScope::Backend,
        ),
        (
            "radio",
            &current.component_plans.radio,
            &candidate.component_plans.radio,
            ChangeAction::Hot,
            PlanScope::Transport,
        ),
    ]
}

fn component_anchor(component: &str) -> CapabilityPath {
    match component {
        "projections" => path("capabilities.hostInputs"),
        "codex" => path("capabilities.credentials.authentication"),
        "network" => path("capabilities.network"),
        "kubernetesTargets" => path("capabilities.kubernetesIdentity"),
        "backend" => path("capabilities.engines"),
        "radio" => path("capabilities.radio"),
        _ => path("capabilities"),
    }
}

fn action_for_capability(capability: CapabilityPath) -> ChangeAction {
    if capability.0 == "capabilities.radio" {
        ChangeAction::Hot
    } else if capability.0.starts_with("capabilities.hostInputs")
        || capability.0.starts_with("capabilities.credentials")
    {
        ChangeAction::Restart
    } else {
        ChangeAction::Recreate
    }
}

fn scope_for_component(component: RecordComponent) -> PlanScope {
    match component {
        RecordComponent::Configuration => PlanScope::Configuration,
        RecordComponent::Workspace => PlanScope::Workspace,
        RecordComponent::Projections => PlanScope::RuntimeOverlay,
        RecordComponent::Codex => PlanScope::CodexSession,
        RecordComponent::Environment => PlanScope::Compute,
        RecordComponent::Network => PlanScope::Network,
        RecordComponent::KubernetesTargets => PlanScope::Backend,
        RecordComponent::Backend => PlanScope::Backend,
        RecordComponent::Radio => PlanScope::Transport,
    }
}

fn stale_grant_removal(
    capability: CapabilityPath,
    before_granted: bool,
    after_granted: bool,
    grant_parameters_changed: bool,
    from: &Digest,
    to: &Digest,
) -> StaleGrantRemoval {
    let required = before_granted && (!after_granted || grant_parameters_changed);
    let deadline = if !required {
        RemovalDeadline::None
    } else if capability.0.starts_with("capabilities.credentials") {
        RemovalDeadline::CredentialDelivery
    } else if capability.0.starts_with("capabilities.hostInputs") {
        RemovalDeadline::Attachment
    } else {
        RemovalDeadline::Mutation
    };
    let evidence = if !required {
        RequiredEvidence::NotApplicable
    } else if capability.0.starts_with("capabilities.network") {
        RequiredEvidence::NegativeProbe
    } else if capability.0.starts_with("capabilities.credentials") {
        RequiredEvidence::Inspection
    } else {
        RequiredEvidence::InspectionAndProbe
    };
    StaleGrantRemoval {
        removal_id_digest: Digest::of_text(&format!(
            "{}:{}:{}",
            capability.as_str(),
            from.as_str(),
            to.as_str()
        )),
        capability,
        required,
        state_before: if required {
            GrantState::Granted
        } else {
            GrantState::NotPresent
        },
        must_complete_before: deadline,
        required_evidence: evidence,
        redacted: true,
    }
}

fn plan_provenance(
    fingerprint: &Digest,
    structural_path: &str,
    value_digest: &Digest,
) -> RedactedProvenance {
    RedactedProvenance {
        source_kind: SourceKind::Derived,
        source_id_digest: fingerprint.clone(),
        pointer_digest: Digest::of_text(structural_path),
        value_digest: value_digest.clone(),
    }
}

fn build_policy_report(
    plan: &ResolvedPlan,
    generated_at: String,
    realizations: &[CapabilityRealization],
) -> Result<PolicyReport, ConfigurationError> {
    let generated = parse_timestamp(&generated_at, "/policyReport/generatedAt")?;
    let mut realization_map = BTreeMap::new();
    for realization in realizations {
        let observed = parse_timestamp(&realization.observed_at, "/realizations/observedAt")?;
        let valid = parse_timestamp(&realization.valid_until, "/realizations/validUntil")?;
        if realization.plan_fingerprint != plan.fingerprint
            || observed > generated
            || valid < generated
            || valid < observed
        {
            return Err(ConfigurationError::new(
                ErrorCode::ObservationInvalid,
                realization.capability.as_str(),
                "capability realization is stale or bound to another plan",
                true,
            ));
        }
        if realization.verified == VerifiedState::Verified && realization.observation_ids.is_empty()
        {
            return Err(ConfigurationError::new(
                ErrorCode::ObservationInvalid,
                realization.capability.as_str(),
                "verified realization requires a current observation",
                true,
            ));
        }
        if realization_map
            .insert(realization.capability, realization)
            .is_some()
        {
            return Err(ConfigurationError::new(
                ErrorCode::ObservationInvalid,
                realization.capability.as_str(),
                "capability realization appears more than once",
                true,
            ));
        }
    }

    let mut decisions = Vec::with_capacity(plan.requested.capability_records.len());
    let mut expansions = BTreeSet::new();
    for record in &plan.requested.capability_records {
        let requested = record.requested.decision.is_grant();
        let effective = record.effective.decision.is_grant();
        let realization = realization_map.get(&record.path).copied();
        let realized = realization.map_or(RealizedState::Unknown, |value| value.realized);
        let verified = realization.map_or(VerifiedState::Unverifiable, |value| value.verified);
        if !effective && realized == RealizedState::Granted {
            return Err(ConfigurationError::capability(
                record.path.as_str(),
                "an effective denial cannot be reported as realized granted",
            ));
        }
        let mut residual = residual_authority(plan, record.path, effective, realized, verified);
        residual.sort();
        residual.dedup();
        expansions.extend(residual.iter().cloned());
        let mut observation_id_digests: Vec<_> = realization
            .into_iter()
            .flat_map(|value| &value.observation_ids)
            .map(|id| Digest::of_text(id))
            .collect();
        observation_id_digests.sort();
        observation_id_digests.dedup();
        decisions.push(CapabilityDecisionReport {
            capability: record.path,
            requested,
            effective,
            realized,
            verified,
            residual,
            source_provenance: record.source_provenance.clone(),
            suppressing_ancestor_provenance: record.suppressing_ancestor_provenance.clone(),
            observation_id_digests,
            reason: policy_reason(record, realization),
            redacted: true,
        });
    }

    let report = PolicyReport {
        plan_fingerprint: plan.fingerprint.clone(),
        generated_at,
        decisions,
        assurance_expansions: expansions.into_iter().collect(),
        redacted: true,
    };
    let value = serde_json::to_value(&report).map_err(|_| {
        ConfigurationError::schema("/policyReport", "policy report could not be serialized")
    })?;
    schema::validate_policy_report(&value)?;
    Ok(report)
}

fn policy_reason(
    record: &CapabilityPathAuthorityRecord,
    realization: Option<&CapabilityRealization>,
) -> PolicyReason {
    if record.suppressing_ancestor_provenance.is_some() {
        return PolicyReason::AncestorSuppressed;
    }
    if let Some(realization) = realization {
        return match realization.verified {
            VerifiedState::Verified => PolicyReason::RealizationMatched,
            VerifiedState::Failed => PolicyReason::RealizationMismatch,
            VerifiedState::Unverifiable => PolicyReason::ProviderUnverifiable,
            VerifiedState::NotApplicable => PolicyReason::NotApplicable,
        };
    }
    if record.configured.decision == AuthorityDecision::Absent
        || (record
            .source_provenance
            .iter()
            .all(|source| source.source_kind == SourceKind::Derived)
            && !record.requested.decision.is_grant())
    {
        PolicyReason::OmittedDefaultDeny
    } else if record.requested.decision.is_grant() {
        PolicyReason::ConfiguredAllow
    } else if record.requested.decision == AuthorityDecision::Deny
        || record.requested.decision == AuthorityDecision::Disabled
    {
        PolicyReason::ConfiguredDeny
    } else {
        PolicyReason::EvidenceMissing
    }
}

fn residual_authority(
    plan: &ResolvedPlan,
    capability: CapabilityPath,
    effective: bool,
    realized: RealizedState,
    verified: VerifiedState,
) -> Vec<ResidualAuthority> {
    let mut residual = Vec::new();
    if effective {
        let broad = if capability.0 == "capabilities.engines.host"
            && plan.engine_authority.host.effective_access == "raw"
        {
            Some((
                ResidualAuthorityKind::HostEngine,
                ResidualPublicCode::ConfiguredHostEngine,
                PlanScope::Engine,
                ResidualReason::OuterBoundaryExpanded,
            ))
        } else if capability.0 == "capabilities.engines.private" {
            Some((
                ResidualAuthorityKind::PrivateEngine,
                ResidualPublicCode::ConfiguredPrivateEngine,
                PlanScope::Engine,
                ResidualReason::ExplicitBroadGrant,
            ))
        } else if capability.0.starts_with("capabilities.privilege.runtime.") {
            Some((
                ResidualAuthorityKind::Privilege,
                ResidualPublicCode::ConfiguredPrivilege,
                PlanScope::Backend,
                ResidualReason::ExplicitBroadGrant,
            ))
        } else if capability.0.starts_with("capabilities.devices") {
            Some((
                ResidualAuthorityKind::Device,
                ResidualPublicCode::ConfiguredDevice,
                PlanScope::Backend,
                ResidualReason::ExplicitBroadGrant,
            ))
        } else if capability.0.starts_with("capabilities.network") && is_leaf(capability) {
            Some((
                ResidualAuthorityKind::Network,
                ResidualPublicCode::ConfiguredNetworkRoute,
                PlanScope::Network,
                ResidualReason::ExplicitBroadGrant,
            ))
        } else if capability.0 == "capabilities.kubernetesIdentity" {
            Some((
                ResidualAuthorityKind::KubernetesIdentity,
                ResidualPublicCode::ConfiguredKubernetesIdentity,
                PlanScope::Backend,
                ResidualReason::ExplicitBroadGrant,
            ))
        } else if capability.0.starts_with("capabilities.sharing") && is_leaf(capability) {
            Some((
                sharing_kind(capability),
                ResidualPublicCode::ConfiguredSharingGrant,
                PlanScope::Backend,
                ResidualReason::ExplicitBroadGrant,
            ))
        } else if capability.0.starts_with("capabilities.hostInputs") && is_leaf(capability) {
            Some((
                ResidualAuthorityKind::HostInput,
                ResidualPublicCode::ProviderRuntime,
                PlanScope::RuntimeOverlay,
                ResidualReason::ExplicitBroadGrant,
            ))
        } else if capability.0.starts_with("capabilities.credentials") && is_leaf(capability) {
            Some((
                ResidualAuthorityKind::Credential,
                ResidualPublicCode::ProviderRuntime,
                PlanScope::Credentials,
                ResidualReason::ExplicitBroadGrant,
            ))
        } else {
            None
        };
        if let Some((authority_kind, code, scope, reason)) = broad {
            residual.push(ResidualAuthority {
                scope,
                authority_kind,
                source: ResidualAuthoritySource::Public { code },
                reason,
                redacted: true,
            });
        }
    }
    if verified == VerifiedState::Unverifiable && is_leaf(capability) {
        residual.push(ResidualAuthority {
            scope: scope_for_path(capability),
            authority_kind: ResidualAuthorityKind::ProviderMechanism,
            source: ResidualAuthoritySource::Public {
                code: ResidualPublicCode::ProviderRuntime,
            },
            reason: ResidualReason::EnforcementUnverifiable,
            redacted: true,
        });
    } else if realized == RealizedState::Partial {
        residual.push(ResidualAuthority {
            scope: scope_for_path(capability),
            authority_kind: ResidualAuthorityKind::ProviderMechanism,
            source: ResidualAuthoritySource::Public {
                code: ResidualPublicCode::ProviderRuntime,
            },
            reason: ResidualReason::RealizationPartial,
            redacted: true,
        });
    }
    residual
}

fn sharing_kind(capability: CapabilityPath) -> ResidualAuthorityKind {
    if capability.0.ends_with("buildCacheImports") {
        ResidualAuthorityKind::BuildCacheImport
    } else if capability.0.ends_with("serviceNetworks") {
        ResidualAuthorityKind::ServiceNetwork
    } else {
        ResidualAuthorityKind::SharedCache
    }
}

fn scope_for_path(capability: CapabilityPath) -> PlanScope {
    let component = DESCRIPTORS
        .iter()
        .find(|descriptor| descriptor.path == capability)
        .map_or(RecordComponent::Configuration, |descriptor| {
            descriptor.component
        });
    scope_for_component(component)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn fixture() -> ConfigurationDocument {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/configuration/valid/minimal.yaml");
        ConfigurationDocument::from_path(path).expect("minimal fixture is valid")
    }

    fn observations(configuration: &ConfigurationDocument) -> Vec<CapabilityObservation> {
        let drafts = resolve_capabilities(configuration).unwrap();
        DESCRIPTORS
            .iter()
            .filter(|descriptor| {
                (is_leaf(descriptor.path) || descriptor.path.0 == "capabilities.engines.private")
                    && !matches!(
                        descriptor.component,
                        RecordComponent::Configuration
                            | RecordComponent::Workspace
                            | RecordComponent::Codex
                    )
            })
            .map(|descriptor| CapabilityObservation {
                observation_id: format!("obs-{}", descriptor.path.as_str().replace('.', "-")),
                capability: descriptor.path.as_str().to_owned(),
                parameter_digest: draft(&drafts, descriptor.path.as_str())
                    .parameter_digest
                    .clone(),
                support: ObservationSupport::Supported,
                consistency: ObservationConsistency::Consistent,
                mechanism: "typed-fixture".to_owned(),
                observed_at: "2026-08-22T00:00:00Z".to_owned(),
                valid_until: "2026-08-22T01:00:00Z".to_owned(),
                evidence_digest: Digest::of_text(descriptor.path.as_str()),
            })
            .collect()
    }

    fn compile(configuration: &ConfigurationDocument) -> ResolvedPlan {
        let selector = OperationalSelector::policy_for_project(configuration.project_id())
            .expect("selector is valid");
        let backend = BackendCapabilityInput::new(
            ProviderKind::Docker,
            "1.0.0",
            "2026-08-22T00:00:00Z",
            "2026-08-22T01:00:00Z",
            observations(configuration),
        )
        .expect("observations are valid");
        compile_resolved_plan(
            configuration,
            &CompilationInputs {
                selector: &selector,
                backend: &backend,
                kubernetes_targets_backend: None,
                target_claims: &[],
                reserved_target_claims: &[],
                observed_now: "2026-08-22T00:30:00Z",
                host_engine_mediation: None,
                git_context_resolutions: &[],
                owner_command_bindings: &[],
                owner_command_consents: &[],
            },
        )
        .expect("plan compiles")
    }

    fn compile_with_target(target: &str) -> ResolvedPlan {
        let configuration = fixture();
        let selector = OperationalSelector::policy_for_project(configuration.project_id()).unwrap();
        let backend = BackendCapabilityInput::new(
            ProviderKind::Docker,
            CONTRACT_VERSION,
            "2026-08-22T00:00:00Z",
            "2026-08-22T01:00:00Z",
            observations(&configuration),
        )
        .unwrap();
        let claims = [TargetClaim {
            claim_id: "workspace-root".to_owned(),
            owner_module: "workspace".to_owned(),
            target_kind: super::super::TargetKind::Path,
            normalized_target: target.to_owned(),
            access: super::super::TargetAccess::ReadWrite,
            case_mode: Some(super::super::CaseMode::Insensitive),
        }];
        compile_resolved_plan(
            &configuration,
            &CompilationInputs {
                selector: &selector,
                backend: &backend,
                kubernetes_targets_backend: None,
                target_claims: &claims,
                reserved_target_claims: &[],
                observed_now: "2026-08-22T00:30:00Z",
                host_engine_mediation: None,
                git_context_resolutions: &[],
                owner_command_bindings: &[],
                owner_command_consents: &[],
            },
        )
        .unwrap()
    }

    fn fixture_value() -> Value {
        serde_json::from_slice(&fixture().canonical_bytes().unwrap()).unwrap()
    }

    fn configuration_with_network_destination(destination: &str) -> ConfigurationDocument {
        let mut value = fixture_value();
        value["capabilities"]["network"] = json!({
            "enabled": true,
            "dns": {"enabled": false, "servers": []},
            "egress": {
                "enabled": true,
                "default": "deny",
                "routes": [{
                    "id": "api",
                    "destination": {"kind": "dns-name", "value": destination},
                    "protocols": ["tcp"],
                    "ports": [443]
                }]
            },
            "ingress": {"enabled": false, "publications": []}
        });
        ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap()).unwrap()
    }

    fn configuration_with_mediated_engine() -> ConfigurationDocument {
        let mut value = fixture_value();
        value["capabilities"]["engines"]["host"] = json!({
            "access": "mediated",
            "endpoint": {
                "kind": "managed-proxy",
                "provider": {"kind": "provider", "id": "spacesuit-engine-mediator"}
            }
        });
        ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap()).unwrap()
    }

    fn configuration_with_git_context() -> ConfigurationDocument {
        let mut value = fixture_value();
        value["capabilities"]["hostInputs"] = json!({
            "enabled": true,
            "contexts": {
                "enabled": true,
                "items": [{
                    "id": "owner-skills",
                    "kind": "git-skills",
                    "remoteUrl": "https://github.com/example/owner-context.git",
                    "exactRef": {"kind": "branch", "value": "main"},
                    "target": {"base": "environment-home", "path": ".codex/skills"},
                    "includes": ["skills/**"],
                    "excludes": [],
                    "precedence": 100,
                    "localOverlays": [],
                    "authoritySource": "host-owner-configuration-only",
                    "cacheMode": "immutable-by-commit-and-content-digest",
                    "driftPolicy": "fail-closed",
                    "refresh": "create"
                }]
            }
        });
        ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap()).unwrap()
    }

    fn configuration_with_command_secret() -> ConfigurationDocument {
        let mut value = fixture_value();
        value["capabilities"]["credentials"] = json!({
            "enabled": true,
            "secrets": {
                "enabled": true,
                "items": [{
                    "id": "owner-token",
                    "source": {
                        "kind": "command",
                        "ownerCommandId": "owner.token-provider",
                        "executionBoundary": "host-controller-only",
                        "commandAuthority": "owner-configured-host-only",
                        "consent": "required-at-plan-acceptance",
                        "timeoutMilliseconds": 5000,
                        "stdoutMaxBytes": 4096,
                        "stdoutPolicy": "bounded-secret-value-only",
                        "stdoutTransform": "none",
                        "stderrPolicy": "discard-without-capture",
                        "exitPolicy": "zero-only",
                        "invocationLifecycle": "one-time"
                    },
                    "target": {"channel": "runtime-secret-environment", "name": "OWNER_TOKEN"},
                    "lifetime": "operation",
                    "refresh": "never"
                }]
            }
        });
        ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap()).unwrap()
    }

    fn plan_inputs(
        configuration: &ConfigurationDocument,
    ) -> (OperationalSelector, BackendCapabilityInput) {
        let selector = OperationalSelector::policy_for_project(configuration.project_id()).unwrap();
        let backend = BackendCapabilityInput::new(
            ProviderKind::Docker,
            "1.0.0",
            "2026-08-22T00:00:00Z",
            "2026-08-22T01:00:00Z",
            observations(configuration),
        )
        .unwrap();
        (selector, backend)
    }

    fn compile_with_backend(
        configuration: &ConfigurationDocument,
        selector: &OperationalSelector,
        backend: &BackendCapabilityInput,
    ) -> Result<ResolvedPlan, ConfigurationError> {
        compile_resolved_plan(
            configuration,
            &CompilationInputs {
                selector,
                backend,
                kubernetes_targets_backend: None,
                target_claims: &[],
                reserved_target_claims: &[],
                observed_now: "2026-08-22T00:30:00Z",
                host_engine_mediation: None,
                git_context_resolutions: &[],
                owner_command_bindings: &[],
                owner_command_consents: &[],
            },
        )
    }

    #[test]
    fn active_git_context_requires_and_binds_exact_resolution() {
        let configuration = configuration_with_git_context();
        let (selector, backend) = plan_inputs(&configuration);
        let missing = compile_resolved_plan(
            &configuration,
            &CompilationInputs {
                selector: &selector,
                backend: &backend,
                kubernetes_targets_backend: None,
                target_claims: &[],
                reserved_target_claims: &[],
                observed_now: "2026-08-22T00:30:00Z",
                host_engine_mediation: None,
                git_context_resolutions: &[],
                owner_command_bindings: &[],
                owner_command_consents: &[],
            },
        )
        .expect_err("active Git context must fail without exact resolution");
        assert_eq!(missing.code, ErrorCode::DiscoveryUnavailable);

        let resolution = GitContextResolution::new(
            "owner-skills",
            "https://github.com/example/owner-context.git",
            "branch",
            "main",
            "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
            Digest::of_text("selected-context-content"),
            vec![],
        )
        .unwrap();
        let plan = compile_resolved_plan(
            &configuration,
            &CompilationInputs {
                selector: &selector,
                backend: &backend,
                kubernetes_targets_backend: None,
                target_claims: &[],
                reserved_target_claims: &[],
                observed_now: "2026-08-22T00:30:00Z",
                host_engine_mediation: None,
                git_context_resolutions: std::slice::from_ref(&resolution),
                owner_command_bindings: &[],
                owner_command_consents: &[],
            },
        )
        .expect("exact Git resolution compiles");
        let public = String::from_utf8(plan.canonical_bytes().unwrap()).unwrap();
        assert!(!public.contains("github.com/example"));
        assert!(!public.contains("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"));
        assert!(!public.contains("owner-skills"));
    }

    #[test]
    fn owner_command_requires_matching_one_use_consent_and_stays_private() {
        let configuration = configuration_with_command_secret();
        let (selector, backend) = plan_inputs(&configuration);
        let binding = OwnerCommandBinding::new(
            "owner-token",
            "owner.token-provider",
            vec![
                "C:\\Owner Private\\token-provider.exe".to_owned(),
                "SECRET-ARG-SENTINEL".to_owned(),
            ],
        )
        .unwrap();
        let pending_inputs = CompilationInputs {
            selector: &selector,
            backend: &backend,
            kubernetes_targets_backend: None,
            target_claims: &[],
            reserved_target_claims: &[],
            observed_now: "2026-08-22T00:30:00Z",
            host_engine_mediation: None,
            git_context_resolutions: &[],
            owner_command_bindings: std::slice::from_ref(&binding),
            owner_command_consents: &[],
        };
        let preview = prepare_plan_acceptance(&configuration, &pending_inputs).unwrap();
        assert_eq!(preview.commands().len(), 1);
        assert_eq!(
            preview.commands()[0].argv(),
            [
                "C:\\Owner Private\\token-provider.exe",
                "SECRET-ARG-SENTINEL"
            ]
        );
        let missing = compile_resolved_plan(&configuration, &pending_inputs)
            .expect_err("missing consent must fail closed");
        assert_eq!(missing.code, ErrorCode::SecretCommandUnauthorized);

        let consent = OwnerCommandConsent::accepted(
            "consent-1",
            preview.plan_id(),
            preview.commands()[0].command_digest().clone(),
            "2026-08-22T00:15:00Z",
        );
        let accepted_inputs = CompilationInputs {
            owner_command_consents: std::slice::from_ref(&consent),
            ..pending_inputs
        };
        let plan = compile_resolved_plan(&configuration, &accepted_inputs)
            .expect("exact one-use consent compiles");
        let public = String::from_utf8(plan.canonical_bytes().unwrap()).unwrap();
        assert!(!public.contains("token-provider"));
        assert!(!public.contains("SECRET-ARG-SENTINEL"));
        assert!(!public.contains("consent-1"));

        let replay = consent.clone().replayed();
        let replay_inputs = CompilationInputs {
            owner_command_consents: std::slice::from_ref(&replay),
            ..accepted_inputs
        };
        let error = compile_resolved_plan(&configuration, &replay_inputs)
            .expect_err("replayed consent must fail closed");
        assert_eq!(error.code, ErrorCode::SecretCommandUnauthorized);
    }

    fn strict_fixture() -> ConfigurationDocument {
        let source = include_str!("../../../../tests/fixtures/configuration/valid/minimal.yaml");
        let source = source.replace("\r\n", "\n").replace(
            "  engines:\n    enabled: true\n    host:\n      access: raw\n      endpoint:\n        kind: selected-backend",
            "  engines:\n    enabled: false\n    host:\n      access: deny",
        );
        ConfigurationDocument::from_yaml_bytes(source.as_bytes()).expect("strict fixture is valid")
    }

    #[test]
    fn equal_inputs_compile_to_equal_redacted_plans() {
        let configuration = fixture();
        let selector = OperationalSelector::policy_for_project(configuration.project_id())
            .expect("selector is valid");
        let backend = BackendCapabilityInput::new(
            ProviderKind::Docker,
            "1.0.0",
            "2026-08-22T00:00:00Z",
            "2026-08-22T01:00:00Z",
            observations(&configuration),
        )
        .expect("observations are valid");
        let inputs = CompilationInputs {
            selector: &selector,
            backend: &backend,
            kubernetes_targets_backend: None,
            target_claims: &[],
            reserved_target_claims: &[],
            observed_now: "2026-08-22T00:30:00Z",
            host_engine_mediation: None,
            git_context_resolutions: &[],
            owner_command_bindings: &[],
            owner_command_consents: &[],
        };
        let first = compile_resolved_plan(&configuration, &inputs).expect("plan compiles");
        let second = compile_resolved_plan(&configuration, &inputs).expect("plan compiles");
        assert_eq!(first, second);
        assert_eq!(
            first.canonical_bytes().unwrap(),
            second.canonical_bytes().unwrap()
        );
        let serialized = String::from_utf8(first.canonical_bytes().unwrap()).unwrap();
        assert!(!serialized.contains("C:\\"));
        assert!(!serialized.contains("/Users/"));
    }

    #[test]
    fn component_plan_seam_exposes_every_closed_binding() {
        let plan = compile(&fixture());
        let components: Vec<_> = plan
            .component_plans()
            .into_iter()
            .map(ComponentPlan::component)
            .collect();
        assert_eq!(
            components,
            [
                "workspace",
                "projections",
                "codex",
                "environment",
                "network",
                "kubernetes-targets",
                "backend",
                "radio",
            ]
        );
        let backend = plan.component_plan(ComponentKind::Backend);
        assert_eq!(backend.interface_id(), "IFC-BACKEND-DOCKER-PROVIDER-001");
        assert_eq!(backend.contract_version(), CONTRACT_VERSION);
        assert_eq!(plan.contract_version(), CONTRACT_VERSION);
    }

    #[test]
    fn usable_project_descriptors_are_bound_to_their_owning_component() {
        let baseline = compile(&fixture());

        let mut workspace_value = fixture_value();
        workspace_value["workspace"] = json!({
            "mode": "remote",
            "repository": {
                "remote": {
                    "kind": "https",
                    "url": "https://example.test/owner/project.git"
                }
            },
            "ref": {"kind": "branch", "value": "main"},
            "submodules": true,
            "lfs": true
        });
        let workspace = compile(
            &ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&workspace_value).unwrap())
                .unwrap(),
        );
        assert_ne!(
            baseline
                .component_plan(ComponentKind::Workspace)
                .plan_digest(),
            workspace
                .component_plan(ComponentKind::Workspace)
                .plan_digest()
        );
        assert_eq!(
            baseline
                .component_plan(ComponentKind::Projections)
                .plan_digest(),
            workspace
                .component_plan(ComponentKind::Projections)
                .plan_digest()
        );

        let mut environment_value = fixture_value();
        environment_value["environment"]["image"] = json!({
            "kind": "build",
            "context": {"base": "workspace", "path": "."},
            "dockerfile": "Dockerfile",
            "platforms": ["linux/amd64", "linux/arm64"],
            "cache": {"mode": "disabled"},
            "secrets": [],
            "ssh": [],
            "resources": {
                "cpuMilli": 2000,
                "memoryBytes": 4294967296_u64,
                "processLimit": 1024,
                "storageBytes": 21474836480_u64
            },
            "verification": {"sbom": true, "provenance": true, "vulnerabilityScan": true}
        });
        environment_value["environment"]["tools"] = json!([{
            "id": "rust",
            "kind": "compiler",
            "version": "stable",
            "check": ["rustc", "--version"]
        }]);
        let environment = compile(
            &ConfigurationDocument::from_yaml_bytes(
                &serde_json::to_vec(&environment_value).unwrap(),
            )
            .unwrap(),
        );
        assert_ne!(
            baseline
                .component_plan(ComponentKind::Environment)
                .plan_digest(),
            environment
                .component_plan(ComponentKind::Environment)
                .plan_digest()
        );
        assert_eq!(
            baseline
                .component_plan(ComponentKind::Workspace)
                .plan_digest(),
            environment
                .component_plan(ComponentKind::Workspace)
                .plan_digest()
        );

        let mut projection_value = fixture_value();
        projection_value["capabilities"]["hostInputs"] = json!({
            "enabled": true,
            "liveReadWrite": {
                "enabled": true,
                "items": [{
                    "id": "project-source",
                    "source": {"base": "project", "path": "src"},
                    "target": {"base": "workspace", "path": "src"},
                    "access": "read-write"
                }]
            }
        });
        let projections = compile(
            &ConfigurationDocument::from_yaml_bytes(
                &serde_json::to_vec(&projection_value).unwrap(),
            )
            .unwrap(),
        );
        assert_ne!(
            baseline
                .component_plan(ComponentKind::Projections)
                .plan_digest(),
            projections
                .component_plan(ComponentKind::Projections)
                .plan_digest()
        );
        assert!(
            projections
                .component_plan(ComponentKind::Projections)
                .capability_paths()
                .contains(&path("capabilities.hostInputs.liveReadWrite"))
        );
        assert_eq!(
            baseline.component_plan(ComponentKind::Codex).plan_digest(),
            projections
                .component_plan(ComponentKind::Codex)
                .plan_digest()
        );

        let mut codex_value = fixture_value();
        codex_value["codex"]["configuration"] = json!({
            "approval_policy": "never",
            "sandbox_mode": "danger-full-access",
            "model_reasoning_effort": "high"
        });
        let codex = compile(
            &ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&codex_value).unwrap())
                .unwrap(),
        );
        assert_ne!(
            baseline.component_plan(ComponentKind::Codex).plan_digest(),
            codex.component_plan(ComponentKind::Codex).plan_digest()
        );
        assert_eq!(
            baseline
                .component_plan(ComponentKind::Projections)
                .plan_digest(),
            codex
                .component_plan(ComponentKind::Projections)
                .plan_digest()
        );
    }

    #[test]
    fn suppressed_capabilities_require_no_backend_observation() {
        let source = include_str!("../../../../tests/fixtures/configuration/valid/minimal.yaml")
            .replace("\r\n", "\n")
            .replace(
                "engines:\n    enabled: true",
                "engines:\n    enabled: false",
            );
        let configuration = ConfigurationDocument::from_yaml_bytes(source.as_bytes()).unwrap();
        let selector = OperationalSelector::policy_for_project(configuration.project_id()).unwrap();
        let facts = observations(&configuration)
            .into_iter()
            .filter(|fact| !fact.capability.starts_with("capabilities.engines."))
            .collect();
        let backend = BackendCapabilityInput::new(
            ProviderKind::Docker,
            CONTRACT_VERSION,
            "2026-08-22T00:00:00Z",
            "2026-08-22T01:00:00Z",
            facts,
        )
        .unwrap();
        compile_with_backend(&configuration, &selector, &backend)
            .expect("suppressed engine descendants require no provider access");
    }

    #[test]
    fn disabled_radio_requires_no_docker_observation() {
        let mut value = fixture_value();
        value["capabilities"]["radio"] = json!({"enabled": false});
        let configuration =
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap()).unwrap();
        let selector = OperationalSelector::policy_for_project(configuration.project_id()).unwrap();
        let facts = observations(&configuration)
            .into_iter()
            .filter(|fact| fact.capability != "capabilities.radio")
            .collect();
        let backend = BackendCapabilityInput::new(
            ProviderKind::Docker,
            CONTRACT_VERSION,
            "2026-08-22T00:00:00Z",
            "2026-08-22T01:00:00Z",
            facts,
        )
        .unwrap();
        compile_with_backend(&configuration, &selector, &backend)
            .expect("disabled Radio has no Docker-provider dependency");
    }

    #[test]
    fn exact_provider_mechanism_is_a_plan_fingerprint_input() {
        let configuration = fixture();
        let selector = OperationalSelector::policy_for_project(configuration.project_id()).unwrap();
        let first_backend = BackendCapabilityInput::new(
            ProviderKind::Docker,
            CONTRACT_VERSION,
            "2026-08-22T00:00:00Z",
            "2026-08-22T01:00:00Z",
            observations(&configuration),
        )
        .unwrap();
        let mut changed_facts = observations(&configuration);
        let host = changed_facts
            .iter_mut()
            .find(|fact| fact.capability == "capabilities.engines.host")
            .unwrap();
        host.mechanism = "different-exact-mechanism".to_owned();
        host.evidence_digest = Digest::of_text("different-exact-mechanism");
        let second_backend = BackendCapabilityInput::new(
            ProviderKind::Docker,
            CONTRACT_VERSION,
            "2026-08-22T00:00:00Z",
            "2026-08-22T01:00:00Z",
            changed_facts,
        )
        .unwrap();
        let first = compile_with_backend(&configuration, &selector, &first_backend).unwrap();
        let second = compile_with_backend(&configuration, &selector, &second_backend).unwrap();
        assert_ne!(first.fingerprint(), second.fingerprint());
    }

    #[test]
    fn provider_observation_for_different_parameters_is_rejected() {
        let configuration = fixture();
        let selector = OperationalSelector::policy_for_project(configuration.project_id()).unwrap();
        let mut facts = observations(&configuration);
        let host = facts
            .iter_mut()
            .find(|fact| fact.capability == "capabilities.engines.host")
            .unwrap();
        host.parameter_digest = Digest::of_text("different-request-parameters");
        let backend = BackendCapabilityInput::new(
            ProviderKind::Docker,
            CONTRACT_VERSION,
            "2026-08-22T00:00:00Z",
            "2026-08-22T01:00:00Z",
            facts,
        )
        .unwrap();
        let error = compile_with_backend(&configuration, &selector, &backend)
            .expect_err("an observation for another request must not authorize this plan");
        assert_eq!(error.code, ErrorCode::ObservationInvalid);
    }

    #[test]
    fn unsupported_provider_contract_is_rejected() {
        let configuration = fixture();
        let selector = OperationalSelector::policy_for_project(configuration.project_id()).unwrap();
        let backend = BackendCapabilityInput::new(
            ProviderKind::Docker,
            "2.0.0",
            "2026-08-22T00:00:00Z",
            "2026-08-22T01:00:00Z",
            observations(&configuration),
        )
        .unwrap();
        let error = compile_with_backend(&configuration, &selector, &backend)
            .expect_err("unsupported provider contract must fail");
        assert_eq!(error.code, ErrorCode::ObservationInvalid);
    }

    #[test]
    fn primary_environment_rejects_provider_substitution() {
        let configuration = fixture();
        let selector = OperationalSelector::policy_for_project(configuration.project_id()).unwrap();
        let backend = BackendCapabilityInput::new(
            ProviderKind::KubernetesTargets,
            CONTRACT_VERSION,
            "2026-08-22T00:00:00Z",
            "2026-08-22T01:00:00Z",
            observations(&configuration),
        )
        .unwrap();
        let error = compile_with_backend(&configuration, &selector, &backend)
            .expect_err("the primary Docker provider cannot be substituted");
        assert_eq!(error.code, ErrorCode::BackendUnsupported);
    }

    #[test]
    fn active_kubernetes_identity_requires_its_own_provider_observation() {
        let mut value = fixture_value();
        value["capabilities"]["kubernetesIdentity"] = json!({
            "enabled": true,
            "contexts": []
        });
        let configuration =
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap()).unwrap();
        let (selector, docker) = plan_inputs(&configuration);
        let missing = compile_with_backend(&configuration, &selector, &docker)
            .expect_err("Docker observations cannot stand in for Kubernetes-target observations");
        assert_eq!(missing.code, ErrorCode::ObservationInvalid);

        let kubernetes = BackendCapabilityInput::new(
            ProviderKind::KubernetesTargets,
            CONTRACT_VERSION,
            "2026-08-22T00:00:00Z",
            "2026-08-22T01:00:00Z",
            observations(&configuration),
        )
        .unwrap();
        let first = compile_resolved_plan(
            &configuration,
            &CompilationInputs {
                selector: &selector,
                backend: &docker,
                kubernetes_targets_backend: Some(&kubernetes),
                target_claims: &[],
                reserved_target_claims: &[],
                observed_now: "2026-08-22T00:30:00Z",
                host_engine_mediation: None,
                git_context_resolutions: &[],
                owner_command_bindings: &[],
                owner_command_consents: &[],
            },
        )
        .expect("the separately typed provider observation satisfies the active capability");

        let record = first
            .requested
            .capability_records
            .iter()
            .find(|record| record.path.as_str() == "capabilities.kubernetesIdentity")
            .unwrap();
        assert_eq!(record.component, RecordComponent::KubernetesTargets);
        assert_eq!(
            record.component_plan_digest,
            first.component_plans.kubernetes_targets.plan_digest
        );

        let mut changed_facts = observations(&configuration);
        let identity = changed_facts
            .iter_mut()
            .find(|fact| fact.capability == "capabilities.kubernetesIdentity")
            .unwrap();
        identity.mechanism = "different-kubernetes-mechanism".to_owned();
        identity.evidence_digest = Digest::of_text("different-kubernetes-mechanism");
        let changed_kubernetes = BackendCapabilityInput::new(
            ProviderKind::KubernetesTargets,
            CONTRACT_VERSION,
            "2026-08-22T00:00:00Z",
            "2026-08-22T01:00:00Z",
            changed_facts,
        )
        .unwrap();
        let second = compile_resolved_plan(
            &configuration,
            &CompilationInputs {
                selector: &selector,
                backend: &docker,
                kubernetes_targets_backend: Some(&changed_kubernetes),
                target_claims: &[],
                reserved_target_claims: &[],
                observed_now: "2026-08-22T00:30:00Z",
                host_engine_mediation: None,
                git_context_resolutions: &[],
                owner_command_bindings: &[],
                owner_command_consents: &[],
            },
        )
        .unwrap();
        assert_ne!(
            first.component_plans.kubernetes_targets.plan_digest,
            second.component_plans.kubernetes_targets.plan_digest
        );
        assert_eq!(
            first.component_plans.backend.plan_digest,
            second.component_plans.backend.plan_digest
        );
    }

    #[test]
    fn omitted_runtime_configuration_materializes_the_restrictive_baseline() {
        let mut value = fixture_value();
        value["capabilities"]["privilege"] = json!({
            "enabled": true,
            "mode": "direct-root"
        });
        let configuration =
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap()).unwrap();
        let plan = compile(&configuration);
        let decision = |path: &str| {
            plan.requested
                .capability_records
                .iter()
                .find(|record| record.path.as_str() == path)
                .map(|record| record.effective.decision)
                .unwrap()
        };
        assert_eq!(
            decision("capabilities.privilege.runtime"),
            AuthorityDecision::Enabled
        );
        assert_eq!(
            decision("capabilities.privilege.runtime.debugging"),
            AuthorityDecision::Enabled
        );
        for path in [
            "capabilities.privilege.runtime.privileged",
            "capabilities.privilege.runtime.noNewPrivileges",
            "capabilities.privilege.runtime.linuxCapabilities",
            "capabilities.privilege.runtime.seccomp",
            "capabilities.privilege.runtime.userNamespace",
            "capabilities.privilege.runtime.hostNamespaces",
            "capabilities.privilege.runtime.debugging.sysPtrace",
        ] {
            assert_eq!(decision(path), AuthorityDecision::Deny, "{path}");
        }

        let report = plan.policy_report("2026-08-22T00:30:00Z", &[]).unwrap();
        let privileged = report
            .decisions
            .iter()
            .find(|record| {
                record.capability.as_str() == "capabilities.privilege.runtime.privileged"
            })
            .unwrap();
        assert_eq!(privileged.reason, PolicyReason::OmittedDefaultDeny);
    }

    #[test]
    fn stale_observations_fail_before_plan_emission() {
        let configuration = fixture();
        let selector = OperationalSelector::policy_for_project(configuration.project_id()).unwrap();
        let backend = BackendCapabilityInput::new(
            ProviderKind::Docker,
            "1.0.0",
            "2026-08-22T00:00:00Z",
            "2026-08-22T01:00:00Z",
            observations(&configuration),
        )
        .unwrap();
        let error = compile_resolved_plan(
            &configuration,
            &CompilationInputs {
                selector: &selector,
                backend: &backend,
                kubernetes_targets_backend: None,
                target_claims: &[],
                reserved_target_claims: &[],
                observed_now: "2026-08-22T02:00:00Z",
                host_engine_mediation: None,
                git_context_resolutions: &[],
                owner_command_bindings: &[],
                owner_command_consents: &[],
            },
        )
        .expect_err("stale observations must fail");
        assert_eq!(error.code, ErrorCode::ObservationInvalid);
    }

    #[test]
    fn plan_diff_marks_removed_raw_engine_authority_stale() {
        let broad = compile(&fixture());
        let strict = compile(&strict_fixture());
        let diff = broad.diff(&strict).expect("plan diff is valid");
        let serialized = String::from_utf8(diff.canonical_bytes().unwrap()).unwrap();
        assert!(serialized.contains("capabilities.engines.host"));
        assert!(serialized.contains("\"required\":true"));
        assert!(!serialized.contains("selected-backend"));
    }

    #[test]
    fn plan_diff_marks_changed_grant_parameters_stale() {
        let before = compile(&configuration_with_network_destination("api.example.test"));
        let after = compile(&configuration_with_network_destination("new.example.test"));
        let diff = before.diff(&after).expect("plan diff is valid");
        let change = diff
            .changes
            .iter()
            .find(|change| {
                matches!(
                    &change.path,
                    RedactedPlanChangePath::Capability { path }
                        if path.as_str() == "capabilities.network.egress"
                )
            })
            .expect("the changed grant has a capability change");
        assert!(change.stale_grant_removal.required);
        assert_eq!(change.stale_grant_removal.state_before, GrantState::Granted);
    }

    #[test]
    fn plan_diff_marks_replaced_target_claim_stale() {
        let before = compile_with_target("C:\\work\\old");
        let after = compile_with_target("C:\\work\\new");
        let diff = before.diff(&after).expect("plan diff is valid");
        let change = diff
            .changes
            .iter()
            .find(|change| {
                matches!(
                    &change.path,
                    RedactedPlanChangePath::Digest { path_digest }
                        if path_digest == &Digest::of_text("targetClaims")
                )
            })
            .expect("the target-claim set changed");
        assert!(change.stale_grant_removal.required);
        assert_eq!(change.stale_grant_removal.state_before, GrantState::Granted);
    }

    #[test]
    fn policy_report_never_infers_unobserved_enforcement() {
        let plan = compile(&fixture());
        let report = plan
            .policy_report("2026-08-22T00:30:00Z", &[])
            .expect("policy report is valid");
        let serialized = String::from_utf8(report.canonical_bytes().unwrap()).unwrap();
        assert!(serialized.contains("unverifiable"));
        assert!(serialized.contains("configured-host-engine"));
        assert!(!serialized.contains("selected-backend"));
    }

    #[test]
    fn yaml_order_and_line_endings_do_not_change_the_plan() {
        let source = include_str!("../../../../tests/fixtures/configuration/valid/minimal.yaml")
            .replace("\r\n", "\n");
        let reordered = source.replace(
            "codex: {}\nworkspace:\n  mode: local-only",
            "workspace:\n  mode: local-only\ncodex: {}",
        );
        assert_ne!(source, reordered);
        let left = ConfigurationDocument::from_yaml_bytes(source.as_bytes()).unwrap();
        let right =
            ConfigurationDocument::from_yaml_bytes(reordered.replace('\n', "\r\n").as_bytes())
                .unwrap();
        assert_eq!(compile(&left), compile(&right));
    }

    #[test]
    fn an_authored_raw_descendant_is_suppressed_by_disabled_engines() {
        let source = include_str!("../../../../tests/fixtures/configuration/valid/minimal.yaml")
            .replace("\r\n", "\n")
            .replace(
                "  engines:\n    enabled: true",
                "  engines:\n    enabled: false",
            );
        let configuration = ConfigurationDocument::from_yaml_bytes(source.as_bytes()).unwrap();
        let plan = compile(&configuration);
        assert_eq!(plan.engine_authority.host.requested_access, "raw");
        assert_eq!(plan.engine_authority.host.effective_access, "deny");
        assert!(plan.engine_authority.host.requested_endpoint.is_some());
        assert!(plan.engine_authority.host.effective_endpoint.is_none());
        assert!(
            plan.engine_authority
                .host
                .suppressing_ancestor_digest
                .is_some()
        );
    }

    #[test]
    fn host_private_endpoint_text_never_enters_the_public_plan() {
        let sentinel = "/Users/owner/SECRET-engine.sock";
        let source = include_str!("../../../../tests/fixtures/configuration/valid/minimal.yaml")
            .replace("\r\n", "\n")
        .replace(
            "      endpoint:\n        kind: selected-backend",
            &format!(
                "      endpoint:\n        kind: unix-socket\n        path:\n          base: absolute\n          path: {sentinel}"
            ),
        );
        let configuration = ConfigurationDocument::from_yaml_bytes(source.as_bytes()).unwrap();
        let serialized =
            String::from_utf8(compile(&configuration).canonical_bytes().unwrap()).unwrap();
        assert!(!serialized.contains(sentinel));
        assert!(serialized.contains("unix-socket"));
    }

    #[test]
    fn mediated_engine_binds_and_redacts_exact_evidence_identity() {
        let configuration = configuration_with_mediated_engine();
        let (selector, backend) = plan_inputs(&configuration);
        let evidence_sentinel = "C:\\owner-private\\mediation-evidence.json";
        let mediation = HostEngineMediation::verified(
            "spacesuit-engine-mediator",
            Digest::of_text("closed-mediation-policy"),
            evidence_sentinel,
        );
        let plan = compile_resolved_plan(
            &configuration,
            &CompilationInputs {
                selector: &selector,
                backend: &backend,
                kubernetes_targets_backend: None,
                target_claims: &[],
                reserved_target_claims: &[],
                observed_now: "2026-08-22T00:30:00Z",
                host_engine_mediation: Some(&mediation),
                git_context_resolutions: &[],
                owner_command_bindings: &[],
                owner_command_consents: &[],
            },
        )
        .unwrap();
        let serialized = String::from_utf8(plan.canonical_bytes().unwrap()).unwrap();
        assert!(!serialized.contains(evidence_sentinel));
        assert!(!serialized.contains("spacesuit-engine-mediator"));
        assert!(serialized.contains(Digest::of_text(evidence_sentinel).as_str()));

        let wrong_provider = HostEngineMediation::verified(
            "another-provider",
            Digest::of_text("closed-mediation-policy"),
            "evidence",
        );
        let error = compile_resolved_plan(
            &configuration,
            &CompilationInputs {
                selector: &selector,
                backend: &backend,
                kubernetes_targets_backend: None,
                target_claims: &[],
                reserved_target_claims: &[],
                observed_now: "2026-08-22T00:30:00Z",
                host_engine_mediation: Some(&wrong_provider),
                git_context_resolutions: &[],
                owner_command_bindings: &[],
                owner_command_consents: &[],
            },
        )
        .expect_err("mediation evidence from another provider must fail");
        assert_eq!(error.code, ErrorCode::ObservationInvalid);
    }

    #[test]
    fn unsupported_provider_decision_fails_closed() {
        let configuration = fixture();
        let selector = OperationalSelector::policy_for_project(configuration.project_id()).unwrap();
        let mut facts = observations(&configuration);
        let host = facts
            .iter_mut()
            .find(|fact| fact.capability == "capabilities.engines.host")
            .unwrap();
        host.support = ObservationSupport::Unsupported;
        let backend = BackendCapabilityInput::new(
            ProviderKind::Docker,
            "1.0.0",
            "2026-08-22T00:00:00Z",
            "2026-08-22T01:00:00Z",
            facts,
        )
        .unwrap();
        let error = compile_resolved_plan(
            &configuration,
            &CompilationInputs {
                selector: &selector,
                backend: &backend,
                kubernetes_targets_backend: None,
                target_claims: &[],
                reserved_target_claims: &[],
                observed_now: "2026-08-22T00:30:00Z",
                host_engine_mediation: None,
                git_context_resolutions: &[],
                owner_command_bindings: &[],
                owner_command_consents: &[],
            },
        )
        .expect_err("unsupported authority cannot compile");
        assert_eq!(error.code, ErrorCode::BackendUnsupported);
    }

    #[test]
    fn denied_capability_cannot_be_reported_granted() {
        let plan = compile(&strict_fixture());
        let realization = CapabilityRealization::new(
            plan.fingerprint().clone(),
            "capabilities.engines.host",
            RealizedState::Granted,
            VerifiedState::Failed,
            "2026-08-22T00:00:00Z",
            "2026-08-22T01:00:00Z",
            vec!["fixture-observation".to_owned()],
        )
        .unwrap();
        let error = plan
            .policy_report("2026-08-22T00:30:00Z", &[realization])
            .expect_err("effective denial cannot realize granted");
        assert_eq!(error.code, ErrorCode::CapabilityConflict);
    }

    #[test]
    fn realization_from_another_plan_is_rejected() {
        let plan = compile(&fixture());
        let realization = CapabilityRealization::new(
            Digest::of_text("another-plan"),
            "capabilities.engines.host",
            RealizedState::Granted,
            VerifiedState::Verified,
            "2026-08-22T00:00:00Z",
            "2026-08-22T01:00:00Z",
            vec!["fixture-observation".to_owned()],
        )
        .unwrap();
        let error = plan
            .policy_report("2026-08-22T00:30:00Z", &[realization])
            .expect_err("wrong-plan realization must fail");
        assert_eq!(error.code, ErrorCode::ObservationInvalid);
    }
}
