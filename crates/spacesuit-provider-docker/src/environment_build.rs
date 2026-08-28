use std::{collections::BTreeMap, fs, path::Path, time::Duration};

use serde::Deserialize;
use spacesuit_core::{
    configuration::Digest,
    environment::{
        BuildCachePlan, BuildContext, ContextRelativePath, EnvironmentError, ImageBuildPlan,
        Platform,
    },
    process::{
        CancellationToken, NativeCommand, NativeProcessTermination, SupervisedTermination,
        SupervisionLimits,
    },
};

use crate::{ContainerImage, DockerTarget};

const CONTRACT_LABEL: &str = "io.github.littleware.spacesuit.contract";
const CONTRACT_VERSION: &str = "1";
const BUILD_PLAN_LABEL: &str = "io.github.littleware.spacesuit.build-plan";
const BUILD_ID_LABEL: &str = "io.github.littleware.spacesuit.build-id";
const MAXIMUM_OUTPUT_BYTES: u64 = 1024 * 1024;
const DOCKER_TIMEOUT: Duration = Duration::from_secs(30 * 60);

#[derive(Clone, Debug, Eq, PartialEq)]
struct CommandOutput {
    exit_code: Option<i32>,
    stdout: Vec<u8>,
}

trait DockerRunner: Send {
    fn run(&mut self, current_directory: &Path, arguments: &[String]) -> Result<CommandOutput, ()>;
}

struct NativeDockerRunner;

impl DockerRunner for NativeDockerRunner {
    fn run(&mut self, current_directory: &Path, arguments: &[String]) -> Result<CommandOutput, ()> {
        let limits =
            SupervisionLimits::new(MAXIMUM_OUTPUT_BYTES, MAXIMUM_OUTPUT_BYTES, DOCKER_TIMEOUT)
                .map_err(|_| ())?;
        let outcome = native_docker_command(current_directory, arguments)?
            .run_supervised(None, limits, CancellationToken::default())
            .map_err(|_| ())?;
        if outcome.termination != SupervisedTermination::Natural {
            return Err(());
        }
        let exit_code = match outcome.process {
            NativeProcessTermination::Exit { exit_code } => i32::try_from(exit_code).ok(),
            NativeProcessTermination::Signal { .. } => None,
        };
        Ok(CommandOutput {
            exit_code,
            stdout: outcome.stdout,
        })
    }
}

fn native_docker_command(
    current_directory: &Path,
    arguments: &[String],
) -> Result<NativeCommand, ()> {
    let mut command = NativeCommand::new("docker")
        .map_err(|_| ())?
        .args(arguments.iter().map(String::as_str))
        .current_dir(current_directory);
    for name in [
        "PATH",
        "PATHEXT",
        "SystemRoot",
        "USERPROFILE",
        "HOME",
        "DOCKER_CONFIG",
        "APPDATA",
        "LOCALAPPDATA",
        "ProgramFiles",
        "ProgramW6432",
        "CommonProgramFiles",
    ] {
        if let Some(value) = std::env::var_os(name) {
            command = command.env(name, value);
        }
    }
    Ok(command)
}

/// Resolves a configured tag or digest to the immutable local image that will
/// actually run. Launches inspect the local cache first and pull only when the
/// configured reference is absent; updating a mutable tag is explicit work.
pub struct DockerImageResolver {
    target: DockerTarget,
    runner: Box<dyn DockerRunner>,
}

impl DockerImageResolver {
    #[must_use]
    pub fn new(target: DockerTarget) -> Self {
        Self {
            target,
            runner: Box::new(NativeDockerRunner),
        }
    }

    pub fn resolve(
        &mut self,
        reference: &str,
        platform: Platform,
    ) -> Result<ContainerImage, EnvironmentError> {
        self.resolve_with_refresh(reference, platform, false)
    }

