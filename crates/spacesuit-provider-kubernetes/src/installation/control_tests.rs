use super::*;
use crate::{client::executor, installation::workloads};
use kube::{Client, client::Body};
use serde_json::{Value, json};
use std::{
    convert::Infallible,
    sync::{Arc, Mutex},
};

const WORKLOAD_UID: &str = "00000000-0000-0000-0000-000000000080";
const POD_UID: &str = "00000000-0000-0000-0000-000000000081";

fn deployment() -> Deployment {
    let mut value = crate::test_support::deployment();
    value["radioEnabled"] = true.into();
    value["images"]["hub"] = value["images"]["controller"].clone();
    value["storage"]["hubGiB"] = 1.into();
    value["resources"]["hub"] = value["resources"]["controller"].clone();
    value["controlTls"] =
        json!({"controllerSecretName":"controller-tls", "hubSecretName":"hub-tls"});
    serde_json::from_value(value).unwrap()
}

fn workload(deployment: &Deployment) -> StatefulSet {
    let mut workload =
        workloads::hub_workload(deployment, "10.43.0.42:9443".parse().unwrap()).unwrap();
    workload.metadata.uid = Some(WORKLOAD_UID.into());
    workload.metadata.resource_version = Some("7".into());
    workload
}

fn hub_pod(deployment: &Deployment, workload: &StatefulSet) -> Pod {
    let mut metadata = workload
        .spec
        .as_ref()
        .unwrap()
        .template
        .metadata
        .clone()
        .unwrap();
    metadata.name = Some("hub-0".into());
    metadata.namespace = Some(deployment.system_namespace.name.as_str().into());
    metadata.uid = Some(POD_UID.into());
    metadata.owner_references = Some(vec![
        k8s_openapi::apimachinery::pkg::apis::meta::v1::OwnerReference {
            api_version: "apps/v1".into(),
            kind: "StatefulSet".into(),
            name: HUB.into(),
            uid: WORKLOAD_UID.into(),
            controller: Some(true),
            ..Default::default()
        },
    ]);
    let mut pod = Pod {
        metadata,
        spec: workload.spec.as_ref().unwrap().template.spec.clone(),
        ..Default::default()
    };
    pod.spec.as_mut().unwrap().node_name = Some("selected-node".into());
    pod.status = Some(serde_json::from_value(json!({
        "conditions":[{"type":"Ready", "status":"True"}],
        "podIPs":[{"ip":"10.42.1.9"}, {"ip":"fd00::9"}],
        "containerStatuses":[{
            "name":"hub", "containerID":"containerd://selected", "image":"fixture", "imageID":"fixture", "ready":true,"restartCount":0,"state":{"running":{}}
        }]
    })).unwrap());
    pod
}

#[derive(Clone, Copy)]
enum Fault {
    None,
    Foreign,
    Race,
}

struct Observed {
    workload: Value,
    pod: Value,
    reads: Vec<String>,
    patches: Vec<Value>,
}

