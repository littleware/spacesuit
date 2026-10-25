use serde::{Deserialize, Serialize};
use serde_json::json;
use spacesuit_core::{configuration::Digest, network_control::IpAddress};
use std::collections::BTreeSet;
#[cfg(any(target_os = "linux", test))]
use {
    serde_json::Value, spacesuit_core::network_control::KubernetesNetworkTarget, std::net::IpAddr,
};

use super::contract::mismatch;
use crate::KubernetesError;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Ord, PartialOrd, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Interface {
    name: String,
    index: u32,
    mtu: u32,
    mac: String,
    link_type: u16,
}

/// Kernel facts from the protected supervisor's fixed read-only entrypoint.
/// API-observed Pod addresses are independently checked inside the namespace.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PrimaryNetworkFacts {
    pub namespace_device: u64,
    pub namespace_inode: u64,
    interfaces: Vec<Interface>,
}

impl PrimaryNetworkFacts {
    pub fn bind(
        &self,
        node: &str,
        addresses: &[IpAddress],
    ) -> Result<(Digest, Digest), KubernetesError> {
        let mut interfaces = self.interfaces.clone();
        interfaces.sort();
        let names = interfaces
            .iter()
            .map(|interface| &interface.name)
            .collect::<BTreeSet<_>>();
        let indexes = interfaces
            .iter()
            .map(|interface| interface.index)
            .collect::<BTreeSet<_>>();
        // One ordinary attachment and loopback are required. Kernel-created
        // dormant tunnels remain in the digest; the engine independently proves
        // that they are down, unaddressed and unrouted before admitting work.
        if !(2..=5).contains(&interfaces.len())
            || names.len() != interfaces.len()
            || indexes.len() != interfaces.len()
            || interfaces
                .iter()
                .filter(|interface| interface.link_type == 772)
                .count()
                != 1
            || interfaces
                .iter()
                .filter(|interface| interface.link_type == 1)
                .count()
                != 1
            || interfaces
                .iter()
                .any(|interface| interface.index == 0 || interface.mtu == 0)
            || interfaces
                .iter()
                .any(|interface| match interface.link_type {
                    1 | 772 => {
                        let bytes: Vec<_> = interface.mac.split(':').collect();
                        bytes.len() != 6
                            || bytes.iter().any(|byte| {
                                byte.len() != 2
                                    || !byte.bytes().all(|value| value.is_ascii_hexdigit())
                            })
                    }
                    768 | 776 => interface.mac != "00:00:00:00",
                    769 => interface.mac != "00:00:00:00:00:00:00:00:00:00:00:00:00:00:00:00",
                    _ => true,
                })
            || [768, 769, 776].iter().any(|kind| {
                interfaces
                    .iter()
                    .filter(|interface| interface.link_type == *kind)
                    .count()
                    > 1
            })
            || !(1..=8).contains(&addresses.len())
            || self.namespace_inode == 0
        {
            return Err(mismatch("network interface inventory is unsupported"));
        }
        let addresses = addresses.iter().collect::<BTreeSet<_>>();
        Ok((
            namespace_digest(node, self.namespace_device, self.namespace_inode)?,
            Digest::of_json(&json!({"interfaces": interfaces, "podAddresses": addresses}))
                .map_err(|_| mismatch("network inventory cannot be canonicalized"))?,
        ))
    }

