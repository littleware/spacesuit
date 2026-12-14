use std::{fmt, path::PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use zeroize::Zeroizing;

use crate::{
    configuration::{Digest, GitContextResolution},
    host_control::Id,
};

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
    LiveReadWrite,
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
pub struct ProjectionManifest {
    pub(crate) plan_fingerprint: Digest,
    pub(crate) runtime_user: String,
    pub(crate) descriptors: Vec<ProjectionDescriptor>,
    pub(crate) declarations: Vec<ProjectionDeclaration>,
    pub(crate) authentication: Option<AuthenticationIntent>,
    pub(crate) managed_codex_requirements: Option<ManagedCodexRequirementsIntent>,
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

impl fmt::Debug for ProjectionManifest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ProjectionManifest")
            .field("plan_fingerprint", &self.plan_fingerprint)
            .field("runtime_user", &self.runtime_user)
            .field("descriptors", &self.descriptors)
            .field("declaration_count", &self.declarations.len())
            .field("declarations", &"[REDACTED]")
            .field("authentication", &self.authentication)
            .field(
                "managed_codex_requirements",
                &self.managed_codex_requirements,
            )
            .finish()
    }
}

pub(crate) enum ProjectionDeclaration {
    Copied(Value),
    Kubeconfig { configuration: Value, copied: Value },
    Generated(Value),
    Mount { value: Value, writable: bool },
    Environment(Value),
    Context(Value),
    SshContext { value: Value, host: String },
    Secret(Value),
    CodexConfiguration(Value),
    PersonalCodexInstructions,
    SpacesuitContext(Value),
}

/// Spacesuit-owned intent for the optional root-managed Codex requirements
/// file. The configured identity remains separate from ordinary user Codex
/// configuration and is redacted from Debug output.
pub(crate) struct ManagedCodexRequirementsIntent {
    pub(crate) identity: Zeroizing<String>,
}

impl ManagedCodexRequirementsIntent {
    pub(crate) fn new(identity: &str) -> Self {
        Self {
            identity: Zeroizing::new(identity.to_owned()),
        }
    }

    pub(crate) fn into_identity(self) -> Zeroizing<String> {
        self.identity
    }
}

impl fmt::Debug for ManagedCodexRequirementsIntent {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ManagedCodexRequirementsIntent([REDACTED])")
    }
}

/// One exact host bind selected by the accepted projection plan.
/// The source path is private registration data and is redacted in Debug.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProjectionEntryType {
    File,
    Directory,
}

/// Current selected inputs, separate from a prepared definition or readiness.
/// Only nonsecret metadata/content contributes to the stable fingerprint.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CurrentProjectionInputs {
    pub nonsecret_input_fingerprint: Digest,
    #[serde(with = "private_bytes")]
    pub private_input_digest: SecretBytes,
}

#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectionMount {
    pub(crate) projection_id: Id,
    pub(crate) target_claim_id_digest: Digest,
    pub(crate) source_path: PathBuf,
    pub(crate) source_path_digest: Digest,
    /// Captured before transport; Controllers never inspect the host path.
    /// Older Docker registrations do not require this cluster mount fact.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) entry_type: Option<ProjectionEntryType>,
    pub(crate) target_path: String,
    pub(crate) writable: bool,
    /// Only the explicit live read-only Codex credential may follow its name.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) follow_symlink: bool,
}

impl ProjectionMount {
    #[must_use]
    pub fn projection_id(&self) -> &Id {
        &self.projection_id
    }

    #[must_use]
    pub fn source_path(&self) -> &std::path::Path {
        &self.source_path
    }

    /// Engine bindings retain the registering host's path syntax, even when
    /// consumed by a Linux Controller on Docker Desktop.
    #[must_use]
    pub fn has_valid_engine_source(&self) -> bool {
        self.source_path.to_str().is_some_and(|source| {
            let bytes = source.as_bytes();
            let absolute = source.starts_with('/')
                || source.starts_with("\\\\")
                || (bytes.len() >= 3
                    && bytes[0].is_ascii_alphabetic()
                    && bytes[1] == b':'
                    && matches!(bytes[2], b'/' | b'\\'));
            absolute && source.len() <= 4096 && !source.chars().any(char::is_control)
        })
    }