    /// Resolve a configured image and, when explicitly requested for a mutable
    /// tag, make one best-effort refresh attempt. A refresh failure never makes
    /// an already-compatible local image unusable.
    pub fn resolve_with_refresh(
        &mut self,
        reference: &str,
        platform: Platform,
        refresh_mutable_tag: bool,
    ) -> Result<ContainerImage, EnvironmentError> {
        if reference.is_empty()
            || reference.len() > 2048
            || reference
                .chars()
                .any(|character| character.is_control() || character.is_whitespace())
        {
            return Err(build_error(
                "/environment/image/reference",
                "the configured image reference is invalid",
            ));
        }
        let current_directory = std::env::current_dir().map_err(|_| {
            build_error(
                "/environment/image/reference",
                "the native working directory is unavailable",
            )
        })?;
        let mut output = self.inspect(&current_directory, reference)?;
        let local_available = output.exit_code == Some(0);
        let refresh = refresh_mutable_tag && local_available && !reference.contains("@sha256:");
        if !local_available || refresh {
            let pull = self
                .runner
                .run(
                    &current_directory,
                    &strings([
                        "--context",
                        self.target.context(),
                        "image",
                        "pull",
                        "--platform",
                        platform.as_str(),
                        reference,
                    ]),
                )
                .map_err(|_| {
                    build_error(
                        "/environment/image/reference",
                        "Docker image acquisition could not be executed",
                    )
                })?;
            if pull.exit_code != Some(0) && !local_available {
                return Err(build_error(
                    "/environment/image/reference",
                    "Docker could not acquire the configured project image",
                ));
            }
            if pull.exit_code == Some(0) {
                output = self.inspect(&current_directory, reference)?;
            }
        }
        if output.exit_code != Some(0) {
            return Err(build_error(
                "/environment/image/reference",
                "the configured project image is unavailable after acquisition",
            ));
        }
        let inspection = parse_single_inspection(&output.stdout)?;
        validated_image(&inspection, None, platform)
    }

    fn inspect(
        &mut self,
        current_directory: &Path,
        image: &str,
    ) -> Result<CommandOutput, EnvironmentError> {
        self.runner
            .run(
                current_directory,
                &strings([
                    "--context",
                    self.target.context(),
                    "image",
                    "inspect",
                    image,
                ]),
            )
            .map_err(|_| {
                build_error(
                    "/environment/image/reference",
                    "Docker image inspection could not be executed",
                )
            })
    }

