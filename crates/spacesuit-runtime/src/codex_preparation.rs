//! Bounded preparation only. This worker has no environment or lifecycle handle.
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};

use serde::{Deserialize, Serialize};
use spacesuit_core::{
    configuration::Digest,
    host_control::{HostControlError, Id},
};

use crate::codex_image_job::{CodexImageJob, CodexImageResult};
use crate::codex_update::{self, MAXIMUM_PACKAGE_BYTES, OfficialCodexRelease};

pub(crate) use spacesuit_provider_docker::codex_image_job::BUILDER_IMAGE_ENV;

const MAX_RETAINED_PACKAGES: usize = 2;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct LaunchSelection {
    pub operation: Id,
    pub parent: Digest,
    pub image: crate::ContainerImage,
    pub package: Option<OfficialCodexRelease>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum CodexUpdatePhase {
    #[default]
    Current,
    Available,
    Downloading,
    Staged,
    Deferred,
    Applied,
    Failed,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodexUpdateStatus {
    pub phase: CodexUpdatePhase,
    pub current_release: Option<String>,
    pub available_release: Option<String>,
    pub reason: Option<String>,
    pub next_check_unix: Option<u64>,
    pub image: String,
}

/// Stored as part of the existing Docker Controller state, never a second store.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct PreparationState {
    pub last_check: Option<u64>,
    pub phase: CodexUpdatePhase,
    pub reason: Option<String>,
    pub candidate: Option<OfficialCodexRelease>,
    pub available: Option<OfficialCodexRelease>,
    pub retained: Vec<OfficialCodexRelease>,
    pub retired: Option<OfficialCodexRelease>,
    pub working: Option<Digest>,
    pub manual_check: bool,
    pub images: Vec<CodexImageResult>,
    pub image_pending: Option<CodexImageJob>,
    pub image_attempts: BTreeSet<Digest>,
    pub image_reason: Option<String>,
    pub launches: BTreeMap<Id, LaunchSelection>,
    pub image_cleanup: Option<CodexImageResult>,
    pub image_cleanup_attempts: BTreeSet<Digest>,
}

impl PreparationState {
    pub fn validate(&self) -> Result<(), HostControlError> {
        if self.retained.len() > MAX_RETAINED_PACKAGES
            || self.images.len() > 128
            || self.image_attempts.len() > 128
            || self.image_cleanup_attempts.len() > 128
            || self
                .image_cleanup
                .as_ref()
                .is_some_and(|result| result.input.validate().is_err())
            || (self.image_cleanup.is_some() && self.image_pending.is_some())
            || self.launches.len() > 4096
            || self.launches.values().any(|selection| {
                crate::ContainerImage::new(selection.image.as_str()).is_err()
                    || selection
                        .package
                        .as_ref()
                        .is_some_and(|package| !package.valid())
            })
            || self
                .images
                .iter()
                .any(|result| result.input.validate().is_err())
            || self
                .image_pending
                .as_ref()
                .is_some_and(|job| job.validate().is_err())
            || self
                .image_reason
                .as_ref()
                .is_some_and(|reason| reason.len() > 256)
            || self
                .reason
                .as_ref()
                .is_some_and(|reason| reason.len() > 256)
            || self.retained.iter().any(|release| !release.valid())
            || self
                .candidate
                .as_ref()
                .is_some_and(|candidate| !candidate.valid())
            || self
                .available
                .as_ref()
                .is_some_and(|candidate| !candidate.valid())
            || self
                .retired
                .as_ref()
                .is_some_and(|candidate| !candidate.valid())
        {
            return Err(storage_error());
        }
        Ok(())
    }

    /// Checks are shared. The shortest enabled registration cadence wins, and
    /// changing/removing that registration takes effect on the next owner tick.
    pub fn due(&self, now: u64, interval_hours: Option<u64>) -> bool {
        self.manual_check
            || interval_hours.is_some_and(|hours| {
                self.last_check
                    .is_none_or(|last| now >= last.saturating_add(hours * 3600))
            })
    }

    pub fn begin(&mut self, now: u64) {
        self.last_check = Some(now);
        self.manual_check = false;
        self.phase = CodexUpdatePhase::Downloading;
        self.reason = None;
        self.image_attempts.clear();
        self.image_cleanup_attempts.clear();
    }

    pub fn fail(&mut self, reason: &str) {
        self.phase = CodexUpdatePhase::Failed;
        self.reason = Some(reason.to_owned());
    }

    /// Reserve metadata before publishing bytes, so every possible artifact
    /// remains attributable after a crash. Callers persist this state first.
    pub fn reserve(
        &mut self,
        release: &OfficialCodexRelease,
    ) -> Result<Option<OfficialCodexRelease>, HostControlError> {
        if self.retained.contains(release) {
            return Ok(None);
        }
        let discarded = if self.retained.len() == MAX_RETAINED_PACKAGES {
            let index = self
                .retained
                .iter()
                .position(|entry| {
                    Some(&entry.package_digest) != self.working.as_ref()
                        && self
                            .image_pending
                            .as_ref()
                            .is_none_or(|job| job.package_digest != entry.package_digest)
                })
                .ok_or_else(|| {
                    HostControlError::invalid(
                        "all retained Codex packages are required by pending work",
                    )
                })?;
            Some(self.retained.remove(index))
        } else {
            None
        };
        self.retained.push(release.clone());
        self.retired = discarded.clone();
        Ok(discarded)
    }

    pub fn staged(&mut self, release: OfficialCodexRelease) {
        self.candidate = Some(release);
        self.phase = CodexUpdatePhase::Staged;
        self.reason = None;
    }

    pub fn matching_image(&self, parent: &Digest) -> Option<crate::ContainerImage> {
        let candidate = self.candidate.as_ref()?;
        self.images
            .iter()
            .find(|result| {
                result.input.parent == *parent
                    && result.input.package_digest == candidate.package_digest
                    && result.input.release == candidate.release
                    && result.input.architecture == candidate.architecture
                    && result.input.recipe_version == 1
            })
            .and_then(|result| crate::ContainerImage::new(result.image.as_str()).ok())
    }

    pub fn recover(&mut self, root: &Path) -> Result<bool, HostControlError> {
        if !matches!(
            self.phase,
            CodexUpdatePhase::Downloading | CodexUpdatePhase::Available
        ) {
            return Ok(false);
        }
        // Recovery does not hash large archives on the lifecycle owner's startup
        // path. Consumers rehash a previously selected candidate; a worker can
        // rediscover an interrupted publication at the next admitted check.
        remove_regular(&partial_path(root))?;
        self.fail("package preparation was interrupted; retry at the configured cadence or request an update");
        Ok(true)
    }
}

pub(crate) enum PreparationEvent {
    Available(OfficialCodexRelease),
    Downloading,
    Ready {
        release: OfficialCodexRelease,
        downloaded: bool,
    },
    Failed(&'static str),
}

pub(crate) struct ImageEvent {
    pub result: Result<Option<CodexImageResult>, &'static str>,
    pub cleanup_complete: bool,
}

#[derive(Default)]
pub(crate) struct PackageWorker {
    receiver: Option<Receiver<PreparationEvent>>,
    pub policies: BTreeMap<Id, u64>,
    pub image_parents: BTreeMap<Id, crate::ContainerImage>,
    pub baselines: BTreeMap<Id, Digest>,
    pub builder: Option<crate::ContainerImage>,
    image_receiver: Option<Receiver<ImageEvent>>,
}

impl PackageWorker {
    pub fn register(&mut self, project: &crate::PreparedProject) -> Result<(), HostControlError> {
        let id = Id::new(project.configuration.project_id())?;
        self.baselines.insert(id.clone(), project.image.digest());
        if project.configuration.codex_auto_update_enabled() {
            self.policies.insert(
                id.clone(),
                project.configuration.codex_update_interval_hours(),
            );
        } else {
            self.policies.remove(&id);
        }
        if project.codex_image_refresh_allowed && project.configuration.codex_auto_update_enabled()
        {
            self.image_parents.insert(id, project.image.clone());
        } else {
            self.image_parents.remove(&id);
        }
        Ok(())
    }

    pub fn interval(&self) -> Option<u64> {
        self.policies.values().copied().min()
    }

    pub fn image_busy(&self) -> bool {
        self.image_receiver.is_some()
    }

    pub fn start_image(
        &mut self,
        root: PathBuf,
        release: OfficialCodexRelease,
        request: CodexImageJob,
    ) -> Result<(), HostControlError> {
        let builder = self.builder.clone().ok_or_else(storage_error)?;
        if self.image_busy() {
            return Err(storage_error());
        }
        let (sender, receiver) = mpsc::sync_channel(1);
        thread::Builder::new().name("codex-image-preparation".to_owned()).spawn(move || {
            let attempted = read_archive(&root, &release)
                .and_then(|package| crate::codex_image_job::run_container(&builder, request.clone(), package))
                .map(Some);
            let recovered = attempted.or_else(|_| crate::codex_image_job::recover_job(&request));
            let cleanup_complete = recovered.is_ok();
            let result = recovered
                .and_then(|result| result.ok_or_else(storage_error).map(Some))
                .map_err(|_| "optional image preparation failed; inspect the builder image, engine and available storage");
            let _ = sender.send(ImageEvent { result, cleanup_complete });
        }).map_err(|_| HostControlError::backend_failure(true))?;
        self.image_receiver = Some(receiver);
        Ok(())
    }

    pub fn recover_image(&mut self, request: CodexImageJob) -> Result<(), HostControlError> {
        if self.image_busy() {
            return Err(storage_error());
        }
        let (sender, receiver) = mpsc::sync_channel(1);
        thread::Builder::new().name("codex-image-recovery".to_owned()).spawn(move || {
            let recovered = crate::codex_image_job::recover_job(&request);
            let cleanup_complete = recovered.is_ok();
            let result = recovered.and_then(|result| result.ok_or_else(storage_error).map(Some))
                .map_err(|_| "optional image preparation was interrupted; cleanup must finish before another job");
            let _ = sender.send(ImageEvent { result, cleanup_complete });
        }).map_err(|_| HostControlError::backend_failure(true))?;
        self.image_receiver = Some(receiver);
        Ok(())
    }

    pub fn cleanup_image(&mut self, result: CodexImageResult) -> Result<(), HostControlError> {
        if self.image_busy() {
            return Err(storage_error());
        }
        let (sender, receiver) = mpsc::sync_channel(1);
        thread::Builder::new().name("codex-image-cleanup".to_owned()).spawn(move || {
            let result = crate::codex_image_job::remove_unused(&result).map(|()| None)
                .map_err(|_| "image cleanup deferred: an artifact is in use, has another owner reference, or the engine is unavailable");
            let cleanup_complete = result.is_ok();
            let _ = sender.send(ImageEvent { result, cleanup_complete });
        }).map_err(|_| HostControlError::backend_failure(true))?;
        self.image_receiver = Some(receiver);
        Ok(())
    }

    pub fn poll_image(&mut self) -> Option<ImageEvent> {
        match self.image_receiver.as_ref()?.try_recv() {
            Ok(result) => {
                self.image_receiver = None;
                Some(result)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.image_receiver = None;
                Some(ImageEvent {
                    result: Err("optional image preparation stopped unexpectedly"),
                    cleanup_complete: false,
                })
            }
        }
    }

    pub fn busy(&self) -> bool {
        self.receiver.is_some()
    }

    pub fn start<R: spacesuit_core::backend::RuntimeResources>(
        &mut self,
        root: PathBuf,
        mut provider: Box<dyn spacesuit_core::backend::RuntimeProvider<ResourceSet = R>>,
        retained: Vec<OfficialCodexRelease>,
    ) -> Result<(), HostControlError> {
        self.start_using(
            root,
            retained,
            move || {
                use spacesuit_core::backend::RuntimeDiscovery;
                let architecture = provider
                    .discover()
                    .map_err(|_| codex_update::CodexUpdateCheckError::EngineUnavailable)?
                    .architecture();
                codex_update::latest(architecture)
            },
            codex_update::download,
        )
    }

    fn start_using(
        &mut self,
        root: PathBuf,
        retained: Vec<OfficialCodexRelease>,
        latest: impl FnOnce() -> Result<OfficialCodexRelease, codex_update::CodexUpdateCheckError>
        + Send
        + 'static,
        download: impl FnOnce(
            &OfficialCodexRelease,
        ) -> Result<Vec<u8>, codex_update::CodexUpdateCheckError>
        + Send
        + 'static,
    ) -> Result<(), HostControlError> {
        if self.busy() {
            return Err(storage_error());
        }
        let (sender, receiver) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("codex-package-preparation".to_owned())
            .spawn(move || {
                let result = (|| {
                    let release = latest().map_err(|error| error.message())?;
                    if !release.valid() {
                        return Err("the official Codex release metadata or package is invalid");
                    }
                    sender
                        .send(PreparationEvent::Available(release.clone()))
                        .map_err(|_| "preparation owner stopped")?;
                    if retained.contains(&release) && read_archive(&root, &release).is_ok() {
                        return Ok((release, false));
                    }
                    sender
                        .send(PreparationEvent::Downloading)
                        .map_err(|_| "preparation owner stopped")?;
                    let archive = download(&release).map_err(|error| error.message())?;
                    crate::runtime_control::write_new_file(&partial_path(&root), &archive)
                        .map_err(|_| "the package cache is unavailable or full")?;
                    Ok((release, true))
                })();
                let event = match result {
                    Ok((release, downloaded)) => PreparationEvent::Ready {
                        release,
                        downloaded,
                    },
                    Err(reason) => PreparationEvent::Failed(reason),
                };
                let _ = sender.send(event);
            })
            .map_err(|_| HostControlError::backend_failure(true))?;
        self.receiver = Some(receiver);
        Ok(())
    }

    pub fn poll(&mut self) -> Option<PreparationEvent> {
        let result = self.receiver.as_ref()?.try_recv();
        match result {
            Ok(event) => {
                if matches!(
                    event,
                    PreparationEvent::Ready { .. } | PreparationEvent::Failed(_)
                ) {
                    self.receiver = None;
                }
                Some(event)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.receiver = None;
                Some(PreparationEvent::Failed(
                    "package preparation stopped unexpectedly",
                ))
            }
        }
    }
}

pub(crate) fn cache_root(root: &Path) -> PathBuf {
    root.join("codex-packages")
}
fn partial_path(root: &Path) -> PathBuf {
    root.join("package.part")
}
fn archive_path(root: &Path, release: &OfficialCodexRelease) -> PathBuf {
    root.join(format!("{}.tar.gz", &release.package_digest.as_str()[7..]))
}

pub(crate) fn read_archive(
    root: &Path,
    release: &OfficialCodexRelease,
) -> Result<Vec<u8>, HostControlError> {
    check_root(root)?;
    if !release.valid() {
        return Err(storage_error());
    }
    let path = archive_path(root, release);
    let metadata = fs::symlink_metadata(&path).map_err(|_| storage_error())?;
    if metadata.file_type().is_symlink()
        || !metadata.is_file()
        || metadata.len() > MAXIMUM_PACKAGE_BYTES as u64
    {
        return Err(storage_error());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(|_| storage_error())?
        .take(MAXIMUM_PACKAGE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| storage_error())?;
    if bytes.is_empty()
        || bytes.len() > MAXIMUM_PACKAGE_BYTES
        || Digest::of_bytes(&bytes) != release.package_digest
    {
        return Err(storage_error());
    }
    Ok(bytes)
}

pub(crate) fn publish_archive(
    root: &Path,
    release: &OfficialCodexRelease,
) -> Result<(), HostControlError> {
    check_root(root)?;
    let path = archive_path(root, release);
    // Ready(downloaded=true) means the worker verified and synced this stage.
    // A prior corrupt regular archive may be replaced; links are never followed.
    let metadata = fs::symlink_metadata(partial_path(root)).map_err(|_| storage_error())?;
    if metadata.file_type().is_symlink()
        || !metadata.is_file()
        || metadata.len() > MAXIMUM_PACKAGE_BYTES as u64
    {
        return Err(storage_error());
    }
    remove_regular(&path)?;
    fs::rename(partial_path(root), &path).map_err(|_| storage_error())?;
    crate::runtime_control::sync_directory(root)
}

pub(crate) fn remove_archive(
    root: &Path,
    release: &OfficialCodexRelease,
) -> Result<(), HostControlError> {
    check_root(root)?;
    remove_regular(&archive_path(root, release))
}

pub(crate) fn remove_partial(root: &Path) -> Result<(), HostControlError> {
    check_root(root)?;
    remove_regular(&partial_path(root))
}

fn check_root(root: &Path) -> Result<(), HostControlError> {
    let metadata = fs::symlink_metadata(root).map_err(|_| storage_error())?;
    if metadata.is_dir() && !metadata.file_type().is_symlink() {
        Ok(())
    } else {
        Err(storage_error())
    }
}

fn remove_regular(path: &Path) -> Result<(), HostControlError> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => {
            fs::remove_file(path).map_err(|_| storage_error())
        }
        _ => Err(storage_error()),
    }
}

fn storage_error() -> HostControlError {
    HostControlError::invalid("Codex package cache is unavailable, unsafe or invalid")
}

#[cfg(test)]
pub(crate) fn test_release(release: &str, bytes: &[u8]) -> OfficialCodexRelease {
    serde_json::from_value(serde_json::json!({
        "release":release, "architecture":"amd64", "package_digest":Digest::of_bytes(bytes),
        "package_url":format!("https://github.com/openai/codex/releases/download/rust-v{release}/codex-package-x86_64-unknown-linux-musl.tar.gz"),
    })).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TargetArchitecture;

    fn job(release: &OfficialCodexRelease) -> CodexImageJob {
        CodexImageJob {
            parent: Digest::of_text("parent"),
            release: release.release.clone(),
            architecture: release.architecture,
            package_digest: release.package_digest.clone(),
            recipe_version: 1,
        }
    }

    #[test]
    fn retained_packages_protect_admitted_activation_and_image_work() {
        let first = test_release("1.0.0", b"first");
        let second = test_release("1.1.0", b"second");
        let third = test_release("1.2.0", b"third");
        let mut state = PreparationState::default();
        state.reserve(&first).unwrap();
        state.reserve(&second).unwrap();
        state.working = Some(first.package_digest.clone());
        state.image_pending = Some(job(&second));
        assert!(state.reserve(&third).is_err());
        assert_eq!(state.retained, [first.clone(), second.clone()]);
        state.image_pending = None;
        assert_eq!(state.reserve(&third).unwrap(), Some(second));
        assert_eq!(state.retained, [first, third]);
        state.validate().unwrap();
    }

    #[test]
    fn image_reuse_requires_every_input_identity() {
        let release = test_release("1.2.3", b"package");
        let request = job(&release);
        let image = Digest::of_text("verified-image");
        let mut state = PreparationState {
            candidate: Some(release),
            images: vec![CodexImageResult {
                input: request.clone(),
                image: image.clone(),
            }],
            ..Default::default()
        };
        assert_eq!(
            state.matching_image(&request.parent).unwrap().digest(),
            image
        );
        assert!(
            state
                .matching_image(&Digest::of_text("changed-parent"))
                .is_none()
        );
        for index in 0..4 {
            state.images[0].input = request.clone();
            match index {
                0 => state.images[0].input.release = "1.2.4".to_owned(),
                1 => state.images[0].input.package_digest = Digest::of_text("changed"),
                2 => state.images[0].input.architecture = TargetArchitecture::Arm64,
                _ => state.images[0].input.recipe_version = 2,
            }
            assert!(state.matching_image(&request.parent).is_none());
        }
    }

    #[test]
    fn worker_coalesces_checks_reuses_verified_bytes_and_rejects_corruption() {
        let root = std::env::temp_dir().join(format!(
            "spacesuit-codex-cache-{}-{}",
            std::process::id(),
            jiff::Timestamp::now().as_nanosecond()
        ));
        fs::create_dir(&root).unwrap();
        let release = test_release("1.2.3", b"package");
        let mut worker = PackageWorker::default();
        let expected = release.clone();
        worker
            .start_using(
                root.clone(),
                vec![],
                move || Ok(expected),
                |_| Ok(b"package".to_vec()),
            )
            .unwrap();
        assert!(
            worker
                .start_using(
                    root.clone(),
                    vec![],
                    || panic!("duplicate check"),
                    |_| panic!("duplicate download")
                )
                .is_err()
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut downloaded = None;
        while worker.busy() && std::time::Instant::now() < deadline {
            if let Some(PreparationEvent::Ready {
                downloaded: value, ..
            }) = worker.poll()
            {
                downloaded = Some(value);
            }
            thread::yield_now();
        }
        assert_eq!(downloaded, Some(true));
        publish_archive(&root, &release).unwrap();
        let mut state = PreparationState {
            last_check: Some(100),
            candidate: Some(release.clone()),
            retained: vec![release.clone()],
            phase: CodexUpdatePhase::Downloading,
            ..Default::default()
        };
        crate::runtime_control::write_new_file(&partial_path(&root), b"partial").unwrap();
        state.recover(&root).unwrap();
        assert!(!partial_path(&root).exists());
        let restored: PreparationState =
            serde_json::from_slice(&serde_json::to_vec(&state).unwrap()).unwrap();
        assert!(!restored.due(101, Some(24)));
        assert_eq!(read_archive(&root, &release).unwrap(), b"package");
        let expected = release.clone();
        worker
            .start_using(
                root.clone(),
                vec![release.clone()],
                move || Ok(expected),
                |_| panic!("verified cache should be reused"),
            )
            .unwrap();
        let mut reused = false;
        while worker.busy() && std::time::Instant::now() < deadline {
            if let Some(PreparationEvent::Ready { downloaded, .. }) = worker.poll() {
                reused = !downloaded;
            }
            thread::yield_now();
        }
        assert!(reused);
        fs::write(archive_path(&root, &release), b"corrupt").unwrap();
        assert!(read_archive(&root, &release).is_err());
        let expected = release.clone();
        worker
            .start_using(
                root.clone(),
                vec![release.clone()],
                move || Ok(expected),
                |_| Ok(b"package".to_vec()),
            )
            .unwrap();
        let mut repaired = false;
        while worker.busy() && std::time::Instant::now() < deadline {
            if let Some(PreparationEvent::Ready { downloaded, .. }) = worker.poll() {
                repaired = downloaded;
            }
            thread::yield_now();
        }
        assert!(repaired);
        publish_archive(&root, &release).unwrap();
        assert_eq!(read_archive(&root, &release).unwrap(), b"package");
        fs::remove_dir_all(root).unwrap();
    }

    // TC-ACC-HOST-CONTROL-003: policy changes and restart must not create a retry loop.
    #[test]
    fn due_checks_preserve_disable_and_apply_cadence_changes() {
        let mut state = PreparationState::default();
        assert!(!state.due(10, None));
        assert!(state.due(10, Some(24)));
        state.begin(10);
        state.fail("offline");
        assert!(!state.due(3609, Some(1)));
        assert!(state.due(3610, Some(1)));
        assert!(!state.due(3610, Some(24)));
        state.manual_check = true;
        assert!(state.due(11, None));
        state.begin(11);
        assert!(!state.manual_check);
        assert!(!state.due(12, None));
        // A backward wall-clock step cannot trigger repeated checks.
        assert!(!state.due(1, Some(1)));
    }
}
