//! TC-CON-BACKEND-KUBERNETES-001: exact ownership and retained scope semantics.
use super::{deployment, observations};
use serde_json::{Value, json};
use spacesuit_core::{
    backend::{ContainerImage, RuntimeResources, RuntimeSshEndpoint},
    configuration::Digest,
    environment::{EnvironmentInstanceId, derive_environment_id},
    host_control::Id,
    operations::{
        DestructiveOperation, DestructivePreview, DurabilityScope, OperationScope, ResourceActivity,
    },
};
use spacesuit_provider_kubernetes::{
    Deployment, KubernetesProviderResponseExtension, KubernetesResourceSet, KubernetesTarget,
};

fn response(separate_volumes: bool) -> Value {
    let mut response = observations::fixture();
    let environment =
        derive_environment_id("project", &EnvironmentInstanceId::new("session-1").unwrap())
            .unwrap();
    response["physical"]["network"]["binding"]["target"]["environmentId"] = json!(environment);
    response["resources"][0]["owner"]["environmentId"] = json!(environment);
    let mut resources = vec![response["resources"][0].clone()];
    for (kind, scope, name, uid) in [
        ("Pod", "compute", "environment-0", 5),
        ("StatefulSet", "compute", "environment", 20),
        ("Service", "session-service", "environment-ssh", 21),
    ]
    .into_iter()
    .chain(
        separate_volumes
            .then_some([
                ("PersistentVolumeClaim", "workspace", "workspace", 10),
                ("PersistentVolumeClaim", "codex-home", "codex-home", 11),
            ])
            .into_iter()
            .flatten(),
    ) {
        let mut handle = resources[0].clone();
        handle["kind"] = json!(kind);
        handle["apiGroup"] = json!(if kind == "StatefulSet" { "apps" } else { "" });
        handle["scope"] = json!(scope);
        handle["name"] = json!(name);
        handle["uid"] = json!(format!("00000000-0000-0000-0000-{uid:012}"));
        resources.push(handle);
    }
    if separate_volumes {
        for (scope, uid) in [("workspace", 10), ("codex-home", 11)] {
            let mut storage = response["physical"]["storage"][0].clone();
            storage["scope"] = json!(scope);
            storage["claimUid"] = json!(format!("00000000-0000-0000-0000-{uid:012}"));
            storage["volumeName"] = json!(format!("pvc-00000000-0000-0000-0000-{:012}", uid + 100));
            response["physical"]["storage"]
                .as_array_mut()
                .unwrap()
                .push(storage);
        }
    }
    response["resources"] = json!(resources);
    response
}

fn resources(response: Value) -> KubernetesResourceSet {
    let deployment: Deployment = serde_json::from_value(deployment()).unwrap();
    KubernetesResourceSet::from_observation(
        KubernetesTarget::new(&deployment, None).unwrap(),
        EnvironmentInstanceId::new("session-1").unwrap(),
        Id::new("workspace-1").unwrap(),
        Id::new("creation").unwrap(),
        ContainerImage::new(response["physical"]["imageDigest"].as_str().unwrap()).unwrap(),
        Id::new("developer").unwrap(),
        serde_json::from_value(response["physical"]["security"]["mode"].clone()).unwrap(),
        serde_json::from_value::<KubernetesProviderResponseExtension>(response).unwrap(),
        None,
    )
    .unwrap()
}

#[test]
fn physical_drift_requires_stop_without_manufactured_admission_history() {
    let retained = resources(response(false));
    assert!(retained.admission_snapshot().is_none());
    assert!(!retained.protection_requires_stop());
    let mut observed = serde_json::to_value(retained).unwrap();
    observed["applicationReady"] = json!(false);
    observed["physical"]["network"]["programState"] = json!("mismatched");
    observed["physical"]["network"]["programDisposition"] = json!("drop-all");
    let drifted: KubernetesResourceSet = serde_json::from_value(observed).unwrap();
    assert!(drifted.admission_snapshot().is_none());
    assert!(drifted.protection_requires_stop());
}

fn preview(resources: &KubernetesResourceSet, scopes: Vec<DurabilityScope>) -> DestructivePreview {
    DestructivePreview::new(
        DestructiveOperation::Remove,
        OperationScope::Environment {
            project_id: resources.project_id().clone(),
            environment_id: resources.environment_id().clone(),
        },
        Some(Digest::of_text("plan")),
        scopes,
        &resources.resource_observations().unwrap(),
    )
    .unwrap()
}

