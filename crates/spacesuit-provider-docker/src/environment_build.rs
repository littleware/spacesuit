use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use serde::Deserialize;
use spacesuit_core::{
    configuration::ConfigurationDocument,
    environment::{EnvironmentError, Platform, protect_project_configuration_from_build_context},
    host_control::HostControlError,
    operations::TargetArchitecture,
    process::{
        CancellationToken, NativeCommand, NativeProcessTermination, SupervisedTermination,
        SupervisionLimits,
    },
};

use crate::{ContainerImage, DockerTarget};

const CONTRACT_LABEL: &str = "io.github.littleware.spacesuit.contract";
const CONTRACT_VERSION: &str = "1";
const MAXIMUM_OUTPUT_BYTES: u64 = 1024 * 1024;
const DOCKER_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const COMPOSE_FILE: &str = "spacesuit.compose.yaml";

#[derive(Clone, Debug, Eq, PartialEq)]
struct CommandOutput {
    exit_code: Option<i32>,
    stdout: Vec<u8>,
}

trait DockerRunner: Send {
    fn run(&mut self, current_directory: &Path, arguments: &[String]) -> Result<CommandOutput, ()>;

    fn run_with_environment(
        &mut self,
        current_directory: &Path,
        arguments: &[String],
        _environment: &BTreeMap<String, String>,
    ) -> Result<CommandOutput, ()> {
        self.run(current_directory, arguments)
    }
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

