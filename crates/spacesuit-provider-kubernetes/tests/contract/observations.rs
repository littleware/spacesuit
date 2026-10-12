//! TC-CON-BACKEND-KUBERNETES-001: readiness requires coherent physical evidence.
use super::{deployment, support, validator};
use serde_json::{Value, json};
use spacesuit_provider_kubernetes::{
    Deployment, KubernetesProviderResponseExtension, PrimaryProcessObservation,
    PrimarySecurityObservation, StorageObservation,
};

pub(super) fn fixture() -> Value {
    let installation = deployment();
    let request = support::network_request();
    let target = &request["desired"]["target"];
    let digest = &installation["defaultRuntime"]["qualificationDigest"];
    let observed_at = "2026-10-10T12:00:00Z";
    let claim_uid = "00000000-0000-0000-0000-000000000006";
    json!({
        "kind": "kubernetes-response", "runtimeId": installation["runtimeId"],
        "namespace": installation["workloadNamespace"], "observation": "present",
        "resources": [{
            "runtimeId": installation["runtimeId"], "namespaceUid": target["workloadNamespaceUid"],
            "kind": "PersistentVolumeClaim", "apiGroup": "", "name": "environment-disk",
            "uid": claim_uid, "resourceVersion": "5", "scope": "environment",
            "intentDigest": digest,
            "owner": {"projectId": "project", "environmentId": target["environmentId"], "generation": 1}
        }],
        "applicationReady": true, "deletions": [],
        "physical": {
            "podUid": target["podUid"], "containerId": target["containerId"],
            "nodeName": target["nodeName"], "restartCount": target["restartCount"],
            "imageDigest": installation["images"]["controller"], "runtimeArtifactDigest": digest,
            "session": "session-1", "environmentGeneration": 1, "appServerProcessGeneration": 1,
            "primary": {
                "schemaVersion": "spacesuit.kubernetes-primary-observation/v1",
                "kind": "primary-process-observation", "podUid": target["podUid"],
                "containerId": target["containerId"], "admissionNonceDigest": target["admissionNonceDigest"],
                "supervisorIdentityDigest": target["supervisorIdentityDigest"], "complete": true,
                "observedAt": observed_at,
                "appServerProcesses": [{"pid": 4242, "startTimeTicks": 1001, "runtimeArtifactDigest": digest}]
            },
            "storage": [{
                "scope": "environment", "claimUid": claim_uid,
                "volumeName": "pvc-00000000-0000-0000-0000-000000000007",
                "state": "bound", "filesystem": "ext4", "qualificationDigest": digest,
                "idmappedMount": true, "writerState": "exclusive"
            }],
            "network": {
                "binding": {"target": target, "engine": request["engine"],
                    "bindings": request["desired"]["bindings"]},
                "programDigest": digest, "programState": "matched", "programDisposition": "installed",
                "policyServices": "not-required", "listenerBindingDigest": null,
                "observedAt": observed_at, "freshForMilliseconds": 2000
            },
            "termination": "running", "observedAt": observed_at,
            "security": {
                "mode": "default", "uid": 1000, "gid": 1000, "hostUsers": false,
                "agentElevation": true, "noNewPrivileges": false,
                "effectiveCapabilities": [], "permittedCapabilities": [], "boundingCapabilities": ["CHOWN"],
                "qualificationDigest": digest, "sandboxProfileDigest": digest
            }
        }
    })
}

fn accepts(value: &Value) -> bool {
    serde_json::from_value::<KubernetesProviderResponseExtension>(value.clone())
        .is_ok_and(|response| response.validate().is_ok())
}

#[test]
fn storage_observation_accepts_api_volume_names_and_preserves_claim_identity() {
    let check = validator("StorageObservation");
    let original = fixture()["physical"]["storage"][0].clone();
    for (name, expected) in [
        ("pvc-00000000-0000-0000-0000-000000000007".into(), true),
        ("disk.example".into(), true),
        ("a".repeat(253), true),
        ("a".repeat(254), false),
        (String::new(), false),
        ("disk..example".into(), false),
        ("../volume".into(), false),
        ("Disk".into(), false),
        ("-volume".into(), false),
    ] {
        let mut value = original.clone();
        value["volumeName"] = json!(name);
        assert_eq!(check.is_valid(&value), expected);
        let accepted = serde_json::from_value::<StorageObservation>(value.clone())
            .is_ok_and(|record| record.validate().is_ok());
        assert_eq!(accepted, expected);
        if expected {
            let record: StorageObservation = serde_json::from_value(value.clone()).unwrap();
            assert_eq!(serde_json::to_value(record).unwrap(), value);
        }
    }
    for field in ["claimUid", "volumeName"] {
        let mut missing = original.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(!check.is_valid(&missing));
        assert!(serde_json::from_value::<StorageObservation>(missing).is_err());
    }
}

