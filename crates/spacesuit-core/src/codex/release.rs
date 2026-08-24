use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, UNIX_EPOCH},
};

use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::configuration::Digest;

use super::{
    Architecture, CacheDisposition, CodexError, CodexErrorCode, CodexPair, ExactRelease,
    NativePlatform, ReleasePairKey, ResolutionBasis, VersionSelector,
};

const MAX_ASSET_BYTES: u64 = 256 * 1024 * 1024;
const MAX_EXECUTABLE_BYTES: u64 = 512 * 1024 * 1024;
const MAX_PACKAGE_BYTES: u64 = 1024 * 1024 * 1024;
const MAX_PACKAGE_ENTRIES: u16 = 128;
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
    PackageTarGz,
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
    pub archive_path: PathBuf,
    pub package_root: Option<PathBuf>,
    pub package_files: BTreeMap<String, Digest>,
    pub executable_digest: Digest,
    pub cache_hit: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ExtractedPackageReceipt {
    archive_digest: Digest,
    archive_stat: CachedFileStat,
    entrypoint: String,
    files: BTreeMap<String, Digest>,
    file_stats: BTreeMap<String, CachedFileStat>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CachedFileStat {
    bytes: u64,
    modified_seconds: u64,
    modified_nanoseconds: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CodexPackageManifest {
    layout_version: u8,
    version: String,
    target: String,
    variant: String,
    entrypoint: String,
    resources_dir: String,
    path_dir: String,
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

    fn fetch_release(&self, url: &str) -> Result<GithubRelease, ureq::Error> {
        let mut response = self
            .agent
            .get(url)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .header("User-Agent", "spacesuit")
            .call()?;
        response
            .body_mut()
            .with_config()
            .limit(MAX_METADATA_BYTES)
            .read_json()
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

    fn extract_package(
        &self,
        archive_path: &Path,
        archive_digest: &Digest,
        entrypoint: &str,
    ) -> Result<(PathBuf, PathBuf, Digest, BTreeMap<String, Digest>), CodexError> {
        let entrypoint_path = Path::new(entrypoint);
        if !safe_archive_path(entrypoint_path) {
            return Err(integrity_error());
        }
        let directory = self.cache_root.join(&archive_digest.as_str()[7..]);
        let package_root = directory.join("package");
        let receipt_path = directory.join("package-receipt.json");
        if let Some(receipt) = valid_cached_package(
            &package_root,
            &receipt_path,
            archive_path,
            archive_digest,
            entrypoint,
        ) {
            let executable = package_root.join(entrypoint_path);
            let executable_digest = receipt
                .files
                .get(entrypoint)
                .cloned()
                .ok_or_else(integrity_error)?;
            return Ok((package_root, executable, executable_digest, receipt.files));
        }

        fs::create_dir_all(&directory).map_err(|_| cache_error())?;
        let serial = NEXT_PARTIAL.fetch_add(1, Ordering::Relaxed);
        let staging = directory.join(format!(
            ".package.{}.{}.partial",
            std::process::id(),
            serial
        ));
        let receipt_partial = directory.join(format!(
            ".package-receipt.{}.{}.partial",
            std::process::id(),
            serial
        ));
        let result = (|| {
            fs::create_dir(&staging).map_err(|_| cache_error())?;
            let archive = File::open(archive_path).map_err(|_| cache_error())?;
            let mut archive = tar::Archive::new(GzDecoder::new(archive));
            let entries = archive.entries().map_err(|_| integrity_error())?;
            let mut paths = BTreeSet::new();
            let mut files = BTreeMap::new();
            let mut entry_count = 0_u16;
            let mut total_bytes = 0_u64;

            for entry in entries {
                entry_count = entry_count.checked_add(1).ok_or_else(integrity_error)?;
                if entry_count > MAX_PACKAGE_ENTRIES {
                    return Err(integrity_error());
                }
                let mut entry = entry.map_err(|_| integrity_error())?;
                let path = entry.path().map_err(|_| integrity_error())?.into_owned();
                if !safe_archive_path(&path) {
                    return Err(integrity_error());
                }
                let key = portable_relative_path(&path).ok_or_else(integrity_error)?;
                if !paths.insert(key.clone()) {
                    return Err(integrity_error());
                }
                let destination = staging.join(&path);
                let kind = entry.header().entry_type();
                if kind.is_dir() {
                    fs::create_dir_all(&destination).map_err(|_| cache_error())?;
                    continue;
                }
                if !kind.is_file() {
                    return Err(integrity_error());
                }
                let declared = entry.size();
                if declared == 0 || declared > MAX_EXECUTABLE_BYTES {
                    return Err(integrity_error());
                }
                total_bytes = total_bytes
                    .checked_add(declared)
                    .ok_or_else(integrity_error)?;
                if total_bytes > MAX_PACKAGE_BYTES {
                    return Err(integrity_error());
                }
                let parent = destination.parent().ok_or_else(integrity_error)?;
                fs::create_dir_all(parent).map_err(|_| cache_error())?;
                let mut output = private_new_file(&destination)?;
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
                if entry.header().mode().map_err(|_| integrity_error())? & 0o111 != 0 {
                    make_executable(&destination)?;
                }
                files.insert(key, digest_from_hasher(hasher));
            }

            let executable_digest = files.get(entrypoint).cloned().ok_or_else(integrity_error)?;
            let mut file_stats = BTreeMap::new();
            collect_package_stats(&staging, &staging, &mut file_stats, 0)?;
            let receipt = ExtractedPackageReceipt {
                archive_digest: archive_digest.clone(),
                archive_stat: cached_file_stat(archive_path)?,
                entrypoint: entrypoint.to_owned(),
                files,
                file_stats,
            };
            validate_package_digests(&staging, &receipt)?;
            let receipt_bytes = serde_json::to_vec(&receipt).map_err(|_| cache_error())?;
            let mut receipt_file = private_new_file(&receipt_partial)?;
            receipt_file
                .write_all(&receipt_bytes)
                .map_err(|_| cache_error())?;
            receipt_file.sync_all().map_err(|_| cache_error())?;
            drop(receipt_file);

            if package_root.exists() {
                fs::remove_dir_all(&package_root).map_err(|_| cache_error())?;
            }
            if receipt_path.exists() {
                fs::remove_file(&receipt_path).map_err(|_| cache_error())?;
            }
            fs::rename(&staging, &package_root).map_err(|_| cache_error())?;
            fs::rename(&receipt_partial, &receipt_path).map_err(|_| cache_error())?;
            Ok((
                package_root.clone(),
                package_root.join(entrypoint_path),
                executable_digest,
                receipt.files,
            ))
        })();
        if staging.exists() {
            let _ = fs::remove_dir_all(&staging);
        }
        if receipt_partial.exists() {
            let _ = fs::remove_file(&receipt_partial);
        }
        result
    }

    fn valid_cached_executable(path: &Path, expected: &Digest) -> bool {
        path.is_file() && digest_file(path).is_ok_and(|digest| &digest == expected)
    }
}

fn valid_cached_package(
    package_root: &Path,
    receipt_path: &Path,
    archive_path: &Path,
    archive_digest: &Digest,
    entrypoint: &str,
) -> Option<ExtractedPackageReceipt> {
    let metadata = fs::metadata(receipt_path).ok()?;
    if !metadata.is_file() || metadata.len() > MAX_METADATA_BYTES {
        return None;
    }
    let receipt: ExtractedPackageReceipt =
        serde_json::from_reader(File::open(receipt_path).ok()?).ok()?;
    if &receipt.archive_digest != archive_digest
        || receipt.entrypoint != entrypoint
        || cached_file_stat(archive_path).ok()? != receipt.archive_stat
    {
        return None;
    }
    validate_package_stats(package_root, &receipt).ok()?;
    Some(receipt)
}

fn validate_package_digests(
    package_root: &Path,
    receipt: &ExtractedPackageReceipt,
) -> Result<(), CodexError> {
    if !package_root.is_dir() || receipt.files.is_empty() {
        return Err(integrity_error());
    }
    let mut observed = BTreeMap::new();
    collect_package_files(package_root, package_root, &mut observed, 0)?;
    if observed != receipt.files {
        return Err(integrity_error());
    }
    Ok(())
}

fn validate_package_stats(
    package_root: &Path,
    receipt: &ExtractedPackageReceipt,
) -> Result<(), CodexError> {
    if !package_root.is_dir() || receipt.file_stats.is_empty() {
        return Err(integrity_error());
    }
    let mut observed = BTreeMap::new();
    collect_package_stats(package_root, package_root, &mut observed, 0)?;
    if observed != receipt.file_stats || receipt.files.keys().ne(receipt.file_stats.keys()) {
        return Err(integrity_error());
    }
    Ok(())
}

fn collect_package_files(
    package_root: &Path,
    directory: &Path,
    files: &mut BTreeMap<String, Digest>,
    depth: u8,
) -> Result<(), CodexError> {
    if depth > 8 {
        return Err(integrity_error());
    }
    let entries = fs::read_dir(directory).map_err(|_| cache_error())?;
    for entry in entries {
        let entry = entry.map_err(|_| cache_error())?;
        let file_type = entry.file_type().map_err(|_| cache_error())?;
        if file_type.is_symlink() {
            return Err(integrity_error());
        }
        let path = entry.path();
        if file_type.is_dir() {
            collect_package_files(package_root, &path, files, depth + 1)?;
            continue;
        }
        if !file_type.is_file() || files.len() >= usize::from(MAX_PACKAGE_ENTRIES) {
            return Err(integrity_error());
        }
        let relative = path
            .strip_prefix(package_root)
            .map_err(|_| integrity_error())?;
        let key = portable_relative_path(relative).ok_or_else(integrity_error)?;
        if files.insert(key, digest_file(&path)?).is_some() {
            return Err(integrity_error());
        }
    }
    Ok(())
}

fn collect_package_stats(
    package_root: &Path,
    directory: &Path,
    files: &mut BTreeMap<String, CachedFileStat>,
    depth: u8,
) -> Result<(), CodexError> {
    if depth > 8 {
        return Err(integrity_error());
    }
    for entry in fs::read_dir(directory).map_err(|_| cache_error())? {
        let entry = entry.map_err(|_| cache_error())?;
        let file_type = entry.file_type().map_err(|_| cache_error())?;
        if file_type.is_symlink() {
            return Err(integrity_error());
        }
        let path = entry.path();
        if file_type.is_dir() {
            collect_package_stats(package_root, &path, files, depth + 1)?;
            continue;
        }
        if !file_type.is_file() || files.len() >= usize::from(MAX_PACKAGE_ENTRIES) {
            return Err(integrity_error());
        }
        let relative = path
            .strip_prefix(package_root)
            .map_err(|_| integrity_error())?;
        let key = portable_relative_path(relative).ok_or_else(integrity_error)?;
        if files.insert(key, cached_file_stat(&path)?).is_some() {
            return Err(integrity_error());
        }
    }
    Ok(())
}

fn cached_file_stat(path: &Path) -> Result<CachedFileStat, CodexError> {
    let metadata = fs::metadata(path).map_err(|_| cache_error())?;
    if !metadata.is_file() {
        return Err(integrity_error());
    }
    let modified = metadata
        .modified()
        .map_err(|_| cache_error())?
        .duration_since(UNIX_EPOCH)
        .map_err(|_| cache_error())?;
    Ok(CachedFileStat {
        bytes: metadata.len(),
        modified_seconds: modified.as_secs(),
        modified_nanoseconds: modified.subsec_nanos(),
    })
}

fn portable_relative_path(path: &Path) -> Option<String> {
    if !safe_archive_path(path) {
        return None;
    }
    let mut value = String::new();
    for component in path.components() {
        let Component::Normal(component) = component else {
            return None;
        };
        let component = component.to_str()?;
        if component.is_empty() {
            return None;
        }
        if !value.is_empty() {
            value.push('/');
        }
        value.push_str(component);
    }
    (!value.is_empty()).then_some(value)
}

impl ReleaseMetadataSource for GithubReleaseSource {
    fn resolve(&mut self, selector: &VersionSelector) -> Result<OfficialRelease, CodexError> {
        let value = match self.fetch_release(&Self::release_url(selector)) {
            Ok(value) => value,
            Err(error)
                if matches!(selector, VersionSelector::Exact { .. })
                    && retryable_release_metadata_error(&error) =>
            {
                // GitHub's tag endpoint can transiently time out for a large
                // release. The latest endpoint is an equivalent source only
                // when its canonical tag is later verified against the exact
                // selector by `resolve_official_pair`.
                self.fetch_release(&Self::release_url(&VersionSelector::Latest))
                    .map_err(|_| metadata_error())?
            }
            Err(_) => return Err(metadata_error()),
        };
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
        let fast_package_hit = if packaging == AssetPackaging::PackageTarGz {
            let directory = destination.parent().ok_or_else(cache_error)?;
            valid_cached_package(
                &directory.join("package"),
                &directory.join("package-receipt.json"),
                &destination,
                expected,
                executable_name,
            )
            .is_some()
        } else {
            false
        };
        let cache_hit = fast_package_hit || Self::valid_cached(&destination, expected, asset.size);
        if !cache_hit {
            if destination.exists() {
                fs::remove_file(&destination).map_err(|_| cache_error())?;
            }
            self.download(asset, expected, &destination)?;
            if !Self::valid_cached(&destination, expected, asset.size) {
                return Err(integrity_error());
            }
        }
        let (path, package_root, package_files, executable_digest) = match packaging {
            AssetPackaging::Raw => {
                make_executable(&destination)?;
                (destination.clone(), None, BTreeMap::new(), expected.clone())
            }
            AssetPackaging::TarGz => {
                let (path, digest) =
                    self.extract_executable(&destination, expected, executable_name)?;
                (path, None, BTreeMap::new(), digest)
            }
            AssetPackaging::PackageTarGz => {
                let (root, path, digest, files) =
                    self.extract_package(&destination, expected, executable_name)?;
                (path, Some(root), files, digest)
            }
        };
        Ok(AcquiredAsset {
            path,
            archive_path: destination,
            package_root,
            package_files,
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
    pub native_target: String,
    pub native_executable: String,
    pub native_packaging: AssetPackaging,
    pub linux_runtime: String,
    pub linux_target: String,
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
        let native_target = match pair.native_platform() {
            NativePlatform::Macos => format!("{architecture}-apple-darwin"),
            NativePlatform::Windows11 => format!("{architecture}-pc-windows-msvc"),
        };
        let native_executable = match pair.native_platform() {
            NativePlatform::Macos => "bin/codex",
            NativePlatform::Windows11 => "bin/codex.exe",
        };
        let linux_target = format!("{architecture}-unknown-linux-musl");
        Self {
            native_client: format!("codex-package-{native_target}.tar.gz"),
            native_target,
            native_executable: native_executable.to_owned(),
            native_packaging: AssetPackaging::PackageTarGz,
            linux_runtime: format!("codex-package-{linux_target}.tar.gz"),
            linux_target,
            linux_executable: "bin/codex".to_owned(),
            linux_packaging: AssetPackaging::PackageTarGz,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ResolvedArtifacts {
    pub pair: CodexPair,
    pub native_client_path: PathBuf,
    pub native_client_digest: Digest,
    pub native_package_root: PathBuf,
    pub linux_package_archive_path: PathBuf,
    pub linux_target: String,
    pub linux_package_files: BTreeMap<String, Digest>,
    pub linux_runtime_digest: Digest,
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
    let exact_version = exact.as_str().to_owned();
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
    let native_package_root = native_acquired
        .package_root
        .as_ref()
        .ok_or_else(integrity_error)?
        .clone();
    let linux_package_root = linux_acquired
        .package_root
        .as_ref()
        .ok_or_else(integrity_error)?
        .clone();
    validate_codex_package(
        &native_package_root,
        &exact_version,
        &names.native_target,
        &names.native_executable,
    )?;
    validate_codex_package(
        &linux_package_root,
        &exact_version,
        &names.linux_target,
        &names.linux_executable,
    )?;
    let resolution_basis = match selector {
        VersionSelector::Latest => ResolutionBasis::Latest,
        VersionSelector::Exact { .. } => ResolutionBasis::Exact,
    };
    let pair = CodexPair::new(
        pair_key,
        resolution_basis,
        native_digest,
        linux_digest,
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
        native_client_digest: native_acquired.executable_digest,
        native_package_root,
        linux_package_archive_path: linux_acquired.archive_path,
        linux_target: names.linux_target,
        linux_package_files: linux_acquired.package_files,
        linux_runtime_digest: linux_acquired.executable_digest,
    })
}

fn validate_codex_package(
    package_root: &Path,
    expected_version: &str,
    expected_target: &str,
    expected_entrypoint: &str,
) -> Result<(), CodexError> {
    let manifest_path = package_root.join("codex-package.json");
    let metadata = fs::metadata(&manifest_path).map_err(|_| integrity_error())?;
    if !metadata.is_file() || metadata.len() > MAX_METADATA_BYTES {
        return Err(integrity_error());
    }
    let manifest: CodexPackageManifest =
        serde_json::from_reader(File::open(manifest_path).map_err(|_| integrity_error())?)
            .map_err(|_| integrity_error())?;
    if manifest.layout_version != 1
        || manifest.version != expected_version
        || manifest.target != expected_target
        || manifest.variant != "codex"
        || manifest.entrypoint != expected_entrypoint
        || manifest.resources_dir != "codex-resources"
        || manifest.path_dir != "codex-path"
    {
        return Err(integrity_error());
    }

    let executable_suffix = if expected_target.contains("windows") {
        ".exe"
    } else {
        ""
    };
    let mut required = vec![
        expected_entrypoint.to_owned(),
        format!("bin/codex-code-mode-host{executable_suffix}"),
        format!("codex-path/rg{executable_suffix}"),
    ];
    if expected_target.contains("linux") {
        required.push("codex-resources/bwrap".to_owned());
    }
    if expected_target.contains("windows") {
        required.push("codex-resources/codex-command-runner.exe".to_owned());
        required.push("codex-resources/codex-windows-sandbox-setup.exe".to_owned());
    }
    if required
        .iter()
        .any(|relative| !package_root.join(relative).is_file())
    {
        return Err(integrity_error());
    }
    Ok(())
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

fn retryable_release_metadata_error(error: &ureq::Error) -> bool {
    match error {
        ureq::Error::StatusCode(code) => *code == 429 || (500..=599).contains(code),
        _ => true,
    }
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
        package_roots: BTreeMap<String, PathBuf>,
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
                archive_path: PathBuf::from(format!("{}.archive", asset.name)),
                package_root: Some(self.package_roots[&asset.name].clone()),
                package_files: BTreeMap::new(),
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

    fn package_fixture(version: &str, target: &str, entrypoint: &str) -> PathBuf {
        let serial = super::NEXT_PARTIAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "spacesuit-codex-package-test-{}-{serial}",
            std::process::id()
        ));
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::create_dir_all(root.join("codex-path")).unwrap();
        std::fs::create_dir_all(root.join("codex-resources")).unwrap();
        let suffix = if target.contains("windows") {
            ".exe"
        } else {
            ""
        };
        for file in [
            entrypoint.to_owned(),
            format!("bin/codex-code-mode-host{suffix}"),
            format!("codex-path/rg{suffix}"),
        ] {
            std::fs::write(root.join(file), b"fixture").unwrap();
        }
        if target.contains("linux") {
            std::fs::write(root.join("codex-resources/bwrap"), b"fixture").unwrap();
        }
        if target.contains("windows") {
            std::fs::write(
                root.join("codex-resources/codex-command-runner.exe"),
                b"fixture",
            )
            .unwrap();
            std::fs::write(
                root.join("codex-resources/codex-windows-sandbox-setup.exe"),
                b"fixture",
            )
            .unwrap();
        }
        let manifest = serde_json::json!({
            "layoutVersion": 1,
            "version": version,
            "target": target,
            "variant": "codex",
            "entrypoint": entrypoint,
            "resourcesDir": "codex-resources",
            "pathDir": "codex-path",
        });
        std::fs::write(
            root.join("codex-package.json"),
            serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();
        root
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
        let native_root =
            package_fixture("0.149.0", &names.native_target, &names.native_executable);
        let linux_root = package_fixture("0.149.0", &names.linux_target, &names.linux_executable);
        let paths = BTreeMap::from([
            (
                native.name.clone(),
                native_root.join(&names.native_executable),
            ),
            (linux.name.clone(), linux_root.join(&names.linux_executable)),
        ]);
        let package_roots = BTreeMap::from([
            (native.name.clone(), native_root.clone()),
            (linux.name.clone(), linux_root.clone()),
        ]);
        let mut source = FakeSource {
            release: OfficialRelease {
                tag_name: "rust-v0.149.0".to_owned(),
                draft: false,
                prerelease: false,
                assets: vec![native, linux],
            },
            paths,
            package_roots,
        };
        let resolved =
            resolve_official_pair(&mut source, &selector, "2026-08-22T12:00:00Z").unwrap();
        assert_eq!(resolved.pair.pair_key().release().as_str(), "0.149.0");
        std::fs::remove_dir_all(native_root).unwrap();
        std::fs::remove_dir_all(linux_root).unwrap();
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
                package_roots: BTreeMap::new(),
            };
            assert!(resolve_official_pair(&mut source, &selector, "2026-08-22T12:00:00Z").is_err());
        }
    }
}
