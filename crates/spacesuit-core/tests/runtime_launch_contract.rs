//! TC-CON-HOST-CONTROL-003: runtime-owned launch configuration and publication.

use serde_json::{Value, json};
use spacesuit_core::{
    configuration::{ConfigurationDocument, Digest, RuntimeConfiguration, TargetAccess},
    host_control::Id,
    projections::{
        RuntimeInputKind, RuntimeInputReference, RuntimeLiveBinding, SecretBytes,
        configured_authentication_intent, projection_target_claims,
    },
    runtime_control::{
        AbortPublicationOperation, AbortPublicationRequest, BeginPublicationOperation,
        BeginPublicationRequest, PublicationChunk, PublicationObject, PublicationObjectKind,
        PublicationOutcome, PublicationReceipt, RuntimeController, RuntimeControllerQuota,
        RuntimeControllerRemoteRequest, WritePublicationOperation,
    },
};
use std::{fs, path::PathBuf};

fn project_document(registration: Option<Value>) -> Value {
    let mut value = json!({
        "schema_version": "1",
        "project": {"name": "runtime-launch-contract"},
        "workspace": {"mode": "local-only"}
    });
    if let Some(registration) = registration {
        value["project"]["registration"] = registration;
    }
    value
}

#[test]
fn c01_registration_defaults_true_without_enabling_runtime_or_authentication() {
    for (registration, expected) in [
        (None, true),
        (Some(json!({})), true),
        (Some(json!({"autoUpdate": true})), true),
        (Some(json!({"autoUpdate": false})), false),
    ] {
        let document = ConfigurationDocument::from_yaml_bytes(
            &serde_json::to_vec(&project_document(registration)).unwrap(),
        )
        .unwrap();
        assert_eq!(document.project_registration_auto_update(), expected);
        assert_eq!(document.project_id(), "runtime-launch-contract");
        assert!(!document.radio_enabled());
        assert!(document.radio_slack_credentials().is_none());
        assert!(
            configured_authentication_intent(&document, Digest::of_text("fixture-plan"))
                .unwrap()
                .is_none()
        );
    }
}