    fn run_with_environment(
        &mut self,
        current_directory: &Path,
        arguments: &[String],
        environment: &BTreeMap<String, String>,
    ) -> Result<CommandOutput, ()> {
        let limits =
            SupervisionLimits::new(MAXIMUM_OUTPUT_BYTES, MAXIMUM_OUTPUT_BYTES, DOCKER_TIMEOUT)
                .map_err(|_| ())?;
        let mut command = native_docker_command(current_directory, arguments)?;
        for (name, value) in environment {
            command = command.env(name, value);
        }
        let outcome = command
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
        validate_image_reference(reference)?;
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

    /// Inspect a local-only image reference without pulling it. This is the
    /// fast existence check used by opt-in Compose build-on-missing.
    pub fn resolve_local(
        &mut self,
        reference: &str,
        platform: Platform,
    ) -> Result<Option<ContainerImage>, EnvironmentError> {
        validate_image_reference(reference)?;
        let current_directory = std::env::current_dir().map_err(|_| {
            build_error(
                "/environment/image/reference",
                "the native working directory is unavailable",
            )
        })?;
        let output = self.inspect(&current_directory, reference)?;
        if output.exit_code != Some(0) {
            return Ok(None);
        }
        let inspection = parse_single_inspection(&output.stdout)?;
        validated_image(&inspection, None, platform).map(Some)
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

/// Builds the one Compose service selected by an initialized project. This is
/// called only for explicit build-on-missing or `launch --rebuild`; container
/// realization still uses the provider's no-build overlay path.
pub struct DockerComposeProjectImageBuilder {
    target: DockerTarget,
    runner: Box<dyn DockerRunner>,
}

impl DockerComposeProjectImageBuilder {
    #[must_use]
    pub fn new(target: DockerTarget) -> Self {
        Self {
            target,
            runner: Box::new(NativeDockerRunner),
        }
    }

    pub fn build(
        &mut self,
        project_root: &Path,
        image_reference: &str,
        platform: Platform,
    ) -> Result<ContainerImage, EnvironmentError> {
        validate_image_reference(image_reference)?;
        let project_root = fs::canonicalize(project_root).map_err(|_| {
            build_error(
                "/container/compose_build",
                "the project root is unavailable for the Compose image build",
            )
        })?;
        let compose_directory =
            fs::canonicalize(project_root.join(".devcontainer")).map_err(|_| {
                build_error(
                    "/container/compose_build",
                    "the project Dev Container directory is unavailable",
                )
            })?;
        if !compose_directory.is_dir() || !compose_directory.starts_with(&project_root) {
            return Err(build_error(
                "/container/compose_build",
                "the project Dev Container directory is invalid",
            ));
        }
        let compose_file = compose_directory.join(COMPOSE_FILE);
        require_regular_file(
            &compose_file,
            "/container/compose_build",
            "the project Compose service is unavailable",
        )?;

        let environment = compose_environment(image_reference, platform);
        let arguments = compose_arguments(
            &self.target,
            &compose_directory,
            image_reference,
            &["config", "--format", "json"],
        )?;
        let configured = self
            .runner
            .run_with_environment(&project_root, &arguments, &environment)
            .map_err(|_| {
                build_error(
                    "/container/compose_build",
                    "Docker Compose configuration could not be evaluated",
                )
            })?;
        if configured.exit_code != Some(0) {
            return Err(build_error(
                "/container/compose_build",
                "Docker Compose rejected the project image configuration",
            ));
        }
        validate_compose_build(
            &project_root,
            &compose_directory,
            image_reference,
            &configured.stdout,
        )?;

        let arguments = compose_arguments(
            &self.target,
            &compose_directory,
            image_reference,
            &["build", "--quiet", "spacesuit"],
        )?;
        let built = self
            .runner
            .run_with_environment(&project_root, &arguments, &environment)
            .map_err(|_| {
                build_error(
                    "/container/compose_build",
                    "Docker Compose project image build could not be executed",
                )
            })?;
        if built.exit_code != Some(0) {
            return Err(build_error(
                "/container/compose_build",
                "Docker Compose rejected the project image build",
            ));
        }

        let inspected = self
            .runner
            .run(
                &project_root,
                &strings([
                    "--context",
                    self.target.context(),
                    "image",
                    "inspect",
                    image_reference,
                ]),
            )
            .map_err(|_| {
                build_error(
                    "/container/compose_build",
                    "the built project image could not be inspected",
                )
            })?;
        if inspected.exit_code != Some(0) {
            return Err(build_error(
                "/container/compose_build",
                "the built project image is unavailable",
            ));
        }
        validated_image(&parse_single_inspection(&inspected.stdout)?, None, platform)
    }

    #[cfg(test)]
    fn with_runner(target: DockerTarget, runner: Box<dyn DockerRunner>) -> Self {
        Self { target, runner }
    }
}

fn compose_environment(reference: &str, platform: Platform) -> BTreeMap<String, String> {
    BTreeMap::from([
        (
            "DOCKER_DEFAULT_PLATFORM".to_owned(),
            platform.as_str().to_owned(),
        ),
        ("SPACESUIT_RESOLVED_IMAGE".to_owned(), reference.to_owned()),
        (
            "SPACESUIT_CONTAINER_NAME".to_owned(),
            "spacesuit-image-build".to_owned(),
        ),
        ("SPACESUIT_NETWORK_MODE".to_owned(), "bridge".to_owned()),
        (
            "SPACESUIT_CONTAINER_USER".to_owned(),
            "developer".to_owned(),
        ),
        (
            "SPACESUIT_WORKSPACE_VOLUME".to_owned(),
            "spacesuit-image-build-workspace".to_owned(),
        ),
        (
            "SPACESUIT_CODEX_SESSION_VOLUME".to_owned(),
            "spacesuit-image-build-codex".to_owned(),
        ),
    ])
}

fn compose_arguments(
    target: &DockerTarget,
    compose_directory: &Path,
    image_reference: &str,
    operation: &[&str],
) -> Result<Vec<String>, EnvironmentError> {
    let directory = compose_directory.to_str().ok_or_else(|| {
        build_error(
            "/container/compose_build",
            "the project Dev Container path is not representable",
        )
    })?;
    let compose_file = compose_directory.join(COMPOSE_FILE);
    let compose_file = compose_file.to_str().ok_or_else(|| {
        build_error(
            "/container/compose_build",
            "the project Compose path is not representable",
        )
    })?;
    let project_name = image_reference
        .rsplit_once(':')
        .map(|(_, tag)| format!("spacesuit-build-{tag}"))
        .unwrap_or_else(|| "spacesuit-image-build".to_owned());
    let mut arguments = strings([
        "--context",
        target.context(),
        "compose",
        "--project-directory",
        directory,
        "--project-name",
        &project_name,
        "--file",
        compose_file,
    ]);
    arguments.extend(operation.iter().map(|argument| (*argument).to_owned()));
    Ok(arguments)
}

fn validate_compose_build(
    project_root: &Path,
    compose_directory: &Path,
    image_reference: &str,
    output: &[u8],
) -> Result<(), EnvironmentError> {
    let value: serde_json::Value = serde_json::from_slice(output).map_err(|_| {
        build_error(
            "/container/compose_build",
            "Docker Compose returned invalid structured configuration",
        )
    })?;
    if value
        .pointer("/services/spacesuit/image")
        .and_then(serde_json::Value::as_str)
        != Some(image_reference)
    {
        return Err(build_error(
            "/container/compose_build",
            "the Compose spacesuit service did not select the requested project image",
        ));
    }
    let context = value
        .pointer("/services/spacesuit/build/context")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| {
            build_error(
                "/container/compose_build",
                "the Compose spacesuit service has no build context",
            )
        })?;
    let context = resolve_compose_path(compose_directory, context)?;
    let context = fs::canonicalize(context).map_err(|_| {
        build_error(
            "/container/compose_build",
            "the Compose spacesuit build context is unavailable",
        )
    })?;
    if !context.is_dir() || !context.starts_with(project_root) {
        return Err(build_error(
            "/container/compose_build",
            "the Compose spacesuit build context escapes the selected project",
        ));
    }
    let dockerfile = value
        .pointer("/services/spacesuit/build/dockerfile")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| {
            build_error(
                "/container/compose_build",
                "the Compose spacesuit service has no Dockerfile",
            )
        })?;
    let dockerfile = resolve_compose_path(&context, dockerfile)?;
    let dockerfile = fs::canonicalize(dockerfile).map_err(|_| {
        build_error(
            "/container/compose_build",
            "the Compose spacesuit Dockerfile is unavailable",
        )
    })?;
    if !dockerfile.starts_with(&context) {
        return Err(build_error(
            "/container/compose_build",
            "the Compose spacesuit Dockerfile escapes its build context",
        ));
    }
    require_regular_file(
        &dockerfile,
        "/container/compose_build",
        "the Compose spacesuit Dockerfile is not a regular file",
    )?;
    protect_project_configuration_from_build_context(project_root, &context, &dockerfile)
}

fn resolve_compose_path(base: &Path, value: &str) -> Result<PathBuf, EnvironmentError> {
    if value.is_empty() || value.chars().any(char::is_control) {
        return Err(build_error(
            "/container/compose_build",
            "Docker Compose returned an invalid build path",
        ));
    }
    let path = PathBuf::from(value);
    Ok(if path.is_absolute() {
        path
    } else {
        base.join(path)
    })
}

fn require_regular_file(
    path: &Path,
    field: &'static str,
    message: &'static str,
) -> Result<(), EnvironmentError> {
    let metadata = fs::symlink_metadata(path).map_err(|_| build_error(field, message))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        Err(build_error(field, message))
    } else {
        Ok(())
    }
}

