#![forbid(unsafe_code)]

//! Restricted, provider-neutral access to one existing Spacesuit app-server.
//!
//! This crate deliberately has no environment lifecycle, shell, discovery,
//! network-listener, or provider API. A controller supplies the immutable
//! identity, exact app-server socket, and owned file roots before the process
//! starts.

mod app_server;
mod client;
mod engine;
mod error;
mod files;
mod protocol;

pub use app_server::{AppServerPoll, AppServerPort};
pub use client::{SessionClient, SessionReply};
pub use engine::{REPLAY_RESPONSE_BYTES_MAX, REPLAY_RESPONSE_COUNT_MAX, SessionEngine};
pub use error::{SessionError, SessionErrorCode};
pub use files::{CollectedResult, OwnedFileStore, ResultFile};
pub use protocol::{
    APP_SERVER_FRAME_MAX, AgentSessionIdentity, CONTRACT_VERSION, Digest, FrameReader, FrameWriter,
    HEADER_MAX, Identifier, Operation, REQUEST_BODY_MAX, RESPONSE_BODY_MAX, ResponseOutcome,
    SessionAccepted, SessionHello, SessionRequest, SessionResponse, decode_strict_json,
    request_digest,
};
