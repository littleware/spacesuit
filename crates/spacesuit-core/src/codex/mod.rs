//! Official Codex release-pair and interactive-session contracts.

mod arguments;
mod contract;
mod error;
mod headless;
mod release;

pub use arguments::{ArgumentPassthrough, protect_remote_arguments};
pub use contract::{
    AcceptedCompatibilityEvidence, Architecture, AuthenticationBinding, CacheDisposition,
    CodexPair, CompatibilityCorpusKey, ExactRelease, NativePlatform, ReleasePairKey,
    ResolutionBasis, SessionHandle, SessionLaunch, SessionState, TransportHandle, TransportState,
    VerifiedArtifact, VersionSelector,
};
pub use error::{CodexError, CodexErrorCode};
pub use headless::{
    CODEX_EVENT_SCHEMA, CodexEventEnvelope, HeadlessBackpressureReason, HeadlessEventCollector,
    HeadlessInput, HeadlessInputKind, HeadlessInvocation, HeadlessOutputAccounting,
    HeadlessOutputLimits, HeadlessOutputMode, HeadlessRun, HeadlessRunState, HeadlessTermination,
    MAX_HEADLESS_PROMPT_BYTES, ObservedProcessTermination, PreparedHeadlessInvocation,
};
pub use release::{
    AcquiredAsset, AssetPackaging, AssetRole, GithubReleaseSource, OfficialAsset, OfficialRelease,
    ReleaseAssetNames, ReleaseMetadataSource, ResolvedArtifacts, resolve_official_pair,
};

/// SHA-256 of the canonical `IFC-CODEX-SESSION-001` provider bundle used by
/// this implementation. The ignored specification remains the source of truth.
pub const CODEX_CONTRACT_SCHEMA_DIGEST: &str =
    "sha256:c26e471e212c89b07bfc518909280d0bf2d372ac9dde94e61079b5a600a01100";
