//! Owner-only installation discovery. None of these calls are made with the
//! Controller service account; it has no authority to read Nodes.
use crate::{
    ClusterIpFamily, ClusterNetwork, KubernetesClient, KubernetesError, KubernetesReason, ObjectUid,
};
use k8s_openapi::api::{
    core::v1::{Node, Service},
    discovery::v1::EndpointSlice,
    networking::v1::ServiceCIDR,
};
use kube::{Api, api::ListParams};
use serde::{Deserialize, Serialize};
use spacesuit_core::{
    configuration::Digest,
    network_control::{CidrNetwork, IpAddress},
};
use std::collections::BTreeSet;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NodeFacts {
    pub name: String,
    pub uid: ObjectUid,
    pub kernel: String,
    pub kubelet: String,
    pub container_runtime: String,
    pub infrastructure_addresses: Vec<CidrNetwork>,
}

/// Observed prerequisites, not a qualification claim. Setup still verifies real
/// user-namespace mounts, storage operations and the installed node profile.
#[derive(Clone, Debug)]
pub struct ClusterFacts {
    pub nodes: Vec<NodeFacts>,
    pub network: ClusterNetwork,
    pub profile: String,
    pub profile_digest: Digest,
}

fn unsupported() -> KubernetesError {
    KubernetesError::new(
        KubernetesReason::UnsupportedCapability,
        "installation requires ready Kubernetes 1.36 Linux amd64 nodes with containerd 2 and a supported kernel",
    )
}

fn address(value: &str) -> Result<IpAddress, KubernetesError> {
    IpAddress::parse("ipv4", value).map_err(|_| {
        KubernetesError::new(
            KubernetesReason::UnsupportedCapability,
            "cluster address discovery requires IPv4",
        )
    })
}

pub(super) fn cidr(value: &str) -> Result<CidrNetwork, KubernetesError> {
    let (ip, prefix) = value.split_once('/').ok_or_else(unsupported)?;
    CidrNetwork::new(address(ip)?, prefix.parse().map_err(|_| unsupported())?)
        .map_err(|_| unsupported())
}

fn collect_nodes(nodes: Vec<Node>) -> Result<ClusterFacts, KubernetesError> {
    let mut facts = Vec::new();
    let mut pod_cidrs = BTreeSet::new();
    let mut node_cidrs = BTreeSet::new();
    let mut profile = None;
    for node in nodes {
        let status = node.status.ok_or_else(unsupported)?;
        let info = status.node_info.ok_or_else(unsupported)?;
        let spec = node.spec.ok_or_else(unsupported)?;
        let version = info
            .kernel_version
            .split('.')
            .take(2)
            .map(str::parse::<u32>)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| unsupported())?;
        if info.architecture != "amd64"
            || info.operating_system != "linux"
            || !info.kubelet_version.starts_with("v1.36.")
            || !info
                .container_runtime_version
                .starts_with("containerd://2.")
            || version.len() != 2
            || (version[0], version[1]) < (6, 3)
            || node.metadata.deletion_timestamp.is_some()
            || !status.conditions.as_ref().is_some_and(|conditions| {
                conditions
                    .iter()
                    .any(|condition| condition.type_ == "Ready" && condition.status == "True")
            })
        {
            return Err(unsupported());
        }
        let rendered = super::node::node_profile(&info.kernel_version)?;
        if profile.as_ref().is_some_and(|current| current != &rendered) {
            return Err(KubernetesError::new(
                KubernetesReason::UnsupportedCapability,
                "nodes do not realize the same sandbox profile",
            ));
        }
        profile = Some(rendered);
        let ranges = spec
            .pod_cidrs
            .or_else(|| spec.pod_cidr.map(|range| vec![range]))
            .ok_or_else(unsupported)?;
        if ranges.is_empty() {
            return Err(unsupported());
        }
        for range in ranges {
            pod_cidrs.insert(cidr(&range)?);
        }
        let mut infrastructure_addresses = Vec::new();
        for entry in status.addresses.unwrap_or_default() {
            if matches!(entry.type_.as_str(), "InternalIP" | "ExternalIP") {
                let ip =
                    CidrNetwork::new(address(&entry.address)?, 32).map_err(|_| unsupported())?;
                node_cidrs.insert(ip.clone());
                infrastructure_addresses.push(ip);
            }
        }
        if infrastructure_addresses.is_empty() {
            return Err(unsupported());
        }
        facts.push(NodeFacts {
            name: node.metadata.name.ok_or_else(unsupported)?,
            uid: ObjectUid::new(node.metadata.uid.ok_or_else(unsupported)?)?,
            kernel: info.kernel_version,
            kubelet: info.kubelet_version,
            container_runtime: info.container_runtime_version,
            infrastructure_addresses,
        });
    }
    let (profile, profile_digest) = profile.ok_or_else(unsupported)?;
    facts.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(ClusterFacts {
        nodes: facts,
        profile,
        profile_digest,
        network: ClusterNetwork {
            ip_family: ClusterIpFamily::IPv4,
            pod_cidrs: pod_cidrs.into_iter().collect(),
            service_cidrs: Vec::new(),
            node_infrastructure_cidrs: node_cidrs.into_iter().collect(),
            dns_service_ips: Vec::new(),
            api_endpoint_ips: Vec::new(),
            // Native infrastructure verification fills the protected addresses.
            metadata_ips: Vec::new(),
        },
    })
}

