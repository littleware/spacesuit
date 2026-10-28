use super::*;
use crate::{KubernetesClient, client::executor};
use kube::{Client, client::Body};
use serde_json::{Value, json};
use spacesuit_core::backend::DeletionOutcome;
use std::{
    convert::Infallible,
    sync::{Arc, Mutex},
};

const OBJECT_UID: &str = "00000000-0000-0000-0000-000000000080";
const FOREIGN_UID: &str = "00000000-0000-0000-0000-000000000081";

#[derive(Clone, Copy)]
enum Fault {
    None,
    Absent,
    Foreign,
    WrongOwner,
    ReadDenied,
    NamespaceReplaced,
    DeleteRace,
    DeleteAbsentRace(u16),
    DeleteForeignRace,
    DeleteOwnerRace,
    DeleteReadDenied,
    DeleteNamespaceRace,
    LostDeleteReply,
    ScaleRace,
    ScaleStatusRace,
    ScaleStatusBusy,
    ScaleChange(&'static str),
    ScaleNamespaceRace,
    ScaleRejected(u16),
    LostScaleReply,
    Pending,
}

struct Observed {
    object: Option<Value>,
    reads: usize,
    deletes: Vec<Value>,
    patches: Vec<Value>,
}

fn fixture(
    fault: Fault,
) -> (
    KubernetesClient,
    Deployment,
    ResourceHandle,
    Arc<Mutex<Observed>>,
) {
    fixture_kind(fault, ResourceKind::Pod)
}

fn fixture_kind(
    fault: Fault,
    kind: ResourceKind,
) -> (
    KubernetesClient,
    Deployment,
    ResourceHandle,
    Arc<Mutex<Observed>>,
) {
    let deployment: Deployment = serde_json::from_value(crate::test_support::deployment()).unwrap();
    let owner = ResourceOwner {
        project_id: Id::new("project:1").unwrap(),
        environment_id: Id::new("environment_1").unwrap(),
        generation: None,
        creation_idempotency_key: Some(Id::new("creation-1").unwrap()),
    };
    let handle = ResourceHandle {
        runtime_id: deployment.runtime_id.clone(),
        namespace_uid: deployment.workload_namespace.uid.clone(),
        api_group: kind.api_group(),
        kind,
        name: resource_name(&deployment.runtime_id, &owner, ResourceScope::Compute),
        uid: ObjectUid::new(OBJECT_UID).unwrap(),
        resource_version: "7".into(),
        scope: ResourceScope::Compute,
        intent_digest: Digest::of_text("test object intent"),
        owner,
    };
    let mut annotations: std::collections::BTreeMap<String, String> =
        std::collections::BTreeMap::from([
            (RUNTIME_ANNOTATION.into(), deployment.runtime_id.to_string()),
            (
                NAMESPACE_ANNOTATION.into(),
                deployment.workload_namespace.uid.as_str().into(),
            ),
            (
                OWNER_ANNOTATION.into(),
                serde_json::to_string(&handle.owner).unwrap(),
            ),
            (SCOPE_ANNOTATION.into(), "compute".into()),
            (INTENT_ANNOTATION.into(), handle.intent_digest.to_string()),
        ]);
    if matches!(fault, Fault::WrongOwner) {
        let mut owner = handle.owner.clone();
        owner.project_id = Id::new("another-project").unwrap();
        annotations.insert(
            OWNER_ANNOTATION.into(),
            serde_json::to_string(&owner).unwrap(),
        );
    }
    let mut object = json!({"apiVersion":"v1", "kind":"Pod", "metadata": {
        "name":handle.name, "namespace":deployment.workload_namespace.name,
        "uid":if matches!(fault, Fault::Foreign) { FOREIGN_UID } else { OBJECT_UID },
        "resourceVersion":"8", "annotations":annotations
    }});
    if kind == ResourceKind::StatefulSet {
        object["apiVersion"] = "apps/v1".into();
        object["kind"] = "StatefulSet".into();
        object["spec"] = json!({
            "replicas":1, "selector":{"matchLabels":{"fixture":"compute"}},
            "serviceName":"retained-session", "template":{"metadata":{"labels":{"fixture":"compute"}}},
            "updateStrategy":{"type":"OnDelete"},
            "persistentVolumeClaimRetentionPolicy":{"whenDeleted":"Delete", "whenScaled":"Retain"},
            "volumeClaimTemplates":[{"metadata":{"name":"environment"}, "spec":{"accessModes":["ReadWriteOnce"], "resources":{"requests":{"storage":"1Gi"}}}}]
        });
    }
    let observed = Arc::new(Mutex::new(Observed {
        object: (!matches!(fault, Fault::Absent)).then_some(object),
        reads: 0,
        deletes: vec![],
        patches: vec![],
    }));
    let state = observed.clone();
    let namespaces = [
        deployment.system_namespace.clone(),
        deployment.workload_namespace.clone(),
        deployment.network_engine.namespace.clone(),
    ];
    let (prefix, collection) = if kind == ResourceKind::StatefulSet {
        ("/apis/apps/v1", "statefulsets")
    } else {
        ("/api/v1", "pods")
    };
    let path = format!(
        "{prefix}/namespaces/{}/{collection}/{}",
        deployment.workload_namespace.name.as_str(),
        handle.name.as_str()
    );
    let service = tower::service_fn(move |request: http::Request<Body>| {
        let state = state.clone();
        let namespaces = namespaces.clone();
        let path = path.clone();
        async move {
            let (parts, body) = request.into_parts();
            let bytes = body.collect_bytes().await.unwrap();
            let mut state = state.lock().unwrap();
            let mut code = 200;
            let response = if let Some(namespace) = namespaces.iter().find(|namespace| {
                parts.uri.path() == format!("/api/v1/namespaces/{}", namespace.name.as_str())
            }) {
                assert_eq!(parts.method, http::Method::GET);
                let replaced = matches!(fault, Fault::NamespaceReplaced) && state.reads > 0
                    || matches!(fault, Fault::ScaleNamespaceRace) && !state.patches.is_empty()
                    || matches!(fault, Fault::DeleteNamespaceRace) && !state.deletes.is_empty();
                json!({"apiVersion":"v1", "kind":"Namespace", "metadata":{"name":namespace.name, "uid":if replaced { FOREIGN_UID } else { namespace.uid.as_str() }}})
            } else {
                assert_eq!(parts.uri.path(), path);
                if parts.method == http::Method::GET {
                    state.reads += 1;
                    if matches!(fault, Fault::ReadDenied)
                        || matches!(fault, Fault::DeleteReadDenied) && !state.deletes.is_empty()
                    {
                        code = 403;
                        status(code)
                    } else {
                        state.object.clone().unwrap_or_else(|| {
                            code = 404;
                            status(code)
                        })
                    }
                } else if parts.method == http::Method::PATCH {
                    let patch: Value = serde_json::from_slice(&bytes).unwrap();
                    // The API must receive only replicas and fresh identity
                    // preconditions, so the template and claims cannot change.
                    let status_race = matches!(fault, Fault::ScaleStatusBusy)
                        || state.patches.is_empty()
                            && matches!(
                                fault,
                                Fault::ScaleStatusRace
                                    | Fault::ScaleChange(_)
                                    | Fault::ScaleNamespaceRace
                            );
                    let current = state.object.as_mut().unwrap();
                    assert_eq!(
                        patch,
                        json!({
                            "metadata":{"uid":OBJECT_UID, "resourceVersion":current["metadata"]["resourceVersion"]},
                            "spec":{"replicas":patch["spec"]["replicas"]}
                        })
                    );
                    if !matches!(fault, Fault::ScaleRace | Fault::ScaleRejected(_)) {
                        if status_race {
                            current["status"] = json!({"replicas":1, "readyReplicas":0});
                            current["metadata"]["managedFields"] = json!([]);
                            if let Fault::ScaleChange(field) = fault {
                                match field {
                                    "uid" => current["metadata"]["uid"] = FOREIGN_UID.into(),
                                    "owner" => {
                                        current["metadata"]["annotations"][RUNTIME_ANNOTATION] =
                                            "foreign-runtime".into()
                                    }
                                    "spec" => current["spec"]["replicas"] = 2.into(),
                                    "deletion" => {
                                        current["metadata"]["deletionTimestamp"] =
                                            "2026-10-26T00:00:00Z".into()
                                    }
                                    _ => unreachable!(),
                                }
                            }
                        } else {
                            current["spec"]["replicas"] = patch["spec"]["replicas"].clone();
                        }
                        let version: u64 = current["metadata"]["resourceVersion"]
                            .as_str()
                            .unwrap()
                            .parse()
                            .unwrap();
                        current["metadata"]["resourceVersion"] = (version + 1).to_string().into();
                    }
                    let updated = current.clone();
                    state.patches.push(patch);
                    match fault {
                        _ if status_race => {
                            code = 409;
                            status(code)
                        }
                        Fault::ScaleRejected(rejection) => {
                            code = rejection;
                            status(code)
                        }
                        Fault::ScaleRace => {
                            code = 409;
                            status(code)
                        }
                        Fault::LostScaleReply => {
                            code = 503;
                            status(code)
                        }
                        _ => updated,
                    }
                } else {
                    assert_eq!(parts.method, http::Method::DELETE);
                    let params: Value = serde_json::from_slice(&bytes).unwrap();
                    // The fresh observed version, not the stale saved version.
                    assert_eq!(
                        params["preconditions"],
                        json!({"uid":OBJECT_UID, "resourceVersion":"8"})
                    );
                    assert!(params.get("gracePeriodSeconds").is_none());
                    state.deletes.push(params);
                    match fault {
                        Fault::DeleteAbsentRace(rejection) => {
                            state.object = None;
                            code = rejection;
                            status(code)
                        }
                        Fault::DeleteForeignRace
                        | Fault::DeleteOwnerRace
                        | Fault::DeleteReadDenied
                        | Fault::DeleteNamespaceRace => {
                            let metadata = &mut state.object.as_mut().unwrap()["metadata"];
                            if matches!(fault, Fault::DeleteForeignRace) {
                                metadata["uid"] = FOREIGN_UID.into();
                            } else if matches!(fault, Fault::DeleteOwnerRace) {
                                metadata["annotations"][RUNTIME_ANNOTATION] =
                                    "foreign-runtime".into();
                            }
                            code = 409;
                            status(code)
                        }
                        Fault::DeleteRace => {
                            code = 409;
                            status(code)
                        }
                        Fault::LostDeleteReply => {
                            state.object = None;
                            code = 503;
                            status(code)
                        }
                        Fault::Pending => {
                            state.object.as_mut().unwrap()["metadata"]["deletionTimestamp"] =
                                json!("2026-10-10T00:00:00Z");
                            state.object.clone().unwrap()
                        }
                        _ => {
                            state.object = None;
                            json!({"apiVersion":"v1", "kind":"Status", "status":"Success", "code":200})
                        }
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
    let client = KubernetesClient::with_test_api(
        deployment.runtime_id.clone(),
        Client::new(service, "unused"),
    );
    (client, deployment, handle, observed)
}

fn status(code: u16) -> Value {
    let reason = match code {
        403 => "Forbidden",
        404 => "NotFound",
        409 => "Conflict",
        _ => "ServiceUnavailable",
    };
    json!({"apiVersion":"v1", "kind":"Status", "status":"Failure", "code":code, "reason":reason, "message":"private API content"})
}

#[test]
fn deletion_requires_current_exact_ownership_and_positive_absence() {
    // TC-CON-BACKEND-KUBERNETES-001 / TC-SEC-BACKEND-KUBERNETES-001: K18/K20/K31 fencing.
    for (fault, expected) in [
        (Fault::None, DeletionOutcome::Deleted),
        (Fault::Absent, DeletionOutcome::Absent),
        (Fault::Pending, DeletionOutcome::Pending),
    ] {
        let (client, deployment, handle, state) = fixture(fault);
        assert_eq!(
            client.delete_resource(&deployment, &handle).unwrap(),
            expected
        );
        assert_eq!(
            state.lock().unwrap().deletes.len(),
            usize::from(!matches!(fault, Fault::Absent))
        );
        if matches!(fault, Fault::Pending) {
            assert_eq!(
                client.delete_resource(&deployment, &handle).unwrap(),
                DeletionOutcome::Pending
            );
            assert_eq!(state.lock().unwrap().deletes.len(), 1);
        }
    }
}

#[test]
fn rejected_deletion_accepts_only_fresh_exact_absence_without_replaying() {
    // TC-CON-BACKEND-KUBERNETES-001: garbage collection may win the read/delete race.
    for rejection in [404, 409] {
        let (client, deployment, handle, state) = fixture(Fault::DeleteAbsentRace(rejection));
        assert_eq!(
            client.delete_resource(&deployment, &handle).unwrap(),
            DeletionOutcome::Absent
        );
        let state = state.lock().unwrap();
        assert_eq!(state.deletes.len(), 1);
        assert_eq!(state.reads, 2);
    }
    for (fault, reason) in [
        (Fault::DeleteRace, KubernetesReason::ResourceConflict),
        (Fault::DeleteForeignRace, KubernetesReason::ResourceConflict),
        (Fault::DeleteOwnerRace, KubernetesReason::ResourceConflict),
        (Fault::DeleteReadDenied, KubernetesReason::PermissionDenied),
        (Fault::DeleteNamespaceRace, KubernetesReason::TargetMismatch),
    ] {
        let (client, deployment, handle, state) = fixture(fault);
        let error = client.delete_resource(&deployment, &handle).unwrap_err();
        assert_eq!(error.reason, reason);
        assert!(!error.may_have_mutated);
        assert!(!error.to_string().contains("private API content"));
        assert_eq!(state.lock().unwrap().deletes.len(), 1);
    }
}

#[test]
fn foreign_or_unverifiable_objects_cannot_be_deleted() {
    for (fault, reason) in [
        (Fault::Foreign, KubernetesReason::ResourceConflict),
        (Fault::WrongOwner, KubernetesReason::ResourceConflict),
        (Fault::ReadDenied, KubernetesReason::PermissionDenied),
        (Fault::NamespaceReplaced, KubernetesReason::TargetMismatch),
    ] {
        let (client, deployment, handle, state) = fixture(fault);
        let error = client.delete_resource(&deployment, &handle).unwrap_err();
        assert_eq!(error.reason, reason);
        assert!(!error.may_have_mutated);
        assert!(!error.to_string().contains("private API content"));
        assert!(state.lock().unwrap().deletes.is_empty());
    }
}

#[test]
fn mutation_races_and_reply_loss_are_never_retried_by_the_adapter() {
    for (fault, reason, uncertain) in [
        (Fault::DeleteRace, KubernetesReason::ResourceConflict, false),
        (
            Fault::LostDeleteReply,
            KubernetesReason::ApiUnavailable,
            true,
        ),
    ] {
        let (client, deployment, handle, state) = fixture(fault);
        let error = client.delete_resource(&deployment, &handle).unwrap_err();
        assert_eq!(error.reason, reason);
        assert_eq!(error.may_have_mutated, uncertain);
        assert_eq!(state.lock().unwrap().deletes.len(), 1);
        if uncertain {
            assert_eq!(
                client.delete_resource(&deployment, &handle).unwrap(),
                DeletionOutcome::Absent
            );
            assert_eq!(state.lock().unwrap().deletes.len(), 1);
        }
    }
}

#[test]
fn scope_or_runtime_crossing_fails_before_any_resource_read() {
    let (client, deployment, mut handle, state) = fixture(Fault::None);
    handle.scope = ResourceScope::Environment;
    assert!(client.inspect_resource(&deployment, &handle).is_err());
    handle.scope = ResourceScope::Compute;
    handle.runtime_id = Id::new("foreign-runtime").unwrap();
    assert_eq!(
        client
            .inspect_resource(&deployment, &handle)
            .unwrap_err()
            .reason,
        KubernetesReason::TargetMismatch
    );
    assert_eq!(state.lock().unwrap().reads, 0);
}

#[test]
fn labels_preserve_compatible_ids_and_names_keep_distinct_full_owners() {
    let (_, deployment, handle, _) = fixture(Fault::None);
    let id = Id::new("Project_1.thing").unwrap();
    assert_eq!(resource_label(&id), id.as_str());
    for value in [
        "project:1".to_owned(),
        "project-".to_owned(),
        "p".repeat(128),
    ] {
        let label = resource_label(&Id::new(value).unwrap());
        assert!(label.starts_with("h-"));
        assert_eq!(label.len(), 34);
    }
    let mut owner = handle.owner.clone();
    owner.project_id = Id::new("project_1").unwrap();
    assert_ne!(
        resource_name(&deployment.runtime_id, &owner, ResourceScope::Compute),
        handle.name
    );
    owner = handle.owner.clone();
    owner.generation = Some(1);
    owner.creation_idempotency_key = None;
    assert_eq!(
        resource_name(&deployment.runtime_id, &owner, ResourceScope::Compute),
        handle.name
    );
    assert_ne!(
        resource_name(&deployment.runtime_id, &owner, ResourceScope::Environment),
        handle.name
    );
}

#[test]
fn retained_start_stop_changes_only_replicas_and_preserves_all_storage_intent() {
    // TC-CON-BACKEND-KUBERNETES-001: current start/stop effect, no deletion or readiness claim.
    let (client, deployment, handle, state) = fixture_kind(Fault::None, ResourceKind::StatefulSet);
    let original = state.lock().unwrap().object.clone().unwrap();
    for (running, version) in [(true, "8"), (false, "9"), (false, "9"), (true, "10")] {
        let receipt = client
            .set_compute_running(&deployment, &handle, running)
            .unwrap();
        assert_eq!(receipt.uid, handle.uid);
        assert_eq!(receipt.resource_version, version);
        let current = state.lock().unwrap().object.clone().unwrap();
        let mut expected = original.clone();
        expected["metadata"]["resourceVersion"] = version.into();
        expected["spec"]["replicas"] = i32::from(running).into();
        assert_eq!(current, expected);
    }
    let state = state.lock().unwrap();
    assert_eq!(state.patches.len(), 2);
    assert!(state.deletes.is_empty());
}

#[test]
fn retained_compute_reobserves_only_definitely_rejected_status_races() {
    // TC-CON-BACKEND-KUBERNETES-001: a controller's status update must not
    // invalidate unchanged owned compute intent or relax either precondition.
    let (client, deployment, handle, state) =
        fixture_kind(Fault::ScaleStatusRace, ResourceKind::StatefulSet);
    let original = state.lock().unwrap().object.clone().unwrap();
    let receipt = client
        .set_compute_running(&deployment, &handle, false)
        .unwrap();
    assert_eq!(receipt.uid, handle.uid);
    assert_eq!(receipt.resource_version, "10");
    let state = state.lock().unwrap();
    assert_eq!(state.patches.len(), 2);
    assert_eq!(state.patches[0]["metadata"]["resourceVersion"], "8");
    assert_eq!(state.patches[1]["metadata"]["resourceVersion"], "9");
    let mut expected_spec = original["spec"].clone();
    expected_spec["replicas"] = 0.into();
    assert_eq!(state.object.as_ref().unwrap()["spec"], expected_spec);
    assert!(state.deletes.is_empty());
}

#[test]
fn retained_compute_contention_is_bounded_and_changed_intent_is_not_replayed() {
    for (fault, writes, uncertain) in [
        (Fault::ScaleStatusBusy, 3, false),
        (Fault::ScaleChange("uid"), 1, false),
        (Fault::ScaleChange("owner"), 1, false),
        (Fault::ScaleChange("spec"), 1, false),
        (Fault::ScaleChange("deletion"), 1, false),
        (Fault::ScaleNamespaceRace, 1, false),
        (Fault::ScaleRejected(403), 1, false),
        (Fault::ScaleRejected(422), 1, false),
        (Fault::LostScaleReply, 1, true),
    ] {
        let (client, deployment, handle, state) = fixture_kind(fault, ResourceKind::StatefulSet);
        let error = client
            .set_compute_running(&deployment, &handle, false)
            .unwrap_err();
        assert_eq!(error.may_have_mutated, uncertain);
        assert_eq!(state.lock().unwrap().patches.len(), writes);
        assert!(state.lock().unwrap().deletes.is_empty());
    }
}

#[test]
fn retained_scale_fences_foreign_objects_namespace_replacement_and_uncertain_replies() {
    for (fault, writes, uncertain) in [
        (Fault::Absent, 0, false),
        (Fault::Foreign, 0, false),
        (Fault::WrongOwner, 0, false),
        (Fault::ReadDenied, 0, false),
        (Fault::NamespaceReplaced, 0, false),
        (Fault::ScaleRace, 1, false),
        (Fault::LostScaleReply, 1, true),
    ] {
        let (client, deployment, handle, state) = fixture_kind(fault, ResourceKind::StatefulSet);
        let error = client
            .set_compute_running(&deployment, &handle, false)
            .unwrap_err();
        assert_eq!(error.may_have_mutated, uncertain);
        assert_eq!(state.lock().unwrap().patches.len(), writes);
        assert!(state.lock().unwrap().deletes.is_empty());
        if uncertain {
            // A later shared reconciliation observes the original mutation;
            // it does not create another write or discard the saved ownership.
            assert_eq!(
                client
                    .set_compute_running(&deployment, &handle, false)
                    .unwrap()
                    .resource_version,
                "9"
            );
            assert_eq!(state.lock().unwrap().patches.len(), 1);
        }
    }
}

#[test]
fn unsafe_retention_or_multiple_writers_block_scaling_before_effects() {
    for (pointer, value) in [
        (
            "/spec/persistentVolumeClaimRetentionPolicy/whenScaled",
            json!("Delete"),
        ),
        (
            "/spec/persistentVolumeClaimRetentionPolicy/whenDeleted",
            json!("Retain"),
        ),
        ("/spec/updateStrategy/type", json!("RollingUpdate")),
        ("/spec/replicas", json!(2)),
    ] {
        let (client, deployment, handle, state) =
            fixture_kind(Fault::None, ResourceKind::StatefulSet);
        *state
            .lock()
            .unwrap()
            .object
            .as_mut()
            .unwrap()
            .pointer_mut(pointer)
            .unwrap() = value;
        assert!(
            client
                .set_compute_running(&deployment, &handle, false)
                .is_err()
        );
        assert!(state.lock().unwrap().patches.is_empty());
    }
    let (client, deployment, handle, state) = fixture(Fault::None);
    assert!(
        client
            .set_compute_running(&deployment, &handle, false)
            .is_err()
    );
    assert_eq!(state.lock().unwrap().reads, 0);
}