    #[cfg(any(target_os = "linux", test))]
    pub(super) fn from_kernel(
        device: u64,
        inode: u64,
        value: Value,
        routes: &[Value],
        target: &KubernetesNetworkTarget,
    ) -> Result<Self, KubernetesError> {
        let entries = value
            .as_array()
            .filter(|entries| (2..=5).contains(&entries.len()))
            .ok_or_else(|| mismatch("namespace has an unexpected interface attachment"))?;
        let mut interfaces = Vec::new();
        let mut addresses = BTreeSet::new();
        let mut governed = BTreeSet::new();
        for entry in entries {
            let text = |key: &str| {
                entry
                    .get(key)
                    .and_then(Value::as_str)
                    .ok_or_else(|| mismatch("kernel interface identity is incomplete"))
            };
            let number = |key: &str| {
                entry
                    .get(key)
                    .and_then(Value::as_u64)
                    .and_then(|value| u32::try_from(value).ok())
                    .ok_or_else(|| mismatch("kernel interface number is invalid"))
            };
            let link_type = match text("link_type")? {
                "loopback" => 772,
                "ether" => 1,
                "ipip" => 768,
                "sit" => 776,
                "tunnel6" => 769,
                _ => return Err(mismatch("namespace interface type is unsupported")),
            };
            let address_entries = entry
                .get("addr_info")
                .and_then(Value::as_array)
                .ok_or_else(|| mismatch("kernel address inventory is incomplete"))?;
            let mac = if matches!(link_type, 768 | 769 | 776) {
                let flags = entry
                    .get("flags")
                    .and_then(Value::as_array)
                    .ok_or_else(|| mismatch("tunnel flags are missing"))?;
                if text("operstate")? != "DOWN"
                    || flags.iter().any(|flag| flag.as_str() != Some("NOARP"))
                    || !address_entries.is_empty()
                    || routes.is_empty()
                {
                    return Err(mismatch("extra namespace link is not dormant"));
                }
                let address: IpAddr = text("address")?
                    .parse()
                    .map_err(|_| mismatch("tunnel address is invalid"))?;
                match (link_type, address) {
                    (768 | 776, IpAddr::V4(address)) if address.is_unspecified() => {
                        "00:00:00:00".to_owned()
                    }
                    (769, IpAddr::V6(address)) if address.is_unspecified() => {
                        "00:00:00:00:00:00:00:00:00:00:00:00:00:00:00:00".to_owned()
                    }
                    _ => return Err(mismatch("tunnel has a configured endpoint")),
                }
            } else {
                governed.insert(text("ifname")?);
                text("address")?.to_owned()
            };
            for address in address_entries {
                let address = address
                    .get("local")
                    .and_then(Value::as_str)
                    .and_then(|value| value.parse::<IpAddr>().ok())
                    .ok_or_else(|| mismatch("kernel address is invalid"))?;
                if link_type == 772 {
                    if !address.is_loopback() {
                        return Err(mismatch("loopback has a routed address"));
                    }
                } else {
                    let address = match address {
                        IpAddr::V4(address) => IpAddress::Ipv4 { address },
                        IpAddr::V6(address) if address.is_unicast_link_local() => continue,
                        IpAddr::V6(address) => IpAddress::Ipv6 { address },
                    };
                    addresses.insert(address);
                }
            }
            interfaces.push(Interface {
                name: text("ifname")?.to_owned(),
                index: number("ifindex")?,
                mtu: number("mtu")?,
                mac,
                link_type,
            });
        }
        if routes
            .iter()
            .any(|route| !route_uses_links(route, &governed))
        {
            return Err(mismatch("namespace route uses an ungoverned interface"));
        }
        if addresses != target.pod_addresses.iter().cloned().collect() {
            return Err(mismatch(
                "kernel addresses differ from the API-bound Pod addresses",
            ));
        }
        let facts = Self {
            namespace_device: device,
            namespace_inode: inode,
            interfaces,
        };
        facts.bind(&target.node_name, &target.pod_addresses)?;
        Ok(facts)
    }
}

#[cfg(any(target_os = "linux", test))]
fn route_uses_links(route: &Value, governed: &BTreeSet<&str>) -> bool {
    if !route.is_object() {
        return false;
    }
    let device = route
        .get("dev")
        .map(|value| value.as_str().is_some_and(|name| governed.contains(name)));
    let hops = route.get("nexthops").map(|value| {
        value.as_array().is_some_and(|hops| {
            !hops.is_empty() && hops.iter().all(|hop| route_uses_links(hop, governed))
        })
    });
    device != Some(false)
        && hops != Some(false)
        && (device == Some(true)
            || hops == Some(true)
            || matches!(
                route.get("type").and_then(Value::as_str),
                Some("unreachable" | "blackhole" | "prohibit" | "throw")
            ))
}

