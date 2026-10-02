use std::{io::Read, time::Duration};

use crate::{
    CodexRuntimeIdentity, CodexUpdateRequest, DockerFoundationProvider, DockerFoundationRequest,
    DockerFoundationResponse, DockerHostArchitecture, DockerResourceSet, FoundationRejectionCode,
};
use serde::{Deserialize, Serialize};
use spacesuit_core::{
    backend::{ProviderResponse, ProviderStatus},
    configuration::Digest,
    host_control::HostControlError,
};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexUpdateResult {
    pub disposition: CodexUpdateDisposition,
    pub previous_release: String,
    pub release: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum CodexUpdateDisposition {
    Current,
    Updated,
    Deferred,
}

/// Preparation does not replace files or stop a running process.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) enum PreparedCodexUpdate {
    Retained {
        current: CodexRuntimeIdentity,
        result: CodexUpdateResult,
    },
    Package {
        current: CodexRuntimeIdentity,
        release: OfficialCodexRelease,
        explicit: bool,
    },
}

impl CodexUpdateResult {
    pub fn retained(current: &CodexRuntimeIdentity, reason: Option<String>) -> Self {
        Self {
            disposition: if reason.is_some() {
                CodexUpdateDisposition::Deferred
            } else {
                CodexUpdateDisposition::Current
            },
            previous_release: current.release.clone(),
            release: current.release.clone(),
            reason,
        }
    }
}

/// Shared official-release selection for runtime and native strong-mode launch.
pub(crate) fn prepare(
    provider: &mut DockerFoundationProvider,
    resources: &DockerResourceSet,
    current: &CodexRuntimeIdentity,
    explicit: bool,
) -> Result<PreparedCodexUpdate, HostControlError> {
    let retained = |reason| PreparedCodexUpdate::Retained {
        current: current.clone(),
        result: CodexUpdateResult::retained(current, reason),
    };
    let latest = match latest(current.architecture) {
        Ok(latest) => latest,
        Err(error) if !explicit => return Ok(retained(Some(error.message().to_owned()))),
        Err(error) => return Err(error.into_host_control()),
    };
    let Some(is_newer) = is_newer(&latest.release, &current.release) else {
        return if explicit {
            Err(HostControlError::provider_contract_mismatch())
        } else {
            Ok(retained(Some(
                "the active Codex release cannot be compared safely".to_owned(),
            )))
        };
    };
    if !is_newer {
        return Ok(retained(None));
    }
    if !provider
        .codex_runtime_is_quiescent(resources)
        .map_err(crate::lifecycle::effect_failure)?
    {
        return Ok(retained(Some(
            "the environment has active Codex work".to_owned(),
        )));
    }
    Ok(PreparedCodexUpdate::Package {
        current: current.clone(),
        release: latest,
        explicit,
    })
}

/// Apply the existing updater through the lifecycle owner's invocation boundary.
/// Automatic checks may defer only a proven nonmutating failure; an uncertain
/// replacement must remain an error for the owning operation to reconcile.
pub fn update_with(
    provider: &mut DockerFoundationProvider,
    resources: &DockerResourceSet,
    current: CodexRuntimeIdentity,
    explicit: bool,
    invoke: impl FnMut(
        &mut DockerFoundationProvider,
        &str,
        Digest,
        DockerFoundationRequest,
    ) -> Result<ProviderResponse<DockerFoundationResponse>, HostControlError>,
) -> Result<(CodexRuntimeIdentity, CodexUpdateResult), HostControlError> {
    let prepared = prepare(provider, resources, &current, explicit)?;
    apply_with(provider, resources, prepared, invoke)
}

/// Runtime maintenance saves this small prepared intent in its existing private
/// input record before mutation. Retries keep the exact selected package.
pub(crate) fn apply_with(
    provider: &mut DockerFoundationProvider,
    resources: &DockerResourceSet,
    prepared: PreparedCodexUpdate,
    invoke: impl FnMut(
        &mut DockerFoundationProvider,
        &str,
        Digest,
        DockerFoundationRequest,
    ) -> Result<ProviderResponse<DockerFoundationResponse>, HostControlError>,
) -> Result<(CodexRuntimeIdentity, CodexUpdateResult), HostControlError> {
    let archive = match &prepared {
        PreparedCodexUpdate::Package {
            current,
            release,
            explicit,
        } => match download(release) {
            Ok(archive) => Some(archive),
            Err(error) if !explicit => {
                return Ok((
                    current.clone(),
                    CodexUpdateResult::retained(current, Some(error.message().to_owned())),
                ));
            }
            Err(error) => return Err(error.into_host_control()),
        },
        PreparedCodexUpdate::Retained { .. } => None,
    };
    apply_prepared_with(provider, resources, prepared, archive, invoke)
}

