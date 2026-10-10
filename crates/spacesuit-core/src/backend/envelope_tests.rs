//! TC-CON-HOST-CONTROL-001 and TC-CON-BACKEND-DOCKER-001.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::*;

const HOST_SCHEMA: &str =
    include_str!("../../../../spec/system/interfaces/host-control/schema.json");
const DOCKER_SCHEMA: &str =
    include_str!("../../../../spec/system/interfaces/backend-docker/schema.json");
const COMMON_DEFINITIONS: [&str; 10] = [
    "Id",
    "Digest",
    "Timestamp",
    "Semver",
    "OwnershipProof",
    "ResourceReceipt",
    "ProviderComponentPlanBinding",
    "ProviderError",
    "ProviderRequestEnvelope",
    "ProviderResponseEnvelope",
];

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct TestExtension {
    resource_id: Id,
}

fn id(value: &str) -> Id {
    Id::new(value).unwrap()
}

fn extension() -> TestExtension {
    TestExtension {
        resource_id: id("primary-1"),
    }
}

fn request(provider: ProviderKind, kind: ProviderOperation) -> ProviderRequestEnvelope {
    let discovery = kind == ProviderOperation::Discover;
    let mut request = ProviderRequestEnvelope {
        schema: "spacesuit.provider-request/v2".to_owned(),
        contract_version: "2.0.0".to_owned(),
        conformance_fingerprint: PROVIDER_ENVELOPE_CONFORMANCE_FINGERPRINT
            .to_owned()
            .try_into()
            .unwrap(),
        request_id: id("request-1"),
        operation_id: id("operation-1"),
        project_id: id("project-1"),
        environment_id: id("environment-1"),
        provider,
        provider_contract_version: match provider {
            ProviderKind::Docker => "5.0.0",
            ProviderKind::Kubernetes => "1.0.0",
        }
        .to_owned(),
        kind,
        target_fingerprint: Digest::of_text("target"),
        plan_fingerprint: (!discovery).then(|| Digest::of_text("plan")),
        idempotency_key: id("key-1"),
        extension_digest: Digest::of_bytes(&[]),
        request_fingerprint: Digest::of_bytes(&[]),
        component_plans: if discovery {
            Vec::new()
        } else {
            vec![ProviderComponentPlanBinding {
                component: ComponentKind::Radio,
                interface_id: id("IFC-ENVIRONMENT-RADIO-SESSION-001"),
                contract_version: "1.0.0".to_owned(),
                plan_digest: Digest::of_text("radio-plan"),
            }]
        },
        destructive_authorization_id: (kind == ProviderOperation::Remove).then(|| id("removal-1")),
    };
    request.seal(&extension()).unwrap();
    request
}

fn validator(name: &str) -> jsonschema::Validator {
    let bundle: Value = serde_json::from_str(HOST_SCHEMA).unwrap();
    let mut definitions = serde_json::Map::new();
    for name in COMMON_DEFINITIONS
        .into_iter()
        .chain(["ProviderEnvelopeConformanceFingerprint"])
    {
        definitions.insert(name.to_owned(), bundle["$defs"][name].clone());
    }
    jsonschema::options()
        .should_validate_formats(true)
        .build(&json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "$ref": format!("#/$defs/{name}"),
            "$defs": definitions,
        }))
        .unwrap()
}

#[test]
fn common_definition_copies_have_the_independently_published_fingerprint() {
    let host: Value = serde_json::from_str(HOST_SCHEMA).unwrap();
    let docker: Value = serde_json::from_str(DOCKER_SCHEMA).unwrap();
    for bundle in [&host, &docker] {
        let mut definitions = serde_json::Map::new();
        for name in COMMON_DEFINITIONS {
            assert_eq!(host["$defs"][name], docker["$defs"][name], "{name}");
            definitions.insert(name.to_owned(), bundle["$defs"][name].clone());
        }
        let digest = Digest::of_json(&Value::Object(definitions)).unwrap();
        assert_eq!(
            digest.as_str(),
            bundle["$defs"]["ProviderEnvelopeConformanceFingerprint"]["const"]
        );
        assert_eq!(digest.as_str(), PROVIDER_ENVELOPE_CONFORMANCE_FINGERPRINT);
    }
}

#[test]
fn both_providers_use_every_common_operation_and_the_radio_component() {
    let schema = validator("ProviderRequestEnvelope");
    for provider in [ProviderKind::Docker, ProviderKind::Kubernetes] {
        for kind in [
            ProviderOperation::Discover,
            ProviderOperation::Create,
            ProviderOperation::Reconcile,
            ProviderOperation::Inspect,
            ProviderOperation::Start,
            ProviderOperation::Stop,
            ProviderOperation::Pause,
            ProviderOperation::Resume,
            ProviderOperation::Remove,
            ProviderOperation::Transport,
            ProviderOperation::Verify,
        ] {
            let original = request(provider, kind);
            let value = serde_json::to_value(&original).unwrap();
            assert!(schema.is_valid(&value), "{provider:?}/{kind:?}");
            let decoded: ProviderRequestEnvelope = serde_json::from_value(value).unwrap();
            assert_eq!(decoded, original);
            decoded.validate(&extension()).unwrap();
        }
    }
}

