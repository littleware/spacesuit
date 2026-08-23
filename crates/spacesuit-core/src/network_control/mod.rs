//! Exact, fail-closed network policy compilation and verification.

mod compile;
mod contract;
mod error;
mod managed_routes;
mod quiescence;
mod services;
mod verification;

pub use compile::{
    CompiledNetworkControlPlans, NetworkCompilationInputs, compile_network_control,
    compile_network_policy,
};
pub use contract::*;
pub use error::{NetworkError, NetworkErrorCode};
pub use managed_routes::*;
pub use quiescence::*;
pub use services::*;
pub use verification::*;