/// A Controller-owned cached archive avoids network I/O while holding lifecycle
/// admission. Provider integrity and quiescence checks remain authoritative.
pub(crate) fn apply_prepared_with(
    provider: &mut DockerFoundationProvider,
    resources: &DockerResourceSet,
    prepared: PreparedCodexUpdate,
    archive: Option<Vec<u8>>,
    mut invoke: impl FnMut(
        &mut DockerFoundationProvider,
        &str,
        Digest,
        DockerFoundationRequest,
    ) -> Result<ProviderResponse<DockerFoundationResponse>, HostControlError>,
) -> Result<(CodexRuntimeIdentity, CodexUpdateResult), HostControlError> {
    let (current, release, explicit) = match prepared {
        PreparedCodexUpdate::Retained { current, result } => return Ok((current, result)),
        PreparedCodexUpdate::Package {
            current,
            release,
            explicit,
        } => (current, release, explicit),
    };
    let requested = CodexRuntimeIdentity {
        release: release.release.clone(),
        runtime_digest: release.package_digest.clone(),
        architecture: release.architecture,
        ..current.clone()
    };
    if provider
        .confirm_codex_runtime(resources, &requested)
        .map_err(crate::lifecycle::effect_failure)?
    {
        let result = CodexUpdateResult {
            disposition: CodexUpdateDisposition::Updated,
            previous_release: current.release,
            release: requested.release.clone(),
            reason: None,
        };
        return Ok((requested, result));
    }
    let Some(archive) = archive else {
        let result = CodexUpdateResult::retained(
            &current,
            Some("the verified package cache is unavailable; request preparation again".to_owned()),
        );
        return Ok((current, result));
    };
    let request = Box::new(CodexUpdateRequest::new(
        resources.clone(),
        current.clone(),
        release.release,
        release.architecture,
        release.package_digest,
        archive,
    )?);
    let intent = Digest::of_json(&serde_json::json!({
        "kind": "update-codex-runtime",
        "environment": resources.environment_id,
        "fromRelease": &current.release,
        "toRelease": &request.release,
        "packageDigest": &request.package_digest,
    }))
    .map_err(|_| HostControlError::provider_contract_mismatch())?;
    let kind = format!(
        "update-codex-runtime-{}",
        &request.package_digest.as_str()[7..31]
    );
    let response = invoke(
        provider,
        &kind,
        intent,
        DockerFoundationRequest::UpdateCodex(request),
    )?;
    if !explicit && let Some(reason) = deferral_reason(&response) {
        let inspection = crate::lifecycle::accept_foundation_response(invoke(
            provider,
            "inspect-image-codex",
            Digest::of_json(
                &serde_json::json!({"kind": "inspect-image-codex", "resources": resources}),
            )
            .map_err(|_| HostControlError::provider_contract_mismatch())?,
            DockerFoundationRequest::InspectCodex(resources.clone()),
        )?)?;
        if matches!(inspection.payload, DockerFoundationResponse::CodexRuntime(ref observed) if observed == &current)
        {
            let result = CodexUpdateResult::retained(&current, Some(reason.to_owned()));
            return Ok((current, result));
        }
        return Err(HostControlError::partial_state());
    }
    let updated = match crate::lifecycle::accept_foundation_response(response)?.payload {
        DockerFoundationResponse::CodexRuntime(runtime) => runtime,
        _ => return Err(HostControlError::provider_contract_mismatch()),
    };
    let result = CodexUpdateResult {
        disposition: CodexUpdateDisposition::Updated,
        previous_release: current.release,
        release: updated.release.clone(),
        reason: None,
    };
    Ok((updated, result))
}

pub fn deferral_reason(response: &ProviderResponse<DockerFoundationResponse>) -> Option<&str> {
    match (
        &response.status,
        &response.receipt_digest,
        &response.payload,
    ) {
        (ProviderStatus::Failed, None, DockerFoundationResponse::Rejected(rejection))
            if matches!(
                rejection.code,
                FoundationRejectionCode::DkrArtifactIntegrity
                    | FoundationRejectionCode::DkrProcessConflict
            ) =>
        {
            Some(&rejection.message)
        }
        _ => None,
    }
}

const RELEASE_API: &str = "https://api.github.com/repos/openai/codex/releases/latest";
const MAXIMUM_RELEASE_BYTES: u64 = 1024 * 1024;
pub(crate) const MAXIMUM_PACKAGE_BYTES: usize = 256 * 1024 * 1024;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct OfficialCodexRelease {
    pub release: String,
    pub architecture: DockerHostArchitecture,
    pub package_digest: Digest,
    package_url: String,
}

