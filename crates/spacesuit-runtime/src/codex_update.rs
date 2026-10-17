pub use spacesuit_core::codex::{
    MAXIMUM_PACKAGE_BYTES, OfficialCodexRelease, is_newer, parse_release,
};
use std::{io::Read, time::Duration};

use serde::{Deserialize, Serialize};
use spacesuit_core::{
    backend::ProviderStatus, configuration::Digest, host_control::HostControlError,
};
use spacesuit_core::{
    backend::{
        CodexUpdateRequest, ProviderResponse, RuntimeEffect, RuntimePackageActivation,
        RuntimeProvider,
    },
    codex::CodexRuntimeIdentity,
    configuration::ResolvedPlan,
    host_control::Id,
    operations::TargetArchitecture,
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

/// Apply the exact cached package selected by the lifecycle owner. The adapter
/// verifies physical quiescence and integrity; only this shared code may defer.
pub(crate) fn apply_prepared<P: RuntimeProvider + ?Sized>(
    provider: &mut P,
    resources: &P::ResourceSet,
    parent: &Id,
    plan: &ResolvedPlan,
    prepared: PreparedCodexUpdate,
    archive: Option<Vec<u8>>,
) -> Result<(CodexRuntimeIdentity, CodexUpdateResult), HostControlError> {
    use crate::runtime_control::{accept_effect_result, validate_effect_response};
    use spacesuit_core::backend::ProviderOperation;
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
    let updated = |runtime: CodexRuntimeIdentity| {
        let result = CodexUpdateResult {
            disposition: CodexUpdateDisposition::Updated,
            previous_release: current.release.clone(),
            release: runtime.release.clone(),
            reason: None,
        };
        (runtime, result)
    };
    if provider
        .confirm_runtime(resources, &requested)
        .map_err(spacesuit_core::backend::effect_failure)?
    {
        return Ok(updated(requested));
    }
    let Some(archive) = archive else {
        let result = CodexUpdateResult::retained(
            &current,
            Some("the verified package cache is unavailable; request preparation again".to_owned()),
        );
        return Ok((current, result));
    };
    let kind = format!(
        "update-codex-runtime-{}",
        &release.package_digest.as_str()[7..31]
    );
    let effect = RuntimeEffect::new(parent, &kind, plan)?;
    let request = CodexUpdateRequest::new(
        resources.clone(),
        current.clone(),
        release.release,
        release.architecture,
        release.package_digest,
        archive,
    )?;
    let response = provider
        .activate_runtime_package(&effect, request)
        .map_err(spacesuit_core::backend::effect_failure)?;
    let target = provider.target();
    if !explicit && let Some(reason) = deferral_reason(&response) {
        validate_effect_response(
            &effect,
            &target,
            resources,
            ProviderOperation::Reconcile,
            &response,
        )
        .map_err(backend_failure)?;
        let inspection = RuntimeEffect::new(parent, "inspect-image-codex", plan)?;
        let observed = provider
            .inspect_runtime(&inspection, resources.clone())
            .map_err(spacesuit_core::backend::effect_failure)?;
        let observed = accept_effect_result(
            &inspection,
            &target,
            resources,
            ProviderOperation::Inspect,
            observed,
        )
        .map_err(backend_failure)?;
        if observed != current {
            return Err(HostControlError::partial_state());
        }
        let result = CodexUpdateResult::retained(&current, Some(reason.to_owned()));
        return Ok((current, result));
    }
    let result = accept_effect_result(
        &effect,
        &target,
        resources,
        ProviderOperation::Reconcile,
        response,
    )
    .map_err(backend_failure)?;
    match result {
        RuntimePackageActivation::Active(runtime) if runtime == requested => Ok(updated(runtime)),
        _ => Err(HostControlError::partial_state()),
    }
}

pub fn deferral_reason<E>(
    response: &ProviderResponse<E, Option<RuntimePackageActivation>>,
) -> Option<&str> {
    match (
        &response.envelope.status,
        response.envelope.receipts.is_empty(),
        &response.payload,
    ) {
        (ProviderStatus::Failed, true, Some(RuntimePackageActivation::Refused { reason })) => {
            Some(reason)
        }
        _ => None,
    }
}

pub(crate) fn backend_failure(
    failure: spacesuit_core::runtime_control::RuntimeBackendFailure,
) -> HostControlError {
    spacesuit_core::backend::effect_failure(spacesuit_core::backend::ProviderFailure {
        diagnostic: None,
        retryable: failure.retryable,
        may_have_mutated: failure.may_have_mutated,
    })
}

const RELEASE_API: &str = "https://api.github.com/repos/openai/codex/releases/latest";
const MAXIMUM_RELEASE_BYTES: u64 = 1024 * 1024;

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
    architecture: TargetArchitecture,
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

fn release_from_metadata(
    metadata: GitHubRelease,
    architecture: TargetArchitecture,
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
        TargetArchitecture::Amd64 => "x86_64-unknown-linux-musl",
        TargetArchitecture::Arm64 => "aarch64-unknown-linux-musl",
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
        let release = release_from_metadata(metadata, TargetArchitecture::Amd64).unwrap();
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
                    TargetArchitecture::Amd64
                )
                .is_err()
            );
        }
    }
}
