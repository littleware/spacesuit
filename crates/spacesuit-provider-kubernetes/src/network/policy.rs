//! Fixed policy-Pod input and private local control. No project files,
//! credentials, hosting credentials, shell or public control endpoint.
#[cfg(target_os = "linux")]
mod process;
#[cfg(target_os = "linux")]
pub use process::{health, request, serve};

use super::PrimaryNetworkFacts;
use crate::{ClusterNetwork, KubernetesError, ObjectUid};
use serde::{Deserialize, Serialize};
use spacesuit_admission_supervisor::SecurityFacts;
use spacesuit_core::{
    configuration::Digest,
    host_control::Id,
    network_control::{
        EffectiveNetworkInput, KubernetesNetworkObservation, KubernetesNetworkTarget,
        KubernetesPolicyListenerBinding, NetworkPolicyPlan, NetworkProvider,
        kubernetes_policy_routes,
    },
};

pub(crate) const BINARY: &str = "/usr/local/bin/spacesuit-runtime-controller";
pub(crate) const CONFIGURATION: &str = "/etc/spacesuit/policy.json";

/// Only the fixed request entrypoint uses this status, with no output bytes.
pub const TRANSPORT_UNAVAILABLE_EXIT_CODE: i32 = 75;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PolicyRequestOutcome {
    Complete,
    TransportUnavailable,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PolicyConfiguration {
    pub runtime_id: Id,
    pub namespace_uid: ObjectUid,
    pub environment_id: Id,
    pub input: EffectiveNetworkInput,
    pub network: ClusterNetwork,
}

impl PolicyConfiguration {
    pub fn validate(&self) -> Result<(), KubernetesError> {
        let invalid = || super::contract::mismatch("policy configuration is invalid");
        self.input.validate().map_err(|_| invalid())?;
        self.network.validate()?;
        if self.input.routes.len() > 256
            || self.input.governed_origins.len() > 64
            || self.input.governed_origins.iter().any(|origin| {
                origin.provider != NetworkProvider::KubernetesHosting
                    || origin.ownership_id.as_str() != self.environment_id.as_str()
            })
        {
            return Err(invalid());
        }
        kubernetes_policy_routes(&self.input).map_err(|_| invalid())?;
        Ok(())
    }

    pub fn digest(&self) -> Result<Digest, KubernetesError> {
        Digest::of_json(&serde_json::json!(self))
            .map_err(|_| super::contract::mismatch("policy configuration cannot be canonicalized"))
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PolicyActivation {
    pub nonce: Digest,
    pub policy: NetworkPolicyPlan,
    pub baseline: KubernetesNetworkObservation,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum PolicyRequest {
    Inspect,
    Activate(Box<PolicyActivation>),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PolicyObservation {
    pub configuration_digest: Digest,
    pub nonce: Digest,
    pub executable_digest: Digest,
    pub network: PrimaryNetworkFacts,
    pub security: SecurityFacts,
    pub healthy: bool,
    pub binding: Option<KubernetesPolicyListenerBinding>,
    pub peer: Option<KubernetesNetworkTarget>,
}
