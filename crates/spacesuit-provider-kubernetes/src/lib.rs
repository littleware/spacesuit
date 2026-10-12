//! Kubernetes physical effects and transport for the shared runtime.
//! SPEC-BACKEND-KUBERNETES-001-HOSTING / IFC-BACKEND-KUBERNETES-PROVIDER-001.
mod client;
mod contract;
mod discovery;
mod error;
mod hub_control;
mod inputs;
mod installation;
pub mod network;
mod observation;
mod request;
mod resources;
mod runtime;
mod target;
mod transport;

pub use client::KubernetesClient;
pub use contract::*;
pub use discovery::KubernetesDiscovery;
pub use error::{KubernetesError, KubernetesReason};
pub use hub_control::HubControlClient;
pub use inputs::*;
pub use installation::tls::ControlCertificates;
pub use installation::{
    CONTROL_PORT, CONTROL_TLS_DIRECTORY, ClusterFacts, DEPLOYMENT_FILE, InstallationNamespaceRole,
    InstallationNamespaces, InstallationObject, InstallationRemovalTargets, NodeRemovalTargets,
};
pub use observation::*;
pub use request::*;
pub use resources::{
    KubernetesResourceSet, ResourceApiGroup, ResourceHandle, ResourceKind, ResourceOwner,
    ResourceScope, resource_label, resource_name,
};
pub use runtime::{KubernetesRuntimeProvider, KubernetesWorkspaceExporter};
pub use target::KubernetesTarget;
pub use transport::{KubernetesStream, PodSelection};

#[cfg(test)]
#[path = "../tests/support/mod.rs"]
mod test_support;
