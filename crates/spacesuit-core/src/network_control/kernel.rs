//! The shared nftables compiler and independent, semantic kernel read-back.

use std::{collections::BTreeMap, net::Ipv4Addr};

use serde_json::{Value, json};

use crate::configuration::Digest;

use super::{
    BaselineIsolationPlan, CidrNetwork, Destination, IpAddress, NetworkError, NetworkRoute,
    TransportProtocol,
};

const TABLE: &str = "spacesuit";

/// Provider-observed listener addresses. These are physical bindings for an
/// already validated plan, never grants supplied by a workload.
pub struct KernelServiceBindings {
    pub address: Ipv4Addr,
    pub resolver_port: u16,
    pub routes: Vec<KernelRouteTranslation>,
}

#[derive(Eq, PartialEq)]
pub struct KernelRouteTranslation {
    pub synthetic_address: Ipv4Addr,
    pub protocol: TransportProtocol,
    pub destination_port: u16,
    pub listener_port: u16,
}

pub struct KernelIngress {
    pub source: IpAddress,
    pub protocol: TransportProtocol,
    pub port: u16,
}

/// One source of truth for installation and its expected normalized digest.
/// Kernel-assigned handles and library version metadata are not policy.
pub struct KernelNetworkProgram {
    objects: Vec<Value>,
    digest: Digest,
}

impl KernelNetworkProgram {
    /// Cut new and established traffic without an established-flow exception.
    pub fn drop_all() -> Result<Self, NetworkError> {
        Self::finish(base_program())
    }

    pub fn restricted(
        routes: &[NetworkRoute],
        services: &KernelServiceBindings,
        ingress: &[KernelIngress],
    ) -> Result<Self, NetworkError> {
        Self::restricted_program(routes, services, ingress, None)
    }

    /// Cluster protection is installation authority and always precedes
    /// project address grants. The first hosted cell denies non-loopback IPv6.
    pub fn restricted_kubernetes(
        routes: &[NetworkRoute],
        services: &KernelServiceBindings,
        ingress: &[KernelIngress],
        protected_addresses: &[IpAddress],
        protected_cidrs: &[CidrNetwork],
    ) -> Result<Self, NetworkError> {
        Self::restricted_program(
            routes,
            services,
            ingress,
            Some((protected_addresses, protected_cidrs)),
        )
    }

    fn restricted_program(
        routes: &[NetworkRoute],
        services: &KernelServiceBindings,
        ingress: &[KernelIngress],
        protected: Option<(&[IpAddress], &[CidrNetwork])>,
    ) -> Result<Self, NetworkError> {
        let mut objects = base_program();
        let services_address = IpAddress::Ipv4 {
            address: services.address,
        };
        for protocol in [TransportProtocol::Tcp, TransportProtocol::Udp] {
            rule(
                &mut objects,
                "output_nat",
                vec![
                    matches(meta("nfproto"), json!("ipv4")),
                    port(protocol, 53)?,
                    dnat(services.address, services.resolver_port)?,
                ],
            );
        }
        for route in &services.routes {
            rule(
                &mut objects,
                "output_nat",
                vec![
                    address(
                        &IpAddress::Ipv4 {
                            address: route.synthetic_address,
                        },
                        "daddr",
                    ),
                    port(route.protocol, route.destination_port)?,
                    dnat(services.address, route.listener_port)?,
                ],
            );
        }
        local_and_established(&mut objects, protected.is_some());
        for protocol in [TransportProtocol::Tcp, TransportProtocol::Udp] {
            allow_endpoint(
                &mut objects,
                &services_address,
                protocol,
                services.resolver_port,
            )?;
        }
        for route in &services.routes {
            allow_endpoint(
                &mut objects,
                &services_address,
                route.protocol,
                route.listener_port,
            )?;
        }
        if let Some((addresses, cidrs)) = protected {
            deny_protected(&mut objects, addresses, cidrs)?;
        }
        for route in routes {
            match route {
                NetworkRoute::Transport(route) => {
                    let Some(destination) = destination(&route.destination)? else {
                        continue;
                    };
                    for protocol in &route.protocols {
                        for number in &route.ports {
                            rule(
                                &mut objects,
                                "output_filter",
                                vec![
                                    destination.clone(),
                                    port(*protocol, *number)?,
                                    json!({"accept": null}),
                                ],
                            );
                        }
                    }
                }
                NetworkRoute::Icmp(route) => {
                    let destination_match =
                        destination(&route.destination)?.ok_or_else(invalid_program)?;
                    let protocol = match &route.destination {
                        Destination::Ip {
                            address: IpAddress::Ipv6 { .. },
                        }
                        | Destination::Cidr {
                            network: CidrNetwork::Ipv6 { .. },
                        } => "ipv6-icmp",
                        _ => "icmp",
                    };
                    rule(
                        &mut objects,
                        "output_filter",
                        vec![
                            destination_match,
                            matches(meta("l4proto"), json!(protocol)),
                            json!({"accept": null}),
                        ],
                    );
                }
            }
        }
        for entry in ingress {
            rule(
                &mut objects,
                "input_filter",
                vec![
                    address(&entry.source, "saddr"),
                    port(entry.protocol, entry.port)?,
                    json!({"accept": null}),
                ],
            );
        }
        Self::finish(objects)
    }

