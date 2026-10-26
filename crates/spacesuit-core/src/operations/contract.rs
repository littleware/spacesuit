use std::{collections::BTreeSet, str::FromStr};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::{
    configuration::Digest,
    host_control::{AdmissionObservation, AdmissionSnapshot, HostControlError, Id, OwnershipProof},
};

pub const VERSION_REPORT_SCHEMA: &str = "spacesuit.version/v1";
pub const COMPATIBILITY_REPORT_SCHEMA: &str = "spacesuit.environment-compatibility/v1";
pub const ENVIRONMENT_STATE_SCHEMA: &str = "spacesuit.environment-state/v1";
pub const ENVIRONMENT_STATUS_SCHEMA: &str = "spacesuit.environment-status/v1";

#[must_use]
pub fn current_timestamp() -> String {
    Timestamp::now().to_string()
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TargetOs {
    Macos,
    Windows,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TargetArchitecture {
    Arm64,
    Amd64,
}

impl TargetArchitecture {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Arm64 => "arm64",
            Self::Amd64 => "amd64",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProductBuild {
    pub product_version: String,
    pub build_id: Id,
    pub source_revision: String,
    pub target_os: TargetOs,
    pub target_architecture: TargetArchitecture,
}

impl ProductBuild {
    pub fn new(
        product_version: impl Into<String>,
        build_id: impl Into<String>,
        source_revision: impl Into<String>,
        target_os: TargetOs,
        target_architecture: TargetArchitecture,
    ) -> Result<Self, HostControlError> {
        let value = Self {
            product_version: product_version.into(),
            build_id: Id::new(build_id)?,
            source_revision: source_revision.into(),
            target_os,
            target_architecture,
        };
        value.validate()?;
        Ok(value)
    }

    pub fn current() -> Result<Self, HostControlError> {
        let source_revision = option_env!("SPACESUIT_SOURCE_REVISION")
            .unwrap_or("0000000000000000000000000000000000000000");
        let build_id = option_env!("SPACESUIT_BUILD_ID").map_or_else(
            || {
                format!(
                    "dev-{}-{}",
                    env!("CARGO_PKG_VERSION"),
                    &source_revision[..12]
                )
            },
            str::to_owned,
        );
        Self::new(
            env!("CARGO_PKG_VERSION"),
            build_id,
            source_revision,
            current_os()?,
            current_architecture()?,
        )
    }

    pub fn validate(&self) -> Result<(), HostControlError> {
        if !is_semver(&self.product_version)
            || !is_revision(&self.source_revision)
            || self.build_id.as_str().is_empty()
        {
            return Err(HostControlError::invalid(
                "product build identity does not match the host-control contract",
            ));
        }
        Ok(())
    }
}

fn current_os() -> Result<TargetOs, HostControlError> {
    #[cfg(target_os = "macos")]
    return Ok(TargetOs::Macos);
    #[cfg(target_os = "windows")]
    return Ok(TargetOs::Windows);
    #[allow(unreachable_code)]
    Err(HostControlError::invalid(
        "this build target is not a supported native Spacesuit host",
    ))
}

fn current_architecture() -> Result<TargetArchitecture, HostControlError> {
    #[cfg(target_arch = "aarch64")]
    return Ok(TargetArchitecture::Arm64);
    #[cfg(target_arch = "x86_64")]
    return Ok(TargetArchitecture::Amd64);
    #[allow(unreachable_code)]
    Err(HostControlError::invalid(
        "this build architecture is not supported by Spacesuit",
    ))
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SchemaSupport {
    pub configuration: Vec<String>,
    pub state: Vec<String>,
    pub journal: Vec<String>,
    pub machine_output: Vec<String>,
    pub host_control_contract: Vec<String>,
}

impl SchemaSupport {
    #[must_use]
    pub fn current() -> Self {
        Self {
            configuration: vec!["1".to_owned()],
            state: vec!["1.0.0".to_owned()],
            journal: vec!["1.0.0".to_owned()],
            machine_output: vec!["1".to_owned()],
            host_control_contract: vec!["1.0.0".to_owned()],
        }
    }

    #[must_use]
    pub fn supports(&self, versions: &ResolvedSchemaVersions) -> bool {
        self.configuration.contains(&versions.configuration)
            && self.state.contains(&versions.state)
            && self.journal.contains(&versions.journal)
            && self.machine_output.contains(&versions.machine_output)
            && self
                .host_control_contract
                .contains(&versions.host_control_contract)
    }

    pub fn validate(&self) -> Result<(), HostControlError> {
        let sets = [
            &self.configuration,
            &self.state,
            &self.journal,
            &self.machine_output,
            &self.host_control_contract,
        ];
        if sets
            .iter()
            .any(|values| values.is_empty() || !valid_version_set(values))
        {
            return Err(HostControlError::invalid(
                "supported schema versions are empty, invalid, or duplicated",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VersionReport {
    pub schema: String,
    pub product: ProductBuild,
    pub supported_schemas: SchemaSupport,
}

impl VersionReport {
    pub fn current() -> Result<Self, HostControlError> {
        Self::new(ProductBuild::current()?, SchemaSupport::current())
    }

    pub fn new(
        product: ProductBuild,
        supported_schemas: SchemaSupport,
    ) -> Result<Self, HostControlError> {
        product.validate()?;
        supported_schemas.validate()?;
        Ok(Self {
            schema: VERSION_REPORT_SCHEMA.to_owned(),
            product,
            supported_schemas,
        })
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResolvedSchemaVersions {
    pub configuration: String,
    pub state: String,
    pub journal: String,
    pub machine_output: String,
    pub host_control_contract: String,
}

impl ResolvedSchemaVersions {
    #[must_use]
    pub fn current() -> Self {
        Self {
            configuration: "1".to_owned(),
            state: "1.0.0".to_owned(),
            journal: "1.0.0".to_owned(),
            machine_output: "1".to_owned(),
            host_control_contract: "1.0.0".to_owned(),
        }
    }

    fn validate(&self) -> Result<(), HostControlError> {
        if [
            &self.configuration,
            &self.state,
            &self.journal,
            &self.machine_output,
            &self.host_control_contract,
        ]
        .into_iter()
        .all(|version| is_schema_version(version))
        {
            Ok(())
        } else {
            Err(HostControlError::invalid(
                "resolved schema version is invalid",
            ))
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ContractRecordReference {
    pub interface_id: Id,
    pub contract_version: String,
    pub record_type: Id,
    pub record_id: Id,
    pub record_digest: Digest,
}

impl ContractRecordReference {
    pub fn new(
        interface_id: impl Into<String>,
        contract_version: impl Into<String>,
        record_type: impl Into<String>,
        record_id: impl Into<String>,
        record_digest: Digest,
    ) -> Result<Self, HostControlError> {
        let contract_version = contract_version.into();
        if !is_semver(&contract_version) {
            return Err(HostControlError::invalid(
                "contract record version is not SemVer",
            ));
        }
        Ok(Self {
            interface_id: Id::new(interface_id)?,
            contract_version,
            record_type: Id::new(record_type)?,
            record_id: Id::new(record_id)?,
            record_digest,
        })
    }

    fn validate(&self) -> Result<(), HostControlError> {
        if is_semver(&self.contract_version) {
            Ok(())
        } else {
            Err(HostControlError::invalid(
                "contract record version is not SemVer",
            ))
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CompatibilityVerdict {
    Compatible,
    Incompatible,
    Unverified,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DoctorCheck {
    pub component: Id,
    pub verdict: CompatibilityVerdict,
    pub evidence: Option<ContractRecordReference>,
}

impl DoctorCheck {
    pub fn new(
        component: impl Into<String>,
        verdict: CompatibilityVerdict,
        evidence: Option<ContractRecordReference>,
    ) -> Result<Self, HostControlError> {
        if let Some(value) = &evidence {
            value.validate()?;
        }
        Ok(Self {
            component: Id::new(component)?,
            verdict,
            evidence,
        })
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DoctorInspection {
    pub schema: String,
    pub product: ProductBuild,
    pub checks: Vec<DoctorCheck>,
    pub verdict: CompatibilityVerdict,
    pub evaluated_at: String,
}

impl DoctorInspection {
    pub fn new(
        product: ProductBuild,
        mut checks: Vec<DoctorCheck>,
        evaluated_at: impl Into<String>,
    ) -> Result<Self, HostControlError> {
        product.validate()?;
        checks.sort_by(|left, right| left.component.cmp(&right.component));
        if checks
            .windows(2)
            .any(|values| values[0].component == values[1].component)
        {
            return Err(HostControlError::invalid(
                "doctor check component is duplicated",
            ));
        }
        let evaluated_at = evaluated_at.into();
        if Timestamp::from_str(&evaluated_at).is_err() {
            return Err(HostControlError::invalid(
                "doctor evaluation time is invalid",
            ));
        }
        let verdict = if checks
            .iter()
            .any(|check| check.verdict == CompatibilityVerdict::Incompatible)
        {
            CompatibilityVerdict::Incompatible
        } else if checks
            .iter()
            .any(|check| check.verdict == CompatibilityVerdict::Unverified)
        {
            CompatibilityVerdict::Unverified
        } else {
            CompatibilityVerdict::Compatible
        };
        Ok(Self {
            schema: "spacesuit.doctor/v1".to_owned(),
            product,
            checks,
            verdict,
            evaluated_at,
        })
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BackendCompatibility {
    pub provider: String,
    pub runtime_name: Id,
    pub runtime_version: String,
    pub target_fingerprint: Digest,
    pub evidence: ContractRecordReference,
    pub verdict: CompatibilityVerdict,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ImageCompatibility {
    pub digest: Digest,
    pub architecture: TargetArchitecture,
    pub evidence: ContractRecordReference,
    pub verdict: CompatibilityVerdict,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodexCompatibility {
    pub native_client_version: String,
    pub environment_runtime_version: String,
    pub environment_runtime_digest: Digest,
    pub evidence: ContractRecordReference,
    pub verdict: CompatibilityVerdict,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum SessionState {
    Starting,
    Attached,
    Detached,
    Reconnecting,
    Blocked,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionCompatibility {
    pub session_id: Id,
    pub state: SessionState,
    pub evidence: ContractRecordReference,
    pub verdict: CompatibilityVerdict,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum LifecycleState {
    Absent,
    Creating,
    Stopped,
    Starting,
    Ready,
    Quiescing,
    Quiesced,
    Removing,
    Failed,
    Unknown,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EnvironmentStatusReport {
    pub schema: String,
    pub project_id: Id,
    pub environment_id: Id,
    #[serde(deserialize_with = "required_nullable")]
    pub plan_fingerprint: Option<Digest>,
    pub recorded_lifecycle: LifecycleState,
    #[serde(deserialize_with = "required_nullable")]
    pub environment_generation: Option<u64>,
    #[serde(deserialize_with = "required_nullable")]
    pub current: Option<EnvironmentStatusObservation>,
    #[serde(deserialize_with = "required_nullable")]
    pub last_verification: Option<EnvironmentStatusVerification>,
}

impl EnvironmentStatusReport {
    #[must_use]
    pub fn absent(project_id: Id, environment_id: Id) -> Self {
        Self {
            schema: ENVIRONMENT_STATUS_SCHEMA.to_owned(),
            project_id,
            environment_id,
            plan_fingerprint: None,
            recorded_lifecycle: LifecycleState::Absent,
            environment_generation: None,
            current: None,
            last_verification: None,
        }
    }

    pub fn validate(&self) -> Result<(), HostControlError> {
        if self.schema != ENVIRONMENT_STATUS_SCHEMA || self.environment_generation == Some(0) {
            return Err(HostControlError::invalid(
                "environment status is invalid or uses an unsupported contract",
            ));
        }
        if let Some(current) = &self.current {
            current.validate()?;
        }
        if let Some(last_verification) = &self.last_verification {
            last_verification.validate()?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EnvironmentStatusObservation {
    pub observed_at: String,
    pub compute_running: bool,
    #[serde(deserialize_with = "required_nullable")]
    pub app_server_running: Option<bool>,
}

impl EnvironmentStatusObservation {
    pub fn validate(&self) -> Result<(), HostControlError> {
        Timestamp::from_str(&self.observed_at)
            .map(|_| ())
            .map_err(|_| {
                HostControlError::invalid("environment status observation time is invalid")
            })
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EnvironmentStatusVerification {
    pub verified_at: String,
    pub observed_at: String,
    pub observation: AdmissionObservation,
}

impl From<&AdmissionSnapshot> for EnvironmentStatusVerification {
    fn from(snapshot: &AdmissionSnapshot) -> Self {
        Self {
            verified_at: snapshot.verified_at.clone(),
            observed_at: snapshot.observed_at.clone(),
            observation: snapshot.observation,
        }
    }
}

impl EnvironmentStatusVerification {
    pub fn validate(&self) -> Result<(), HostControlError> {
        let verified_at = Timestamp::from_str(&self.verified_at)
            .map_err(|_| HostControlError::invalid("historical verification time is invalid"))?;
        let observed_at = Timestamp::from_str(&self.observed_at)
            .map_err(|_| HostControlError::invalid("historical observation time is invalid"))?;
        if verified_at > observed_at {
            return Err(HostControlError::invalid(
                "historical observation precedes verification",
            ));
        }
        Ok(())
    }
}

fn required_nullable<'de, T: Deserialize<'de>, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    Option::<T>::deserialize(deserializer)
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ResourceActivity {
    Active,
    Inactive,
    Unknown,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResourceObservation {
    pub resource_kind: Id,
    pub recorded_ownership: OwnershipProof,
    pub observed_ownership: Option<OwnershipProof>,
    pub durability: DurabilityDecision,
    /// Other logical scopes stored in this same physical resource.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contained_scopes: Vec<DurabilityScope>,
    pub activity: ResourceActivity,
    pub retained_dependency: bool,
    pub estimated_bytes: Option<u64>,
}

impl ResourceObservation {
    pub fn validate(&self) -> Result<(), HostControlError> {
        if !self.contained_scopes.is_empty()
            && (self.durability.scope != DurabilityScope::Compute
                || self.contained_scopes.iter().any(|scope| {
                    !matches!(
                        scope,
                        DurabilityScope::Workspace | DurabilityScope::CodexSession
                    )
                })
                || self.contained_scopes.iter().collect::<BTreeSet<_>>().len()
                    != self.contained_scopes.len())
        {
            return Err(HostControlError::invalid(
                "contained data scopes must be unique workspace or Codex scopes in compute",
            ));
        }
        self.durability.validate()
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EnvironmentStateRecord {
    pub schema: String,
    pub project_id: Id,
    pub environment_id: Id,
    pub lifecycle: LifecycleState,
    pub plan_fingerprint: Option<Digest>,
    pub resolved_schemas: ResolvedSchemaVersions,
    pub backend: Option<BackendCompatibility>,
    pub image: Option<ImageCompatibility>,
    pub codex: Option<CodexCompatibility>,
    pub session: Option<SessionCompatibility>,
    pub resources: Vec<ResourceObservation>,
    pub updated_at: String,
}

impl EnvironmentStateRecord {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        project_id: Id,
        environment_id: Id,
        lifecycle: LifecycleState,
        plan_fingerprint: Option<Digest>,
        resolved_schemas: ResolvedSchemaVersions,
        backend: Option<BackendCompatibility>,
        image: Option<ImageCompatibility>,
        codex: Option<CodexCompatibility>,
        session: Option<SessionCompatibility>,
        resources: Vec<ResourceObservation>,
        updated_at: impl Into<String>,
    ) -> Result<Self, HostControlError> {
        let value = Self {
            schema: ENVIRONMENT_STATE_SCHEMA.to_owned(),
            project_id,
            environment_id,
            lifecycle,
            plan_fingerprint,
            resolved_schemas,
            backend,
            image,
            codex,
            session,
            resources,
            updated_at: updated_at.into(),
        };
        value.validate()?;
        Ok(value)
    }

    pub fn validate(&self) -> Result<(), HostControlError> {
        self.resolved_schemas.validate()?;
        if let Some(value) = &self.backend {
            value.evidence.validate()?;
        }
        if let Some(value) = &self.image {
            value.evidence.validate()?;
        }
        if let Some(value) = &self.codex {
            value.evidence.validate()?;
        }
        if let Some(value) = &self.session {
            value.evidence.validate()?;
        }
        for resource in &self.resources {
            resource.validate()?;
        }
        let mut resource_ids = BTreeSet::new();
        if self
            .resources
            .iter()
            .any(|resource| !resource_ids.insert(resource.recorded_ownership.resource_id.clone()))
        {
            return Err(HostControlError::invalid(
                "environment state contains a duplicated recorded resource identity",
            ));
        }
        if self.schema != ENVIRONMENT_STATE_SCHEMA
            || Timestamp::from_str(&self.updated_at).is_err()
            || self.backend.as_ref().is_some_and(|value| {
                !matches!(value.provider.as_str(), "docker" | "kubernetes")
                    || !is_safe_token(&value.runtime_version, 128)
            })
            || self.codex.as_ref().is_some_and(|value| {
                !is_semver(&value.native_client_version)
                    || !is_semver(&value.environment_runtime_version)
            })
        {
            return Err(HostControlError::invalid(
                "environment state is invalid or uses an unsupported contract",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EnvironmentCompatibilityReport {
    pub schema: String,
    pub product: ProductBuild,
    pub resolved_schemas: ResolvedSchemaVersions,
    pub project_id: Id,
    pub environment_id: Id,
    pub plan_fingerprint: Option<Digest>,
    pub backend: Option<BackendCompatibility>,
    pub image: Option<ImageCompatibility>,
    pub codex: Option<CodexCompatibility>,
    pub session: Option<SessionCompatibility>,
    pub verdict: CompatibilityVerdict,
    pub evaluated_at: String,
}

impl EnvironmentCompatibilityReport {
    pub fn from_state(
        version: &VersionReport,
        state: &EnvironmentStateRecord,
        evaluated_at: impl Into<String>,
    ) -> Result<Self, HostControlError> {
        state.validate()?;
        let evaluated_at = evaluated_at.into();
        if Timestamp::from_str(&evaluated_at).is_err() {
            return Err(HostControlError::invalid(
                "compatibility evaluation time is invalid",
            ));
        }
        let verdict = compatibility_verdict(
            &version.supported_schemas,
            &state.resolved_schemas,
            state.plan_fingerprint.is_some(),
            state.backend.as_ref().map(|value| value.verdict),
            state.image.as_ref().map(|value| value.verdict),
            state.codex.as_ref().map(|value| value.verdict),
            state.session.as_ref().map(|value| value.verdict),
        );
        let report = Self {
            schema: COMPATIBILITY_REPORT_SCHEMA.to_owned(),
            product: version.product.clone(),
            resolved_schemas: state.resolved_schemas.clone(),
            project_id: state.project_id.clone(),
            environment_id: state.environment_id.clone(),
            plan_fingerprint: state.plan_fingerprint.clone(),
            backend: state.backend.clone(),
            image: state.image.clone(),
            codex: state.codex.clone(),
            session: state.session.clone(),
            verdict,
            evaluated_at,
        };
        report.validate(&version.supported_schemas)?;
        Ok(report)
    }

    pub fn validate(&self, supported_schemas: &SchemaSupport) -> Result<(), HostControlError> {
        self.product.validate()?;
        supported_schemas.validate()?;
        self.resolved_schemas.validate()?;
        for evidence in [
            self.backend.as_ref().map(|value| &value.evidence),
            self.image.as_ref().map(|value| &value.evidence),
            self.codex.as_ref().map(|value| &value.evidence),
            self.session.as_ref().map(|value| &value.evidence),
        ]
        .into_iter()
        .flatten()
        {
            evidence.validate()?;
        }
        let expected = compatibility_verdict(
            supported_schemas,
            &self.resolved_schemas,
            self.plan_fingerprint.is_some(),
            self.backend.as_ref().map(|value| value.verdict),
            self.image.as_ref().map(|value| value.verdict),
            self.codex.as_ref().map(|value| value.verdict),
            self.session.as_ref().map(|value| value.verdict),
        );
        if self.schema != COMPATIBILITY_REPORT_SCHEMA
            || Timestamp::from_str(&self.evaluated_at).is_err()
            || self.verdict != expected
            || self.backend.as_ref().is_some_and(|value| {
                !matches!(value.provider.as_str(), "docker" | "kubernetes")
                    || !is_safe_token(&value.runtime_version, 128)
            })
            || self.codex.as_ref().is_some_and(|value| {
                !is_semver(&value.native_client_version)
                    || !is_semver(&value.environment_runtime_version)
            })
        {
            return Err(HostControlError::invalid(
                "environment compatibility report is invalid or inconsistent",
            ));
        }
        Ok(())
    }
}

#[allow(clippy::too_many_arguments)]
fn compatibility_verdict(
    supported_schemas: &SchemaSupport,
    resolved_schemas: &ResolvedSchemaVersions,
    has_plan: bool,
    backend: Option<CompatibilityVerdict>,
    image: Option<CompatibilityVerdict>,
    codex: Option<CompatibilityVerdict>,
    session: Option<CompatibilityVerdict>,
) -> CompatibilityVerdict {
    let required = [backend, image, codex];
    let components = [backend, image, codex, session];
    if !supported_schemas.supports(resolved_schemas)
        || components
            .iter()
            .flatten()
            .any(|value| *value == CompatibilityVerdict::Incompatible)
    {
        CompatibilityVerdict::Incompatible
    } else if !has_plan
        || required.iter().any(Option::is_none)
        || components
            .iter()
            .flatten()
            .any(|value| *value == CompatibilityVerdict::Unverified)
    {
        CompatibilityVerdict::Unverified
    } else {
        CompatibilityVerdict::Compatible
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DurabilityScope {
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

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DurabilityDisposition {
    Durable,
    Refreshable,
    Replaceable,
    Ephemeral,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DurabilityDecision {
    pub scope: DurabilityScope,
    pub disposition: DurabilityDisposition,
    pub configured: bool,
}

impl DurabilityDecision {
    pub fn new(
        scope: DurabilityScope,
        disposition: DurabilityDisposition,
        configured: bool,
    ) -> Result<Self, HostControlError> {
        if !valid_durability_pair(scope, disposition) {
            return Err(HostControlError::invalid(
                "durability scope and disposition are not a canonical pair",
            ));
        }
        Ok(Self {
            scope,
            disposition,
            configured,
        })
    }

    pub fn validate(&self) -> Result<(), HostControlError> {
        if valid_durability_pair(self.scope, self.disposition) {
            Ok(())
        } else {
            Err(HostControlError::invalid(
                "durability scope and disposition are not a canonical pair",
            ))
        }
    }
}

fn valid_durability_pair(scope: DurabilityScope, disposition: DurabilityDisposition) -> bool {
    use DurabilityDisposition::{Durable, Ephemeral, Refreshable, Replaceable};
    use DurabilityScope::{
        Caches, CodexSession, Compute, ControllerJournal, CopiedInput, Credentials, Engine,
        RadioSpool, RadioStaging, RadioState, RuntimeOverlay, ServiceState, Workspace,
    };
    matches!(
        (scope, disposition),
        (
            Workspace
                | CodexSession
                | ServiceState
                | ControllerJournal
                | Engine
                | RadioState
                | RadioSpool,
            Durable
        ) | (Credentials, Refreshable)
            | (
                Compute
                    | Caches
                    | CopiedInput
                    | RuntimeOverlay
                    | ServiceState
                    | Engine
                    | RadioStaging,
                Replaceable
            )
            | (
                Compute
                    | Credentials
                    | Caches
                    | CopiedInput
                    | RuntimeOverlay
                    | ServiceState
                    | Engine
                    | RadioStaging,
                Ephemeral
            )
    )
}

fn valid_version_set(values: &[String]) -> bool {
    values.iter().all(|value| is_schema_version(value))
        && values
            .iter()
            .enumerate()
            .all(|(index, value)| !values[..index].contains(value))
}

fn is_schema_version(value: &str) -> bool {
    let parts: Vec<_> = value.split('.').collect();
    (1..=3).contains(&parts.len())
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
}

fn is_semver(value: &str) -> bool {
    value.split('.').count() == 3 && is_schema_version(value)
}

fn is_revision(value: &str) -> bool {
    matches!(value.len(), 40 | 64)
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn is_safe_token(value: &str, maximum: usize) -> bool {
    !value.is_empty()
        && value.len() <= maximum
        && value.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'+' | b':' | b'-')
        })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{
        BackendCompatibility, CompatibilityVerdict, ContractRecordReference, DurabilityDecision,
        DurabilityDisposition, DurabilityScope, EnvironmentCompatibilityReport,
        EnvironmentStateRecord, EnvironmentStatusObservation, EnvironmentStatusReport,
        EnvironmentStatusVerification, LifecycleState, ProductBuild, ResolvedSchemaVersions,
        SchemaSupport, TargetArchitecture, TargetOs, VersionReport,
    };
    use crate::{
        configuration::Digest,
        host_control::{AdmissionObservation, AdmissionSnapshot, Id, ObservationLoss},
    };

    fn version() -> VersionReport {
        VersionReport::new(
            ProductBuild::new(
                "1.2.3",
                "build-1",
                "a".repeat(40),
                TargetOs::Windows,
                TargetArchitecture::Amd64,
            )
            .unwrap(),
            SchemaSupport::current(),
        )
        .unwrap()
    }

    fn state() -> EnvironmentStateRecord {
        EnvironmentStateRecord::new(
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
            "2026-08-22T12:00:00Z",
        )
        .unwrap()
    }

    fn status() -> EnvironmentStatusReport {
        let mut report = EnvironmentStatusReport::absent(
            Id::new("project-1").unwrap(),
            Id::new("environment-1").unwrap(),
        );
        report.plan_fingerprint = Some(Digest::of_text("plan"));
        report.recorded_lifecycle = LifecycleState::Ready;
        report.environment_generation = Some(1);
        report.current = Some(EnvironmentStatusObservation {
            observed_at: "2026-10-18T12:00:01Z".to_owned(),
            compute_running: true,
            app_server_running: Some(true),
        });
        report.last_verification = Some(EnvironmentStatusVerification {
            verified_at: "2026-10-18T11:00:00Z".to_owned(),
            observed_at: "2026-10-18T11:00:01Z".to_owned(),
            observation: AdmissionObservation::Degraded(ObservationLoss::ApiUnavailable),
        });
        report
    }

    // TC-ACC-HOST-CONTROL-002 / IFC-HOST-CONTROL-OPERATIONS-001:
    // ordinary status distinguishes recorded, current and historical facts.
    #[test]
    fn environment_status_round_trips_absent_full_and_partial_observations() {
        let mut schema: serde_json::Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../spec/system/interfaces/host-control/schema.json"
        )))
        .unwrap();
        schema.as_object_mut().unwrap().remove("oneOf");
        schema["$ref"] = json!("#/$defs/EnvironmentStatusReport");
        let interfaces =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec/system/interfaces");
        let dependencies: Vec<serde_json::Value> = [
            "host-control/runtime-controller.schema.json",
            "backend-kubernetes/schema.json",
            "network-control/schema.json",
        ]
        .into_iter()
        .map(|path| {
            serde_json::from_str(&std::fs::read_to_string(interfaces.join(path)).unwrap()).unwrap()
        })
        .collect();
        let mut registry = jsonschema::Registry::new()
            .add(schema["$id"].as_str().unwrap(), &schema)
            .unwrap();
        for dependency in &dependencies {
            registry = registry
                .add(dependency["$id"].as_str().unwrap(), dependency)
                .unwrap();
        }
        let registry = registry.prepare().unwrap();
        let validator = jsonschema::options()
            .should_validate_formats(true)
            .with_registry(&registry)
            .build(&schema)
            .unwrap();
        let absent = EnvironmentStatusReport::absent(
            Id::new("project-1").unwrap(),
            Id::new("environment-1").unwrap(),
        );
        assert_eq!(
            serde_json::to_value(&absent).unwrap(),
            json!({
                "schema":"spacesuit.environment-status/v1",
                "projectId":"project-1", "environmentId":"environment-1",
                "planFingerprint":null, "recordedLifecycle":"absent",
                "environmentGeneration":null, "current":null, "lastVerification":null
            })
        );
        let mut partial = status();
        partial.current.as_mut().unwrap().app_server_running = None;
        let mut unavailable = status();
        unavailable.current = None;
        let mut stopped = status();
        stopped.current.as_mut().unwrap().compute_running = false;
        stopped.current.as_mut().unwrap().app_server_running = Some(false);
        for report in [absent, status(), partial, unavailable, stopped] {
            report.validate().unwrap();
            let value = serde_json::to_value(&report).unwrap();
            validator.validate(&value).unwrap();
            assert_eq!(
                serde_json::from_value::<EnvironmentStatusReport>(value).unwrap(),
                report
            );
        }
    }

    #[test]
    fn environment_status_requires_nullable_fields_and_closed_records() {
        let value = serde_json::to_value(status()).unwrap();
        for (path, field) in [
            ("", "planFingerprint"),
            ("", "environmentGeneration"),
            ("", "current"),
            ("", "lastVerification"),
            ("/current", "appServerRunning"),
        ] {
            let mut missing = value.clone();
            missing
                .pointer_mut(path)
                .unwrap()
                .as_object_mut()
                .unwrap()
                .remove(field);
            assert!(
                serde_json::from_value::<EnvironmentStatusReport>(missing).is_err(),
                "missing {path}/{field}"
            );
        }
        for path in [
            "",
            "/current",
            "/lastVerification",
            "/lastVerification/observation",
        ] {
            let mut unknown = value.clone();
            unknown.pointer_mut(path).unwrap()["unexpected"] = json!(true);
            assert!(
                serde_json::from_value::<EnvironmentStatusReport>(unknown).is_err(),
                "unknown field in {path}"
            );
        }
        let mut unknown = value;
        unknown["recordedLifecycle"] = json!("unexpected");
        assert!(serde_json::from_value::<EnvironmentStatusReport>(unknown).is_err());
    }

    #[test]
    fn environment_status_validation_rejects_invalid_generation_and_timestamps() {
        for invalid in [
            "schema",
            "generation",
            "current-time",
            "verified-time",
            "historical-time",
            "historical-order",
        ] {
            let mut report = status();
            match invalid {
                "schema" => report.schema = "unsupported".to_owned(),
                "generation" => report.environment_generation = Some(0),
                "current-time" => {
                    report.current.as_mut().unwrap().observed_at = "invalid".to_owned()
                }
                "verified-time" => {
                    report.last_verification.as_mut().unwrap().verified_at = "invalid".to_owned()
                }
                "historical-time" => {
                    report.last_verification.as_mut().unwrap().observed_at = "invalid".to_owned()
                }
                "historical-order" => {
                    report.last_verification.as_mut().unwrap().observed_at =
                        "2026-10-18T10:59:59Z".to_owned()
                }
                _ => unreachable!(),
            }
            assert!(report.validate().is_err(), "{invalid}");
        }
        let mut simultaneous = status();
        let verification = simultaneous.last_verification.as_mut().unwrap();
        verification
            .observed_at
            .clone_from(&verification.verified_at);
        simultaneous.validate().unwrap();
    }

    #[test]
    fn environment_status_verification_preserves_historical_admission_fields() {
        let digest = Digest::of_text("admitted");
        let mut snapshot: AdmissionSnapshot = serde_json::from_value(json!({
            "context": {
                "planFingerprint":digest, "primaryContainerIdentityDigest":digest,
                "networkReceiptId":"network-1", "installerReceiptId":"installer-1",
                "verificationId":"verification-1", "networkNamespaceIdentityDigest":digest,
                "admissionNonceDigest":digest, "supervisorIdentityDigest":digest,
                "topologyDigest":digest, "kernelProgramDigest":digest,
                "gatewayIdentityDigest":digest, "resolverIdentityDigest":digest
            },
            "binding": {
                "bindingId":"binding-1", "networkNamespaceIdentityDigest":digest,
                "admissionNonceDigest":digest, "supervisorIdentityDigest":digest,
                "topologyDigest":digest, "kernelProgramDigest":digest,
                "gatewayIdentityDigest":digest, "resolverIdentityDigest":digest,
                "installerReceiptId":"installer-1", "installerDisposition":"helper-exited-and-removed",
                "workloadAuthority": {
                    "netAdmin":false, "netRaw":false, "bpf":false, "sysAdmin":false,
                    "hostNamespace":false, "unmediatedDevices":false, "rawHostEngineEndpoint":false
                },
                "gateState":"open", "boundAt":"2026-10-10T12:00:00Z"
            },
            "observation":{"state":"healthy"},
            "verifiedAt":"2026-10-10T05:00:01.230-07:00",
            "observedAt":"2026-10-10T12:00:10.123456789Z"
        }))
        .unwrap();
        for observation in [
            AdmissionObservation::Healthy,
            AdmissionObservation::Stopped,
            AdmissionObservation::Revoked,
            AdmissionObservation::Degraded(ObservationLoss::ApiUnavailable),
        ] {
            snapshot.observation = observation;
            snapshot.validate().unwrap();
            let verification = EnvironmentStatusVerification::from(&snapshot);
            verification.validate().unwrap();
            assert_eq!(verification.verified_at, "2026-10-10T05:00:01.230-07:00");
            assert_eq!(verification.observed_at, "2026-10-10T12:00:10.123456789Z");
            assert_eq!(verification.observation, observation);
        }
    }

    #[test]
    fn version_report_is_the_closed_public_shape() {
        let value = serde_json::to_value(version()).unwrap();
        assert_eq!(value["schema"], "spacesuit.version/v1");
        assert_eq!(value["product"]["targetOs"], "windows");
        assert_eq!(value["supportedSchemas"]["configuration"], json!(["1"]));
        let mut unknown = value;
        unknown["projectId"] = json!("must-not-be-discovered");
        assert!(serde_json::from_value::<VersionReport>(unknown).is_err());
    }

    #[test]
    fn missing_required_facts_are_unverified_but_a_null_session_is_optional() {
        let report = EnvironmentCompatibilityReport::from_state(
            &version(),
            &state(),
            "2026-08-22T12:00:01Z",
        )
        .unwrap();
        assert_eq!(report.verdict, CompatibilityVerdict::Unverified);
        assert!(report.session.is_none());
    }

    #[test]
    fn environment_status_accepts_supported_providers_and_rejects_unknown_providers() {
        let version = version();
        let mut report =
            EnvironmentCompatibilityReport::from_state(&version, &state(), "2026-08-22T12:00:01Z")
                .unwrap();
        for (provider, accepted) in [("docker", true), ("kubernetes", true), ("unknown", false)] {
            let mut observed = state();
            observed.backend = Some(BackendCompatibility {
                provider: provider.into(),
                runtime_name: Id::new("runtime-1").unwrap(),
                runtime_version: "1.36.2".into(),
                target_fingerprint: Digest::of_text("target"),
                evidence: ContractRecordReference::new(
                    "IFC-HOST-CONTROL-OPERATIONS-001",
                    "1.0.0",
                    "runtime-resource-inspection",
                    "environment-1",
                    Digest::of_text("inspection"),
                )
                .unwrap(),
                verdict: CompatibilityVerdict::Compatible,
            });
            assert_eq!(observed.validate().is_ok(), accepted, "{provider}");
            assert_eq!(
                EnvironmentCompatibilityReport::from_state(
                    &version,
                    &observed,
                    "2026-08-22T12:00:01Z",
                )
                .is_ok(),
                accepted,
                "{provider}"
            );
            report.backend = observed.backend;
            assert_eq!(
                report.validate(&version.supported_schemas).is_ok(),
                accepted,
                "{provider}"
            );
        }
    }

    #[test]
    fn incompatible_schema_precedes_missing_facts() {
        let mut state = state();
        state.resolved_schemas.state = "2.0.0".to_owned();
        let report =
            EnvironmentCompatibilityReport::from_state(&version(), &state, "2026-08-22T12:00:01Z")
                .unwrap();
        assert_eq!(report.verdict, CompatibilityVerdict::Incompatible);
    }

    #[test]
    fn compatibility_report_rejects_a_forged_aggregate_verdict() {
        let version = version();
        let mut report =
            EnvironmentCompatibilityReport::from_state(&version, &state(), "2026-08-22T12:00:01Z")
                .unwrap();
        report.verdict = CompatibilityVerdict::Compatible;
        assert!(report.validate(&version.supported_schemas).is_err());
    }

    #[test]
    fn only_canonical_durability_pairs_are_constructible() {
        assert!(
            DurabilityDecision::new(
                DurabilityScope::Workspace,
                DurabilityDisposition::Durable,
                true,
            )
            .is_ok()
        );
        assert!(
            DurabilityDecision::new(
                DurabilityScope::ControllerJournal,
                DurabilityDisposition::Ephemeral,
                true,
            )
            .is_err()
        );
        assert!(
            DurabilityDecision::new(
                DurabilityScope::Credentials,
                DurabilityDisposition::Refreshable,
                false,
            )
            .is_ok()
        );
        assert_eq!(Digest::of_text("retention").as_str().len(), 71);
    }
}
