use std::{
    ffi::{OsStr, OsString},
    fs::{self, OpenOptions},
    io::Write as _,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use spacesuit_core::{
    host_control::HostControlError,
    process::{
        CancellationToken, NativeCommand, NativeProcessTermination, SupervisedProcessOutcome,
        SupervisedTermination, SupervisionLimits,
    },
    runtime_control::{
        MAX_RUNTIME_CONTROLLER_FRAME_BYTES, RuntimeControllerControlRequest,
        RuntimeControllerControlResponse,
    },
};
use zeroize::Zeroizing;

use crate::{
    DockerControllerAdminRequest, DockerControllerAdminResponse, DockerEndpointKind, DockerProduct,
    DockerTarget,
};

const SYSTEM_PROJECT: &str = "spacesuit-system";
pub(crate) const RADIO_HUB_CONTAINER: &str = "spacesuit-radio-hub";
pub(crate) const RADIO_HUB_ROLE_LABEL: &str = "dev.spacesuit.system-role";
pub(crate) const RADIO_HUB_ROLE: &str = "radio-hub";
pub(crate) const RADIO_HUB_CONTRACT_LABEL: &str = "dev.spacesuit.system-contract";
pub(crate) const RADIO_HUB_CONTRACT: &str = "1";
pub(crate) const RADIO_HUB_RUNTIME_USER: &str = "10001:10001";
pub(crate) const RADIO_HUB_SYSTEM_NETWORK: &str = "spacesuit-radio-system";
pub(crate) const RADIO_HUB_STATE_VOLUME: &str = "spacesuit-radio-hub-state";
pub(crate) const RADIO_HUB_STATE_DIRECTORY: &str = "/var/lib/spacesuit/state";
pub(crate) const RADIO_HUB_SECRETS_VOLUME: &str = "spacesuit-radio-hub-secrets";
pub(crate) const RADIO_HUB_SECRETS_DIRECTORY: &str = "/var/lib/spacesuit/secrets";
pub(crate) const RUNTIME_CONTROLLER_CONTROL_VOLUME: &str = "spacesuit-runtime-controller-control";
pub(crate) const RUNTIME_CONTROLLER_CONTROL_DIRECTORY: &str = "/run/spacesuit/runtime-controller";
pub(crate) const RADIO_HUB_TMPFS_OPTIONS: &str =
    "rw,noexec,nosuid,nodev,size=16m,mode=0700,uid=10001,gid=10001";
pub(crate) const RADIO_HUB_ENTRYPOINT: [&str; 3] =
    ["/usr/bin/tini", "--", "/usr/local/bin/spacesuit-radio-hub"];
pub(crate) const RADIO_HUB_COMMAND: [&str; 5] = [
    "run",
    "--state-root",
    RADIO_HUB_STATE_DIRECTORY,
    "--secrets-root",
    RADIO_HUB_SECRETS_DIRECTORY,
];
pub(crate) const RADIO_HUB_HEALTHCHECK: [&str; 4] = [
    "CMD",
    "/usr/local/bin/spacesuit-radio-hub",
    "health",
    "--socket",
];
pub(crate) const RADIO_HUB_HEALTHCHECK_SOCKET: &str = "/run/spacesuit-radio-hub.sock";
pub(crate) const RADIO_HUB_COMPOSE_PROJECT_LABEL: &str = "com.docker.compose.project";
pub(crate) const RADIO_HUB_COMPOSE_SERVICE_LABEL: &str = "com.docker.compose.service";
pub(crate) const RADIO_HUB_COMPOSE_IMAGE_LABEL: &str = "com.docker.compose.image";
pub(crate) const RADIO_HUB_COMPOSE_SERVICE: &str = "radio-hub";
pub(crate) const RADIO_HUB_RESTART_POLICY: &str = "unless-stopped";
const RUNTIME_CONTROLLER_CONTAINER: &str = "spacesuit-runtime-controller";
const REMOTE_LIFECYCLE_PROFILE: &str = "remote-lifecycle";
const RUNTIME_CONTROLLER_IMAGE_ENV: &str = "SPACESUIT_RUNTIME_CONTROLLER_IMAGE";
const RUNTIME_CONTROLLER_PRODUCT_ENV: &str = "SPACESUIT_DOCKER_PRODUCT";
const RUNTIME_CONTROLLER_CONTEXT_ENV: &str = "SPACESUIT_DOCKER_CONTEXT";
const RUNTIME_CONTROLLER_ENDPOINT_KIND_ENV: &str = "SPACESUIT_DOCKER_ENDPOINT_KIND";
const COMPOSE_FILE: &str = "spacesuit-system.compose.yaml";
const COMPOSE_BYTES: &[u8] = include_bytes!("../../../images/system/spacesuit-system.compose.yaml");
const MAX_OUTPUT_BYTES: u64 = 4 * 1024 * 1024;
const COMMAND_TIMEOUT: Duration = Duration::from_secs(120);
const HUB_READY_TIMEOUT: Duration = Duration::from_secs(30);
const RUNTIME_CONTROLLER_READY_TIMEOUT: Duration = Duration::from_secs(30);
const RUNTIME_CONTROLLER_UP_ARGUMENTS: [&str; 8] = [
    "--profile",
    REMOTE_LIFECYCLE_PROFILE,
    "up",
    "--detach",
    "--no-build",
    "--pull",
    "missing",
    "runtime-controller",
];
const RUNTIME_CONTROLLER_DISABLE_ARGUMENTS: [&str; 6] = [
    "--profile",
    REMOTE_LIFECYCLE_PROFILE,
    "rm",
    "--force",
    "--stop",
    "runtime-controller",
];
const RUNTIME_CONTROLLER_ADMIN_ARGUMENTS: [&str; 6] = [
    "container",
    "exec",
    "--interactive",
    RUNTIME_CONTROLLER_CONTAINER,
    "/usr/local/bin/spacesuit-runtime-controller",
    "admin",
];
const RUNTIME_CONTROLLER_REQUEST_ARGUMENTS: [&str; 6] = [
    "container",
    "exec",
    "--interactive",
    RUNTIME_CONTROLLER_CONTAINER,
    "/usr/local/bin/spacesuit-runtime-controller",
    "request",
];

/// Installation-scoped Docker realization for the Radio system stack.
/// Every child process is bounded and this type hosts no long-running service.
pub struct DockerRadioSystem {
    target: DockerTarget,
    root: PathBuf,
    compose_file: PathBuf,
}

impl DockerRadioSystem {
    pub fn open(target: DockerTarget, root: impl Into<PathBuf>) -> Result<Self, HostControlError> {
        let root = root.into();
        if !root.is_absolute() {
            return Err(HostControlError::invalid(
                "Radio system root must be absolute",
            ));
        }
        ensure_owned_directory(&root)?;
        let compose_file = root.join(COMPOSE_FILE);
        publish_compose_file(&compose_file)?;
        Ok(Self {
            target,
            root,
            compose_file,
        })
    }

    pub fn ensure_hub(&self, image: Option<&str>) -> Result<(), HostControlError> {
        validate_image_reference(image, "Radio Hub")?;
        let mut command = self.compose_command([
            "up",
            "--detach",
            "--no-build",
            "--pull",
            "missing",
            "radio-hub",
        ])?;
        if let Some(image) = image {
            command = command.env("SPACESUIT_RADIO_HUB_IMAGE", image);
        }
        require_success(&run(command, None)?)?;
        let deadline = Instant::now() + HUB_READY_TIMEOUT;
        loop {
            match self.hub_status()? {
                DockerRadioHubStatus::Healthy => return Ok(()),
                DockerRadioHubStatus::Unhealthy => {
                    return Err(HostControlError::backend_failure(true));
                }
                DockerRadioHubStatus::Absent | DockerRadioHubStatus::Starting
                    if Instant::now() < deadline =>
                {
                    thread::sleep(Duration::from_millis(250));
                }
                DockerRadioHubStatus::Absent | DockerRadioHubStatus::Starting => {
                    return Err(HostControlError::backend_failure(true));
                }
            }
        }
    }

    /// Ensure the optional installation-scoped Runtime Controller is running.
    /// The Compose profile is activated only by this explicit lifecycle call.
    pub fn ensure_runtime_controller(&self, image: Option<&str>) -> Result<(), HostControlError> {
        validate_image_reference(image, "Runtime Controller")?;
        let mut command = self
            .compose_command(RUNTIME_CONTROLLER_UP_ARGUMENTS)?
            .env(
                RUNTIME_CONTROLLER_PRODUCT_ENV,
                docker_product_name(self.target.product()),
            )
            .env(RUNTIME_CONTROLLER_CONTEXT_ENV, self.target.context())
            .env(
                RUNTIME_CONTROLLER_ENDPOINT_KIND_ENV,
                docker_endpoint_kind_name(self.target.endpoint_kind()),
            );
        if let Some(image) = image {
            command = command.env(RUNTIME_CONTROLLER_IMAGE_ENV, image);
        }
        require_success(&run(command, None)?)?;
        let deadline = Instant::now() + RUNTIME_CONTROLLER_READY_TIMEOUT;
        loop {
            match self.runtime_controller_status()? {
                DockerRadioHubStatus::Healthy => return Ok(()),
                DockerRadioHubStatus::Unhealthy => {
                    return Err(HostControlError::backend_failure(true));
                }
                DockerRadioHubStatus::Absent | DockerRadioHubStatus::Starting
                    if Instant::now() < deadline =>
                {
                    thread::sleep(Duration::from_millis(250));
                }
                DockerRadioHubStatus::Absent | DockerRadioHubStatus::Starting => {
                    return Err(HostControlError::backend_failure(true));
                }
            }
        }
    }

    /// Stop only the Hub compute. Named state and secret volumes are retained.
    pub fn stop_hub(&self) -> Result<(), HostControlError> {
        require_success(&run(self.compose_command(["stop", "radio-hub"])?, None)?)
    }

    /// Remove Runtime Controller compute and its engine-socket authority. Its
    /// journal and private control volume are retained, and the unprivileged
    /// Hub remains running.
    pub fn stop_runtime_controller(&self) -> Result<(), HostControlError> {
        require_success(&run(
            self.compose_command(RUNTIME_CONTROLLER_DISABLE_ARGUMENTS)?,
            None,
        )?)
    }

    pub fn hub_status(&self) -> Result<DockerRadioHubStatus, HostControlError> {
        self.container_status(RADIO_HUB_CONTAINER)
    }

    pub fn runtime_controller_status(&self) -> Result<DockerRadioHubStatus, HostControlError> {
        self.container_status(RUNTIME_CONTROLLER_CONTAINER)
    }

    /// Send one typed local-administration request to the Runtime Controller's
    /// private in-container client. Request bytes travel only through bounded
    /// stdin; no request field is placed in the process argument vector.
    pub fn controller_admin(
        &self,
        request: &DockerControllerAdminRequest,
    ) -> Result<DockerControllerAdminResponse, HostControlError> {
        let body =
            serde_json::to_vec(request).map_err(|_| HostControlError::backend_failure(false))?;
        let body = bounded_controller_admin_body(body)?;
        let outcome = run(
            self.docker_command(RUNTIME_CONTROLLER_ADMIN_ARGUMENTS)?,
            Some(body),
        )?;
        if outcome.stdout.is_empty() || outcome.stdout.len() > MAX_RUNTIME_CONTROLLER_FRAME_BYTES {
            return Err(HostControlError::backend_failure(false));
        }
        let response: DockerControllerAdminResponse = serde_json::from_slice(&outcome.stdout)
            .map_err(|_| HostControlError::backend_failure(false))?;
        match (&response, success(&outcome)) {
            (DockerControllerAdminResponse::InstallationQuota { .. }, true)
            | (DockerControllerAdminResponse::Registered { .. }, true)
            | (DockerControllerAdminResponse::Failed { .. }, false) => Ok(response),
            _ => Err(HostControlError::backend_failure(false)),
        }
    }

    /// Send one typed request through the Controller's private socket client.
    /// The host CLI uses this only to reconcile an already registered local
    /// environment after a remote retained restart; it does not add an
    /// alternate lifecycle authority.
    pub fn controller_request(
        &self,
        request: &RuntimeControllerControlRequest,
    ) -> Result<RuntimeControllerControlResponse, HostControlError> {
        let body =
            serde_json::to_vec(request).map_err(|_| HostControlError::backend_failure(false))?;
        let body = bounded_controller_admin_body(body)?;
        let outcome = run(
            self.docker_command(RUNTIME_CONTROLLER_REQUEST_ARGUMENTS)?,
            Some(body),
        )?;
        if outcome.stdout.is_empty() || outcome.stdout.len() > MAX_RUNTIME_CONTROLLER_FRAME_BYTES {
            return Err(HostControlError::backend_failure(false));
        }
        let response: RuntimeControllerControlResponse = serde_json::from_slice(&outcome.stdout)
            .map_err(|_| HostControlError::backend_failure(false))?;
        match (&response, success(&outcome)) {
            (RuntimeControllerControlResponse::Healthy { .. }, true)
            | (RuntimeControllerControlResponse::Runtime { .. }, true)
            | (RuntimeControllerControlResponse::Failed { .. }, false) => Ok(response),
            _ => Err(HostControlError::backend_failure(false)),
        }
    }

    fn container_status(&self, container: &str) -> Result<DockerRadioHubStatus, HostControlError> {
        let outcome = run(
            self.docker_command([
                "container",
                "inspect",
                "--format",
                "{{if .State.Running}}{{if .State.Health}}{{.State.Health.Status}}{{else}}running{{end}}{{else}}stopped{{end}}",
                container,
            ])?,
            None,
        )?;
        if !success(&outcome) {
            return Ok(DockerRadioHubStatus::Absent);
        }
        let value = std::str::from_utf8(&outcome.stdout)
            .map_err(|_| HostControlError::backend_failure(false))?
            .trim();
        match value {
            "healthy" => Ok(DockerRadioHubStatus::Healthy),
            "starting" | "running" => Ok(DockerRadioHubStatus::Starting),
            "unhealthy" | "stopped" => Ok(DockerRadioHubStatus::Unhealthy),
            _ => Err(HostControlError::backend_failure(false)),
        }
    }

    /// Invoke the Hub's local in-container admin client. The optional body is
    /// sent only through stdin and is zeroed by the process supervisor.
    pub fn hub_admin(
        &self,
        arguments: impl IntoIterator<Item = impl AsRef<OsStr>>,
        body: Zeroizing<Vec<u8>>,
    ) -> Result<Vec<u8>, HostControlError> {
        let mut command = self.docker_command([
            OsString::from("container"),
            OsString::from("exec"),
            OsString::from("--interactive"),
            OsString::from(RADIO_HUB_CONTAINER),
            OsString::from("/usr/local/bin/spacesuit-radio-hub"),
            OsString::from("admin"),
        ])?;
        command = command.args(arguments.into_iter().map(|value| value.as_ref().to_owned()));
        let outcome = run(command, Some(body))?;
        require_success(&outcome)?;
        Ok(outcome.stdout)
    }

    fn compose_command<I, S>(&self, arguments: I) -> Result<NativeCommand, HostControlError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let mut command = self.docker_command([
            OsString::from("compose"),
            OsString::from("--project-name"),
            OsString::from(SYSTEM_PROJECT),
            OsString::from("--file"),
            self.compose_file.as_os_str().to_owned(),
        ])?;
        command = command
            .args(arguments.into_iter().map(|value| value.as_ref().to_owned()))
            .current_dir(&self.root);
        Ok(command)
    }

    fn docker_command<I, S>(&self, arguments: I) -> Result<NativeCommand, HostControlError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let mut command = NativeCommand::new("docker")?
            .arg("--context")
            .arg(self.target.context())
            .args(arguments.into_iter().map(|value| value.as_ref().to_owned()));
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
}