#[test]
fn c01_registration_rejects_wrong_types_and_undeclared_authority() {
    for registration in [
        json!(null),
        json!(false),
        json!([]),
        json!({"autoUpdate": "false"}),
        json!({"autoUpdate": 1}),
        json!({"autoUpdate": null}),
        json!({"autoUpdate": {}}),
        json!({"autoUpdate": []}),
        json!({"autoUpdate": true, "enabled": true}),
    ] {
        assert!(
            ConfigurationDocument::from_yaml_bytes(
                &serde_json::to_vec(&project_document(Some(registration))).unwrap()
            )
            .is_err()
        );
    }
}

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let mut random = [0_u8; 16];
        getrandom::getrandom(&mut random).unwrap();
        let path = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "spacesuit-wp024-publication-{}",
            &Digest::of_bytes(&random).as_str()[7..]
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn open(&self) -> RuntimeController {
        RuntimeController::open(
            &self.0,
            id("runtime"),
            RuntimeControllerQuota {
                max_environments: 4,
                max_running_environments: 4,
            },
        )
        .unwrap()
    }

    fn state(&self) -> Vec<u8> {
        fs::read(self.0.join("controller-state.json")).unwrap()
    }

    fn directory(&self, receipt: &PublicationReceipt) -> PathBuf {
        self.0
            .join("publication-inputs")
            .join(&Digest::of_text(receipt.publication_id.as_str()).as_str()[7..])
    }

    fn object(&self, receipt: &PublicationReceipt, object: &str, extension: &str) -> PathBuf {
        self.directory(receipt).join(format!(
            "{}.{}",
            &Digest::of_text(object).as_str()[7..],
            extension
        ))
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // Only the unique test-created root; no installation or external paths.
        let parent = std::env::temp_dir().canonicalize().unwrap();
        assert_eq!(self.0.parent(), Some(parent.as_path()));
        assert!(
            self.0
                .file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("spacesuit-wp024-publication-")
        );
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn id(value: &str) -> Id {
    Id::new(value).unwrap()
}

fn begin(project: &str, key: &str, input: &[u8]) -> BeginPublicationRequest {
    BeginPublicationRequest {
        contract_version: "5.0.0".into(),
        operation: BeginPublicationOperation::Begin,
        runtime_id: id("runtime"),
        project_id: id(project),
        idempotency_key: id(key),
        expected_revision: None,
        objects: vec![
            PublicationObject {
                object_id: id("definition"),
                kind: PublicationObjectKind::Definition,
                byte_length: 2,
                consumer: id("controller"),
                digest: Some(Digest::of_bytes(b"{}")),
            },
            PublicationObject {
                object_id: id("input"),
                kind: PublicationObjectKind::Input,
                byte_length: input.len() as u64,
                consumer: id("workspace"),
                digest: Some(Digest::of_bytes(input)),
            },
        ],
        declared_bytes: input.len() as u64 + 2,
    }
}

fn chunk(
    receipt: &PublicationReceipt,
    object: &str,
    offset: u64,
    bytes: &[u8],
) -> PublicationChunk {
    PublicationChunk {
        contract_version: "5.0.0".into(),
        operation: WritePublicationOperation::Write,
        runtime_id: receipt.runtime_id.clone(),
        project_id: receipt.project_id.clone(),
        publication_id: receipt.publication_id.clone(),
        object_id: id(object),
        offset,
        bytes: SecretBytes::new(bytes.to_vec()).unwrap(),
    }
}

fn abort(receipt: &PublicationReceipt, key: &str) -> AbortPublicationRequest {
    AbortPublicationRequest {
        contract_version: "5.0.0".into(),
        operation: AbortPublicationOperation::Abort,
        runtime_id: receipt.runtime_id.clone(),
        project_id: receipt.project_id.clone(),
        publication_id: receipt.publication_id.clone(),
        idempotency_key: id(key),
    }
}

#[test]
fn c06_upload_recovery_retains_complete_objects_and_discards_only_partial_bytes() {
    let fixture = Fixture::new();
    let request = begin("project-a", "begin-a", b"abcdef");
    let receipt;
    {
        let mut controller = fixture.open();
        receipt = controller
            .begin_project_publication(request.clone())
            .unwrap();
        assert_eq!(
            receipt,
            controller
                .begin_project_publication(request.clone())
                .unwrap()
        );
        controller
            .write_project_publication(&chunk(&receipt, "definition", 0, b"{}"))
            .unwrap();
        controller
            .write_project_publication(&chunk(&receipt, "input", 0, b"abc"))
            .unwrap();
        assert_eq!(
            fs::read(fixture.object(&receipt, "input", "part")).unwrap(),
            b"abc"
        );
        assert!(!fixture.object(&receipt, "input", "object").exists());
    }
    let mut controller = fixture.open();
    assert_eq!(
        receipt,
        controller.begin_project_publication(request).unwrap()
    );
    assert!(!fixture.object(&receipt, "input", "part").exists());
    assert_eq!(
        fs::read(fixture.object(&receipt, "definition", "object")).unwrap(),
        b"{}"
    );
    assert!(
        controller
            .write_project_publication(&chunk(&receipt, "input", 3, b"def"))
            .is_err()
    );
    assert!(!fixture.object(&receipt, "input", "part").exists());
    controller
        .write_project_publication(&chunk(&receipt, "input", 0, b"abcdef"))
        .unwrap();
    assert_eq!(
        fs::read(fixture.object(&receipt, "input", "object")).unwrap(),
        b"abcdef"
    );
    assert!(!fixture.object(&receipt, "input", "part").exists());
}

#[test]
fn c06_chunks_are_bounded_idempotent_and_conflicting_bytes_have_no_effect() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let bytes = vec![b'x'; 65_537];
    let receipt = controller
        .begin_project_publication(begin("project-a", "begin-a", &bytes))
        .unwrap();
    assert!(
        controller
            .write_project_publication(&chunk(&receipt, "input", 0, &bytes))
            .is_err()
    );
    assert!(!fixture.directory(&receipt).exists());
    let first = chunk(&receipt, "input", 0, &bytes[..65_536]);
    assert_eq!(
        controller
            .write_project_publication(&first)
            .unwrap()
            .outcome,
        PublicationOutcome::Written
    );
    controller.write_project_publication(&first).unwrap();
    let original = fs::read(fixture.object(&receipt, "input", "part")).unwrap();
    for invalid in [
        chunk(&receipt, "input", 65_537, b"x"),
        chunk(&receipt, "input", u64::MAX, b"x"),
        chunk(&receipt, "input", 0, b"y"),
    ] {
        assert!(controller.write_project_publication(&invalid).is_err());
        assert_eq!(
            fs::read(fixture.object(&receipt, "input", "part")).unwrap(),
            original
        );
    }
    // An acknowledged prefix plus a new suffix supports a lost partial write.
    controller
        .write_project_publication(&chunk(&receipt, "input", 65_535, b"xx"))
        .unwrap();
    assert_eq!(
        fs::read(fixture.object(&receipt, "input", "object")).unwrap(),
        bytes
    );
    controller.write_project_publication(&first).unwrap();
    assert!(
        controller
            .write_project_publication(&chunk(&receipt, "input", 0, b"y"))
            .is_err()
    );
    assert_eq!(
        fs::read(fixture.object(&receipt, "input", "object")).unwrap(),
        bytes
    );
}

