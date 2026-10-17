use std::collections::BTreeSet;

use crate::configuration::Digest;
use serde::Deserialize;

use crate::operations::TargetArchitecture;

pub const IMAGE_CONTRACT_PATH: &str = "/opt/spacesuit/image-contract.json";
pub const IMAGE_CONTRACT_VERSION: u8 = 1;
pub const CODEX_RUNTIME_CONTRACT_PATH: &str =
    "/opt/spacesuit/codex-package/.spacesuit-runtime.json";
const CODEX_RUNTIME_CONTRACT_VERSION: u8 = 1;

const REQUIRED_FEATURES: [&str; 4] = ["app-server", "network-control", "radio-session", "ssh"];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InvalidImageContract;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ImageContract {
    kind: String,
    contract_version: u8,
    pub release: String,
    environment_platform: String,
    pub architecture: TargetArchitecture,
    features: BTreeSet<String>,
}

impl ImageContract {
    pub fn parse(
        bytes: &[u8],
        host_architecture: TargetArchitecture,
    ) -> Result<Self, InvalidImageContract> {
        let contract: Self = serde_json::from_slice(bytes).map_err(|_| InvalidImageContract)?;
        let release_valid = !contract.release.is_empty()
            && contract.release.len() <= 64
            && contract
                .release
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'+'));
        let features_valid = REQUIRED_FEATURES
            .iter()
            .all(|feature| contract.features.contains(*feature));
        if contract.kind == "spacesuit-image-contract"
            && contract.contract_version == IMAGE_CONTRACT_VERSION
            && contract.environment_platform == "linux"
            && contract.architecture == host_architecture
            && release_valid
            && features_valid
        {
            Ok(contract)
        } else {
            Err(InvalidImageContract)
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodexRuntimeContract {
    kind: String,
    contract_version: u8,
    pub release: String,
    pub architecture: TargetArchitecture,
    pub package_digest: Digest,
}

impl CodexRuntimeContract {
    pub fn parse(
        bytes: &[u8],
        host_architecture: TargetArchitecture,
    ) -> Result<Self, InvalidImageContract> {
        let contract: Self = serde_json::from_slice(bytes).map_err(|_| InvalidImageContract)?;
        if contract.kind == "spacesuit-codex-runtime"
            && contract.contract_version == CODEX_RUNTIME_CONTRACT_VERSION
            && contract.architecture == host_architecture
            && valid_release(&contract.release)
        {
            Ok(contract)
        } else {
            Err(InvalidImageContract)
        }
    }
}

fn valid_release(release: &str) -> bool {
    !release.is_empty()
        && release.len() <= 64
        && release
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'+'))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodexPackageManifest {
    layout_version: u8,
    version: String,
    target: String,
    variant: String,
    entrypoint: String,
    resources_dir: String,
    path_dir: String,
}

impl CodexPackageManifest {
    pub fn matches_runtime(&self, contract: &CodexRuntimeContract) -> bool {
        self.matches_release(&contract.release, contract.architecture)
    }

    fn matches_release(&self, release: &str, architecture: TargetArchitecture) -> bool {
        let expected_target = match architecture {
            TargetArchitecture::Amd64 => "x86_64-unknown-linux-musl",
            TargetArchitecture::Arm64 => "aarch64-unknown-linux-musl",
        };
        self.layout_version == 1
            && self.version == release
            && self.target == expected_target
            && self.variant == "codex"
            && self.entrypoint == "bin/codex"
            && self.resources_dir == "codex-resources"
            && self.path_dir == "codex-path"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contract_checks_behavior_version_architecture_and_required_features() {
        let bytes = br#"{
            "kind":"spacesuit-image-contract",
            "contractVersion":1,
            "release":"0.150.0",
            "environmentPlatform":"linux",
            "architecture":"amd64",
            "features":["ssh","network-control","radio-session","app-server"]
        }"#;
        let contract = ImageContract::parse(bytes, TargetArchitecture::Amd64).unwrap();
        assert_eq!(contract.release, "0.150.0");
    }

    #[test]
    fn contract_rejects_a_missing_required_behavior() {
        let bytes = br#"{
            "kind":"spacesuit-image-contract",
            "contractVersion":1,
            "release":"0.150.0",
            "environmentPlatform":"linux",
            "architecture":"amd64",
            "features":["app-server","network-control","ssh"]
        }"#;
        assert!(ImageContract::parse(bytes, TargetArchitecture::Amd64).is_err());
    }
}
