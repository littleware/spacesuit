mod envelope;
mod facade;
mod image_layout;
mod provider;
mod runtime;
pub use image_layout::ImageRootLayout;
pub use runtime::{
    CapturedExecResult, ContainerImage, DevContainerAttachIdentity, RuntimeRadioSshEndpoint,
    RuntimeSshEndpoint, RuntimeSshReady,
};
pub use runtime::{
    ClonePhase, CloneProgress, LaunchProgressEvent, LaunchProgressObserver, LaunchStage,
    RuntimeEffect, RuntimeEffectResponse, RuntimeProgressRecorder, RuntimeProvider,
    RuntimeRecoveryObservation, effect_identity,
};
pub use runtime::{
    RuntimeResources, RuntimeTarget, normalize_ed25519_public_key, restricted_radio_authorized_key,
};

pub use envelope::{
    PROVIDER_ENVELOPE_CONFORMANCE_FINGERPRINT, PROVIDER_ENVELOPE_VERSION,
    ProviderComponentPlanBinding, ProviderError, ProviderErrorCategory, ProviderKind,
    ProviderOperation, ProviderRequestEnvelope, ProviderResponseEnvelope, ResourceReceipt,
};
pub use facade::invoke;
pub use provider::{
    Provider, ProviderDiagnostic, ProviderFailure, ProviderRequest, ProviderResponse,
};

use crate::host_control::ProviderDisposition;

#[derive(Clone, Copy, Debug, serde::Deserialize, Eq, PartialEq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderStatus {
    Succeeded,
    Failed,
    Partial,
    Unsupported,
}

/// Physical state of an installation service; readiness is observed by its
/// backend, while the native commands share the same presentation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RuntimeServiceStatus {
    Absent,
    Stopped,
    Stopping,
    Starting,
    Healthy,
    Unhealthy,
}

impl From<ProviderStatus> for ProviderDisposition {
    fn from(value: ProviderStatus) -> Self {
        match value {
            ProviderStatus::Succeeded => Self::Succeeded,
            ProviderStatus::Failed => Self::Failed,
            ProviderStatus::Partial => Self::Partial,
            ProviderStatus::Unsupported => Self::Unsupported,
        }
    }
}

pub use runtime::{
    AppServerRequest, CapturedExecRequest, CodexUpdateRequest, DeletionObservation,
    DeletionOutcome, removal_preview,
};

pub use runtime::RuntimePackageActivation;

pub use runtime::{RuntimeConnection, RuntimeTransportAccess};

pub use runtime::{RuntimeWorkspaceRequest, materialize_projections};

pub use runtime::RuntimeExit;

pub use runtime::RuntimeDiscovery;

pub use runtime::RuntimeHubAccess;

pub use runtime::{RuntimePhaseTiming, at_step, effect_failure, launch_operation_id};
