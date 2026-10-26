//! TC-CON-BACKEND-KUBERNETES-001: generated records match the canonical schema.
use serde_json::{Value, json};
use spacesuit_core::host_control::Id;
use spacesuit_provider_kubernetes::{Deployment, ObjectName, ObjectUid, RuntimeConnection};
use std::path::Path;
mod support;
use spacesuit_core::network_control::{KubernetesNetworkRole, NetworkPlan};
use spacesuit_provider_kubernetes::network::*;
use support::deployment;
#[path = "contract/bindings.rs"]
mod bindings;
#[path = "contract/observations.rs"]
mod observations;
#[path = "contract/resource_sets.rs"]
mod resource_sets;

#[test]
fn private_hub_actions_follow_the_canonical_header_contract() {
    use spacesuit_core::runtime_control::hub_control::HubControlHeader;
    let schema: Value = serde_json::from_str(include_str!(
        "../../../spec/system/interfaces/backend-kubernetes/schema.json"
    ))
    .unwrap();
    let check = validator("HubControlHeader");
    for action in schema["$defs"]["HubControlHeader"]["properties"]["action"]["enum"]
        .as_array()
        .unwrap()
    {
        let value = json!({"action": action});
        check.validate(&value).unwrap();
        let header: HubControlHeader = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(header).unwrap(), value);
    }
    for value in [
        json!({}),
        json!({"action":"unknown"}),
        json!({"action":"status", "extra":true}),
    ] {
        assert!(!check.is_valid(&value));
        assert!(serde_json::from_value::<HubControlHeader>(value).is_err());
    }
    assert!(
        serde_json::from_slice::<HubControlHeader>(br#"{"action":"status","action":"status"}"#)
            .is_err()
    );
}

fn validator(definition: &str) -> jsonschema::Validator {
    let mut schema: Value = serde_json::from_str(include_str!(
        "../../../spec/system/interfaces/backend-kubernetes/schema.json"
    ))
    .unwrap();
    schema.as_object_mut().unwrap().remove("oneOf");
    schema["$ref"] = json!(format!("#/$defs/{definition}"));
    let network: Value = serde_json::from_str(include_str!(
        "../../../spec/system/interfaces/network-control/schema.json"
    ))
    .unwrap();
    let host: Value = serde_json::from_str(include_str!(
        "../../../spec/system/interfaces/host-control/schema.json"
    ))
    .unwrap();
    let runtime: Value = serde_json::from_str(include_str!(
        "../../../spec/system/interfaces/host-control/runtime-controller.schema.json"
    ))
    .unwrap();
    let mut registry = jsonschema::Registry::new();
    for document in [&schema, &network, &host, &runtime] {
        registry = registry
            .add(document["$id"].as_str().unwrap(), document)
            .unwrap();
    }
    let registry = registry.prepare().unwrap();
    jsonschema::options()
        .with_registry(&registry)
        .should_validate_formats(true)
        .build(&schema)
        .unwrap()
}

