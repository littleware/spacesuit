use std::{
    ffi::{OsStr, OsString},
    fs::{self, File, OpenOptions},
    io::{Read as _, Write as _},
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

use crate::provider::DockerRadioHubAttachmentRestoreOutcome;
use crate::{
    DockerControllerAdminRequest, DockerControllerAdminResponse, DockerEndpointKind,
    DockerFoundationProvider, DockerProduct, DockerResourceSet, DockerTarget,
};

const SYSTEM_PROJECT: &str = "spacesuit-system";
pub(crate) const RADIO_HUB_CONTAINER: &str = "spacesuit-radio-hub";
pub(crate) const RADIO_HUB_ROLE_LABEL: &str = "dev.spacesuit.system-role";
pub(crate) const RADIO_HUB_ROLE: &str = "radio-hub";
pub(crate) const RADIO_HUB_CONTRACT_LABEL: &str = "dev.spacesuit.system-contract";
pub(crate) const RADIO_HUB_CONTRACT: &str = "1";
pub(crate) const RADIO_HUB_RUNTIME_USER: &str = "10001:10001";
pub const RADIO_HUB_SYSTEM_NETWORK: &str = "spacesuit-radio-system";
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
const RADIO_HUB_IMAGE_ENV: &str = "SPACESUIT_RADIO_HUB_IMAGE";
const DEFAULT_RADIO_HUB_IMAGE: &str = "ghcr.io/littleware/spacesuit-radio-hub:latest";
const RUNTIME_CONTROLLER_IMAGE_ENV: &str = "SPACESUIT_RUNTIME_CONTROLLER_IMAGE";
const RUNTIME_CONTROLLER_PRODUCT_ENV: &str = "SPACESUIT_DOCKER_PRODUCT";
const RUNTIME_CONTROLLER_CONTEXT_ENV: &str = "SPACESUIT_DOCKER_CONTEXT";
const RUNTIME_CONTROLLER_ENDPOINT_KIND_ENV: &str = "SPACESUIT_DOCKER_ENDPOINT_KIND";
const COMPOSE_FILE: &str = "spacesuit-system.compose.yaml";
const RADIO_HUB_IMAGE_FILE: &str = "radio-hub.image";
const RUNTIME_CONTROLLER_IMAGE_FILE: &str = "runtime-controller.image";
const CODEX_BUILDER_IMAGE_FILE: &str = "codex-image-builder.image";
const PROJECT_CONTROL_CHECKPOINT: &str = "radio-hub-project-controls.checkpoint";
const COMPOSE_BYTES: &[u8] = include_bytes!("../../../images/system/spacesuit-system.compose.yaml");
const MAX_OUTPUT_BYTES: u64 = 4 * 1024 * 1024;
const MAX_IMAGE_REFERENCE_BYTES: u64 = 4 * 1024;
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
const RADIO_HUB_REMOVE_ARGUMENTS: [&str; 4] = ["rm", "--force", "--stop", "radio-hub"];
const RUNTIME_CONTROLLER_REMOVE_ARGUMENTS: [&str; 6] = [
    "--profile",
    REMOTE_LIFECYCLE_PROFILE,
    "rm",
    "--force",
    "--stop",
    "runtime-controller",
];
const ALL_RUNTIME_REMOVE_ARGUMENTS: [&str; 3] = ["--profile", REMOTE_LIFECYCLE_PROFILE, "down"];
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
const CONTROLLER_ONE_SHOT_ARGUMENTS: [&str; 7] = [
    "--profile",
    REMOTE_LIFECYCLE_PROFILE,
    "run",
    "--rm",
    "--no-deps",
    "--no-TTY",
    "runtime-controller",
];
/// Installation-scoped Docker realization for the Radio system stack.
/// Every child process is bounded and this type hosts no long-running service.
pub struct DockerRadioSystem {
    target: DockerTarget,
    root: PathBuf,
    compose_file: PathBuf,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DockerRadioHubEnsureOutcome {
    Unchanged,
    Recreated,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DockerRadioHubEnsure {
    outcome: DockerRadioHubEnsureOutcome,
    container_id: String,
    recovery_required: bool,
}

impl DockerRadioHubEnsure {
    #[must_use]
    pub const fn outcome(&self) -> DockerRadioHubEnsureOutcome {
        self.outcome
    }

    #[must_use]
    pub const fn project_control_recovery_required(&self) -> bool {
        self.recovery_required
    }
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

    pub fn ensure_hub(
        &self,
        image: Option<&str>,
    ) -> Result<DockerRadioHubEnsure, HostControlError> {
        validate_image_reference(image, "Radio Hub")?;
        if let Some(image) = image {
            publish_configured_image(&self.root.join(RADIO_HUB_IMAGE_FILE), image)?;
        }
        let prior_id = self.container_observation(RADIO_HUB_CONTAINER)?.1;
        let command = self.compose_command([
            "up",
            "--detach",
            "--no-build",
            "--pull",
            "missing",
            "radio-hub",
        ])?;
        require_success(&run(command, None)?)?;
        let deadline = Instant::now() + HUB_READY_TIMEOUT;
        loop {
            match self.container_observation(RADIO_HUB_CONTAINER)? {
                (DockerRadioHubStatus::Healthy, Some(current_id)) => {
                    let checkpoint = read_project_control_checkpoint(
                        &self.root.join(PROJECT_CONTROL_CHECKPOINT),
                    )?;
                    return Ok(DockerRadioHubEnsure {
                        outcome: hub_ensure_outcome(prior_id.as_deref(), &current_id),
                        recovery_required: checkpoint.as_deref() != Some(current_id.as_str()),
                        container_id: current_id,
                    });
                }
                (DockerRadioHubStatus::Healthy, None) => {
                    return Err(HostControlError::backend_failure(true));
                }
                (DockerRadioHubStatus::Stopped | DockerRadioHubStatus::Unhealthy, _) => {
                    return Err(HostControlError::backend_failure(true));
                }
                (DockerRadioHubStatus::Absent | DockerRadioHubStatus::Starting, _)
                    if Instant::now() < deadline =>
                {
                    thread::sleep(Duration::from_millis(250));
                }
                (DockerRadioHubStatus::Absent | DockerRadioHubStatus::Starting, _) => {
                    return Err(HostControlError::backend_failure(true));
                }
            }
        }
    }

    /// Restore only recorded project-control attachments after Compose has
    /// recreated an otherwise healthy Hub container.
    pub fn reattach_project_controls(
        &self,
        resources: &[DockerResourceSet],
    ) -> Result<(), HostControlError> {
        let mut provider = DockerFoundationProvider::new(self.target.clone());
        for resources in resources
            .iter()
            .filter(|resources| resources.target_fingerprint == *self.target.fingerprint())
        {
            match provider
                .restore_radio_hub_attachment(resources)
                .map_err(|failure| HostControlError::backend_failure(failure.retryable))?
            {
                DockerRadioHubAttachmentRestoreOutcome::Complete
                | DockerRadioHubAttachmentRestoreOutcome::Stale => {}
            }
        }
        Ok(())
    }

    /// Publish the exact Hub generation only after every recorded attachment
    /// has been reconciled. A crash or partial failure leaves the prior value.
    pub fn complete_project_control_recovery(
        &self,
        ensured: &DockerRadioHubEnsure,
    ) -> Result<(), HostControlError> {
        match self.container_observation(RADIO_HUB_CONTAINER)? {
            (DockerRadioHubStatus::Healthy, Some(current_id))
                if current_id == ensured.container_id =>
            {
                publish_project_control_checkpoint(
                    &self.root.join(PROJECT_CONTROL_CHECKPOINT),
                    &ensured.container_id,
                )
            }
            _ => Err(HostControlError::backend_failure(true)),
        }
    }

    /// Ensure the optional installation-scoped Runtime Controller is running.
    /// The Compose profile is activated only by this explicit lifecycle call.
    pub fn ensure_runtime_controller(&self, image: Option<&str>) -> Result<(), HostControlError> {
        validate_image_reference(image, "Runtime Controller")?;
        if let Some(image) = image {
            publish_configured_image(&self.root.join(RUNTIME_CONTROLLER_IMAGE_FILE), image)?;
        }
        if let Ok(builder) = std::env::var(crate::codex_preparation::BUILDER_IMAGE_ENV) {
            let path = self.root.join(CODEX_BUILDER_IMAGE_FILE);
            if builder.is_empty() {
                remove_regular_file_if_present(&path, "configured optional builder image")?;
            } else {
                crate::ContainerImage::new(builder.clone())?;
                publish_configured_image(&path, &builder)?;
            }
        }
        let command = self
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
        require_success(&run(command, None)?)?;
        let deadline = Instant::now() + RUNTIME_CONTROLLER_READY_TIMEOUT;
        loop {
            match self.runtime_controller_status()? {
                DockerRadioHubStatus::Healthy => return Ok(()),
                DockerRadioHubStatus::Stopped | DockerRadioHubStatus::Unhealthy => {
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

    /// Remove the installation-scoped Hub runtime while retaining every named
    /// state, secret, and control volume.
    pub fn remove_hub_runtime(&self) -> Result<(), HostControlError> {
        require_success(&run(
            self.compose_command(RADIO_HUB_REMOVE_ARGUMENTS)?,
            None,
        )?)?;
        if self.hub_status()? != DockerRadioHubStatus::Absent {
            return Err(HostControlError::backend_failure(true));
        }
        Ok(())
    }

    /// Remove the installation-scoped Runtime Controller while retaining every
    /// named state and control volume.
    pub fn remove_runtime_controller(&self) -> Result<(), HostControlError> {
        require_success(&run(
            self.compose_command(RUNTIME_CONTROLLER_REMOVE_ARGUMENTS)?,
            None,
        )?)?;
        if self.runtime_controller_status()? != DockerRadioHubStatus::Absent {
            return Err(HostControlError::backend_failure(true));
        }
        Ok(())
    }

    /// Remove all installation-scoped system runtimes and the shared network
    /// while retaining every named state, secret, and control volume.
    pub fn remove_all_runtimes(&self) -> Result<(), HostControlError> {
        require_success(&run(
            self.compose_command(ALL_RUNTIME_REMOVE_ARGUMENTS)?,
            None,
        )?)?;
        for container in [RADIO_HUB_CONTAINER, RUNTIME_CONTROLLER_CONTAINER] {
            if self.container_status(container)? != DockerRadioHubStatus::Absent {
                return Err(HostControlError::backend_failure(true));
            }
        }
        if self.system_network_exists()? {
            return Err(HostControlError::backend_failure(true));
        }
        Ok(())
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
        let body = encode_controller_admin(request)?;
        let outcome = run(
            self.docker_command(RUNTIME_CONTROLLER_ADMIN_ARGUMENTS)?,
            Some(body),
        )?;
        decode_controller_admin_response(outcome)
    }

    /// Execute one bounded administrative request against retained Controller
    /// state without starting its long-lived, engine-authorized service.
    pub fn controller_admin_once(
        &self,
        request: &DockerControllerAdminRequest,
    ) -> Result<DockerControllerAdminResponse, HostControlError> {
        let body = encode_controller_admin(request)?;
        let outcome = run(self.controller_one_shot_command("admin-once")?, Some(body))?;
        decode_controller_admin_response(outcome)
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
        decode_controller_response(outcome)
    }

    /// Execute one bounded lifecycle request against retained Controller state
    /// without leaving the privileged service running.
    pub fn controller_request_once(
        &self,
        request: &RuntimeControllerControlRequest,
    ) -> Result<RuntimeControllerControlResponse, HostControlError> {
        let body =
            serde_json::to_vec(request).map_err(|_| HostControlError::backend_failure(false))?;
        let outcome = run(
            self.controller_one_shot_command("request-once")?,
            Some(bounded_controller_admin_body(body)?),
        )?;
        decode_controller_response(outcome)
    }

    fn container_status(&self, container: &str) -> Result<DockerRadioHubStatus, HostControlError> {
        Ok(self.container_observation(container)?.0)
    }

    fn system_network_exists(&self) -> Result<bool, HostControlError> {
        let filter = format!("name=^{RADIO_HUB_SYSTEM_NETWORK}$");
        let outcome = run(
            self.docker_command([
                "network",
                "ls",
                "--no-trunc",
                "--filter",
                filter.as_str(),
                "--format",
                "{{.ID}}\t{{.Name}}",
            ])?,
            None,
        )?;
        Ok(parse_named_resource_listing(&outcome, RADIO_HUB_SYSTEM_NETWORK)?.is_some())
    }

    fn container_observation(
        &self,
        container: &str,
    ) -> Result<(DockerRadioHubStatus, Option<String>), HostControlError> {
        container_observation(self.target.context(), container)
    }

    /// Invoke the Hub's local in-container admin client. The optional body is
    /// sent only through stdin and is zeroed by the process supervisor.
    pub fn hub_admin(
        &self,
        arguments: impl IntoIterator<Item = impl AsRef<OsStr>>,
        body: Zeroizing<Vec<u8>>,
    ) -> Result<Vec<u8>, HostControlError> {
        hub_admin_for_context(self.target.context(), arguments, body)
    }

    /// Execute one Hub administration action against retained named volumes
    /// and exit without starting its provider-facing runtime.
    pub fn hub_admin_once(
        &self,
        arguments: impl IntoIterator<Item = impl AsRef<OsStr>>,
        body: Zeroizing<Vec<u8>>,
    ) -> Result<Vec<u8>, HostControlError> {
        let image = read_configured_image(&self.root.join(RADIO_HUB_IMAGE_FILE), "Radio Hub")?;
        hub_admin_once_for_context(
            self.target.context(),
            image.as_deref().unwrap_or(DEFAULT_RADIO_HUB_IMAGE),
            arguments,
            body,
        )
    }

    fn controller_one_shot_command(
        &self,
        action: &'static str,
    ) -> Result<NativeCommand, HostControlError> {
        Ok(self
            .compose_command(CONTROLLER_ONE_SHOT_ARGUMENTS)?
            .arg(action)
            .arg("--runtime-id")
            .arg("local-runtime")
            .arg("--product")
            .arg(docker_product_name(self.target.product()))
            .arg("--context")
            .arg(self.target.context())
            .arg("--endpoint-kind")
            .arg(docker_endpoint_kind_name(self.target.endpoint_kind()))
            .env(
                RUNTIME_CONTROLLER_PRODUCT_ENV,
                docker_product_name(self.target.product()),
            )
            .env(RUNTIME_CONTROLLER_CONTEXT_ENV, self.target.context())
            .env(
                RUNTIME_CONTROLLER_ENDPOINT_KIND_ENV,
                docker_endpoint_kind_name(self.target.endpoint_kind()),
            ))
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
        for (name, image) in configured_image_environment(&self.root)? {
            command = command.env(name, image);
        }
        Ok(command)
    }

    fn docker_command<I, S>(&self, arguments: I) -> Result<NativeCommand, HostControlError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        docker_command(self.target.context(), arguments)
    }
}

fn container_observation(
    context: &str,
    container: &str,
) -> Result<(DockerRadioHubStatus, Option<String>), HostControlError> {
    let filter = format!("name=^/{container}$");
    let listing = run(
        docker_command(
            context,
            [
                "container",
                "ls",
                "--all",
                "--no-trunc",
                "--filter",
                filter.as_str(),
                "--format",
                "{{.ID}}\t{{.Names}}",
            ],
        )?,
        None,
    )?;
    let Some(listed_id) = parse_named_resource_listing(&listing, container)? else {
        return Ok((DockerRadioHubStatus::Absent, None));
    };
    let outcome = run(
        docker_command(
            context,
            [
                "container",
                "inspect",
                "--format",
                "{{.Id}}\t{{if .State.Running}}{{if .State.Health}}{{.State.Health.Status}}{{else}}running{{end}}{{else}}stopped{{end}}",
                listed_id.as_str(),
            ],
        )?,
        None,
    )?;
    require_success(&outcome)?;
    let value = std::str::from_utf8(&outcome.stdout)
        .map_err(|_| HostControlError::backend_failure(false))?
        .trim();
    let (id, status) = value
        .split_once('\t')
        .ok_or_else(|| HostControlError::backend_failure(false))?;
    if id != listed_id || id.len() != 64 || !id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(HostControlError::backend_failure(false));
    }
    let status = parse_container_status(status)?;
    Ok((status, Some(id.to_owned())))
}

/// Reconcile retained Hub state without requiring its provider-facing process.
/// A concurrent start is serialized by the Hub's existing exclusive state lease.
pub(crate) fn hub_reconcile_for_context(
    context: &str,
    arguments: impl IntoIterator<Item = impl AsRef<OsStr>>,
    body: Zeroizing<Vec<u8>>,
) -> Result<Vec<u8>, HostControlError> {
    match container_observation(context, RADIO_HUB_CONTAINER)?.0 {
        DockerRadioHubStatus::Healthy => hub_admin_for_context(context, arguments, body),
        DockerRadioHubStatus::Absent | DockerRadioHubStatus::Stopped => {
            let image = std::env::var(RADIO_HUB_IMAGE_ENV).map_err(|_| {
                HostControlError::invalid("the configured Radio Hub image is unavailable")
            })?;
            hub_admin_once_for_context(context, &image, arguments, body)
        }
        DockerRadioHubStatus::Starting | DockerRadioHubStatus::Unhealthy => {
            Err(HostControlError::backend_failure(true))
        }
    }
}

fn hub_admin_once_for_context(
    context: &str,
    image: &str,
    arguments: impl IntoIterator<Item = impl AsRef<OsStr>>,
    body: Zeroizing<Vec<u8>>,
) -> Result<Vec<u8>, HostControlError> {
    validate_image_reference(Some(image), "Radio Hub")?;
    // Inspect before mounting: a missing volume must not silently create empty
    // Hub state and turn an unavailable route into an apparently absent one.
    require_success(&run(
        docker_command(
            context,
            [
                "volume",
                "inspect",
                RADIO_HUB_STATE_VOLUME,
                RADIO_HUB_SECRETS_VOLUME,
                RUNTIME_CONTROLLER_CONTROL_VOLUME,
            ],
        )?,
        None,
    )?)?;
    let command = hub_one_shot_command(context, image)?
        .args(arguments.into_iter().map(|value| value.as_ref().to_owned()));
    natural_bounded_output(run(command, Some(body))?, MAX_OUTPUT_BYTES as usize)
}

fn hub_one_shot_command(context: &str, image: &str) -> Result<NativeCommand, HostControlError> {
    Ok(docker_command(
        context,
        [
            "container", "run", "--rm", "--interactive", "--network", "none",
            "--read-only", "--user", RADIO_HUB_RUNTIME_USER, "--cap-drop", "ALL",
            "--security-opt", "no-new-privileges:true", "--no-healthcheck",
        ],
    )?
    .arg("--tmpfs")
    .arg(format!("/run:{RADIO_HUB_TMPFS_OPTIONS}"))
    .arg("--tmpfs")
    .arg(format!("/tmp:{RADIO_HUB_TMPFS_OPTIONS}"))
    .arg("--mount")
    .arg(format!(
        "type=volume,source={RADIO_HUB_STATE_VOLUME},target={RADIO_HUB_STATE_DIRECTORY},volume-nocopy"
    ))
    .arg("--mount")
    .arg(format!(
        "type=volume,source={RADIO_HUB_SECRETS_VOLUME},target={RADIO_HUB_SECRETS_DIRECTORY},volume-nocopy"
    ))
    .arg("--mount")
    .arg(format!(
        "type=volume,source={RUNTIME_CONTROLLER_CONTROL_VOLUME},target={RUNTIME_CONTROLLER_CONTROL_DIRECTORY},readonly,volume-nocopy"
    ))
    .arg("--")
    .arg(image)
    .arg("admin-once")
    .arg("--state-root")
    .arg(RADIO_HUB_STATE_DIRECTORY)
    .arg("--secrets-root")
    .arg(RADIO_HUB_SECRETS_DIRECTORY))
}

/// The same private Hub admin client from a native target or mounted engine.
/// It neither opens host configuration nor provisions another system stack.
pub(crate) fn hub_admin_for_context(
    context: &str,
    arguments: impl IntoIterator<Item = impl AsRef<OsStr>>,
    body: Zeroizing<Vec<u8>>,
) -> Result<Vec<u8>, HostControlError> {
    let command = docker_command(
        context,
        [
            "container",
            "exec",
            "--interactive",
            RADIO_HUB_CONTAINER,
            "/usr/local/bin/spacesuit-radio-hub",
            "admin",
        ],
    )?
    .args(arguments.into_iter().map(|value| value.as_ref().to_owned()));
    natural_bounded_output(run(command, Some(body))?, MAX_OUTPUT_BYTES as usize)
}

fn docker_command(
    context: &str,
    arguments: impl IntoIterator<Item = impl AsRef<OsStr>>,
) -> Result<NativeCommand, HostControlError> {
    let mut command = NativeCommand::new("docker")?
        .arg("--context")
        .arg(context)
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

fn hub_ensure_outcome(prior_id: Option<&str>, current_id: &str) -> DockerRadioHubEnsureOutcome {
    if prior_id == Some(current_id) {
        DockerRadioHubEnsureOutcome::Unchanged
    } else {
        DockerRadioHubEnsureOutcome::Recreated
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

fn decode_controller_admin_response(
    outcome: SupervisedProcessOutcome,
) -> Result<DockerControllerAdminResponse, HostControlError> {
    if outcome.stdout.is_empty() || outcome.stdout.len() > MAX_RUNTIME_CONTROLLER_FRAME_BYTES {
        return Err(HostControlError::backend_failure(false));
    }
    let response: DockerControllerAdminResponse = serde_json::from_slice(&outcome.stdout)
        .map_err(|_| HostControlError::backend_failure(false))?;
    let response_succeeded = !matches!(
        response,
        DockerControllerAdminResponse::Failed { .. }
            | DockerControllerAdminResponse::ProjectNameConflict
    );
    if response_succeeded == success(&outcome) {
        if matches!(response, DockerControllerAdminResponse::ProjectNameConflict) {
            return Err(crate::runtime_control::project_name_conflict());
        }
        Ok(response)
    } else {
        Err(HostControlError::backend_failure(false))
    }
}

fn decode_controller_response(
    outcome: SupervisedProcessOutcome,
) -> Result<RuntimeControllerControlResponse, HostControlError> {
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

fn natural_bounded_output(
    outcome: SupervisedProcessOutcome,
    maximum: usize,
) -> Result<Vec<u8>, HostControlError> {
    if outcome.termination != SupervisedTermination::Natural
        || !matches!(outcome.process, NativeProcessTermination::Exit { .. })
        || outcome.stdout.is_empty()
        || outcome.stdout.len() > maximum
    {
        Err(HostControlError::backend_failure(true))
    } else {
        Ok(outcome.stdout)
    }
}

fn encode_controller_admin(
    request: &DockerControllerAdminRequest,
) -> Result<Zeroizing<Vec<u8>>, HostControlError> {
    let body = Zeroizing::new(
        serde_json::to_vec(request).map_err(|_| HostControlError::backend_failure(false))?,
    );
    let maximum = if matches!(
        request,
        DockerControllerAdminRequest::ConfigureCollaboration { .. }
    ) {
        spacesuit_collaboration_protocol::payload::MAX_BUNDLE_BYTES + 1024
    } else if matches!(
        request,
        DockerControllerAdminRequest::RegisterProject { .. }
            | DockerControllerAdminRequest::LaunchPrepared { .. }
            | DockerControllerAdminRequest::SyncGenerated { .. }
            | DockerControllerAdminRequest::RefreshAuthentication { .. }
    ) {
        crate::MAX_PREPARED_PROJECT_BYTES
    } else {
        MAX_RUNTIME_CONTROLLER_FRAME_BYTES
    };
    if body.is_empty() || body.len() > maximum {
        return Err(HostControlError::invalid(
            "Runtime Controller admin request exceeds its bounded transport",
        ));
    }
    Ok(body)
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
    Stopped,
    Starting,
    Healthy,
    Unhealthy,
}

fn parse_named_resource_listing(
    outcome: &SupervisedProcessOutcome,
    expected_name: &str,
) -> Result<Option<String>, HostControlError> {
    require_success(outcome)?;
    let value = std::str::from_utf8(&outcome.stdout)
        .map_err(|_| HostControlError::backend_failure(false))?
        .trim();
    if value.is_empty() {
        return Ok(None);
    }
    if value.lines().count() != 1 {
        return Err(HostControlError::backend_failure(false));
    }
    let (id, name) = value
        .split_once('\t')
        .ok_or_else(|| HostControlError::backend_failure(false))?;
    if name != expected_name || id.len() != 64 || !id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(HostControlError::backend_failure(false));
    }
    Ok(Some(id.to_owned()))
}

fn parse_container_status(status: &str) -> Result<DockerRadioHubStatus, HostControlError> {
    match status {
        "healthy" => Ok(DockerRadioHubStatus::Healthy),
        "starting" | "running" => Ok(DockerRadioHubStatus::Starting),
        "stopped" => Ok(DockerRadioHubStatus::Stopped),
        "unhealthy" => Ok(DockerRadioHubStatus::Unhealthy),
        _ => Err(HostControlError::backend_failure(false)),
    }
}

fn validate_image_reference(image: Option<&str>, component: &str) -> Result<(), HostControlError> {
    if image.is_some_and(|value| {
        value.is_empty()
            || value.len() > MAX_IMAGE_REFERENCE_BYTES as usize
            || value
                .chars()
                .any(|character| character.is_control() || character.is_whitespace())
    }) {
        Err(HostControlError::invalid(format!(
            "{component} image reference is invalid"
        )))
    } else {
        Ok(())
    }
}

fn configured_image_environment(
    root: &Path,
) -> Result<Vec<(&'static str, String)>, HostControlError> {
    let mut configured = Vec::with_capacity(2);
    for (name, path, component) in [
        (
            RADIO_HUB_IMAGE_ENV,
            root.join(RADIO_HUB_IMAGE_FILE),
            "Radio Hub",
        ),
        (
            RUNTIME_CONTROLLER_IMAGE_ENV,
            root.join(RUNTIME_CONTROLLER_IMAGE_FILE),
            "Runtime Controller",
        ),
        (
            crate::codex_preparation::BUILDER_IMAGE_ENV,
            root.join(CODEX_BUILDER_IMAGE_FILE),
            "Codex image builder",
        ),
    ] {
        if let Some(image) = read_configured_image(&path, component)? {
            configured.push((name, image));
        }
    }
    Ok(configured)
}

fn read_configured_image(path: &Path, component: &str) -> Result<Option<String>, HostControlError> {
    recover_configured_image(path)?;
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(HostControlError::backend_failure(false)),
    };
    let metadata = file
        .metadata()
        .map_err(|_| HostControlError::backend_failure(false))?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > MAX_IMAGE_REFERENCE_BYTES {
        return Err(HostControlError::invalid(format!(
            "{component} configured image record is invalid"
        )));
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(MAX_IMAGE_REFERENCE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| HostControlError::backend_failure(false))?;
    let image = String::from_utf8(bytes).map_err(|_| {
        HostControlError::invalid(format!("{component} configured image record is invalid"))
    })?;
    validate_image_reference(Some(&image), component)?;
    Ok(Some(image))
}

fn publish_configured_image(path: &Path, image: &str) -> Result<(), HostControlError> {
    validate_image_reference(Some(image), "system component")?;
    if read_configured_image(path, "system component")?.as_deref() == Some(image) {
        return Ok(());
    }
    let temporary = sidecar_path(path, &format!("new-{}", std::process::id()))?;
    let backup = sidecar_path(path, "previous")?;
    remove_regular_file_if_present(&temporary, "configured image staging target")?;
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temporary)
        .map_err(|_| HostControlError::backend_failure(false))?;
    if file
        .write_all(image.as_bytes())
        .and_then(|()| file.sync_all())
        .is_err()
    {
        let _ = fs::remove_file(&temporary);
        return Err(HostControlError::backend_failure(false));
    }

    remove_regular_file_if_present(&backup, "configured image backup")?;
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
            let _ = fs::remove_file(&temporary);
            return Err(HostControlError::invalid(
                "configured image target is not a regular file",
            ));
        }
        Ok(_) => {
            fs::rename(path, &backup).map_err(|_| HostControlError::backend_failure(false))?;
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(HostControlError::backend_failure(false)),
    }
    if fs::rename(&temporary, path).is_err() {
        if backup.exists() && !path.exists() {
            let _ = fs::rename(&backup, path);
        }
        let _ = fs::remove_file(&temporary);
        return Err(HostControlError::backend_failure(false));
    }
    sync_parent_directory(path)?;
    remove_regular_file_if_present(&backup, "configured image backup")?;
    sync_parent_directory(path)
}

fn recover_configured_image(path: &Path) -> Result<(), HostControlError> {
    let backup = sidecar_path(path, "previous")?;
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
            return Err(HostControlError::invalid(
                "configured image target is not a regular file",
            ));
        }
        Ok(_) => {
            remove_regular_file_if_present(&backup, "configured image backup")?;
            return Ok(());
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(HostControlError::backend_failure(false)),
    }
    match fs::symlink_metadata(&backup) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => Err(
            HostControlError::invalid("configured image backup is not a regular file"),
        ),
        Ok(_) => {
            fs::rename(&backup, path).map_err(|_| HostControlError::backend_failure(false))?;
            sync_parent_directory(path)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(HostControlError::backend_failure(false)),
    }
}

fn sidecar_path(path: &Path, suffix: &str) -> Result<PathBuf, HostControlError> {
    let file_name = path
        .file_name()
        .ok_or_else(|| HostControlError::backend_failure(false))?;
    let mut sidecar = file_name.to_os_string();
    sidecar.push(format!(".{suffix}"));
    Ok(path.with_file_name(sidecar))
}

fn remove_regular_file_if_present(path: &Path, description: &str) -> Result<(), HostControlError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => Err(
            HostControlError::invalid(format!("{description} is not a regular file")),
        ),
        Ok(_) => fs::remove_file(path).map_err(|_| HostControlError::backend_failure(false)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(HostControlError::backend_failure(false)),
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

fn read_project_control_checkpoint(path: &Path) -> Result<Option<String>, HostControlError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
            return Err(HostControlError::invalid(
                "Radio system recovery checkpoint is not a regular file",
            ));
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(HostControlError::backend_failure(false)),
    }
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(HostControlError::backend_failure(false)),
    };
    let metadata = file
        .metadata()
        .map_err(|_| HostControlError::backend_failure(false))?;
    if !metadata.is_file() || metadata.len() != 64 {
        return Ok(None);
    }
    let mut bytes = Vec::with_capacity(64);
    file.take(65)
        .read_to_end(&mut bytes)
        .map_err(|_| HostControlError::backend_failure(false))?;
    if bytes.len() != 64 || !bytes.iter().all(u8::is_ascii_hexdigit) {
        return Ok(None);
    }
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| HostControlError::backend_failure(false))
}

fn publish_project_control_checkpoint(
    path: &Path,
    container_id: &str,
) -> Result<(), HostControlError> {
    if container_id.len() != 64 || !container_id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(HostControlError::backend_failure(false));
    }
    if read_project_control_checkpoint(path)?.as_deref() == Some(container_id) {
        return Ok(());
    }
    let file_name = path
        .file_name()
        .ok_or_else(|| HostControlError::backend_failure(false))?;
    let mut temporary_name = file_name.to_os_string();
    temporary_name.push(format!(".new-{}", std::process::id()));
    let temporary = path.with_file_name(temporary_name);
    match fs::symlink_metadata(&temporary) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
            return Err(HostControlError::invalid(
                "Radio system recovery checkpoint staging target is not a regular file",
            ));
        }
        Ok(_) => {
            fs::remove_file(&temporary).map_err(|_| HostControlError::backend_failure(false))?
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(HostControlError::backend_failure(false)),
    }
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temporary)
        .map_err(|_| HostControlError::backend_failure(false))?;
    file.write_all(container_id.as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(|_| HostControlError::backend_failure(false))?;
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
            let _ = fs::remove_file(&temporary);
            return Err(HostControlError::invalid(
                "Radio system recovery checkpoint is not a regular file",
            ));
        }
        Ok(_) => {
            fs::remove_file(path).map_err(|_| HostControlError::backend_failure(false))?;
            sync_parent_directory(path)?;
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(HostControlError::backend_failure(false)),
    }
    fs::rename(&temporary, path).map_err(|_| HostControlError::backend_failure(false))?;
    sync_parent_directory(path)
}