#[test]
fn c06_manifest_limits_and_failed_digest_never_publish_an_object() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let valid = begin("project-a", "begin-a", b"canary");
    let receipt = controller.begin_project_publication(valid.clone()).unwrap();
    let original = fixture.state();
    let mut invalids = Vec::new();
    let mut wrong = valid.clone();
    wrong.objects[0].byte_length = 1_048_577;
    wrong.declared_bytes = 1_048_583;
    invalids.push(wrong);
    let mut wrong = valid.clone();
    wrong.objects[1].byte_length = 0;
    wrong.declared_bytes = 2;
    invalids.push(wrong);
    let mut wrong = valid.clone();
    wrong.declared_bytes += 1;
    invalids.push(wrong);
    let mut wrong = valid.clone();
    wrong.objects[1].object_id = id("definition");
    invalids.push(wrong);
    let mut wrong = valid.clone();
    wrong.objects[1].digest = None;
    invalids.push(wrong);
    let mut wrong = valid.clone();
    wrong.objects[1].kind = PublicationObjectKind::Credential;
    invalids.push(wrong);
    let mut wrong = valid.clone();
    wrong.objects[1].kind = PublicationObjectKind::Credential;
    wrong.objects[1].digest = None;
    wrong.objects[1].byte_length = 16_777_217;
    wrong.declared_bytes = 16_777_219;
    invalids.push(wrong);
    let mut wrong = valid.clone();
    wrong.expected_revision = Some(0);
    invalids.push(wrong);
    let mut wrong = valid.clone();
    wrong.expected_revision = Some(9_007_199_254_741_000);
    invalids.push(wrong);
    for wrong in invalids {
        assert!(controller.begin_project_publication(wrong).is_err());
        assert_eq!(fixture.state(), original);
    }
    assert!(
        controller
            .write_project_publication(&chunk(&receipt, "input", 0, b"wrong!"))
            .is_err()
    );
    assert!(!fixture.object(&receipt, "input", "object").exists());
    controller
        .abort_project_publication(&abort(&receipt, "abort-a"))
        .unwrap();
    assert!(!fixture.directory(&receipt).exists());
}

#[test]
fn c06_storage_reservations_enforce_aggregate_and_project_limits_without_large_files() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let mut large = begin("project", "begin-0", b"x");
    large.objects[1].byte_length = 268_435_454;
    large.declared_bytes = 268_435_456;
    large.validate().unwrap();
    let mut oversized = large.clone();
    oversized.declared_bytes += 1;
    oversized.objects[1].byte_length += 1;
    assert!(oversized.validate().is_err());
    let mut receipts = Vec::new();
    for i in 0..8 {
        large.project_id = id(&format!("project-{i}"));
        large.idempotency_key = id(&format!("begin-{i}"));
        receipts.push(controller.begin_project_publication(large.clone()).unwrap());
    }
    let mut same_project = large.clone();
    same_project.idempotency_key = id("project-over-quota");
    assert!(controller.begin_project_publication(same_project).is_err());
    let original = fixture.state();
    large.project_id = id("project-8");
    large.idempotency_key = id("over-quota");
    assert!(controller.begin_project_publication(large.clone()).is_err());
    assert_eq!(fixture.state(), original);
    controller
        .abort_project_publication(&abort(&receipts[0], "abort-0"))
        .unwrap();
    controller.begin_project_publication(large).unwrap();
    assert!(!fixture.0.join("publication-inputs").exists());

    let fixture = Fixture::new();
    let mut controller = fixture.open();
    for i in 0..64 {
        controller
            .begin_project_publication(begin(&format!("project-{i}"), &format!("begin-{i}"), b"x"))
            .unwrap();
    }
    let original = fixture.state();
    assert!(
        controller
            .begin_project_publication(begin("project-65", "begin-65", b"x"))
            .is_err()
    );
    assert_eq!(fixture.state(), original);
}

