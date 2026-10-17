use std::{
    io::Write,
    process::{Command, Stdio},
};

use super::*;

fn fixture() -> KernelNetworkProgram {
    let routes = serde_json::from_value::<Vec<NetworkRoute>>(json!([
        {"routeId": "web", "destination": {"kind": "cidr", "network": {"family": "ipv4", "address": "192.0.2.0", "prefixLength": 24}}, "protocols": ["tcp", "udp"], "ports": [80, 443], "routingMode": "direct-explicit-address"},
        {"routeId": "v6", "destination": {"kind": "cidr", "network": {"family": "ipv6", "address": "2001:db8::", "prefixLength": 64}}, "protocols": ["icmp"], "ports": [], "routingMode": "direct-explicit-address"},
        {"routeId": "v4-host", "destination": {"kind": "cidr", "network": {"family": "ipv4", "address": "192.0.2.1", "prefixLength": 32}}, "protocols": ["tcp"], "ports": [25], "routingMode": "direct-explicit-address"},
        {"routeId": "v6-host", "destination": {"kind": "cidr", "network": {"family": "ipv6", "address": "2001:db8::1", "prefixLength": 128}}, "protocols": ["tcp"], "ports": [25], "routingMode": "direct-explicit-address"},
        {"routeId": "v4-any", "destination": {"kind": "cidr", "network": {"family": "ipv4", "address": "0.0.0.0", "prefixLength": 0}}, "protocols": ["udp"], "ports": [123], "routingMode": "direct-explicit-address"},
        {"routeId": "v6-any", "destination": {"kind": "cidr", "network": {"family": "ipv6", "address": "::", "prefixLength": 0}}, "protocols": ["udp"], "ports": [123], "routingMode": "direct-explicit-address"}
    ])).unwrap();
    KernelNetworkProgram::restricted(
        &routes,
        &KernelServiceBindings {
            address: "10.0.0.1".parse().unwrap(),
            resolver_port: 1053,
            routes: vec![KernelRouteTranslation {
                synthetic_address: "198.19.0.10".parse().unwrap(),
                protocol: TransportProtocol::Tcp,
                destination_port: 443,
                listener_port: 20443,
            }],
        },
        &[KernelIngress {
            source: IpAddress::Ipv4 {
                address: "10.0.0.2".parse().unwrap(),
            },
            protocol: TransportProtocol::Tcp,
            port: 2222,
        }],
    )
    .unwrap()
}

fn baseline_plan() -> BaselineIsolationPlan {
    let crate::network_control::NetworkPlan::BaselineIsolation(plan) = serde_json::from_value(json!({
        "kind": "baseline-isolation", "policyId": "baseline", "provider": "kubernetes-hosting",
        "workloadNamespaceUid": "00000000-0000-0000-0000-000000000001",
        "systemNamespaceUid": "00000000-0000-0000-0000-000000000002",
        "engineNamespaceUid": "00000000-0000-0000-0000-000000000003",
        "origins": [{"originId": "primary", "class": "primary-runtime", "provider": "kubernetes-hosting", "ownershipId": "environment", "controlHandle": "primary-pod"}],
        "protectedAddresses": [{"family": "ipv4", "address": "169.254.169.254"}],
        "protectedCidrs": [
            {"family": "ipv4", "address": "10.42.0.0", "prefixLength": 16},
            {"family": "ipv4", "address": "10.43.0.0", "prefixLength": 16},
            {"family": "ipv4", "address": "10.238.27.0", "prefixLength": 24}
        ],
        "selectedDnsAddresses": [{"family": "ipv4", "address": "10.43.0.10"}],
        "privateControlIngress": [],
        "effectivePolicyDigest": Digest::of_text("baseline-policy"),
        "interfaceInventoryDigest": Digest::of_text("baseline-interfaces"),
        "defaultEgress": "allow-except-protected-targets", "containmentClaim": "none",
        "observationFailure": "block-new-admission-preserve-healthy-work"
    })).unwrap() else { panic!("expected baseline plan") };
    *plan
}

