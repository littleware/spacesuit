//! TC-CON-NETWORK-CONTROL-001: typed physical bindings match the closed schema.
use super::*;
use serde_json::{Value, json};

fn target(role: &str, pod: &str) -> Value {
    json!({
        "runtimeId": "runtime", "environmentId": "environment", "role": role,
        "workloadNamespaceUid": "00000000-0000-0000-0000-000000000001",
        "nodeName": "node", "podUid": pod,
        "networkNamespaceIdentityDigest": Digest::of_text("namespace"),
        "interfaceInventoryDigest": Digest::of_text("interfaces"),
        "podAddresses": [{"family": "ipv4", "address": "10.42.0.5"}]
    })
}

fn realization() -> Value {
    json!({
        "privateControlIngress": [],
        "policy": {
            "kind": "kubernetes-policy-pod", "policyId": "policy",
            "serviceUid": "00000000-0000-0000-0000-000000000002",
            "serviceAddress": {"family": "ipv4", "address": "10.43.0.5"},
            "policyPodUid": "00000000-0000-0000-0000-000000000003",
            "policyContainerId": "containerd://policy", "policyBootNonceDigest": Digest::of_text("boot"),
            "endpointInventoryDigest": Digest::of_text("endpoints"),
            "resolverServicePort": 53, "resolverTargetPort": 1053,
            "routes": [{"routeId":"web", "protocol":"tcp", "syntheticAddress":{"family":"ipv4", "address":"198.19.0.10"}, "servicePort":20443, "targetPort":20443, "upstreamTls":"route-declared", "routePort":443}],
            "translationDigest": Digest::of_text("translation"), "baselineProgramDigest": Digest::of_text("baseline")
        },
        "policyPeer": target("environment", "00000000-0000-0000-0000-000000000004")
    })
}

#[test]
fn physical_bindings_round_trip_against_the_canonical_schema() {
    let mut schema: Value = serde_json::from_str(include_str!(
        "../../../../../spec/system/interfaces/network-control/schema.json"
    ))
    .unwrap();
    schema.as_object_mut().unwrap().remove("oneOf");
    schema["$ref"] = json!("#/$defs/KubernetesNetworkBinding");
    let validator = jsonschema::validator_for(&schema).unwrap();
    for role in ["environment", "policy"] {
        let mut bindings = realization();
        if role == "environment" {
            bindings = json!({"privateControlIngress": []});
        }
        let value = json!({
            "target": target(role, "00000000-0000-0000-0000-000000000003"),
            "engine": {"namespaceUid":"00000000-0000-0000-0000-000000000005", "podUid":"00000000-0000-0000-0000-000000000006", "containerId":"containerd://engine", "nodeName":"node", "incarnationDigest":Digest::of_text("incarnation")},
            "bindings": bindings
        });
        validator.validate(&value).unwrap();
        let decoded: KubernetesNetworkBinding = serde_json::from_value(value.clone()).unwrap();
        decoded.engine.validate().unwrap();
        decoded.bindings.validate_for(&decoded.target).unwrap();
        assert_eq!(serde_json::to_value(decoded).unwrap(), value);
    }
}

#[test]
fn policy_bindings_reject_missing_or_crossed_environment_identity() {
    let target: KubernetesNetworkTarget =
        serde_json::from_value(target("policy", "00000000-0000-0000-0000-000000000003")).unwrap();
    for (pointer, replacement) in [
        ("/policyPeer/runtimeId", json!("another-runtime")),
        ("/policyPeer/environmentId", json!("another-environment")),
        (
            "/policyPeer/workloadNamespaceUid",
            json!("00000000-0000-0000-0000-000000000009"),
        ),
        (
            "/policyPeer/podUid",
            json!("00000000-0000-0000-0000-000000000003"),
        ),
        ("/policyPeer/role", json!("policy")),
        (
            "/policy/policyPodUid",
            json!("00000000-0000-0000-0000-000000000009"),
        ),
        ("/policy/resolverTargetPort", json!(53)),
        ("/policy/routes/0/routePort", json!(0)),
    ] {
        let mut value = realization();
        *value.pointer_mut(pointer).unwrap() = replacement;
        let decoded: KubernetesNetworkRealization = serde_json::from_value(value).unwrap();
        assert!(decoded.validate_for(&target).is_err(), "{pointer}");
    }
    for field in ["policy", "policyPeer"] {
        let mut value = realization();
        value.as_object_mut().unwrap().remove(field);
        let decoded: KubernetesNetworkRealization = serde_json::from_value(value).unwrap();
        assert!(decoded.validate_for(&target).is_err());
    }
    let mut value = realization();
    value["rawRules"] = json!("accept");
    assert!(serde_json::from_value::<KubernetesNetworkRealization>(value).is_err());
}

#[test]
fn replacement_service_boots_preserve_authority_but_cannot_change_routes() {
    let prior: KubernetesNetworkRealization = serde_json::from_value(realization()).unwrap();
    let mut replacement = prior.clone();
    let policy = replacement.policy.as_mut().unwrap();
    policy.policy_pod_uid = "00000000-0000-0000-0000-000000000009".into();
    policy.policy_container_id = "containerd://replacement".into();
    policy.policy_boot_nonce_digest = Digest::of_text("replacement boot");
    policy.endpoint_inventory_digest = Digest::of_text("replacement endpoints");
    policy.baseline_program_digest = Digest::of_text("replacement baseline");
    assert!(prior.same_authority(&replacement));
    replacement.policy.as_mut().unwrap().routes[0].route_port = 8443;
    assert!(!prior.same_authority(&replacement));

    let route = crate::network_control::PrivateControlIngress::radio_hub_ssh().unwrap();
    let prior = KubernetesNetworkRealization {
        private_control_ingress: vec![RealizedPrivateControlIngress {
            route_id: route.route_id,
            peer: route.peer,
            protocol: route.protocol,
            environment_port: route.environment_port,
            identity_binding: route.identity_binding,
            source_address: IpAddress::parse("ipv4", "10.42.0.10").unwrap(),
            provider_handle: NetworkId::new("old-hub-pod").unwrap(),
        }],
        policy: None,
        policy_peer: None,
    };
    let mut replacement = prior.clone();
    replacement.private_control_ingress[0].source_address =
        IpAddress::parse("ipv4", "10.42.0.11").unwrap();
    replacement.private_control_ingress[0].provider_handle = NetworkId::new("new-hub-pod").unwrap();
    assert!(prior.same_authority(&replacement));
    replacement.private_control_ingress[0].environment_port = 2223;
    assert!(!prior.same_authority(&replacement));
}