#[test]
fn c07_scope_and_abort_preserve_unrelated_projects_and_replay_after_restart() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let a = controller
        .begin_project_publication(begin("project-a", "begin-a", b"aaa"))
        .unwrap();
    let b = controller
        .begin_project_publication(begin("project-b", "begin-b", b"bbb"))
        .unwrap();
    controller
        .write_project_publication(&chunk(&a, "input", 0, b"aaa"))
        .unwrap();
    controller
        .write_project_publication(&chunk(&b, "input", 0, b"bbb"))
        .unwrap();
    let state = fixture.state();
    let mut crossed = chunk(&a, "input", 0, b"aaa");
    crossed.project_id = b.project_id.clone();
    assert!(controller.write_project_publication(&crossed).is_err());
    crossed.project_id = a.project_id.clone();
    crossed.runtime_id = id("other-runtime");
    assert!(controller.write_project_publication(&crossed).is_err());
    assert!(
        controller
            .write_project_publication(&chunk(&a, "undeclared", 0, b"a"))
            .is_err()
    );
    let mut crossed = abort(&a, "abort-a");
    crossed.project_id = b.project_id.clone();
    assert!(controller.abort_project_publication(&crossed).is_err());
    let changed = begin("project-a", "begin-a", b"different");
    assert!(controller.begin_project_publication(changed).is_err());
    assert!(
        controller
            .abort_project_publication(&abort(&a, "begin-b"))
            .is_err()
    );
    assert_eq!(fixture.state(), state);
    let aborted = controller
        .abort_project_publication(&abort(&a, "abort-a"))
        .unwrap();
    assert_eq!(aborted.outcome, PublicationOutcome::Aborted);
    assert!(!fixture.directory(&a).exists());
    assert_eq!(
        fs::read(fixture.object(&b, "input", "object")).unwrap(),
        b"bbb"
    );
    drop(controller);
    let mut controller = fixture.open();
    assert_eq!(
        aborted,
        controller
            .abort_project_publication(&abort(&a, "abort-a"))
            .unwrap()
    );
    assert!(
        controller
            .begin_project_publication(begin("project-a", "begin-a", b"aaa"))
            .is_err()
    );
    assert!(
        controller
            .write_project_publication(&chunk(&a, "input", 0, b"aaa"))
            .is_err()
    );
    assert_eq!(
        fs::read(fixture.object(&b, "input", "object")).unwrap(),
        b"bbb"
    );
}

#[test]
fn c09_private_wire_rejects_unknown_fields_and_redacts_credential_chunks() {
    let request = begin("project-a", "begin-a", b"x");
    let value = serde_json::to_value(&request).unwrap();
    assert!(serde_json::from_value::<RuntimeControllerRemoteRequest>(value.clone()).is_err());
    let mut missing = value.clone();
    missing.as_object_mut().unwrap().remove("expectedRevision");
    assert!(serde_json::from_value::<BeginPublicationRequest>(missing).is_err());
    for (field, value) in [
        ("image", json!("arbitrary")),
        ("path", json!("../escape")),
        ("prompt", json!("do work")),
    ] {
        let mut malformed = serde_json::to_value(&request).unwrap();
        malformed[field] = value;
        assert!(serde_json::from_value::<BeginPublicationRequest>(malformed).is_err());
    }
    let mut malformed = value;
    malformed["projectId"] = json!("../escape");
    assert!(
        serde_json::from_value::<BeginPublicationRequest>(malformed)
            .unwrap()
            .validate()
            .is_err()
    );
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let mut secret_request = request;
    secret_request.objects[1].kind = PublicationObjectKind::Credential;
    secret_request.objects[1].digest = None;
    let secret = b"opaque-credential-canary";
    secret_request.objects[1].byte_length = secret.len() as u64;
    secret_request.declared_bytes = secret.len() as u64 + 2;
    let mut wrong = serde_json::to_value(&secret_request).unwrap();
    wrong["objects"][1]["digest"] = Value::Null;
    assert!(serde_json::from_value::<BeginPublicationRequest>(wrong).is_err());
    let receipt = controller
        .begin_project_publication(secret_request)
        .unwrap();
    let upload = chunk(&receipt, "input", 0, secret);
    assert!(!format!("{upload:?}").contains("opaque-credential-canary"));
    let encoded = serde_json::to_vec(&upload).unwrap();
    let decoded: PublicationChunk = serde_json::from_slice(&encoded).unwrap();
    assert!(decoded.bytes.expose(|bytes| bytes == secret));
    controller.write_project_publication(&decoded).unwrap();
    let state = String::from_utf8(fixture.state()).unwrap();
    assert!(!state.contains("opaque-credential-canary"));
    assert!(!state.contains(Digest::of_bytes(secret).as_str()));
    for bytes in [
        json!("!!!!"),
        json!(""),
        json!("YQ"),
        json!("x".repeat(87_385)),
    ] {
        let mut value = serde_json::to_value(&upload).unwrap();
        value["bytes"] = bytes;
        assert!(serde_json::from_value::<PublicationChunk>(value).is_err());
    }
}