fn client(deployment: &Deployment, fault: Fault) -> (KubernetesClient, Arc<Mutex<Observed>>) {
    let mut workload = workload(deployment);
    if matches!(fault, Fault::Foreign) {
        workload.metadata.annotations = None;
    }
    let state = Arc::new(Mutex::new(Observed {
        pod: serde_json::to_value(hub_pod(deployment, &workload)).unwrap(),
        workload: serde_json::to_value(workload).unwrap(),
        reads: vec![],
        patches: vec![],
    }));
    let observed = state.clone();
    let namespaces = [
        deployment.system_namespace.clone(),
        deployment.workload_namespace.clone(),
        deployment.network_engine.namespace.clone(),
    ];
    let path = format!(
        "/apis/apps/v1/namespaces/{}/statefulsets/hub",
        deployment.system_namespace.name.as_str()
    );
    let pod_path = format!(
        "/api/v1/namespaces/{}/pods/hub-0",
        deployment.system_namespace.name.as_str()
    );
    let service = tower::service_fn(move |request: http::Request<Body>| {
        let state = observed.clone();
        let namespaces = namespaces.clone();
        let path = path.clone();
        let pod_path = pod_path.clone();
        async move {
            let (parts, body) = request.into_parts();
            let bytes = body.collect_bytes().await.unwrap();
            let mut state = state.lock().unwrap();
            if parts.method == http::Method::GET {
                state.reads.push(parts.uri.path().into());
            }
            let mut code = 200;
            let value = if let Some(namespace) = namespaces.iter().find(|namespace| {
                parts.uri.path() == format!("/api/v1/namespaces/{}", namespace.name.as_str())
            }) {
                assert_eq!(parts.method, http::Method::GET);
                json!({"apiVersion":"v1", "kind":"Namespace", "metadata":{"name":namespace.name, "uid":namespace.uid}})
            } else if parts.uri.path() == pod_path {
                assert_eq!(parts.method, http::Method::GET);
                if state.pod.is_null() {
                    code = 404;
                    json!({"apiVersion":"v1", "kind":"Status", "status":"Failure", "reason":"NotFound", "code":404})
                } else {
                    state.pod.clone()
                }
            } else {
                // The Controller, Services and claims must never be touched.
                assert_eq!(parts.uri.path(), path);
                if parts.method == http::Method::GET {
                    state.workload.clone()
                } else {
                    assert_eq!(parts.method, http::Method::PATCH);
                    let mut desired: Value = serde_json::from_slice(&bytes).unwrap();
                    assert_eq!(desired["metadata"]["uid"], WORKLOAD_UID);
                    assert_eq!(
                        desired["metadata"]["resourceVersion"],
                        state.workload["metadata"]["resourceVersion"]
                    );
                    assert_eq!(
                        desired["spec"]["template"],
                        state.workload["spec"]["template"]
                    );
                    assert_eq!(
                        desired["spec"]["volumeClaimTemplates"],
                        state.workload["spec"]["volumeClaimTemplates"]
                    );
                    state.patches.push(desired.clone());
                    if matches!(fault, Fault::Race) {
                        code = 409;
                        json!({"apiVersion":"v1", "kind":"Status", "code":409, "status":"Failure", "reason":"Conflict"})
                    } else {
                        desired["metadata"]["resourceVersion"] =
                            (state.patches.len() + 7).to_string().into();
                        state.workload = desired.clone();
                        desired
                    }
                }
            };
            Ok::<_, Infallible>(
                http::Response::builder()
                    .status(code)
                    .body(Body::from(serde_json::to_vec(&value).unwrap()))
                    .unwrap(),
            )
        }
    });
    let _entered = executor().unwrap().enter();
    (
        KubernetesClient::with_test_api(
            deployment.runtime_id.clone(),
            Client::new(service, "unused"),
        ),
        state,
    )
}

#[test]
fn hub_stop_start_preserves_its_store_and_does_not_touch_the_controller() {
    // TC-ACC-BACKEND-KUBERNETES-002 K03: physical effect beneath shared setup.
    let deployment = deployment();
    let (client, state) = client(&deployment, Fault::None);
    for running in [true, false, false, true] {
        client.set_hub_running(&deployment, running).unwrap();
        assert_eq!(
            state.lock().unwrap().workload["spec"]["replicas"],
            i32::from(running)
        );
    }
    let state = state.lock().unwrap();
    assert_eq!(state.patches.len(), 2);
    assert_eq!(state.workload["metadata"]["uid"], WORKLOAD_UID);
}

#[test]
fn hub_status_distinguishes_termination_from_confirmed_stop_without_controller_reads() {
    let deployment = deployment();
    let (client, state) = client(&deployment, Fault::None);
    assert_eq!(
        client.hub_status(&deployment).unwrap(),
        RuntimeServiceStatus::Healthy
    );
    state.lock().unwrap().workload["spec"]["replicas"] = json!(0);
    assert_eq!(
        client.hub_status(&deployment).unwrap(),
        RuntimeServiceStatus::Stopping
    );
    state.lock().unwrap().pod = Value::Null;
    assert_eq!(
        client.hub_status(&deployment).unwrap(),
        RuntimeServiceStatus::Stopped
    );
    state.lock().unwrap().workload["spec"]["replicas"] = json!(1);
    assert_eq!(
        client.hub_status(&deployment).unwrap(),
        RuntimeServiceStatus::Starting
    );
    let state = state.lock().unwrap();
    assert!(state.patches.is_empty());
    assert!(state.reads.iter().all(|path| !path.contains("controller")));
}