#[cfg(unix)]
fn sync_parent_directory(path: &Path) -> Result<(), HostControlError> {
    let parent = path
        .parent()
        .ok_or_else(|| HostControlError::backend_failure(false))?;
    File::open(parent)
        .and_then(|directory| directory.sync_all())
        .map_err(|_| HostControlError::backend_failure(false))
}

#[cfg(not(unix))]
fn sync_parent_directory(_path: &Path) -> Result<(), HostControlError> {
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
        ALL_RUNTIME_REMOVE_ARGUMENTS, COMPOSE_BYTES, CONTROLLER_ONE_SHOT_ARGUMENTS,
        DockerRadioHubEnsureOutcome, PROJECT_CONTROL_CHECKPOINT, RADIO_HUB_CONTAINER,
        RADIO_HUB_CONTRACT, RADIO_HUB_CONTRACT_LABEL, RADIO_HUB_HEALTHCHECK_SOCKET,
        RADIO_HUB_IMAGE_ENV, RADIO_HUB_IMAGE_FILE, RADIO_HUB_REMOVE_ARGUMENTS, RADIO_HUB_ROLE,
        RADIO_HUB_ROLE_LABEL, RADIO_HUB_RUNTIME_USER, RADIO_HUB_SECRETS_DIRECTORY,
        RADIO_HUB_SECRETS_VOLUME, RADIO_HUB_STATE_DIRECTORY, RADIO_HUB_STATE_VOLUME,
        RADIO_HUB_SYSTEM_NETWORK, REMOTE_LIFECYCLE_PROFILE, RUNTIME_CONTROLLER_ADMIN_ARGUMENTS,
        RUNTIME_CONTROLLER_CONTROL_DIRECTORY, RUNTIME_CONTROLLER_CONTROL_VOLUME,
        RUNTIME_CONTROLLER_DISABLE_ARGUMENTS, RUNTIME_CONTROLLER_IMAGE_ENV,
        RUNTIME_CONTROLLER_IMAGE_FILE, RUNTIME_CONTROLLER_REMOVE_ARGUMENTS,
        RUNTIME_CONTROLLER_UP_ARGUMENTS, bounded_controller_admin_body,
        configured_image_environment, decode_controller_admin_response, hub_ensure_outcome,
        natural_bounded_output, parse_container_status, parse_named_resource_listing,
        publish_compose_file, publish_configured_image, publish_project_control_checkpoint,
        read_project_control_checkpoint, sidecar_path, validate_image_reference,
    };
    use crate::DockerControllerAdminResponse;
    use spacesuit_core::{
        process::{NativeProcessTermination, SupervisedProcessOutcome, SupervisedTermination},
        runtime_control::{MAX_RUNTIME_CONTROLLER_FRAME_BYTES, RuntimeControllerControlFailure},
    };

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
        assert!(controller.contains("network_mode: bridge"));
        assert!(!controller.contains("ports:"));
        assert!(controller.contains(RUNTIME_CONTROLLER_IMAGE_ENV));
        assert!(!controller.contains("radio-hub-secrets"));
        assert!(!controller.to_ascii_lowercase().contains("slack"));
        assert!(!text.contains(".devcontainer"));
    }

    #[test]
    fn hub_generation_changes_only_when_the_immutable_container_changes() {
        assert_eq!(
            hub_ensure_outcome(Some("container-a"), "container-a"),
            DockerRadioHubEnsureOutcome::Unchanged
        );
        assert_eq!(
            hub_ensure_outcome(Some("container-a"), "container-b"),
            DockerRadioHubEnsureOutcome::Recreated
        );
        assert_eq!(
            hub_ensure_outcome(None, "container-a"),
            DockerRadioHubEnsureOutcome::Recreated
        );
    }

    #[test]
    fn stopped_and_unhealthy_container_states_remain_distinct() {
        assert_eq!(
            parse_container_status("stopped").unwrap(),
            super::DockerRadioHubStatus::Stopped
        );
        assert_eq!(
            parse_container_status("unhealthy").unwrap(),
            super::DockerRadioHubStatus::Unhealthy
        );
    }

    #[test]
    fn only_a_successful_empty_listing_means_resource_absence() {
        let outcome = process_outcome(SupervisedTermination::Natural, 0, Vec::new());
        assert_eq!(
            parse_named_resource_listing(&outcome, "spacesuit-radio-hub").unwrap(),
            None
        );

        let id = "a".repeat(64);
        let outcome = process_outcome(
            SupervisedTermination::Natural,
            0,
            format!("{id}\tspacesuit-radio-hub\n").into_bytes(),
        );
        assert_eq!(
            parse_named_resource_listing(&outcome, "spacesuit-radio-hub").unwrap(),
            Some(id)
        );

        for outcome in [
            process_outcome(SupervisedTermination::Natural, 1, Vec::new()),
            process_outcome(SupervisedTermination::TimedOut, 0, Vec::new()),
        ] {
            assert!(
                parse_named_resource_listing(&outcome, "spacesuit-radio-hub")
                    .unwrap_err()
                    .retryable
            );
        }
    }

    #[test]
    fn project_control_checkpoint_retries_after_partial_failure_and_unchanged_ensure() {
        let root = unique_temp_root();
        fs::create_dir(&root).unwrap();
        let checkpoint = root.join(PROJECT_CONTROL_CHECKPOINT);
        let prior = "a".repeat(64);
        let current = "b".repeat(64);

        publish_project_control_checkpoint(&checkpoint, &prior).unwrap();
        assert_eq!(
            read_project_control_checkpoint(&checkpoint).unwrap(),
            Some(prior)
        );
        // A partial restoration publishes nothing. A later unchanged ensure
        // observes the same mismatch and therefore retries the exact scan.
        assert_ne!(
            read_project_control_checkpoint(&checkpoint)
                .unwrap()
                .as_deref(),
            Some(current.as_str())
        );
        assert_ne!(
            read_project_control_checkpoint(&checkpoint)
                .unwrap()
                .as_deref(),
            Some(current.as_str())
        );
        publish_project_control_checkpoint(&checkpoint, &current).unwrap();
        assert_eq!(
            read_project_control_checkpoint(&checkpoint)
                .unwrap()
                .as_deref(),
            Some(current.as_str())
        );

        fs::remove_dir_all(root).unwrap();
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
        let selected_hub_image = format!(
            "${{{RADIO_HUB_IMAGE_ENV}:-{}}}",
            super::DEFAULT_RADIO_HUB_IMAGE
        );
        assert_eq!(hub["image"], selected_hub_image);
        assert_eq!(
            stack["services"]["runtime-controller"]["environment"][RADIO_HUB_IMAGE_ENV],
            selected_hub_image
        );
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
    fn hub_removal_uses_service_scoped_compose_rm_without_removing_volumes() {
        assert_eq!(
            RADIO_HUB_REMOVE_ARGUMENTS,
            ["rm", "--force", "--stop", "radio-hub"]
        );
        assert!(!RADIO_HUB_REMOVE_ARGUMENTS.contains(&"--volumes"));
    }

    #[test]
    fn controller_removal_uses_service_scoped_compose_rm_without_removing_volumes() {
        assert_eq!(
            RUNTIME_CONTROLLER_REMOVE_ARGUMENTS,
            [
                "--profile",
                REMOTE_LIFECYCLE_PROFILE,
                "rm",
                "--force",
                "--stop",
                "runtime-controller"
            ]
        );
        assert!(!RUNTIME_CONTROLLER_REMOVE_ARGUMENTS.contains(&"--volumes"));
    }

    #[test]
    fn all_runtime_teardown_uses_profiled_compose_down_without_removing_volumes() {
        assert_eq!(
            ALL_RUNTIME_REMOVE_ARGUMENTS,
            ["--profile", REMOTE_LIFECYCLE_PROFILE, "down"]
        );
        assert!(!ALL_RUNTIME_REMOVE_ARGUMENTS.contains(&"--volumes"));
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
    fn private_maintenance_transports_captured_files() {
        use crate::DockerControllerAdminRequest;
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        use spacesuit_core::{
            configuration::Digest, runtime_control::RUNTIME_CONTROLLER_CONTRACT_VERSION,
        };

        let content = vec![b'x'; 2 * 1024 * 1024];
        let encoded = STANDARD.encode(&content);
        let digest = Digest::of_bytes(&content);
        let file = serde_json::json!({
            "projectionId": "selected-file", "targetClaimIdDigest": digest,
            "targetPath": "/workspace/generated.txt", "permissions": 384,
            "sourceVersion": "auth-source-00000000000000000000000000000000",
            "integrityDigest": digest, "content": encoded,
        });
        let authentication = serde_json::json!({
            "projectionId": "selected-auth", "targetClaimIdDigest": digest,
            "targetPath": "/home/developer/.codex/auth.json", "planFingerprint": digest,
            "sourceVersion": "auth-source-00000000000000000000000000000000",
            "priorSourceVersion": null, "integrityDigest": digest, "secret": encoded,
        });
        for operation in ["sync-generated", "refresh-authentication"] {
            let request = serde_json::json!({
                "contractVersion": RUNTIME_CONTROLLER_CONTRACT_VERSION,
                "operation": operation, "runtimeId": "runtime", "projectId": "project",
                "environmentId": "environment", "registrationGeneration": 1,
                "expectedEnvironmentGeneration": 1, "idempotencyKey": "maintenance",
            });
            let value = if operation == "sync-generated" {
                serde_json::json!({"kind":operation, "request":request,
                    "configuration_digest":digest, "files":[file]})
            } else {
                serde_json::json!({"kind":operation, "request":request,
                    "authentication":authentication})
            };
            let request: DockerControllerAdminRequest = serde_json::from_value(value).unwrap();
            let body = super::encode_controller_admin(&request).unwrap();
            let decoded: DockerControllerAdminRequest =
                spacesuit_core::runtime_control::read_bounded_runtime_controller_admin_json(
                    body.as_slice(),
                )
                .unwrap();
            assert_eq!(
                serde_json::to_value(decoded).unwrap(),
                serde_json::to_value(request).unwrap()
            );
        }
    }

    #[test]
    fn controller_one_shot_admin_uses_an_ephemeral_no_dependency_compose_run() {
        assert_eq!(
            CONTROLLER_ONE_SHOT_ARGUMENTS,
            [
                "--profile",
                REMOTE_LIFECYCLE_PROFILE,
                "run",
                "--rm",
                "--no-deps",
                "--no-TTY",
                "runtime-controller",
            ]
        );
    }

    #[test]
    fn hub_admin_preserves_typed_failure_output_but_not_unknown_termination() {
        let body = br#"{"ok":false,"error":{"code":"HUB_BUSY"}}"#.to_vec();
        assert_eq!(
            natural_bounded_output(
                process_outcome(SupervisedTermination::Natural, 1, body.clone()),
                1024,
            )
            .unwrap(),
            body
        );
        assert!(
            natural_bounded_output(
                process_outcome(SupervisedTermination::TimedOut, 1, b"partial".to_vec()),
                1024,
            )
            .unwrap_err()
            .retryable
        );
    }

    #[test]
    fn controller_admin_accepts_successful_environment_release() {
        let body = br#"{"kind":"released","runtime_id":"local-runtime","project_id":"project-1","environment_id":"environment-1","environment_generation":1}"#;
        let response = decode_controller_admin_response(process_outcome(
            SupervisedTermination::Natural,
            0,
            body.to_vec(),
        ))
        .unwrap();
        let DockerControllerAdminResponse::Released {
            runtime_id,
            project_id,
            environment_id,
            environment_generation,
        } = response
        else {
            panic!("expected the exact environment release response");
        };
        assert_eq!(runtime_id.as_str(), "local-runtime");
        assert_eq!(project_id.as_str(), "project-1");
        assert_eq!(environment_id.as_str(), "environment-1");
        assert_eq!(environment_generation, 1);

        for (termination, exit_code) in [
            (SupervisedTermination::Natural, 1),
            (SupervisedTermination::TimedOut, 0),
        ] {
            assert!(
                decode_controller_admin_response(process_outcome(
                    termination,
                    exit_code,
                    body.to_vec(),
                ))
                .is_err()
            );
        }
    }

    #[test]
    fn project_name_conflict_reaches_the_native_user_without_private_paths() {
        let body = serde_json::to_vec(&DockerControllerAdminResponse::ProjectNameConflict).unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
            serde_json::json!({"kind":"project-name-conflict"})
        );
        let error = decode_controller_admin_response(process_outcome(
            SupervisedTermination::Natural,
            1,
            body.clone(),
        ))
        .unwrap_err();
        assert_eq!(
            error.code,
            spacesuit_core::host_control::HostControlErrorCode::Conflict
        );
        assert_eq!(
            error.message,
            "Project name is already registered to another project root; choose a different project.name."
        );
        assert!(!error.retryable);
        assert!(
            decode_controller_admin_response(process_outcome(
                SupervisedTermination::Natural,
                0,
                body
            ))
            .is_err()
        );
    }

    #[test]
    fn controller_admin_requires_failure_output_to_match_process_failure() {
        let body = serde_json::to_vec(&DockerControllerAdminResponse::Failed {
            failure: RuntimeControllerControlFailure::Invalid,
        })
        .unwrap();
        assert!(matches!(
            decode_controller_admin_response(process_outcome(
                SupervisedTermination::Natural,
                1,
                body.clone(),
            ))
            .unwrap(),
            DockerControllerAdminResponse::Failed {
                failure: RuntimeControllerControlFailure::Invalid,
            }
        ));
        assert!(
            decode_controller_admin_response(process_outcome(
                SupervisedTermination::Natural,
                0,
                body,
            ))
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
        assert!(validate_image_reference(Some("image\0tag"), "Runtime Controller").is_err());
    }

    #[test]
    fn configured_system_images_are_reused_by_every_compose_transport() {
        let root = unique_temp_root();
        fs::create_dir_all(&root).unwrap();
        let hub = "example.test/spacesuit-radio-hub:reviewed";
        let controller = "example.test/spacesuit-runtime-controller:reviewed";

        publish_configured_image(&root.join(RADIO_HUB_IMAGE_FILE), hub).unwrap();
        publish_configured_image(&root.join(RUNTIME_CONTROLLER_IMAGE_FILE), controller).unwrap();
        assert_eq!(
            configured_image_environment(&root).unwrap(),
            vec![
                (RADIO_HUB_IMAGE_ENV, hub.to_owned()),
                (RUNTIME_CONTROLLER_IMAGE_ENV, controller.to_owned()),
            ]
        );

        // A process interrupted between moving the current selection aside and
        // publishing its replacement recovers the prior exact image rather
        // than silently falling back to the Compose default.
        let hub_path = root.join(RADIO_HUB_IMAGE_FILE);
        let backup = sidecar_path(&hub_path, "previous").unwrap();
        fs::rename(&hub_path, &backup).unwrap();
        assert_eq!(
            configured_image_environment(&root).unwrap()[0],
            (RADIO_HUB_IMAGE_ENV, hub.to_owned())
        );

        fs::remove_dir_all(root).unwrap();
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

    fn process_outcome(
        termination: SupervisedTermination,
        exit_code: u32,
        stdout: Vec<u8>,
    ) -> SupervisedProcessOutcome {
        SupervisedProcessOutcome {
            termination,
            process: NativeProcessTermination::Exit { exit_code },
            retained_bytes: stdout.len() as u64,
            buffer_high_water_bytes: stdout.len() as u64,
            stdout,
            stderr: Vec::new(),
        }
    }
}