#[test]
fn resource_handles_follow_the_canonical_scope_kind_and_owner_contract() {
    use spacesuit_provider_kubernetes::ResourceHandle;
    let schema: Value = serde_json::from_str(include_str!(
        "../../../spec/system/interfaces/backend-kubernetes/schema.json"
    ))
    .unwrap();
    let definition = &schema["$defs"]["ResourceHandle"];
    let check = validator("ResourceHandle");
    let base = json!({
        "runtimeId":"runtime:1", "namespaceUid":"00000000-0000-0000-0000-000000000002",
        "kind":"Pod", "apiGroup":"", "name":"owned-compute",
        "uid":"00000000-0000-0000-0000-000000000080", "resourceVersion":"8",
        "scope":"compute", "intentDigest":format!("sha256:{}", "a".repeat(64)),
        "owner":{"projectId":"Project:1", "environmentId":"environment_1", "creationIdempotencyKey":"original-creation"}
    });
    let accepts = |value: Value| {
        serde_json::from_value::<ResourceHandle>(value)
            .is_ok_and(|handle| handle.validate().is_ok())
    };
    check.validate(&base).unwrap();
    let handle: ResourceHandle = serde_json::from_value(base.clone()).unwrap();
    assert_eq!(serde_json::to_value(handle).unwrap(), base);
    // Compare the implementation against the authoritative schema's entire
    // small closed matrix, instead of copying its scope/kind rules into a test.
    for scope in definition["properties"]["scope"]["enum"]
        .as_array()
        .unwrap()
    {
        for kind in definition["properties"]["kind"]["enum"].as_array().unwrap() {
            for group in definition["properties"]["apiGroup"]["enum"]
                .as_array()
                .unwrap()
            {
                let mut value = base.clone();
                value["scope"] = scope.clone();
                value["kind"] = kind.clone();
                value["apiGroup"] = group.clone();
                assert_eq!(
                    accepts(value.clone()),
                    check.is_valid(&value),
                    "scope={scope} kind={kind} group={group}"
                );
            }
        }
    }
    let limit = schema["$defs"]["ResourceOwner"]["properties"]["generation"]["maximum"]
        .as_u64()
        .unwrap();
    for generation in [0, 1, limit, limit + 1] {
        let mut value = base.clone();
        value["owner"]
            .as_object_mut()
            .unwrap()
            .remove("creationIdempotencyKey");
        value["owner"]["generation"] = json!(generation);
        assert_eq!(accepts(value.clone()), check.is_valid(&value));
    }
    for (pointer, replacement) in [
        ("/scope", json!("unknown")),
        ("/apiGroup", json!("unknown")),
        ("/runtimeId", json!("invalid runtime")),
        ("/owner/projectId", json!("invalid project")),
        ("/owner/creationIdempotencyKey", json!("invalid key")),
        ("/owner/creationIdempotencyKey", Value::Null),
    ] {
        let mut value = base.clone();
        *value.pointer_mut(pointer).unwrap() = replacement;
        assert!(!check.is_valid(&value));
        assert!(!accepts(value), "{pointer}");
    }
    let mut value = base;
    value["owner"]["generation"] = json!(1);
    assert!(!accepts(value.clone()));
    value["owner"].as_object_mut().unwrap().remove("generation");
    value["owner"]
        .as_object_mut()
        .unwrap()
        .remove("creationIdempotencyKey");
    assert!(!accepts(value));
}

fn network_request() -> NetworkEngineRequest {
    let mut request: NetworkEngineRequest =
        serde_json::from_value(support::network_request()).unwrap();
    let desired = request.desired.as_mut().unwrap();
    let NetworkPlan::BaselineIsolation(plan) = &desired.plan else {
        panic!("baseline fixture")
    };
    desired.expected_program_digest = desired
        .bindings
        .compile_baseline(plan, &desired.target, &request.engine)
        .unwrap()
        .digest()
        .clone();
    request
}