#[test]
fn c06_unsafe_objects_are_rejected_and_interrupted_abort_recovers_exact_scope() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let receipt = controller
        .begin_project_publication(begin("project-a", "begin-a", b"aaa"))
        .unwrap();
    controller
        .write_project_publication(&chunk(&receipt, "input", 0, b"aaa"))
        .unwrap();
    let unexpected = fixture.directory(&receipt).join("unowned-canary");
    fs::write(&unexpected, b"preserve").unwrap();
    // Removal cannot recurse into an unknown object. Its durable abort intent
    // prevents further writes and is finished on reopen after exact cleanup.
    assert!(
        controller
            .abort_project_publication(&abort(&receipt, "abort-a"))
            .is_err()
    );
    assert_eq!(fs::read(&unexpected).unwrap(), b"preserve");
    assert!(
        controller
            .write_project_publication(&chunk(&receipt, "input", 0, b"aaa"))
            .is_err()
    );
    drop(controller);
    let mut controller = fixture.open();
    assert!(
        controller
            .publication_recovery_failures()
            .contains_key(&receipt.publication_id)
    );
    let independent = controller
        .begin_project_publication(begin("independent", "begin-independent", b"safe"))
        .unwrap();
    controller
        .write_project_publication(&chunk(&independent, "input", 0, b"safe"))
        .unwrap();
    assert_eq!(
        fs::read(fixture.object(&independent, "input", "object")).unwrap(),
        b"safe"
    );
    fs::remove_file(unexpected).unwrap();
    controller
        .abort_project_publication(&abort(&receipt, "abort-a"))
        .unwrap();
    assert!(controller.publication_recovery_failures().is_empty());
    assert!(!fixture.directory(&receipt).exists());
    assert_eq!(
        controller
            .abort_project_publication(&abort(&receipt, "abort-a"))
            .unwrap()
            .outcome,
        PublicationOutcome::Aborted
    );

    let receipt = controller
        .begin_project_publication(begin("project-b", "begin-b", b"bbb"))
        .unwrap();
    fs::create_dir_all(fixture.object(&receipt, "input", "part")).unwrap();
    assert!(
        controller
            .write_project_publication(&chunk(&receipt, "input", 0, b"bbb"))
            .is_err()
    );
    assert!(
        controller
            .abort_project_publication(&abort(&receipt, "abort-b"))
            .is_err()
    );
    fs::remove_dir(fixture.object(&receipt, "input", "part")).unwrap();
    controller
        .abort_project_publication(&abort(&receipt, "abort-b"))
        .unwrap();
}