const fn docker_product_name(product: DockerProduct) -> &'static str {
    match product {
        DockerProduct::DockerDesktop => "docker-desktop",
        DockerProduct::OrbStack => "orbstack",
    }
}

const fn docker_endpoint_kind_name(kind: DockerEndpointKind) -> &'static str {
    match kind {
        DockerEndpointKind::UnixSocket => "unix-socket",
        DockerEndpointKind::WindowsNamedPipe => "windows-named-pipe",
    }
}

fn bounded_controller_admin_body(body: Vec<u8>) -> Result<Zeroizing<Vec<u8>>, HostControlError> {
    if body.is_empty() || body.len() > MAX_RUNTIME_CONTROLLER_FRAME_BYTES {
        Err(HostControlError::invalid(
            "Runtime Controller admin request exceeds its bounded transport",
        ))
    } else {
        Ok(Zeroizing::new(body))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DockerRadioHubStatus {
    Absent,
    Starting,
    Healthy,
    Unhealthy,
}

fn validate_image_reference(image: Option<&str>, component: &str) -> Result<(), HostControlError> {
    if image.is_some_and(|value| value.is_empty() || value.chars().any(char::is_whitespace)) {
        Err(HostControlError::invalid(format!(
            "{component} image reference is invalid"
        )))
    } else {
        Ok(())
    }
}

fn run(
    command: NativeCommand,
    stdin: Option<Zeroizing<Vec<u8>>>,
) -> Result<SupervisedProcessOutcome, HostControlError> {
    let limits = SupervisionLimits::new(MAX_OUTPUT_BYTES, MAX_OUTPUT_BYTES, COMMAND_TIMEOUT)?;
    match stdin {
        Some(body) => command.run_supervised_secret(body, limits, CancellationToken::default()),
        None => command.run_supervised(None, limits, CancellationToken::default()),
    }
}

fn success(outcome: &SupervisedProcessOutcome) -> bool {
    outcome.termination == SupervisedTermination::Natural
        && matches!(
            outcome.process,
            NativeProcessTermination::Exit { exit_code: 0 }
        )
}

fn require_success(outcome: &SupervisedProcessOutcome) -> Result<(), HostControlError> {
    if success(outcome) {
        Ok(())
    } else {
        Err(HostControlError::backend_failure(true))
    }
}

fn ensure_owned_directory(path: &Path) -> Result<(), HostControlError> {
    fs::create_dir_all(path).map_err(|_| HostControlError::backend_failure(false))?;
    let metadata =
        fs::symlink_metadata(path).map_err(|_| HostControlError::backend_failure(false))?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(HostControlError::invalid(
            "Radio system root is not a regular directory",
        ));
    }
    Ok(())
}

fn publish_compose_file(path: &Path) -> Result<(), HostControlError> {
    let temporary = path.with_extension("yaml.new");
    let backup = path.with_extension("yaml.previous");
    if temporary.exists() {
        reject_regular_file(&temporary)?;
        fs::remove_file(&temporary).map_err(|_| HostControlError::backend_failure(false))?;
    }
    if !path.exists() && backup.exists() {
        reject_regular_file(&backup)?;
        fs::rename(&backup, path).map_err(|_| HostControlError::backend_failure(false))?;
    }
    if path.exists() {
        reject_regular_file(path)?;
        if fs::read(path).map_err(|_| HostControlError::backend_failure(false))? == COMPOSE_BYTES {
            return Ok(());
        }
    }
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temporary)
        .map_err(|_| HostControlError::backend_failure(false))?;
    if file
        .write_all(COMPOSE_BYTES)
        .and_then(|()| file.sync_all())
        .is_err()
    {
        let _ = fs::remove_file(&temporary);
        return Err(HostControlError::backend_failure(false));
    }
    if path.exists() {
        if backup.exists() {
            reject_regular_file(&backup)?;
            fs::remove_file(&backup).map_err(|_| HostControlError::backend_failure(false))?;
        }
        fs::rename(path, &backup).map_err(|_| HostControlError::backend_failure(false))?;
    }
    if fs::rename(&temporary, path).is_err() {
        if backup.exists() && !path.exists() {
            let _ = fs::rename(&backup, path);
        }
        let _ = fs::remove_file(&temporary);
        return Err(HostControlError::backend_failure(false));
    }
    if backup.exists() {
        fs::remove_file(backup).map_err(|_| HostControlError::backend_failure(false))?;
    }
    Ok(())
}