#[test]
fn engine_messages_round_trip_the_canonical_one_target_contract() {
    let mut request = network_request();
    request
        .validate(
            &request.runtime_id,
            &request.workload_namespace_uid,
            &request.engine,
        )
        .unwrap();
    request
        .desired
        .as_ref()
        .unwrap()
        .compile(
            &request.engine,
            &serde_json::from_value::<Deployment>(deployment())
                .unwrap()
                .network,
        )
        .unwrap();
    let request_schema = validator("NetworkEngineRequest");
    let apply = serde_json::to_value(&request).unwrap();
    request_schema.validate(&apply).unwrap();
    assert_eq!(
        serde_json::from_value::<NetworkEngineRequest>(apply).unwrap(),
        request
    );

    let target = request.target().unwrap().clone();
    let mut observation = support::physical_response()["physical"]["network"].clone();
    observation["programDigest"] = json!(request.desired.as_ref().unwrap().expected_program_digest);
    let installed = json!({
        "schemaVersion": "spacesuit.namespace-engine/v1", "kind": "response", "requestId": request.request_id,
        "runtimeId": request.runtime_id, "workloadNamespaceUid": request.workload_namespace_uid,
        "engine": request.engine, "operation": "apply", "observedAt": observation["observedAt"],
        "result": {"target": target, "state": "installed", "observation": observation}
    });
    validator("NetworkEngineResponse")
        .validate(&installed)
        .unwrap();
    serde_json::from_value::<NetworkEngineResponse>(installed.clone())
        .unwrap()
        .validate_for(&request)
        .unwrap();
    let different_digest = json!(spacesuit_core::configuration::Digest::of_text(
        "different evidence"
    ));
    for (pointer, replacement) in [
        (
            "/result/observation/programDigest",
            different_digest.clone(),
        ),
        ("/engine/incarnationDigest", different_digest),
        (
            "/result/target/podUid",
            json!("00000000-0000-0000-0000-000000000099"),
        ),
        (
            "/result/target/containerId",
            json!("containerd://replacement"),
        ),
        ("/result/observation/programState", json!("unverifiable")),
    ] {
        let mut changed = installed.clone();
        *changed.pointer_mut(pointer).unwrap() = replacement;
        let changed: NetworkEngineResponse = serde_json::from_value(changed).unwrap();
        assert!(changed.validate_for(&request).is_err(), "{pointer}");
    }
    let mut missing = installed;
    missing["result"]
        .as_object_mut()
        .unwrap()
        .remove("observation");
    let missing: NetworkEngineResponse = serde_json::from_value(missing).unwrap();
    assert!(missing.validate_for(&request).is_err());

    for operation in [
        NetworkEngineOperation::Inspect,
        NetworkEngineOperation::Remove,
    ] {
        request.operation = operation;
        request.desired = None;
        request.target = (operation == NetworkEngineOperation::Inspect).then(|| target.clone());
        request.quiesced =
            (operation == NetworkEngineOperation::Remove).then(|| QuiescedNetworkTarget {
                target: target.clone(),
                termination_evidence_digest: spacesuit_core::configuration::Digest::of_text(
                    "termination",
                ),
                termination: NetworkTermination::Confirmed,
            });
        request
            .validate(
                &request.runtime_id,
                &request.workload_namespace_uid,
                &request.engine,
            )
            .unwrap();
        request_schema
            .validate(&serde_json::to_value(&request).unwrap())
            .unwrap();
    }
    let hello = NetworkEngineHello {
        schema_version: EngineVersion::V1,
        kind: HelloKind::Hello,
        engine: request.engine.clone(),
        executable_digest: spacesuit_core::configuration::Digest::of_text("engine executable"),
    };
    validator("NetworkEngineHello")
        .validate(&serde_json::to_value(&hello).unwrap())
        .unwrap();
    let response: NetworkEngineResponse = serde_json::from_value(json!({
        "schemaVersion": "spacesuit.namespace-engine/v1", "kind": "response", "requestId": request.request_id,
        "runtimeId": request.runtime_id, "workloadNamespaceUid": request.workload_namespace_uid,
        "engine": request.engine, "operation": "remove", "observedAt": "2026-10-10T00:00:00Z",
        "result": {"target": target, "state": "removed"}
    })).unwrap();
    validator("NetworkEngineResponse")
        .validate(&serde_json::to_value(&response).unwrap())
        .unwrap();
    response.validate_for(&request).unwrap();
    let mut crossed = response;
    crossed.request_id = Id::new("another-request").unwrap();
    assert!(crossed.validate_for(&request).is_err());
}

#[test]
fn engine_rejects_crossed_authority_and_incomplete_bindings_before_compilation() {
    let request = network_request();
    let original = serde_json::to_value(&request).unwrap();
    for (pointer, replacement) in [
        ("/runtimeId", json!("another-runtime")),
        ("/desired/target/runtimeId", json!("another-runtime")),
        (
            "/workloadNamespaceUid",
            json!("00000000-0000-0000-0000-000000000099"),
        ),
        ("/desired/target/nodeName", json!("another-node")),
        ("/desired/plan/protectedCidrs", json!([])),
        ("/engine/containerId", json!("containerd://replaced")),
        (
            "/engine/incarnationDigest",
            json!(spacesuit_core::configuration::Digest::of_text(
                "new process"
            )),
        ),
        (
            "/desired/plan/workloadNamespaceUid",
            json!("00000000-0000-0000-0000-000000000099"),
        ),
        (
            "/desired/plan/interfaceInventoryDigest",
            json!(spacesuit_core::configuration::Digest::of_text(
                "different interfaces"
            )),
        ),
        (
            "/desired/expectedProgramDigest",
            json!(spacesuit_core::configuration::Digest::of_text(
                "different rules"
            )),
        ),
        ("/operation", json!("remove")),
    ] {
        let mut changed = original.clone();
        *changed.pointer_mut(pointer).unwrap() = replacement;
        let changed: NetworkEngineRequest = serde_json::from_value(changed).unwrap();
        assert!(
            changed
                .validate(
                    &request.runtime_id,
                    &request.workload_namespace_uid,
                    &request.engine
                )
                .and_then(|()| changed
                    .desired
                    .as_ref()
                    .unwrap()
                    .compile(
                        &request.engine,
                        &serde_json::from_value::<Deployment>(deployment())
                            .unwrap()
                            .network
                    )
                    .map(|_| ()))
                .is_err(),
            "{pointer}"
        );
    }
    for field in ["bindings", "expectedProgramDigest"] {
        let mut changed = original.clone();
        changed["desired"].as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<NetworkEngineRequest>(changed).is_err());
    }
    let mut changed = original.clone();
    changed["target"] = original["desired"]["target"].clone();
    let changed: NetworkEngineRequest = serde_json::from_value(changed).unwrap();
    assert!(changed.target().is_err());
    let mut changed = original.clone();
    changed["desired"] = Value::Null;
    assert!(serde_json::from_value::<NetworkEngineRequest>(changed).is_err());
    let mut changed = original;
    changed["desired"]["rawRules"] = json!("accept");
    assert!(serde_json::from_value::<NetworkEngineRequest>(changed).is_err());
}