pub(super) fn strong_fixture() -> Value {
    let mut value = fixture();
    let digest = value["physical"]["runtimeArtifactDigest"].clone();
    let physical = &mut value["physical"];
    physical["security"]["mode"] = json!("strong");
    physical["security"]["agentElevation"] = json!(false);
    physical["security"]["noNewPrivileges"] = json!(true);
    physical["security"]["boundingCapabilities"] = json!([]);
    physical["network"]["policyServices"] = json!("healthy");
    physical["network"]["listenerBindingDigest"] = digest.clone();
    physical["network"]["binding"]["bindings"]["policy"] = json!({
        "kind": "kubernetes-policy-pod", "policyId": "policy",
        "serviceUid": "00000000-0000-0000-0000-000000000008",
        "serviceAddress": {"family": "ipv4", "address": "10.43.0.8"},
        "policyPodUid": "00000000-0000-0000-0000-000000000009",
        "policyContainerId": "containerd://policy", "policyBootNonceDigest": digest,
        "endpointInventoryDigest": digest, "resolverServicePort": 53, "resolverTargetPort": 1053,
        "routes": [], "translationDigest": digest, "baselineProgramDigest": digest
    });
    value
}

#[test]
fn observations_round_trip_the_current_wire_and_bind_to_the_installation() {
    let installation: Deployment = serde_json::from_value(deployment()).unwrap();
    let check = validator("ProviderResponseExtension");
    for value in [fixture(), strong_fixture()] {
        check.validate(&value).unwrap();
        let response: KubernetesProviderResponseExtension =
            serde_json::from_value(value.clone()).unwrap();
        response.validate_for(&installation).unwrap();
        assert_eq!(serde_json::to_value(response).unwrap(), value);
    }
    let mut removed = fixture();
    removed["applicationReady"] = json!(false);
    removed["observation"] = json!("absent");
    removed.as_object_mut().unwrap().remove("physical");
    removed["deletions"] = json!([{
        "resource": removed["resources"][0], "outcome": "deleted", "observedAt": "2026-10-10T12:00:00Z"
    }]);
    check.validate(&removed).unwrap();
    assert!(accepts(&removed));
    let duplicate = removed["deletions"][0].clone();
    removed["deletions"].as_array_mut().unwrap().push(duplicate);
    assert!(!check.is_valid(&removed));
    assert!(!accepts(&removed));
}

#[test]
fn security_modes_match_the_canonical_schema_matrix() {
    let check = validator("PrimarySecurityObservation");
    let base = fixture()["physical"]["security"].clone();
    for mode in ["default", "strong"] {
        for elevation in [false, true] {
            for no_new_privileges in [false, true] {
                for capabilities in [json!([]), json!(["CHOWN"]), json!(["NET_ADMIN"])] {
                    let mut value = base.clone();
                    value["mode"] = json!(mode);
                    value["agentElevation"] = json!(elevation);
                    value["noNewPrivileges"] = json!(no_new_privileges);
                    for field in [
                        "effectiveCapabilities",
                        "permittedCapabilities",
                        "boundingCapabilities",
                    ] {
                        value[field] = capabilities.clone();
                    }
                    let valid = serde_json::from_value::<PrimarySecurityObservation>(value.clone())
                        .is_ok_and(|security| security.validate().is_ok());
                    assert_eq!(valid, check.is_valid(&value), "{value}");
                }
            }
        }
    }
}

