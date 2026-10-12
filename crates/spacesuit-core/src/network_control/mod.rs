//! Exact, fail-closed network policy compilation and verification.

mod baseline;
mod codex_endpoints;
mod compile;
mod contract;
mod error;
mod kernel;
mod kubernetes;
mod managed_routes;
mod quiescence;
mod services;
mod verification;

pub use baseline::*;
pub use codex_endpoints::resolve_active_codex_egress;
pub use compile::{
    CompiledNetworkControlPlans, NetworkCompilationInputs, compile_kubernetes_network_control,
    compile_network_control, compile_network_input, compile_network_policy, kubernetes_policy_id,
};
pub use contract::*;
pub use error::{NetworkError, NetworkErrorCode};
pub use kernel::*;
pub use kubernetes::*;
pub use managed_routes::*;
pub use quiescence::*;
pub use services::*;
pub use verification::*;