    #[cfg(test)]
    fn with_runner(target: DockerTarget, runner: Box<dyn DockerRunner>) -> Self {
        Self { target, runner }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DockerProjectImage {
    image: ContainerImage,
    build_id: String,
    build_plan_digest: Digest,
    platform: Platform,
}

impl DockerProjectImage {
    #[must_use]
    pub const fn image(&self) -> &ContainerImage {
        &self.image
    }

    #[must_use]
    pub fn build_id(&self) -> &str {
        &self.build_id
    }

    #[must_use]
    pub const fn build_plan_digest(&self) -> &Digest {
        &self.build_plan_digest
    }

    #[must_use]
    pub const fn platform(&self) -> Platform {
        self.platform
    }
}

/// Builds the Dockerfile selected by the project. The Dockerfile owns its
/// `FROM`; Spacesuit never injects a hidden base image. BuildKit owns context
/// transfer, `.dockerignore`, incremental hashing, and cache reuse.
pub struct DockerProjectImageBuilder {
    target: DockerTarget,
    runner: Box<dyn DockerRunner>,
}

impl DockerProjectImageBuilder {
    #[must_use]
    pub fn new(target: DockerTarget) -> Self {
        Self {
            target,
            runner: Box::new(NativeDockerRunner),
        }
    }

    pub fn build(
        &mut self,
        context: &BuildContext,
        plan: &ImageBuildPlan,
        platform: Platform,
    ) -> Result<DockerProjectImage, EnvironmentError> {
        if !context.binds(plan) {
            return Err(build_error(
                "/environment/image/context",
                "build context is bound to a different image build plan",
            ));
        }
        self.build_from_root(context.root(), plan, platform)
    }

    fn build_from_root(
        &mut self,
        context_root: &Path,
        plan: &ImageBuildPlan,
        platform: Platform,
    ) -> Result<DockerProjectImage, EnvironmentError> {
        plan.validate()?;
        if !plan.platforms().contains(&platform) {
            return Err(build_error(
                "/environment/image/platforms",
                "selected build platform is absent from the image build plan",
            ));
        }
        if !matches!(plan.cache(), BuildCachePlan::Disabled) {
            return Err(build_error(
                "/environment/image/cache",
                "configured build cache channels are not available yet",
            ));
        }
        if !plan.secret_bindings().is_empty() || !plan.ssh_bindings().is_empty() {
            return Err(build_error(
                "/environment/image",
                "configured build channels require an opaque channel resolver",
            ));
        }

        let canonical_root = fs::canonicalize(context_root).map_err(|_| {
            build_error(
                "/environment/image/context",
                "build context is unavailable or cannot be resolved",
            )
        })?;
        let dockerfile = ContextRelativePath::parse(plan.dockerfile())?;
        dockerfile.prove_contained(&canonical_root)?;
        let build_plan_digest = plan.canonical_digest()?;
        let local_reference = local_build_reference(&build_plan_digest);
        let output = self
            .runner
            .run(
                &canonical_root,
                &build_arguments(
                    &self.target,
                    plan,
                    platform,
                    &build_plan_digest,
                    &local_reference,
                ),
            )
            .map_err(|_| build_error("/environment/image", "Docker BuildKit execution failed"))?;
        if output.exit_code != Some(0) {
            return Err(build_error(
                "/environment/image",
                "Docker BuildKit rejected the project image build",
            ));
        }
        let image_id = parse_image_id(&output.stdout)?;
        let inspected = self
            .runner
            .run(
                &canonical_root,
                &strings([
                    "--context",
                    self.target.context(),
                    "image",
                    "inspect",
                    &local_reference,
                ]),
            )
            .map_err(|_| {
                build_error(
                    "/environment/image",
                    "built image inspection could not be executed",
                )
            })?;
        if inspected.exit_code != Some(0) {
            return Err(build_error(
                "/environment/image",
                "the built project image is unavailable",
            ));
        }
        let inspection = parse_single_inspection(&inspected.stdout)?;
        let image = validated_image(&inspection, Some(&image_id), platform)?;
        let labels = inspection.config.labels.as_ref();
        if labels.is_none_or(|labels| {
            labels.get(BUILD_PLAN_LABEL) != Some(&build_plan_digest.to_string())
                || labels
                    .get(BUILD_ID_LABEL)
                    .is_none_or(|value| value != plan.build_id())
        }) {
            return Err(build_error(
                "/environment/image",
                "the built project image is not bound to its build plan",
            ));
        }
        Ok(DockerProjectImage {
            image,
            build_id: plan.build_id().to_owned(),
            build_plan_digest,
            platform,
        })
    }

    #[cfg(test)]
    fn with_runner(target: DockerTarget, runner: Box<dyn DockerRunner>) -> Self {
        Self { target, runner }
    }
}

fn build_arguments(
    target: &DockerTarget,
    plan: &ImageBuildPlan,
    platform: Platform,
    build_plan_digest: &Digest,
    local_reference: &str,
) -> Vec<String> {
    let mut arguments = strings([
        "--context",
        target.context(),
        "buildx",
        "build",
        "--quiet",
        "--load",
        "--platform",
        platform.as_str(),
        "--file",
        plan.dockerfile(),
        "--tag",
        local_reference,
    ]);
    arguments.extend([
        "--label".to_owned(),
        format!("{BUILD_PLAN_LABEL}={build_plan_digest}"),
        "--label".to_owned(),
        format!("{BUILD_ID_LABEL}={}", plan.build_id()),
    ]);
    if let Some(target) = plan.target() {
        arguments.extend(["--target".to_owned(), target.to_owned()]);
    }
    arguments.push(".".to_owned());
    arguments
}

fn local_build_reference(build_plan_digest: &Digest) -> String {
    format!(
        "spacesuit-project:{}",
        &build_plan_digest
            .as_str()
            .strip_prefix("sha256:")
            .expect("a validated digest has the sha256 prefix")[..24]
    )
}

fn parse_single_inspection(stdout: &[u8]) -> Result<DockerImageInspection, EnvironmentError> {
    let mut inspections: Vec<DockerImageInspection> =
        serde_json::from_slice(stdout).map_err(|_| {
            build_error(
                "/environment/image",
                "Docker image inspection was not valid structured output",
            )
        })?;
    if inspections.len() != 1 {
        return Err(build_error(
            "/environment/image",
            "Docker image inspection did not return one exact image",
        ));
    }
    Ok(inspections.pop().expect("inspection length is exactly one"))
}

fn validated_image(
    inspection: &DockerImageInspection,
    expected_image_id: Option<&str>,
    platform: Platform,
) -> Result<ContainerImage, EnvironmentError> {
    let expected_architecture = match platform {
        Platform::LinuxAmd64 => "amd64",
        Platform::LinuxArm64 => "arm64",
    };
    let matches = expected_image_id.is_none_or(|expected| inspection.id == expected)
        && inspection.operating_system == "linux"
        && inspection.architecture == expected_architecture
        && inspection.config.labels.as_ref().is_some_and(|labels| {
            labels.get(CONTRACT_LABEL).map(String::as_str) == Some(CONTRACT_VERSION)
        });
    if !matches {
        return Err(build_error(
            "/environment/image",
            "the selected image is incompatible with the Spacesuit runtime contract",
        ));
    }
    ContainerImage::new(inspection.id.clone()).map_err(|_| {
        build_error(
            "/environment/image",
            "Docker returned an invalid immutable image identity",
        )
    })
}

fn parse_image_id(stdout: &[u8]) -> Result<String, EnvironmentError> {
    let value = std::str::from_utf8(stdout).map_err(|_| {
        build_error(
            "/environment/image",
            "Docker BuildKit returned a non-text image identity",
        )
    })?;
    let mut tokens = value.split_ascii_whitespace();
    let image_id = tokens.next().ok_or_else(|| {
        build_error(
            "/environment/image",
            "Docker BuildKit returned no immutable image identity",
        )
    })?;
    if tokens.next().is_some() || Digest::try_from(image_id.to_owned()).is_err() {
        return Err(build_error(
            "/environment/image",
            "Docker BuildKit returned an ambiguous image identity",
        ));
    }
    Ok(image_id.to_owned())
}

#[derive(Deserialize)]
struct DockerImageInspection {
    #[serde(rename = "Id")]
    id: String,
    #[serde(rename = "Architecture")]
    architecture: String,
    #[serde(rename = "Os")]
    operating_system: String,
    #[serde(rename = "Config")]
    config: DockerImageConfig,
}

#[derive(Deserialize)]
struct DockerImageConfig {
    #[serde(rename = "Labels")]
    labels: Option<BTreeMap<String, String>>,
}

fn strings<const N: usize>(values: [&str; N]) -> Vec<String> {
    values.into_iter().map(str::to_owned).collect()
}

const fn build_error(field: &'static str, message: &'static str) -> EnvironmentError {
    EnvironmentError::build(field, message)
}

#[cfg(test)]
mod tests {
    use std::{
        collections::VecDeque,
        fs,
        path::{Path, PathBuf},
        sync::{Arc, Mutex},
        time::{SystemTime, UNIX_EPOCH},
    };

    use serde_json::json;
    use spacesuit_core::environment::{ImageBuildPlan, Platform};

    use super::{
        BUILD_ID_LABEL, BUILD_PLAN_LABEL, CONTRACT_LABEL, CONTRACT_VERSION, CommandOutput,
        DockerImageResolver, DockerProjectImageBuilder, DockerRunner,
    };
    use crate::{DockerProduct, DockerTarget};

    type Calls = Arc<Mutex<Vec<Vec<String>>>>;

    struct FakeRunner {
        outputs: VecDeque<Result<CommandOutput, ()>>,
        calls: Calls,
    }

    impl DockerRunner for FakeRunner {
        fn run(&mut self, _: &Path, arguments: &[String]) -> Result<CommandOutput, ()> {
            self.calls.lock().unwrap().push(arguments.to_vec());
            self.outputs.pop_front().expect("unexpected Docker call")
        }
    }

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let serial = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "spacesuit-image-test-{}-{serial}",
                std::process::id()
            ));
            fs::create_dir(&path).unwrap();
            fs::write(path.join("Dockerfile"), "FROM scratch\n").unwrap();
            Self(path)
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    fn target() -> DockerTarget {
        DockerTarget::new(DockerProduct::DockerDesktop, "desktop-linux").unwrap()
    }