#[test]
fn retained_apply_target_is_exact_and_survives_until_confirmed_stop() {
    let original = resources(response(false));
    let mut record = serde_json::to_value(&original).unwrap();
    let target = record["physical"]["network"]["binding"]["target"].clone();
    let retained = json!({
        "target": target,
        "enginePod": "spacesuit-engine-test",
        "engineUid": "00000000-0000-0000-0000-000000000004"
    });
    record["networkTargets"] = json!([retained]);
    // The apply reply was lost, so this is an exact target, not proof of rules.
    record["termination"] = json!("unknown");
    record["applicationReady"] = json!(false);
    record.as_object_mut().unwrap().remove("physical");
    let mut restored: KubernetesResourceSet = serde_json::from_value(record.clone()).unwrap();
    assert!(!restored.running());
    assert!(!restored.compute_stopped());
    assert_eq!(
        serde_json::to_value(&restored).unwrap()["networkTargets"],
        record["networkTargets"]
    );

    let mut crossed = record.clone();
    crossed["networkTargets"][0]["target"]["podUid"] =
        json!("00000000-0000-0000-0000-000000000099");
    assert!(serde_json::from_value::<KubernetesResourceSet>(crossed).is_err());
    record["networkTargets"]
        .as_array_mut()
        .unwrap()
        .push(retained);
    assert!(serde_json::from_value::<KubernetesResourceSet>(record).is_err());

    restored.record_stopped();
    assert!(restored.compute_stopped());
    assert!(
        serde_json::to_value(restored)
            .unwrap()
            .get("networkTargets")
            .is_none()
    );
}

#[test]
fn retained_identity_ignores_observation_churn_but_binds_the_exact_objects() {
    let original = resources(response(false));
    let original_fingerprint = original.identity_fingerprint().unwrap();
    assert_eq!(
        original.primary_ownership().resource_id.as_str(),
        "00000000-0000-0000-0000-000000000020"
    );
    let mut refreshed = serde_json::to_value(&original).unwrap();
    for handle in refreshed["resources"].as_array_mut().unwrap() {
        handle["resourceVersion"] = json!("new-api-version");
    }
    refreshed["physical"]["observedAt"] = json!("2026-10-10T13:00:00Z");
    refreshed["resources"].as_array_mut().unwrap().reverse();
    let refreshed: KubernetesResourceSet = serde_json::from_value(refreshed).unwrap();
    assert_eq!(original.primary_ownership(), refreshed.primary_ownership());
    assert_eq!(
        original_fingerprint,
        refreshed.identity_fingerprint().unwrap()
    );
    assert!(original.lineage_matches(&refreshed, None));
    assert_eq!(
        original,
        serde_json::from_value(serde_json::to_value(&original).unwrap()).unwrap()
    );

    let mut moved = serde_json::to_value(&original).unwrap();
    moved["workspaceId"] = json!("another-workspace");
    let moved: KubernetesResourceSet = serde_json::from_value(moved).unwrap();
    assert!(!original.lineage_matches(&moved, None));
    assert_ne!(original_fingerprint, moved.identity_fingerprint().unwrap());

    for (pointer, changed) in [
        ("/workspaceId", json!("invalid workspace")),
        (
            "/resources/0/namespaceUid",
            json!("00000000-0000-0000-0000-000000000099"),
        ),
        ("/resources/0/owner/projectId", json!("foreign-project")),
        (
            "/physical/storage/0/claimUid",
            json!("00000000-0000-0000-0000-000000000099"),
        ),
        (
            "/physical/podUid",
            json!("00000000-0000-0000-0000-000000000099"),
        ),
        ("/physical/session", json!("another-session")),
    ] {
        let mut invalid = serde_json::to_value(&original).unwrap();
        *invalid.pointer_mut(pointer).unwrap() = changed;
        assert!(
            serde_json::from_value::<KubernetesResourceSet>(invalid).is_err(),
            "{pointer}"
        );
    }
    let mut invalid = serde_json::to_value(&original).unwrap();
    invalid["extra"] = json!(true);
    assert!(serde_json::from_value::<KubernetesResourceSet>(invalid).is_err());
    let mut invalid = serde_json::to_value(&original).unwrap();
    let duplicate = invalid["resources"][0].clone();
    invalid["resources"].as_array_mut().unwrap().push(duplicate);
    assert!(serde_json::from_value::<KubernetesResourceSet>(invalid).is_err());
}