#[test]
fn baseline_plan_matches_the_canonical_contract_and_requires_bound_facts() {
    use crate::network_control::NetworkPlan;
    let plan = baseline_plan();
    plan.validate().unwrap();
    let value =
        serde_json::to_value(NetworkPlan::BaselineIsolation(Box::new(plan.clone()))).unwrap();
    let mut schema: Value = serde_json::from_str(include_str!(
        "../../../../../spec/system/interfaces/network-control/schema.json"
    ))
    .unwrap();
    schema.as_object_mut().unwrap().remove("oneOf");
    schema["$ref"] = json!("#/$defs/BaselineIsolationPlan");
    jsonschema::validator_for(&schema)
        .unwrap()
        .validate(&value)
        .unwrap();
    let decoded: NetworkPlan = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(serde_json::to_value(decoded).unwrap(), value);
    let mut changed = plan.clone();
    changed.system_namespace_uid = changed.workload_namespace_uid.clone();
    assert!(changed.validate().is_err());
    let mut changed = plan;
    changed.protected_cidrs.clear();
    assert!(changed.validate().is_err());
    let mut changed = value;
    changed["containmentClaim"] = json!("verified");
    assert!(serde_json::from_value::<NetworkPlan>(changed).is_err());
}

#[test]
fn readback_compares_expressions_order_hooks_and_all_semantic_fields() {
    // TC-CON-NETWORK-CONTROL-001: same count and identity comments are
    // insufficient. Every expression must match the compiled intent.
    let program = fixture();
    let original = json!({"nftables": program.objects});
    assert!(program.matches_observation(&original).unwrap());
    let output_rules = program
        .objects
        .iter()
        .enumerate()
        .filter_map(|(index, value)| {
            (value.pointer("/rule/chain") == Some(&json!("output_filter"))).then_some(index)
        })
        .collect::<Vec<_>>();
    let first = output_rules[0];
    let second = output_rules[1];
    let mut changed = original.clone();
    changed["nftables"][first]["rule"]["expr"] = json!([{"accept": null}]);
    assert!(!program.matches_observation(&changed).unwrap());
    let mut changed = original.clone();
    changed["nftables"]
        .as_array_mut()
        .unwrap()
        .swap(first, second);
    assert!(!program.matches_observation(&changed).unwrap());
    for (field, value) in [
        ("prio", json!(-100)),
        ("hook", json!("prerouting")),
        ("policy", json!("accept")),
    ] {
        let mut changed = original.clone();
        changed["nftables"][2]["chain"][field] = value;
        assert!(!program.matches_observation(&changed).unwrap(), "{field}");
    }
    let mut changed = original.clone();
    changed["nftables"][0]["table"]["flags"] = json!(["dormant"]);
    assert!(!program.matches_observation(&changed).unwrap());
    let mut changed = original;
    changed["nftables"]
        .as_array_mut()
        .unwrap()
        .push(json!({"set": {"family": "inet", "table": TABLE, "name": "unexpected"}}));
    assert!(program.matches_observation(&changed).is_err());
}

#[test]
fn readback_ignores_only_handles_metadata_and_other_tables() {
    let program = fixture();
    let mut observation = program.objects.clone();
    for (index, object) in observation.iter_mut().enumerate() {
        object.as_object_mut().unwrap().values_mut().next().unwrap()["handle"] = json!(index + 900);
    }
    observation.push(json!({"metainfo": {"version": "test"}}));
    observation.push(json!({"table": {"family": "ip", "name": "provider_dns", "handle": 3}}));
    assert!(
        program
            .matches_observation(&json!({"nftables": observation}))
            .unwrap()
    );
}

#[test]
fn replacement_is_one_transaction_and_the_expected_digest_precedes_installation() {
    let program = fixture();
    let request: Value = serde_json::from_slice(&program.installation(true).unwrap()).unwrap();
    assert_eq!(
        request["nftables"][0],
        json!({"delete": {"table": {"family": "inet", "name": "spacesuit"}}})
    );
    assert_eq!(
        request["nftables"].as_array().unwrap().len(),
        program.objects.len() + 1
    );
    assert_eq!(request["nftables"][1]["add"], program.objects[0]);
}

