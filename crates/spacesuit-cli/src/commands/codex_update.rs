use std::{io::Read, time::Duration};

use spacesuit_core::configuration::Digest;
use spacesuit_provider_docker::DockerHostArchitecture;
pub(crate) use spacesuit_provider_docker::{
    CodexUpdateCheckError, OfficialCodexRelease, is_codex_release_newer as is_newer,
};

const RELEASE_API: &str = "https://api.github.com/repos/openai/codex/releases/latest";
const MAXIMUM_RELEASE_BYTES: u64 = 1024 * 1024;
const MAXIMUM_PACKAGE_BYTES: usize = 256 * 1024 * 1024;

pub(crate) fn latest(
    architecture: DockerHostArchitecture,
) -> Result<OfficialCodexRelease, CodexUpdateCheckError> {
    let agent = release_agent();
    let mut response = agent
        .get(RELEASE_API)
        .header("Accept", "application/vnd.github+json")
        .header(
            "User-Agent",
            concat!("spacesuit/", env!("CARGO_PKG_VERSION")),
        )
        .call()
        .map_err(|_| CodexUpdateCheckError::Unavailable)?;
    if response.status().as_u16() != 200 {
        return Err(CodexUpdateCheckError::Unavailable);
    }
    let release = response
        .body_mut()
        .with_config()
        .limit(MAXIMUM_RELEASE_BYTES)
        .read_to_vec()
        .map_err(|_| CodexUpdateCheckError::Invalid)?;
    OfficialCodexRelease::from_metadata(&release, architecture)
}

pub(crate) fn download(release: &OfficialCodexRelease) -> Result<Vec<u8>, CodexUpdateCheckError> {
    let agent = release_agent();
    let mut response = agent
        .get(&release.package_url())
        .header("Accept", "application/octet-stream")
        .header(
            "User-Agent",
            concat!("spacesuit/", env!("CARGO_PKG_VERSION")),
        )
        .call()
        .map_err(|_| CodexUpdateCheckError::Unavailable)?;
    if response.status().as_u16() != 200
        || response
            .headers()
            .get("content-length")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse::<usize>().ok())
            .is_some_and(|length| length > MAXIMUM_PACKAGE_BYTES)
    {
        return Err(CodexUpdateCheckError::Unavailable);
    }

    let mut reader = response.body_mut().as_reader();
    let mut archive = Vec::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = reader
            .read(&mut buffer)
            .map_err(|_| CodexUpdateCheckError::Unavailable)?;
        if count == 0 {
            break;
        }
        if archive.len().saturating_add(count) > MAXIMUM_PACKAGE_BYTES {
            return Err(CodexUpdateCheckError::Invalid);
        }
        archive.extend_from_slice(&buffer[..count]);
    }
    if archive.is_empty() || Digest::of_bytes(&archive) != release.package_digest {
        return Err(CodexUpdateCheckError::Invalid);
    }
    Ok(archive)
}

fn release_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(120)))
        .max_redirects(5)
        .http_status_as_error(false)
        .build()
        .into()
}