    fn image_inspection(id: &str, labels: serde_json::Value) -> Vec<u8> {
        serde_json::to_vec(&json!([{
            "Id": id,
            "Architecture": "amd64",
            "Os": "linux",
            "Config": {"Labels": labels}
        }]))
        .unwrap()
    }

    fn output(exit_code: i32, stdout: Vec<u8>) -> Result<CommandOutput, ()> {
        Ok(CommandOutput {
            exit_code: Some(exit_code),
            stdout,
        })
    }

    #[test]
    fn resolver_uses_a_compatible_local_image_without_a_network_lookup() {
        let id = format!("sha256:{}", "a".repeat(64));
        let calls = Arc::new(Mutex::new(Vec::new()));
        let runner = FakeRunner {
            outputs: VecDeque::from([output(
                0,
                image_inspection(&id, json!({CONTRACT_LABEL: CONTRACT_VERSION})),
            )]),
            calls: Arc::clone(&calls),
        };
        let image = DockerImageResolver::with_runner(target(), Box::new(runner))
            .resolve("ghcr.io/example/spacesuit:latest", Platform::LinuxAmd64)
            .unwrap();
        assert_eq!(image.as_str(), id);
        assert_eq!(calls.lock().unwrap().len(), 1);
    }

    #[test]
    fn resolver_pulls_only_when_the_configured_reference_is_absent() {
        let id = format!("sha256:{}", "a".repeat(64));
        let calls = Arc::new(Mutex::new(Vec::new()));
        let runner = FakeRunner {
            outputs: VecDeque::from([
                output(1, Vec::new()),
                output(0, Vec::new()),
                output(
                    0,
                    image_inspection(&id, json!({CONTRACT_LABEL: CONTRACT_VERSION})),
                ),
            ]),
            calls: Arc::clone(&calls),
        };
        DockerImageResolver::with_runner(target(), Box::new(runner))
            .resolve("ghcr.io/example/spacesuit:latest", Platform::LinuxAmd64)
            .unwrap();
        let calls = calls.lock().unwrap();
        assert_eq!(calls.len(), 3);
        assert!(calls[1].windows(2).any(|pair| pair == ["image", "pull"]));
    }

