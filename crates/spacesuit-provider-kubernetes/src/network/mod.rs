//! One-target namespace engine protocol and physical namespace effects.
mod client;
mod contract;
#[cfg(target_os = "linux")]
pub mod engine;
mod inventory;
#[cfg(target_os = "linux")]
mod namespace;
pub mod policy;
mod wire;

pub use contract::*;
pub use inventory::PrimaryNetworkFacts;
pub use wire::{
    MAX_ENGINE_FRAME_BYTES, MAX_ENGINE_JSON_DEPTH, read_engine_frame, write_engine_frame,
};

#[cfg(test)]
mod live_tests;
