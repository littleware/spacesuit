use super::*;
use crate::client::executor;
use k8s_openapi::ByteString;
use kube::{Client, client::Body};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    convert::Infallible,
    sync::{Arc, Mutex},
};

const OBJECT_UID: &str = "00000000-0000-0000-0000-000000000080";

#[test]
fn resource_quantities_match_kubernetes_canonical_readback() {
    let generated = crate::installation::resources(crate::Resources {
        cpu_request_milli: 999,
        cpu_limit_milli: 1000,
        memory_request_mib: 1023,
        memory_limit_mib: 1024,
        ephemeral_limit_mib: 4096,
    });
    assert_eq!(
        serde_json::to_value(generated).unwrap(),
        json!({
            "requests":{"cpu":"999m","memory":"1023Mi","ephemeral-storage":"4Gi"},
            "limits":{"cpu":"1","memory":"1Gi","ephemeral-storage":"4Gi"}
        })
    );
}

#[derive(Clone, Copy)]
enum Fault {
    None,
    Foreign,
    NamespaceBeforeCredential,
    Missing,
    ObjectBeforePatch,
}

#[derive(Default)]
struct Observed {
    object: Option<Value>,
    creates: usize,
    patches: usize,
    credential_creates: usize,
    credential_patches: usize,
    namespace_replaced: bool,
}

fn client(fault: Fault) -> (KubernetesClient, Deployment, Secret, Arc<Mutex<Observed>>) {
    let deployment: Deployment = serde_json::from_value(crate::test_support::deployment()).unwrap();
    let desired = Secret {
        metadata: crate::installation::metadata(
            &deployment,
            &deployment.system_namespace,
            "controller-tls",
            "controller",
        ),
        type_: Some("Opaque".into()),
        data: Some(BTreeMap::from([(
            "key.der".into(),
            ByteString(b"synthetic private bytes".to_vec()),
        )])),
        ..Default::default()
    };
    let observed = Arc::new(Mutex::new(Observed::default()));
    if matches!(fault, Fault::Foreign) {
        observed.lock().unwrap().object = Some(
            json!({"apiVersion":"v1", "kind":"Secret", "metadata":{"name":"controller-tls", "uid":OBJECT_UID, "resourceVersion":"7"}}),
        );
    } else if !matches!(fault, Fault::Missing) {
        let mut empty = desired.clone();
        empty.data = None;
        empty.metadata.uid = Some(OBJECT_UID.into());
        empty.metadata.resource_version = Some("7".into());
        observed.lock().unwrap().object = Some(serde_json::to_value(empty).unwrap());
    }
    let state = observed.clone();
    let namespaces = [
        deployment.system_namespace.clone(),
        deployment.workload_namespace.clone(),
        deployment.network_engine.namespace.clone(),
    ];
    let service = tower::service_fn(move |request: http::Request<Body>| {
        let state = state.clone();
        let namespaces = namespaces.clone();
        async move {
            let (parts, body) = request.into_parts();
            let bytes = body.collect_bytes().await.unwrap();
            let mut state = state.lock().unwrap();
            let mut code = 200;
            let response = if let Some(namespace) = namespaces.iter().find(|namespace| {
                parts.uri.path() == format!("/api/v1/namespaces/{}", namespace.name.as_str())
            }) {
                json!({"apiVersion":"v1", "kind":"Namespace", "metadata":{"name":namespace.name, "uid": if state.namespace_replaced { OBJECT_UID } else { namespace.uid.as_str() }}})
            } else if parts.method == http::Method::GET {
                state.namespace_replaced = matches!(fault, Fault::NamespaceBeforeCredential);
                state.object.clone().unwrap_or_else(|| { code = 404; json!({"apiVersion":"v1", "kind":"Status", "status":"Failure", "reason":"NotFound", "code":404}) })
            } else {
                let mut value: Value = serde_json::from_slice(&bytes).unwrap();
                let credentials = value
                    .get("data")
                    .is_some_and(|data| !data.as_object().unwrap().is_empty());
                if parts.method == http::Method::POST {
                    state.creates += 1;
                    state.credential_creates += usize::from(credentials);
                    assert!(value["metadata"]["uid"].is_null());
                    value["metadata"]["uid"] = json!(OBJECT_UID);
                    value["metadata"]["resourceVersion"] = json!("7");
                    state.object = Some(value.clone());
                    code = 201;
                    value
                } else {
                    assert_eq!(parts.method, http::Method::PATCH);
                    state.patches += 1;
                    state.credential_patches += usize::from(credentials);
                    assert_eq!(value["metadata"]["uid"], OBJECT_UID);
                    assert_eq!(value["metadata"]["resourceVersion"], "7");
                    if matches!(fault, Fault::ObjectBeforePatch) {
                        code = 409;
                        json!({"apiVersion":"v1", "kind":"Status", "status":"Failure", "reason":"Conflict", "code":409})
                    } else {
                        value["metadata"]["resourceVersion"] = json!("8");
                        state.object = Some(value.clone());
                        value
                    }
                }
            };
            Ok::<_, Infallible>(
                http::Response::builder()
                    .status(code)
                    .body(Body::from(serde_json::to_vec(&response).unwrap()))
                    .unwrap(),
            )
        }
    });
    let _entered = executor().unwrap().enter();
    let api = Client::new(service, "unused");
    (
        KubernetesClient::with_test_api(deployment.runtime_id.clone(), api),
        deployment,
        desired,
        observed,
    )
}

#[test]
fn credentials_are_published_only_to_a_confirmed_uid() {
    // TC-SEC-BACKEND-KUBERNETES-001: namespace/object races, K02/K14.
    let (client, deployment, desired, observed) = client(Fault::None);
    let published = publish_secret(&client, &deployment, &desired).unwrap();
    assert_eq!(published.metadata.uid.as_deref(), Some(OBJECT_UID));
    assert_eq!(published.data, desired.data);
    let state = observed.lock().unwrap();
    assert_eq!((state.creates, state.patches), (0, 1));
    assert_eq!((state.credential_creates, state.credential_patches), (0, 1));
}

#[test]
fn foreign_objects_and_namespace_replacement_never_receive_credentials() {
    for fault in [
        Fault::Foreign,
        Fault::NamespaceBeforeCredential,
        Fault::Missing,
    ] {
        let (client, deployment, desired, observed) = client(fault);
        let error = publish_secret(&client, &deployment, &desired).unwrap_err();
        let state = observed.lock().unwrap();
        assert_eq!((state.credential_creates, state.credential_patches), (0, 0));
        assert_eq!(state.patches, 0);
        assert!(!error.to_string().contains("synthetic"));
        if matches!(fault, Fault::Foreign | Fault::Missing) {
            assert_eq!(state.creates, 0);
            assert_eq!(error.reason, KubernetesReason::ResourceConflict);
            assert!(!error.may_have_mutated);
        } else {
            assert_eq!(state.creates, 0);
            assert_eq!(error.reason, KubernetesReason::TargetMismatch);
            assert!(!error.may_have_mutated);
        }
    }
}

#[test]
fn uid_conflict_is_visible_without_retry_or_recreation() {
    let (client, deployment, desired, observed) = client(Fault::ObjectBeforePatch);
    let error = publish_secret(&client, &deployment, &desired).unwrap_err();
    assert_eq!(error.reason, KubernetesReason::ResourceConflict);
    assert!(!error.may_have_mutated);
    let state = observed.lock().unwrap();
    assert_eq!((state.creates, state.patches), (0, 1));
    assert!(state.object.as_ref().unwrap().get("data").is_none());
}
