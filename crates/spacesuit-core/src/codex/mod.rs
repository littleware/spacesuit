//! Official Codex interaction contracts used by the host controller.

mod arguments;
mod error;
mod headless;
mod project;
mod remote;
mod remote_setup;

pub use arguments::{ArgumentPassthrough, protect_remote_arguments};
pub use error::{CodexError, CodexErrorCode};
pub use headless::{
    CODEX_EVENT_SCHEMA, CodexEventEnvelope, HeadlessBackpressureReason, HeadlessEventCollector,
    HeadlessInput, HeadlessInputKind, HeadlessInvocation, HeadlessOutputAccounting,
    HeadlessOutputLimits, HeadlessOutputMode, HeadlessRun, HeadlessRunState, HeadlessTermination,
    MAX_HEADLESS_PROMPT_BYTES, ObservedProcessTermination, PreparedHeadlessInvocation,
};
pub use project::{ensure_workspace_project, find_workspace_project};
pub use remote::{RemotePairing, RemoteStatus, remote_control_error};
pub use remote_setup::{
    RemoteSetup, RemoteSetupRequest, RemoteSetupStep, RemoteSetupUpdate, RemoteSignIn,
};

mod runtime;
pub use runtime::{
    AppServerProcess, CodexRuntimeIdentity, DrainIdentity, MAXIMUM_PACKAGE_BYTES,
    OfficialCodexRelease, PreparedPackage, ProcessLifetime, is_newer, parse_release,
};
pub mod image;
pub mod package;
pub mod process;