fn validate_image_reference(reference: &str) -> Result<(), EnvironmentError> {
    if reference.is_empty()
        || reference.len() > 2048
        || reference
            .chars()
            .any(|character| character.is_control() || character.is_whitespace())
    {
        Err(build_error(
            "/environment/image/reference",
            "the configured image reference is invalid",
        ))
    } else {
        Ok(())
    }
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

pub fn prepare_project_image<E>(
    project_root: &Path,
    configuration: &ConfigurationDocument,
    target: &DockerTarget,
    architecture: TargetArchitecture,
    rebuild: bool,
) -> Result<(ContainerImage, bool), E>
where
    E: From<HostControlError> + From<EnvironmentError>,
{
    let platform = match architecture {
        TargetArchitecture::Amd64 => Platform::LinuxAmd64,
        TargetArchitecture::Arm64 => Platform::LinuxArm64,
    };
    let mut refresh_allowed = configuration.compose_build_enabled();
    let image = if configuration.compose_build_enabled() {
        let reference = compose_project_image_reference(configuration.project_id());
        let local = if rebuild {
            None
        } else {
            DockerImageResolver::new(target.clone()).resolve_local(&reference, platform)?
        };
        if let Some(image) = local {
            image
        } else {
            DockerComposeProjectImageBuilder::new(target.clone()).build(
                project_root,
                &reference,
                platform,
            )?
        }
    } else {
        let reference = compose_default_image_reference(project_root)?;
        refresh_allowed = reference == "ghcr.io/littleware/spacesuit:latest";
        DockerImageResolver::new(target.clone())
            .resolve_with_refresh(&reference, platform, false)?
    };
    Ok((image, refresh_allowed))
}

fn compose_default_image_reference(project_root: &Path) -> Result<String, HostControlError> {
    let path = project_root.join(".devcontainer").join(COMPOSE_FILE);
    let metadata = fs::symlink_metadata(&path).map_err(|_| {
        HostControlError::invalid("the project has no regular .devcontainer/spacesuit.compose.yaml")
    })?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(HostControlError::invalid(
            "the project has no regular .devcontainer/spacesuit.compose.yaml",
        ));
    }
    let source = fs::read_to_string(path)
        .map_err(|_| HostControlError::invalid("the project Compose service cannot be read"))?;
    let document: serde_yaml_ng::Value = serde_yaml_ng::from_str(&source)
        .map_err(|_| HostControlError::invalid("the project Compose service is invalid"))?;
    let image = document
        .get("services")
        .and_then(|value| value.get("spacesuit"))
        .and_then(|value| value.get("image"))
        .and_then(serde_yaml_ng::Value::as_str)
        .ok_or_else(|| HostControlError::invalid("the project Compose service has no image"))?;
    let reference = image
        .strip_prefix("${SPACESUIT_RESOLVED_IMAGE:-")
        .and_then(|value| value.strip_suffix('}'))
        .unwrap_or(image);
    if reference.is_empty()
        || reference.contains("${")
        || reference.chars().any(char::is_whitespace)
    {
        return Err(HostControlError::invalid(
            "the project Compose service has no concrete default image",
        ));
    }
    Ok(reference.to_owned())
}