#[test]
fn c05_failed_staging_admission_preserves_prior_state_and_can_retry_after_reopen() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let prior = controller
        .begin_project_publication(begin("prior", "begin-prior", b"prior"))
        .unwrap();
    controller
        .write_project_publication(&chunk(&prior, "input", 0, b"prior"))
        .unwrap();
    let original = fixture.state();
    let stage = fixture.0.join("controller-state.json.new");
    fs::create_dir(&stage).unwrap();
    let request = begin("next", "begin-next", b"next");
    assert!(
        controller
            .begin_project_publication(request.clone())
            .is_err()
    );
    assert_eq!(fixture.state(), original);
    assert_eq!(
        fs::read(fixture.object(&prior, "input", "object")).unwrap(),
        b"prior"
    );
    assert_eq!(
        fs::read_dir(fixture.0.join("publication-inputs"))
            .unwrap()
            .count(),
        1
    );
    fs::remove_dir(stage).unwrap();
    drop(controller);
    let mut controller = fixture.open();
    let next = controller
        .begin_project_publication(request.clone())
        .unwrap();
    assert_eq!(controller.begin_project_publication(request).unwrap(), next);
    assert_ne!(next.publication_id, prior.publication_id);
}

#[test]
fn c06_manifest_count_metadata_and_secret_boundaries_are_checked_without_payload_allocation() {
    let mut request = begin("project", "begin", b"x");
    request.objects[0].byte_length = 1_048_576;
    request.declared_bytes = 1_048_577;
    request.validate().unwrap();
    request.objects[0].byte_length += 1;
    request.declared_bytes += 1;
    assert!(request.validate().is_err());
    request = begin("project", "begin", b"x");
    request.objects[1].kind = PublicationObjectKind::Credential;
    request.objects[1].digest = None;
    request.objects[1].byte_length = 16_777_216;
    request.declared_bytes = 16_777_218;
    request.validate().unwrap();
    request.objects[1].byte_length += 1;
    request.declared_bytes += 1;
    assert!(request.validate().is_err());
    request = begin("project", "begin", b"x");
    for i in 1..4096 {
        let mut object = request.objects[1].clone();
        object.object_id = id(&format!("input-{i}"));
        request.objects.push(object);
        request.declared_bytes += 1;
    }
    request.validate().unwrap();
    let mut extra = request.objects[1].clone();
    extra.object_id = id("extra");
    request.objects.push(extra);
    request.declared_bytes += 1;
    assert!(request.validate().is_err());
    request.objects.pop();
    request.declared_bytes -= 1;
    for (i, object) in request.objects.iter_mut().enumerate() {
        object.object_id = id(&format!("{i:04}{}", "x".repeat(124)));
        object.consumer = id(&"y".repeat(128));
    }
    assert!(serde_json::to_vec(&request).unwrap().len() > 1_048_576);
    assert!(request.validate().is_err());
}

#[test]
fn c06_links_and_reparse_points_cannot_redirect_upload_or_cleanup() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let receipt = controller
        .begin_project_publication(begin("project", "begin", b"value"))
        .unwrap();
    let target = fixture.0.join("unrelated-canary");
    fs::write(&target, b"preserve").unwrap();
    fs::create_dir_all(fixture.directory(&receipt)).unwrap();
    let link = fixture.object(&receipt, "input", "part");
    #[cfg(windows)]
    std::os::windows::fs::symlink_file(&target, &link).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&target, &link).unwrap();
    assert!(
        controller
            .write_project_publication(&chunk(&receipt, "input", 0, b"value"))
            .is_err()
    );
    assert!(
        controller
            .abort_project_publication(&abort(&receipt, "abort"))
            .is_err()
    );
    assert_eq!(fs::read(&target).unwrap(), b"preserve");
    fs::remove_file(&link).unwrap();
    controller
        .abort_project_publication(&abort(&receipt, "abort"))
        .unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"preserve");
}

#[test]
fn c09_publication_rust_validation_matches_canonical_admin_schema() {
    let schema: Value = serde_json::from_str(include_str!(
        "../../../spec/system/interfaces/host-control/runtime-controller.schema.json"
    ))
    .unwrap();
    let schema = json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$defs": schema["$defs"], "$ref": "#/$defs/beginPublication"
    });
    let validator = jsonschema::validator_for(&schema).unwrap();
    let valid = serde_json::to_value(begin("project", "begin", b"x")).unwrap();
    assert!(validator.is_valid(&valid));
    for (pointer, value) in [
        ("/contractVersion", json!("3.0.0")),
        ("/operation", json!("create-fresh-environment")),
        ("/projectId", json!("../escape")),
        ("/declaredBytes", json!(268_435_457_u64)),
        ("/expectedRevision", json!(0)),
        ("/objects/0/digest", Value::Null),
    ] {
        let mut candidate = valid.clone();
        *candidate.pointer_mut(pointer).unwrap() = value;
        assert!(!validator.is_valid(&candidate), "{pointer}");
        let accepted = serde_json::from_value::<BeginPublicationRequest>(candidate)
            .is_ok_and(|request| request.validate().is_ok());
        assert!(!accepted, "{pointer}");
    }
}

