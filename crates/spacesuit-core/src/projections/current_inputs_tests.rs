use std::{fs, path::Path};

use serde_json::{Value, json};

use super::{
    PrivateInputValue, PrivateProjectionInput, ProjectionInputTarget,
    capture_current_projection_inputs, current_projection_inputs_from_prepared,
    prepared_projection_inputs_equal, private_input_digest,
};
use crate::{
    configuration::{
        ConfigurationDocument, ConfiguredSecretValue, Digest, compile_test_plan_with_claims,
    },
    host_control::test_support::TestDirectory,
    projections::{
        AuthenticationCapture, AuthenticationSnapshot, ConfiguredSecretManager,
        CurrentProjectionInputs, PreparedProjectionSet, ProjectionError, ProjectionManifest,
        SecretBytes, capture_authentication, compile_projection_manifest,
        prepare_projection_set_with_manager, projection_target_claims,
    },
};

struct NoManager;

impl ConfiguredSecretManager for NoManager {
    fn resolve(&mut self, _: &str, _: &str) -> Result<SecretBytes, ProjectionError> {
        panic!("this configuration must not resolve a configured secret")
    }
}

struct DocumentSecrets<'a>(&'a ConfigurationDocument);

impl ConfiguredSecretManager for DocumentSecrets<'_> {
    fn resolve(&mut self, manager: &str, entry: &str) -> Result<SecretBytes, ProjectionError> {
        assert_eq!(manager, "spacesuit-configuration");
        match self.0.configured_secret(entry) {
            Some(ConfiguredSecretValue::Literal(value)) => {
                SecretBytes::new(value.as_bytes().to_vec())
            }
            _ => panic!("the fixture must select a literal configuration secret"),
        }
    }
}

fn source_directory() -> TestDirectory {
    TestDirectory::new_in(&std::env::current_dir().unwrap().join("target"))
}

fn project_value() -> Value {
    json!({
        "schema_version": "1",
        "project": {"name": "current-inputs"},
        "workspace": {"mode": "local-only"},
        "agents": {"codex": {"personal_instructions": false}}
    })
}

fn document(value: &Value) -> ConfigurationDocument {
    ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(value).unwrap()).unwrap()
}

fn manifest(configuration: &ConfigurationDocument) -> ProjectionManifest {
    let claims = projection_target_claims(configuration).unwrap();
    let plan = compile_test_plan_with_claims(configuration, &claims);
    compile_projection_manifest(configuration, &plan).unwrap()
}

fn prepared(
    configuration: &ConfigurationDocument,
    root: &Path,
    manager: &mut dyn ConfiguredSecretManager,
) -> PreparedProjectionSet {
    prepare_projection_set_with_manager(manifest(configuration), root, manager).unwrap()
}

fn compare_prepared_projection_inputs(
    configuration: &ConfigurationDocument,
    selected: &PreparedProjectionSet,
    authentication: Option<&AuthenticationSnapshot>,
    current: &CurrentProjectionInputs,
) -> Result<bool, ProjectionError> {
    current_projection_inputs_from_prepared(configuration, selected, authentication)?
        .matches(current)
}

fn digest_hex(value: &SecretBytes) -> String {
    value.expose(|bytes| bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn vector_fingerprint() -> Digest {
    serde_json::from_value(json!(
        "sha256:0000000000000000000000000000000000000000000000000000000000000000"
    ))
    .unwrap()
}

fn file_entry<'a>(path: &str, value: &'a str) -> PrivateProjectionInput<'a> {
    PrivateProjectionInput {
        target: ProjectionInputTarget::File {
            path: path.to_owned(),
        },
        value: PrivateInputValue::Text(value),
    }
}

fn environment_entry<'a>(name: &str, value: &'a str) -> PrivateProjectionInput<'a> {
    PrivateProjectionInput {
        target: ProjectionInputTarget::Environment {
            name: name.to_owned(),
        },
        value: PrivateInputValue::Text(value),
    }
}