impl OfficialCodexRelease {
    pub(crate) fn valid(&self) -> bool {
        let target = match self.architecture {
            DockerHostArchitecture::Amd64 => "x86_64-unknown-linux-musl",
            DockerHostArchitecture::Arm64 => "aarch64-unknown-linux-musl",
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

#[derive(Debug)]
pub(crate) enum CodexUpdateCheckError {
    EngineUnavailable,
    Unavailable,
    Invalid,
}

impl CodexUpdateCheckError {
    pub(crate) fn message(&self) -> &'static str {
        match self {
            Self::EngineUnavailable => {
                "the engine architecture is unavailable for package preparation"
            }
            Self::Unavailable => "the official Codex release channel is unavailable",
            Self::Invalid => "the official Codex release metadata or package is invalid",
        }
    }

    pub(crate) fn into_host_control(self) -> HostControlError {
        match self {
            Self::EngineUnavailable | Self::Unavailable => HostControlError::backend_failure(true),
            Self::Invalid => HostControlError::provider_contract_mismatch(),
        }
    }
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<GitHubAsset>,
}

#[derive(Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    digest: String,
}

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
    let release: GitHubRelease = response
        .body_mut()
        .with_config()
        .limit(MAXIMUM_RELEASE_BYTES)
        .read_json()
        .map_err(|_| CodexUpdateCheckError::Invalid)?;
    release_from_metadata(release, architecture)
}

pub(crate) fn download(release: &OfficialCodexRelease) -> Result<Vec<u8>, CodexUpdateCheckError> {
    let agent = release_agent();
    let mut response = agent
        .get(&release.package_url)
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

pub(crate) fn is_newer(candidate: &str, current: &str) -> Option<bool> {
    Some(parse_release(candidate)? > parse_release(current)?)
}

fn release_from_metadata(
    metadata: GitHubRelease,
    architecture: DockerHostArchitecture,
) -> Result<OfficialCodexRelease, CodexUpdateCheckError> {
    if metadata.draft || metadata.prerelease {
        return Err(CodexUpdateCheckError::Invalid);
    }
    let release = metadata
        .tag_name
        .strip_prefix("rust-v")
        .filter(|release| {
            parse_release(release).is_some_and(|(_, _, _, stable, _)| stable)
                && release
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || byte == b'.')
        })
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
        package_url: asset.browser_download_url,
    })
}

fn release_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(120)))
        .max_redirects(5)
        .http_status_as_error(false)
        .build()
        .into()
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

#[cfg(test)]
mod tests {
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
            draft: false,
            prerelease: false,
            assets: vec![GitHubAsset {
                name: "codex-package-x86_64-unknown-linux-musl.tar.gz".to_owned(),
                browser_download_url: "https://github.com/openai/codex/releases/download/rust-v0.150.1/codex-package-x86_64-unknown-linux-musl.tar.gz".to_owned(),
                digest: format!("sha256:{}", "a".repeat(64)),
            }],
        };
        let release = release_from_metadata(metadata, DockerHostArchitecture::Amd64).unwrap();
        assert_eq!(release.release, "0.150.1");
    }

    #[test]
    fn stable_channel_rejects_untrusted_or_ambiguous_metadata() {
        let asset = serde_json::json!({"name":"codex-package-x86_64-unknown-linux-musl.tar.gz", "browser_download_url":"https://github.com/openai/codex/releases/download/rust-v1.2.3/codex-package-x86_64-unknown-linux-musl.tar.gz", "digest":Digest::of_text("package")});
        let valid = serde_json::json!({"tag_name":"rust-v1.2.3", "draft":false, "prerelease":false, "assets":[asset.clone()]});
        let mut cases = Vec::new();
        for flag in ["draft", "prerelease"] {
            let mut value = valid.clone();
            value[flag] = true.into();
            cases.push(value);
        }
        let mut duplicate = valid.clone();
        duplicate["assets"].as_array_mut().unwrap().push(asset);
        cases.push(duplicate);
        for (field, value) in [
            (
                "browser_download_url",
                "https://example.invalid/package.tar.gz",
            ),
            ("digest", "missing"),
            ("name", "codex-package-aarch64-unknown-linux-musl.tar.gz"),
        ] {
            let mut metadata = valid.clone();
            metadata["assets"][0][field] = value.into();
            cases.push(metadata);
        }
        let mut prerelease_tag = valid;
        prerelease_tag["tag_name"] = "rust-v1.2.3-alpha.1".into();
        cases.push(prerelease_tag);
        for metadata in cases {
            assert!(
                release_from_metadata(
                    serde_json::from_value(metadata).unwrap(),
                    DockerHostArchitecture::Amd64
                )
                .is_err()
            );
        }
    }
}
