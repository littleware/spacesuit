//! TC-CON-RADIO-004: default-off and bounded closed configuration.
use spacesuit_collaboration_protocol::{Configuration, Error, communication::MAX_TEXT};

#[test]
fn configuration_requires_explicit_enable_and_closed_fields() {
    let configuration: Configuration = serde_json::from_str("{}").unwrap();
    assert!(!configuration.enabled);
    assert!(configuration.instructions.is_empty());
    let enabled: Configuration =
        serde_json::from_str(r#"{"enabled":true,"instructions":"Discuss this project only."}"#)
            .unwrap();
    assert!(enabled.enabled);
    enabled.validate().unwrap();
    assert!(
        serde_json::from_str::<Configuration>(r#"{"enabled":true,"cross_project":true}"#).is_err()
    );
}
#[test]
fn instructions_are_bounded_by_bytes_and_reject_nul() {
    let mut configuration = Configuration {
        enabled: true,
        instructions: "é".repeat(MAX_TEXT / 2),
    };
    configuration.validate().unwrap();
    configuration.instructions.push('é');
    assert_eq!(configuration.validate(), Err(Error::Limit));
    configuration.instructions = "x\0y".into();
    assert_eq!(configuration.validate(), Err(Error::Limit));
}
