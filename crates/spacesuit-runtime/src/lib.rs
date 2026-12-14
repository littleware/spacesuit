//! Shared Controller, preparation and lifecycle orchestration.

mod codex_live_update;
mod codex_preparation;
pub mod codex_update;
pub mod installation;
mod live_auth;
pub mod native_inputs;
pub mod native_kubernetes;
pub mod preparation;
mod project;
pub mod registration;
mod runtime_control;

use spacesuit_core::{
    backend::{ContainerImage, DevContainerAttachIdentity, RuntimeSshEndpoint, RuntimeSshReady},
    codex::{AppServerProcess, CodexRuntimeIdentity},
    operations::TargetArchitecture,
};
#[cfg(test)]
use spacesuit_provider_docker::{
    CapturedExecRequest, CodexUpdateRequest, DockerDaemonMode, DockerNetworkAccess,
    FoundationRejection, FoundationRejectionCode, RemoveWorkspaceRequest,
};
use spacesuit_provider_docker::{DockerResourceSet, codex_image_job};

pub use codex_preparation::{CodexUpdatePhase, CodexUpdateStatus};
pub use project::{MAX_PREPARED_PROJECT_BYTES, PreparedLaunch, PreparedProject};
pub use runtime_control::{
    ControllerAdminRequest, ControllerAdminResponse, ControllerEnvironmentFence,
    ControllerUnregistrationFences, DOCKER_RUNTIME_BACKEND_KIND, EnvironmentReadinessRegistration,
    ExecInputSelection, FreshEnvironmentImport, FreshHostResult, LaunchedEnvironment,
    PolicyObservation, PreparedInputComparisonOutcome, RUNTIME_REALIZATION_VERSION,
    RuntimeControllerService, RuntimeRealization, WorkspaceReady,
};

mod administration;
pub use administration::{
    ControllerAdministration, HubAdministration, KubernetesControllerAdministration,
};

mod tunnel;
pub use tunnel::{
    REMOTE_AUTH_TOKEN_ENV, RemoteClientExit, RemoteTunnel, app_server_requests, app_server_session,
    pair_remote, run_native_remote_client,
};

pub use tunnel::register_remote_project;

mod inventory;
pub use inventory::{EnvironmentSummary, ListReport, ListedProject, UnfinishedEnvironmentSummary};
