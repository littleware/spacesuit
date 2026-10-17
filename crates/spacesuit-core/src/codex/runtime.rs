//! Provider-neutral runtime and verified package identities.
use crate::{configuration::Digest, host_control::Id, operations::TargetArchitecture};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodexRuntimeIdentity {
    pub primary_container_id: Id,
    pub installed_path: String,
    pub release: String,
    pub architecture: TargetArchitecture,
    /// Official package identity from the accepted release metadata. This is
    /// deliberately not a checksum of the installed executable or its schemas.
    pub runtime_digest: Digest,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AppServerProcess {
    pub app_server_instance_id: Id,
    pub process_generation: u64,
    pub primary_container_id: Id,
    pub socket_path: String,
    pub pid: Option<u32>,
    pub running: bool,
    pub runtime_digest: Digest,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PreparedPackage {
    pub current: CodexRuntimeIdentity,
    pub release: OfficialCodexRelease,
}

impl PreparedPackage {
    pub fn requested(&self) -> CodexRuntimeIdentity {
        CodexRuntimeIdentity {
            release: self.release.release.clone(),
            runtime_digest: self.release.package_digest.clone(),
            architecture: self.release.architecture,
            ..self.current.clone()
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProcessLifetime {
    pub pid: u32,
    pub start_time: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DrainIdentity {
    pub process: AppServerProcess,
    pub listener: ProcessLifetime,
    pub proxies: Vec<ProcessLifetime>,
}

pub const MAXIMUM_PACKAGE_BYTES: usize = 256 * 1024 * 1024;
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct OfficialCodexRelease {
    pub release: String,
    pub architecture: TargetArchitecture,
    pub package_digest: Digest,
    pub package_url: String,
}

impl OfficialCodexRelease {
    pub fn valid(&self) -> bool {
        let target = match self.architecture {
            TargetArchitecture::Amd64 => "x86_64-unknown-linux-musl",
            TargetArchitecture::Arm64 => "aarch64-unknown-linux-musl",
        };
        self.release.len() <= 64
            && parse_release(&self.release).is_some_and(|(_, _, _, stable, _)| stable)
            && self
                .release
                .bytes()
                .all(|byte| byte.is_ascii_digit() || byte == b'.')
            && self.package_url
                == format!(
                    "https://github.com/openai/codex/releases/download/rust-v{}/codex-package-{target}.tar.gz",
                    self.release
                )
    }
}

pub fn is_newer(candidate: &str, current: &str) -> Option<bool> {
    Some(parse_release(candidate)? > parse_release(current)?)
}
pub fn parse_release(value: &str) -> Option<(u64, u64, u64, bool, &str)> {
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
