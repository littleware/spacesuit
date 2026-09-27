//! Accepted-plan-bound host input and authentication materialization.

mod compile;
mod contract;
mod kubeconfig;
mod prepare;
mod source;

pub(crate) use compile::{
    runtime_host_fetch_only_credentials, runtime_projection_contract, runtime_projection_omissions,
};
pub(crate) use prepare::runtime_managed_codex_requirements;

pub use compile::{
    compile_projection_manifest, compile_recorded_projection_manifest,
    configured_authentication_intent, projection_target_claims,
};
pub use contract::{
    AuthenticationCapture, AuthenticationDelivery, AuthenticationIntent,
    AuthenticationMaterialization, AuthenticationSnapshot, AuthenticationWarning, BoundGitContext,
    CodexAuthenticationMode, ContextInjectionFile, ForwardedSecret, MaterializationReceipt,
    OpaqueHandle, PreparedGitContext, PreparedManagedCodexRequirements, PreparedProjectionSet,
    ProjectionDescriptor, ProjectionEnvironment, ProjectionError, ProjectionErrorCode,
    ProjectionFile, ProjectionManifest, ProjectionMount, ProjectionSourceKind,
    ProjectionTargetMechanism, RefreshAction, RefreshDecision, RefreshWarning, RuntimeInputKind,
    RuntimeInputReference, RuntimeLiveBinding, SecretBytes, SourceState, SourceVersion,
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
