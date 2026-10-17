//! TC-CON-BACKEND-KUBERNETES-001: closed requests and automatic source records.
use super::{deployment, validator};
use serde_json::{Value, json};
use spacesuit_core::{
    backend::{
        ProviderComponentPlanBinding, ProviderKind, ProviderOperation, ProviderRequestEnvelope,
    },
    configuration::{ComponentKind, Digest},
    environment::{EnvironmentInstanceId, derive_environment_id},
    host_control::Id,
};
use spacesuit_provider_kubernetes::*;

fn binding() -> ClusterInputBinding {
    serde_json::from_value(json!({
        "kind":"cluster-pvc", "namespaceUid":"00000000-0000-0000-0000-000000000002",
        "claimName":"sources", "claimUid":"00000000-0000-0000-0000-000000000004",
        "relativePath":"selected/source", "targetPath":"/workspace/input",
        "entryType":"file", "access":"read-only",
    }))
    .unwrap()
}

fn sources(deployment: &Deployment) -> PreparedSourceBindings {
    PreparedSourceBindings {
        schema_version: PreparedSourceVersion::V1,
        runtime_id: deployment.runtime_id.clone(),
        workload_namespace_uid: deployment.workload_namespace.uid.clone(),
        bindings: vec![SourceBinding {
            source_id: Id::new("source:1").unwrap(),
            binding: binding(),
        }],
    }
}

fn request(
    kind: ProviderOperation,
) -> (
    Deployment,
    ProviderRequestEnvelope,
    KubernetesProviderRequestExtension,
) {
    let deployment: Deployment = serde_json::from_value(deployment()).unwrap();
    let session = EnvironmentInstanceId::new("work.").unwrap();
    let project = Id::new("Project:1").unwrap();
    let environment = Id::new(derive_environment_id(project.as_str(), &session).unwrap()).unwrap();
    let creates = matches!(
        kind,
        ProviderOperation::Create | ProviderOperation::Reconcile
    );
    let extension = KubernetesProviderRequestExtension {
        kind: KubernetesRequestKind::KubernetesRequest,
        runtime_id: deployment.runtime_id.clone(),
        namespace: deployment.workload_namespace.clone(),
        environment: (kind != ProviderOperation::Discover).then_some(EnvironmentSelection {
            session,
            generation: Some(1),
            creation_idempotency_key: None,
        }),
        image_digest: creates.then(|| deployment.images.controller.clone()),
        source_bindings: creates.then(|| vec![binding()]),
        resources: vec![ResourceHandle {
            runtime_id: deployment.runtime_id.clone(),
            namespace_uid: deployment.workload_namespace.uid.clone(),
            api_group: ResourceApiGroup::Core,
            kind: ResourceKind::Pod,
            name: ObjectName::new("environment").unwrap(),
            uid: ObjectUid::new("00000000-0000-0000-0000-000000000005").unwrap(),
            resource_version: "7".into(),
            scope: ResourceScope::Compute,
            intent_digest: Digest::of_text("intent"),
            owner: ResourceOwner {
                project_id: project.clone(),
                environment_id: environment.clone(),
                generation: None,
                creation_idempotency_key: Some(Id::new("original-create").unwrap()),
            },
        }],
    };
    let mut envelope = ProviderRequestEnvelope::new(
        ProviderKind::Kubernetes,
        ProviderOperation::Discover,
        Id::new("operation").unwrap(),
        Id::new("operation-key").unwrap(),
        project,
        environment,
        deployment.target_fingerprint().unwrap(),
        None,
        None,
    )
    .unwrap();
    envelope.kind = kind;
    if kind != ProviderOperation::Discover {
        // These are syntax fixtures for this envelope/extension boundary.
        // Discovery-to-real-plan integration is exercised separately.
        envelope.plan_fingerprint = Some(Digest::of_text("plan"));
        envelope.component_plans = vec![ProviderComponentPlanBinding {
            component: ComponentKind::Backend,
            interface_id: Id::new("IFC-BACKEND-KUBERNETES-PROVIDER-001").unwrap(),
            contract_version: "1.0.0".into(),
            plan_digest: Digest::of_text("backend"),
        }];
    }
    envelope.destructive_authorization_id =
        (kind == ProviderOperation::Remove).then(|| Id::new("authorization").unwrap());
    envelope.seal(&extension).unwrap();
    (deployment, envelope, extension)
}