#[test]
fn c02_runtime_configuration_roundtrip_preserves_policy_without_reading_host_inputs() {
    let fixture = Fixture::new();
    let configuration_root = fixture.0.join(".devcontainer");
    fs::create_dir(&configuration_root).unwrap();
    let path = configuration_root.join("spacesuit.yaml");
    let env_path = fixture.0.join("selected.env");
    fs::write(&env_path, b"PRIVATE_CANARY=runtime-secret-canary\n").unwrap();
    let mut value = project_document(Some(json!({"autoUpdate": false})));
    value["environment"] = json!({"include": ["selected.env"]});
    value["radio"] = json!({"enabled": true, "slack": {
        "app_token": "xapp-private-runtime-canary", "bot_token": "xoxb-private-runtime-canary"
    }});
    value["authentication"] =
        json!({"hosts": {"github.com": {"token": "private-git-runtime-canary"}}});
    fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
    let configuration = ConfigurationDocument::from_path(&path).unwrap();
    let claims = projection_target_claims(&configuration).unwrap();
    let prepared = configuration.runtime_configuration().unwrap();
    let bytes = serde_json::to_vec(&prepared).unwrap();
    let encoded = std::str::from_utf8(&bytes).unwrap();
    for secret in [
        "runtime-secret-canary",
        "xapp-private-runtime-canary",
        "xoxb-private-runtime-canary",
        "private-git-runtime-canary",
    ] {
        assert!(!encoded.contains(secret));
        assert!(!format!("{prepared:?}").contains(secret));
    }
    // The private normalized boundary does not turn the public parser into
    // another configuration language or reopen the original host input files.
    assert!(ConfigurationDocument::from_yaml_bytes(&bytes).is_err());
    fs::remove_file(&env_path).unwrap();
    fs::remove_file(&path).unwrap();
    let decoded: RuntimeConfiguration = serde_json::from_slice(&bytes).unwrap();
    let restored = decoded.into_document().unwrap();
    assert_eq!(restored.project_id(), configuration.project_id());
    assert_eq!(restored.storage(), configuration.storage());
    assert_eq!(
        restored.runtime_security(),
        configuration.runtime_security()
    );
    assert!(!restored.project_registration_auto_update());
    assert!(restored.radio_enabled());
    assert!(restored.radio_slack_credentials().is_none());
    assert_eq!(projection_target_claims(&restored).unwrap(), claims);
    let roundtrip = serde_json::to_vec(&restored.runtime_configuration().unwrap()).unwrap();
    assert_eq!(roundtrip, bytes);
    let resolved: Value = serde_json::from_slice(&bytes).unwrap();
    for secret in resolved
        .pointer("/capabilities/credentials/secrets/items")
        .unwrap()
        .as_array()
        .unwrap()
    {
        if let Some(entry) = secret.pointer("/source/entryId").and_then(Value::as_str) {
            assert!(restored.configured_secret(entry).is_none());
        }
    }
}

#[test]
fn c09_runtime_configuration_uses_existing_schema_semantics_and_rejects_hub_secrets() {
    let value = project_document(None);
    let configuration =
        ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap()).unwrap();
    let normalized = serde_json::to_value(configuration.runtime_configuration().unwrap()).unwrap();
    assert!(serde_json::from_value::<RuntimeConfiguration>(value).is_err());
    for (pointer, bad) in [
        ("/schemaVersion", json!("999.0.0")),
        ("/project/id", json!(null)),
        ("/project/registration/autoUpdate", json!("false")),
    ] {
        let mut candidate = normalized.clone();
        *candidate.pointer_mut(pointer).unwrap() = bad;
        assert!(serde_json::from_value::<RuntimeConfiguration>(candidate).is_err());
    }
    let mut candidate = normalized.clone();
    candidate["hostPath"] = json!("private-host-canary");
    assert!(serde_json::from_value::<RuntimeConfiguration>(candidate).is_err());
    let mut candidate = normalized;
    candidate["capabilities"]["radio"] = json!({"enabled":true,"slack":{
        "appToken":"xapp-private-runtime-canary", "botToken":"xoxb-private-runtime-canary"
    }});
    let error = serde_json::from_value::<RuntimeConfiguration>(candidate)
        .unwrap_err()
        .to_string();
    assert!(!error.contains("canary"));
}