    #[must_use]
    pub fn target_claim_id_digest(&self) -> &Digest {
        &self.target_claim_id_digest
    }

    #[must_use]
    pub fn source_path_digest(&self) -> &Digest {
        &self.source_path_digest
    }

    #[must_use]
    pub fn entry_type(&self) -> Option<ProjectionEntryType> {
        self.entry_type
    }

    #[must_use]
    pub fn target_path(&self) -> &str {
        &self.target_path
    }

    #[must_use]
    pub const fn writable(&self) -> bool {
        self.writable
    }

    pub const fn follows_auth_symlink(&self) -> bool {
        self.follow_symlink
    }
}

impl fmt::Debug for ProjectionMount {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ProjectionMount")
            .field("projection_id", &self.projection_id)
            .field("target_claim_id_digest", &self.target_claim_id_digest)
            .field("source_path", &"[REDACTED]")
            .field("source_path_digest", &self.source_path_digest)
            .field("target_path", &self.target_path)
            .field("writable", &self.writable)
            .finish()
    }
}

/// One explicit environment binding. Its value is zeroed on drop and never
/// appears in Debug output.
#[derive(Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectionEnvironment {
    pub(crate) projection_id: Id,
    pub(crate) target_claim_id_digest: Digest,
    pub(crate) name: String,
    #[serde(with = "private_text")]
    pub(crate) value: Zeroizing<String>,
    pub(crate) value_digest: Digest,
}

impl ProjectionEnvironment {
    #[must_use]
    pub fn projection_id(&self) -> &Id {
        &self.projection_id
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn target_claim_id_digest(&self) -> &Digest {
        &self.target_claim_id_digest
    }

    #[must_use]
    pub fn value_digest(&self) -> &Digest {
        &self.value_digest
    }

    pub fn expose<T>(&self, consumer: impl FnOnce(&str) -> T) -> T {
        consumer(&self.value)
    }
}

impl Clone for ProjectionEnvironment {
    fn clone(&self) -> Self {
        Self {
            projection_id: self.projection_id.clone(),
            target_claim_id_digest: self.target_claim_id_digest.clone(),
            name: self.name.clone(),
            value: Zeroizing::new(self.value.to_string()),
            value_digest: self.value_digest.clone(),
        }
    }
}

impl fmt::Debug for ProjectionEnvironment {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ProjectionEnvironment")
            .field("projection_id", &self.projection_id)
            .field("target_claim_id_digest", &self.target_claim_id_digest)
            .field("name", &self.name)
            .field("value", &"[REDACTED]")
            .field("value_digest", &self.value_digest)
            .finish()
    }
}

/// One bounded file payload to publish atomically after the primary container
/// is running. All bytes use the secret-safe buffer regardless of provenance.
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectionFile {
    pub(crate) projection_id: Id,
    pub(crate) target_claim_id_digest: Digest,
    pub(crate) target_path: String,
    pub(crate) permissions: u32,
    pub(crate) source_version: SourceVersion,
    pub(crate) integrity_digest: Digest,
    #[serde(with = "private_bytes")]
    pub(crate) content: SecretBytes,
}

/// One trusted project context payload whose collision-safe workspace target
/// is selected only after the managed workspace exists. Callers provide a
/// source identity and safe name hint, never a target path.
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ContextInjectionFile {
    pub(crate) projection_id: Id,
    pub(crate) source_identity: Digest,
    pub(crate) preferred_name: String,
    pub(crate) source_version: SourceVersion,
    pub(crate) integrity_digest: Digest,
    #[serde(with = "private_bytes")]
    pub(crate) content: SecretBytes,
}

impl ContextInjectionFile {
    #[must_use]
    pub fn projection_id(&self) -> &Id {
        &self.projection_id
    }