    #[test]
    fn requested_mutable_tag_refresh_reinspects_the_pulled_image() {
        let old_id = format!("sha256:{}", "a".repeat(64));
        let new_id = format!("sha256:{}", "b".repeat(64));
        let calls = Arc::new(Mutex::new(Vec::new()));
        let runner = FakeRunner {
            outputs: VecDeque::from([
                output(
                    0,
                    image_inspection(&old_id, json!({CONTRACT_LABEL: CONTRACT_VERSION})),
                ),
                output(0, Vec::new()),
                output(
                    0,
                    image_inspection(&new_id, json!({CONTRACT_LABEL: CONTRACT_VERSION})),
                ),
            ]),
            calls: Arc::clone(&calls),
        };
        let image = DockerImageResolver::with_runner(target(), Box::new(runner))
            .resolve_with_refresh(
                "ghcr.io/example/spacesuit:latest",
                Platform::LinuxAmd64,
                true,
            )
            .unwrap();
        assert_eq!(image.as_str(), new_id);
        assert_eq!(calls.lock().unwrap().len(), 3);
    }

    #[test]
    fn failed_optional_refresh_keeps_the_compatible_local_image() {
        let id = format!("sha256:{}", "a".repeat(64));
        let calls = Arc::new(Mutex::new(Vec::new()));
        let runner = FakeRunner {
            outputs: VecDeque::from([
                output(
                    0,
                    image_inspection(&id, json!({CONTRACT_LABEL: CONTRACT_VERSION})),
                ),
                output(1, Vec::new()),
            ]),
            calls: Arc::clone(&calls),
        };
        let image = DockerImageResolver::with_runner(target(), Box::new(runner))
            .resolve_with_refresh(
                "ghcr.io/example/spacesuit:latest",
                Platform::LinuxAmd64,
                true,
            )
            .unwrap();
        assert_eq!(image.as_str(), id);
        assert_eq!(calls.lock().unwrap().len(), 2);
    }