#[test]
fn c07_live_bindings_preserve_exact_engine_paths_access_and_claim_scope() {
    let schema: Value = serde_json::from_str(include_str!(
        "../../../spec/system/interfaces/projections/schema.json"
    ))
    .unwrap();
    let binding_schema = json!({"$schema":"https://json-schema.org/draft/2020-12/schema", "$defs":schema["$defs"], "$ref":"#/$defs/RuntimeLiveBinding"});
    let binding_validator = jsonschema::validator_for(&binding_schema).unwrap();
    for (mode, access) in [
        ("read_only", TargetAccess::ReadOnly),
        ("read_write", TargetAccess::ReadWrite),
    ] {
        let mut value = project_document(None);
        value["mounts"] =
            json!({mode:[{"source":"~/runtime-canary", "target":"/workspace/runtime-canary"}]});
        let configuration =
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap()).unwrap();
        let claims = projection_target_claims(&configuration).unwrap();
        let claim = claims
            .iter()
            .find(|claim| claim.normalized_target == "/workspace/runtime-canary")
            .unwrap();
        let reference = RuntimeInputReference {
            runtime_id: id("runtime"),
            project_id: id("project"),
            object_id: id("binding"),
            consumer: id("primary"),
            target_claim_id: id(&claim.claim_id),
            kind: RuntimeInputKind::LiveBinding,
        };
        for source in [
            "/runtime/owner/live",
            "R:\\Selected Host\\live",
            "\\\\engine-host\\selected\\live",
        ] {
            let binding = RuntimeLiveBinding::new(
                id("runtime"),
                id("project"),
                id("binding"),
                source.into(),
                claim.normalized_target.clone(),
                access,
            )
            .unwrap();
            assert_eq!(binding.source(), source);
            binding
                .validate_reference(&reference, claim, &id("primary"))
                .unwrap();
            assert!(!format!("{binding:?}").contains(source));
            let bytes = serde_json::to_vec(&binding).unwrap();
            let value: Value = serde_json::from_slice(&bytes).unwrap();
            assert!(binding_validator.is_valid(&value));
            for (field, invalid) in [
                ("access", json!("create")),
                ("target", json!("/workspace/../outside")),
                ("source", json!("relative")),
            ] {
                let mut invalid_binding = value.clone();
                invalid_binding[field] = invalid;
                assert!(serde_json::from_value::<RuntimeLiveBinding>(invalid_binding).is_err());
            }
            let decoded: RuntimeLiveBinding = serde_json::from_slice(&bytes).unwrap();
            decoded
                .validate_reference(&reference, claim, &id("primary"))
                .unwrap();
            assert_eq!(decoded.source(), source);
            let mut crossed = reference.clone();
            crossed.project_id = id("other-project");
            assert!(
                binding
                    .validate_reference(&crossed, claim, &id("primary"))
                    .is_err()
            );
            assert!(
                binding
                    .validate_reference(&reference, claim, &id("other-consumer"))
                    .is_err()
            );
            let mut widened = claim.clone();
            widened.access = if access == TargetAccess::ReadOnly {
                TargetAccess::ReadWrite
            } else {
                TargetAccess::ReadOnly
            };
            assert!(
                binding
                    .validate_reference(&reference, &widened, &id("primary"))
                    .is_err()
            );
            let mut widened = claim.clone();
            widened.normalized_target = "/workspace".into();
            assert!(
                binding
                    .validate_reference(&reference, &widened, &id("primary"))
                    .is_err()
            );
        }
    }
    for source in ["relative", "~/.codex/auth.json", "C:relative", "bad\npath"] {
        assert!(
            RuntimeLiveBinding::new(
                id("runtime"),
                id("project"),
                id("binding"),
                source.into(),
                "/workspace/input".into(),
                TargetAccess::ReadWrite
            )
            .is_err()
        );
    }
}