    #[must_use]
    pub fn source_identity(&self) -> &Digest {
        &self.source_identity
    }

    #[must_use]
    pub fn preferred_name(&self) -> &str {
        &self.preferred_name
    }

    #[must_use]
    pub fn integrity_digest(&self) -> &Digest {
        &self.integrity_digest
    }

    #[must_use]
    pub fn content_len(&self) -> usize {
        self.content.len()
    }

    pub fn try_clone_content(&self) -> Result<SecretBytes, ProjectionError> {
        self.content.try_clone()
    }

    pub fn into_parts(self) -> (Id, Digest, String, SourceVersion, Digest, SecretBytes) {
        (
            self.projection_id,
            self.source_identity,
            self.preferred_name,
            self.source_version,
            self.integrity_digest,
            self.content,
        )
    }
}

impl fmt::Debug for ContextInjectionFile {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ContextInjectionFile")
            .field("projection_id", &self.projection_id)
            .field("source_identity", &self.source_identity)
            .field("preferred_name", &self.preferred_name)
            .field("source_version", &self.source_version)
            .field("integrity_digest", &self.integrity_digest)
            .field("content", &self.content)
            .finish()
    }
}

impl ProjectionFile {
    #[must_use]
    pub fn projection_id(&self) -> &Id {
        &self.projection_id
    }

    #[must_use]
    pub fn target_path(&self) -> &str {
        &self.target_path
    }

    #[must_use]
    pub const fn permissions(&self) -> u32 {
        self.permissions
    }

    #[must_use]
    pub fn integrity_digest(&self) -> &Digest {
        &self.integrity_digest
    }

    #[must_use]
    pub fn content_len(&self) -> usize {
        self.content.len()
    }

    pub fn try_clone_content(&self) -> Result<SecretBytes, ProjectionError> {
        self.content.try_clone()
    }

    pub fn into_parts(self) -> (Id, Digest, String, u32, SourceVersion, Digest, SecretBytes) {
        (
            self.projection_id,
            self.target_claim_id_digest,
            self.target_path,
            self.permissions,
            self.source_version,
            self.integrity_digest,
            self.content,
        )
    }
}

impl fmt::Debug for ProjectionFile {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ProjectionFile")
            .field("projection_id", &self.projection_id)
            .field("target_claim_id_digest", &self.target_claim_id_digest)
            .field("target_path", &self.target_path)
            .field("permissions", &format_args!("{:04o}", self.permissions))
            .field("source_version", &self.source_version)
            .field("integrity_digest", &self.integrity_digest)
            .field("content", &self.content)
            .finish()
    }
}

/// One fully selected Git-backed context before it is bound to the accepted
/// plan. Repository bytes and private resolution fields remain nonserializable
/// and redacted.
pub struct PreparedGitContext {
    pub(crate) projection_id: Id,
    pub(crate) declaration_digest: Digest,
    pub(crate) selected_content_digest: Digest,
    pub(crate) resolution: GitContextResolution,
    pub(crate) files: Vec<PreparedGitContextFile>,
}

pub(crate) struct PreparedGitContextFile {
    pub(crate) relative_path: String,
    pub(crate) content: SecretBytes,
}

impl PreparedGitContext {
    #[must_use]
    pub fn projection_id(&self) -> &Id {
        &self.projection_id
    }

    #[must_use]
    pub fn resolution(&self) -> GitContextResolution {
        self.resolution.clone()
    }

    #[must_use]
    pub fn bind(self, plan_fingerprint: Digest) -> BoundGitContext {
        BoundGitContext {
            plan_fingerprint,
            projection_id: self.projection_id,
            declaration_digest: self.declaration_digest,
            selected_content_digest: self.selected_content_digest,
            files: self.files,
        }
    }
}

impl fmt::Debug for PreparedGitContext {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PreparedGitContext")
            .field("projection_id", &self.projection_id)
            .field("declaration_digest", &self.declaration_digest)
            .field("selected_content_digest", &self.selected_content_digest)
            .field("resolution", &self.resolution)
            .field("file_count", &self.files.len())
            .field("files", &"[REDACTED]")
            .finish()
    }
}

