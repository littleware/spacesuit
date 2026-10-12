//! Physical Kubernetes bindings for the shared network-control contract.
use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::configuration::Digest;

use super::{
    BaselineIsolationPlan, IpAddress, KernelIngress, KernelNetworkProgram, NetworkError, NetworkId,
    PublicationProtocol, RealizedPrivateControlIngress, Timestamp, TransportProtocol,
};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum KubernetesNetworkRole {
    Environment,
    Policy,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KubernetesNetworkTarget {
    pub runtime_id: NetworkId,
    pub workload_namespace_uid: String,
    pub node_name: String,
    pub pod_uid: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub container_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub restart_count: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub admission_nonce_digest: Option<Digest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supervisor_identity_digest: Option<Digest>,
    pub network_namespace_identity_digest: Digest,
    pub interface_inventory_digest: Digest,
    pub pod_addresses: Vec<IpAddress>,
    pub role: KubernetesNetworkRole,
    pub environment_id: NetworkId,
}

impl KubernetesNetworkTarget {
    pub fn validate(&self) -> Result<(), NetworkError> {
        if !super::baseline::valid_uid(&self.workload_namespace_uid)
            || !super::baseline::valid_uid(&self.pod_uid)
            || !bounded_text(&self.node_name, 253)
            || self
                .container_id
                .as_ref()
                .is_some_and(|id| !bounded_text(id, 256))
            || self
                .restart_count
                .is_some_and(|count| count > i32::MAX as u32)
            || !(1..=8).contains(&self.pod_addresses.len())
            || self.pod_addresses.iter().collect::<BTreeSet<_>>().len() != self.pod_addresses.len()
        {
            return Err(invalid("target identity or address inventory is invalid"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KubernetesEngineBinding {
    pub namespace_uid: String,
    pub pod_uid: String,
    pub container_id: String,
    pub incarnation_digest: Digest,
    pub node_name: String,
}

impl KubernetesEngineBinding {
    pub fn validate(&self) -> Result<(), NetworkError> {
        if !super::baseline::valid_uid(&self.namespace_uid)
            || !super::baseline::valid_uid(&self.pod_uid)
            || !bounded_text(&self.container_id, 256)
            || !bounded_text(&self.node_name, 253)
        {
            return Err(invalid("engine incarnation is invalid"));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PolicyUpstreamTls {
    RequiredExactSni,
    RouteDeclared,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PolicyRouteListener {
    pub route_id: NetworkId,
    pub protocol: TransportProtocol,
    pub synthetic_address: IpAddress,
    pub service_port: u16,
    pub target_port: u16,
    pub upstream_tls: PolicyUpstreamTls,
    pub route_port: u16,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum KubernetesPolicyBindingKind {
    KubernetesPolicyPod,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KubernetesPolicyListenerBinding {
    pub kind: KubernetesPolicyBindingKind,
    pub policy_id: NetworkId,
    pub service_uid: String,
    pub service_address: IpAddress,
    pub policy_pod_uid: String,
    pub policy_container_id: String,
    pub policy_boot_nonce_digest: Digest,
    pub endpoint_inventory_digest: Digest,
    pub resolver_service_port: u16,
    pub resolver_target_port: u16,
    pub routes: Vec<PolicyRouteListener>,
    pub translation_digest: Digest,
    pub baseline_program_digest: Digest,
}

impl KubernetesPolicyListenerBinding {
    /// Policy Pod/boot and endpoint identities can change only behind the same
    /// owned Service and the same compiled hostname/protocol grants.
    pub fn same_service_routes(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.policy_id == other.policy_id
            && self.service_uid == other.service_uid
            && self.service_address == other.service_address
            && self.resolver_service_port == other.resolver_service_port
            && self.resolver_target_port == other.resolver_target_port
            && self.routes == other.routes
            && self.translation_digest == other.translation_digest
    }
    pub fn canonical_digest(&self) -> Result<Digest, NetworkError> {
        Digest::of_json(&serde_json::json!(self))
            .map_err(|_| invalid("policy binding cannot be canonicalized"))
    }

    pub fn translation_digest_for(routes: &[PolicyRouteListener]) -> Result<Digest, NetworkError> {
        Digest::of_json(&serde_json::json!({
            "resolverServicePort": 53, "resolverTargetPort": 1053, "routes": routes,
        }))
        .map_err(|_| invalid("policy translations cannot be canonicalized"))
    }

    pub fn validate_for(&self, input: &super::EffectiveNetworkInput) -> Result<(), NetworkError> {
        self.validate()?;
        if self.policy_id != super::kubernetes_policy_id(input)?
            || self.routes != super::kubernetes_policy_routes(input)?
            || self.translation_digest != Self::translation_digest_for(&self.routes)?
        {
            return Err(invalid(
                "policy listener translations differ from the compiled routes",
            ));
        }
        Ok(())
    }

    pub fn validate(&self) -> Result<(), NetworkError> {
        if !super::baseline::valid_uid(&self.service_uid)
            || !super::baseline::valid_uid(&self.policy_pod_uid)
            || !bounded_text(&self.policy_container_id, 256)
            || self.resolver_service_port != 53
            || self.resolver_target_port != 1053
            || self.routes.len() > 256
            || self.routes.iter().any(|route| {
                route.service_port < 1024 || route.target_port < 1024 || route.route_port == 0
            })
            || self
                .routes
                .iter()
                .enumerate()
                .any(|(index, route)| self.routes[..index].contains(route))
        {
            return Err(invalid("policy listener binding is invalid"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KubernetesNetworkRealization {
    pub private_control_ingress: Vec<RealizedPrivateControlIngress>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub policy: Option<KubernetesPolicyListenerBinding>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub policy_peer: Option<KubernetesNetworkTarget>,
}

impl KubernetesNetworkRealization {
    pub fn same_authority(&self, other: &Self) -> bool {
        self.policy_peer == other.policy_peer
            && self.private_control_ingress.len() == other.private_control_ingress.len()
            && self
                .private_control_ingress
                .iter()
                .zip(&other.private_control_ingress)
                .all(|(left, right)| {
                    left.route_id == right.route_id
                        && left.peer == right.peer
                        && left.protocol == right.protocol
                        && left.environment_port == right.environment_port
                        && left.identity_binding == right.identity_binding
                })
            && match (&self.policy, &other.policy) {
                (None, None) => true,
                (Some(left), Some(right)) => left.same_service_routes(right),
                _ => false,
            }
    }
    pub fn compile_restricted(
        &self,
        plans: &super::CompiledNetworkControlPlans,
        target: &KubernetesNetworkTarget,
        engine: &KubernetesEngineBinding,
        protected_addresses: &[IpAddress],
        protected_cidrs: &[super::CidrNetwork],
    ) -> Result<KernelNetworkProgram, NetworkError> {
        self.validate_for(target)?;
        engine.validate()?;
        plans.policy.validate()?;
        plans.gateway.validate()?;
        let binding = self
            .policy
            .as_ref()
            .ok_or_else(|| invalid("restricted policy listeners are missing"))?;
        binding.validate_for(&plans.policy.input)?;
        if target.role != KubernetesNetworkRole::Environment
            || target.node_name != engine.node_name
            || plans.policy.provider != super::NetworkProvider::KubernetesHosting
            || plans.policy.interface_inventory_digest != target.interface_inventory_digest
            || plans.policy.listener_binding_digest.as_ref() != Some(&binding.canonical_digest()?)
            || plans.gateway.listener_binding.as_ref() != Some(binding)
            || plans.gateway.policy_id != plans.policy.policy_id
            || plans.publications.policy_id != plans.policy.policy_id
            || plans.publications.requests != plans.policy.input.requested_publications
            || plans
                .policy
                .input
                .governed_origins
                .iter()
                .any(|origin| origin.ownership_id != target.environment_id)
            || protected_addresses.is_empty()
            || protected_cidrs.is_empty()
        {
            return Err(invalid("restricted plan and physical target disagree"));
        }
        let IpAddress::Ipv4 { address } = binding.service_address else {
            return Err(invalid("policy Service is outside the qualified IP family"));
        };
        let mut translations = Vec::new();
        for route in &binding.routes {
            let IpAddress::Ipv4 { address } = route.synthetic_address else {
                return Err(invalid("policy route is outside the qualified IP family"));
            };
            let translation = super::KernelRouteTranslation {
                synthetic_address: address,
                protocol: route.protocol,
                destination_port: route.route_port,
                listener_port: route.service_port,
            };
            if !translations.contains(&translation) {
                translations.push(translation);
            }
        }
        let ingress = private_ingress(
            &plans.policy.private_control_ingress,
            &self.private_control_ingress,
        )?;
        KernelNetworkProgram::restricted_kubernetes(
            &plans.policy.input.routes,
            &super::KernelServiceBindings {
                address,
                resolver_port: binding.resolver_service_port,
                routes: translations,
            },
            &ingress,
            protected_addresses,
            protected_cidrs,
        )
    }

    /// Compile only after the logical plan and the observed physical addresses
    /// agree. Both the Controller and the namespace engine use this boundary.
    pub fn compile_baseline(
        &self,
        plan: &BaselineIsolationPlan,
        target: &KubernetesNetworkTarget,
        engine: &KubernetesEngineBinding,
    ) -> Result<KernelNetworkProgram, NetworkError> {
        self.validate_for(target)?;
        engine.validate()?;
        plan.validate()?;
        if plan.workload_namespace_uid != target.workload_namespace_uid
            || plan.engine_namespace_uid != engine.namespace_uid
            || target.node_name != engine.node_name
            || plan.interface_inventory_digest != target.interface_inventory_digest
            || self.private_control_ingress.len() != plan.private_control_ingress.len()
        {
            return Err(invalid("baseline plan and physical target disagree"));
        }
        let mut ingress =
            private_ingress(&plan.private_control_ingress, &self.private_control_ingress)?;
        match target.role {
            KubernetesNetworkRole::Environment if self.policy.is_some() => {
                return Err(invalid(
                    "a default environment cannot bind policy listeners",
                ));
            }
            KubernetesNetworkRole::Policy => {
                // validate_for established both required policy fields and the
                // single environment whose addresses may reach these listeners.
                let policy = self.policy.as_ref().expect("validated policy binding");
                let peer = self.policy_peer.as_ref().expect("validated policy peer");
                for source in &peer.pod_addresses {
                    for protocol in [TransportProtocol::Tcp, TransportProtocol::Udp] {
                        ingress.push(KernelIngress {
                            source: source.clone(),
                            protocol,
                            port: policy.resolver_target_port,
                        });
                    }
                    for route in &policy.routes {
                        ingress.push(KernelIngress {
                            source: source.clone(),
                            protocol: route.protocol,
                            port: route.target_port,
                        });
                    }
                }
            }
            KubernetesNetworkRole::Environment => {}
        }
        KernelNetworkProgram::baseline(plan, &ingress)
    }

    pub fn validate_for(&self, target: &KubernetesNetworkTarget) -> Result<(), NetworkError> {
        target.validate()?;
        if self.private_control_ingress.len() > 64
            || self
                .private_control_ingress
                .iter()
                .enumerate()
                .any(|(index, route)| {
                    route.environment_port == 0
                        || self.private_control_ingress[..index].contains(route)
                })
        {
            return Err(invalid("private ingress is outside its bound"));
        }
        if let Some(policy) = &self.policy {
            policy.validate()?;
        }
        match (target.role, &self.policy, &self.policy_peer) {
            (KubernetesNetworkRole::Environment, _, None) => Ok(()),
            (KubernetesNetworkRole::Policy, Some(policy), Some(peer)) => {
                peer.validate()?;
                if self.private_control_ingress.is_empty()
                    && peer.role == KubernetesNetworkRole::Environment
                    && peer.runtime_id == target.runtime_id
                    && peer.workload_namespace_uid == target.workload_namespace_uid
                    && peer.environment_id == target.environment_id
                    && peer.pod_uid != target.pod_uid
                    && policy.policy_pod_uid == target.pod_uid
                    && target
                        .container_id
                        .as_ref()
                        .is_none_or(|id| id == &policy.policy_container_id)
                    && target
                        .admission_nonce_digest
                        .as_ref()
                        .is_none_or(|digest| digest == &policy.policy_boot_nonce_digest)
                {
                    Ok(())
                } else {
                    Err(invalid("policy listeners and peer do not bind the target"))
                }
            }
            _ => Err(invalid(
                "network target role and listener bindings disagree",
            )),
        }
    }
}

fn private_ingress(
    requested: &[super::PrivateControlIngress],
    realized: &[RealizedPrivateControlIngress],
) -> Result<Vec<KernelIngress>, NetworkError> {
    if requested.len() != realized.len() {
        return Err(invalid("private ingress inventory differs from the plan"));
    }
    requested
        .iter()
        .map(|route| {
            let mut matching = realized
                .iter()
                .filter(|realized| realized.route_id == route.route_id);
            let realized = matching
                .next()
                .ok_or_else(|| invalid("private ingress is missing"))?;
            if matching.next().is_some() {
                return Err(invalid("private ingress is ambiguous"));
            }
            realized.validate_against(route)?;
            Ok(KernelIngress {
                source: realized.source_address.clone(),
                protocol: match realized.protocol {
                    PublicationProtocol::Tcp => TransportProtocol::Tcp,
                    PublicationProtocol::Udp => TransportProtocol::Udp,
                },
                port: realized.environment_port,
            })
        })
        .collect()
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KubernetesNetworkBinding {
    pub target: KubernetesNetworkTarget,
    pub engine: KubernetesEngineBinding,
    pub bindings: KubernetesNetworkRealization,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum KubernetesProgramState {
    Matched,
    Mismatched,
    Unverifiable,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum KubernetesProgramDisposition {
    Installed,
    DropAll,
    Absent,
    Unknown,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum KubernetesPolicyServices {
    NotRequired,
    Healthy,
    Unavailable,
    Unverifiable,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KubernetesNetworkObservation {
    pub binding: KubernetesNetworkBinding,
    pub program_digest: Option<Digest>,
    pub program_state: KubernetesProgramState,
    pub program_disposition: KubernetesProgramDisposition,
    pub policy_services: KubernetesPolicyServices,
    pub listener_binding_digest: Option<Digest>,
    pub observed_at: Timestamp,
    pub fresh_for_milliseconds: u16,
}

impl KubernetesNetworkObservation {
    pub fn validate(&self) -> Result<(), NetworkError> {
        self.binding.engine.validate()?;
        self.binding.bindings.validate_for(&self.binding.target)?;
        if self.binding.target.node_name != self.binding.engine.node_name
            || !(1..=2000).contains(&self.fresh_for_milliseconds)
            || (self.program_state == KubernetesProgramState::Matched
                && (self.program_digest.is_none()
                    || self.program_disposition != KubernetesProgramDisposition::Installed))
            || (self.policy_services == KubernetesPolicyServices::Healthy
                && (self.listener_binding_digest.is_none()
                    || self.binding.bindings.policy.is_none()))
            || (self.policy_services == KubernetesPolicyServices::NotRequired
                && (self.listener_binding_digest.is_some()
                    || (self.binding.target.role == KubernetesNetworkRole::Environment
                        && self.binding.bindings.policy.is_some())))
        {
            return Err(invalid(
                "network observation does not bind its reported state",
            ));
        }
        Ok(())
    }
}

fn bounded_text(value: &str, maximum: usize) -> bool {
    !value.is_empty() && value.len() <= maximum
}

fn invalid(detail: &'static str) -> NetworkError {
    NetworkError::invalid("/kubernetes", detail)
}

#[cfg(test)]
mod tests;
