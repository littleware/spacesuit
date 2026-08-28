//! Official Codex interaction contracts used by the host controller.

mod arguments;
mod error;
mod headless;

pub use arguments::{ArgumentPassthrough, protect_remote_arguments};
pub use error::{CodexError, CodexErrorCode};
pub use headless::{
    CODEX_EVENT_SCHEMA, CodexEventEnvelope, HeadlessBackpressureReason, HeadlessEventCollector,
    HeadlessInput, HeadlessInputKind, HeadlessInvocation, HeadlessOutputAccounting,
    HeadlessOutputLimits, HeadlessOutputMode, HeadlessRun, HeadlessRunState, HeadlessTermination,
    MAX_HEADLESS_PROMPT_BYTES, ObservedProcessTermination, PreparedHeadlessInvocation,
};
