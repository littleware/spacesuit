use std::{fmt, str::FromStr};

use serde::{Deserialize, Deserializer, Serialize};

use crate::{configuration::Digest, host_control::Id};

use super::{CodexError, CodexErrorCode};

#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize)]
#[serde(transparent)]
pub struct ExactRelease(String);

impl ExactRelease {
    pub fn new(value: impl Into<String>) -> Result<Self, CodexError> {
        let value = value.into();
        if valid_semver(&value) {
            Ok(Self(value))
        } else {
            Err(CodexError::new(
                CodexErrorCode::ReleaseNotFound,
                false,
                "Codex version must be one exact SemVer release",
            ))
        }
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for ExactRelease {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Self::new(String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

impl fmt::Display for ExactRelease {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum VersionSelector {
    Latest,
    Exact { release: ExactRelease },
}

impl VersionSelector {
    pub fn parse(value: &str) -> Result<Self, CodexError> {
        if value == "latest" {
            Ok(Self::Latest)
        } else {
            ExactRelease::new(value).map(|release| Self::Exact { release })
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub enum NativePlatform {
    #[serde(rename = "macos")]
    Macos,
    #[serde(rename = "windows", alias = "windows-11")]
    Windows,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Architecture {
    Arm64,
    Amd64,
}

#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReleasePairKey {
    release: ExactRelease,
    native_platform: NativePlatform,
    environment_platform: EnvironmentPlatform,
    architecture: Architecture,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum EnvironmentPlatform {
    Linux,
}

impl ReleasePairKey {
    pub fn new(
        release: ExactRelease,
        native_platform: NativePlatform,
        architecture: Architecture,
    ) -> Result<Self, CodexError> {
        if native_platform == NativePlatform::Windows && architecture != Architecture::Amd64 {
            return Err(CodexError::new(
                CodexErrorCode::PairMismatch,
                false,
                "Windows Codex Remote requires the supported amd64 host cell",
            ));
        }
        Ok(Self {
            release,
            native_platform,
            environment_platform: EnvironmentPlatform::Linux,
            architecture,
        })
    }

    pub fn for_current_host(release: ExactRelease) -> Result<Self, CodexError> {
        let platform = if cfg!(target_os = "windows") {
            NativePlatform::Windows
        } else if cfg!(target_os = "macos") {
            NativePlatform::Macos
        } else {
            return Err(CodexError::new(
                CodexErrorCode::PairMismatch,
                false,
                "the native host is not a supported Codex release-pair cell",
            ));
        };
        let architecture = if cfg!(target_arch = "aarch64") {
            Architecture::Arm64
        } else if cfg!(target_arch = "x86_64") {
            Architecture::Amd64
        } else {
            return Err(CodexError::new(
                CodexErrorCode::PairMismatch,
                false,
                "the native host architecture is not supported",
            ));
        };
        Self::new(release, platform, architecture)
    }

    #[must_use]
    pub fn release(&self) -> &ExactRelease {
        &self.release
    }

    #[must_use]
    pub const fn native_platform(&self) -> NativePlatform {
        self.native_platform
    }

    #[must_use]
    pub const fn architecture(&self) -> Architecture {
        self.architecture
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ResolutionBasis {
    Latest,
    Exact,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum CacheDisposition {
    FreshDiscovery,
    ExactPinCache,
    LastVerifiedDiscoveryOutage,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ArtifactRole {
    NativeClient,
    LinuxCodexRuntime,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VerifiedArtifact {
    role: ArtifactRole,
    digest: Digest,
}

impl VerifiedArtifact {
    #[must_use]
    pub const fn new(role: ArtifactRole, digest: Digest) -> Self {
        Self { role, digest }
    }

    #[must_use]
    pub const fn role(&self) -> ArtifactRole {
        self.role
    }

    #[must_use]
    pub fn digest(&self) -> &Digest {
        &self.digest
    }
}

impl Serialize for VerifiedArtifact {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use serde::ser::SerializeStruct as _;
        let mut value = serializer.serialize_struct("VerifiedArtifact", 4)?;
        value.serialize_field(
            "role",
            match self.role {
                ArtifactRole::NativeClient => "native-client",
                ArtifactRole::LinuxCodexRuntime => "linux-codex-runtime",
            },
        )?;
        value.serialize_field("digest", &self.digest)?;
        value.serialize_field("source", "official")?;
        value.serialize_field("verified", &true)?;
        value.end()
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexPair {
    kind: PairKind,
    pair_key: ReleasePairKey,
    resolution_basis: ResolutionBasis,
    native_client: VerifiedArtifact,
    environment_runtime: VerifiedArtifact,
    resolved_at: String,
    cache_disposition: CacheDisposition,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
enum PairKind {
    #[serde(rename = "codex-pair")]
    CodexPair,
}

impl CodexPair {
    pub fn new(
        pair_key: ReleasePairKey,
        resolution_basis: ResolutionBasis,
        native_digest: Digest,
        linux_digest: Digest,
        resolved_at: impl Into<String>,
        cache_disposition: CacheDisposition,
    ) -> Result<Self, CodexError> {
        let resolved_at = resolved_at.into();
        validate_timestamp(&resolved_at)?;
        Ok(Self {
            kind: PairKind::CodexPair,
            pair_key,
            resolution_basis,
            native_client: VerifiedArtifact::new(ArtifactRole::NativeClient, native_digest),
            environment_runtime: VerifiedArtifact::new(
                ArtifactRole::LinuxCodexRuntime,
                linux_digest,
            ),
            resolved_at,
            cache_disposition,
        })
    }

    #[must_use]
    pub fn pair_key(&self) -> &ReleasePairKey {
        &self.pair_key
    }

    #[must_use]
    pub fn native_client(&self) -> &VerifiedArtifact {
        &self.native_client
    }

    #[must_use]
    pub fn environment_runtime(&self) -> &VerifiedArtifact {
        &self.environment_runtime
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompatibilityCorpusKey {
    version: Id,
    digest: Digest,
}

impl CompatibilityCorpusKey {
    #[must_use]
    pub const fn new(version: Id, digest: Digest) -> Self {
        Self { version, digest }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AcceptedCompatibilityEvidence {
    kind: CompatibilityKind,
    pair: CodexPair,
    corpus_key: CompatibilityCorpusKey,
    verdict: CompatibilityVerdict,
    evidence_id: Id,
    evaluated_at: String,
    accepted_at: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
enum CompatibilityKind {
    #[serde(rename = "compatibility-evidence")]
    CompatibilityEvidence,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
enum CompatibilityVerdict {
    #[serde(rename = "compatible")]
    Compatible,
}

impl AcceptedCompatibilityEvidence {
    pub fn new(
        pair: CodexPair,
        corpus_key: CompatibilityCorpusKey,
        evidence_id: Id,
        evaluated_at: impl Into<String>,
        accepted_at: impl Into<String>,
    ) -> Result<Self, CodexError> {
        let evaluated_at = evaluated_at.into();
        let accepted_at = accepted_at.into();
        validate_timestamp(&evaluated_at)?;
        validate_timestamp(&accepted_at)?;
        Ok(Self {
            kind: CompatibilityKind::CompatibilityEvidence,
            pair,
            corpus_key,
            verdict: CompatibilityVerdict::Compatible,
            evidence_id,
            evaluated_at,
            accepted_at,
        })
    }

    #[must_use]
    pub fn pair(&self) -> &CodexPair {
        &self.pair
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum AuthenticationBinding {
    Snapshot { snapshot_id: Id },
    None { reason: NoAuthenticationReason },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum NoAuthenticationReason {
    NotConfigured,
    SourceUnavailable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum TransportState {
    Creating,
    Ready,
    Disconnected,
    Blocked,
    Closed,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TransportHandle {
    AppServerStdio {
        transport_id: Id,
        app_server_instance_id: Id,
        process_generation: u64,
        environment_id: Id,
        primary_container_id: Id,
        state: TransportState,
    },
    AppServerWebsocket {
        transport_id: Id,
        app_server_instance_id: Id,
        process_generation: u64,
        environment_id: Id,
        primary_container_id: Id,
        authentication_handle: Id,
        state: TransportState,
    },
}

impl TransportHandle {
    pub fn websocket(
        transport_id: Id,
        app_server_instance_id: Id,
        process_generation: u64,
        environment_id: Id,
        primary_container_id: Id,
        authentication_handle: Id,
        state: TransportState,
    ) -> Result<Self, CodexError> {
        let value = Self::AppServerWebsocket {
            transport_id,
            app_server_instance_id,
            process_generation,
            environment_id,
            primary_container_id,
            authentication_handle,
            state,
        };
        value.validate()?;
        Ok(value)
    }

    pub fn validate(&self) -> Result<(), CodexError> {
        let generation = match self {
            Self::AppServerStdio {
                process_generation, ..
            }
            | Self::AppServerWebsocket {
                process_generation, ..
            } => process_generation,
        };
        if *generation == 0 {
            Err(CodexError::new(
                CodexErrorCode::PairMismatch,
                false,
                "app-server process generation must be positive",
            ))
        } else {
            Ok(())
        }
    }
}

impl Serialize for TransportHandle {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use serde::ser::SerializeStruct as _;

        match self {
            Self::AppServerStdio {
                transport_id,
                app_server_instance_id,
                process_generation,
                environment_id,
                primary_container_id,
                state,
            } => {
                let mut value = serializer.serialize_struct("TransportHandle", 11)?;
                value.serialize_field("transportId", transport_id)?;
                value.serialize_field("kind", "app-server-stdio")?;
                value.serialize_field("appServerInstanceId", app_server_instance_id)?;
                value.serialize_field("processGeneration", process_generation)?;
                value.serialize_field("environmentId", environment_id)?;
                value.serialize_field("primaryContainerId", primary_container_id)?;
                value.serialize_field("listener", "none")?;
                value.serialize_field("client", "host-radio-controller")?;
                value.serialize_field("clientLocation", "trusted-host")?;
                value.serialize_field("bridge", "backend-exec-attach")?;
                value.serialize_field("state", state)?;
                value.end()
            }
            Self::AppServerWebsocket {
                transport_id,
                app_server_instance_id,
                process_generation,
                environment_id,
                primary_container_id,
                authentication_handle,
                state,
            } => {
                let mut value = serializer.serialize_struct("TransportHandle", 11)?;
                value.serialize_field("transportId", transport_id)?;
                value.serialize_field("kind", "app-server-websocket")?;
                value.serialize_field("appServerInstanceId", app_server_instance_id)?;
                value.serialize_field("processGeneration", process_generation)?;
                value.serialize_field("environmentId", environment_id)?;
                value.serialize_field("primaryContainerId", primary_container_id)?;
                value.serialize_field("endpointScope", "host-loopback")?;
                value.serialize_field("authenticationHandle", authentication_handle)?;
                value.serialize_field("tunnel", "authenticated-backend-raw-tunnel")?;
                value.serialize_field("clients", &["remote-tui"])?;
                value.serialize_field("state", state)?;
                value.end()
            }
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionLaunch {
    session_id: Id,
    compatibility: AcceptedCompatibilityEvidence,
    workspace_id: Id,
    authentication: AuthenticationBinding,
    transport: TransportHandle,
    mode: SessionMode,
    arguments: super::ArgumentPassthrough,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum SessionMode {
    Interactive,
}

impl SessionLaunch {
    pub fn interactive(
        session_id: Id,
        compatibility: AcceptedCompatibilityEvidence,
        workspace_id: Id,
        authentication: AuthenticationBinding,
        transport: TransportHandle,
        arguments: super::ArgumentPassthrough,
    ) -> Result<Self, CodexError> {
        transport.validate()?;
        Ok(Self {
            session_id,
            compatibility,
            workspace_id,
            authentication,
            transport,
            mode: SessionMode::Interactive,
            arguments,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionState {
    Starting,
    Attached,
    Detached,
    Reconnecting,
    Blocked,
    Completed,
    Failed,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionHandle {
    session_id: Id,
    thread_ref: String,
    pair_key: ReleasePairKey,
    environment_id: Id,
    primary_container_id: Id,
    app_server_instance_id: Id,
    state: SessionState,
    durability: SessionDurability,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum SessionDurability {
    Durable,
}

impl SessionHandle {
    pub fn new(
        session_id: Id,
        thread_ref: impl Into<String>,
        pair_key: ReleasePairKey,
        environment_id: Id,
        primary_container_id: Id,
        app_server_instance_id: Id,
        state: SessionState,
    ) -> Result<Self, CodexError> {
        let thread_ref = thread_ref.into();
        if thread_ref.len() < 16 || thread_ref.len() > 1024 {
            return Err(CodexError::new(
                CodexErrorCode::PairMismatch,
                false,
                "Codex thread reference is outside its opaque contract",
            ));
        }
        Ok(Self {
            session_id,
            thread_ref,
            pair_key,
            environment_id,
            primary_container_id,
            app_server_instance_id,
            state,
            durability: SessionDurability::Durable,
        })
    }
}

fn valid_semver(value: &str) -> bool {
    let (core_and_pre, build) = value
        .split_once('+')
        .map_or((value, None), |(left, right)| (left, Some(right)));
    if build.is_some_and(|part| !valid_identifiers(part, false)) {
        return false;
    }
    let (core, pre) = core_and_pre
        .split_once('-')
        .map_or((core_and_pre, None), |(left, right)| (left, Some(right)));
    if pre.is_some_and(|part| !valid_identifiers(part, true)) {
        return false;
    }
    let mut numbers = core.split('.');
    let valid = (0..3).all(|_| numbers.next().is_some_and(valid_numeric));
    valid && numbers.next().is_none()
}

fn valid_numeric(value: &str) -> bool {
    !value.is_empty()
        && value.bytes().all(|byte| byte.is_ascii_digit())
        && (value == "0" || !value.starts_with('0'))
}

fn valid_identifiers(value: &str, numeric_leading_zero_forbidden: bool) -> bool {
    !value.is_empty()
        && value.split('.').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
                && (!numeric_leading_zero_forbidden
                    || !part.bytes().all(|byte| byte.is_ascii_digit())
                    || valid_numeric(part))
        })
}

fn validate_timestamp(value: &str) -> Result<(), CodexError> {
    jiff::Timestamp::from_str(value).map(|_| ()).map_err(|_| {
        CodexError::new(
            CodexErrorCode::PairMismatch,
            false,
            "Codex timestamp is not RFC 3339",
        )
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::{configuration::Digest, host_control::Id};

    use super::{
        Architecture, CacheDisposition, CodexPair, ExactRelease, NativePlatform, ReleasePairKey,
        ResolutionBasis, TransportHandle, TransportState, VersionSelector,
    };

    #[test]
    fn selector_accepts_only_latest_or_exact_semver() {
        for accepted in ["latest", "0.149.0", "1.2.3-alpha.1+build.7"] {
            assert!(VersionSelector::parse(accepted).is_ok(), "{accepted}");
        }
        for rejected in ["", "v0.149.0", "0.149", "0.149.x", "01.2.3", "beta"] {
            assert!(VersionSelector::parse(rejected).is_err(), "{rejected}");
        }
    }

    #[test]
    fn release_pair_is_one_closed_cross_platform_key() {
        let release = ExactRelease::new("0.149.0").unwrap();
        let pair = ReleasePairKey::new(
            release.clone(),
            NativePlatform::Windows,
            Architecture::Amd64,
        )
        .unwrap();
        assert_eq!(
            serde_json::to_value(&pair).unwrap()["nativePlatform"],
            "windows"
        );
        let legacy: ReleasePairKey = serde_json::from_value(json!({
            "release": "0.149.0",
            "nativePlatform": "windows-11",
            "environmentPlatform": "linux",
            "architecture": "amd64"
        }))
        .unwrap();
        assert_eq!(legacy.native_platform(), NativePlatform::Windows);
        assert!(
            ReleasePairKey::new(release, NativePlatform::Windows, Architecture::Arm64).is_err()
        );
    }

    #[test]
    fn pair_serialization_cannot_duplicate_asset_platform_fields() {
        let pair = CodexPair::new(
            ReleasePairKey::new(
                ExactRelease::new("0.149.0").unwrap(),
                NativePlatform::Macos,
                Architecture::Arm64,
            )
            .unwrap(),
            ResolutionBasis::Exact,
            Digest::of_text("native"),
            Digest::of_text("linux"),
            "2026-08-22T12:00:00Z",
            CacheDisposition::FreshDiscovery,
        )
        .unwrap();
        let value = serde_json::to_value(pair).unwrap();
        assert_eq!(value["pairKey"]["nativePlatform"], json!("macos"));
        assert_eq!(
            value["environmentRuntime"]["role"],
            json!("linux-codex-runtime")
        );
        assert!(value["environmentRuntime"].get("architecture").is_none());
        assert!(value["nativeClient"].get("release").is_none());
    }

    #[test]
    fn canonical_id_type_remains_usable_for_corpus_keys() {
        assert!(Id::new("wp006-corpus-v1").is_ok());
    }

    #[test]
    fn remote_transport_serializes_the_frozen_interface_constants() {
        let transport = TransportHandle::websocket(
            Id::new("transport-1").unwrap(),
            Id::new("app-server-1").unwrap(),
            1,
            Id::new("environment-1").unwrap(),
            Id::new("container-1").unwrap(),
            Id::new("authentication-1").unwrap(),
            TransportState::Ready,
        )
        .unwrap();
        assert_eq!(
            serde_json::to_value(transport).unwrap(),
            json!({
                "transportId": "transport-1",
                "kind": "app-server-websocket",
                "appServerInstanceId": "app-server-1",
                "processGeneration": 1,
                "environmentId": "environment-1",
                "primaryContainerId": "container-1",
                "endpointScope": "host-loopback",
                "authenticationHandle": "authentication-1",
                "tunnel": "authenticated-backend-raw-tunnel",
                "clients": ["remote-tui"],
                "state": "ready"
            })
        );
    }
}