    #[test]
    fn digest_references_are_never_refreshed() {
        let id = format!("sha256:{}", "a".repeat(64));
        let reference = format!("ghcr.io/example/spacesuit@{id}");
        let calls = Arc::new(Mutex::new(Vec::new()));
        let runner = FakeRunner {
            outputs: VecDeque::from([output(
                0,
                image_inspection(&id, json!({CONTRACT_LABEL: CONTRACT_VERSION})),
            )]),
            calls: Arc::clone(&calls),
        };
        DockerImageResolver::with_runner(target(), Box::new(runner))
            .resolve_with_refresh(&reference, Platform::LinuxAmd64, true)
            .unwrap();
        assert_eq!(calls.lock().unwrap().len(), 1);
    }

    #[test]
    fn project_build_uses_the_project_dockerfile_without_a_hidden_base() {
        let directory = TestDirectory::new();
        let plan: ImageBuildPlan = serde_json::from_value(json!({
            "buildId": "build-test",
            "contextRef": format!("sha256:{}", "a".repeat(64)),
            "dockerfile": "Dockerfile",
            "platforms": ["linux/amd64", "linux/arm64"],
            "cache": {"mode": "disabled"},
            "secretBindings": [],
            "sshBindings": [],
            "resources": {
                "cpuMilli": 1000,
                "memoryBytes": 1048576,
                "processLimit": 64,
                "storageBytes": 1048576
            }
        }))
        .unwrap();
        let digest = plan.canonical_digest().unwrap();
        let id = format!("sha256:{}", "b".repeat(64));
        let calls = Arc::new(Mutex::new(Vec::new()));
        let runner = FakeRunner {
            outputs: VecDeque::from([
                output(0, format!("{id}\n").into_bytes()),
                output(
                    0,
                    image_inspection(
                        &id,
                        json!({
                            CONTRACT_LABEL: CONTRACT_VERSION,
                            BUILD_PLAN_LABEL: digest.to_string(),
                            BUILD_ID_LABEL: plan.build_id()
                        }),
                    ),
                ),
            ]),
            calls: Arc::clone(&calls),
        };
        let mut builder = DockerProjectImageBuilder::with_runner(target(), Box::new(runner));
        let image = builder
            .build_from_root(&directory.0, &plan, Platform::LinuxAmd64)
            .unwrap();
        assert_eq!(image.image().as_str(), id);
        let calls = calls.lock().unwrap();
        assert_eq!(calls.len(), 2);
        assert!(!calls[0].iter().any(|argument| argument == "--build-arg"));
        assert!(!calls[0].iter().any(|argument| {
            argument.starts_with("--provenance") || argument.starts_with("--sbom")
        }));
    }
}