#[test]
fn private_digest_matches_independent_canonical_encoding_vectors() {
    let fingerprint = vector_fingerprint();
    let binary = SecretBytes::new(vec![0x00, 0xff]).unwrap();
    // IFC-HOST-CONTROL-RUNTIME-002 vectors, calculated independently of the
    // production encoder. Canonical identities, in byte order, are:
    // {"consumer":"git","kind":"forwarded"} = F
    // {"kind":"authentication","path":"/auth"} = A
    // {"kind":"environment","name":"TOKEN"} = E
    // {"kind":"file","path":"/file"} = [0x00, 0xff]
    // Their lengths are 37, 40, 37, 30; the complete preimage is 330 bytes.
    // Start in enum order, which differs from canonical JSON byte order.
    let mut inputs = vec![
        PrivateProjectionInput {
            target: ProjectionInputTarget::File {
                path: "/file".to_owned(),
            },
            value: PrivateInputValue::Secret(&binary),
        },
        environment_entry("TOKEN", "E"),
        PrivateProjectionInput {
            target: ProjectionInputTarget::Forwarded {
                consumer: "git".to_owned(),
            },
            value: PrivateInputValue::Text("F"),
        },
        PrivateProjectionInput {
            target: ProjectionInputTarget::Authentication {
                path: "/auth".to_owned(),
            },
            value: PrivateInputValue::Text("A"),
        },
    ];
    assert_eq!(
        digest_hex(&private_input_digest(&fingerprint, &[]).unwrap()),
        "8e6c24e15035a9a525c8ff760c4daf7450fb75c745878290a0ac81c96e9ed8f8"
    );
    assert_eq!(
        digest_hex(&private_input_digest(&fingerprint, &inputs[..1]).unwrap()),
        "3a477f377f65d1ad942f6711e6e8ce6d05f88bd0893a898b9f4d64494adc718a"
    );
    let expected = "5750c73afa6242e31a527bbad163a830ed862a31ce8ed19e6d78d50d40b877b3";
    assert_eq!(
        digest_hex(&private_input_digest(&fingerprint, &inputs).unwrap()),
        expected
    );
    inputs.reverse();
    assert_eq!(
        digest_hex(&private_input_digest(&fingerprint, &inputs).unwrap()),
        expected
    );
}

#[test]
fn private_digest_binds_typed_targets_membership_value_boundaries_and_selection() {
    let fingerprint = vector_fingerprint();
    let baseline = [file_entry("/same", "ab"), environment_entry("B", "c")];
    let expected = digest_hex(&private_input_digest(&fingerprint, &baseline).unwrap());
    let cases = [
        (
            "target type",
            vec![
                PrivateProjectionInput {
                    target: ProjectionInputTarget::Authentication {
                        path: "/same".to_owned(),
                    },
                    value: PrivateInputValue::Text("ab"),
                },
                environment_entry("B", "c"),
            ],
        ),
        (
            "target identity",
            vec![file_entry("/other", "ab"), environment_entry("B", "c")],
        ),
        ("membership", vec![file_entry("/same", "ab")]),
        (
            "value boundary",
            vec![file_entry("/same", "a"), environment_entry("B", "bc")],
        ),
        (
            "value",
            vec![file_entry("/same", "ab"), environment_entry("B", "d")],
        ),
    ];
    for (case, inputs) in cases {
        assert_ne!(
            digest_hex(&private_input_digest(&fingerprint, &inputs).unwrap()),
            expected,
            "{case} must change the digest"
        );
    }
    assert_ne!(
        digest_hex(&private_input_digest(&Digest::of_text("other-selection"), &baseline).unwrap()),
        expected
    );
    assert_ne!(
        digest_hex(&private_input_digest(&fingerprint, &[file_entry("/same", "")]).unwrap()),
        digest_hex(&private_input_digest(&fingerprint, &[]).unwrap())
    );
}

#[test]
fn private_digest_rejects_malformed_length_and_encoding() {
    for length in [0, 31, 33] {
        let current = CurrentProjectionInputs {
            nonsecret_input_fingerprint: vector_fingerprint(),
            private_input_digest: SecretBytes::from_zeroizing(zeroize::Zeroizing::new(vec![
                0;
                length
            ])),
        };
        assert!(
            current.validate().is_err(),
            "decoded length {length} is invalid"
        );
    }
    let valid = CurrentProjectionInputs {
        nonsecret_input_fingerprint: vector_fingerprint(),
        private_input_digest: SecretBytes::new(vec![0xaa; 32]).unwrap(),
    };
    valid.validate().unwrap();
    let encoded = serde_json::to_value(&valid).unwrap();
    let decoded: CurrentProjectionInputs = serde_json::from_value(encoded.clone()).unwrap();
    assert!(valid.matches(&decoded).unwrap());
    for malformed in [json!("%%%"), json!(vec![0; 32])] {
        let mut value = encoded.clone();
        value["privateInputDigest"] = malformed;
        assert!(serde_json::from_value::<CurrentProjectionInputs>(value).is_err());
    }
}

