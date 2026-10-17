//! The selected project image is common to native registration on both backends.
use crate::host_control::HostControlError;
use std::{fs, path::Path};

pub fn compose_default_image_reference(project_root: &Path) -> Result<String, HostControlError> {
    let path = project_root
        .join(".devcontainer")
        .join("spacesuit.compose.yaml");
    let metadata = fs::symlink_metadata(&path).map_err(|_| {
        HostControlError::invalid("the project has no regular .devcontainer/spacesuit.compose.yaml")
    })?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(HostControlError::invalid(
            "the project has no regular .devcontainer/spacesuit.compose.yaml",
        ));
    }
    let source = fs::read_to_string(path)
        .map_err(|_| HostControlError::invalid("the project Compose service cannot be read"))?;
    let document: serde_yaml_ng::Value = serde_yaml_ng::from_str(&source)
        .map_err(|_| HostControlError::invalid("the project Compose service is invalid"))?;
    let image = document
        .get("services")
        .and_then(|value| value.get("spacesuit"))
        .and_then(|value| value.get("image"))
        .and_then(serde_yaml_ng::Value::as_str)
        .ok_or_else(|| HostControlError::invalid("the project Compose service has no image"))?;
    let reference = image
        .strip_prefix("${SPACESUIT_RESOLVED_IMAGE:-")
        .and_then(|value| value.strip_suffix('}'))
        .unwrap_or(image);
    if reference.is_empty()
        || reference.contains("${")
        || reference.chars().any(char::is_whitespace)
    {
        return Err(HostControlError::invalid(
            "the project Compose service has no concrete default image",
        ));
    }
    Ok(reference.to_owned())
}

pub fn compose_project_image_reference(project_id: &str) -> String {
    format!("spacesuit-project:{project_id}")
}
