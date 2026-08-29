use std::sync::LazyLock;

use jsonschema::Validator;
use serde::Serialize;
use serde_json::{Value, json};

use super::EnvironmentError;

pub const PUBLIC_SCHEMA: &str =
    include_str!("../../../../schemas/environment-definition.schema.json");

static BUNDLE: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(PUBLIC_SCHEMA).expect("embedded environment schema must be JSON")
});
static ROOT: LazyLock<Validator> = LazyLock::new(|| {
    jsonschema::validator_for(&BUNDLE).expect("embedded environment schema must compile")
});

fn validator_for_definition(definition: &str) -> Validator {
    let schema = json!({
        "$schema": BUNDLE["$schema"].clone(),
        "$ref": format!("#/$defs/{definition}"),
        "$defs": BUNDLE["$defs"].clone(),
    });
    jsonschema::validator_for(&schema).expect("embedded environment schema must compile")
}

pub(crate) fn validate_root(value: &Value) -> Result<(), EnvironmentError> {
    if ROOT.is_valid(value) {
        Ok(())
    } else {
        Err(EnvironmentError::resource(
            "/environment",
            "environment value does not match the frozen interface",
        ))
    }
}

pub(crate) fn validate<T: Serialize>(
    definition: &'static str,
    value: &T,
) -> Result<(), EnvironmentError> {
    let value = serde_json::to_value(value).map_err(|_| {
        EnvironmentError::resource(
            "/environment",
            "environment contract could not be serialized",
        )
    })?;
    let validator = validator_for_definition(definition);
    if validator.is_valid(&value) {
        Ok(())
    } else {
        Err(EnvironmentError::resource(
            "/environment",
            "environment contract does not match the frozen interface",
        ))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn embedded_schema_matches_canonical_source_when_present() {
        let canonical = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../spec/system/interfaces/environment/schema.json");
        if !canonical.is_file() {
            return;
        }
        assert_eq!(
            std::fs::read_to_string(canonical)
                .unwrap()
                .replace("\r\n", "\n")
                .trim_end(),
            super::PUBLIC_SCHEMA.trim_end()
        );
    }

    #[test]
    fn maintained_base_source_is_pinned_multi_architecture_and_admission_closed() {
        let source = include_str!("../../../../images/base/Dockerfile");
        let final_stage = source
            .lines()
            .rfind(|line| line.starts_with("FROM "))
            .unwrap();
        assert!(final_stage.starts_with("FROM debian:13-slim@sha256:"));
        assert!(source.lines().any(|line| {
            line.starts_with("FROM rust:1.94.0-slim-bookworm@sha256:")
                && line.ends_with(" AS helper-builder")
        }));
        assert!(source.contains("TARGETARCH"));
        assert!(source.contains("amd64"));
        assert!(source.contains("arm64"));
        assert!(source.contains("ARG CODEX_RELEASE=latest"));
        assert!(source.contains("openai/codex/releases/${CODEX_RELEASE}"));
        assert!(source.contains(".digest | strings | select(test(\"^sha256:"));
        assert!(source.contains("CMD [\"/usr/local/bin/spacesuit-admission-supervisor\"]"));
        assert!(source.contains("/usr/local/bin/spacesuit-codex-commit-attribution-hook"));
        assert!(!source.contains("FROM --platform="));
    }
}