#[test]
fn large_private_capture_has_fixed_wire_size_and_redacted_debug() {
    let directory = source_directory();
    let source = directory.path().join("private.txt");
    let mut value = project_value();
    value["seed"] = json!({"files": [{
        "source": "private.txt", "target": "/workspace/private.txt"
    }]});
    let configuration = document(&value);
    let mut wire_lengths = Vec::new();
    for content in [
        b"private-capture-sentinel".to_vec(),
        b"private-capture-sentinel".repeat(100_000),
    ] {
        fs::write(&source, &content).unwrap();
        let current =
            capture_current_projection_inputs(&configuration, directory.path(), &mut NoManager)
                .unwrap();
        assert_eq!(current.private_input_digest.len(), 32);
        let encoded = serde_json::to_value(&current).unwrap();
        assert_eq!(encoded.as_object().unwrap().len(), 2);
        let encoded_digest = encoded["privateInputDigest"].as_str().unwrap();
        assert_eq!(encoded_digest.len(), 44);
        let wire = serde_json::to_vec(&current).unwrap();
        wire_lengths.push(wire.len());
        assert!(wire.len() < 256);
        assert!(
            !String::from_utf8(wire)
                .unwrap()
                .contains("private-capture-sentinel")
        );
        let debug = format!("{current:?}");
        assert!(debug.contains("[REDACTED]"));
        assert!(!debug.contains(encoded_digest));
        assert!(!debug.contains(&digest_hex(&current.private_input_digest)));
    }
    assert_eq!(wire_lengths[0], wire_lengths[1]);
}

/// TC-CON-CONFIGURATION-POLICY-001: a new default can change preparation without a YAML edit.
#[test]
fn github_connector_default_refreshes_saved_inputs_once() {
    let directory = source_directory();
    let current = document(&project_value());
    assert_eq!(current.github_connector_enabled(), Some(true));
    let mut saved = current.value().clone();
    saved["codex"]["configuration"]
        .as_object_mut()
        .unwrap()
        .remove("apps");
    let previous =
        ConfigurationDocument::deserialize_prepared(json!([project_value(), saved])).unwrap();
    assert_eq!(previous.github_connector_enabled(), None);
    assert_eq!(
        previous.configuration_digest(),
        current.configuration_digest()
    );

    let inputs =
        capture_current_projection_inputs(&current, directory.path(), &mut NoManager).unwrap();
    for (configuration, matches) in [(&previous, false), (&current, true)] {
        let selected = prepared(configuration, directory.path(), &mut NoManager);
        assert_eq!(
            compare_prepared_projection_inputs(configuration, &selected, None, &inputs).unwrap(),
            matches
        );
    }
}

#[test]
fn skill_content_changes_nonsecret_fingerprint_with_unchanged_configuration() {
    let directory = source_directory();
    let skills = directory.path().join("skills");
    fs::create_dir(&skills).unwrap();
    fs::write(skills.join("SKILL.md"), b"Use the current project.").unwrap();
    let mut value = project_value();
    value["skills"] = json!({"project_folders": ["skills"]});
    let configuration = document(&value);
    let selected = prepared(&configuration, directory.path(), &mut NoManager);
    let before =
        capture_current_projection_inputs(&configuration, directory.path(), &mut NoManager)
            .unwrap();
    let accepted =
        current_projection_inputs_from_prepared(&configuration, &selected, None).unwrap();
    assert_eq!(
        before.nonsecret_input_fingerprint,
        accepted.nonsecret_input_fingerprint
    );
    assert!(before.matches(&accepted).unwrap());
    assert!(compare_prepared_projection_inputs(&configuration, &selected, None, &before).unwrap());

    fs::write(skills.join("SKILL.md"), b"Use the updated project.").unwrap();
    let after = capture_current_projection_inputs(&configuration, directory.path(), &mut NoManager)
        .unwrap();
    assert_ne!(
        before.nonsecret_input_fingerprint,
        after.nonsecret_input_fingerprint
    );
    assert!(!compare_prepared_projection_inputs(&configuration, &selected, None, &after).unwrap());
}