/// One selected Git context tied to the same accepted plan consumed by the
/// projection manifest.
pub struct BoundGitContext {
    pub(crate) plan_fingerprint: Digest,
    pub(crate) projection_id: Id,
    pub(crate) declaration_digest: Digest,
    pub(crate) selected_content_digest: Digest,
    pub(crate) files: Vec<PreparedGitContextFile>,
}

impl fmt::Debug for BoundGitContext {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("BoundGitContext")
            .field("plan_fingerprint", &self.plan_fingerprint)
            .field("projection_id", &self.projection_id)
            .field("declaration_digest", &self.declaration_digest)
            .field("selected_content_digest", &self.selected_content_digest)
            .field("file_count", &self.files.len())
            .field("files", &"[REDACTED]")
            .finish()
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PreparedProjectionSet {
    pub mounts: Vec<ProjectionMount>,
    pub environment: Vec<ProjectionEnvironment>,
    pub files: Vec<ProjectionFile>,
    pub context_injection: Vec<ContextInjectionFile>,
    pub forwarded_secrets: Vec<ForwardedSecret>,
    #[serde(skip)]
    pub authentication: Option<AuthenticationIntent>,
    pub managed_codex_requirements: Option<PreparedManagedCodexRequirements>,
}

impl fmt::Debug for PreparedProjectionSet {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PreparedProjectionSet")
            .field("mounts", &self.mounts)
            .field("environment", &self.environment)
            .field("files", &self.files)
            .field("context_injection", &self.context_injection)
            .field("forwarded_secrets", &self.forwarded_secrets)
            .field("authentication", &self.authentication)
            .field(
                "managed_codex_requirements",
                &self.managed_codex_requirements,
            )
            .finish()
    }
}

/// Rendered managed requirements ready for the root-owned provider boundary.
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PreparedManagedCodexRequirements {
    pub(crate) integrity_digest: Digest,
    #[serde(with = "private_bytes")]
    pub(crate) content: SecretBytes,
}

impl PreparedManagedCodexRequirements {
    #[must_use]
    pub fn content_len(&self) -> usize {
        self.content.len()
    }

    pub fn into_parts(self) -> (Digest, SecretBytes) {
        (self.integrity_digest, self.content)
    }
}

impl fmt::Debug for PreparedManagedCodexRequirements {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PreparedManagedCodexRequirements")
            .field("integrity_digest", &self.integrity_digest)
            .field("content", &"[REDACTED]")
            .finish()
    }
}

/// One opaque value delivered only to a named provider-side consumer. The
/// value is zeroed on drop and redacted in Debug. Serialization is exclusively
/// for private prepared-project delivery and storage.
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ForwardedSecret {
    pub(crate) projection_id: Id,
    pub(crate) target_claim_id_digest: Digest,
    pub(crate) consumer: String,
    #[serde(with = "private_bytes")]
    pub(crate) value: SecretBytes,
}

impl ForwardedSecret {
    #[must_use]
    pub fn projection_id(&self) -> &Id {
        &self.projection_id
    }

    #[must_use]
    pub fn consumer(&self) -> &str {
        &self.consumer
    }

    #[must_use]
    pub fn target_claim_id_digest(&self) -> &Digest {
        &self.target_claim_id_digest
    }

    pub fn into_parts(self) -> (Id, Digest, String, SecretBytes) {
        (
            self.projection_id,
            self.target_claim_id_digest,
            self.consumer,
            self.value,
        )
    }
}

impl fmt::Debug for ForwardedSecret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ForwardedSecret")
            .field("projection_id", &self.projection_id)
            .field("target_claim_id_digest", &self.target_claim_id_digest)
            .field("consumer", &self.consumer)
            .field("value", &"[REDACTED]")
            .finish()
    }
}

