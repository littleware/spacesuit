use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use spacesuit_core::{configuration::Digest, host_control::HostControlError};

use crate::DockerHostArchitecture;

pub(crate) const IMAGE_CONTRACT_PATH: &str = "/opt/spacesuit/image-contract.json";
pub(crate) const IMAGE_CONTRACT_VERSION: u8 = 1;
pub(crate) const CODEX_RUNTIME_CONTRACT_PATH: &str =
    "/opt/spacesuit/codex-package/.spacesuit-runtime.json";
const CODEX_RUNTIME_CONTRACT_VERSION: u8 = 1;

const REQUIRED_FEATURES: [&str; 4] = ["app-server", "network-control", "radio-session", "ssh"];

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ImageContract {
    kind: String,
    contract_version: u8,
    pub(crate) release: String,
    environment_platform: String,
    pub(crate) architecture: DockerHostArchitecture,
    features: BTreeSet<String>,
}

impl ImageContract {
    pub(crate) fn parse(
        bytes: &[u8],
        host_architecture: DockerHostArchitecture,
    ) -> Result<Self, ()> {
        let contract: Self = serde_json::from_slice(bytes).map_err(|_| ())?;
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
            Err(())
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct CodexRuntimeContract {
    kind: String,
    contract_version: u8,
    pub(crate) release: String,
    pub(crate) architecture: DockerHostArchitecture,
    pub(crate) package_digest: Digest,
}

impl CodexRuntimeContract {
    pub(crate) fn parse(
        bytes: &[u8],
        host_architecture: DockerHostArchitecture,
    ) -> Result<Self, ()> {
        let contract: Self = serde_json::from_slice(bytes).map_err(|_| ())?;
        if contract.kind == "spacesuit-codex-runtime"
            && contract.contract_version == CODEX_RUNTIME_CONTRACT_VERSION
            && contract.architecture == host_architecture
            && valid_release(&contract.release)
        {
            Ok(contract)
        } else {
            Err(())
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
pub(crate) struct CodexPackageManifest {
    layout_version: u8,
    version: String,
    target: String,
    variant: String,
    entrypoint: String,
    resources_dir: String,
    path_dir: String,
}

impl CodexPackageManifest {
    pub(crate) fn matches_runtime(&self, contract: &CodexRuntimeContract) -> bool {
        self.matches_release(&contract.release, contract.architecture)
    }

    fn matches_release(&self, release: &str, architecture: DockerHostArchitecture) -> bool {
        let expected_target = match architecture {
            DockerHostArchitecture::Amd64 => "x86_64-unknown-linux-musl",
            DockerHostArchitecture::Arm64 => "aarch64-unknown-linux-musl",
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
        let contract = ImageContract::parse(bytes, DockerHostArchitecture::Amd64).unwrap();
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
        assert!(ImageContract::parse(bytes, DockerHostArchitecture::Amd64).is_err());
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OfficialCodexRelease {
    pub release: String,
    pub architecture: DockerHostArchitecture,
    pub package_digest: Digest,
}

#[derive(Debug)]
pub enum CodexUpdateCheckError {
    Unavailable,
    Invalid,
}

impl CodexUpdateCheckError {
    pub fn message(&self) -> &'static str {
        match self {
            Self::Unavailable => "the official Codex release channel is unavailable",
            Self::Invalid => "the official Codex release metadata or package is invalid",
        }
    }

    pub fn into_host_control(self) -> HostControlError {
        match self {
            Self::Unavailable => HostControlError::backend_failure(true),
            Self::Invalid => HostControlError::provider_contract_mismatch(),
        }
    }
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    assets: Vec<GitHubAsset>,
}

#[derive(Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    digest: String,
}

pub fn is_newer(candidate: &str, current: &str) -> Option<bool> {
    Some(parse_release(candidate)? > parse_release(current)?)
}

fn release_from_metadata(
    metadata: GitHubRelease,
    architecture: DockerHostArchitecture,
) -> Result<OfficialCodexRelease, CodexUpdateCheckError> {
    let release = metadata
        .tag_name
        .strip_prefix("rust-v")
        .filter(|release| parse_release(release).is_some())
        .ok_or(CodexUpdateCheckError::Invalid)?;
    let target = match architecture {
        DockerHostArchitecture::Amd64 => "x86_64-unknown-linux-musl",
        DockerHostArchitecture::Arm64 => "aarch64-unknown-linux-musl",
    };
    let package_name = format!("codex-package-{target}.tar.gz");
    let mut matching = metadata
        .assets
        .into_iter()
        .filter(|asset| asset.name == package_name);
    let asset = matching.next().ok_or(CodexUpdateCheckError::Invalid)?;
    if matching.next().is_some()
        || asset.browser_download_url
            != format!(
                "https://github.com/openai/codex/releases/download/{}/{package_name}",
                metadata.tag_name
            )
    {
        return Err(CodexUpdateCheckError::Invalid);
    }
    let package_digest =
        Digest::try_from(asset.digest).map_err(|_| CodexUpdateCheckError::Invalid)?;
    Ok(OfficialCodexRelease {
        release: release.to_owned(),
        architecture,
        package_digest,
    })
}

fn parse_release(value: &str) -> Option<(u64, u64, u64, bool, &str)> {
    let (numbers, suffix) = value
        .split_once(['-', '+'])
        .map_or((value, ""), |(numbers, suffix)| (numbers, suffix));
    let mut parts = numbers.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some()
        || (!suffix.is_empty()
            && !suffix
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-')))
    {
        return None;
    }
    Some((major, minor, patch, suffix.is_empty(), suffix))
}

impl OfficialCodexRelease {
    pub fn from_metadata(
        bytes: &[u8],
        architecture: DockerHostArchitecture,
    ) -> Result<Self, CodexUpdateCheckError> {
        if bytes.len() > 1024 * 1024 {
            return Err(CodexUpdateCheckError::Invalid);
        }
        let metadata = serde_json::from_slice(bytes).map_err(|_| CodexUpdateCheckError::Invalid)?;
        let release = release_from_metadata(metadata, architecture)?;
        release.validate()?;
        Ok(release)
    }

    pub fn validate(&self) -> Result<(), CodexUpdateCheckError> {
        if self.release.len() > 64 || parse_release(&self.release).is_none() {
            return Err(CodexUpdateCheckError::Invalid);
        }
        Ok(())
    }

    pub fn package_url(&self) -> String {
        let target = match self.architecture {
            DockerHostArchitecture::Amd64 => "x86_64-unknown-linux-musl",
            DockerHostArchitecture::Arm64 => "aarch64-unknown-linux-musl",
        };
        format!(
            "https://github.com/openai/codex/releases/download/rust-v{}/codex-package-{target}.tar.gz",
            self.release
        )
    }
}

#[cfg(test)]
mod release_tests {
    use super::*;

    #[test]
    fn release_ordering_handles_stable_and_prerelease_values() {
        assert_eq!(is_newer("0.151.0", "0.150.1"), Some(true));
        assert_eq!(is_newer("0.150.1", "0.150.1"), Some(false));
        assert_eq!(is_newer("0.150.1", "0.150.1-alpha.1"), Some(true));
        assert_eq!(is_newer("latest", "0.150.1"), None);
    }

    #[test]
    fn release_metadata_selects_one_exact_platform_package() {
        let metadata = GitHubRelease {
            tag_name: "rust-v0.150.1".to_owned(),
            assets: vec![GitHubAsset {
                name: "codex-package-x86_64-unknown-linux-musl.tar.gz".to_owned(),
                browser_download_url: "https://github.com/openai/codex/releases/download/rust-v0.150.1/codex-package-x86_64-unknown-linux-musl.tar.gz".to_owned(),
                digest: format!("sha256:{}", "a".repeat(64)),
            }],
        };
        let release = release_from_metadata(metadata, DockerHostArchitecture::Amd64).unwrap();
        assert_eq!(release.release, "0.150.1");
    }
}