#[test]
fn baseline_ingress_requires_the_exact_requested_routes_and_role() {
    let mut request = network_request();
    let desired = request.desired.as_mut().unwrap();
    let NetworkPlan::BaselineIsolation(plan) = &mut desired.plan else {
        panic!("baseline fixture")
    };
    let hub = spacesuit_core::network_control::PrivateControlIngress::radio_hub_ssh().unwrap();
    plan.private_control_ingress.push(hub);
    assert!(
        desired
            .bindings
            .compile_baseline(plan, &desired.target, &request.engine)
            .is_err()
    );
    desired.bindings.private_control_ingress = serde_json::from_value(json!([{
        "routeId": "radio-hub-session-ssh", "peer": "installation-radio-hub", "protocol": "tcp",
        "environmentPort": 2222, "identityBinding": "provider-verified-network-attachment",
        "sourceAddress": {"family": "ipv4", "address": "10.42.1.9"}, "providerHandle": "hub-pod"
    }]))
    .unwrap();
    desired
        .bindings
        .compile_baseline(plan, &desired.target, &request.engine)
        .unwrap();
    desired.bindings.private_control_ingress[0].environment_port = 2223;
    assert!(
        desired
            .bindings
            .compile_baseline(plan, &desired.target, &request.engine)
            .is_err()
    );
    desired.target.role = KubernetesNetworkRole::Policy;
    assert!(desired.bindings.validate_for(&desired.target).is_err());
}

#[test]
fn deployment_freezes_native_architecture_and_preserves_existing_identity() {
    use spacesuit_core::{configuration::Digest, operations::TargetArchitecture};
    let check = validator("Deployment");
    let existing = deployment();
    let existing_digest = Digest::of_json(&existing).unwrap();
    let typed: Deployment = serde_json::from_value(existing.clone()).unwrap();
    assert_eq!(typed.architecture(), TargetArchitecture::Amd64);
    assert_eq!(serde_json::to_value(&typed).unwrap(), existing);
    assert_eq!(
        typed.backend_configuration().unwrap().deployment_digest,
        existing_digest
    );
    for architecture in [TargetArchitecture::Arm64, TargetArchitecture::Amd64] {
        let mut value = existing.clone();
        value["architecture"] = json!(architecture);
        check.validate(&value).unwrap();
        let typed: Deployment = serde_json::from_value(value.clone()).unwrap();
        typed.validate().unwrap();
        assert_eq!(typed.architecture(), architecture);
        assert_eq!(serde_json::to_value(&typed).unwrap(), value);
        assert_ne!(
            typed.backend_configuration().unwrap().deployment_digest,
            existing_digest
        );
    }
    for architecture in [json!("unsupported"), json!(null), json!(7)] {
        let mut invalid = existing.clone();
        invalid["architecture"] = architecture;
        assert!(!check.is_valid(&invalid));
        assert!(serde_json::from_value::<Deployment>(invalid).is_err());
    }
}