/// A selected official Codex authentication source. The host path is private
/// and deliberately absent from Debug and serialized contracts.
#[derive(Clone)]
pub struct AuthenticationIntent {
    pub(crate) delivery: AuthenticationDelivery,
    pub(crate) writable: bool,
    pub(crate) follow_symlink: bool,
    pub(crate) projection_id: Id,
    pub(crate) plan_fingerprint: Digest,
    pub(crate) target_claim_id_digest: Digest,
    pub(crate) source_path: PathBuf,
    pub(crate) target_path: String,
}

impl AuthenticationIntent {
    #[must_use]
    pub fn delivery(&self) -> AuthenticationDelivery {
        self.delivery
    }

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
            .field("delivery", &self.delivery)
            .field("projection_id", &self.projection_id)
            .field("plan_fingerprint", &self.plan_fingerprint)
            .field("target_claim_id_digest", &self.target_claim_id_digest)
            .field("source_path", &"[REDACTED]")
            .field("target_path", &self.target_path)
            .finish()
    }
}

/// How the selected auth file is delivered, independent of credential type.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum AuthenticationDelivery {
    Live,
    Copy,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct SourceVersion(String);

impl TryFrom<String> for SourceVersion {
    type Error = ProjectionError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(value)
    }
}
impl From<SourceVersion> for String {
    fn from(value: SourceVersion) -> Self {
        value.0
    }
}

