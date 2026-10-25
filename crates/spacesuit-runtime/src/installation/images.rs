//! Anonymous registry inspection through the native Docker CLI already required
//! by the supported local k3d cell. No image build, pull, or daemon effect.
use super::*;
use spacesuit_core::process::{
    CancellationToken, NativeCommand, NativeProcessTermination, SupervisedTermination,
    SupervisionLimits,
};
use std::{fs, time::Duration};

pub(super) struct Registry {
    directory: PathBuf,
}

impl Registry {
    pub(super) fn open() -> Result<Self, HostControlError> {
        let directory = std::env::temp_dir().join(unique_id("spacesuit-registry")?.as_str());
        fs::create_dir(&directory).map_err(|_| {
            HostControlError::backend_rejected("anonymous registry settings could not be created")
        })?;
        Ok(Self { directory })
    }

    pub(super) fn resolve(
        &self,
        reference: &str,
        architecture: TargetArchitecture,
    ) -> Result<ImagePin, HostControlError> {
        // This check also keeps invalid references and option syntax out of the
        // native command. The registry result supplies the immutable digest.
        if reference.is_empty()
            || reference.len() > 512
            || !reference.as_bytes()[0].is_ascii_alphanumeric()
            || !reference.bytes().all(|byte| {
                byte.is_ascii_alphanumeric()
                    || matches!(byte, b'.' | b'_' | b':' | b'/' | b'-' | b'@')
            })
        {
            return Err(unavailable(reference, architecture));
        }
        let mut command = NativeCommand::new("docker")?
            .arg("--config")
            .arg(self.directory.as_os_str())
            .args(["manifest", "inspect", "--verbose", reference]);
        for key in ["PATH", "PATHEXT", "SystemRoot", "WINDIR", "TEMP", "TMP"] {
            if let Some(value) = std::env::var_os(key) {
                command = command.env(key, value);
            }
        }
        let output = command
            .run_supervised(
                None,
                SupervisionLimits::new(4 * 1024 * 1024, 4 * 1024 * 1024, Duration::from_secs(60))?,
                CancellationToken::default(),
            )
            .map_err(|_| unavailable(reference, architecture))?;
        if output.termination != SupervisedTermination::Natural
            || output.process != (NativeProcessTermination::Exit { exit_code: 0 })
        {
            return Err(unavailable(reference, architecture));
        }
        resolve_manifest(reference, architecture, &output.stdout)
    }
}

impl Drop for Registry {
    fn drop(&mut self) {
        // Only the fresh, exclusively created command-settings directory is
        // owned here. It contains no host credentials or user image cache.
        let _ = fs::remove_dir_all(&self.directory);
    }
}

fn unavailable(reference: &str, architecture: TargetArchitecture) -> HostControlError {
    HostControlError::backend_rejected(format!(
        "K8S_IMAGE_UNAVAILABLE: image {reference:?} is not anonymously available for linux/{}",
        architecture.as_str()
    ))
}

fn resolve_manifest(
    reference: &str,
    architecture: TargetArchitecture,
    bytes: &[u8],
) -> Result<ImagePin, HostControlError> {
    let value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|_| unavailable(reference, architecture))?;
    let entries = match &value {
        serde_json::Value::Array(entries) => entries.as_slice(),
        serde_json::Value::Object(_) => std::slice::from_ref(&value),
        _ => return Err(unavailable(reference, architecture)),
    };
    let mut matching = entries.iter().filter(|entry| {
        let platform = &entry["Descriptor"]["platform"];
        platform["os"] == "linux" && platform["architecture"] == architecture.as_str()
    });
    let entry = matching
        .next()
        .ok_or_else(|| unavailable(reference, architecture))?;
    if matching.next().is_some() {
        return Err(unavailable(reference, architecture));
    }
    let digest = entry["Descriptor"]["digest"]
        .as_str()
        .ok_or_else(|| unavailable(reference, architecture))?;
    Digest::try_from(digest.to_owned()).map_err(|_| unavailable(reference, architecture))?;
    let name = reference.split('@').next().unwrap();
    let name = match name.rsplit_once(':') {
        Some((name, tag)) if !tag.contains('/') => name,
        _ => name,
    };
    // A supplied digest may identify a platform index. The CLI retrieves and
    // verifies that immutable index, then reports the selected child manifest.
    ImagePin::new(format!("{name}@{digest}")).map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // TC-CON-BACKEND-KUBERNETES-001: setup freezes an available exact platform
    // before credentials or namespace effects; a tag is never a saved image.
    #[test]
    fn platform_selection_preserves_registry_ports_and_requires_one_match() {
        for architecture in [TargetArchitecture::Arm64, TargetArchitecture::Amd64] {
            let digest = Digest::of_text(architecture.as_str());
            let manifest = json!({"Descriptor": {"digest": digest,
                "platform": {"os": "linux", "architecture": architecture}}});
            let other_architecture = match architecture {
                TargetArchitecture::Arm64 => TargetArchitecture::Amd64,
                TargetArchitecture::Amd64 => TargetArchitecture::Arm64,
            };
            let other = json!({"Descriptor": {"digest": Digest::of_text("other"),
                "platform": {"os": "linux", "architecture": other_architecture}}});
            let wrong_os = json!({"Descriptor": {"digest": digest,
                "platform": {"os": "windows", "architecture": architecture}}});
            let bytes = serde_json::to_vec(&json!([other, manifest])).unwrap();
            for reference in [
                "registry.example.test:5443/spacesuit/controller:v1".into(),
                format!(
                    "registry.example.test:5443/spacesuit/controller@{}",
                    Digest::of_text("index")
                ),
            ] {
                assert_eq!(
                    resolve_manifest(&reference, architecture, &bytes)
                        .unwrap()
                        .as_str(),
                    format!("registry.example.test:5443/spacesuit/controller@{digest}")
                );
            }
            for value in [
                json!([]),
                json!([other]),
                json!([wrong_os]),
                json!([manifest, manifest]),
                json!({}),
            ] {
                assert!(
                    resolve_manifest(
                        "registry.example.test/controller",
                        architecture,
                        &serde_json::to_vec(&value).unwrap()
                    )
                    .is_err()
                );
            }
        }
    }
}