#[test]
fn request_shapes_match_the_canonical_operation_matrix() {
    let schema: Value = serde_json::from_str(include_str!(
        "../../../../spec/system/interfaces/host-control/schema.json"
    ))
    .unwrap();
    let check = validator("ProviderRequest");
    for value in schema["$defs"]["ProviderRequestEnvelope"]["properties"]["kind"]["enum"]
        .as_array()
        .unwrap()
    {
        let kind: ProviderOperation = serde_json::from_value(value.clone()).unwrap();
        let (deployment, mut envelope, extension) = request(kind);
        let wire = json!({"envelope":envelope, "extension":extension});
        check.validate(&wire).unwrap();
        let decoded: KubernetesProviderRequestExtension =
            serde_json::from_value(wire["extension"].clone()).unwrap();
        assert_eq!(decoded, extension);
        let result = extension.validate_for(&envelope, &deployment);
        if matches!(kind, ProviderOperation::Pause | ProviderOperation::Resume) {
            let error = result.unwrap_err();
            assert_eq!(error.reason, KubernetesReason::UnsupportedCapability);
            assert!(!error.may_have_mutated);
        } else {
            result.unwrap();
        }
        let creates = matches!(
            kind,
            ProviderOperation::Create | ProviderOperation::Reconcile
        );
        for field in ["imageDigest", "sourceBindings"] {
            let mut changed = wire["extension"].clone();
            if creates {
                changed.as_object_mut().unwrap().remove(field);
            } else {
                changed[field] = if field == "imageDigest" {
                    json!(deployment.images.controller)
                } else {
                    json!([])
                };
            }
            let changed: KubernetesProviderRequestExtension =
                serde_json::from_value(changed).unwrap();
            envelope.seal(&changed).unwrap();
            assert!(
                !check.is_valid(&json!({"envelope":envelope, "extension":changed})),
                "{kind:?} {field}"
            );
            assert!(changed.validate_for(&envelope, &deployment).is_err());
        }
    }
}

#[test]
fn request_identity_and_ownership_are_checked_even_after_resealing() {
    let (deployment, mut envelope, extension) = request(ProviderOperation::Inspect);
    let mut unsealed = extension.clone();
    unsealed.resources[0].resource_version = "8".into();
    assert!(unsealed.validate_for(&envelope, &deployment).is_err());
    envelope.seal(&unsealed).unwrap();
    unsealed.validate_for(&envelope, &deployment).unwrap();
    for (path, replacement) in [
        ("/runtimeId", json!("another-runtime")),
        (
            "/namespace/uid",
            json!("00000000-0000-0000-0000-000000000099"),
        ),
        ("/environment/session", json!("another-session")),
        ("/resources/0/owner/projectId", json!("another-project")),
        (
            "/resources/0/owner/environmentId",
            json!("another-environment"),
        ),
        ("/resources/0/runtimeId", json!("another-runtime")),
        (
            "/resources/0/namespaceUid",
            json!("00000000-0000-0000-0000-000000000099"),
        ),
    ] {
        let mut value = json!(extension);
        *value.pointer_mut(path).unwrap() = replacement;
        let changed: KubernetesProviderRequestExtension = serde_json::from_value(value).unwrap();
        envelope.seal(&changed).unwrap();
        assert!(
            changed.validate_for(&envelope, &deployment).is_err(),
            "{path}"
        );
    }
    envelope.provider = ProviderKind::Docker;
    envelope.provider_contract_version = ProviderKind::Docker.contract_version().into();
    envelope.seal(&extension).unwrap();
    assert_eq!(
        extension
            .validate_for(&envelope, &deployment)
            .unwrap_err()
            .reason,
        KubernetesReason::TargetMismatch
    );
}

#[test]
fn closed_selection_and_request_fields_reject_unknown_or_missing_values() {
    let schema: Value = serde_json::from_str(include_str!(
        "../../../../spec/system/interfaces/backend-kubernetes/schema.json"
    ))
    .unwrap();
    let check = validator("EnvironmentSelection");
    let maximum = schema["$defs"]["EnvironmentSelection"]["properties"]["generation"]["maximum"]
        .as_u64()
        .unwrap();
    for (value, expected) in [
        (json!({"session":"work.", "generation":1}), true),
        (json!({"session":"work.", "generation":maximum}), true),
        (
            json!({"session":"work.", "creationIdempotencyKey":"original:1"}),
            true,
        ),
        (json!({"session":"work.", "generation":maximum + 1}), false),
        (json!({"session":"work.", "generation":0}), false),
        (json!({"session":"work.", "generation":null}), false),
        (json!({"session":"work."}), false),
        (
            json!({"session":"work.", "generation":1, "creationIdempotencyKey":"original:1"}),
            false,
        ),
    ] {
        assert_eq!(check.is_valid(&value), expected);
        assert_eq!(
            serde_json::from_value::<EnvironmentSelection>(value)
                .is_ok_and(|selection| selection.validate().is_ok()),
            expected
        );
    }
    let (_, _, extension) = request(ProviderOperation::Create);
    for (field, replacement) in [
        ("kind", json!("unknown")),
        ("extra", json!(true)),
        ("sourceBindings", Value::Null),
    ] {
        let mut value = json!(extension);
        value[field] = replacement;
        assert!(!validator("ProviderRequestExtension").is_valid(&value));
        assert!(serde_json::from_value::<KubernetesProviderRequestExtension>(value).is_err());
    }
}

