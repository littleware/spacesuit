use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};

use serde_json::json;

use crate::configuration::{ConfigurationDocument, Digest, ResolvedPlan};

use super::{EnvironmentError, EnvironmentInstanceId, ResourceLimits};

/// Prevent a credential-bearing project configuration from entering a Docker
/// build context. Dockerfile-specific ignore rules take precedence over the
/// context's ordinary `.dockerignore`, matching BuildKit behavior.
pub fn protect_project_configuration_from_build_context(
    project_root: &Path,
    context_root: &Path,
    dockerfile: &Path,
) -> Result<(), EnvironmentError> {
    let configuration_path = project_root.join(".devcontainer/spacesuit.yaml");
    let Ok(relative_configuration) = configuration_path.strip_prefix(context_root) else {
        return Ok(());
    };
    let relative_configuration = relative_configuration
        .to_str()
        .map(|value| value.replace('\\', "/"))
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            EnvironmentError::build(
                "/container/compose_build",
                "the project configuration path cannot be represented safely",
            )
        })?;
    let mut dockerfile_ignore_name = OsString::from(dockerfile.as_os_str());
    dockerfile_ignore_name.push(".dockerignore");
    let dockerfile_ignore = PathBuf::from(dockerfile_ignore_name);
    let ignore_path = if dockerfile_ignore.is_file() {
        dockerfile_ignore
    } else {
        context_root.join(".dockerignore")
    };
    let metadata = fs::symlink_metadata(&ignore_path).map_err(|_| {
        EnvironmentError::build(
            "/container/compose_build",
            "a build context containing .devcontainer/spacesuit.yaml requires an effective Docker ignore file",
        )
    })?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(EnvironmentError::build(
            "/container/compose_build",
            "the effective Docker ignore file must be a regular file",
        ));
    }
    let ignore = fs::read_to_string(ignore_path).map_err(|_| {
        EnvironmentError::build(
            "/container/compose_build",
            "a build context containing .devcontainer/spacesuit.yaml requires an effective Docker ignore file",
        )
    })?;
    let required = format!("/{relative_configuration}");
    let last_rule = ignore
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty() && !line.starts_with('#'));
    if last_rule == Some(required.as_str()) {
        Ok(())
    } else {
        Err(EnvironmentError::build(
            "/container/compose_build",
            "the effective Docker ignore file must end with the exact project-configuration exclusion",
        ))
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PreparedEnvironment {
    instance_id: EnvironmentInstanceId,
    environment_id: String,
    runtime_user: String,
    resources: Option<ResourceLimits>,
}

impl PreparedEnvironment {
    #[must_use]
    pub fn instance_id(&self) -> &EnvironmentInstanceId {
        &self.instance_id
    }

    #[must_use]
    pub fn environment_id(&self) -> &str {
        &self.environment_id
    }

    #[must_use]
    pub fn runtime_user(&self) -> &str {
        &self.runtime_user
    }

    #[must_use]
    pub const fn resources(&self) -> Option<&ResourceLimits> {
        self.resources.as_ref()
    }
}

pub fn prepare_environment(
    configuration: &ConfigurationDocument,
    resolved_plan: &ResolvedPlan,
) -> Result<PreparedEnvironment, EnvironmentError> {
    prepare_environment_instance(
        configuration,
        resolved_plan,
        &EnvironmentInstanceId::default(),
    )
}

pub fn prepare_environment_instance(
    configuration: &ConfigurationDocument,
    resolved_plan: &ResolvedPlan,
    instance_id: &EnvironmentInstanceId,
) -> Result<PreparedEnvironment, EnvironmentError> {
    if !resolved_plan.binds_configuration(configuration) {
        return Err(EnvironmentError::resource(
            "/resolvedPlan",
            "resolved plan is bound to a different configuration",
        ));
    }
    PreparedEnvironment::from_configuration(configuration, instance_id)
}

impl PreparedEnvironment {
    /// Map the already validated configuration at the lifecycle owner. A remote
    /// launch consumes captured inputs; it does not repeat host discovery.
    pub fn from_configuration(
        configuration: &ConfigurationDocument,
        instance_id: &EnvironmentInstanceId,
    ) -> Result<Self, EnvironmentError> {
        let runtime_user = configuration
            .resolved_value()
            .pointer("/environment/runtime/user")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| {
                EnvironmentError::resource(
                    "/environment/runtime/user",
                    "validated configuration has no runtime user",
                )
            })?;
        if runtime_user.is_empty()
            || runtime_user.len() > 256
            || runtime_user.chars().any(char::is_control)
            || runtime_user.contains(['/', '\\', ':'])
        {
            return Err(EnvironmentError::resource(
                "/environment/runtime/user",
                "runtime user is not a portable Linux account name",
            ));
        }
        let resources = configuration
            .resolved_value()
            .pointer("/environment/runtime/resources")
            .cloned()
            .map(serde_json::from_value)
            .transpose()
            .map_err(|_| {
                EnvironmentError::resource(
                    "/environment/runtime/resources",
                    "validated runtime resources could not be decoded",
                )
            })?;
        let environment_id = derive_environment_id(configuration.project_id(), instance_id)?;
        Ok(PreparedEnvironment {
            instance_id: instance_id.clone(),
            environment_id,
            runtime_user: runtime_user.to_owned(),
            resources,
        })
    }
}

