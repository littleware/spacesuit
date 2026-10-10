//! Native configuration capture and installed-artifact transfer only.
use super::CommandError;
use serde::Deserialize;
use spacesuit_collaboration_protocol::{
    self as wire,
    payload::{BUNDLE_NAME, Bundle, MAX_BUNDLE_BYTES},
};
use spacesuit_core::{
    configuration::ConfigurationDocument,
    host_control::{HostControlError, Id},
};
use spacesuit_provider_docker::DockerRadioSystem;
use spacesuit_runtime::ControllerAdministration;
use spacesuit_runtime::{ControllerAdminRequest, ControllerAdminResponse};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Manifest {
    schema: String,
    product_version: String,
    canonical_root: PathBuf,
    files: Vec<Owned>,
    #[serde(default, rename = "userPathEntry")]
    _user_path_entry: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Owned {
    path: String,
    sha256: String,
}
fn invalid() -> HostControlError {
    HostControlError::invalid(
        "the installed collaboration payload is missing or does not match this Spacesuit release; install a complete release package",
    )
}
fn bounded_file(path: &Path, maximum: usize) -> Result<Vec<u8>, HostControlError> {
    let before = fs::symlink_metadata(path).map_err(|_| invalid())?;
    if !before.is_file() || before.file_type().is_symlink() || before.len() > maximum as u64 {
        return Err(invalid());
    }
    let file = fs::File::open(path).map_err(|_| invalid())?;
    let after = file.metadata().map_err(|_| invalid())?;
    if !after.is_file() || after.len() != before.len() {
        return Err(invalid());
    }
    let mut bytes = Vec::new();
    file.take(maximum as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| invalid())?;
    if bytes.len() as u64 != before.len() {
        return Err(invalid());
    }
    Ok(bytes)
}
fn installed_bundle(executable: &Path) -> Result<Bundle, HostControlError> {
    let binary = fs::canonicalize(executable).map_err(|_| invalid())?;
    let root = binary
        .parent()
        .filter(|p| p.file_name().is_some_and(|v| v == "bin"))
        .and_then(Path::parent)
        .ok_or_else(invalid)?;
    let manifest: Manifest = serde_json::from_slice(&bounded_file(
        &root.join("install-manifest.json"),
        32 * 1024,
    )?)
    .map_err(|_| invalid())?;
    if !matches!(
        manifest.schema.as_str(),
        "spacesuit.windows-installation/v1" | "spacesuit.macos-installation/v1"
    ) || manifest.product_version != env!("CARGO_PKG_VERSION")
        || manifest.canonical_root != root
        || manifest.files.len() > 8
    {
        return Err(invalid());
    }
    let bundle_path = root.join("share").join(BUNDLE_NAME);
    for directory in [root.join("bin"), root.join("share")] {
        let metadata = fs::symlink_metadata(directory).map_err(|_| invalid())?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return Err(invalid());
        }
    }
    let bytes = bounded_file(&bundle_path, MAX_BUNDLE_BYTES)?;
    let relative_binary = format!(
        "bin/{}",
        binary
            .file_name()
            .and_then(|v| v.to_str())
            .ok_or_else(invalid)?
    );
    for (path, digest) in [
        (format!("share/{BUNDLE_NAME}"), wire::digest(&bytes)),
        (
            relative_binary,
            wire::digest(&bounded_file(&binary, 128 * 1024 * 1024)?),
        ),
    ] {
        let records = manifest
            .files
            .iter()
            .filter(|r| r.path == path)
            .collect::<Vec<_>>();
        if records.len() != 1 || records[0].sha256 != digest {
            return Err(invalid());
        }
    }
    let bundle: Bundle = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
    bundle.validate().map_err(|_| invalid())?;
    Ok(bundle)
}

pub(super) fn configure(
    system: &DockerRadioSystem,
    document: &ConfigurationDocument,
) -> Result<(), CommandError> {
    let configuration = document.collaboration();
    let bundle = if configuration.enabled {
        Some(Box::new(installed_bundle(
            &std::env::current_exe().map_err(|_| invalid())?,
        )?))
    } else {
        None
    };
    match system.controller_admin(&ControllerAdminRequest::ConfigureCollaboration {
        project_id: Id::new(document.project_id())?,
        configuration_digest: document.configuration_digest().clone(),
        configuration: configuration.clone(),
        bundle,
    })? {
        ControllerAdminResponse::CollaborationConfigured {
            enabled,
            generation,
            cleanup_pending,
            ..
        } if enabled == configuration.enabled && (!enabled || generation > 0) => {
            if cleanup_pending > 0 {
                eprintln!(
                    "Collaboration configuration saved; {cleanup_pending} environment deployment or cleanup operation(s) are still pending."
                );
            }
            Ok(())
        }
        _ => Err(HostControlError::backend_rejected(
            "collaboration configuration or deployment did not complete",
        )
        .into()),
    }
}