impl KubernetesClient {
    pub fn discover_cluster(&self) -> Result<ClusterFacts, KubernetesError> {
        let nodes: Api<Node> = Api::all(self.api.clone());
        let mut facts = collect_nodes(
            self.call(
                "discover installation nodes",
                false,
                nodes.list(&ListParams::default()),
            )?
            .items,
        )?;
        let ranges: Api<ServiceCIDR> = Api::all(self.api.clone());
        let service_ranges = self.call(
            "discover service address ranges",
            false,
            ranges.list(&ListParams::default()),
        )?;
        let mut cidrs = BTreeSet::new();
        for range in service_ranges {
            for value in range.spec.and_then(|spec| spec.cidrs).unwrap_or_default() {
                cidrs.insert(cidr(&value)?);
            }
        }
        facts.network.service_cidrs = cidrs.into_iter().collect();
        let services: Api<Service> = Api::namespaced(self.api.clone(), "kube-system");
        let dns = self.call(
            "discover cluster DNS service",
            false,
            services.get("kube-dns"),
        )?;
        let dns = dns.spec.ok_or_else(unsupported)?;
        facts.network.dns_service_ips = dns
            .cluster_ips
            .or_else(|| dns.cluster_ip.map(|ip| vec![ip]))
            .unwrap_or_default()
            .iter()
            .map(|ip| address(ip))
            .collect::<Result<_, _>>()?;
        let slices: Api<EndpointSlice> = Api::namespaced(self.api.clone(), "default");
        let endpoints = self.call(
            "discover hosting API endpoints",
            false,
            slices.list(&ListParams::default().labels("kubernetes.io/service-name=kubernetes")),
        )?;
        let mut api_ips = BTreeSet::new();
        for slice in endpoints {
            if slice.address_type != "IPv4" {
                return Err(unsupported());
            }
            for endpoint in slice.endpoints.unwrap_or_default() {
                for value in endpoint.addresses {
                    api_ips.insert(address(&value)?);
                }
            }
        }
        facts.network.api_endpoint_ips = api_ips.into_iter().collect();
        super::k3d::verify(&mut facts)?;
        facts.network.validate()?;
        Ok(facts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn node() -> Node {
        serde_json::from_value(json!({
            "apiVersion":"v1", "kind":"Node", "metadata":{
                "name":"worker", "uid":"00000000-0000-0000-0000-000000000001"
            }, "spec":{"podCIDRs":["10.42.1.0/24"]}, "status":{
                "conditions":[{"type":"Ready","status":"True"}],
                "addresses":[{"type":"InternalIP","address":"10.0.0.2"}],
                "nodeInfo":{"architecture":"amd64","operatingSystem":"linux",
                    "kernelVersion":"6.18.40.1", "kubeletVersion":"v1.36.0+k3s1",
                    "containerRuntimeVersion":"containerd://2.2.3-k3s1",
                    "bootID":"fixture","kubeProxyVersion":"","machineID":"fixture",
                    "osImage":"fixture","systemUUID":"fixture"}
            }
        }))
        .unwrap()
    }

    #[test]
    fn facts_come_from_ready_nodes_and_do_not_invent_cluster_ranges() {
        // TC-CON-BACKEND-KUBERNETES-001 / K01-K02.
        let facts = collect_nodes(vec![node()]).unwrap();
        assert_eq!(facts.network.pod_cidrs, [cidr("10.42.1.0/24").unwrap()]);
        assert_eq!(
            facts.network.node_infrastructure_cidrs,
            [cidr("10.0.0.2/32").unwrap()]
        );
        assert!(!facts.profile.contains("\"includes\""));
        for value in ["5.15.0", "6.2.9", "invalid"] {
            let mut node = node();
            node.status
                .as_mut()
                .unwrap()
                .node_info
                .as_mut()
                .unwrap()
                .kernel_version = value.into();
            assert!(collect_nodes(vec![node]).is_err());
        }
        let mut pending = node();
        pending
            .status
            .as_mut()
            .unwrap()
            .conditions
            .as_mut()
            .unwrap()[0]
            .status = "Unknown".into();
        assert!(collect_nodes(vec![pending]).is_err());
        assert!(collect_nodes(vec![]).is_err());
    }

    #[test]
    #[ignore = "requires the explicit disposable three-node k3d acceptance cell"]
    fn local_k3d_discovery_reads_effective_network_and_shared_storage() {
        // TC-ACC-BACKEND-KUBERNETES-002 / K01 setup discovery subcheck only.
        let path =
            std::env::var_os("SPACESUIT_K8S_TEST_KUBECONFIG").expect("explicit fixture kubeconfig");
        let context =
            std::env::var("SPACESUIT_K8S_TEST_CONTEXT").expect("explicit fixture context");
        let connection = crate::RuntimeConnection::new(
            spacesuit_core::host_control::Id::new("qualification-runtime").unwrap(),
            std::path::Path::new(&path),
            context,
        )
        .unwrap();
        let client = KubernetesClient::connect(&connection).unwrap();
        let facts = client.discover_cluster().unwrap();
        assert_eq!(facts.nodes.len(), 3);
        assert_eq!(facts.network.pod_cidrs, [cidr("10.42.0.0/16").unwrap()]);
        assert_eq!(facts.network.service_cidrs, [cidr("10.43.0.0/16").unwrap()]);
        assert_eq!(
            facts.network.node_infrastructure_cidrs,
            [cidr("10.238.27.0/24").unwrap()]
        );
        assert_eq!(
            facts.network.dns_service_ips,
            [address("10.43.0.10").unwrap()]
        );
        assert!(
            facts
                .network
                .api_endpoint_ips
                .iter()
                .all(|ip| !ip.is_loopback())
        );
        assert_eq!(
            facts.network.metadata_ips,
            [address("169.254.169.254").unwrap()]
        );
    }
}
