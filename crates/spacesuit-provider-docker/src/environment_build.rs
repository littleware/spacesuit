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

const BUILD_PLAN_LABEL: &str = "io.github.littleware.spacesuit.build-plan";
const BUILD_ID_LABEL: &str = "io.github.littleware.spacesuit.build-id";
const NETWORK_HELPER_LABEL: &str = "io.github.littleware.spacesuit.network-helper";
const NETWORK_HELPER_DOCKERFILE: &str = include_str!("../../../images/network-helper/Dockerfile");
const MAXIMUM_OUTPUT_BYTES: u64 = 1024 * 1024;
const BUILD_TIMEOUT: Duration = Duration::from_secs(30 * 60);

#[derive(Clone, Debug, Eq, PartialEq)]
struct CommandOutput {
    exit_code: Option<i32>,
    stdout: Vec<u8>,
}

trait DockerBuildRunner: Send {
    fn run(&mut self, current_directory: &Path, arguments: &[String]) -> Result<CommandOutput, ()>;
}

struct NativeDockerBuildRunner;

impl DockerBuildRunner for NativeDockerBuildRunner {
    fn run(&mut self, current_directory: &Path, arguments: &[String]) -> Result<CommandOutput, ()> {
        let limits =
            SupervisionLimits::new(MAXIMUM_OUTPUT_BYTES, MAXIMUM_OUTPUT_BYTES, BUILD_TIMEOUT)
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

/// One immutable image produced by an exact typed project build plan.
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

/// Executes only the supported credential-free project-build slice. Opaque
/// cache and credential handles are rejected until their owning resolver can
/// supply them without exposing values to argv, logs, or the build context.
pub struct DockerProjectImageBuilder {
    target: DockerTarget,
    runner: Box<dyn DockerBuildRunner>,
}

/// Builds or reuses the small immutable helper used only to install and
/// inspect the primary container's network-namespace rules.
pub struct DockerNetworkHelperImageBuilder {
    target: DockerTarget,
    runner: Box<dyn DockerBuildRunner>,
}

impl DockerNetworkHelperImageBuilder {
    #[must_use]
    pub fn new(target: DockerTarget) -> Self {
        Self {
            target,
            runner: Box::new(NativeDockerBuildRunner),
        }
    }

    pub fn build(&mut self, platform: Platform) -> Result<ContainerImage, EnvironmentError> {
        let helper_digest = Digest::of_text(&format!(
            "network-helper-v1\n{}\n{NETWORK_HELPER_DOCKERFILE}",
            platform.as_str()
        ));
        let reference = format!(
            "spacesuit-network-helper:{}",
            helper_digest
                .as_str()
                .strip_prefix("sha256:")
                .expect("a digest always has its algorithm prefix")
        );
        let current_directory = std::env::current_dir().map_err(|_| {
            build_error(
                "/network/helperImage",
                "the native working directory is unavailable",
            )
        })?;
        let inspected = self.inspect(&current_directory, &reference)?;
        if inspected.exit_code == Some(0) {
            let inspection = parse_single_inspection(&inspected.stdout)?;
            return network_helper_image(&inspection, None, platform, &helper_digest);
        }

        let context = NetworkHelperBuildContext::create(NETWORK_HELPER_DOCKERFILE)?;
        let arguments =
            network_helper_build_arguments(&self.target, platform, &helper_digest, &reference);
        let output = self.runner.run(&context.path, &arguments).map_err(|_| {
            build_error(
                "/network/helperImage",
                "Docker BuildKit execution failed for the network helper",
            )
        })?;
        if output.exit_code != Some(0) {
            return Err(build_error(
                "/network/helperImage",
                "Docker BuildKit rejected the network helper image build",
            ));
        }
        let image_id = parse_image_id(&output.stdout)?;
        let inspected = self.inspect(&context.path, &reference)?;
        if inspected.exit_code != Some(0) {
            return Err(build_error(
                "/network/helperImage",
                "the built network helper image is unavailable",
            ));
        }
        let inspection = parse_single_inspection(&inspected.stdout)?;
        network_helper_image(&inspection, Some(&image_id), platform, &helper_digest)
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
                    "/network/helperImage",
                    "network helper image inspection could not be executed",
                )
            })
    }
}