#[test]
fn pod_replacement_preserves_lineage_only_with_the_retained_statefulset_and_claims() {
    let original = resources(response(false));
    let mut replacement = response(false);
    let uid = json!("00000000-0000-0000-0000-000000000099");
    replacement["resources"][1]["uid"] = uid.clone();
    for pointer in [
        "/physical/podUid",
        "/physical/primary/podUid",
        "/physical/network/binding/target/podUid",
    ] {
        *replacement.pointer_mut(pointer).unwrap() = uid.clone();
    }
    let next = resources(replacement);
    assert!(original.lineage_matches(&next, None));
    assert_eq!(original.primary_ownership(), next.primary_ownership());
    assert_eq!(
        original.identity_fingerprint().unwrap(),
        next.identity_fingerprint().unwrap()
    );
    assert_ne!(original.compute_instance_id(), next.compute_instance_id());

    let mut replacement = serde_json::to_value(&next).unwrap();
    replacement["resources"][2]["uid"] = json!("00000000-0000-0000-0000-000000000098");
    let replacement: KubernetesResourceSet = serde_json::from_value(replacement).unwrap();
    assert!(!original.lineage_matches(&replacement, None));

    let mut stopped = original.clone();
    stopped.record_stopped();
    let compute_only = preview(&stopped, vec![DurabilityScope::Compute]);
    assert!(!original.lineage_matches(&replacement, Some(&compute_only)));
    let removal = preview(
        &stopped,
        vec![
            DurabilityScope::Compute,
            DurabilityScope::Workspace,
            DurabilityScope::CodexSession,
        ],
    );
    assert!(original.lineage_matches(&replacement, Some(&removal)));

    let original = resources(response(true));
    let mut replacement = serde_json::to_value(&original).unwrap();
    replacement["resources"][4]["uid"] = json!("00000000-0000-0000-0000-000000000097");
    replacement["physical"]["storage"][1]["claimUid"] = replacement["resources"][4]["uid"].clone();
    let replacement: KubernetesResourceSet = serde_json::from_value(replacement).unwrap();
    assert!(!original.lineage_matches(&replacement, None));
    let mut stopped = original.clone();
    stopped.record_stopped();
    let compute_only = preview(&stopped, vec![DurabilityScope::Compute]);
    assert!(!original.lineage_matches(&replacement, Some(&compute_only)));
}

#[test]
fn an_unknown_boot_does_not_prove_stop_or_release_ownership() {
    let original = resources(response(false));
    assert!(original.running());
    assert!(!original.compute_stopped());
    let mut unknown = serde_json::to_value(&original).unwrap();
    unknown["termination"] = json!("unknown");
    unknown["applicationReady"] = json!(false);
    unknown.as_object_mut().unwrap().remove("physical");
    let unknown: KubernetesResourceSet = serde_json::from_value(unknown).unwrap();
    assert!(!unknown.running());
    assert!(!unknown.compute_stopped());
    assert!(
        unknown
            .resource_observations()
            .unwrap()
            .iter()
            .all(|value| {
                value.activity == ResourceActivity::Unknown && value.observed_ownership.is_none()
            })
    );
    let mut stopped = original.clone();
    stopped.record_stopped();
    assert!(stopped.compute_stopped());
    assert!(stopped.compute_instance_id().is_none());
    assert_eq!(stopped.handles(), original.handles());
    assert_eq!(
        stopped.identity_fingerprint().unwrap(),
        original.identity_fingerprint().unwrap()
    );
}

#[test]
fn removal_preview_respects_data_on_the_environment_disk_and_separate_claims() {
    let mut local = resources(response(false));
    local.record_stopped();
    let compute = preview(&local, vec![DurabilityScope::Compute]);
    for candidate in &compute.candidates {
        if candidate.resource_kind.as_str().contains("statefulset")
            || candidate.resource_kind.as_str() == "kubernetes-claim-environment"
        {
            assert!(!candidate.selected);
            assert_eq!(
                candidate.contained_scopes,
                vec![DurabilityScope::Workspace, DurabilityScope::CodexSession]
            );
        }
    }
    let all = preview(
        &local,
        vec![
            DurabilityScope::Compute,
            DurabilityScope::Workspace,
            DurabilityScope::CodexSession,
        ],
    );
    assert_eq!(all.selected_candidates().count(), local.handles().len());

    let mut separate = resources(response(true));
    separate.record_stopped();
    let compute = preview(&separate, vec![DurabilityScope::Compute]);
    assert_eq!(compute.selected_candidates().count(), 4);
    assert!(
        compute
            .candidates
            .iter()
            .filter(|candidate| candidate.durability.scope != DurabilityScope::Compute)
            .all(|candidate| !candidate.selected)
    );
}