pub(super) fn namespace_digest(
    node: &str,
    device: u64,
    inode: u64,
) -> Result<Digest, KubernetesError> {
    Digest::of_json(&json!({"nodeName": node, "namespaceDevice": device, "namespaceInode": inode}))
        .map_err(|_| mismatch("namespace identity cannot be canonicalized"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dormant_kernel_tunnels_are_bound_and_cannot_become_alternate_routes() {
        let value = crate::test_support::network_request();
        let target: KubernetesNetworkTarget =
            serde_json::from_value(value["desired"]["target"].clone()).unwrap();
        let kernel = json!([
            {"ifname":"local", "ifindex":1, "mtu":65536, "address":"00:00:00:00:00:00", "link_type":"loopback", "addr_info":[{"local":"127.0.0.1"}]},
            {"ifname":"primary", "ifindex":5, "mtu":1450, "address":"02:00:00:00:00:01", "link_type":"ether", "addr_info":[{"local":"10.42.0.5"}]},
            {"ifname":"tunnel4", "ifindex":2, "mtu":1480, "address":"0.0.0.0", "link_type":"ipip", "flags":["NOARP"], "operstate":"DOWN", "addr_info":[]},
            {"ifname":"transition", "ifindex":3, "mtu":1480, "address":"0.0.0.0", "link_type":"sit", "flags":["NOARP"], "operstate":"DOWN", "addr_info":[]},
            {"ifname":"tunnel6", "ifindex":4, "mtu":1452, "address":"::", "link_type":"tunnel6", "flags":["NOARP"], "operstate":"DOWN", "addr_info":[]}
        ]);
        let routes = [json!({"dev":"primary"}), json!({"dev":"local"})];
        let read = |links, routes: &[Value]| {
            PrimaryNetworkFacts::from_kernel(4, 42, links, routes, &target)
        };
        let facts = read(kernel.clone(), &routes).unwrap();
        let expected = facts
            .bind(&target.node_name, &target.pod_addresses)
            .unwrap();
        assert_eq!(facts.interfaces.len(), 5);
        assert_eq!(facts.interfaces[2].mac, "00:00:00:00");
        assert_eq!(facts.interfaces[4].mac.split(':').count(), 16);
        let mut reordered = kernel.clone();
        reordered.as_array_mut().unwrap().reverse();
        assert_eq!(
            read(reordered, &routes)
                .unwrap()
                .bind(&target.node_name, &target.pod_addresses)
                .unwrap(),
            expected
        );
        for (pointer, replacement) in [
            ("/2/flags", json!(["NOARP", "UP"])),
            ("/2/flags", json!([null])),
            ("/2/operstate", json!("UP")),
            ("/2/addr_info", json!([{"local":"192.0.2.1"}])),
            ("/2/address", json!("192.0.2.1")),
            ("/4/address", json!("2001:db8::1")),
            ("/2/link_type", json!("gre")),
            ("/2/ifindex", json!(5)),
            ("/2/ifname", json!("primary")),
        ] {
            let mut changed = kernel.clone();
            *changed.pointer_mut(pointer).unwrap() = replacement;
            assert!(read(changed, &routes).is_err(), "{pointer}");
        }
        assert!(read(kernel.clone(), &[]).is_err());
        for route in [
            json!({"dev":"tunnel4"}),
            json!({"dev":"tunnel6"}),
            json!({"nexthops":[{"dev":"primary"}, {"dev":"transition"}]}),
            json!({"dev":null}),
            json!({"nexthops":[]}),
            json!(null),
        ] {
            assert!(read(kernel.clone(), &[route]).is_err());
        }
        for pointer in ["/2/mtu", "/2/ifindex"] {
            let mut changed = kernel.clone();
            *changed.pointer_mut(pointer).unwrap() = json!(1500);
            assert_ne!(
                read(changed, &routes)
                    .unwrap()
                    .bind(&target.node_name, &target.pod_addresses)
                    .unwrap(),
                expected
            );
        }
    }

    #[test]
    fn kernel_inventory_requires_the_bound_addresses_and_every_attachment() {
        let value = crate::test_support::network_request();
        let target: KubernetesNetworkTarget =
            serde_json::from_value(value["desired"]["target"].clone()).unwrap();
        let kernel = json!([
            {"ifname":"lo", "ifindex":1, "mtu":65536, "address":"00:00:00:00:00:00", "link_type":"loopback", "addr_info":[{"local":"127.0.0.1"}, {"local":"::1"}]},
            {"ifname":"eth0", "ifindex":2, "mtu":1450, "address":"02:00:00:00:00:01", "link_type":"ether", "addr_info":[{"local":"10.42.0.5"}, {"local":"fe80::1"}]}
        ]);
        let supervisor: PrimaryNetworkFacts = serde_json::from_value(json!({
            "namespaceDevice":4, "namespaceInode":42, "interfaces":[
                {"name":"eth0", "index":2, "mtu":1450, "mac":"02:00:00:00:00:01", "linkType":1},
                {"name":"lo", "index":1, "mtu":65536, "mac":"00:00:00:00:00:00", "linkType":772}
            ]
        }))
        .unwrap();
        let expected = supervisor
            .bind(&target.node_name, &target.pod_addresses)
            .unwrap();
        let observed =
            PrimaryNetworkFacts::from_kernel(4, 42, kernel.clone(), &[], &target).unwrap();
        assert_eq!(
            observed
                .bind(&target.node_name, &target.pod_addresses)
                .unwrap(),
            expected
        );
        for (pointer, replacement) in [
            ("/1/ifindex", json!(3)),
            ("/1/address", json!("02:00:00:00:00:02")),
            ("/1/mtu", json!(1500)),
        ] {
            let mut changed = kernel.clone();
            *changed.pointer_mut(pointer).unwrap() = replacement;
            let observed = PrimaryNetworkFacts::from_kernel(4, 42, changed, &[], &target).unwrap();
            assert_ne!(
                observed
                    .bind(&target.node_name, &target.pod_addresses)
                    .unwrap(),
                expected
            );
        }
        let mut changed = kernel.clone();
        changed[1]["addr_info"][0]["local"] = json!("10.42.0.6");
        assert!(PrimaryNetworkFacts::from_kernel(4, 42, changed, &[], &target).is_err());
        let mut changed = kernel.clone();
        changed.as_array_mut().unwrap().push(kernel[1].clone());
        assert!(PrimaryNetworkFacts::from_kernel(4, 42, changed, &[], &target).is_err());
        let changed = PrimaryNetworkFacts::from_kernel(4, 43, kernel, &[], &target).unwrap();
        assert_ne!(
            changed
                .bind(&target.node_name, &target.pod_addresses)
                .unwrap()
                .0,
            expected.0
        );
    }
}
