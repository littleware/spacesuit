use std::{fmt, path::PathBuf};

use serde::Serialize;
use zeroize::Zeroizing;

use crate::{configuration::Digest, host_control::Id};

const MAX_SECRET_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProjectionSourceKind {
    HostPath,
    Generated,
    InlineNonSecret,
    NamedHostEnvironment,
    Context,
    OpaqueSecret,
    OfficialHostCodexAuthenticationFile,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProjectionTargetMechanism {
    Copy,
    Generate,
    LiveReadOnly,
    Environment,
    Context,
    OpaqueSecret,
    CodexAuthentication,
}

/// One enabled projection and the accepted target claims it consumes.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectionDescriptor {
    pub(crate) id: String,
    pub(crate) source: ProjectionSourceKind,
    pub(crate) mechanism: ProjectionTargetMechanism,
    pub(crate) target_claim_id_digests: Vec<Digest>,
}

impl ProjectionDescriptor {
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    #[must_use]
    pub const fn source(&self) -> ProjectionSourceKind {
        self.source
    }

    #[must_use]
    pub const fn mechanism(&self) -> ProjectionTargetMechanism {
        self.mechanism
    }

    #[must_use]
    pub fn target_claim_id_digests(&self) -> &[Digest] {
        &self.target_claim_id_digests
    }
}

/// The enabled projection subset bound to one accepted plan.
#[derive(Debug)]
pub struct ProjectionManifest {
    pub(crate) plan_fingerprint: Digest,
    pub(crate) descriptors: Vec<ProjectionDescriptor>,
    pub(crate) authentication: Option<AuthenticationIntent>,
}

impl ProjectionManifest {
    #[must_use]
    pub fn plan_fingerprint(&self) -> &Digest {
        &self.plan_fingerprint
    }

    #[must_use]
    pub fn descriptors(&self) -> &[ProjectionDescriptor] {
        &self.descriptors
    }

    #[must_use]
    pub fn authentication(&self) -> Option<&AuthenticationIntent> {
        self.authentication.as_ref()
    }

    pub fn into_authentication(self) -> Option<AuthenticationIntent> {
        self.authentication
    }
}

/// A selected official Codex authentication source. The host path is private
/// and deliberately absent from Debug and serialized contracts.
pub struct AuthenticationIntent {
    pub(crate) projection_id: Id,
    pub(crate) plan_fingerprint: Digest,
    pub(crate) target_claim_id_digest: Digest,
    pub(crate) source_path: PathBuf,
    pub(crate) target_path: String,
}

impl AuthenticationIntent {
    #[must_use]
    pub fn projection_id(&self) -> &str {
        self.projection_id.as_str()
    }

    #[must_use]
    pub fn plan_fingerprint(&self) -> &Digest {
        &self.plan_fingerprint
    }

    #[must_use]
    pub fn target_claim_id_digest(&self) -> &Digest {
        &self.target_claim_id_digest
    }

    #[must_use]
    pub fn target_path(&self) -> &str {
        &self.target_path
    }
}

impl fmt::Debug for AuthenticationIntent {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AuthenticationIntent")
            .field("projection_id", &self.projection_id)
            .field("plan_fingerprint", &self.plan_fingerprint)
            .field("target_claim_id_digest", &self.target_claim_id_digest)
            .field("source_path", &"[REDACTED]")
            .field("target_path", &self.target_path)
            .finish()
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(transparent)]
pub struct SourceVersion(String);

impl SourceVersion {
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn random() -> Result<Self, ProjectionError> {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut bytes = [0_u8; 16];
        getrandom::getrandom(&mut bytes).map_err(|_| {
            ProjectionError::source("secure source-version generation is unavailable")
        })?;
        let mut value = String::from("auth-source-");
        value.reserve(bytes.len() * 2);
        for byte in bytes {
            value.push(char::from(HEX[usize::from(byte >> 4)]));
            value.push(char::from(HEX[usize::from(byte & 0x0f)]));
        }
        Ok(Self(value))
    }
}

/// Secret bytes are always zeroed on drop and never render their length or
/// content through Debug.
pub struct SecretBytes(Zeroizing<Vec<u8>>);

impl SecretBytes {
    pub fn new(bytes: Vec<u8>) -> Result<Self, ProjectionError> {
        if bytes.is_empty() || bytes.len() > MAX_SECRET_BYTES {
            return Err(ProjectionError::source(
                "secret input is empty or outside its bounded contract",
            ));
        }
        Ok(Self(Zeroizing::new(bytes)))
    }