#[test]
fn ssh_endpoint_is_only_the_owned_service_and_fixed_primary_port() {
    let resources = resources(response(false));
    let radio = resources.radio_ssh_endpoint().unwrap();
    assert_eq!(radio.host, "environment-ssh.spacesuit-workloads.svc");
    assert_eq!(radio.port, 2222);
    let endpoint = RuntimeSshEndpoint {
        host_address: radio.host,
        host_port: radio.port,
        runtime_user: radio.runtime_user,
    };
    assert!(resources.accepts_ssh_endpoint(&endpoint));
    for endpoint in [
        RuntimeSshEndpoint {
            host_address: "foreign.spacesuit-workloads.svc".into(),
            ..endpoint.clone()
        },
        RuntimeSshEndpoint {
            host_port: 22,
            ..endpoint.clone()
        },
        RuntimeSshEndpoint {
            runtime_user: Id::new("root").unwrap(),
            ..endpoint
        },
    ] {
        assert!(!resources.accepts_ssh_endpoint(&endpoint));
    }
}

#[test]
fn strong_control_is_controller_owned_and_policy_evidence_is_exactly_owned() {
    let mut value = response(false);
    let strong = observations::strong_fixture();
    value["physical"]["security"] = strong["physical"]["security"].clone();
    for field in ["policyServices", "listenerBindingDigest"] {
        value["physical"]["network"][field] = strong["physical"]["network"][field].clone();
    }
    value["physical"]["network"]["binding"]["bindings"]["policy"] =
        strong["physical"]["network"]["binding"]["bindings"]["policy"].clone();
    for (kind, scope, name, uid) in [
        ("Service", "policy-service", "policy", 8),
        ("Pod", "policy-pod", "policy", 9),
        ("ConfigMap", "policy-config", "policy", 12),
    ] {
        let mut handle = value["resources"][0].clone();
        handle["kind"] = json!(kind);
        handle["scope"] = json!(scope);
        handle["name"] = json!(name);
        handle["uid"] = json!(format!("00000000-0000-0000-0000-{uid:012}"));
        value["resources"].as_array_mut().unwrap().push(handle);
    }
    let strong = resources(value);
    assert!(strong.defers_runtime_activation());
    assert!(!strong.requires_native_lifecycle());
    let ordinary = resources(response(false));
    assert!(!ordinary.defers_runtime_activation());
    assert!(!ordinary.requires_native_lifecycle());

    for field in ["policyPodUid", "serviceUid"] {
        let mut invalid = serde_json::to_value(&strong).unwrap();
        invalid["physical"]["network"]["binding"]["bindings"]["policy"][field] =
            json!("00000000-0000-0000-0000-000000000099");
        assert!(
            serde_json::from_value::<KubernetesResourceSet>(invalid).is_err(),
            "{field}"
        );
    }
}

#[test]
fn readiness_requires_evidence_for_every_selected_claim() {
    let ready = resources(response(true));
    let mut incomplete = serde_json::to_value(&ready).unwrap();
    incomplete["physical"]["storage"]
        .as_array_mut()
        .unwrap()
        .pop();
    assert!(serde_json::from_value::<KubernetesResourceSet>(incomplete.clone()).is_err());
    incomplete["applicationReady"] = json!(false);
    assert!(serde_json::from_value::<KubernetesResourceSet>(incomplete).is_ok());
}

#[test]
fn reset_preserves_the_statefulset_and_environment_disk() {
    let mut set = resources(response(true));
    set.record_stopped();
    let removal = preview(&set, vec![DurabilityScope::Compute]);
    assert!(set.validate_removal(&removal).is_ok());
    let reset = DestructivePreview::new(
        DestructiveOperation::Reset,
        removal.scope.clone(),
        removal.plan_fingerprint.clone(),
        removal.selected_scopes.clone(),
        &set.resource_observations().unwrap(),
    )
    .unwrap();
    assert!(set.validate_removal(&reset).is_err());
}
