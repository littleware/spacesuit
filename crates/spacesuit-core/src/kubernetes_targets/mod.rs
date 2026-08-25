//! Exact external Kubernetes target contracts and configuration compilation.

mod compile;
mod contract;

pub use compile::{compile_kubernetes_targets, kubernetes_target_claims};
pub use contract::{
    AksAccessPlan, AksAuthenticationPath, AksEndpointMode, AksRegistryPath, CredentialProvider,
    ExternalKubernetesTarget, HostPathBase, HostPathSelection, KubernetesBoundaryIntent,
    KubernetesBoundaryKind, KubernetesBoundaryLimits, KubernetesBoundaryNetwork,
    KubernetesBoundaryPlan, KubernetesBoundaryQuota, KubernetesBoundaryResourceHandle,
    KubernetesBoundaryRule, KubernetesBoundaryVerb, KubernetesCredentialBinding,
    KubernetesCredentialMechanism, KubernetesProbeImage, KubernetesResourceSelector,
    KubernetesServerIdentity, KubernetesTargetDeclaration, KubernetesTargetError,
    KubernetesTargetErrorCode, KubernetesTargetInspectionFacts, KubernetesTargetKind,
    KubernetesTargetProbeResult, KubernetesTool, KubernetesToolKind, KubernetesToolOperation,
    KubernetesToolPlan, KubernetesToolSelection, KubernetesVersion, KubernetesVersionRange,
    OpaqueCredentialHandle, ProbeExpectation, ProbeKind, ProbeObservation,
};
