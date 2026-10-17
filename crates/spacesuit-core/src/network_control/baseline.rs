use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::configuration::Digest;

use super::{
    CidrNetwork, CompiledNetworkControlPlans, GovernedOrigin, IpAddress, NetworkError, NetworkId,
    NetworkProvider, PrivateControlIngress,
};

/// IFC-NETWORK-CONTROL-ENFORCEMENT-001: default Kubernetes isolation is not a
/// restricted destination policy or a verified containment claim.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BaselineIsolationPlan {
    pub policy_id: NetworkId,
    pub provider: NetworkProvider,
    pub workload_namespace_uid: String,
    pub system_namespace_uid: String,
    pub engine_namespace_uid: String,
    pub origins: Vec<GovernedOrigin>,
    pub protected_addresses: Vec<IpAddress>,
    pub protected_cidrs: Vec<CidrNetwork>,
    pub selected_dns_addresses: Vec<IpAddress>,
    pub private_control_ingress: Vec<PrivateControlIngress>,
    pub effective_policy_digest: Digest,
    pub interface_inventory_digest: Digest,
    pub default_egress: BaselineEgress,
    pub containment_claim: BaselineContainment,
    pub observation_failure: BaselineObservationFailure,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum BaselineEgress {
    AllowExceptProtectedTargets,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum BaselineContainment {
    None,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum BaselineObservationFailure {
    BlockNewAdmissionPreserveHealthyWork,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum NetworkPlan {
    BaselineIsolation(Box<BaselineIsolationPlan>),
    Restricted(Box<CompiledNetworkControlPlans>),
}

impl BaselineIsolationPlan {
    pub fn validate(&self) -> Result<(), NetworkError> {
        let uids = [
            &self.workload_namespace_uid,
            &self.system_namespace_uid,
            &self.engine_namespace_uid,
        ];
        if self.provider != NetworkProvider::KubernetesHosting
            || !uids.iter().all(|uid| valid_uid(uid))
            || uids.into_iter().collect::<BTreeSet<_>>().len() != 3
            || !(1..=64).contains(&self.origins.len())
            || self
                .origins
                .iter()
                .any(|origin| origin.provider != self.provider)
            || self
                .origins
                .iter()
                .map(|origin| &origin.origin_id)
                .collect::<BTreeSet<_>>()
                .len()
                != self.origins.len()
            || !unique_bounded(&self.protected_addresses, 1, 256)
            || !unique_bounded(&self.protected_cidrs, 1, 64)
            || !unique_bounded(&self.selected_dns_addresses, 1, 8)
            || !unique_bounded(&self.private_control_ingress, 0, 64)
        {
            return Err(NetworkError::invalid(
                "/baselineIsolation",
                "baseline provider, namespace or bounded address inventory is invalid",
            ));
        }
        for cidr in &self.protected_cidrs {
            cidr.validate()?;
        }
        for route in &self.private_control_ingress {
            route.validate()?;
        }
        Ok(())
    }
}

fn unique_bounded<T: Ord>(values: &[T], minimum: usize, maximum: usize) -> bool {
    (minimum..=maximum).contains(&values.len())
        && values.iter().collect::<BTreeSet<_>>().len() == values.len()
}

pub(super) fn valid_uid(value: &str) -> bool {
    value.len() == 36
        && value.bytes().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)
            }
        })
}
