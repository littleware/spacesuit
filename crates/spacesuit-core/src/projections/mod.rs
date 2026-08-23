//! Accepted-plan-bound host input and authentication materialization.

mod compile;
mod contract;
mod kubeconfig;
mod source;

pub use compile::{compile_projection_manifest, projection_target_claims};
pub use contract::{
    AuthenticationCapture, AuthenticationIntent, AuthenticationMaterialization,
    AuthenticationSnapshot, AuthenticationWarning, MaterializationReceipt, OpaqueHandle,
    ProjectionDescriptor, ProjectionError, ProjectionErrorCode, ProjectionManifest,
    ProjectionSourceKind, ProjectionTargetMechanism, RefreshAction, RefreshDecision,
    RefreshWarning, SecretBytes, SourceState, SourceVersion,
};
pub use kubeconfig::{KubeconfigSnapshot, ProjectKubeconfigTemplate, capture_kubeconfig};
pub use source::capture_authentication;
