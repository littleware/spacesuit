//! Read-only native discovery of the supported local cluster infrastructure.
//! No Docker endpoint or authority is copied into the cluster Controller.
use super::discovery::{ClusterFacts, cidr};
use crate::{KubernetesError, KubernetesReason};
use serde_json::Value;
use spacesuit_core::{
    network_control::CidrNetwork,
    process::{
        CancellationToken, NativeCommand, NativeProcessTermination, SupervisedTermination,
        SupervisionLimits,
    },
};
use std::time::Duration;

fn unavailable() -> KubernetesError {
    KubernetesError::new(
        KubernetesReason::UnsupportedCapability,
        "setup requires the local k3d cell with one shared volume mounted on every node",
    )
}

fn docker(arguments: &[&str]) -> Result<Vec<u8>, KubernetesError> {
    let mut command = NativeCommand::new("docker")
        .map_err(|_| unavailable())?
        .args(arguments.iter().copied());
    for key in [
        "PATH",
        "PATHEXT",
        "SystemRoot",
        "WINDIR",
        "USERPROFILE",
        "HOME",
        "TEMP",
        "TMP",
        "LOCALAPPDATA",
        "APPDATA",
        "DOCKER_CONFIG",
        "DOCKER_CONTEXT",
        "DOCKER_HOST",
        "DOCKER_TLS_VERIFY",
        "DOCKER_CERT_PATH",
    ] {
        if let Some(value) = std::env::var_os(key) {
            command = command.env(key, value);
        }
    }
    let limits = SupervisionLimits::new(4 * 1024 * 1024, 4 * 1024 * 1024, Duration::from_secs(30))
        .map_err(|_| unavailable())?;
    let output = command
        .run_supervised(None, limits, CancellationToken::default())
        .map_err(|_| unavailable())?;
    if output.termination != SupervisedTermination::Natural
        || output.process != (NativeProcessTermination::Exit { exit_code: 0 })
    {
        return Err(unavailable());
    }
    Ok(output.stdout)
}

fn json(arguments: &[&str]) -> Result<Value, KubernetesError> {
    serde_json::from_slice(&docker(arguments)?).map_err(|_| unavailable())
}

fn string<'a>(value: &'a Value, key: &str) -> Result<&'a str, KubernetesError> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .ok_or_else(unavailable)
}

fn contains(outer: &CidrNetwork, inner: &CidrNetwork) -> bool {
    match (outer, inner) {
        (
            CidrNetwork::Ipv4 {
                address: outer,
                prefix_length: prefix,
            },
            CidrNetwork::Ipv4 {
                address: inner,
                prefix_length: length,
            },
        ) if prefix <= length => {
            let mask = u32::MAX.checked_shl(32 - u32::from(*prefix)).unwrap_or(0);
            u32::from(*outer) == u32::from(*inner) & mask
        }
        _ => false,
    }
}

pub(super) fn verify(facts: &mut ClusterFacts) -> Result<(), KubernetesError> {
    // Freeze the local Docker connection before querying exact container IDs.
    let context = String::from_utf8(docker(&["context", "show"])?).map_err(|_| unavailable())?;
    let context = context.trim();
    if context.is_empty() || context.len() > 255 || context.chars().any(char::is_control) {
        return Err(unavailable());
    }
    let mut binding = None;
    let mut pod_range = None;
    for node in &facts.nodes {
        let value = json(&[
            "--context",
            context,
            "inspect",
            "--format",
            r#"{"id":{{json .Id}},"name":{{json .Name}},"hostname":{{json .Config.Hostname}},"cluster":{{json (index .Config.Labels "k3d.cluster")}},"running":{{json .State.Running}},"mounts":{{json .Mounts}},"networks":{{json .NetworkSettings.Networks}}}"#,
            "--",
            &node.name,
        ])?;
        if string(&value, "name")? != format!("/{}", node.name)
            || string(&value, "hostname")? != node.name
            || value["running"] != true
        {
            return Err(unavailable());
        }
        let mounts = value["mounts"].as_array().ok_or_else(unavailable)?;
        let mut shared = mounts
            .iter()
            .filter(|mount| mount["Destination"] == "/var/lib/spacesuit-shared");
        let mount = shared.next().ok_or_else(unavailable)?;
        if shared.next().is_some() || mount["Type"] != "volume" || mount["RW"] != true {
            return Err(unavailable());
        }
        let networks = value["networks"].as_object().ok_or_else(unavailable)?;
        if networks.len() != 1 {
            return Err(unavailable());
        }
        let network = networks.values().next().expect("one network");
        let node_ip = cidr(&format!("{}/32", string(network, "IPAddress")?))?;
        if !node.infrastructure_addresses.contains(&node_ip) {
            return Err(unavailable());
        }
        let current = (
            string(&value, "cluster")?.to_owned(),
            string(mount, "Name")?.to_owned(),
            string(network, "NetworkID")?.to_owned(),
        );
        if binding.as_ref().is_some_and(|bound| bound != &current) {
            return Err(unavailable());
        }
        binding = Some(current);
        // K3s writes its effective Flannel address range here. Reading the
        // generated range avoids guessing from one allocated node subnet.
        let flannel = json(&[
            "--context",
            context,
            "exec",
            string(&value, "id")?,
            "cat",
            "/var/lib/rancher/k3s/agent/etc/flannel/net-conf.json",
        ])?;
        if flannel["EnableIPv4"] != true || flannel["EnableIPv6"] != false {
            return Err(unavailable());
        }
        let current = cidr(string(&flannel, "Network")?)?;
        if pod_range.as_ref().is_some_and(|range| range != &current) {
            return Err(unavailable());
        }
        pod_range = Some(current);
    }
    let (_, _, network) = binding.ok_or_else(unavailable)?;
    let ranges = json(&[
        "--context",
        context,
        "network",
        "inspect",
        "--format",
        "{{json .IPAM.Config}}",
        &network,
    ])?;
    let ranges = ranges
        .as_array()
        .ok_or_else(unavailable)?
        .iter()
        .map(|range| cidr(string(range, "Subnet")?))
        .collect::<Result<Vec<_>, _>>()?;
    let pod_range = pod_range.ok_or_else(unavailable)?;
    if !facts
        .network
        .pod_cidrs
        .iter()
        .all(|subnet| contains(&pod_range, subnet))
        || !facts
            .network
            .node_infrastructure_cidrs
            .iter()
            .all(|ip| ranges.iter().any(|subnet| contains(subnet, ip)))
    {
        return Err(unavailable());
    }
    facts.network.pod_cidrs = vec![pod_range];
    facts.network.node_infrastructure_cidrs = ranges;
    // Keep the metadata endpoint protected even in this local cell, which does
    // not provision that service. Absence is never used to grant access to it.
    facts.network.metadata_ips = vec![
        spacesuit_core::network_control::IpAddress::parse("ipv4", "169.254.169.254")
            .expect("fixed metadata endpoint"),
    ];
    Ok(())
}