#[test]
fn invalid_authority_and_versions_fail_before_fingerprinting() {
    let schema = validator("ProviderRequestEnvelope");
    let valid = request(ProviderKind::Docker, ProviderOperation::Inspect);
    let mutations: [fn(&mut Value); 10] = [
        |v| v["contractVersion"] = json!("99.0.0"),
        |v| v["conformanceFingerprint"] = json!(Digest::of_text("wrong")),
        |v| v["planFingerprint"] = Value::Null,
        |v| v["componentPlans"] = json!([]),
        |v| v["componentPlans"][0]["contractVersion"] = json!("99.0.0"),
        |v| v["componentPlans"][0]["component"] = json!("unknown-component"),
        |v| v["projectId"] = json!("invalid project"),
        |v| v["destructiveAuthorizationId"] = json!("not-a-removal"),
        |v| {
            let repeated = v["componentPlans"][0].clone();
            v["componentPlans"].as_array_mut().unwrap().push(repeated);
        },
        |v| {
            v.as_object_mut().unwrap().remove("planFingerprint");
        },
    ];
    for mutate in mutations {
        let mut value = serde_json::to_value(&valid).unwrap();
        mutate(&mut value);
        assert!(!schema.is_valid(&value));
        if let Ok(mut decoded) = serde_json::from_value::<ProviderRequestEnvelope>(value) {
            assert!(decoded.seal(&extension()).is_err());
        }
    }
    let mut remove = request(ProviderKind::Docker, ProviderOperation::Remove);
    remove.destructive_authorization_id = None;
    assert!(remove.seal(&extension()).is_err());
    let mut discover = request(ProviderKind::Docker, ProviderOperation::Discover);
    discover.plan_fingerprint = Some(Digest::of_text("plan"));
    assert!(discover.seal(&extension()).is_err());
    let mut version = valid;
    version.provider_contract_version = "99.0.0".to_owned();
    assert!(version.seal(&extension()).is_err());
}

#[test]
fn fingerprints_bind_the_extension_and_operation_but_allow_a_new_request_id() {
    let original = request(ProviderKind::Docker, ProviderOperation::Inspect);
    let mut repeated = original.clone();
    repeated.request_id = id("request-2");
    repeated.validate(&extension()).unwrap();
    repeated.seal(&extension()).unwrap();
    assert_eq!(repeated.request_fingerprint, original.request_fingerprint);
    assert!(
        original
            .validate(&TestExtension {
                resource_id: id("foreign")
            })
            .is_err()
    );
    repeated.kind = ProviderOperation::Stop;
    assert!(repeated.validate(&extension()).is_err());
    repeated.seal(&extension()).unwrap();
    assert_ne!(repeated.request_fingerprint, original.request_fingerprint);
}

fn response(request: &ProviderRequestEnvelope, status: ProviderStatus) -> ProviderResponseEnvelope {
    ProviderResponseEnvelope::new(
        request,
        status,
        Vec::new(),
        Timestamp::new("2026-10-10T12:00:00Z").unwrap(),
        (status != ProviderStatus::Succeeded).then(|| ProviderError {
            code: id("DKR_RUNTIME_UNAVAILABLE"),
            category: ProviderErrorCategory::Backend,
            message: "Selected runtime is unavailable".to_owned(),
            retryable: true,
            safe_actions: vec!["Retry after restoring the runtime".to_owned()],
        }),
        &extension(),
    )
    .unwrap()
}

#[test]
fn responses_match_the_schema_and_reject_crossed_request_identity() {
    let schema = validator("ProviderResponseEnvelope");
    let request = request(ProviderKind::Docker, ProviderOperation::Inspect);
    for status in [
        ProviderStatus::Succeeded,
        ProviderStatus::Failed,
        ProviderStatus::Partial,
        ProviderStatus::Unsupported,
    ] {
        let original = response(&request, status);
        let value = serde_json::to_value(&original).unwrap();
        assert!(schema.is_valid(&value));
        let decoded: ProviderResponseEnvelope = serde_json::from_value(value).unwrap();
        decoded.validate_for(&request, &extension()).unwrap();
        let mut crossed = request.clone();
        crossed.environment_id = id("another-environment");
        assert!(decoded.validate_for(&crossed, &extension()).is_err());
        assert!(
            decoded
                .validate_for(
                    &request,
                    &TestExtension {
                        resource_id: id("foreign")
                    }
                )
                .is_err()
        );
    }
    let mut false_success = response(&request, ProviderStatus::Failed);
    false_success.status = ProviderStatus::Succeeded;
    assert!(false_success.validate_for(&request, &extension()).is_err());
    let mut wrong_echo = response(&request, ProviderStatus::Succeeded);
    wrong_echo.request_id = id("another-request");
    // A correctly hashed response still cannot change the request's correlation.
    wrong_echo.response_fingerprint =
        wrapper_digest(&wrong_echo, &extension(), &["responseFingerprint"]).unwrap();
    assert!(wrong_echo.validate_for(&request, &extension()).is_err());
}
