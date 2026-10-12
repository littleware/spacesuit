use std::sync::LazyLock;

use jsonschema::Validator;
use serde_json::{Value, json};

use super::{ConfigurationError, PLAN_SCHEMA, PUBLIC_SCHEMA};

static BUNDLE: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(PLAN_SCHEMA).expect("the embedded plan schema must be JSON")
});

static PROJECT_SCHEMA: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(PUBLIC_SCHEMA).expect("the embedded project schema must be JSON")
});

static PROJECT_CONFIGURATION: LazyLock<Validator> = LazyLock::new(|| {
    jsonschema::validator_for(&PROJECT_SCHEMA)
        .expect("the embedded project configuration schema must compile")
});
static INTERNAL_CONFIGURATION: LazyLock<Validator> =
    LazyLock::new(|| validator_for_definition("ConfigurationDocument"));
static OPERATIONAL_SELECTOR: LazyLock<Validator> =
    LazyLock::new(|| validator_for_definition("OperationalSelector"));
static BACKEND_INPUT: LazyLock<Validator> =
    LazyLock::new(|| validator_for_definition("BackendCapabilityInput"));
static KUBERNETES_BACKEND: LazyLock<Validator> =
    LazyLock::new(|| validator_for_definition("KubernetesBackendConfiguration"));
static RESOLVED_PLAN: LazyLock<Validator> =
    LazyLock::new(|| validator_for_definition("ResolvedPlan"));
static PLAN_DIFF: LazyLock<Validator> = LazyLock::new(|| validator_for_definition("PlanDiff"));
static POLICY_REPORT: LazyLock<Validator> =
    LazyLock::new(|| validator_for_definition("PolicyReport"));

fn validator_for_definition(definition: &str) -> Validator {
    let schema = json!({
        "$schema": BUNDLE["$schema"].clone(),
        "$ref": format!("#/$defs/{definition}"),
        "$defs": BUNDLE["$defs"].clone(),
    });
    jsonschema::validator_for(&schema).expect("the embedded public schema must compile")
}

fn validate(validator: &Validator, value: &Value) -> Result<(), ConfigurationError> {
    let mut diagnostics: Vec<_> = validator
        .iter_errors(value)
        .take(32)
        .map(|error| {
            let path = error.instance_path().to_string();
            let path = if path.is_empty() {
                "/".to_owned()
            } else {
                path
            };
            (path, error.masked().to_string())
        })
        .collect();

    diagnostics.sort_unstable();
    if diagnostics.is_empty() {
        return Ok(());
    }

    let (path, message) = diagnostics.remove(0);
    let remainder = diagnostics.len();
    let message = if remainder == 0 {
        message
    } else {
        format!("{message} ({remainder} additional validation errors)")
    };
    Err(ConfigurationError::schema(path, message))
}

pub(crate) fn validate_configuration(value: &Value) -> Result<(), ConfigurationError> {
    validate(&PROJECT_CONFIGURATION, value)
}

pub(crate) fn validate_internal_configuration(value: &Value) -> Result<(), ConfigurationError> {
    validate(&INTERNAL_CONFIGURATION, value)
}

pub(crate) fn validate_operational_selector(value: &Value) -> Result<(), ConfigurationError> {
    validate(&OPERATIONAL_SELECTOR, value)
}

pub(crate) fn validate_backend_input(value: &Value) -> Result<(), ConfigurationError> {
    validate(&BACKEND_INPUT, value)
}

pub(super) fn validate_kubernetes_backend(value: &Value) -> Result<(), ConfigurationError> {
    validate(&KUBERNETES_BACKEND, value)
}

pub(crate) fn validate_resolved_plan(value: &Value) -> Result<(), ConfigurationError> {
    validate(&RESOLVED_PLAN, value)
}

pub(crate) fn validate_plan_diff(value: &Value) -> Result<(), ConfigurationError> {
    validate(&PLAN_DIFF, value)
}

pub(crate) fn validate_policy_report(value: &Value) -> Result<(), ConfigurationError> {
    validate(&POLICY_REPORT, value)
}