    pub(crate) fn from_zeroizing(bytes: Zeroizing<Vec<u8>>) -> Self {
        Self(bytes)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn expose<T>(&self, consumer: impl FnOnce(&[u8]) -> T) -> T {
        consumer(&self.0)
    }

    pub fn into_zeroizing(self) -> Zeroizing<Vec<u8>> {
        self.0
    }
}

impl fmt::Debug for SecretBytes {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SecretBytes([REDACTED])")
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum AuthenticationWarning {
    Missing,
    Empty,
    Unreadable,
    Unstable,
    Oversized,
    UnsafeSource,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum SourceState {
    Available,
    Missing,
    Empty,
    Unreadable,
    Partial,
    Concurrent,
    Unstable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RefreshAction {
    Unchanged,
    ReplaceAtomically,
    RecreateRequired,
    RetainPrior,
    ContinueWithNone,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefreshWarning {
    pub warning_id: Id,
    pub code: ProjectionErrorCode,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(
    tag = "outcome",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum RefreshDecision {
    Synchronized {
        projection_id: Id,
        source_state: SourceState,
        #[serde(skip_serializing_if = "Option::is_none")]
        previous_version: Option<SourceVersion>,
        source_version: SourceVersion,
        action: RefreshAction,
    },
    UnavailableWithPrior {
        projection_id: Id,
        source_state: SourceState,
        previous_version: SourceVersion,
        action: RefreshAction,
        warning: RefreshWarning,
    },
    UnavailableWithoutPrior {
        projection_id: Id,
        source_state: SourceState,
        action: RefreshAction,
        warning: RefreshWarning,
    },
}

impl RefreshDecision {
    #[must_use]
    pub fn synchronized(
        projection_id: Id,
        source_version: SourceVersion,
        previous_version: Option<SourceVersion>,
    ) -> Self {
        Self::Synchronized {
            projection_id,
            source_state: SourceState::Available,
            previous_version,
            source_version,
            action: RefreshAction::ReplaceAtomically,
        }
    }

    pub(crate) fn unavailable(
        projection_id: Id,
        warning: AuthenticationWarning,
        previous_version: Option<SourceVersion>,
    ) -> Self {
        let source_state = warning.source_state();
        let warning = RefreshWarning::new(&projection_id, source_state, warning.code());
        match previous_version {
            Some(previous_version) => Self::UnavailableWithPrior {
                projection_id,
                source_state,
                previous_version,
                action: RefreshAction::RetainPrior,
                warning,
            },
            None => Self::UnavailableWithoutPrior {
                projection_id,
                source_state,
                action: RefreshAction::ContinueWithNone,
                warning,
            },
        }
    }
}

impl AuthenticationWarning {
    const fn source_state(self) -> SourceState {
        match self {
            Self::Missing => SourceState::Missing,
            Self::Empty => SourceState::Empty,
            Self::Unstable => SourceState::Unstable,
            Self::Unreadable | Self::Oversized | Self::UnsafeSource => SourceState::Unreadable,
        }
    }

    const fn code(self) -> ProjectionErrorCode {
        match self {
            Self::Unstable => ProjectionErrorCode::RefreshConflict,
            Self::Missing
            | Self::Empty
            | Self::Unreadable
            | Self::Oversized
            | Self::UnsafeSource => ProjectionErrorCode::AuthenticationUnavailable,
        }
    }
}

impl RefreshWarning {
    fn new(projection_id: &Id, source_state: SourceState, code: ProjectionErrorCode) -> Self {
        let digest = Digest::of_json(&serde_json::json!({
            "projectionId": projection_id,
            "sourceState": source_state,
            "code": code,
        }))
        .expect("typed warning identity is canonical JSON");
        Self {
            warning_id: Id::new(format!("warning-{}", &digest.as_str()[7..31]))
                .expect("derived warning identifier is valid"),
            code,
        }
    }
}

pub struct AuthenticationSnapshot {
    pub(crate) projection_id: Id,
    pub(crate) plan_fingerprint: Digest,
    pub(crate) target_claim_id_digest: Digest,
    pub(crate) target_path: String,
    pub(crate) source_version: SourceVersion,
    pub(crate) prior_source_version: Option<SourceVersion>,
    pub(crate) integrity_digest: Digest,
    pub(crate) secret: SecretBytes,
}

impl AuthenticationSnapshot {
    pub fn new(
        projection_id: impl Into<String>,
        plan_fingerprint: Digest,
        target_claim_id_digest: Digest,
        target_path: impl Into<String>,
        prior_source_version: Option<SourceVersion>,
        secret: SecretBytes,
    ) -> Result<Self, ProjectionError> {
        let projection_id = Id::new(projection_id.into()).map_err(|_| {
            ProjectionError::contract("the authentication projection identifier is invalid")
        })?;
        let target_path = target_path.into();
        if !target_path.starts_with("/home/")
            || !target_path.ends_with("/.codex/auth.json")
            || target_path.contains("/../")
            || secret.is_empty()
        {
            return Err(ProjectionError::contract(
                "the authentication snapshot binding is invalid",
            ));
        }
        let source_version = SourceVersion::random()?;
        let integrity_digest = secret.expose(Digest::of_bytes);
        Ok(Self {
            projection_id,
            plan_fingerprint,
            target_claim_id_digest,
            target_path,
            source_version,
            prior_source_version,
            integrity_digest,
            secret,
        })
    }

    #[must_use]
    pub fn source_version(&self) -> &SourceVersion {
        &self.source_version
    }

    pub fn into_parts(
        self,
    ) -> (
        Id,
        Digest,
        Digest,
        String,
        SourceVersion,
        Option<SourceVersion>,
        Digest,
        SecretBytes,
    ) {
        (
            self.projection_id,
            self.plan_fingerprint,
            self.target_claim_id_digest,
            self.target_path,
            self.source_version,
            self.prior_source_version,
            self.integrity_digest,
            self.secret,
        )
    }
}

impl fmt::Debug for AuthenticationSnapshot {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AuthenticationSnapshot")
            .field("projection_id", &self.projection_id)
            .field("plan_fingerprint", &self.plan_fingerprint)
            .field("target_claim_id_digest", &self.target_claim_id_digest)
            .field("target_path", &self.target_path)
            .field("source_version", &self.source_version)
            .field("prior_source_version", &self.prior_source_version)
            .field("secret", &self.secret)
            .finish()
    }
}

#[derive(Debug)]
pub enum AuthenticationCapture {
    Available(AuthenticationSnapshot),
    Unavailable(RefreshDecision),
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(transparent)]
pub struct OpaqueHandle(Id);

impl OpaqueHandle {
    pub fn from_binding(binding: &impl Serialize) -> Result<Self, ProjectionError> {
        let binding = serde_json::to_value(binding)
            .map_err(|_| ProjectionError::contract("the result binding is not serializable"))?;
        let digest = Digest::of_json(&serde_json::json!({ "binding": binding }))
            .map_err(|_| ProjectionError::contract("the result binding is not canonical"))?;
        let id = Id::new(format!("result-{}", &digest.as_str()[7..39]))
            .map_err(|_| ProjectionError::contract("the result identifier is invalid"))?;
        Ok(Self(id))
    }

    #[must_use]
    pub fn id(&self) -> &Id {
        &self.0
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterializationReceipt {
    receipt_id: Id,
    projection_id: Id,
    target_id: Id,
    result_ref: OpaqueHandle,
    materialized_at: String,
    ownership_id: Id,
    secret_free: bool,
}

impl MaterializationReceipt {
    #[must_use]
    pub fn new(
        receipt_id: Id,
        projection_id: Id,
        target_id: Id,
        result_ref: OpaqueHandle,
        materialized_at: impl Into<String>,
        ownership_id: Id,
    ) -> Self {
        Self {
            receipt_id,
            projection_id,
            target_id,
            result_ref,
            materialized_at: materialized_at.into(),
            ownership_id,
            secret_free: true,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthenticationMaterialization {
    pub decision: RefreshDecision,
    pub receipt: MaterializationReceipt,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum ProjectionErrorCode {
    #[serde(rename = "PRJ_SOURCE_UNAVAILABLE")]
    SourceUnavailable,
    #[serde(rename = "PRJ_TARGET_COLLISION")]
    TargetCollision,
    #[serde(rename = "PRJ_KIND_UNSUPPORTED")]
    KindUnsupported,
    #[serde(rename = "PRJ_SECRET_EXPOSURE")]
    SecretExposure,
    #[serde(rename = "PRJ_REFRESH_CONFLICT")]
    RefreshConflict,
    #[serde(rename = "PRJ_AUTH_UNAVAILABLE")]
    AuthenticationUnavailable,
    #[serde(rename = "PRJ_CONTEXT_UNSAFE")]
    ContextUnsafe,
}

impl ProjectionErrorCode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SourceUnavailable => "PRJ_SOURCE_UNAVAILABLE",
            Self::TargetCollision => "PRJ_TARGET_COLLISION",
            Self::KindUnsupported => "PRJ_KIND_UNSUPPORTED",
            Self::SecretExposure => "PRJ_SECRET_EXPOSURE",
            Self::RefreshConflict => "PRJ_REFRESH_CONFLICT",
            Self::AuthenticationUnavailable => "PRJ_AUTH_UNAVAILABLE",
            Self::ContextUnsafe => "PRJ_CONTEXT_UNSAFE",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectionError {
    pub code: ProjectionErrorCode,
    pub message: &'static str,
    pub retryable: bool,
}

impl ProjectionError {
    #[must_use]
    pub const fn authentication_unavailable() -> Self {
        Self {
            code: ProjectionErrorCode::AuthenticationUnavailable,
            message: "the selected official Codex authentication source is unavailable",
            retryable: true,
        }
    }

    pub(crate) const fn contract(message: &'static str) -> Self {
        Self {
            code: ProjectionErrorCode::KindUnsupported,
            message,
            retryable: false,
        }
    }

    pub(crate) const fn target(message: &'static str) -> Self {
        Self {
            code: ProjectionErrorCode::TargetCollision,
            message,
            retryable: false,
        }
    }

    pub(crate) const fn source(message: &'static str) -> Self {
        Self {
            code: ProjectionErrorCode::SourceUnavailable,
            message,
            retryable: true,
        }
    }

    pub(crate) const fn context(message: &'static str) -> Self {
        Self {
            code: ProjectionErrorCode::ContextUnsafe,
            message,
            retryable: false,
        }
    }
}

impl fmt::Display for ProjectionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.code.as_str(), self.message)
    }
}

impl std::error::Error for ProjectionError {}