#[test]
fn copied_file_content_changes_only_the_private_digest() {
    let directory = source_directory();
    let source = directory.path().join("private.txt");
    fs::write(&source, b"private-version-a").unwrap();
    let mut value = project_value();
    value["seed"] = json!({"files": [{
        "source": "private.txt", "target": "/workspace/private.txt"
    }]});
    let configuration = document(&value);
    let selected = prepared(&configuration, directory.path(), &mut NoManager);
    let before =
        capture_current_projection_inputs(&configuration, directory.path(), &mut NoManager)
            .unwrap();
    assert!(compare_prepared_projection_inputs(&configuration, &selected, None, &before).unwrap());

    fs::write(&source, b"private-version-b").unwrap();
    let after = capture_current_projection_inputs(&configuration, directory.path(), &mut NoManager)
        .unwrap();
    assert_eq!(
        before.nonsecret_input_fingerprint,
        after.nonsecret_input_fingerprint
    );
    assert_ne!(
        digest_hex(&before.private_input_digest),
        digest_hex(&after.private_input_digest)
    );
    assert!(!compare_prepared_projection_inputs(&configuration, &selected, None, &after).unwrap());
}

#[test]
fn private_environment_values_are_correlated_with_their_target_names() {
    let directory = source_directory();
    fs::write(directory.path().join("first"), b"0").unwrap();
    fs::write(directory.path().join("second"), b"1").unwrap();
    let mut value = project_value();
    value["environment"] = json!({"contents": [
        {"source": "first", "variable": "FIRST_TOKEN"},
        {"source": "second", "variable": "SECOND_TOKEN"}
    ]});
    let configuration = document(&value);
    let selected = prepared(&configuration, directory.path(), &mut NoManager);
    let before =
        capture_current_projection_inputs(&configuration, directory.path(), &mut NoManager)
            .unwrap();
    assert!(compare_prepared_projection_inputs(&configuration, &selected, None, &before).unwrap());

    fs::write(directory.path().join("first"), b"1").unwrap();
    fs::write(directory.path().join("second"), b"0").unwrap();
    let after = capture_current_projection_inputs(&configuration, directory.path(), &mut NoManager)
        .unwrap();
    assert_eq!(
        before.nonsecret_input_fingerprint,
        after.nonsecret_input_fingerprint
    );
    assert!(!compare_prepared_projection_inputs(&configuration, &selected, None, &after).unwrap());
}

#[test]
fn dotenv_and_literal_secret_rotation_do_not_enter_nonsecret_identity() {
    let directory = source_directory();
    let configuration_directory = directory.path().join(".devcontainer");
    fs::create_dir(&configuration_directory).unwrap();
    let configuration_path = configuration_directory.join("spacesuit.yaml");
    let dotenv_path = directory.path().join("project.env");
    let mut value = project_value();
    value["environment"] = json!({"include": ["project.env"]});
    value["authentication"] = json!({"hosts": {"github.com": {"token": "0"}}});
    fs::write(&configuration_path, serde_json::to_vec(&value).unwrap()).unwrap();
    fs::write(&dotenv_path, b"DOTENV_TOKEN=0\n").unwrap();
    let first_configuration = ConfigurationDocument::from_path(&configuration_path).unwrap();
    let selected = prepared(
        &first_configuration,
        directory.path(),
        &mut DocumentSecrets(&first_configuration),
    );
    let before = capture_current_projection_inputs(
        &first_configuration,
        directory.path(),
        &mut DocumentSecrets(&first_configuration),
    )
    .unwrap();
    assert!(
        compare_prepared_projection_inputs(&first_configuration, &selected, None, &before).unwrap()
    );

    value["authentication"]["hosts"]["github.com"]["token"] = json!("1");
    fs::write(&configuration_path, serde_json::to_vec(&value).unwrap()).unwrap();
    fs::write(&dotenv_path, b"DOTENV_TOKEN=1\n").unwrap();
    let second_configuration = ConfigurationDocument::from_path(&configuration_path).unwrap();
    let after = capture_current_projection_inputs(
        &second_configuration,
        directory.path(),
        &mut DocumentSecrets(&second_configuration),
    )
    .unwrap();
    assert_eq!(
        before.nonsecret_input_fingerprint,
        after.nonsecret_input_fingerprint
    );
    let old_values_under_current_selection =
        current_projection_inputs_from_prepared(&second_configuration, &selected, None).unwrap();
    assert_eq!(
        before.nonsecret_input_fingerprint,
        old_values_under_current_selection.nonsecret_input_fingerprint
    );
    assert!(before.matches(&old_values_under_current_selection).unwrap());
    assert!(
        !compare_prepared_projection_inputs(&second_configuration, &selected, None, &after)
            .unwrap()
    );
    let updated = prepared(
        &second_configuration,
        directory.path(),
        &mut DocumentSecrets(&second_configuration),
    );
    assert!(
        compare_prepared_projection_inputs(&second_configuration, &updated, None, &after).unwrap()
    );
}