/// Derive the stable environment identity shared by local launch and remote
/// creation admission. The instance identifier is user-facing input; this
/// digest-bound value is the only environment identity accepted downstream.
pub fn derive_environment_id(
    project_id: &str,
    instance_id: &EnvironmentInstanceId,
) -> Result<String, EnvironmentError> {
    derived_id(
        "env",
        &json!({
            "project": project_id,
            "slot": instance_id,
        }),
    )
}

fn derived_id(prefix: &str, value: &serde_json::Value) -> Result<String, EnvironmentError> {
    let digest = Digest::of_json(value).map_err(|_| {
        EnvironmentError::resource(
            "/environment",
            "environment identity could not be canonicalized",
        )
    })?;
    Ok(format!("{prefix}-{}", &digest.as_str()[7..31]))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{derive_environment_id, prepare_environment, prepare_environment_instance};
    use crate::{
        configuration::{ConfigurationDocument, PLAN_SCHEMA, compile_test_plan},
        environment::{EnvironmentErrorCode, EnvironmentInstanceId},
    };

    fn example_value() -> Value {
        let schema: Value = serde_json::from_str(PLAN_SCHEMA).unwrap();
        schema["$defs"]["ConfigurationDocument"]["examples"][0].clone()
    }

    fn document(value: &Value) -> ConfigurationDocument {
        ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(value).unwrap()).unwrap()
    }

    #[test]
    fn project_environment_has_the_configured_runtime() {
        let configuration = document(&example_value());
        let resolved = compile_test_plan(&configuration);
        let prepared = prepare_environment(&configuration, &resolved).unwrap();
        assert_eq!(prepared.runtime_user(), "developer");
        assert!(prepared.resources().is_some());
    }

    #[test]
    fn configuration_changes_reuse_the_default_environment_identity() {
        let first_value = example_value();
        let mut second_value = first_value.clone();
        second_value["environment"]["runtime"]["resources"]["cpuMilli"] = json!(3000);
        let first_configuration = document(&first_value);
        let second_configuration = document(&second_value);
        let first = prepare_environment(
            &first_configuration,
            &compile_test_plan(&first_configuration),
        )
        .unwrap();
        let second = prepare_environment(
            &second_configuration,
            &compile_test_plan(&second_configuration),
        )
        .unwrap();
        assert_eq!(first.environment_id(), second.environment_id());
    }

    #[test]
    fn distinct_projects_receive_distinct_environment_identities() {
        let first_value = example_value();
        let mut second_value = first_value.clone();
        second_value["project"]["id"] = json!("another-project");
        let first_configuration = document(&first_value);
        let second_configuration = document(&second_value);
        let first = prepare_environment(
            &first_configuration,
            &compile_test_plan(&first_configuration),
        )
        .unwrap();
        let second = prepare_environment(
            &second_configuration,
            &compile_test_plan(&second_configuration),
        )
        .unwrap();
        assert_ne!(first.environment_id(), second.environment_id());
    }

    #[test]
    fn omitted_instance_selects_the_literal_default_identity() {
        let configuration = document(&example_value());
        let resolved = compile_test_plan(&configuration);
        let implicit = prepare_environment(&configuration, &resolved).unwrap();
        let explicit = prepare_environment_instance(
            &configuration,
            &resolved,
            &EnvironmentInstanceId::new("default").unwrap(),
        )
        .unwrap();
        assert_eq!(implicit, explicit);
        assert!(implicit.instance_id().is_default());
    }

    #[test]
    fn two_instances_of_one_project_have_distinct_stable_identities() {
        let configuration = document(&example_value());
        let resolved = compile_test_plan(&configuration);
        let first_instance = EnvironmentInstanceId::new("review-a").unwrap();
        let second_instance = EnvironmentInstanceId::new("review-b").unwrap();
        let first =
            prepare_environment_instance(&configuration, &resolved, &first_instance).unwrap();
        let second =
            prepare_environment_instance(&configuration, &resolved, &second_instance).unwrap();
        assert_ne!(first.environment_id(), second.environment_id());
        assert_eq!(first.instance_id(), &first_instance);
        assert_eq!(second.instance_id(), &second_instance);
        assert_eq!(
            derive_environment_id(configuration.project_id(), &first_instance).unwrap(),
            first.environment_id()
        );
        assert_eq!(
            first,
            prepare_environment_instance(&configuration, &resolved, &first_instance).unwrap()
        );
    }

    #[test]
    fn configuration_and_resolved_plan_cannot_be_mixed() {
        let first = document(&example_value());
        let resolved = compile_test_plan(&first);
        let mut second_value = example_value();
        second_value["project"]["id"] = json!("other-project");
        let second = document(&second_value);
        let error = prepare_environment(&second, &resolved).unwrap_err();
        assert_eq!(error.code, EnvironmentErrorCode::ResourceUnsupported);
    }
}