fn compose_project_image_reference(project_id: &str) -> String {
    format!("spacesuit-project:{project_id}")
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
    use spacesuit_core::environment::Platform;

    use super::{
        CONTRACT_LABEL, CONTRACT_VERSION, CommandOutput, DockerComposeProjectImageBuilder,
        DockerImageResolver, DockerRunner, compose_project_image_reference,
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
            Self(path)
        }

        fn prepare_compose_project(&self) {
            let devcontainer = self.0.join(".devcontainer");
            fs::create_dir(&devcontainer).unwrap();
            fs::write(devcontainer.join("Dockerfile"), "FROM scratch\n").unwrap();
            fs::write(
                devcontainer.join("spacesuit.compose.yaml"),
                "services: {}\n",
            )
            .unwrap();
            fs::write(devcontainer.join("spacesuit.yaml"), "credential: private\n").unwrap();
            fs::write(devcontainer.join(".dockerignore"), "/spacesuit.yaml\n").unwrap();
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
    fn compose_build_uses_one_stable_image_per_project() {
        assert_eq!(
            compose_project_image_reference("spacesuit"),
            "spacesuit-project:spacesuit"
        );
        assert_eq!(
            compose_project_image_reference("other-project"),
            "spacesuit-project:other-project"
        );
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
    fn local_resolution_never_pulls_a_missing_project_image() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let runner = FakeRunner {
            outputs: VecDeque::from([output(1, Vec::new())]),
            calls: Arc::clone(&calls),
        };
        let image = DockerImageResolver::with_runner(target(), Box::new(runner))
            .resolve_local("spacesuit-project:example-project", Platform::LinuxAmd64)
            .unwrap();
        assert!(image.is_none());
        let calls = calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert!(!calls[0].iter().any(|argument| argument == "pull"));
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
    fn compose_build_uses_only_the_selected_service_and_inspects_its_local_image() {
        let directory = TestDirectory::new();
        directory.prepare_compose_project();
        let devcontainer = fs::canonicalize(directory.0.join(".devcontainer")).unwrap();
        let reference = "spacesuit-project:example-project";
        let id = format!("sha256:{}", "c".repeat(64));
        let calls = Arc::new(Mutex::new(Vec::new()));
        let runner = FakeRunner {
            outputs: VecDeque::from([
                output(
                    0,
                    serde_json::to_vec(&json!({
                        "services": {
                            "spacesuit": {
                                "image": reference,
                                "build": {
                                    "context": devcontainer,
                                    "dockerfile": "Dockerfile"
                                }
                            }
                        }
                    }))
                    .unwrap(),
                ),
                output(0, Vec::new()),
                output(
                    0,
                    image_inspection(&id, json!({CONTRACT_LABEL: CONTRACT_VERSION})),
                ),
            ]),
            calls: Arc::clone(&calls),
        };
        let image = DockerComposeProjectImageBuilder::with_runner(target(), Box::new(runner))
            .build(&directory.0, reference, Platform::LinuxAmd64)
            .unwrap();

        assert_eq!(image.as_str(), id);
        let calls = calls.lock().unwrap();
        assert_eq!(calls.len(), 3);
        assert!(calls[0].iter().any(|argument| argument == "config"));
        assert!(calls[1].iter().any(|argument| argument == "build"));
        assert_eq!(calls[1].last().map(String::as_str), Some("spacesuit"));
        assert!(calls[2].windows(2).any(|pair| pair == ["image", "inspect"]));
    }
}