#[test]
fn valid_private_digest_mismatch_returns_changed() {
    let directory = source_directory();
    fs::write(directory.path().join("private.txt"), b"private-value").unwrap();
    let mut value = project_value();
    value["seed"] = json!({"files": [{
        "source": "private.txt", "target": "/workspace/private.txt"
    }]});
    let configuration = document(&value);
    let selected = prepared(&configuration, directory.path(), &mut NoManager);

    let mut current =
        capture_current_projection_inputs(&configuration, directory.path(), &mut NoManager)
            .unwrap();
    let mut changed = current.private_input_digest.expose(<[u8]>::to_vec);
    changed[0] ^= 1;
    current.private_input_digest = SecretBytes::new(changed).unwrap();
    current.validate().unwrap();
    assert!(
        !compare_prepared_projection_inputs(&configuration, &selected, None, &current).unwrap()
    );
}

#[test]
fn copied_authentication_compares_bytes_even_when_source_version_is_unchanged() {
    let directory = source_directory();
    let source = directory.path().join("auth.json");
    fs::write(&source, b"authentication-a").unwrap();
    let mut value = project_value();
    value["authentication"] = json!({"codex": {
        "file": source.to_string_lossy(), "mode": "copy"
    }});
    let configuration = document(&value);
    let selected = prepared(&configuration, directory.path(), &mut NoManager);
    let intent = manifest(&configuration).into_authentication().unwrap();
    let authentication = match capture_authentication(intent, None) {
        AuthenticationCapture::Available(snapshot) => snapshot,
        AuthenticationCapture::Unavailable(decision) => panic!("fixture unavailable: {decision:?}"),
    };
    let current =
        capture_current_projection_inputs(&configuration, directory.path(), &mut NoManager)
            .unwrap();
    assert!(
        compare_prepared_projection_inputs(
            &configuration,
            &selected,
            Some(&authentication),
            &current
        )
        .unwrap()
    );

    let mut changed = authentication.clone();
    changed.secret = SecretBytes::new(b"authentication-b".to_vec()).unwrap();
    changed.integrity_digest = Digest::of_bytes(b"authentication-b");
    assert_eq!(authentication.source_version(), changed.source_version());
    let original_identity =
        current_projection_inputs_from_prepared(&configuration, &selected, Some(&authentication))
            .unwrap();
    let changed_identity =
        current_projection_inputs_from_prepared(&configuration, &selected, Some(&changed)).unwrap();
    assert_eq!(
        original_identity.nonsecret_input_fingerprint,
        changed_identity.nonsecret_input_fingerprint
    );
    assert!(
        !compare_prepared_projection_inputs(&configuration, &selected, Some(&changed), &current)
            .unwrap()
    );
}

#[test]
fn optional_source_addition_and_removal_change_private_membership() {
    let directory = source_directory();
    let source = directory.path().join("optional.txt");
    let mut value = project_value();
    value["seed"] = json!({"files": [{
        "source": "optional.txt", "target": "/workspace/optional.txt", "required": false
    }]});
    let configuration = document(&value);
    let absent = prepared(&configuration, directory.path(), &mut NoManager);
    let missing =
        capture_current_projection_inputs(&configuration, directory.path(), &mut NoManager)
            .unwrap();
    assert!(compare_prepared_projection_inputs(&configuration, &absent, None, &missing).unwrap());

    fs::write(&source, b"optional-private-value").unwrap();
    let added = capture_current_projection_inputs(&configuration, directory.path(), &mut NoManager)
        .unwrap();
    assert!(!compare_prepared_projection_inputs(&configuration, &absent, None, &added).unwrap());
    let present = prepared(&configuration, directory.path(), &mut NoManager);
    fs::remove_file(&source).unwrap();
    let removed =
        capture_current_projection_inputs(&configuration, directory.path(), &mut NoManager)
            .unwrap();
    assert!(missing.matches(&removed).unwrap());
    assert!(!compare_prepared_projection_inputs(&configuration, &present, None, &removed).unwrap());

    value["seed"]["files"][0]["required"] = json!(true);
    assert!(
        capture_current_projection_inputs(&document(&value), directory.path(), &mut NoManager)
            .is_err()
    );
}

