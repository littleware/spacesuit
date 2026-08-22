use std::sync::LazyLock;

use jsonschema::Validator;
use serde::Serialize;
use serde_json::{Value, json};

use super::WorkspaceError;

pub const PUBLIC_SCHEMA: &str =
    include_str!("../../../../schemas/workspace-managed-state.schema.json");

static BUNDLE: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(PUBLIC_SCHEMA).expect("embedded workspace schema must be JSON")
});
static ROOT: LazyLock<Validator> = LazyLock::new(|| {
    jsonschema::validator_for(&BUNDLE).expect("embedded workspace schema must compile")
});

fn validator_for_definition(definition: &str) -> Validator {
    let schema = json!({
        "$schema": BUNDLE["$schema"].clone(),
        "$ref": format!("#/$defs/{definition}"),
        "$defs": BUNDLE["$defs"].clone(),
    });
    jsonschema::validator_for(&schema).expect("embedded workspace schema must compile")
}

pub(crate) fn validate_root(value: &Value) -> Result<(), WorkspaceError> {
    if ROOT.is_valid(value) {
        Ok(())
    } else {
        Err(WorkspaceError::source(
            "/workspace",
            "workspace value does not match the frozen interface",
        ))
    }
}

pub(crate) fn validate<T: Serialize>(
    definition: &'static str,
    value: &T,
) -> Result<(), WorkspaceError> {
    let value = serde_json::to_value(value).map_err(|_| {
        WorkspaceError::storage("/workspace", "workspace contract could not be serialized")
    })?;
    if validator_for_definition(definition).is_valid(&value) {
        Ok(())
    } else {
        Err(WorkspaceError::source(
            "/workspace",
            "workspace contract does not match the frozen interface",
        ))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn embedded_schema_matches_canonical_source_when_present() {
        let canonical = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../spec/system/interfaces/workspace/schema.json");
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
}
