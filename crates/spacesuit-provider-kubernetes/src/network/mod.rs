//! One-target namespace engine protocol and physical namespace effects.
mod client;
pub(crate) use client::{frame_failure, unavailable as engine_unavailable, validate_hello};
mod contract;
#[cfg(target_os = "linux")]
pub mod engine;
mod inventory;
#[cfg(test)]
mod live_tests;
#[cfg(target_os = "linux")]
mod namespace;
pub mod policy;
mod wire;

pub use contract::*;
pub use inventory::PrimaryNetworkFacts;
pub use wire::{
    MAX_ENGINE_FRAME_BYTES, MAX_ENGINE_JSON_DEPTH, read_engine_frame, write_engine_frame,
};