#[test]
fn comparison_excludes_git_generated_outputs_and_deferred_secret_sources() {
    let directory = source_directory();
    let mut value: Value = serde_yaml_ng::from_str(include_str!(
        "../../../../tests/fixtures/configuration/valid/minimal.yaml"
    ))
    .unwrap();
    value["capabilities"]["hostInputs"] = json!({
        "enabled": true,
        "contexts": {"enabled": true, "items": [{
            "id": "excluded-git", "kind": "git-files",
            "remoteUrl": "https://example.test/owner/context.git",
            "exactRef": {"kind": "branch", "value": "main"},
            "target": {"base": "workspace", "path": "git-context"},
            "includes": ["**/*"], "excludes": [], "precedence": 1,
            "localOverlays": [], "authoritySource": "host-owner-configuration-only",
            "cacheMode": "immutable-by-commit-and-content-digest",
            "driftPolicy": "fail-closed", "refresh": "create"
        }]},
        "generated": {"enabled": true, "items": [{
            "id": "excluded-generated", "content": "{{deferred}}",
            "target": {"base": "workspace", "path": "generated.txt"},
            "permissions": "0600",
            "substitutions": [{
                "name": "deferred", "projection": "deferred-command", "required": true
            }]
        }]}
    });
    let sources = [
        (
            "generated-secret",
            json!({
                "kind": "generated",
                "generator": {"kind": "random-bytes", "length": 16, "encoding": "hex"}
            }),
        ),
        (
            "deferred-stdin",
            json!({"kind": "stdin", "bindingId": "stdin-binding"}),
        ),
        (
            "deferred-store",
            json!({"kind": "credential-store", "entryId": "stored-entry"}),
        ),
        (
            "deferred-command",
            json!({
                "kind": "command", "ownerCommandId": "owner.token-provider",
                "executionBoundary": "host-controller-only",
                "commandAuthority": "owner-configured-host-only",
                "consent": "required-at-plan-acceptance", "timeoutMilliseconds": 5000,
                "stdoutMaxBytes": 4096, "stdoutPolicy": "bounded-secret-value-only",
                "stdoutTransform": "none", "stderrPolicy": "discard-without-capture",
                "exitPolicy": "zero-only", "invocationLifecycle": "one-time"
            }),
        ),
    ];
    value["capabilities"]["credentials"] = json!({
        "enabled": true,
        "secrets": {"enabled": true, "items": sources.into_iter().map(|(id, source)| json!({
            "id": id, "source": source,
            "target": {"channel": "runtime-secret-environment", "name": id.to_uppercase().replace('-', "_")},
            "lifetime": "operation", "refresh": "never"
        })).collect::<Vec<_>>()}
    });
    let configuration = document(&value);
    let current =
        capture_current_projection_inputs(&configuration, directory.path(), &mut NoManager)
            .unwrap();
    let selected = PreparedProjectionSet {
        mounts: Vec::new(),
        environment: Vec::new(),
        files: Vec::new(),
        context_injection: Vec::new(),
        forwarded_secrets: Vec::new(),
        authentication: None,
        managed_codex_requirements: None,
    };
    assert!(compare_prepared_projection_inputs(&configuration, &selected, None, &current).unwrap());
}

#[test]
fn accepted_output_equality_ignores_capture_versions_but_checks_generated_bytes() {
    let directory = source_directory();
    let mut value = project_value();
    value["seed"] = json!({"generate": [{
        "target": "/workspace/generated.txt", "content": "accepted-output"
    }]});
    let configuration = document(&value);
    let first = prepared(&configuration, directory.path(), &mut NoManager);
    let mut second = prepared(&configuration, directory.path(), &mut NoManager);
    assert!(prepared_projection_inputs_equal(
        &first, None, &second, None
    ));
    let first_file = first
        .files
        .iter()
        .find(|file| file.target_path() == "/workspace/generated.txt")
        .unwrap();
    let second_file = second
        .files
        .iter_mut()
        .find(|file| file.target_path() == "/workspace/generated.txt")
        .unwrap();
    assert_ne!(first_file.source_version, second_file.source_version);
    second_file.content = SecretBytes::new(b"different-accepted-output".to_vec()).unwrap();
    second_file.integrity_digest = second_file.content.expose(Digest::of_bytes);
    assert!(!prepared_projection_inputs_equal(
        &first, None, &second, None
    ));

    // Ordinary comparison does not regenerate a configuration-derived output;
    // selected-versus-applied accepted definitions must use the full helper.
    let current =
        capture_current_projection_inputs(&configuration, directory.path(), &mut NoManager)
            .unwrap();
    assert!(compare_prepared_projection_inputs(&configuration, &second, None, &current).unwrap());
}