impl SourceVersion {
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn parse(value: impl Into<String>) -> Result<Self, ProjectionError> {
        let value = value.into();
        let suffix = value
            .strip_prefix("auth-source-")
            .ok_or_else(|| ProjectionError::contract("the recorded source version is invalid"))?;
        if suffix.len() != 32 || !suffix.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(ProjectionError::contract(
                "the recorded source version is invalid",
            ));
        }
        Ok(Self(value))
    }

    pub(crate) fn random() -> Result<Self, ProjectionError> {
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
#[derive(Clone)]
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

    pub fn new_zeroizing(bytes: Zeroizing<Vec<u8>>) -> Result<Self, ProjectionError> {
        if bytes.is_empty() || bytes.len() > MAX_SECRET_BYTES {
            return Err(ProjectionError::source(
                "secret input is empty or outside its bounded contract",
            ));
        }
        Ok(Self(bytes))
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

    pub fn try_clone(&self) -> Result<Self, ProjectionError> {
        Ok(self.clone())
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

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AuthenticationSnapshot {
    pub(crate) projection_id: Id,
    pub(crate) plan_fingerprint: Digest,
    pub(crate) target_claim_id_digest: Digest,
    pub(crate) target_path: String,
    pub(crate) source_version: SourceVersion,
    pub(crate) prior_source_version: Option<SourceVersion>,
    pub(crate) integrity_digest: Digest,
    #[serde(with = "private_bytes")]
    pub(crate) secret: SecretBytes,
}

/// Authentication modes persisted by the pinned official Codex auth contract.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CodexAuthenticationMode {
    ApiKey,
    Chatgpt,
    ChatgptAuthTokens,
    Headers,
    AgentIdentity,
    PersonalAccessToken,
    BedrockApiKey,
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

    #[must_use]
    pub fn target_path(&self) -> &str {
        &self.target_path
    }

    pub fn try_clone_content(&self) -> Result<SecretBytes, ProjectionError> {
        self.secret.try_clone()
    }

    /// Read only the routing-relevant authentication discriminator. Secret
    /// values are skipped by the deserializer and never returned or logged.
    pub fn codex_authentication_mode(&self) -> Result<CodexAuthenticationMode, ProjectionError> {
        #[derive(Deserialize)]
        struct ModeProbe {
            #[serde(default)]
            auth_mode: Option<String>,
            #[serde(rename = "OPENAI_API_KEY", default)]
            openai_api_key: Option<serde::de::IgnoredAny>,
            #[serde(default)]
            personal_access_token: Option<serde::de::IgnoredAny>,
            #[serde(default)]
            bedrock_api_key: Option<serde::de::IgnoredAny>,
        }

        let probe: ModeProbe = self
            .secret
            .expose(|bytes| serde_json::from_slice(bytes))
            .map_err(|_| {
                ProjectionError::contract("the Codex authentication mode cannot be resolved")
            })?;
        let mode = match probe.auth_mode.as_deref() {
            Some("apikey") => CodexAuthenticationMode::ApiKey,
            Some("chatgpt") => CodexAuthenticationMode::Chatgpt,
            Some("chatgptAuthTokens") => CodexAuthenticationMode::ChatgptAuthTokens,
            Some("headers") => CodexAuthenticationMode::Headers,
            Some("agentIdentity") => CodexAuthenticationMode::AgentIdentity,
            Some("personalAccessToken") => CodexAuthenticationMode::PersonalAccessToken,
            Some("bedrockApiKey") => CodexAuthenticationMode::BedrockApiKey,
            Some(_) => {
                return Err(ProjectionError::contract(
                    "the Codex authentication mode is unsupported",
                ));
            }
            None if probe.personal_access_token.is_some() => {
                CodexAuthenticationMode::PersonalAccessToken
            }
            None if probe.bedrock_api_key.is_some() => CodexAuthenticationMode::BedrockApiKey,
            None if probe.openai_api_key.is_some() => CodexAuthenticationMode::ApiKey,
            None => CodexAuthenticationMode::Chatgpt,
        };
        Ok(mode)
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

    pub const fn contract(message: &'static str) -> Self {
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

    pub const fn source(message: &'static str) -> Self {
        Self {
            code: ProjectionErrorCode::SourceUnavailable,
            message,
            retryable: true,
        }
    }

    pub const fn context(message: &'static str) -> Self {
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

// Private input encoding does not make SecretBytes generally serializable.
// The outer admin frame bounds aggregate input; each captured file retains its
// existing 16 MiB bound. Zeroizing buffers also cover encoded credential text.
#[doc(hidden)]
pub mod private_bytes {
    use super::*;
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    pub fn serialize<S: serde::Serializer>(
        value: &SecretBytes,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let encoded = value.expose(|bytes| Zeroizing::new(STANDARD.encode(bytes)));
        serializer.serialize_str(&encoded)
    }
    pub fn deserialize<'de, D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> Result<SecretBytes, D::Error> {
        let encoded = Zeroizing::new(String::deserialize(deserializer)?);
        if encoded.len() > MAX_SECRET_BYTES.div_ceil(3) * 4 {
            return Err(serde::de::Error::custom(
                "prepared file exceeds its byte bound",
            ));
        }
        let bytes = Zeroizing::new(
            STANDARD
                .decode(encoded.as_bytes())
                .map_err(|_| serde::de::Error::custom("prepared file encoding is invalid"))?,
        );
        if bytes.len() > MAX_SECRET_BYTES {
            return Err(serde::de::Error::custom(
                "prepared file exceeds its byte bound",
            ));
        }
        Ok(SecretBytes::from_zeroizing(bytes))
    }
}
mod private_text {
    use super::*;
    pub fn serialize<S: serde::Serializer>(
        value: &Zeroizing<String>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(value)
    }
    pub fn deserialize<'de, D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Zeroizing<String>, D::Error> {
        let value = Zeroizing::new(String::deserialize(deserializer)?);
        if value.len() > 1024 * 1024 || value.contains('\0') {
            return Err(serde::de::Error::custom(
                "prepared environment value is invalid",
            ));
        }
        Ok(value)
    }
}

/// The safe descriptor retained in the existing environment operation record
/// so reconnect can remove only a formerly managed, unchanged target.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectionFileRecord {
    pub target_path: String,
    pub permissions: u32,
    pub integrity_digest: Digest,
}

impl From<&ProjectionFile> for ProjectionFileRecord {
    fn from(file: &ProjectionFile) -> Self {
        Self {
            target_path: file.target_path().to_owned(),
            permissions: file.permissions(),
            integrity_digest: file.integrity_digest().clone(),
        }
    }
}