struct NetworkHelperBuildContext {
    path: std::path::PathBuf,
}

impl NetworkHelperBuildContext {
    fn create(dockerfile: &str) -> Result<Self, EnvironmentError> {
        let nonce = Digest::of_text(&format!(
            "{}:{}",
            std::process::id(),
            jiff::Timestamp::now()
        ));
        let path = std::env::temp_dir().join(format!(
            "spacesuit-network-helper-{}",
            &nonce.as_str()[7..31]
        ));
        fs::create_dir(&path).map_err(|_| {
            build_error(
                "/network/helperImage",
                "a temporary network helper build context could not be created",
            )
        })?;
        if fs::write(path.join("Dockerfile"), dockerfile.as_bytes()).is_err() {
            let _ = fs::remove_dir(&path);
            return Err(build_error(
                "/network/helperImage",
                "the embedded network helper Dockerfile could not be materialized",
            ));
        }
        Ok(Self { path })
    }
}

impl Drop for NetworkHelperBuildContext {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.path.join("Dockerfile"));
        let _ = fs::remove_dir(&self.path);
    }
}

impl DockerProjectImageBuilder {
    #[must_use]
    pub fn new(target: DockerTarget) -> Self {
        Self {
            target,
            runner: Box::new(NativeDockerBuildRunner),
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
                "configured build cache execution is not available yet",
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
        if let Some(image_id) = self.inspect_reusable_result(
            &canonical_root,
            &local_reference,
            plan,
            platform,
            &build_plan_digest,
        )? {
            return project_image(image_id, plan, platform, build_plan_digest);
        }
        let arguments = build_arguments(
            &self.target,
            plan,
            platform,
            &build_plan_digest,
            &local_reference,
        );
        let output = self
            .runner
            .run(&canonical_root, &arguments)
            .map_err(|_| build_error("/environment/image", "Docker BuildKit execution failed"))?;
        if output.exit_code != Some(0) {
            return Err(build_error(
                "/environment/image",
                "Docker BuildKit rejected the project image build",
            ));
        }
        let image_id = parse_image_id(&output.stdout)?;
        let image = ContainerImage::new(image_id.clone()).map_err(|_| {
            build_error(
                "/environment/image",
                "Docker BuildKit returned an invalid immutable image identity",
            )
        })?;
        self.inspect_result(
            &canonical_root,
            &local_reference,
            &image_id,
            plan,
            platform,
            &build_plan_digest,
        )?;
        project_image(image.as_str().to_owned(), plan, platform, build_plan_digest)
    }

    fn inspect_reusable_result(
        &mut self,
        current_directory: &Path,
        local_reference: &str,
        plan: &ImageBuildPlan,
        platform: Platform,
        build_plan_digest: &Digest,
    ) -> Result<Option<String>, EnvironmentError> {
        let output = self.inspect(current_directory, local_reference)?;
        if output.exit_code != Some(0) {
            return Ok(None);
        }
        let inspection = parse_single_inspection(&output.stdout)?;
        if inspection_matches(&inspection, None, plan, platform, build_plan_digest) {
            ContainerImage::new(inspection.id.clone()).map_err(|_| {
                build_error(
                    "/environment/image",
                    "reusable project image has an invalid immutable identity",
                )
            })?;
            Ok(Some(inspection.id))
        } else {
            Err(build_error(
                "/environment/image",
                "the stable project-build reference does not match its exact build plan",
            ))
        }
    }

    fn inspect_result(
        &mut self,
        current_directory: &Path,
        local_reference: &str,
        image_id: &str,
        plan: &ImageBuildPlan,
        platform: Platform,
        build_plan_digest: &Digest,
    ) -> Result<(), EnvironmentError> {
        let output = self.inspect(current_directory, local_reference)?;
        if output.exit_code != Some(0) {
            return Err(build_error(
                "/environment/image",
                "built image is unavailable from the selected Docker target",
            ));
        }
        let inspection = parse_single_inspection(&output.stdout)?;
        if inspection_matches(
            &inspection,
            Some(image_id),
            plan,
            platform,
            build_plan_digest,
        ) {
            Ok(())
        } else {
            Err(build_error(
                "/environment/image",
                "built image identity, platform, or plan binding did not match",
            ))
        }
    }

    fn inspect(
        &mut self,
        current_directory: &Path,
        image: &str,
    ) -> Result<CommandOutput, EnvironmentError> {
        let arguments = strings([
            "--context",
            self.target.context(),
            "image",
            "inspect",
            image,
        ]);
        self.runner.run(current_directory, &arguments).map_err(|_| {
            build_error(
                "/environment/image",
                "built image inspection could not be executed",
            )
        })
    }

    #[cfg(test)]
    fn with_runner(target: DockerTarget, runner: Box<dyn DockerBuildRunner>) -> Self {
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
        "--provenance=mode=max",
        "--sbom=true",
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

fn network_helper_build_arguments(
    target: &DockerTarget,
    platform: Platform,
    helper_digest: &Digest,
    reference: &str,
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
        "Dockerfile",
        "--provenance=mode=max",
        "--sbom=true",
        "--tag",
        reference,
    ]);
    arguments.extend([
        "--label".to_owned(),
        format!("{NETWORK_HELPER_LABEL}={helper_digest}"),
        ".".to_owned(),
    ]);
    arguments
}

fn local_build_reference(build_plan_digest: &Digest) -> String {
    format!(
        "spacesuit-project-build:{}",
        build_plan_digest
            .as_str()
            .strip_prefix("sha256:")
            .expect("a validated digest has the sha256 prefix")
    )
}

fn parse_single_inspection(stdout: &[u8]) -> Result<DockerImageInspection, EnvironmentError> {
    let mut inspections: Vec<DockerImageInspection> =
        serde_json::from_slice(stdout).map_err(|_| {
            build_error(
                "/environment/image",
                "built image inspection was not valid structured output",
            )
        })?;
    if inspections.len() != 1 {
        return Err(build_error(
            "/environment/image",
            "built image inspection did not return one exact image",
        ));
    }
    Ok(inspections.pop().expect("inspection length is exactly one"))
}

fn inspection_matches(
    inspection: &DockerImageInspection,
    expected_image_id: Option<&str>,
    plan: &ImageBuildPlan,
    platform: Platform,
    build_plan_digest: &Digest,
) -> bool {
    let expected_architecture = match platform {
        Platform::LinuxAmd64 => "amd64",
        Platform::LinuxArm64 => "arm64",
    };
    let labels = inspection.config.labels.as_ref();
    expected_image_id.is_none_or(|expected| inspection.id == expected)
        && Digest::try_from(inspection.id.clone()).is_ok()
        && inspection.operating_system == "linux"
        && inspection.architecture == expected_architecture
        && labels.is_some_and(|labels| {
            labels.get(BUILD_PLAN_LABEL) == Some(&build_plan_digest.to_string())
                && labels
                    .get(BUILD_ID_LABEL)
                    .is_some_and(|value| value == plan.build_id())
        })
}

fn network_helper_image(
    inspection: &DockerImageInspection,
    expected_image_id: Option<&str>,
    platform: Platform,
    helper_digest: &Digest,
) -> Result<ContainerImage, EnvironmentError> {
    let expected_architecture = match platform {
        Platform::LinuxAmd64 => "amd64",
        Platform::LinuxArm64 => "arm64",
    };
    let matches = expected_image_id.is_none_or(|expected| inspection.id == expected)
        && Digest::try_from(inspection.id.clone()).is_ok()
        && inspection.operating_system == "linux"
        && inspection.architecture == expected_architecture
        && inspection.config.labels.as_ref().is_some_and(|labels| {
            labels.get(NETWORK_HELPER_LABEL) == Some(&helper_digest.to_string())
        });
    if !matches {
        return Err(build_error(
            "/network/helperImage",
            "the network helper image does not match its embedded source and platform",
        ));
    }
    ContainerImage::new(inspection.id.clone()).map_err(|_| {
        build_error(
            "/network/helperImage",
            "the network helper image has an invalid immutable identity",
        )
    })
}

fn project_image(
    image_id: String,
    plan: &ImageBuildPlan,
    platform: Platform,
    build_plan_digest: Digest,
) -> Result<DockerProjectImage, EnvironmentError> {
    let image = ContainerImage::new(image_id).map_err(|_| {
        build_error(
            "/environment/image",
            "Docker BuildKit returned an invalid immutable image identity",
        )
    })?;
    Ok(DockerProjectImage {
        image,
        build_id: plan.build_id().to_owned(),
        build_plan_digest,
        platform,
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
        process::{Command, Stdio},
        sync::{Arc, Mutex},
        time::{SystemTime, UNIX_EPOCH},
    };

    use serde_json::json;
    use spacesuit_core::{
        backend::{ProviderRequest, ProviderResponse, ProviderStatus, invoke},
        configuration::Digest,
        environment::{EnvironmentErrorCode, ImageBuildPlan, Platform},
        host_control::{Id, Journal},
        workspace::{PreparedWorkspace, WorkspacePlan},
    };

    use super::{
        BUILD_ID_LABEL, BUILD_PLAN_LABEL, CommandOutput, DockerBuildRunner,
        DockerNetworkHelperImageBuilder, DockerProjectImageBuilder, local_build_reference,
    };
    use crate::{
        CapturedExecRequest, DockerCleanupScope, DockerFoundationProvider, DockerFoundationRequest,
        DockerFoundationResponse, DockerProduct, DockerResourceSet, DockerTarget,
        EnsureWorkspaceRequest, RemoveWorkspaceRequest,
    };

    type Calls = Arc<Mutex<Vec<(PathBuf, Vec<String>)>>>;

    struct FakeRunner {
        outputs: VecDeque<Result<CommandOutput, ()>>,
        calls: Calls,
    }

    impl DockerBuildRunner for FakeRunner {
        fn run(
            &mut self,
            current_directory: &Path,
            arguments: &[String],
        ) -> Result<CommandOutput, ()> {
            self.calls
                .lock()
                .unwrap()
                .push((current_directory.to_owned(), arguments.to_vec()));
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
            let path = std::env::temp_dir()
                .join(format!("spacesuit-wp004-{}-{serial}", std::process::id()));
            fs::create_dir(&path).unwrap();
            fs::write(path.join("Dockerfile"), b"FROM scratch\n").unwrap();
            Self(path)
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    fn plan(cache: serde_json::Value) -> ImageBuildPlan {
        plan_with_id("build-test", cache)
    }

    fn plan_with_id(build_id: &str, cache: serde_json::Value) -> ImageBuildPlan {
        serde_json::from_value(json!({
            "buildId": build_id,
            "contextRef": format!("sha256:{}", "a".repeat(64)),
            "dockerfile": "Dockerfile",
            "platforms": ["linux/amd64", "linux/arm64"],
            "cache": cache,
            "secretBindings": [],
            "sshBindings": [],
            "resources": {
                "cpuMilli": 1000,
                "memoryBytes": 1048576,
                "processLimit": 64,
                "storageBytes": 1048576
            }
        }))
        .unwrap()
    }

    fn target() -> DockerTarget {
        DockerTarget::new(DockerProduct::DockerDesktop, "desktop-linux").unwrap()
    }

    #[test]
    #[ignore = "requires SPACESUIT_WP010_DOCKER_CONTEXT"]
    fn native_network_helper_build_returns_an_immutable_local_image() {
        let context = std::env::var("SPACESUIT_WP010_DOCKER_CONTEXT")
            .expect("SPACESUIT_WP010_DOCKER_CONTEXT is required");
        let target = DockerTarget::new(DockerProduct::DockerDesktop, context).unwrap();
        let image = DockerNetworkHelperImageBuilder::new(target)
            .build(Platform::LinuxAmd64)
            .unwrap();
        assert!(image.as_str().starts_with("sha256:"));
        println!("network_helper_image={}", image.as_str());
    }

    #[test]
    fn exact_build_and_inspection_return_only_the_bound_immutable_image() {
        let directory = TestDirectory::new();
        let plan = plan(json!({"mode": "disabled"}));
        let digest = plan.canonical_digest().unwrap();
        let image_id = format!("sha256:{}", "b".repeat(64));
        let inspection = serde_json::to_vec(&json!([{
            "Id": image_id,
            "Architecture": "amd64",
            "Os": "linux",
            "Config": {"Labels": {
                BUILD_PLAN_LABEL: digest.to_string(),
                BUILD_ID_LABEL: plan.build_id()
            }}
        }]))
        .unwrap();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let runner = FakeRunner {
            outputs: VecDeque::from([
                Ok(CommandOutput {
                    exit_code: Some(1),
                    stdout: Vec::new(),
                }),
                Ok(CommandOutput {
                    exit_code: Some(0),
                    stdout: format!("{image_id}\n").into_bytes(),
                }),
                Ok(CommandOutput {
                    exit_code: Some(0),
                    stdout: inspection,
                }),
            ]),
            calls: Arc::clone(&calls),
        };
        let mut builder = DockerProjectImageBuilder::with_runner(target(), Box::new(runner));
        let receipt = builder
            .build_from_root(&directory.0, &plan, Platform::LinuxAmd64)
            .unwrap();
        assert_eq!(receipt.image().as_str(), image_id);
        assert_eq!(receipt.build_plan_digest(), &digest);
        assert_eq!(receipt.platform(), Platform::LinuxAmd64);

        let calls = calls.lock().unwrap();
        assert_eq!(calls.len(), 3);
        assert_eq!(calls[0].0, fs::canonicalize(&directory.0).unwrap());
        let local_reference = local_build_reference(&digest);
        assert_eq!(
            calls[0].1.last().map(String::as_str),
            Some(local_reference.as_str())
        );
        assert!(
            calls[1]
                .1
                .windows(2)
                .any(|pair| pair == ["--file", "Dockerfile"])
        );
        assert!(calls[1].1.windows(2).any(|pair| {
            pair.first().map(String::as_str) == Some("--tag")
                && pair.get(1).map(String::as_str) == Some(local_reference.as_str())
        }));
        assert_eq!(calls[1].1.last().map(String::as_str), Some("."));
        assert_eq!(
            calls[2].1.last().map(String::as_str),
            Some(local_reference.as_str())
        );
    }

    #[test]
    fn matching_stable_reference_reuses_the_verified_immutable_image() {
        let directory = TestDirectory::new();
        let plan = plan(json!({"mode": "disabled"}));
        let digest = plan.canonical_digest().unwrap();
        let image_id = format!("sha256:{}", "c".repeat(64));
        let inspection = serde_json::to_vec(&json!([{
            "Id": image_id,
            "Architecture": "amd64",
            "Os": "linux",
            "Config": {"Labels": {
                BUILD_PLAN_LABEL: digest.to_string(),
                BUILD_ID_LABEL: plan.build_id()
            }}
        }]))
        .unwrap();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let runner = FakeRunner {
            outputs: VecDeque::from([Ok(CommandOutput {
                exit_code: Some(0),
                stdout: inspection,
            })]),
            calls: Arc::clone(&calls),
        };
        let mut builder = DockerProjectImageBuilder::with_runner(target(), Box::new(runner));

        let receipt = builder
            .build_from_root(&directory.0, &plan, Platform::LinuxAmd64)
            .unwrap();

        assert_eq!(receipt.image().as_str(), image_id);
        let calls = calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(
            calls[0].1.last().map(String::as_str),
            Some(local_build_reference(&digest).as_str())
        );
    }

    #[test]
    fn unresolved_cache_fails_before_docker_is_called() {
        let directory = TestDirectory::new();
        let plan = plan(json!({
            "mode": "enabled",
            "imports": [],
            "exports": [],
            "maximumBytes": 4096,
            "credentialFree": true
        }));
        let calls = Arc::new(Mutex::new(Vec::new()));
        let runner = FakeRunner {
            outputs: VecDeque::new(),
            calls: Arc::clone(&calls),
        };
        let mut builder = DockerProjectImageBuilder::with_runner(target(), Box::new(runner));
        let error = builder
            .build_from_root(&directory.0, &plan, Platform::LinuxAmd64)
            .unwrap_err();
        assert_eq!(error.code, EnvironmentErrorCode::BuildFailed);
        assert!(calls.lock().unwrap().is_empty());
    }

    #[test]
    fn failed_build_never_inspects_or_returns_an_image() {
        let directory = TestDirectory::new();
        let plan = plan(json!({"mode": "disabled"}));
        let calls = Arc::new(Mutex::new(Vec::new()));
        let runner = FakeRunner {
            outputs: VecDeque::from([
                Ok(CommandOutput {
                    exit_code: Some(1),
                    stdout: Vec::new(),
                }),
                Ok(CommandOutput {
                    exit_code: Some(1),
                    stdout: Vec::new(),
                }),
            ]),
            calls: Arc::clone(&calls),
        };
        let mut builder = DockerProjectImageBuilder::with_runner(target(), Box::new(runner));
        let error = builder
            .build_from_root(&directory.0, &plan, Platform::LinuxAmd64)
            .unwrap_err();
        assert_eq!(error.code, EnvironmentErrorCode::BuildFailed);
        assert_eq!(calls.lock().unwrap().len(), 2);
    }

    #[test]
    #[ignore = "requires SPACESUIT_WP004_DOCKER_CONTEXT and SPACESUIT_WP004_BASE_IMAGE"]
    fn native_docker_build_supplies_the_primary_environment_image() {
        let context = std::env::var("SPACESUIT_WP004_DOCKER_CONTEXT")
            .expect("SPACESUIT_WP004_DOCKER_CONTEXT is required");
        let base_image = crate::ContainerImage::new(
            std::env::var("SPACESUIT_WP004_BASE_IMAGE")
                .expect("SPACESUIT_WP004_BASE_IMAGE is required"),
        )
        .unwrap();
        let serial = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis();
        let directory = TestDirectory::new();
        let sentinel = format!("WP004-SENTINEL-{serial}");
        fs::write(
            directory.0.join("Dockerfile"),
            format!(
                "FROM {}\nUSER root\nRUN printf '%s\\n' '#!/bin/sh' 'echo {sentinel}' > /usr/local/bin/wp004-sentinel && chmod 0555 /usr/local/bin/wp004-sentinel\nUSER developer\n",
                base_image.as_str()
            ),
        )
        .unwrap();
        let plan = plan_with_id(
            &format!("build-wp004-{serial}"),
            json!({"mode": "disabled"}),
        );
        let target = DockerTarget::new(DockerProduct::DockerDesktop, context.clone()).unwrap();
        let mut cleanup = RealDockerCleanup::new(context);
        let mut builder = DockerProjectImageBuilder::new(target.clone());
        let built = builder
            .build_from_root(&directory.0, &plan, Platform::LinuxAmd64)
            .unwrap();
        cleanup.image = Some(built.image().as_str().to_owned());

        let workspace_plan: WorkspacePlan = serde_json::from_value(json!({
            "workspaceId": format!("workspace-wp004-{serial}"),
            "runtimePath": "/workspace",
            "creation": {"mode": "local-only", "initialBranch": "main"},
            "durability": "durable",
            "pushPolicy": "disabled-until-user-configures"
        }))
        .unwrap();
        let owner = Id::new(format!("owner-wp004-{serial}")).unwrap();
        let nonce = Id::new(format!("nonce-wp004-{serial}")).unwrap();
        let request = EnsureWorkspaceRequest::new(
            owner,
            Id::new(format!("environment-wp004-{serial}")).unwrap(),
            nonce,
            built.image().clone(),
            "developer",
            PreparedWorkspace::Local(workspace_plan),
        )
        .unwrap();
        let mut provider = DockerFoundationProvider::new(target);
        let mut journal = Journal::open(directory.0.join("operations.jsonl")).unwrap();
        let ensured = workspace_response(invoke_operation(
            &mut provider,
            &mut journal,
            "ensure",
            DockerFoundationRequest::EnsureWorkspace(request),
        ));
        cleanup.track(&ensured);
        assert_eq!(ensured.image, *built.image());
        let started = workspace_response(invoke_operation(
            &mut provider,
            &mut journal,
            "start",
            DockerFoundationRequest::Start(ensured),
        ));
        let result = invoke_operation(
            &mut provider,
            &mut journal,
            "exec",
            DockerFoundationRequest::Exec(
                CapturedExecRequest::new(
                    started.clone(),
                    vec!["/usr/local/bin/wp004-sentinel".to_owned()],
                )
                .unwrap(),
            ),
        );
        let DockerFoundationResponse::Exec(result) = result.payload else {
            panic!("provider did not return captured exec output");
        };
        assert_eq!(result.exit_code, Some(0));
        assert_eq!(String::from_utf8(result.stdout).unwrap().trim(), sentinel);

        let stopped = workspace_response(invoke_operation(
            &mut provider,
            &mut journal,
            "stop",
            DockerFoundationRequest::Stop(started),
        ));
        let removed = invoke_operation(
            &mut provider,
            &mut journal,
            "remove",
            DockerFoundationRequest::Remove(
                RemoveWorkspaceRequest::new(
                    stopped,
                    Id::new(format!("remove-wp004-{serial}")).unwrap(),
                    [DockerCleanupScope::Compute, DockerCleanupScope::Workspace],
                )
                .unwrap(),
            ),
        );
        assert!(matches!(
            removed.payload,
            DockerFoundationResponse::Cleanup(_)
        ));
        cleanup.resources_removed();
        cleanup.remove_image();
    }

    fn invoke_operation(
        provider: &mut DockerFoundationProvider,
        journal: &mut Journal,
        operation: &str,
        payload: DockerFoundationRequest,
    ) -> ProviderResponse<DockerFoundationResponse> {
        let response = invoke(
            provider,
            journal,
            "2026-08-24T12:00:00Z",
            "2026-08-24T12:00:00Z",
            ProviderRequest {
                operation_id: Id::new(format!("wp004-{operation}")).unwrap(),
                idempotency_key: Id::new(format!("wp004-{operation}-key")).unwrap(),
                intent_digest: Digest::of_text(operation),
                payload,
            },
        )
        .unwrap_or_else(|error| panic!("operation {operation} failed: {error:?}"));
        assert_eq!(response.status, ProviderStatus::Succeeded);
        response
    }

    fn workspace_response(
        response: ProviderResponse<DockerFoundationResponse>,
    ) -> DockerResourceSet {
        match response.payload {
            DockerFoundationResponse::Workspace(resources) => *resources,
            _ => panic!("provider did not return workspace resources"),
        }
    }

    struct RealDockerCleanup {
        context: String,
        image: Option<String>,
        container: Option<String>,
        volumes: Vec<String>,
    }

    impl RealDockerCleanup {
        fn new(context: String) -> Self {
            Self {
                context,
                image: None,
                container: None,
                volumes: Vec::new(),
            }
        }

        fn track(&mut self, resources: &DockerResourceSet) {
            self.container = Some(resources.container_name.clone());
            self.volumes = vec![
                resources.volume_name.clone(),
                resources.codex_session_volume_name.clone(),
            ];
        }

        fn resources_removed(&mut self) {
            self.container = None;
            self.volumes.clear();
        }

        fn remove_image(&mut self) {
            if let Some(image) = self.image.take() {
                assert!(self.docker(["image", "rm", image.as_str()]));
            }
        }

        fn docker<const N: usize>(&self, arguments: [&str; N]) -> bool {
            Command::new("docker")
                .args(["--context", &self.context])
                .args(arguments)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|status| status.success())
        }
    }

    impl Drop for RealDockerCleanup {
        fn drop(&mut self) {
            if let Some(container) = self.container.take() {
                let _ = self.docker(["container", "rm", "--force", container.as_str()]);
            }
            for volume in std::mem::take(&mut self.volumes) {
                let _ = self.docker(["volume", "rm", volume.as_str()]);
            }
            if let Some(image) = self.image.take() {
                let _ = self.docker(["image", "rm", image.as_str()]);
            }
        }
    }
}