#[test]
fn unprovisioned_foreign_or_racing_hub_cannot_be_recreated_or_replaced() {
    let mut deployment = deployment();
    for (fault, writes) in [(Fault::Foreign, 0), (Fault::Race, 1)] {
        let (client, state) = client(&deployment, fault);
        let error = client.set_hub_running(&deployment, false).unwrap_err();
        assert_eq!(error.reason, KubernetesReason::ResourceConflict);
        assert!(!error.may_have_mutated);
        assert_eq!(state.lock().unwrap().patches.len(), writes);
    }
    let (client, state) = client(&deployment, Fault::None);
    deployment.radio_enabled = false;
    deployment.images.hub = None;
    deployment.resources.hub = None;
    deployment.storage.hub_gib = None;
    deployment.control_tls = None;
    assert_eq!(
        client
            .set_hub_running(&deployment, true)
            .unwrap_err()
            .reason,
        KubernetesReason::UnsupportedCapability
    );
    assert!(state.lock().unwrap().patches.is_empty());
}

#[test]
fn private_admin_binds_the_owned_workload_pod_and_pinned_image() {
    // K02/K14: a copied component label cannot receive private stdin.
    let deployment = deployment();
    let workload = workload(&deployment);
    let pod = hub_pod(&deployment, &workload);
    let selected = selected_pod(&deployment, HUB, &workload, pod.clone()).unwrap();
    assert_eq!(selected.uid.as_str(), POD_UID);
    for fault in 0..3 {
        let mut changed = pod.clone();
        match fault {
            0 => changed.metadata.owner_references.as_mut().unwrap()[0].uid = POD_UID.into(),
            1 => changed.spec.as_mut().unwrap().containers[0].image = Some("foreign-image".into()),
            _ => changed.metadata.annotations = None,
        }
        assert!(selected_pod(&deployment, HUB, &workload, changed).is_err());
    }
}

#[test]
fn hub_ingress_reads_only_its_named_objects_and_binds_the_current_pod() {
    // TC-SEC-BACKEND-KUBERNETES-001 K14: exact API-observed source identity.
    let deployment = deployment();
    let (client, state) = client(&deployment, Fault::None);
    let no_radio = serde_json::from_value(crate::test_support::deployment()).unwrap();
    assert!(client.hub_ingress(&no_radio).is_err());
    assert!(state.lock().unwrap().reads.is_empty());
    let routes = client.hub_ingress(&deployment).unwrap();
    assert_eq!(routes.len(), 2);
    assert_eq!(
        routes[0].source_address,
        IpAddress::parse("ipv4", "10.42.1.9").unwrap()
    );
    assert_eq!(
        routes[1].source_address,
        IpAddress::parse("ipv6", "fd00::9").unwrap()
    );
    for route in &routes {
        route
            .validate_against(&PrivateControlIngress::radio_hub_ssh().unwrap())
            .unwrap();
        assert_eq!(route.provider_handle.as_str(), POD_UID);
    }
    let observed = state.lock().unwrap();
    assert!(observed.patches.is_empty());
    assert!(observed.reads.contains(&format!(
        "/api/v1/namespaces/{}/pods/hub-0",
        deployment.system_namespace.name.as_str()
    )));
    assert!(observed.reads.contains(&format!(
        "/apis/apps/v1/namespaces/{}/statefulsets/hub",
        deployment.system_namespace.name.as_str()
    )));
    drop(observed);
    let replacement = "00000000-0000-0000-0000-000000000082";
    state.lock().unwrap().pod["metadata"]["uid"] = replacement.into();
    let current = client.hub_ingress(&deployment).unwrap();
    assert!(
        current
            .iter()
            .all(|route| route.provider_handle.as_str() == replacement)
    );
}

#[test]
fn hub_ingress_rejects_stopped_unready_foreign_or_missing_address_bindings() {
    let deployment = deployment();
    let workload = workload(&deployment);
    let pod = serde_json::to_value(hub_pod(&deployment, &workload)).unwrap();
    for (path, value) in [
        ("/status/conditions/0/status", json!("False")),
        ("/status/containerStatuses/0/ready", json!(false)),
        ("/metadata/ownerReferences/0/uid", json!(POD_UID)),
        ("/status/podIPs", json!([])),
        ("/status/podIPs/0/ip", json!("127.0.0.1")),
    ] {
        let mut changed = pod.clone();
        *changed.pointer_mut(path).unwrap() = value;
        assert!(
            hub_ingress_binding(
                &deployment,
                &workload,
                serde_json::from_value(changed).unwrap()
            )
            .is_err(),
            "accepted {path}"
        );
    }
    let mut stopped = workload.clone();
    stopped.spec.as_mut().unwrap().replicas = Some(0);
    assert!(
        hub_ingress_binding(&deployment, &stopped, serde_json::from_value(pod).unwrap()).is_err()
    );
}