#[test]
fn readiness_requires_complete_primary_storage_and_network_evidence() {
    let check = validator("ProviderResponseExtension");
    for (pointer, replacement) in [
        ("/physical/primary/complete", json!(false)),
        ("/physical/primary/appServerProcesses", json!([])),
        ("/physical/storage/0/state", json!("pending")),
        ("/physical/storage/0/idmappedMount", json!(false)),
        ("/physical/storage/0/writerState", json!("unknown")),
        ("/physical/network/programState", json!("unverifiable")),
        ("/physical/termination", json!("unknown")),
        ("/observation", json!("unknown")),
    ] {
        let mut value = fixture();
        *value.pointer_mut(pointer).unwrap() = replacement;
        assert!(!accepts(&value), "{pointer}");
        assert!(!check.is_valid(&value), "{pointer}");
        value["applicationReady"] = json!(false);
        check.validate(&value).unwrap();
        assert!(accepts(&value), "{pointer}");
    }
    let mut value = strong_fixture();
    value["physical"]["network"]["policyServices"] = json!("unavailable");
    assert!(!accepts(&value));
    value["applicationReady"] = json!(false);
    assert!(accepts(&value));
}

#[test]
fn mixed_boots_and_foreign_claims_cannot_supply_readiness() {
    let installation: Deployment = serde_json::from_value(deployment()).unwrap();
    for (pointer, replacement) in [
        (
            "/physical/primary/podUid",
            json!("00000000-0000-0000-0000-000000000090"),
        ),
        (
            "/physical/primary/containerId",
            json!("containerd://replacement"),
        ),
        ("/physical/network/binding/target/nodeName", json!("node-2")),
        ("/physical/network/binding/target/restartCount", json!(1)),
        (
            "/physical/primary/admissionNonceDigest",
            json!(format!("sha256:{}", "b".repeat(64))),
        ),
        (
            "/physical/primary/appServerProcesses/0/runtimeArtifactDigest",
            json!(format!("sha256:{}", "b".repeat(64))),
        ),
        (
            "/physical/storage/0/claimUid",
            json!("00000000-0000-0000-0000-000000000090"),
        ),
        (
            "/physical/security/qualificationDigest",
            json!(format!("sha256:{}", "b".repeat(64))),
        ),
        (
            "/physical/security/sandboxProfileDigest",
            json!(format!("sha256:{}", "b".repeat(64))),
        ),
        (
            "/resources/0/owner/environmentId",
            json!("another-environment"),
        ),
        (
            "/namespace/uid",
            json!("00000000-0000-0000-0000-000000000090"),
        ),
    ] {
        let mut value = fixture();
        *value.pointer_mut(pointer).unwrap() = replacement;
        let response: KubernetesProviderResponseExtension = serde_json::from_value(value).unwrap();
        assert!(response.validate_for(&installation).is_err(), "{pointer}");
    }
}

#[test]
fn observation_wire_bounds_and_closed_fields_match_the_schema() {
    let schema: Value = serde_json::from_str(include_str!(
        "../../../../spec/system/interfaces/backend-kubernetes/schema.json"
    ))
    .unwrap();
    let check = validator("PrimaryProcessObservation");
    let base = fixture()["physical"]["primary"].clone();
    let limit = schema["$defs"]["PrimaryProcessObservation"]["properties"]["appServerProcesses"]["maxItems"].as_u64().unwrap();
    for count in [0, 1, limit - 1, limit, limit + 1] {
        let mut value = base.clone();
        value["appServerProcesses"] = (1..=count)
            .map(|pid| {
                let mut process = base["appServerProcesses"][0].clone();
                process["pid"] = json!(pid);
                process
            })
            .collect();
        let valid = serde_json::from_value::<PrimaryProcessObservation>(value.clone())
            .is_ok_and(|primary| primary.validate().is_ok());
        assert_eq!(valid, check.is_valid(&value), "count={count}");
    }
    let check = validator("ProviderResponseExtension");
    let limit =
        schema["$defs"]["PhysicalObservation"]["properties"]["environmentGeneration"]["maximum"]
            .as_u64()
            .unwrap();
    for generation in [0, 1, limit, limit + 1] {
        let mut value = fixture();
        value["physical"]["environmentGeneration"] = json!(generation);
        assert_eq!(accepts(&value), check.is_valid(&value));
    }
    for (field, replacement) in [
        ("reason", Value::Null),
        ("physical", Value::Null),
        ("unknown", json!(true)),
    ] {
        let mut value = fixture();
        value[field] = replacement;
        assert!(!check.is_valid(&value));
        assert!(!accepts(&value));
    }
}
