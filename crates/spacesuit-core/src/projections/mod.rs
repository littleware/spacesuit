//! Accepted-plan-bound host input and authentication materialization.

mod compile;
mod contract;
mod current_inputs;
mod kubeconfig;
pub mod materialize;
mod prepare;
mod source;

/// Exact optional personal instruction copies; upstream Codex owns precedence.
pub const PERSONAL_CODEX_INSTRUCTION_FILES: [(&str, &str); 2] = [
    ("codex-personal-agents", "AGENTS.md"),
    ("codex-personal-override", "AGENTS.override.md"),
];

pub use compile::{
    compile_projection_manifest, compile_recorded_projection_manifest,
    configured_authentication_delivery, configured_authentication_intent, prepare_live_mounts,
    projection_target_claims, validate_prepared_projections,
};
#[doc(hidden)]
pub use contract::private_bytes;
pub use contract::{
    AuthenticationCapture, AuthenticationDelivery, AuthenticationIntent,
    AuthenticationMaterialization, AuthenticationSnapshot, AuthenticationWarning, BoundGitContext,
    CodexAuthenticationMode, ContextInjectionFile, CurrentProjectionInputs, ForwardedSecret,
    MaterializationReceipt, OpaqueHandle, PreparedGitContext, PreparedManagedCodexRequirements,
    PreparedProjectionSet, ProjectionDescriptor, ProjectionEntryType, ProjectionEnvironment,
    ProjectionError, ProjectionErrorCode, ProjectionFile, ProjectionManifest, ProjectionMount,
    ProjectionSourceKind, ProjectionTargetMechanism, RefreshAction, RefreshDecision,
    RefreshWarning, SecretBytes, SourceState, SourceVersion,
};
pub use current_inputs::{
    capture_current_projection_inputs, current_projection_inputs_from_prepared,
    prepared_projection_inputs_equal,
};
pub use prepare::{
    ConfiguredSecretManager, configured_git_context_declarations,
    prepare_generated_projection_files, prepare_git_context_checkout, prepare_projection_set,
    prepare_projection_set_with_git_contexts_and_manager, prepare_projection_set_with_manager,
    resolve_declared_forward_secret, resolve_declared_ssh_material,
};
pub use source::{
    capture_authentication, inspect_authentication_source, prepare_authentication_mount,
};

pub use contract::ProjectionFileRecord;