#[test]
fn source_records_preserve_exact_paths_types_access_and_installation_binding() {
    let deployment: Deployment = serde_json::from_value(deployment()).unwrap();
    let schema: Value = serde_json::from_str(include_str!(
        "../../../../spec/system/interfaces/backend-kubernetes/schema.json"
    ))
    .unwrap();
    let check = validator("PreparedSourceBindings");
    let original = sources(&deployment);
    check.validate(&json!(original)).unwrap();
    original.validate_for(&deployment).unwrap();
    for entry_type in schema["$defs"]["ClusterInputBinding"]["properties"]["entryType"]["enum"]
        .as_array()
        .unwrap()
    {
        for access in schema["$defs"]["ClusterInputBinding"]["properties"]["access"]["enum"]
            .as_array()
            .unwrap()
        {
            let mut value = json!(original);
            value["bindings"][0]["binding"]["entryType"] = entry_type.clone();
            value["bindings"][0]["binding"]["access"] = access.clone();
            check.validate(&value).unwrap();
            let decoded: PreparedSourceBindings = serde_json::from_value(value.clone()).unwrap();
            decoded.validate_for(&deployment).unwrap();
            assert_eq!(json!(decoded), value);
        }
    }
    let mut changed = original.clone();
    changed.bindings[0].binding.access = InputAccess::ReadWrite;
    assert_ne!(changed.digest().unwrap(), original.digest().unwrap());
    changed.workload_namespace_uid =
        ObjectUid::new("00000000-0000-0000-0000-000000000099").unwrap();
    assert!(changed.validate_for(&deployment).is_err());
    let mut duplicate = original.clone();
    let mut second = duplicate.bindings[0].clone();
    second.binding.target_path = "/workspace/another".into();
    duplicate.bindings.push(second);
    assert!(duplicate.validate_for(&deployment).is_err());
    duplicate.bindings[1].source_id = Id::new("source:2").unwrap();
    duplicate.validate_for(&deployment).unwrap();
    duplicate.bindings[1].binding.claim_uid =
        ObjectUid::new("00000000-0000-0000-0000-000000000099").unwrap();
    assert!(duplicate.validate_for(&deployment).is_err());
    let mut no_sources = deployment.clone();
    no_sources.storage.sources_gib = None;
    assert!(original.validate_for(&no_sources).is_err());
    let mut empty = original.clone();
    empty.bindings.clear();
    empty.validate_for(&no_sources).unwrap();
    assert!(!format!("{original:?}").contains("selected/source"));
}

#[test]
fn source_paths_and_collection_bounds_follow_the_current_contract() {
    let schema: Value = serde_json::from_str(include_str!(
        "../../../../spec/system/interfaces/backend-kubernetes/schema.json"
    ))
    .unwrap();
    let check = validator("ClusterInputBinding");
    for path in [
        "",
        ".",
        "../source",
        "/source",
        "dir//source",
        "dir\\source",
        "dir/../source",
        "dir\nsource",
    ] {
        let mut value = json!(binding());
        value["relativePath"] = json!(path);
        assert!(!check.is_valid(&value));
        assert!(
            serde_json::from_value::<ClusterInputBinding>(value)
                .unwrap()
                .validate()
                .is_err()
        );
    }
    let maximum = schema["$defs"]["ClusterInputBinding"]["properties"]["relativePath"]["maxLength"]
        .as_u64()
        .unwrap() as usize;
    for length in [maximum - 1, maximum, maximum + 1] {
        let mut source = binding();
        source.relative_path = "a".repeat(length);
        assert_eq!(check.is_valid(&json!(source)), length <= maximum);
        assert_eq!(source.validate().is_ok(), length <= maximum);
    }
    let check = validator("ProviderRequest");
    for field in ["sourceBindings", "resources"] {
        let maximum = schema["$defs"]["ProviderRequestExtension"]["properties"][field]["maxItems"]
            .as_u64()
            .unwrap() as usize;
        for count in [maximum - 1, maximum, maximum + 1] {
            let (deployment, mut envelope, mut extension) = request(ProviderOperation::Create);
            if field == "sourceBindings" {
                extension.source_bindings = Some(vec![binding(); count]);
            } else {
                extension.resources = vec![extension.resources[0].clone(); count];
            }
            envelope.seal(&extension).unwrap();
            assert_eq!(
                check.is_valid(&json!({"envelope":envelope, "extension":extension})),
                count <= maximum
            );
            assert_eq!(
                extension.validate_for(&envelope, &deployment).is_ok(),
                count <= maximum
            );
        }
    }
}