    pub fn baseline(
        plan: &BaselineIsolationPlan,
        ingress: &[KernelIngress],
    ) -> Result<Self, NetworkError> {
        plan.validate()?;
        let mut objects = base_program();
        local_and_established(&mut objects, true);
        for dns in &plan.selected_dns_addresses {
            for protocol in [TransportProtocol::Tcp, TransportProtocol::Udp] {
                allow_endpoint(&mut objects, dns, protocol, 53)?;
            }
        }
        deny_protected(
            &mut objects,
            &plan.protected_addresses,
            &plan.protected_cidrs,
        )?;
        // The first qualified cell permits ordinary IPv4 egress only. Protected
        // destinations are denied before this unconditional default allowance.
        rule(
            &mut objects,
            "output_filter",
            vec![
                matches(meta("nfproto"), json!("ipv4")),
                json!({"accept": null}),
            ],
        );
        for entry in ingress {
            rule(
                &mut objects,
                "input_filter",
                vec![
                    address(&entry.source, "saddr"),
                    port(entry.protocol, entry.port)?,
                    json!({"accept": null}),
                ],
            );
        }
        Self::finish(objects)
    }

    fn finish(mut objects: Vec<Value>) -> Result<Self, NetworkError> {
        let marker = format!(
            "spacesuit-program:{}",
            digest(&json!({"nftables": objects}))?
        );
        for object in &mut objects {
            if let Some(rule) = object.get_mut("rule") {
                rule["comment"] = json!(marker);
            }
        }
        let digest = observed_kernel_program_digest(&json!({"nftables": objects}))?;
        Ok(Self { objects, digest })
    }

    #[must_use]
    pub fn digest(&self) -> &Digest {
        &self.digest
    }

    /// One atomic nft transaction; replacement never creates an unfiltered gap.
    pub fn installation(&self, replace_existing: bool) -> Result<Vec<u8>, NetworkError> {
        let mut commands = Vec::with_capacity(self.objects.len() + usize::from(replace_existing));
        if replace_existing {
            commands.push(json!({"delete": {"table": {"family": "inet", "name": TABLE}}}));
        }
        commands.extend(self.objects.iter().map(|object| json!({"add": object})));
        serde_json::to_vec(&json!({"nftables": commands})).map_err(|_| invalid_program())
    }

    pub fn matches_observation(&self, observation: &Value) -> Result<bool, NetworkError> {
        Ok(observed_kernel_program_digest(observation)? == self.digest)
    }
}

fn deny_protected(
    objects: &mut Vec<Value>,
    addresses: &[IpAddress],
    cidrs: &[CidrNetwork],
) -> Result<(), NetworkError> {
    for protected in addresses {
        rule(
            objects,
            "output_filter",
            vec![address(protected, "daddr"), json!({"drop": null})],
        );
    }
    for network in cidrs {
        network.validate()?;
        let protected = destination(&Destination::Cidr {
            network: network.clone(),
        })?
        .ok_or_else(invalid_program)?;
        rule(
            objects,
            "output_filter",
            vec![protected, json!({"drop": null})],
        );
    }
    Ok(())
}

/// Normalize only the governed table. Other provider-owned tables (for example
/// Docker's embedded DNS NAT) are outside this program. Preserve every semantic
/// field, expression, and rule order; reject unsupported objects in our table.
pub fn observed_kernel_program_digest(observation: &Value) -> Result<Digest, NetworkError> {
    let entries = observation
        .get("nftables")
        .and_then(Value::as_array)
        .ok_or_else(invalid_program)?;
    let mut table = None;
    let mut chains = BTreeMap::new();
    let mut rules: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for entry in entries {
        let object = entry
            .as_object()
            .filter(|object| object.len() == 1)
            .ok_or_else(invalid_program)?;
        let (kind, value) = object.iter().next().ok_or_else(invalid_program)?;
        if kind == "metainfo" {
            continue;
        }
        let mut value = value.as_object().cloned().ok_or_else(invalid_program)?;
        let name = if kind == "table" { "name" } else { "table" };
        if value.get("family") != Some(&json!("inet")) || value.get(name) != Some(&json!(TABLE)) {
            continue;
        }
        value.remove("handle");
        match kind.as_str() {
            "table" if table.is_none() => table = Some(value),
            "chain" => {
                let name = value
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(invalid_program)?
                    .to_owned();
                if chains.insert(name, value).is_some() {
                    return Err(invalid_program());
                }
            }
            "rule" => {
                let chain = value
                    .get("chain")
                    .and_then(Value::as_str)
                    .ok_or_else(invalid_program)?
                    .to_owned();
                rules.entry(chain).or_default().push(Value::Object(value));
            }
            _ => return Err(invalid_program()),
        }
    }
    if rules.keys().any(|name| !chains.contains_key(name)) {
        return Err(invalid_program());
    }
    digest(&json!({"table": table.ok_or_else(invalid_program)?, "chains": chains, "rules": rules}))
}