#[test]
#[ignore = "requires Docker and SPACESUIT_TEST_NFT_IMAGE with nftables"]
fn live_kernel_readback_matches_compiled_intent_and_rejects_same_count_mutation() {
    // TC-CON-NETWORK-CONTROL-001 / TC-SEC-BACKEND-KUBERNETES-001.
    // One isolated network namespace, no host mounts or persistent resources.
    let image = std::env::var("SPACESUIT_TEST_NFT_IMAGE").unwrap();
    let name = format!("spacesuit-nft-test-{}", std::process::id());
    let result = Command::new("docker")
        .args([
            "run",
            "--rm",
            "--detach",
            "--name",
            &name,
            "--label",
            "spacesuit.dev.task=wp026-kernel-readback",
            "--network",
            "none",
            "--cpus",
            "1",
            "--memory",
            "128m",
            "--cap-drop",
            "ALL",
            "--cap-add",
            "NET_ADMIN",
            "--read-only",
            "--user",
            "0",
            "--entrypoint",
            "/usr/bin/sleep",
            &image,
            "infinity",
        ])
        .output()
        .unwrap();
    assert!(result.status.success());
    struct Container(String);
    impl Drop for Container {
        fn drop(&mut self) {
            let _ = Command::new("docker")
                .args(["stop", "--time", "1", &self.0])
                .output();
        }
    }
    let container = Container(name);
    let exec = |args: &[&str], input: Option<&[u8]>| {
        let mut child = Command::new("docker")
            .args(["exec", "--interactive", &container.0, "/usr/sbin/nft"])
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        if let Some(input) = input {
            child.stdin.take().unwrap().write_all(input).unwrap();
        }
        drop(child.stdin.take());
        let result = child.wait_with_output().unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        result.stdout
    };
    let program = fixture();
    exec(
        &["--json", "--file", "-"],
        Some(&program.installation(false).unwrap()),
    );
    let readback: Value =
        serde_json::from_slice(&exec(&["--json", "list", "ruleset"], None)).unwrap();
    assert!(
        program.matches_observation(&readback).unwrap(),
        "{readback}"
    );
    let mut replaced = readback["nftables"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|entry| {
            let rule = entry.get("rule")?;
            (rule["chain"] == "output_filter").then(|| rule.clone())
        })
        .unwrap();
    replaced["expr"] = json!([{"accept": null}]);
    let mutation =
        serde_json::to_vec(&json!({"nftables": [{"replace": {"rule": replaced}}]})).unwrap();
    exec(&["--json", "--file", "-"], Some(&mutation));
    let changed: Value =
        serde_json::from_slice(&exec(&["--json", "list", "ruleset"], None)).unwrap();
    assert_eq!(
        readback["nftables"].as_array().unwrap().len(),
        changed["nftables"].as_array().unwrap().len()
    );
    assert!(!program.matches_observation(&changed).unwrap());
    exec(
        &["--json", "--file", "-"],
        Some(&program.installation(true).unwrap()),
    );
    let restored: Value =
        serde_json::from_slice(&exec(&["--json", "list", "ruleset"], None)).unwrap();
    assert!(program.matches_observation(&restored).unwrap());

    let baseline = KernelNetworkProgram::baseline(&baseline_plan(), &[]).unwrap();
    exec(
        &["--json", "--file", "-"],
        Some(&baseline.installation(true).unwrap()),
    );
    let observed: Value =
        serde_json::from_slice(&exec(&["--json", "list", "ruleset"], None)).unwrap();
    assert!(
        baseline.matches_observation(&observed).unwrap(),
        "{observed}"
    );

    let closed = KernelNetworkProgram::drop_all().unwrap();
    exec(
        &["--json", "--file", "-"],
        Some(&closed.installation(true).unwrap()),
    );
    let observed: Value =
        serde_json::from_slice(&exec(&["--json", "list", "ruleset"], None)).unwrap();
    assert!(closed.matches_observation(&observed).unwrap());
}
