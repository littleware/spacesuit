use std::{
    fmt::Write as _,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use flate2::read::GzDecoder;
use serde::Deserialize;
use sha2::{Digest as _, Sha256};

use crate::configuration::Digest;

use super::{
    Architecture, CacheDisposition, CodexError, CodexErrorCode, CodexPair, ExactRelease,
    NativePlatform, ReleasePairKey, ResolutionBasis, VersionSelector,
};

const MAX_ASSET_BYTES: u64 = 256 * 1024 * 1024;
const MAX_EXECUTABLE_BYTES: u64 = 512 * 1024 * 1024;
const MAX_METADATA_BYTES: u64 = 4 * 1024 * 1024;
const GITHUB_API_ROOT: &str = "https://api.github.com/repos/openai/codex";
const GITHUB_DOWNLOAD_ROOT: &str = "https://github.com/openai/codex/releases/download/";
static NEXT_PARTIAL: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AssetRole {
    NativeClient,
    LinuxRuntime,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AssetPackaging {
    Raw,
    TarGz,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OfficialAsset {
    pub name: String,
    pub digest: String,
    pub size: u64,
    pub download_url: String,
}

impl OfficialAsset {
    fn verified_digest(&self) -> Result<Digest, CodexError> {
        if self.size == 0 || self.size > MAX_ASSET_BYTES {
            return Err(integrity_error());
        }
        Digest::try_from(self.digest.clone()).map_err(|_| integrity_error())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OfficialRelease {
    pub tag_name: String,
    pub draft: bool,
    pub prerelease: bool,
    pub assets: Vec<OfficialAsset>,
}

pub trait ReleaseMetadataSource {
    fn resolve(&mut self, selector: &VersionSelector) -> Result<OfficialRelease, CodexError>;

    fn acquire_verified(
        &mut self,
        asset: &OfficialAsset,
        expected: &Digest,
        executable_name: &str,
        packaging: AssetPackaging,
    ) -> Result<AcquiredAsset, CodexError>;
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AcquiredAsset {
    pub path: PathBuf,
    pub executable_digest: Digest,
    pub cache_hit: bool,
}

pub struct GithubReleaseSource {
    cache_root: PathBuf,
    agent: ureq::Agent,
}

impl GithubReleaseSource {
    pub fn new(cache_root: impl Into<PathBuf>) -> Result<Self, CodexError> {
        let cache_root = cache_root.into();
        if !cache_root.is_absolute() {
            return Err(pair_error("Codex cache root must be absolute"));
        }
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(120)))
            .build();
        Ok(Self {
            cache_root,
            agent: config.into(),
        })
    }

    fn release_url(selector: &VersionSelector) -> String {
        match selector {
            VersionSelector::Latest => format!("{GITHUB_API_ROOT}/releases/latest"),
            VersionSelector::Exact { release } => {
                format!("{GITHUB_API_ROOT}/releases/tags/rust-v{release}")
            }
        }
    }

    fn cached_path(&self, expected: &Digest, asset_name: &str) -> PathBuf {
        self.cache_root
            .join(&expected.as_str()[7..])
            .join(asset_name)
    }

    fn valid_cached(path: &Path, expected: &Digest, size: u64) -> bool {
        let Ok(metadata) = fs::metadata(path) else {
            return false;
        };
        metadata.is_file()
            && metadata.len() == size
            && digest_file(path).is_ok_and(|digest| &digest == expected)
    }

    fn download(
        &self,
        asset: &OfficialAsset,
        expected: &Digest,
        destination: &Path,
    ) -> Result<(), CodexError> {
        if !asset.download_url.starts_with(GITHUB_DOWNLOAD_ROOT) {
            return Err(integrity_error());
        }
        let parent = destination.parent().ok_or_else(integrity_error)?;
        fs::create_dir_all(parent).map_err(|_| cache_error())?;
        let serial = NEXT_PARTIAL.fetch_add(1, Ordering::Relaxed);
        let partial = parent.join(format!(".{}.{}.partial", std::process::id(), serial));
        let result = (|| {
            let mut response = self
                .agent
                .get(&asset.download_url)
                .header("Accept", "application/octet-stream")
                .header("User-Agent", "spacesuit")
                .call()
                .map_err(|_| download_error())?;
            let declared_length = response
                .headers()
                .get("content-length")
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse::<u64>().ok());
            if declared_length.is_some_and(|size| size != asset.size) {
                return Err(integrity_error());
            }
            let mut output = private_new_file(&partial)?;
            let mut reader = response
                .body_mut()
                .with_config()
                .limit(asset.size.saturating_add(1))
                .reader();
            let mut hasher = Sha256::new();
            let mut observed = 0_u64;
            let mut buffer = [0_u8; 64 * 1024];
            loop {
                let count = reader.read(&mut buffer).map_err(|_| download_error())?;
                if count == 0 {
                    break;
                }
                observed = observed
                    .checked_add(count as u64)
                    .ok_or_else(integrity_error)?;
                if observed > asset.size {
                    return Err(integrity_error());
                }
                hasher.update(&buffer[..count]);
                output
                    .write_all(&buffer[..count])
                    .map_err(|_| cache_error())?;
            }
            if observed != asset.size || digest_from_hasher(hasher) != *expected {
                return Err(integrity_error());
            }
            output.sync_all().map_err(|_| cache_error())?;
            drop(output);
            match fs::rename(&partial, destination) {
                Ok(()) => Ok(()),
                Err(_) if Self::valid_cached(destination, expected, asset.size) => Ok(()),
                Err(_) => Err(cache_error()),
            }
        })();
        if partial.exists() {
            let _ = fs::remove_file(&partial);
        }
        result
    }

    fn extract_executable(
        &self,
        archive_path: &Path,
        archive_digest: &Digest,
        executable_name: &str,
    ) -> Result<(PathBuf, Digest), CodexError> {
        if executable_name.is_empty()
            || executable_name.len() > 256
            || executable_name.contains(['/', '\\'])
        {
            return Err(integrity_error());
        }
        let directory = self
            .cache_root
            .join(&archive_digest.as_str()[7..])
            .join("extracted");
        fs::create_dir_all(&directory).map_err(|_| cache_error())?;
        let destination = directory.join(executable_name);
        let serial = NEXT_PARTIAL.fetch_add(1, Ordering::Relaxed);
        let partial = directory.join(format!(".{}.{}.partial", std::process::id(), serial));
        let result = (|| {
            let archive = File::open(archive_path).map_err(|_| cache_error())?;
            let mut archive = tar::Archive::new(GzDecoder::new(archive));
            let entries = archive.entries().map_err(|_| integrity_error())?;
            let mut found = false;
            let mut executable_digest = None;
            let mut entry_count = 0_u16;
            for entry in entries {
                entry_count = entry_count.checked_add(1).ok_or_else(integrity_error)?;
                if entry_count > 128 {
                    return Err(integrity_error());
                }
                let mut entry = entry.map_err(|_| integrity_error())?;
                let path = entry.path().map_err(|_| integrity_error())?;
                if !safe_archive_path(&path) {
                    return Err(integrity_error());
                }
                let matches = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name == executable_name);
                if !matches {
                    continue;
                }
                if found || !entry.header().entry_type().is_file() {
                    return Err(integrity_error());
                }
                found = true;
                let declared = entry.size();
                if declared == 0 || declared > MAX_EXECUTABLE_BYTES {
                    return Err(integrity_error());
                }
                let mut output = private_new_file(&partial)?;
                let mut hasher = Sha256::new();
                let mut observed = 0_u64;
                let mut buffer = [0_u8; 64 * 1024];
                loop {
                    let count = entry.read(&mut buffer).map_err(|_| integrity_error())?;
                    if count == 0 {
                        break;
                    }
                    observed = observed
                        .checked_add(count as u64)
                        .ok_or_else(integrity_error)?;
                    if observed > declared {
                        return Err(integrity_error());
                    }
                    hasher.update(&buffer[..count]);
                    output
                        .write_all(&buffer[..count])
                        .map_err(|_| cache_error())?;
                }
                if observed != declared {
                    return Err(integrity_error());
                }
                output.sync_all().map_err(|_| cache_error())?;
                drop(output);
                make_executable(&partial)?;
                executable_digest = Some(digest_from_hasher(hasher));
            }
            let executable_digest = executable_digest.ok_or_else(integrity_error)?;
            if Self::valid_cached_executable(&destination, &executable_digest) {
                fs::remove_file(&partial).map_err(|_| cache_error())?;
            } else {
                if destination.exists() {
                    fs::remove_file(&destination).map_err(|_| cache_error())?;
                }
                fs::rename(&partial, &destination).map_err(|_| cache_error())?;
            }
            Ok((destination, executable_digest))
        })();
        if partial.exists() {
            let _ = fs::remove_file(&partial);
        }
        result
    }

    fn valid_cached_executable(path: &Path, expected: &Digest) -> bool {
        path.is_file() && digest_file(path).is_ok_and(|digest| &digest == expected)
    }
}

impl ReleaseMetadataSource for GithubReleaseSource {
    fn resolve(&mut self, selector: &VersionSelector) -> Result<OfficialRelease, CodexError> {
        let mut response = self
            .agent
            .get(&Self::release_url(selector))
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .header("User-Agent", "spacesuit")
            .call()
            .map_err(|_| metadata_error())?;
        let value: GithubRelease = response
            .body_mut()
            .with_config()
            .limit(MAX_METADATA_BYTES)
            .read_json()
            .map_err(|_| metadata_error())?;
        value.try_into()
    }

    fn acquire_verified(
        &mut self,
        asset: &OfficialAsset,
        expected: &Digest,
        executable_name: &str,
        packaging: AssetPackaging,
    ) -> Result<AcquiredAsset, CodexError> {
        let destination = self.cached_path(expected, &asset.name);
        let cache_hit = Self::valid_cached(&destination, expected, asset.size);
        if !cache_hit {
            if destination.exists() {
                fs::remove_file(&destination).map_err(|_| cache_error())?;
            }
            self.download(asset, expected, &destination)?;
            if !Self::valid_cached(&destination, expected, asset.size) {
                return Err(integrity_error());
            }
        }
        let (path, executable_digest) = match packaging {
            AssetPackaging::Raw => {
                make_executable(&destination)?;
                (destination, expected.clone())
            }
            AssetPackaging::TarGz => {
                self.extract_executable(&destination, expected, executable_name)?
            }
        };
        Ok(AcquiredAsset {
            path,
            executable_digest,
            cache_hit,
        })
    }
}

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<GithubAsset>,
}

#[derive(Deserialize)]
struct GithubAsset {
    name: String,
    digest: Option<String>,
    size: u64,
    browser_download_url: String,
}

impl TryFrom<GithubRelease> for OfficialRelease {
    type Error = CodexError;

    fn try_from(value: GithubRelease) -> Result<Self, Self::Error> {
        if value.assets.len() > 512 {
            return Err(integrity_error());
        }
        let assets = value
            .assets
            .into_iter()
            .map(|asset| {
                Ok(OfficialAsset {
                    name: asset.name,
                    digest: asset.digest.unwrap_or_default(),
                    size: asset.size,
                    download_url: asset.browser_download_url,
                })
            })
            .collect::<Result<Vec<_>, CodexError>>()?;
        Ok(Self {
            tag_name: value.tag_name,
            draft: value.draft,
            prerelease: value.prerelease,
            assets,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReleaseAssetNames {
    pub native_client: String,
    pub native_executable: String,
    pub native_packaging: AssetPackaging,
    pub linux_runtime: String,
    pub linux_executable: String,
    pub linux_packaging: AssetPackaging,
}

impl ReleaseAssetNames {
    #[must_use]
    pub fn for_pair(pair: &ReleasePairKey) -> Self {
        let architecture = match pair.architecture() {
            Architecture::Arm64 => "aarch64",
            Architecture::Amd64 => "x86_64",
        };
        let native_executable = match pair.native_platform() {
            NativePlatform::Macos => format!("codex-{architecture}-apple-darwin"),
            NativePlatform::Windows11 => format!("codex-{architecture}-pc-windows-msvc.exe"),
        };
        let linux_executable = format!("codex-{architecture}-unknown-linux-musl");
        Self {
            native_client: format!("{native_executable}.tar.gz"),
            native_executable,
            native_packaging: AssetPackaging::TarGz,
            linux_runtime: format!("{linux_executable}.tar.gz"),
            linux_executable,
            linux_packaging: AssetPackaging::TarGz,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ResolvedArtifacts {
    pub pair: CodexPair,
    pub native_client_path: PathBuf,
    pub linux_runtime_path: PathBuf,
}

pub fn resolve_official_pair(
    source: &mut impl ReleaseMetadataSource,
    selector: &VersionSelector,
    resolved_at: &str,
) -> Result<ResolvedArtifacts, CodexError> {
    let release = source.resolve(selector)?;
    if release.draft {
        return Err(CodexError::new(
            CodexErrorCode::ReleaseNotFound,
            false,
            "draft Codex releases cannot be activated",
        ));
    }
    let exact = release
        .tag_name
        .strip_prefix("rust-v")
        .ok_or_else(|| pair_error("official Codex release tag is not canonical"))
        .and_then(|value| ExactRelease::new(value.to_owned()))?;
    match selector {
        VersionSelector::Latest => {}
        VersionSelector::Exact { release } if release == &exact => {}
        VersionSelector::Exact { .. } => {
            return Err(pair_error(
                "resolved Codex release does not match the exact selector",
            ));
        }
    }
    if release.prerelease && matches!(selector, VersionSelector::Latest) {
        return Err(pair_error("latest Codex resolved to a prerelease"));
    }
    let pair_key = ReleasePairKey::for_current_host(exact)?;
    let names = ReleaseAssetNames::for_pair(&pair_key);
    let native = exact_asset(&release, &names.native_client)?;
    let linux = exact_asset(&release, &names.linux_runtime)?;
    let native_digest = native.verified_digest()?;
    let linux_digest = linux.verified_digest()?;
    let native_acquired = source.acquire_verified(
        native,
        &native_digest,
        &names.native_executable,
        names.native_packaging,
    )?;
    let linux_acquired = source.acquire_verified(
        linux,
        &linux_digest,
        &names.linux_executable,
        names.linux_packaging,
    )?;
    let resolution_basis = match selector {
        VersionSelector::Latest => ResolutionBasis::Latest,
        VersionSelector::Exact { .. } => ResolutionBasis::Exact,
    };
    let pair = CodexPair::new(
        pair_key,
        resolution_basis,
        native_acquired.executable_digest.clone(),
        linux_acquired.executable_digest.clone(),
        resolved_at,
        if matches!(selector, VersionSelector::Exact { .. })
            && native_acquired.cache_hit
            && linux_acquired.cache_hit
        {
            CacheDisposition::ExactPinCache
        } else {
            CacheDisposition::FreshDiscovery
        },
    )?;
    Ok(ResolvedArtifacts {
        pair,
        native_client_path: native_acquired.path,
        linux_runtime_path: linux_acquired.path,
    })
}

fn exact_asset<'a>(
    release: &'a OfficialRelease,
    name: &str,
) -> Result<&'a OfficialAsset, CodexError> {
    let mut matches = release.assets.iter().filter(|asset| asset.name == name);
    let first = matches.next().ok_or_else(|| {
        CodexError::new(
            CodexErrorCode::ReleaseNotFound,
            false,
            "the official Codex release is missing a required host-cell asset",
        )
    })?;
    if matches.next().is_some() {
        return Err(pair_error(
            "the official Codex release contains an ambiguous required asset",
        ));
    }
    Ok(first)
}

fn integrity_error() -> CodexError {
    CodexError::new(
        CodexErrorCode::IntegrityFailed,
        false,
        "official Codex asset metadata or content failed integrity validation",
    )
}

fn pair_error(message: &'static str) -> CodexError {
    CodexError::new(CodexErrorCode::PairMismatch, false, message)
}

fn metadata_error() -> CodexError {
    CodexError::new(
        CodexErrorCode::ReleaseNotFound,
        true,
        "official Codex release metadata could not be resolved",
    )
}

fn download_error() -> CodexError {
    CodexError::new(
        CodexErrorCode::ReleaseNotFound,
        true,
        "official Codex asset download did not complete",
    )
}

fn cache_error() -> CodexError {
    CodexError::new(
        CodexErrorCode::IntegrityFailed,
        false,
        "the private Codex artifact cache could not be activated atomically",
    )
}

fn private_new_file(path: &Path) -> Result<File, CodexError> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    options.open(path).map_err(|_| cache_error())
}

fn make_executable(path: &Path) -> Result<(), CodexError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).map_err(|_| cache_error())?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

fn safe_archive_path(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && path
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
}

fn digest_file(path: &Path) -> Result<Digest, CodexError> {
    let mut file = File::open(path).map_err(|_| cache_error())?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer).map_err(|_| cache_error())?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    Ok(digest_from_hasher(hasher))
}

fn digest_from_hasher(hasher: Sha256) -> Digest {
    let mut value = String::with_capacity(71);
    value.push_str("sha256:");
    for byte in hasher.finalize() {
        write!(&mut value, "{byte:02x}").expect("writing to String cannot fail");
    }
    Digest::try_from(value).expect("SHA-256 formatting is canonical")
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeMap, path::PathBuf};

    use crate::configuration::Digest;

    use super::{
        CodexError, OfficialAsset, OfficialRelease, ReleaseMetadataSource, VersionSelector,
        resolve_official_pair,
    };

    struct FakeSource {
        release: OfficialRelease,
        paths: BTreeMap<String, PathBuf>,
    }

    impl ReleaseMetadataSource for FakeSource {
        fn resolve(&mut self, _: &VersionSelector) -> Result<OfficialRelease, CodexError> {
            Ok(self.release.clone())
        }

        fn acquire_verified(
            &mut self,
            asset: &OfficialAsset,
            expected: &Digest,
            _: &str,
            _: super::AssetPackaging,
        ) -> Result<super::AcquiredAsset, CodexError> {
            Ok(super::AcquiredAsset {
                path: self.paths[&asset.name].clone(),
                executable_digest: expected.clone(),
                cache_hit: false,
            })
        }
    }

    fn asset(name: String, marker: &str) -> OfficialAsset {
        OfficialAsset {
            name,
            digest: Digest::of_text(marker).to_string(),
            size: 1024,
            download_url: "https://github.com/openai/codex/releases/download/test/asset".to_owned(),
        }
    }

    #[test]
    fn exact_pair_selects_one_native_and_one_linux_asset() {
        let selector = VersionSelector::parse("0.149.0").unwrap();
        let release_key =
            super::ReleasePairKey::for_current_host(super::ExactRelease::new("0.149.0").unwrap());
        if release_key.is_err() {
            return;
        }
        let names = super::ReleaseAssetNames::for_pair(&release_key.unwrap());
        let native = asset(names.native_client.clone(), "native");
        let linux = asset(names.linux_runtime.clone(), "linux");
        let paths = BTreeMap::from([
            (native.name.clone(), PathBuf::from("native")),
            (linux.name.clone(), PathBuf::from("linux")),
        ]);
        let mut source = FakeSource {
            release: OfficialRelease {
                tag_name: "rust-v0.149.0".to_owned(),
                draft: false,
                prerelease: false,
                assets: vec![native, linux],
            },
            paths,
        };
        let resolved =
            resolve_official_pair(&mut source, &selector, "2026-08-22T12:00:00Z").unwrap();
        assert_eq!(resolved.pair.pair_key().release().as_str(), "0.149.0");
    }

    #[test]
    fn missing_duplicate_or_bad_digest_assets_fail_before_acquisition() {
        let selector = VersionSelector::parse("0.149.0").unwrap();
        let release_key =
            super::ReleasePairKey::for_current_host(super::ExactRelease::new("0.149.0").unwrap());
        if release_key.is_err() {
            return;
        }
        let names = super::ReleaseAssetNames::for_pair(&release_key.unwrap());
        for assets in [
            Vec::new(),
            vec![
                asset(names.native_client.clone(), "one"),
                asset(names.native_client.clone(), "two"),
                asset(names.linux_runtime.clone(), "linux"),
            ],
            vec![
                OfficialAsset {
                    digest: "bad".to_owned(),
                    ..asset(names.native_client.clone(), "native")
                },
                asset(names.linux_runtime.clone(), "linux"),
            ],
        ] {
            let mut source = FakeSource {
                release: OfficialRelease {
                    tag_name: "rust-v0.149.0".to_owned(),
                    draft: false,
                    prerelease: false,
                    assets,
                },
                paths: BTreeMap::new(),
            };
            assert!(resolve_official_pair(&mut source, &selector, "2026-08-22T12:00:00Z").is_err());
        }
    }
}