fn base_program() -> Vec<Value> {
    let mut objects = vec![json!({"table": {"family": "inet", "name": TABLE}})];
    for (name, kind, hook, priority, policy) in [
        ("output_nat", "nat", "output", -150, "accept"),
        ("input_filter", "filter", "input", 0, "drop"),
        ("output_filter", "filter", "output", 0, "drop"),
        ("forward_filter", "filter", "forward", 0, "drop"),
    ] {
        objects.push(json!({"chain": {
            "family": "inet", "table": TABLE, "name": name,
            "type": kind, "hook": hook, "prio": priority, "policy": policy,
        }}));
    }
    objects
}

fn local_and_established(objects: &mut Vec<Value>, ipv4_only: bool) {
    for (chain, interface) in [("input_filter", "iiftype"), ("output_filter", "oiftype")] {
        rule(
            objects,
            chain,
            vec![
                matches(meta(interface), json!("loopback")),
                json!({"accept": null}),
            ],
        );
        if ipv4_only {
            rule(
                objects,
                chain,
                vec![
                    matches(meta("nfproto"), json!("ipv6")),
                    json!({"drop": null}),
                ],
            );
        }
        rule(
            objects,
            chain,
            vec![
                json!({"match": {
                    "op": "in", "left": {"ct": {"key": "state"}}, "right": ["established", "related"],
                }}),
                json!({"accept": null}),
            ],
        );
    }
}

fn rule(objects: &mut Vec<Value>, chain: &str, expressions: Vec<Value>) {
    objects.push(
        json!({"rule": {"family": "inet", "table": TABLE, "chain": chain, "expr": expressions}}),
    );
}

fn allow_endpoint(
    objects: &mut Vec<Value>,
    target: &IpAddress,
    protocol: TransportProtocol,
    number: u16,
) -> Result<(), NetworkError> {
    rule(
        objects,
        "output_filter",
        vec![
            address(target, "daddr"),
            port(protocol, number)?,
            json!({"accept": null}),
        ],
    );
    Ok(())
}

fn address(value: &IpAddress, field: &str) -> Value {
    let (protocol, value) = match value {
        IpAddress::Ipv4 { address } => ("ip", address.to_string()),
        IpAddress::Ipv6 { address } => ("ip6", address.to_string()),
    };
    matches(payload(protocol, field), json!(value))
}

fn destination(value: &Destination) -> Result<Option<Value>, NetworkError> {
    Ok(match value {
        Destination::DnsName { .. } => None,
        Destination::HostService { .. } => return Err(invalid_program()),
        Destination::Ip { address: value } => Some(address(value, "daddr")),
        Destination::Cidr { network } => {
            network.validate()?;
            let (protocol, address, length, width) = match network {
                CidrNetwork::Ipv4 {
                    address,
                    prefix_length,
                } => ("ip", address.to_string(), *prefix_length, 32),
                CidrNetwork::Ipv6 {
                    address,
                    prefix_length,
                } => ("ip6", address.to_string(), *prefix_length, 128),
            };
            // nft emits a host prefix as an address. Compile that exact form
            // before installation so read-back still compares every expression.
            let value = if length == width {
                json!(address)
            } else {
                json!({"prefix": {"addr": address, "len": length}})
            };
            Some(matches(payload(protocol, "daddr"), value))
        }
    })
}

fn port(protocol: TransportProtocol, number: u16) -> Result<Value, NetworkError> {
    if number == 0 {
        return Err(invalid_program());
    }
    let protocol = match protocol {
        TransportProtocol::Tcp => "tcp",
        TransportProtocol::Udp => "udp",
    };
    Ok(matches(payload(protocol, "dport"), json!(number)))
}

fn dnat(address: Ipv4Addr, port: u16) -> Result<Value, NetworkError> {
    if port == 0 {
        return Err(invalid_program());
    }
    Ok(json!({"dnat": {"family": "ip", "addr": address, "port": port}}))
}

fn payload(protocol: &str, field: &str) -> Value {
    json!({"payload": {"protocol": protocol, "field": field}})
}
fn meta(key: &str) -> Value {
    json!({"meta": {"key": key}})
}
fn matches(left: Value, right: Value) -> Value {
    json!({"match": {"op": "==", "left": left, "right": right}})
}
fn digest(value: &Value) -> Result<Digest, NetworkError> {
    Digest::of_json(value).map_err(|_| invalid_program())
}
fn invalid_program() -> NetworkError {
    NetworkError::invalid(
        "/program",
        "kernel network program is invalid or cannot be verified",
    )
}

#[cfg(test)]
mod tests;
