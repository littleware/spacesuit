//! TC-CON-HOST-CONTROL-003: runtime-owned launch configuration and publication.

use serde_json::{Value, json};
use spacesuit_core::{
    configuration::{ConfigurationDocument, Digest},
    projections::configured_authentication_intent,
};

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