fn reject_regular_file(path: &Path) -> Result<(), HostControlError> {
    let metadata =
        fs::symlink_metadata(path).map_err(|_| HostControlError::backend_failure(false))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        Err(HostControlError::invalid(
            "Radio system Compose target is not a regular file",
        ))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    use super::{
        COMPOSE_BYTES, RADIO_HUB_CONTAINER, RADIO_HUB_CONTRACT, RADIO_HUB_CONTRACT_LABEL,
        RADIO_HUB_HEALTHCHECK_SOCKET, RADIO_HUB_ROLE, RADIO_HUB_ROLE_LABEL, RADIO_HUB_RUNTIME_USER,
        RADIO_HUB_SECRETS_DIRECTORY, RADIO_HUB_SECRETS_VOLUME, RADIO_HUB_STATE_DIRECTORY,
        RADIO_HUB_STATE_VOLUME, RADIO_HUB_SYSTEM_NETWORK, REMOTE_LIFECYCLE_PROFILE,
        RUNTIME_CONTROLLER_ADMIN_ARGUMENTS, RUNTIME_CONTROLLER_CONTROL_DIRECTORY,
        RUNTIME_CONTROLLER_CONTROL_VOLUME, RUNTIME_CONTROLLER_DISABLE_ARGUMENTS,
        RUNTIME_CONTROLLER_IMAGE_ENV, RUNTIME_CONTROLLER_UP_ARGUMENTS,
        bounded_controller_admin_body, publish_compose_file, validate_image_reference,
    };
    use spacesuit_core::runtime_control::MAX_RUNTIME_CONTROLLER_FRAME_BYTES;

    #[test]
    fn embedded_stack_keeps_engine_authority_in_the_optional_controller() {
        let text = std::str::from_utf8(COMPOSE_BYTES).unwrap();
        let hub = text
            .split_once("  radio-hub:")
            .unwrap()
            .1
            .split_once("\n  runtime-controller:")
            .unwrap()
            .0;
        let controller = text
            .split_once("\n  runtime-controller:")
            .unwrap()
            .1
            .split_once("\nvolumes:")
            .unwrap()
            .0;
        assert!(hub.contains("read_only: true"));
        assert!(hub.contains("cap_drop:"));
        assert!(hub.contains("dev.spacesuit.system-role: radio-hub"));
        assert!(hub.contains("dev.spacesuit.system-contract: \"1\""));
        assert!(!hub.contains("docker.sock"));
        assert!(!hub.contains("ports:"));
        assert!(controller.contains("remote-lifecycle"));
        assert!(controller.contains("docker.sock"));
        assert!(controller.contains("network_mode: none"));
        assert!(controller.contains(RUNTIME_CONTROLLER_IMAGE_ENV));
        assert!(!controller.contains("radio-hub-secrets"));
        assert!(!controller.to_ascii_lowercase().contains("slack"));
        assert!(!text.contains(".devcontainer"));
    }

    #[test]
    fn embedded_hub_compose_matches_the_shared_runtime_contract() {
        let stack: serde_json::Value = serde_yaml_ng::from_slice(COMPOSE_BYTES).unwrap();
        let hub = stack
            .pointer("/services/radio-hub")
            .expect("embedded compose has the Radio Hub service");
        assert_eq!(
            hub.get("container_name")
                .and_then(serde_json::Value::as_str),
            Some(RADIO_HUB_CONTAINER)
        );
        assert_eq!(
            hub.pointer(&format!("/labels/{RADIO_HUB_ROLE_LABEL}"))
                .and_then(serde_json::Value::as_str),
            Some(RADIO_HUB_ROLE)
        );
        assert_eq!(
            hub.pointer(&format!("/labels/{RADIO_HUB_CONTRACT_LABEL}"))
                .and_then(serde_json::Value::as_str),
            Some(RADIO_HUB_CONTRACT)
        );
        assert_eq!(
            hub.get("user").and_then(serde_json::Value::as_str),
            Some(RADIO_HUB_RUNTIME_USER)
        );
        let volumes = hub
            .get("volumes")
            .and_then(serde_json::Value::as_array)
            .unwrap()
            .iter()
            .filter_map(serde_json::Value::as_str)
            .map(|binding| {
                let (source, remainder) = binding.split_once(':').unwrap();
                let resolved_source = stack
                    .pointer(&format!("/volumes/{source}/name"))
                    .and_then(serde_json::Value::as_str)
                    .unwrap();
                format!("{resolved_source}:{remainder}")
            })
            .collect::<Vec<_>>();
        assert_eq!(
            volumes,
            [
                format!("{RADIO_HUB_STATE_VOLUME}:{RADIO_HUB_STATE_DIRECTORY}"),
                format!("{RADIO_HUB_SECRETS_VOLUME}:{RADIO_HUB_SECRETS_DIRECTORY}"),
                format!(
                    "{RUNTIME_CONTROLLER_CONTROL_VOLUME}:{RUNTIME_CONTROLLER_CONTROL_DIRECTORY}:ro"
                ),
            ]
        );
        assert_eq!(
            hub.pointer("/healthcheck/test/4")
                .and_then(serde_json::Value::as_str),
            Some(RADIO_HUB_HEALTHCHECK_SOCKET)
        );
        let network = hub
            .pointer("/networks/0")
            .and_then(serde_json::Value::as_str)
            .unwrap();
        assert_eq!(
            stack
                .pointer(&format!("/networks/{network}/name"))
                .and_then(serde_json::Value::as_str),
            Some(RADIO_HUB_SYSTEM_NETWORK)
        );
        assert!(hub.get("environment").is_none());
    }

    #[test]
    fn controller_lifecycle_activates_only_the_remote_lifecycle_profile() {
        assert_eq!(
            RUNTIME_CONTROLLER_UP_ARGUMENTS,
            [
                "--profile",
                REMOTE_LIFECYCLE_PROFILE,
                "up",
                "--detach",
                "--no-build",
                "--pull",
                "missing",
                "runtime-controller",
            ]
        );
        assert_eq!(
            RUNTIME_CONTROLLER_DISABLE_ARGUMENTS,
            [
                "--profile",
                REMOTE_LIFECYCLE_PROFILE,
                "rm",
                "--force",
                "--stop",
                "runtime-controller",
            ]
        );
    }

    #[test]
    fn controller_admin_uses_only_the_private_client_and_bounded_stdin() {
        assert_eq!(
            RUNTIME_CONTROLLER_ADMIN_ARGUMENTS,
            [
                "container",
                "exec",
                "--interactive",
                "spacesuit-runtime-controller",
                "/usr/local/bin/spacesuit-runtime-controller",
                "admin",
            ]
        );
        assert!(bounded_controller_admin_body(vec![b'x']).is_ok());
        assert!(
            bounded_controller_admin_body(vec![b'x'; MAX_RUNTIME_CONTROLLER_FRAME_BYTES]).is_ok()
        );
        assert!(
            bounded_controller_admin_body(vec![b'x'; MAX_RUNTIME_CONTROLLER_FRAME_BYTES + 1])
                .is_err()
        );
    }

    #[test]
    fn controller_image_override_uses_the_same_bounded_validation_as_the_hub() {
        assert!(validate_image_reference(None, "Runtime Controller").is_ok());
        assert!(
            validate_image_reference(
                Some("ghcr.io/littleware/spacesuit-runtime-controller:latest"),
                "Runtime Controller"
            )
            .is_ok()
        );
        assert!(validate_image_reference(Some(""), "Runtime Controller").is_err());
        assert!(
            validate_image_reference(Some("image with whitespace"), "Runtime Controller").is_err()
        );
    }

    #[test]
    fn compose_file_is_stable_and_rejects_non_file_target() {
        let root = unique_temp_root();
        fs::create_dir_all(&root).unwrap();
        let path = root.join("stack.yaml");
        publish_compose_file(&path).unwrap();
        publish_compose_file(&path).unwrap();
        assert_eq!(fs::read(&path).unwrap(), COMPOSE_BYTES);
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(publish_compose_file(&path).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    fn unique_temp_root() -> PathBuf {
        std::env::temp_dir().join(format!(
            "spacesuit-radio-system-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }
}