#[test]
fn deployment_round_trips_with_optional_radio_and_sources() {
    let validator = validator("Deployment");
    for radio in [false, true] {
        for shared_sources in [false, true] {
            let mut value = deployment();
            value["radioEnabled"] = json!(radio);
            if radio {
                value["images"]["hub"] = value["images"]["controller"].clone();
                value["storage"]["hubGiB"] = json!(1);
                value["resources"]["hub"] = json!({"cpuRequestMilli":100, "cpuLimitMilli":500, "memoryRequestMiB":128, "memoryLimitMiB":512, "ephemeralLimitMiB":256});
                value["controlTls"] =
                    json!({"controllerSecretName":"controller-tls", "hubSecretName":"hub-tls"});
            }
            if !shared_sources {
                value["storage"]
                    .as_object_mut()
                    .unwrap()
                    .remove("sourcesGiB");
            }
            validator.validate(&value).unwrap();
            let typed: Deployment = serde_json::from_value(value.clone()).unwrap();
            typed.validate().unwrap();
            assert_eq!(serde_json::to_value(typed).unwrap(), value);
        }
    }
}

#[test]
fn generated_deployment_rejects_incomplete_or_changed_authority() {
    for (pointer, replacement) in [
        ("/radioEnabled", json!(true)),
        ("/defaultRuntime/hostUsers", json!(true)),
        (
            "/networkEngine/namespace/uid",
            json!("00000000-0000-0000-0000-000000000001"),
        ),
        ("/network/podCidrs", json!([])),
        ("/network/podCidrs/0/address", json!("10.42.0.1")),
        (
            "/network/apiEndpointIps/0",
            json!({"family":"ipv6", "address":"::1"}),
        ),
        ("/resources/controller/cpuRequestMilli", json!(1001)),
        ("/storage/environmentGiB", json!(0)),
        (
            "/images/controller",
            json!("registry.example.test/spacesuit:unverified"),
        ),
        (
            "/networkEngine/profileDirectory",
            json!("/var/lib/../private"),
        ),
        ("/quotas/maxEnvironments", json!(1025)),
    ] {
        let mut value = deployment();
        *value.pointer_mut(pointer).unwrap() = replacement;
        assert!(
            serde_json::from_value::<Deployment>(value)
                .map_or(true, |record| record.validate().is_err()),
            "accepted {pointer}"
        );
    }
    let mut value = deployment();
    value["defaultRuntime"]["seccomp"]["type"] = json!("unknown-policy");
    assert!(serde_json::from_value::<Deployment>(value).is_err());
    let mut value = deployment();
    value["arbitraryApiOperation"] = json!("create");
    assert!(serde_json::from_value::<Deployment>(value).is_err());
}

#[test]
fn namespace_identity_is_independent_of_placement_and_resource_limits() {
    let mut record: Deployment = serde_json::from_value(deployment()).unwrap();
    let fingerprint = record.target_fingerprint().unwrap();
    record.resources.controller.cpu_limit_milli += 1;
    assert_eq!(record.target_fingerprint().unwrap(), fingerprint);
    record.workload_namespace.uid = ObjectUid::new("00000000-0000-0000-0000-000000000009").unwrap();
    assert_ne!(record.target_fingerprint().unwrap(), fingerprint);
}

#[test]
fn runtime_connection_preserves_exact_selection_and_redacts_private_paths() {
    let validator = validator("RuntimeConnection");
    for path in [
        "/private/example/kubeconfig",
        "C:\\private\\example\\kubeconfig",
    ] {
        let record = RuntimeConnection::new(
            Id::new("runtime-1").unwrap(),
            Path::new(path),
            "context-1".to_owned(),
        )
        .unwrap();
        let value = serde_json::to_value(&record).unwrap();
        validator.validate(&value).unwrap();
        assert_eq!(
            serde_json::from_value::<RuntimeConnection>(value).unwrap(),
            record
        );
        assert!(!format!("{record:?}").contains("private"));
    }
    for path in ["relative/config", "/", "C:\\", "/private\nfile"] {
        assert!(
            RuntimeConnection::new(
                Id::new("runtime-1").unwrap(),
                Path::new(path),
                "context-1".to_owned()
            )
            .is_err()
        );
    }
    assert!(ObjectName::new("x".repeat(63)).is_ok());
    assert!(ObjectName::new("x".repeat(64)).is_err());
    assert!(ObjectName::new("logical_name.").is_err());
}
