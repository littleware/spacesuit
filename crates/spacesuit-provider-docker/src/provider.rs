use std::{
    collections::BTreeMap,
    fs::File,
    io::Read,
    path::Path,
    process::{Child, ChildStderr, ChildStdin, ChildStdout, ExitStatus},
    thread,
    time::{Duration, Instant},
};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest as _, Sha256};
use spacesuit_core::{
    backend::{Provider, ProviderFailure, ProviderRequest, ProviderResponse, ProviderStatus},
    configuration::Digest,
    host_control::{Id, OwnershipProof, require_exact_ownership},
    process::{
        CancellationToken, NativeCommand, NativeProcessOutcome, NativeProcessTermination,
        SupervisedTermination, SupervisionLimits,
    },
    projections::{
        AuthenticationMaterialization, AuthenticationSnapshot, MaterializationReceipt,
        OpaqueHandle, RefreshDecision, SecretBytes,
    },
    workspace::{ResolvedWorkspaceCreation, WorkspaceContract},
};
use zeroize::Zeroize;

use crate::{
    AppServerProcess, AppServerRequest, CapturedExecRequest, CapturedExecResult,
    CodexInstallReceipt, DockerDiscovery, DockerFoundationRequest, DockerFoundationResponse,
    DockerResourceSet, DockerTarget, EnsureWorkspaceRequest, FoundationRejection,
    FoundationRejectionCode, InstallCodexRequest,
};

const WORKSPACE_PATH: &str = "/workspace";
const CODEX_INSTALL_DIRECTORY: &str = "/opt/spacesuit";
const CODEX_INSTALL_PATH: &str = "/opt/spacesuit/codex";
const APP_SERVER_ROOT: &str = "/tmp/spacesuit-app-server";
const APP_SERVER_READY_TIMEOUT: Duration = Duration::from_secs(8);
const LABEL_PREFIX: &str = "dev.spacesuit.";
const LABEL_OWNER: &str = "dev.spacesuit.owner";
const LABEL_ENVIRONMENT: &str = "dev.spacesuit.environment";
const LABEL_WORKSPACE: &str = "dev.spacesuit.workspace";
const LABEL_NONCE: &str = "dev.spacesuit.creation-nonce";
const LABEL_TARGET: &str = "dev.spacesuit.target";
const LABEL_IMAGE: &str = "dev.spacesuit.image";
const LABEL_RUNTIME_USER: &str = "dev.spacesuit.runtime-user";
const LABEL_PLAN: &str = "dev.spacesuit.workspace-plan";
const LABEL_INTENT: &str = "dev.spacesuit.intent";
const LABEL_OPERATION: &str = "dev.spacesuit.creation-operation";
const LABEL_IDEMPOTENCY: &str = "dev.spacesuit.creation-idempotency";
const LABEL_RESOURCE_KIND: &str = "dev.spacesuit.resource-kind";

#[derive(Clone, Debug, Eq, PartialEq)]
struct CommandOutput {
    exit_code: Option<i32>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

trait CommandRunner: Send {
    fn run(&mut self, arguments: &[String]) -> Result<CommandOutput, ()>;

    fn run_with_secret(
        &mut self,
        _arguments: &[String],
        _input: SecretBytes,
    ) -> Result<CommandOutput, ()> {
        Err(())
    }
}

struct NativeDockerRunner;

pub struct DockerProxyConnection {
    child: Child,
}

impl DockerProxyConnection {
    pub fn take_stdin(&mut self) -> Option<ChildStdin> {
        self.child.stdin.take()
    }

    pub fn take_stdout(&mut self) -> Option<ChildStdout> {
        self.child.stdout.take()
    }

    pub fn take_stderr(&mut self) -> Option<ChildStderr> {
        self.child.stderr.take()
    }

    pub fn try_wait(&mut self) -> std::io::Result<Option<ExitStatus>> {
        self.child.try_wait()
    }

    pub fn terminate(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for DockerProxyConnection {
    fn drop(&mut self) {
        self.terminate();
    }
}

impl CommandRunner for NativeDockerRunner {
    fn run(&mut self, arguments: &[String]) -> Result<CommandOutput, ()> {
        let outcome = native_docker_command(arguments)?.run().map_err(|_| ())?;
        if outcome.stdout_truncated || outcome.stderr_truncated {
            return Err(());
        }
        Ok(command_output(outcome))
    }

    fn run_with_secret(
        &mut self,
        arguments: &[String],
        input: SecretBytes,
    ) -> Result<CommandOutput, ()> {
        let limits = SupervisionLimits::new(64 * 1024, 64 * 1024, Duration::from_secs(30))
            .map_err(|_| ())?;
        let outcome = native_docker_command(arguments)?
            .run_supervised_secret(input.into_zeroizing(), limits, CancellationToken::default())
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
            stderr: outcome.stderr,
        })
    }
}

fn native_docker_command(arguments: &[String]) -> Result<NativeCommand, ()> {
    let mut command = NativeCommand::new("docker")
        .map_err(|_| ())?
        .args(arguments.iter().map(String::as_str));
    for name in [
        "PATH",
        "PATHEXT",
        "SystemRoot",
        "USERPROFILE",
        "HOME",
        "DOCKER_CONFIG",
    ] {
        if let Some(value) = std::env::var_os(name) {
            command = command.env(name, value);
        }
    }
    Ok(command)
}

fn command_output(outcome: NativeProcessOutcome) -> CommandOutput {
    CommandOutput {
        exit_code: outcome.exit_code,
        stdout: outcome.stdout,
        stderr: outcome.stderr,
    }
}

/// The bounded Docker lifecycle implemented by WP-005. It always invokes the
/// native Docker CLI with an explicit context and never accepts a socket,
/// host path, build context, or ambient provider selection.
pub struct DockerFoundationProvider {
    target: DockerTarget,
    runner: Box<dyn CommandRunner>,
}

impl DockerFoundationProvider {
    #[must_use]
    pub fn new(target: DockerTarget) -> Self {
        Self {
            target,
            runner: Box::new(NativeDockerRunner),
        }
    }

    #[must_use]
    pub fn target(&self) -> &DockerTarget {
        &self.target
    }

    /// Spawn one literal argv in the proven primary container with stdin and
    /// both output streams piped and no TTY. The caller must supervise and
    /// reap the returned child.
    pub fn spawn_tty_free_exec(
        &mut self,
        recorded: &DockerResourceSet,
        argv: &[String],
    ) -> Result<Child, ProviderFailure> {
        CapturedExecRequest::new(recorded.clone(), argv.to_vec())
            .map_err(|_| provider_contract())?;
        let resources = self.running_owned_resources(recorded)?;
        self.spawn_container_process(&resources, argv)
    }

    /// Spawn the verified in-container Codex executable through the same
    /// TTY-free literal-argv path.
    pub fn spawn_headless_codex(
        &mut self,
        recorded: &DockerResourceSet,
        installation: &CodexInstallReceipt,
        arguments: &[String],
    ) -> Result<Child, ProviderFailure> {
        let resources = self.running_owned_resources(recorded)?;
        if installation.primary_container_id != resources.container_ownership.resource_id
            || installation.installed_path != CODEX_INSTALL_PATH
            || self.container_file_digest(&resources, CODEX_INSTALL_PATH)?
                != Some(installation.digest.clone())
        {
            return Err(provider_contract());
        }
        let mut argv = Vec::with_capacity(arguments.len() + 1);
        argv.push(CODEX_INSTALL_PATH.to_owned());
        argv.extend(arguments.iter().cloned());
        CapturedExecRequest::new(resources.clone(), argv.clone())
            .map_err(|_| provider_contract())?;
        self.spawn_container_process(&resources, &argv)
    }

    /// Publish one already captured official Codex authentication snapshot to
    /// the proven primary container. Secret bytes cross only the Docker exec
    /// stdin pipe; every command argument is target metadata.
    pub fn publish_codex_authentication(
        &mut self,
        recorded: &DockerResourceSet,
        snapshot: AuthenticationSnapshot,
    ) -> Result<AuthenticationMaterialization, ProviderFailure> {
        let resources = self.running_owned_resources(recorded)?;
        let expected_target = format!("/home/{}/.codex/auth.json", resources.runtime_user.as_str());
        let (
            projection_id,
            plan_fingerprint,
            target_claim_id_digest,
            target_path,
            source_version,
            prior_source_version,
            integrity_digest,
            secret,
        ) = snapshot.into_parts();
        if target_path != expected_target || secret.is_empty() {
            return Err(provider_contract());
        }
        let Some(parent) = target_path.rsplit_once('/').map(|(parent, _)| parent) else {
            return Err(provider_contract());
        };
        let staging = format!("{target_path}.spacesuit-staging-{}", random_suffix()?);

        self.container_exec(
            &resources,
            resources.runtime_user.as_str(),
            ["mkdir", "--parents", parent],
            true,
        )?;
        self.container_exec(
            &resources,
            resources.runtime_user.as_str(),
            ["test", "!", "-L", parent],
            false,
        )?;
        self.container_exec(
            &resources,
            resources.runtime_user.as_str(),
            ["test", "-d", parent],
            false,
        )?;
        self.container_exec(
            &resources,
            resources.runtime_user.as_str(),
            ["chmod", "0700", parent],
            true,
        )?;

        let mut arguments = strings([
            "container",
            "exec",
            "--interactive",
            "--user",
            resources.runtime_user.as_str(),
            resources.container_name.as_str(),
            "dd",
        ]);
        arguments.extend([
            format!("of={staging}"),
            "bs=65536".to_owned(),
            "status=none".to_owned(),
            "conv=fsync,excl".to_owned(),
            "oflag=nofollow".to_owned(),
        ]);
        if self
            .successful_docker_with_secret(arguments, secret)
            .is_err()
        {
            return self.auth_publish_failure(&resources, &staging);
        }
        for (argv, mutates) in [
            (vec!["test", "!", "-L", staging.as_str()], false),
            (vec!["test", "-f", staging.as_str()], false),
            (vec!["chmod", "0600", staging.as_str()], true),
        ] {
            if self
                .container_exec_slice(&resources, resources.runtime_user.as_str(), &argv, mutates)
                .is_err()
            {
                return self.auth_publish_failure(&resources, &staging);
            }
        }
        let digest = self.container_file_digest_transient(&resources, &staging);
        let mode = if digest.is_ok() {
            self.container_file_mode_transient(&resources, &staging)
        } else {
            Err(uncertain())
        };
        if digest.ok().flatten() != Some(integrity_digest) || mode.ok().flatten() != Some(0o600) {
            return self.auth_publish_failure(&resources, &staging);
        }
        if self
            .container_exec(
                &resources,
                resources.runtime_user.as_str(),
                [
                    "mv",
                    "--force",
                    "--no-target-directory",
                    staging.as_str(),
                    target_path.as_str(),
                ],
                true,
            )
            .is_err()
        {
            let _ = self.container_exec(
                &resources,
                resources.runtime_user.as_str(),
                ["rm", "--force", staging.as_str()],
                true,
            );
            return Err(uncertain());
        }

        let target_id = derived_id(
            "auth-target",
            &json!({
                "containerId": resources.container_ownership.resource_id,
                "targetPath": target_path,
            }),
        )?;
        let ownership_id = derived_id("ownership", &resources.container_ownership)?;
        let opaque_handle = OpaqueHandle::from_binding(&json!({
            "projectionId": projection_id,
            "planFingerprint": plan_fingerprint,
            "containerIdDigest": Digest::of_text(resources.container_ownership.resource_id.as_str()),
            "targetClaimIdDigest": target_claim_id_digest,
            "sourceVersion": source_version,
        }))
        .map_err(|_| provider_contract())?;
        let receipt_id = derived_id(
            "auth-receipt",
            &json!({
                "projectionId": projection_id,
                "targetId": target_id,
                "resultRef": opaque_handle,
                "sourceVersion": source_version,
            }),
        )?;
        let receipt = MaterializationReceipt::new(
            receipt_id,
            projection_id.clone(),
            target_id,
            opaque_handle,
            Timestamp::now().to_string(),
            ownership_id,
        );
        Ok(AuthenticationMaterialization {
            decision: RefreshDecision::synchronized(
                projection_id,
                source_version,
                prior_source_version,
            ),
            receipt,
        })
    }

    pub fn open_app_server_proxy(
        &mut self,
        recorded: &DockerResourceSet,
        process: &AppServerProcess,
    ) -> Result<DockerProxyConnection, ProviderFailure> {
        let resources = match self.observe_recorded(recorded) {
            Ok(resources) if resources.running => resources,
            Ok(_) | Err(ObservationIssue::Mismatch) => return Err(provider_contract()),
            Err(ObservationIssue::Failure(failure)) => return Err(failure),
        };
        if !process.running
            || process.process_generation == 0
            || process.primary_container_id != resources.container_ownership.resource_id
            || !process.socket_path.starts_with(APP_SERVER_ROOT)
            || !self.container_socket_exists(&resources, &process.socket_path)?
        {
            return Err(provider_contract());
        }
        let observed = self.observe_codex_processes(&resources)?;
        if observed.len() != 1
            || observed[0].pid != process.pid.unwrap_or_default()
            || observed[0].socket_path != process.socket_path
        {
            return Err(provider_contract());
        }
        let mut command = NativeCommand::new("docker").map_err(|_| provider_contract())?;
        command = command.args([
            "--context",
            self.target.context(),
            "container",
            "exec",
            "--interactive",
            "--user",
            resources.runtime_user.as_str(),
            "--workdir",
            WORKSPACE_PATH,
            resources.container_name.as_str(),
            CODEX_INSTALL_PATH,
            "app-server",
            "proxy",
            "--sock",
            process.socket_path.as_str(),
        ]);
        for name in [
            "PATH",
            "PATHEXT",
            "SystemRoot",
            "USERPROFILE",
            "HOME",
            "DOCKER_CONFIG",
        ] {
            if let Some(value) = std::env::var_os(name) {
                command = command.env(name, value);
            }
        }
        let child = command.spawn_piped().map_err(|_| ProviderFailure {
            retryable: true,
            may_have_mutated: false,
        })?;
        Ok(DockerProxyConnection { child })
    }

    #[cfg(test)]
    fn with_runner(target: DockerTarget, runner: Box<dyn CommandRunner>) -> Self {
        Self { target, runner }
    }

    fn docker(&mut self, arguments: Vec<String>) -> Result<CommandOutput, ProviderFailure> {
        let mut exact = vec!["--context".to_owned(), self.target.context().to_owned()];
        exact.extend(arguments);
        self.runner.run(&exact).map_err(|()| ProviderFailure {
            retryable: true,
            may_have_mutated: false,
        })
    }

    fn successful_docker_with_secret(
        &mut self,
        arguments: Vec<String>,
        secret: SecretBytes,
    ) -> Result<CommandOutput, ProviderFailure> {
        let mut exact = vec!["--context".to_owned(), self.target.context().to_owned()];
        exact.extend(arguments);
        let outcome = self
            .runner
            .run_with_secret(&exact, secret)
            .map_err(|()| uncertain())?;
        if outcome.exit_code == Some(0) {
            Ok(outcome)
        } else {
            Err(uncertain())
        }
    }

    fn running_owned_resources(
        &mut self,
        recorded: &DockerResourceSet,
    ) -> Result<DockerResourceSet, ProviderFailure> {
        match self.observe_recorded(recorded) {
            Ok(resources) if resources.running => Ok(resources),
            Ok(_) | Err(ObservationIssue::Mismatch) => Err(provider_contract()),
            Err(ObservationIssue::Failure(failure)) => Err(failure),
        }
    }

    fn spawn_container_process(
        &self,
        resources: &DockerResourceSet,
        argv: &[String],
    ) -> Result<Child, ProviderFailure> {
        let mut command = NativeCommand::new("docker").map_err(|_| provider_contract())?;
        command = command.args([
            "--context",
            self.target.context(),
            "container",
            "exec",
            "--interactive",
            "--user",
            resources.runtime_user.as_str(),
            "--workdir",
            WORKSPACE_PATH,
            resources.container_name.as_str(),
        ]);
        command = command.args(argv.iter().map(String::as_str));
        for name in [
            "PATH",
            "PATHEXT",
            "SystemRoot",
            "USERPROFILE",
            "HOME",
            "DOCKER_CONFIG",
        ] {
            if let Some(value) = std::env::var_os(name) {
                command = command.env(name, value);
            }
        }
        command.spawn_piped().map_err(|_| ProviderFailure {
            retryable: true,
            may_have_mutated: false,
        })
    }

    fn successful_docker(
        &mut self,
        arguments: Vec<String>,
        may_have_mutated: bool,
    ) -> Result<CommandOutput, ProviderFailure> {
        let outcome = self.docker(arguments).map_err(|mut failure| {
            failure.may_have_mutated = may_have_mutated;
            failure
        })?;
        if outcome.exit_code == Some(0) {
            Ok(outcome)
        } else {
            Err(ProviderFailure {
                retryable: !may_have_mutated,
                may_have_mutated,
            })
        }
    }

    fn discover(&mut self) -> Result<Handled, ProviderFailure> {
        let outcome = self.successful_docker(
            vec![
                "version".to_owned(),
                "--format".to_owned(),
                "{{json .Server}}".to_owned(),
            ],
            false,
        )?;
        let observed: ServerVersion =
            serde_json::from_slice(&outcome.stdout).map_err(|_| ProviderFailure {
                retryable: false,
                may_have_mutated: false,
            })?;
        if !ordinary_fact(&observed.version)
            || !ordinary_fact(&observed.operating_system)
            || !ordinary_fact(&observed.architecture)
            || !ordinary_fact(&observed.platform.name)
            || !target_product_matches(self.target.product(), &observed.platform.name)
        {
            return Err(ProviderFailure {
                retryable: false,
                may_have_mutated: false,
            });
        }
        Handled::success(DockerFoundationResponse::Discovery(DockerDiscovery {
            target: self.target.clone(),
            server_version: observed.version,
            operating_system: observed.operating_system,
            architecture: observed.architecture,
        }))
    }

    fn ensure_workspace(
        &mut self,
        metadata: &RequestMetadata,
        request: EnsureWorkspaceRequest,
    ) -> Result<Handled, ProviderFailure> {
        let Some(plan) = request.workspace.local_plan() else {
            return Ok(Handled::unsupported(
                FoundationRejectionCode::DkrCapabilityUnsupported,
                "remote workspace acquisition is deferred until its credential and network packages",
            ));
        };
        let valid_contract = serde_json::to_value(plan)
            .ok()
            .and_then(|value| WorkspaceContract::from_json(value).ok())
            .is_some_and(
                |contract| matches!(contract, WorkspaceContract::Plan(validated) if validated == *plan),
            );
        if !valid_contract {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrContractMismatch,
                "workspace plan does not match the frozen workspace contract",
            ));
        }
        if plan.runtime_path() != WORKSPACE_PATH
            || !matches!(
                plan.creation(),
                ResolvedWorkspaceCreation::LocalOnly { initial_branch } if initial_branch == "main"
            )
        {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrContractMismatch,
                "WP-005 accepts only the frozen local-only workspace plan",
            ));
        }
        let workspace_id = match Id::new(plan.workspace_id()) {
            Ok(value) => value,
            Err(_) => {
                return Ok(Handled::rejected(
                    FoundationRejectionCode::DkrContractMismatch,
                    "workspace identity cannot be represented by the foundational provider",
                ));
            }
        };
        let plan_digest = digest_json(plan)?;
        let expected =
            ExpectedWorkspace::new(&self.target, metadata, &request, workspace_id, plan_digest)?;

        let volume_exists = self.volume_exists(&expected.volume_name)?;
        let container_exists = self.container_exists(&expected.container_name)?;
        if container_exists && !volume_exists {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrOwnershipMismatch,
                "the primary container exists without its proven workspace volume",
            ));
        }

        if volume_exists && container_exists {
            let resources = match self.observe_expected(&expected, false) {
                Ok(resources) => resources,
                Err(ObservationIssue::Mismatch) => {
                    return Ok(Handled::rejected(
                        FoundationRejectionCode::DkrOwnershipMismatch,
                        "existing Docker resources do not exactly match the workspace contract",
                    ));
                }
                Err(ObservationIssue::Failure(failure)) => return Err(failure),
            };
            return Handled::success(DockerFoundationResponse::Workspace(Box::new(resources)));
        }

        if volume_exists {
            match self.observe_volume(&expected.volume_name) {
                Ok(Some(volume)) if expected.volume_matches(&volume, true) => {}
                Ok(_) | Err(ObservationIssue::Mismatch) => {
                    return Ok(Handled::rejected(
                        FoundationRejectionCode::DkrOwnershipMismatch,
                        "partial workspace volume does not match this exact creation intent",
                    ));
                }
                Err(ObservationIssue::Failure(failure)) => return Err(failure),
            }
        } else {
            self.create_volume(&expected)?;
            match self.observe_volume(&expected.volume_name) {
                Ok(Some(volume)) if expected.volume_matches(&volume, true) => {}
                Ok(_) | Err(ObservationIssue::Mismatch) => return Err(uncertain()),
                Err(ObservationIssue::Failure(_)) => return Err(uncertain()),
            }
        }

        if self.container_exists(&expected.helper_name)? {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrOwnershipMismatch,
                "an earlier workspace initializer remains and requires reconciliation",
            ));
        }
        self.initialize_local_git(&expected)?;
        self.create_primary_container(&expected)?;
        let resources = match self.observe_expected(&expected, true) {
            Ok(resources) => resources,
            Err(_) => return Err(uncertain()),
        };
        Handled::success(DockerFoundationResponse::Workspace(Box::new(resources)))
    }

    fn inspect_resources(
        &mut self,
        recorded: DockerResourceSet,
    ) -> Result<Handled, ProviderFailure> {
        match self.observe_recorded(&recorded) {
            Ok(resources) => {
                Handled::success(DockerFoundationResponse::Workspace(Box::new(resources)))
            }
            Err(ObservationIssue::Mismatch) => Ok(Handled::rejected(
                FoundationRejectionCode::DkrOwnershipMismatch,
                "recorded and observed Docker ownership do not exactly agree",
            )),
            Err(ObservationIssue::Failure(failure)) => Err(failure),
        }
    }

    fn set_running(
        &mut self,
        recorded: DockerResourceSet,
        running: bool,
    ) -> Result<Handled, ProviderFailure> {
        let observed = match self.observe_recorded(&recorded) {
            Ok(resources) => resources,
            Err(ObservationIssue::Mismatch) => {
                return Ok(Handled::rejected(
                    FoundationRejectionCode::DkrOwnershipMismatch,
                    "lifecycle mutation refused because Docker ownership is unproven",
                ));
            }
            Err(ObservationIssue::Failure(failure)) => return Err(failure),
        };
        if observed.running == running {
            return Handled::success(DockerFoundationResponse::Workspace(Box::new(observed)));
        }
        let arguments = if running {
            vec!["container", "start", observed.container_name.as_str()]
        } else {
            vec![
                "container",
                "stop",
                "--time",
                "10",
                observed.container_name.as_str(),
            ]
        };
        self.successful_docker(strings(arguments), true)?;
        match self.observe_recorded(&observed) {
            Ok(resources) if resources.running == running => {
                Handled::success(DockerFoundationResponse::Workspace(Box::new(resources)))
            }
            _ => Err(uncertain()),
        }
    }

    fn captured_exec(&mut self, request: CapturedExecRequest) -> Result<Handled, ProviderFailure> {
        let resources = match self.observe_recorded(&request.resources) {
            Ok(resources) => resources,
            Err(ObservationIssue::Mismatch) => {
                return Ok(Handled::rejected(
                    FoundationRejectionCode::DkrOwnershipMismatch,
                    "container exec refused because Docker ownership is unproven",
                ));
            }
            Err(ObservationIssue::Failure(failure)) => return Err(failure),
        };
        if !resources.running {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrContractMismatch,
                "container exec requires the proven primary container to be running",
            ));
        }
        let mut arguments = strings([
            "container",
            "exec",
            "--user",
            resources.runtime_user.as_str(),
            "--workdir",
            WORKSPACE_PATH,
            resources.container_name.as_str(),
        ]);
        arguments.extend(request.argv);
        let outcome = self.docker(arguments).map_err(|_| uncertain())?;
        if outcome.exit_code.is_none() {
            return Err(uncertain());
        }
        Handled::success(DockerFoundationResponse::Exec(CapturedExecResult {
            exit_code: outcome.exit_code,
            stdout_digest: Digest::of_bytes(&outcome.stdout),
            stderr_digest: Digest::of_bytes(&outcome.stderr),
            stdout: outcome.stdout,
            stderr: outcome.stderr,
        }))
    }

    fn install_codex(&mut self, request: InstallCodexRequest) -> Result<Handled, ProviderFailure> {
        let resources =
            match self.owned_running_resources(&request.resources, "Codex installation")? {
                Ok(resources) => resources,
                Err(rejected) => return Ok(rejected),
            };
        let cache_root = match request.cache_root.canonicalize() {
            Ok(path) => path,
            Err(_) => {
                return Ok(Handled::rejected(
                    FoundationRejectionCode::DkrArtifactIntegrity,
                    "the verified Codex cache root is unavailable",
                ));
            }
        };
        let artifact = match request.artifact_path.canonicalize() {
            Ok(path) if path.starts_with(&cache_root) && path.is_file() => path,
            _ => {
                return Ok(Handled::rejected(
                    FoundationRejectionCode::DkrArtifactIntegrity,
                    "the Codex artifact is not a regular file inside the verified cache",
                ));
            }
        };
        let Some(artifact_argument) = artifact.to_str() else {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrArtifactIntegrity,
                "the Codex artifact path cannot be represented exactly for Docker",
            ));
        };
        if digest_file(&artifact).as_ref() != Ok(&request.digest) {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrArtifactIntegrity,
                "the cached Codex artifact digest does not match its verified identity",
            ));
        }
        if self.container_file_digest(&resources, CODEX_INSTALL_PATH)?
            == Some(request.digest.clone())
        {
            return Handled::success(DockerFoundationResponse::CodexInstall(
                CodexInstallReceipt {
                    primary_container_id: resources.container_ownership.resource_id.clone(),
                    installed_path: CODEX_INSTALL_PATH.to_owned(),
                    digest: request.digest,
                },
            ));
        }
        if !self.observe_codex_processes(&resources)?.is_empty() {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrProcessConflict,
                "the Codex runtime cannot change while an app-server is running",
            ));
        }

        self.container_exec(
            &resources,
            "root",
            [
                "install",
                "--directory",
                "--owner",
                resources.runtime_user.as_str(),
                "--group",
                resources.runtime_user.as_str(),
                "--mode",
                "0755",
                CODEX_INSTALL_DIRECTORY,
            ],
            true,
        )?;
        let staging = format!(
            "{CODEX_INSTALL_DIRECTORY}/.codex-{}.partial",
            &request.digest.as_str()[7..23]
        );
        self.container_exec(
            &resources,
            "root",
            ["rm", "--force", staging.as_str()],
            true,
        )?;
        let destination = format!("{}:{staging}", resources.container_name);
        self.successful_docker(
            vec![
                "container".to_owned(),
                "cp".to_owned(),
                artifact_argument.to_owned(),
                destination,
            ],
            true,
        )?;
        self.container_exec(
            &resources,
            "root",
            [
                "chown",
                &format!(
                    "{}:{}",
                    resources.runtime_user.as_str(),
                    resources.runtime_user.as_str()
                ),
                staging.as_str(),
            ],
            true,
        )?;
        self.container_exec(
            &resources,
            "root",
            ["chmod", "0755", staging.as_str()],
            true,
        )?;
        self.container_exec(
            &resources,
            "root",
            ["mv", "--force", staging.as_str(), CODEX_INSTALL_PATH],
            true,
        )?;
        if self.container_file_digest(&resources, CODEX_INSTALL_PATH)?
            != Some(request.digest.clone())
        {
            return Err(uncertain());
        }
        Handled::success(DockerFoundationResponse::CodexInstall(
            CodexInstallReceipt {
                primary_container_id: resources.container_ownership.resource_id.clone(),
                installed_path: CODEX_INSTALL_PATH.to_owned(),
                digest: request.digest,
            },
        ))
    }

    fn start_app_server(&mut self, request: AppServerRequest) -> Result<Handled, ProviderFailure> {
        let resources =
            match self.owned_running_resources(&request.resources, "app-server start")? {
                Ok(resources) => resources,
                Err(rejected) => return Ok(rejected),
            };
        if self.container_file_digest(&resources, CODEX_INSTALL_PATH)?
            != Some(request.runtime_digest.clone())
        {
            return Ok(Handled::rejected(
                FoundationRejectionCode::DkrArtifactIntegrity,
                "the installed Codex runtime is missing or no longer matches its verified digest",
            ));
        }
        let socket_path = app_server_socket(&request);
        match self.observe_codex_processes(&resources)? {
            processes if processes.is_empty() => {}
            processes if processes.len() == 1 && processes[0].socket_path == socket_path => {
                return self.app_server_result(&resources, &request, &processes[0], true);
            }
            _ => {
                return Ok(Handled::rejected(
                    FoundationRejectionCode::DkrProcessConflict,
                    "a different or additional Codex app-server process is already present",
                ));
            }
        }

        self.container_exec(
            &resources,
            resources.runtime_user.as_str(),
            ["mkdir", "--parents", "--mode", "0700", APP_SERVER_ROOT],
            true,
        )?;
        self.container_exec(
            &resources,
            resources.runtime_user.as_str(),
            ["rm", "--force", socket_path.as_str()],
            true,
        )?;
        let mut arguments = strings([
            "container",
            "exec",
            "--detach",
            "--user",
            resources.runtime_user.as_str(),
            "--workdir",
            WORKSPACE_PATH,
            resources.container_name.as_str(),
            CODEX_INSTALL_PATH,
            "app-server",
            "--listen",
        ]);
        arguments.push(format!("unix://{socket_path}"));
        self.successful_docker(arguments, true)?;

        let deadline = Instant::now() + APP_SERVER_READY_TIMEOUT;
        loop {
            let processes = self.observe_codex_processes(&resources)?;
            if processes.len() > 1
                || processes
                    .first()
                    .is_some_and(|process| process.socket_path != socket_path)
            {
                return Err(uncertain());
            }
            if let Some(process) = processes.first()
                && self.container_socket_exists(&resources, &socket_path)?
            {
                return self.app_server_result(&resources, &request, process, true);
            }
            if Instant::now() >= deadline {
                return Err(uncertain());
            }
            thread::sleep(Duration::from_millis(100));
        }
    }

    fn inspect_app_server(
        &mut self,
        request: AppServerRequest,
    ) -> Result<Handled, ProviderFailure> {
        let resources =
            match self.owned_running_resources(&request.resources, "app-server inspection")? {
                Ok(resources) => resources,
                Err(rejected) => return Ok(rejected),
            };
        let socket_path = app_server_socket(&request);
        let processes = self.observe_codex_processes(&resources)?;
        match processes.as_slice() {
            [] => Handled::success(DockerFoundationResponse::AppServer(AppServerProcess {
                app_server_instance_id: request.instance_id,
                process_generation: request.process_generation,
                primary_container_id: resources.container_ownership.resource_id.clone(),
                socket_path,
                pid: None,
                running: false,
                runtime_digest: request.runtime_digest,
            })),
            [process] if process.socket_path == socket_path => {
                let ready = self.container_socket_exists(&resources, &socket_path)?;
                self.app_server_result(&resources, &request, process, ready)
            }
            _ => Ok(Handled::rejected(
                FoundationRejectionCode::DkrProcessConflict,
                "app-server inspection found a different or additional process",
            )),
        }
    }

    fn stop_app_server(&mut self, request: AppServerRequest) -> Result<Handled, ProviderFailure> {
        let resources = match self.owned_running_resources(&request.resources, "app-server stop")? {
            Ok(resources) => resources,
            Err(rejected) => return Ok(rejected),
        };
        let socket_path = app_server_socket(&request);
        let processes = self.observe_codex_processes(&resources)?;
        match processes.as_slice() {
            [] => {}
            [process] if process.socket_path == socket_path => {
                self.container_exec(
                    &resources,
                    "root",
                    ["kill", "-TERM", process.pid.to_string().as_str()],
                    true,
                )?;
                let deadline = Instant::now() + Duration::from_secs(5);
                while Instant::now() < deadline {
                    if self.observe_codex_processes(&resources)?.is_empty() {
                        break;
                    }
                    thread::sleep(Duration::from_millis(100));
                }
                let remaining = self.observe_codex_processes(&resources)?;
                if !remaining.is_empty() {
                    self.container_exec(
                        &resources,
                        "root",
                        ["kill", "-KILL", process.pid.to_string().as_str()],
                        true,
                    )?;
                }
                if !self.observe_codex_processes(&resources)?.is_empty() {
                    return Err(uncertain());
                }
            }
            _ => {
                return Ok(Handled::rejected(
                    FoundationRejectionCode::DkrProcessConflict,
                    "app-server stop refused a different or additional process",
                ));
            }
        }
        self.container_exec(
            &resources,
            resources.runtime_user.as_str(),
            ["rm", "--force", socket_path.as_str()],
            true,
        )?;
        Handled::success(DockerFoundationResponse::AppServer(AppServerProcess {
            app_server_instance_id: request.instance_id,
            process_generation: request.process_generation,
            primary_container_id: resources.container_ownership.resource_id.clone(),
            socket_path,
            pid: None,
            running: false,
            runtime_digest: request.runtime_digest,
        }))
    }

    fn owned_running_resources(
        &mut self,
        recorded: &DockerResourceSet,
        operation: &str,
    ) -> Result<Result<DockerResourceSet, Handled>, ProviderFailure> {
        let resources = match self.observe_recorded(recorded) {
            Ok(resources) => resources,
            Err(ObservationIssue::Mismatch) => {
                return Ok(Err(Handled::rejected(
                    FoundationRejectionCode::DkrOwnershipMismatch,
                    format!("{operation} refused because Docker ownership is unproven"),
                )));
            }
            Err(ObservationIssue::Failure(failure)) => return Err(failure),
        };
        if !resources.running {
            return Ok(Err(Handled::rejected(
                FoundationRejectionCode::DkrContractMismatch,
                format!("{operation} requires the proven primary container to be running"),
            )));
        }
        Ok(Ok(resources))
    }

    fn container_exec<const N: usize>(
        &mut self,
        resources: &DockerResourceSet,
        user: &str,
        argv: [&str; N],
        may_have_mutated: bool,
    ) -> Result<CommandOutput, ProviderFailure> {
        let mut arguments = strings([
            "container",
            "exec",
            "--user",
            user,
            "--workdir",
            WORKSPACE_PATH,
            resources.container_name.as_str(),
        ]);
        arguments.extend(argv.into_iter().map(str::to_owned));
        self.successful_docker(arguments, may_have_mutated)
    }

    fn container_exec_slice(
        &mut self,
        resources: &DockerResourceSet,
        user: &str,
        argv: &[&str],
        may_have_mutated: bool,
    ) -> Result<CommandOutput, ProviderFailure> {
        let mut arguments = strings([
            "container",
            "exec",
            "--user",
            user,
            "--workdir",
            WORKSPACE_PATH,
            resources.container_name.as_str(),
        ]);
        arguments.extend(argv.iter().map(|value| (*value).to_owned()));
        self.successful_docker(arguments, may_have_mutated)
    }

    fn auth_publish_failure(
        &mut self,
        resources: &DockerResourceSet,
        staging: &str,
    ) -> Result<AuthenticationMaterialization, ProviderFailure> {
        match self.container_exec(
            resources,
            resources.runtime_user.as_str(),
            ["rm", "--force", staging],
            true,
        ) {
            Ok(_) => Err(ProviderFailure {
                retryable: true,
                may_have_mutated: false,
            }),
            Err(_) => Err(uncertain()),
        }
    }

    fn container_file_digest_transient(
        &mut self,
        resources: &DockerResourceSet,
        path: &str,
    ) -> Result<Option<Digest>, ProviderFailure> {
        let mut outcome = self.docker(strings([
            "container",
            "exec",
            "--user",
            resources.runtime_user.as_str(),
            resources.container_name.as_str(),
            "sha256sum",
            path,
        ]))?;
        let result = if outcome.exit_code != Some(0) {
            Ok(None)
        } else {
            std::str::from_utf8(&outcome.stdout)
                .ok()
                .and_then(|value| value.split_ascii_whitespace().next())
                .ok_or_else(provider_contract)
                .and_then(|value| {
                    Digest::try_from(format!("sha256:{value}")).map_err(|_| provider_contract())
                })
                .map(Some)
        };
        outcome.stdout.zeroize();
        outcome.stderr.zeroize();
        result
    }

    fn container_file_mode_transient(
        &mut self,
        resources: &DockerResourceSet,
        path: &str,
    ) -> Result<Option<u32>, ProviderFailure> {
        let mut outcome = self.docker(strings([
            "container",
            "exec",
            "--user",
            resources.runtime_user.as_str(),
            resources.container_name.as_str(),
            "stat",
            "--format=%a",
            path,
        ]))?;
        let result = if outcome.exit_code != Some(0) {
            Ok(None)
        } else {
            std::str::from_utf8(&outcome.stdout)
                .ok()
                .map(str::trim)
                .and_then(|value| u32::from_str_radix(value, 8).ok())
                .map(Some)
                .ok_or_else(provider_contract)
        };
        outcome.stdout.zeroize();
        outcome.stderr.zeroize();
        result
    }

    fn container_file_digest(
        &mut self,
        resources: &DockerResourceSet,
        path: &str,
    ) -> Result<Option<Digest>, ProviderFailure> {
        let outcome = self.docker(strings([
            "container",
            "exec",
            "--user",
            resources.runtime_user.as_str(),
            resources.container_name.as_str(),
            "sha256sum",
            path,
        ]))?;
        if outcome.exit_code != Some(0) {
            return Ok(None);
        }
        let Some(value) = std::str::from_utf8(&outcome.stdout)
            .ok()
            .and_then(|value| value.split_ascii_whitespace().next())
        else {
            return Err(provider_contract());
        };
        Digest::try_from(format!("sha256:{value}"))
            .map(Some)
            .map_err(|_| provider_contract())
    }

    fn observe_codex_processes(
        &mut self,
        resources: &DockerResourceSet,
    ) -> Result<Vec<ObservedAppServer>, ProviderFailure> {
        let outcome = self.container_exec(
            resources,
            resources.runtime_user.as_str(),
            ["ps", "--no-headers", "-eo", "pid,args"],
            false,
        )?;
        parse_app_servers(&outcome.stdout).map_err(|()| provider_contract())
    }

    fn container_socket_exists(
        &mut self,
        resources: &DockerResourceSet,
        socket_path: &str,
    ) -> Result<bool, ProviderFailure> {
        let outcome = self.docker(strings([
            "container",
            "exec",
            "--user",
            resources.runtime_user.as_str(),
            resources.container_name.as_str(),
            "test",
            "-S",
            socket_path,
        ]))?;
        Ok(outcome.exit_code == Some(0))
    }

    fn app_server_result(
        &self,
        resources: &DockerResourceSet,
        request: &AppServerRequest,
        process: &ObservedAppServer,
        running: bool,
    ) -> Result<Handled, ProviderFailure> {
        Handled::success(DockerFoundationResponse::AppServer(AppServerProcess {
            app_server_instance_id: request.instance_id.clone(),
            process_generation: request.process_generation,
            primary_container_id: resources.container_ownership.resource_id.clone(),
            socket_path: process.socket_path.clone(),
            pid: Some(process.pid),
            running,
            runtime_digest: request.runtime_digest.clone(),
        }))
    }

    fn volume_exists(&mut self, name: &str) -> Result<bool, ProviderFailure> {
        self.named_resource_exists(
            strings([
                "volume",
                "ls",
                "--filter",
                &format!("name=^{name}$"),
                "--format",
                "{{json .Name}}",
            ]),
            name,
        )
    }

    fn container_exists(&mut self, name: &str) -> Result<bool, ProviderFailure> {
        self.named_resource_exists(
            strings([
                "container",
                "ls",
                "--all",
                "--filter",
                &format!("name=^/{name}$"),
                "--format",
                "{{json .Names}}",
            ]),
            name,
        )
    }

    fn named_resource_exists(
        &mut self,
        arguments: Vec<String>,
        name: &str,
    ) -> Result<bool, ProviderFailure> {
        let outcome = self.successful_docker(arguments, false)?;
        let mut found = false;
        for line in outcome.stdout.split(|byte| *byte == b'\n') {
            let line = trim_ascii(line);
            if line.is_empty() {
                continue;
            }
            let observed: String = serde_json::from_slice(line).map_err(|_| provider_contract())?;
            found |= observed == name;
        }
        Ok(found)
    }

    fn create_volume(&mut self, expected: &ExpectedWorkspace) -> Result<(), ProviderFailure> {
        let mut arguments = strings(["volume", "create", "--driver", "local"]);
        append_labels(&mut arguments, &expected.volume_labels);
        arguments.push(expected.volume_name.clone());
        self.successful_docker(arguments, true).map(|_| ())
    }

    fn initialize_local_git(
        &mut self,
        expected: &ExpectedWorkspace,
    ) -> Result<(), ProviderFailure> {
        let mut arguments = strings([
            "container",
            "run",
            "--rm",
            "--name",
            expected.helper_name.as_str(),
            "--network",
            "none",
            "--user",
            expected.runtime_user.as_str(),
            "--mount",
            &volume_mount(&expected.volume_name),
        ]);
        append_labels(&mut arguments, &expected.helper_labels);
        arguments.extend(strings([
            "--entrypoint",
            "git",
            expected.image.as_str(),
            "init",
            "--initial-branch=main",
            WORKSPACE_PATH,
        ]));
        self.successful_docker(arguments, true).map(|_| ())
    }

    fn create_primary_container(
        &mut self,
        expected: &ExpectedWorkspace,
    ) -> Result<(), ProviderFailure> {
        let mut arguments = strings([
            "container",
            "create",
            "--name",
            expected.container_name.as_str(),
            "--network",
            "none",
            "--user",
            expected.runtime_user.as_str(),
            "--workdir",
            WORKSPACE_PATH,
            "--mount",
            &volume_mount(&expected.volume_name),
        ]);
        append_labels(&mut arguments, &expected.container_labels);
        arguments.extend(strings([expected.image.as_str(), "sleep", "infinity"]));
        self.successful_docker(arguments, true).map(|_| ())
    }

    fn observe_expected(
        &mut self,
        expected: &ExpectedWorkspace,
        exact_creation: bool,
    ) -> Result<DockerResourceSet, ObservationIssue> {
        let volume = self
            .observe_volume(&expected.volume_name)?
            .ok_or(ObservationIssue::Mismatch)?;
        let container = self
            .observe_container(&expected.container_name)?
            .ok_or(ObservationIssue::Mismatch)?;
        if !expected.volume_matches(&volume, exact_creation)
            || !expected.container_matches(&container, exact_creation)
        {
            return Err(ObservationIssue::Mismatch);
        }
        Ok(expected.resource_set(&volume, &container))
    }

    fn observe_recorded(
        &mut self,
        recorded: &DockerResourceSet,
    ) -> Result<DockerResourceSet, ObservationIssue> {
        if recorded.target_fingerprint != *self.target.fingerprint()
            || recorded.volume_name
                != resource_name(
                    "workspace",
                    &recorded.owner_id,
                    &recorded.environment_id,
                    &recorded.workspace_id,
                )
            || recorded.container_name
                != resource_name(
                    "environment",
                    &recorded.owner_id,
                    &recorded.environment_id,
                    &recorded.workspace_id,
                )
        {
            return Err(ObservationIssue::Mismatch);
        }
        let volume = self
            .observe_volume(&recorded.volume_name)?
            .ok_or(ObservationIssue::Mismatch)?;
        let container = self
            .observe_container(&recorded.container_name)?
            .ok_or(ObservationIssue::Mismatch)?;
        if !recorded_matches_volume(recorded, &volume, &self.target)
            || !recorded_matches_container(recorded, &container, &self.target)
        {
            return Err(ObservationIssue::Mismatch);
        }
        let mut refreshed = recorded.clone();
        refreshed.running = container.state.running;
        Ok(refreshed)
    }

    fn observe_volume(
        &mut self,
        name: &str,
    ) -> Result<Option<VolumeObservation>, ObservationIssue> {
        if !self
            .volume_exists(name)
            .map_err(ObservationIssue::Failure)?
        {
            return Ok(None);
        }
        let outcome = self
            .successful_docker(
                strings(["volume", "inspect", "--format", "{{json .}}", name]),
                false,
            )
            .map_err(ObservationIssue::Failure)?;
        let observed = serde_json::from_slice(&outcome.stdout)
            .map_err(|_| ObservationIssue::Failure(provider_contract()))?;
        Ok(Some(observed))
    }

    fn observe_container(
        &mut self,
        name: &str,
    ) -> Result<Option<ContainerObservation>, ObservationIssue> {
        if !self
            .container_exists(name)
            .map_err(ObservationIssue::Failure)?
        {
            return Ok(None);
        }
        let outcome = self
            .successful_docker(
                strings(["container", "inspect", "--format", "{{json .}}", name]),
                false,
            )
            .map_err(ObservationIssue::Failure)?;
        let observed = serde_json::from_slice(&outcome.stdout)
            .map_err(|_| ObservationIssue::Failure(provider_contract()))?;
        Ok(Some(observed))
    }
}

impl Provider for DockerFoundationProvider {
    type Request = DockerFoundationRequest;
    type Response = DockerFoundationResponse;

    fn invoke(
        &mut self,
        request: ProviderRequest<Self::Request>,
    ) -> Result<ProviderResponse<Self::Response>, ProviderFailure> {
        let metadata = RequestMetadata {
            operation_id: request.operation_id.clone(),
            idempotency_key: request.idempotency_key.clone(),
            intent_digest: request.intent_digest,
        };
        let handled = match request.payload {
            DockerFoundationRequest::Discover => self.discover(),
            DockerFoundationRequest::EnsureWorkspace(payload) => {
                self.ensure_workspace(&metadata, payload)
            }
            DockerFoundationRequest::Inspect(resources) => self.inspect_resources(resources),
            DockerFoundationRequest::Start(resources) => self.set_running(resources, true),
            DockerFoundationRequest::Stop(resources) => self.set_running(resources, false),
            DockerFoundationRequest::Exec(payload) => self.captured_exec(payload),
            DockerFoundationRequest::InstallCodex(payload) => self.install_codex(payload),
            DockerFoundationRequest::StartAppServer(payload) => self.start_app_server(payload),
            DockerFoundationRequest::InspectAppServer(payload) => self.inspect_app_server(payload),
            DockerFoundationRequest::StopAppServer(payload) => self.stop_app_server(payload),
        }?;
        Ok(ProviderResponse {
            operation_id: metadata.operation_id,
            idempotency_key: metadata.idempotency_key,
            status: handled.status,
            receipt_digest: handled.receipt_digest,
            payload: handled.payload,
        })
    }
}

struct RequestMetadata {
    operation_id: Id,
    idempotency_key: Id,
    intent_digest: Digest,
}

struct Handled {
    status: ProviderStatus,
    receipt_digest: Option<Digest>,
    payload: DockerFoundationResponse,
}

impl Handled {
    fn success(payload: DockerFoundationResponse) -> Result<Self, ProviderFailure> {
        let value = match &payload {
            DockerFoundationResponse::Discovery(value) => serde_json::to_value(value),
            DockerFoundationResponse::Workspace(value) => serde_json::to_value(value),
            DockerFoundationResponse::Exec(value) => serde_json::to_value(value),
            DockerFoundationResponse::CodexInstall(value) => serde_json::to_value(value),
            DockerFoundationResponse::AppServer(value) => serde_json::to_value(value),
            DockerFoundationResponse::Rejected(_) => unreachable!("rejections are not receipts"),
        }
        .map_err(|_| provider_contract())?;
        let receipt_digest = Digest::of_json(&value).map_err(|_| provider_contract())?;
        Ok(Self {
            status: ProviderStatus::Succeeded,
            receipt_digest: Some(receipt_digest),
            payload,
        })
    }

    fn rejected(code: FoundationRejectionCode, message: impl Into<String>) -> Self {
        Self {
            status: ProviderStatus::Failed,
            receipt_digest: None,
            payload: DockerFoundationResponse::Rejected(FoundationRejection {
                code,
                message: message.into(),
            }),
        }
    }

    fn unsupported(code: FoundationRejectionCode, message: impl Into<String>) -> Self {
        Self {
            status: ProviderStatus::Unsupported,
            receipt_digest: None,
            payload: DockerFoundationResponse::Rejected(FoundationRejection {
                code,
                message: message.into(),
            }),
        }
    }
}

struct ExpectedWorkspace {
    owner_id: Id,
    environment_id: Id,
    workspace_id: Id,
    creation_nonce: Id,
    image: crate::ContainerImage,
    runtime_user: Id,
    target_fingerprint: Digest,
    provider_id: Id,
    volume_name: String,
    container_name: String,
    helper_name: String,
    volume_labels: BTreeMap<String, String>,
    container_labels: BTreeMap<String, String>,
    helper_labels: BTreeMap<String, String>,
}

impl ExpectedWorkspace {
    fn new(
        target: &DockerTarget,
        metadata: &RequestMetadata,
        request: &EnsureWorkspaceRequest,
        workspace_id: Id,
        plan_digest: Digest,
    ) -> Result<Self, ProviderFailure> {
        let volume_name = resource_name(
            "workspace",
            &request.owner_id,
            &request.environment_id,
            &workspace_id,
        );
        let container_name = resource_name(
            "environment",
            &request.owner_id,
            &request.environment_id,
            &workspace_id,
        );
        let helper_name = resource_name(
            "initializer",
            &request.owner_id,
            &request.environment_id,
            &workspace_id,
        );
        let provider_id = provider_id(target)?;
        let common = common_labels(target, metadata, request, &workspace_id, &plan_digest);
        Ok(Self {
            owner_id: request.owner_id.clone(),
            environment_id: request.environment_id.clone(),
            workspace_id,
            creation_nonce: request.creation_nonce.clone(),
            image: request.image.clone(),
            runtime_user: request.runtime_user.clone(),
            target_fingerprint: target.fingerprint().clone(),
            provider_id,
            volume_name,
            container_name,
            helper_name,
            volume_labels: labels_for(&common, "workspace-volume"),
            container_labels: labels_for(&common, "primary-container"),
            helper_labels: labels_for(&common, "workspace-initializer"),
        })
    }

    fn volume_matches(&self, observed: &VolumeObservation, exact_creation: bool) -> bool {
        observed.name == self.volume_name
            && observed.driver == "local"
            && labels_match(&observed.labels, &self.volume_labels, exact_creation)
    }

    fn container_matches(&self, observed: &ContainerObservation, exact_creation: bool) -> bool {
        observed.name.trim_start_matches('/') == self.container_name
            && observed.config.image == self.image.as_str()
            && observed.config.user == self.runtime_user.as_str()
            && observed.host_config.network_mode == "none"
            && observed.mounts.len() == 1
            && observed.mounts[0].kind == "volume"
            && observed.mounts[0].name == self.volume_name
            && observed.mounts[0].destination == WORKSPACE_PATH
            && observed.mounts[0].read_write
            && labels_match(
                &observed.config.labels,
                &self.container_labels,
                exact_creation,
            )
    }

    fn resource_set(
        &self,
        volume: &VolumeObservation,
        container: &ContainerObservation,
    ) -> DockerResourceSet {
        DockerResourceSet {
            target_fingerprint: self.target_fingerprint.clone(),
            owner_id: self.owner_id.clone(),
            environment_id: self.environment_id.clone(),
            workspace_id: self.workspace_id.clone(),
            creation_nonce: self.creation_nonce.clone(),
            image: self.image.clone(),
            runtime_user: self.runtime_user.clone(),
            volume_name: self.volume_name.clone(),
            container_name: self.container_name.clone(),
            volume_ownership: ownership_proof(&self.provider_id, &self.volume_name, &volume.labels),
            container_ownership: ownership_proof(
                &self.provider_id,
                &self.container_name,
                &container.config.labels,
            ),
            running: container.state.running,
        }
    }
}

fn common_labels(
    target: &DockerTarget,
    metadata: &RequestMetadata,
    request: &EnsureWorkspaceRequest,
    workspace_id: &Id,
    plan_digest: &Digest,
) -> BTreeMap<String, String> {
    BTreeMap::from([
        (LABEL_OWNER.to_owned(), request.owner_id.to_string()),
        (
            LABEL_ENVIRONMENT.to_owned(),
            request.environment_id.to_string(),
        ),
        (LABEL_WORKSPACE.to_owned(), workspace_id.to_string()),
        (LABEL_NONCE.to_owned(), request.creation_nonce.to_string()),
        (LABEL_TARGET.to_owned(), target.fingerprint().to_string()),
        (LABEL_IMAGE.to_owned(), request.image.as_str().to_owned()),
        (
            LABEL_RUNTIME_USER.to_owned(),
            request.runtime_user.to_string(),
        ),
        (LABEL_PLAN.to_owned(), plan_digest.to_string()),
        (LABEL_INTENT.to_owned(), metadata.intent_digest.to_string()),
        (
            LABEL_OPERATION.to_owned(),
            metadata.operation_id.to_string(),
        ),
        (
            LABEL_IDEMPOTENCY.to_owned(),
            metadata.idempotency_key.to_string(),
        ),
    ])
}

fn labels_for(common: &BTreeMap<String, String>, resource_kind: &str) -> BTreeMap<String, String> {
    let mut labels = common.clone();
    labels.insert(LABEL_RESOURCE_KIND.to_owned(), resource_kind.to_owned());
    labels
}

fn labels_match(
    observed: &BTreeMap<String, String>,
    expected: &BTreeMap<String, String>,
    exact_creation: bool,
) -> bool {
    let observed = spacesuit_labels(observed);
    if exact_creation {
        return observed == *expected;
    }
    observed.len() == expected.len()
        && expected.iter().all(|(key, value)| {
            matches!(key.as_str(), LABEL_OPERATION | LABEL_IDEMPOTENCY)
                || observed.get(key) == Some(value)
        })
        && [LABEL_OPERATION, LABEL_IDEMPOTENCY].iter().all(|key| {
            observed
                .get(*key)
                .is_some_and(|value| Id::new(value).is_ok())
        })
}

fn recorded_labels_match(
    recorded: &DockerResourceSet,
    labels: &BTreeMap<String, String>,
    target: &DockerTarget,
    resource_kind: &str,
) -> bool {
    let labels = spacesuit_labels(labels);
    let fixed = [
        (LABEL_OWNER, recorded.owner_id.as_str()),
        (LABEL_ENVIRONMENT, recorded.environment_id.as_str()),
        (LABEL_WORKSPACE, recorded.workspace_id.as_str()),
        (LABEL_NONCE, recorded.creation_nonce.as_str()),
        (LABEL_TARGET, target.fingerprint().as_str()),
        (LABEL_IMAGE, recorded.image.as_str()),
        (LABEL_RUNTIME_USER, recorded.runtime_user.as_str()),
        (LABEL_RESOURCE_KIND, resource_kind),
    ];
    labels.len() == 12
        && fixed
            .iter()
            .all(|(key, value)| labels.get(*key).is_some_and(|actual| actual == value))
        && labels
            .get(LABEL_PLAN)
            .is_some_and(|value| Digest::try_from(value.clone()).is_ok())
        && labels
            .get(LABEL_INTENT)
            .is_some_and(|value| Digest::try_from(value.clone()).is_ok())
        && [LABEL_OPERATION, LABEL_IDEMPOTENCY]
            .iter()
            .all(|key| labels.get(*key).is_some_and(|value| Id::new(value).is_ok()))
}

fn recorded_matches_volume(
    recorded: &DockerResourceSet,
    observed: &VolumeObservation,
    target: &DockerTarget,
) -> bool {
    if observed.name != recorded.volume_name
        || observed.driver != "local"
        || !recorded_labels_match(recorded, &observed.labels, target, "workspace-volume")
    {
        return false;
    }
    let proof = ownership_proof(
        &provider_id(target).expect("validated target"),
        &observed.name,
        &observed.labels,
    );
    require_exact_ownership(&recorded.volume_ownership, &proof).is_ok()
}

fn recorded_matches_container(
    recorded: &DockerResourceSet,
    observed: &ContainerObservation,
    target: &DockerTarget,
) -> bool {
    if observed.name.trim_start_matches('/') != recorded.container_name
        || observed.config.image != recorded.image.as_str()
        || observed.config.user != recorded.runtime_user.as_str()
        || observed.host_config.network_mode != "none"
        || observed.mounts.len() != 1
        || observed.mounts[0].kind != "volume"
        || observed.mounts[0].name != recorded.volume_name
        || observed.mounts[0].destination != WORKSPACE_PATH
        || !observed.mounts[0].read_write
        || !recorded_labels_match(
            recorded,
            &observed.config.labels,
            target,
            "primary-container",
        )
    {
        return false;
    }
    let proof = ownership_proof(
        &provider_id(target).expect("validated target"),
        &recorded.container_name,
        &observed.config.labels,
    );
    require_exact_ownership(&recorded.container_ownership, &proof).is_ok()
}

fn ownership_proof(
    provider_id: &Id,
    resource_name: &str,
    labels: &BTreeMap<String, String>,
) -> OwnershipProof {
    let exact = spacesuit_labels(labels);
    OwnershipProof {
        owner_id: Id::new(exact[LABEL_OWNER].clone()).expect("validated ownership label"),
        resource_id: Id::new(resource_name).expect("generated Docker resource name"),
        provider_id: provider_id.clone(),
        creation_nonce: Id::new(exact[LABEL_NONCE].clone()).expect("validated nonce label"),
        receipt_digest: Digest::of_json(&json!({
            "resourceName": resource_name,
            "labels": exact,
        }))
        .expect("owned Docker labels are canonical JSON"),
    }
}

fn spacesuit_labels(labels: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    labels
        .iter()
        .filter(|(key, _)| key.starts_with(LABEL_PREFIX))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect()
}

fn resource_name(kind: &str, owner: &Id, environment: &Id, workspace: &Id) -> String {
    let digest = Digest::of_json(&json!({
        "owner": owner,
        "environment": environment,
        "workspace": workspace,
    }))
    .expect("typed resource identity is canonical JSON");
    format!("spacesuit-{kind}-{}", &digest.as_str()[7..31])
}

fn provider_id(target: &DockerTarget) -> Result<Id, ProviderFailure> {
    Id::new(format!("docker-{}", &target.fingerprint().as_str()[7..31]))
        .map_err(|_| provider_contract())
}

fn digest_json(value: &impl Serialize) -> Result<Digest, ProviderFailure> {
    let value = serde_json::to_value(value).map_err(|_| provider_contract())?;
    Digest::of_json(&value).map_err(|_| provider_contract())
}

fn append_labels(arguments: &mut Vec<String>, labels: &BTreeMap<String, String>) {
    for (key, value) in labels {
        arguments.push("--label".to_owned());
        arguments.push(format!("{key}={value}"));
    }
}

fn volume_mount(volume_name: &str) -> String {
    format!("type=volume,src={volume_name},dst={WORKSPACE_PATH}")
}

fn strings<'a>(values: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    values.into_iter().map(str::to_owned).collect()
}

fn random_suffix() -> Result<String, ProviderFailure> {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut bytes = [0_u8; 16];
    getrandom::getrandom(&mut bytes).map_err(|_| provider_contract())?;
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        encoded.push(char::from(HEX[usize::from(byte >> 4)]));
        encoded.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    Ok(encoded)
}

fn derived_id(prefix: &str, binding: &impl Serialize) -> Result<Id, ProviderFailure> {
    let digest = Digest::of_json(&json!({"binding": binding})).map_err(|_| provider_contract())?;
    Id::new(format!("{prefix}-{}", &digest.as_str()[7..39])).map_err(|_| provider_contract())
}

fn trim_ascii(mut bytes: &[u8]) -> &[u8] {
    while bytes.first().is_some_and(u8::is_ascii_whitespace) {
        bytes = &bytes[1..];
    }
    while bytes.last().is_some_and(u8::is_ascii_whitespace) {
        bytes = &bytes[..bytes.len() - 1];
    }
    bytes
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ObservedAppServer {
    pid: u32,
    socket_path: String,
}

fn app_server_socket(request: &AppServerRequest) -> String {
    let identity = Digest::of_text(request.instance_id.as_str());
    format!(
        "{APP_SERVER_ROOT}/{}-{}.sock",
        &identity.as_str()[7..23],
        request.process_generation
    )
}

fn parse_app_servers(output: &[u8]) -> Result<Vec<ObservedAppServer>, ()> {
    let output = std::str::from_utf8(output).map_err(|_| ())?;
    let mut observed = Vec::new();
    for line in output.lines() {
        let mut fields = line.trim().splitn(2, char::is_whitespace);
        let Some(pid) = fields.next().and_then(|value| value.parse::<u32>().ok()) else {
            continue;
        };
        let arguments = fields.next().unwrap_or_default();
        let tokens = arguments.split_ascii_whitespace().collect::<Vec<_>>();
        let Some(codex_index) = tokens.windows(2).position(|pair| {
            (pair[0] == "codex" || pair[0].ends_with("/codex")) && pair[1] == "app-server"
        }) else {
            continue;
        };
        let app_server = &tokens[codex_index..];
        let listen_index = app_server
            .iter()
            .position(|token| *token == "--listen")
            .ok_or(())?;
        let socket_path = app_server
            .get(listen_index + 1)
            .and_then(|value| value.strip_prefix("unix://"))
            .filter(|value| value.starts_with(APP_SERVER_ROOT))
            .ok_or(())?;
        observed.push(ObservedAppServer {
            pid,
            socket_path: socket_path.to_owned(),
        });
    }
    Ok(observed)
}

pub(super) fn digest_file(path: &Path) -> Result<Digest, ()> {
    let mut file = File::open(path).map_err(|_| ())?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer).map_err(|_| ())?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    let bytes = hasher.finalize();
    let mut value = String::with_capacity(71);
    value.push_str("sha256:");
    for byte in bytes {
        use std::fmt::Write as _;
        write!(&mut value, "{byte:02x}").map_err(|_| ())?;
    }
    Digest::try_from(value).map_err(|_| ())
}

fn ordinary_fact(value: &str) -> bool {
    !value.is_empty() && value.len() <= 256 && !value.chars().any(char::is_control)
}

fn target_product_matches(product: crate::DockerProduct, platform_name: &str) -> bool {
    let platform_name = platform_name.to_ascii_lowercase();
    match product {
        crate::DockerProduct::DockerDesktop => platform_name.contains("docker desktop"),
        crate::DockerProduct::OrbStack => platform_name.contains("orbstack"),
    }
}

fn provider_contract() -> ProviderFailure {
    ProviderFailure {
        retryable: false,
        may_have_mutated: false,
    }
}

fn uncertain() -> ProviderFailure {
    ProviderFailure {
        retryable: false,
        may_have_mutated: true,
    }
}

enum ObservationIssue {
    Failure(ProviderFailure),
    Mismatch,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ServerVersion {
    platform: ServerPlatform,
    version: String,
    #[serde(rename = "Os")]
    operating_system: String,
    #[serde(rename = "Arch")]
    architecture: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ServerPlatform {
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct VolumeObservation {
    name: String,
    driver: String,
    #[serde(default, deserialize_with = "null_default")]
    labels: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ContainerObservation {
    name: String,
    config: ContainerConfig,
    host_config: ContainerHostConfig,
    mounts: Vec<ContainerMount>,
    state: ContainerState,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ContainerConfig {
    image: String,
    user: String,
    #[serde(default, deserialize_with = "null_default")]
    labels: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ContainerHostConfig {
    network_mode: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ContainerMount {
    #[serde(rename = "Type")]
    kind: String,
    #[serde(default)]
    name: String,
    destination: String,
    #[serde(rename = "RW")]
    read_write: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ContainerState {
    running: bool,
}

fn null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Option::<T>::deserialize(deserializer).map(Option::unwrap_or_default)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use serde_json::json;
    use spacesuit_core::{
        backend::{Provider, ProviderRequest, ProviderStatus},
        configuration::Digest,
        host_control::Id,
        projections::{AuthenticationSnapshot, SecretBytes},
        workspace::{PreparedWorkspace, WorkspacePlan},
    };

    use crate::{
        ContainerImage, DockerFoundationRequest, DockerFoundationResponse, DockerProduct,
        DockerTarget, EnsureWorkspaceRequest, FoundationRejectionCode,
    };

    use super::{
        CommandOutput, CommandRunner, ContainerConfig, ContainerHostConfig, ContainerMount,
        ContainerObservation, ContainerState, DockerFoundationProvider, ExpectedWorkspace,
        ObservedAppServer, RequestMetadata, VolumeObservation, parse_app_servers,
    };

    struct RecordingRunner(Arc<Mutex<Vec<Vec<String>>>>);

    impl CommandRunner for RecordingRunner {
        fn run(&mut self, arguments: &[String]) -> Result<CommandOutput, ()> {
            self.0.lock().unwrap().push(arguments.to_vec());
            Err(())
        }
    }

    struct AuthenticationRunner {
        calls: Arc<Mutex<Vec<Vec<String>>>>,
        secret_seen: Arc<Mutex<bool>>,
        volume_output: Vec<u8>,
        container_output: Vec<u8>,
        expected_secret: Vec<u8>,
        expected_digest: String,
        fail_command: Option<&'static str>,
    }

    impl CommandRunner for AuthenticationRunner {
        fn run(&mut self, arguments: &[String]) -> Result<CommandOutput, ()> {
            self.calls.lock().unwrap().push(arguments.to_vec());
            if self
                .fail_command
                .is_some_and(|command| arguments.iter().any(|argument| argument == command))
            {
                return Ok(CommandOutput {
                    exit_code: Some(1),
                    stdout: Vec::new(),
                    stderr: Vec::new(),
                });
            }
            let stdout = if arguments.windows(2).any(|pair| pair == ["volume", "ls"])
                || arguments.windows(2).any(|pair| pair == ["container", "ls"])
            {
                let name = arguments
                    .iter()
                    .find_map(|argument| {
                        argument
                            .strip_prefix("name=^/")
                            .or_else(|| argument.strip_prefix("name=^"))
                            .and_then(|value| value.strip_suffix('$'))
                    })
                    .ok_or(())?;
                format!("{}\n", serde_json::to_string(name).map_err(|_| ())?).into_bytes()
            } else if arguments
                .windows(2)
                .any(|pair| pair == ["volume", "inspect"])
            {
                self.volume_output.clone()
            } else if arguments
                .windows(2)
                .any(|pair| pair == ["container", "inspect"])
            {
                self.container_output.clone()
            } else if arguments.iter().any(|argument| argument == "sha256sum") {
                format!("{}  target\n", self.expected_digest).into_bytes()
            } else if arguments.iter().any(|argument| argument == "stat") {
                b"600\n".to_vec()
            } else {
                Vec::new()
            };
            Ok(CommandOutput {
                exit_code: Some(0),
                stdout,
                stderr: Vec::new(),
            })
        }

        fn run_with_secret(
            &mut self,
            arguments: &[String],
            input: SecretBytes,
        ) -> Result<CommandOutput, ()> {
            self.calls.lock().unwrap().push(arguments.to_vec());
            if !input.expose(|bytes| bytes == self.expected_secret) {
                return Err(());
            }
            *self.secret_seen.lock().unwrap() = true;
            Ok(CommandOutput {
                exit_code: Some(0),
                stdout: Vec::new(),
                stderr: Vec::new(),
            })
        }
    }

    fn target() -> DockerTarget {
        DockerTarget::new(DockerProduct::DockerDesktop, "desktop-linux").unwrap()
    }

    fn remote_plan() -> WorkspacePlan {
        serde_json::from_value(json!({
            "workspaceId": "workspace-1",
            "runtimePath": "/workspace",
            "creation": {
                "mode": "remote",
                "repository": {
                    "canonicalRemote": {
                        "kind": "https",
                        "url": "https://example.test/owner/repo.git"
                    }
                },
                "resolvedRef": {
                    "selected": {"kind": "branch", "value": "main"},
                    "commit": "0123456789abcdef0123456789abcdef01234567"
                },
                "refSource": "advertised-default",
                "submodules": false,
                "lfs": false
            },
            "durability": "durable",
            "pushPolicy": "configured-remote"
        }))
        .unwrap()
    }

    fn ensure_request(workspace: PreparedWorkspace) -> EnsureWorkspaceRequest {
        EnsureWorkspaceRequest::new(
            Id::new("owner-1").unwrap(),
            Id::new("environment-1").unwrap(),
            Id::new("nonce-1").unwrap(),
            ContainerImage::new(format!("sha256:{}", "a".repeat(64))).unwrap(),
            "developer",
            workspace,
        )
        .unwrap()
    }

    fn metadata() -> RequestMetadata {
        RequestMetadata {
            operation_id: Id::new("operation-1").unwrap(),
            idempotency_key: Id::new("idempotency-1").unwrap(),
            intent_digest: Digest::of_text("intent"),
        }
    }

    fn recorded_resources() -> (super::DockerResourceSet, Vec<u8>, Vec<u8>) {
        let local_plan: WorkspacePlan = serde_json::from_value(json!({
            "workspaceId": "workspace-1",
            "runtimePath": "/workspace",
            "creation": {"mode": "local-only", "initialBranch": "main"},
            "durability": "durable",
            "pushPolicy": "disabled-until-user-configures"
        }))
        .unwrap();
        let request = ensure_request(PreparedWorkspace::Local(local_plan.clone()));
        let expected = ExpectedWorkspace::new(
            &target(),
            &metadata(),
            &request,
            Id::new(local_plan.workspace_id()).unwrap(),
            super::digest_json(&local_plan).unwrap(),
        )
        .unwrap();
        let volume = VolumeObservation {
            name: expected.volume_name.clone(),
            driver: "local".to_owned(),
            labels: expected.volume_labels.clone(),
        };
        let container = ContainerObservation {
            name: format!("/{}", expected.container_name),
            config: ContainerConfig {
                image: expected.image.as_str().to_owned(),
                user: expected.runtime_user.to_string(),
                labels: expected.container_labels.clone(),
            },
            host_config: ContainerHostConfig {
                network_mode: "none".to_owned(),
            },
            mounts: vec![ContainerMount {
                kind: "volume".to_owned(),
                name: expected.volume_name.clone(),
                destination: "/workspace".to_owned(),
                read_write: true,
            }],
            state: ContainerState { running: true },
        };
        let resources = expected.resource_set(&volume, &container);
        let volume_output = serde_json::to_vec(&json!({
            "Name": volume.name,
            "Driver": volume.driver,
            "Labels": volume.labels,
        }))
        .unwrap();
        let container_output = serde_json::to_vec(&json!({
            "Name": container.name,
            "Config": {
                "Image": container.config.image,
                "User": container.config.user,
                "Labels": container.config.labels,
            },
            "HostConfig": {"NetworkMode": container.host_config.network_mode},
            "Mounts": [{
                "Type": "volume",
                "Name": container.mounts[0].name,
                "Destination": container.mounts[0].destination,
                "RW": true,
            }],
            "State": {"Running": true},
        }))
        .unwrap();
        (resources, volume_output, container_output)
    }

    fn authentication_runner(
        canary: &[u8],
        calls: Arc<Mutex<Vec<Vec<String>>>>,
        secret_seen: Arc<Mutex<bool>>,
        volume_output: Vec<u8>,
        container_output: Vec<u8>,
    ) -> AuthenticationRunner {
        AuthenticationRunner {
            calls,
            secret_seen,
            volume_output,
            container_output,
            expected_secret: canary.to_vec(),
            expected_digest: Digest::of_bytes(canary).as_str()[7..].to_owned(),
            fail_command: None,
        }
    }

    fn authentication_snapshot(canary: &[u8]) -> AuthenticationSnapshot {
        AuthenticationSnapshot::new(
            "codex-owner",
            Digest::of_text("accepted-plan"),
            Digest::of_text("authentication-target-claim"),
            "/home/developer/.codex/auth.json",
            None,
            SecretBytes::new(canary.to_vec()).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn remote_acquisition_is_unsupported_before_any_docker_call() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut provider = DockerFoundationProvider::with_runner(
            target(),
            Box::new(RecordingRunner(Arc::clone(&calls))),
        );
        let response = provider
            .invoke(ProviderRequest {
                operation_id: Id::new("operation-1").unwrap(),
                idempotency_key: Id::new("idempotency-1").unwrap(),
                intent_digest: Digest::of_text("intent"),
                payload: DockerFoundationRequest::EnsureWorkspace(ensure_request(
                    PreparedWorkspace::Local(remote_plan()),
                )),
            })
            .unwrap();
        assert_eq!(response.status, ProviderStatus::Failed);
        assert!(matches!(
            response.payload,
            DockerFoundationResponse::Rejected(value)
                if value.code == FoundationRejectionCode::DkrContractMismatch
        ));
        assert!(calls.lock().unwrap().is_empty());
    }

    #[test]
    fn generated_commands_are_context_explicit_network_none_and_volume_only() {
        let local_plan: WorkspacePlan = serde_json::from_value(json!({
            "workspaceId": "workspace-1",
            "runtimePath": "/workspace",
            "creation": {"mode": "local-only", "initialBranch": "main"},
            "durability": "durable",
            "pushPolicy": "disabled-until-user-configures"
        }))
        .unwrap();
        let request = ensure_request(PreparedWorkspace::Local(local_plan.clone()));
        let expected = ExpectedWorkspace::new(
            &target(),
            &metadata(),
            &request,
            Id::new(local_plan.workspace_id()).unwrap(),
            super::digest_json(&local_plan).unwrap(),
        )
        .unwrap();
        let mut initialize = super::strings([
            "container",
            "run",
            "--rm",
            "--network",
            "none",
            "--mount",
            &super::volume_mount(&expected.volume_name),
        ]);
        initialize.insert(0, target().context().to_owned());
        initialize.insert(0, "--context".to_owned());
        assert_eq!(&initialize[..2], ["--context", "desktop-linux"]);
        assert!(
            initialize
                .windows(2)
                .any(|pair| pair == ["--network", "none"])
        );
        assert!(
            initialize
                .iter()
                .any(|value| value.starts_with("type=volume,"))
        );
        assert!(!initialize.iter().any(|value| value.contains("C:\\")));
        assert!(!initialize.iter().any(|value| value.contains("/host/")));
    }

    #[test]
    fn authentication_uses_only_stdin_and_atomic_target_metadata() {
        let canary = b"private-authentication-sentinel";
        let (resources, volume_output, container_output) = recorded_resources();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let secret_seen = Arc::new(Mutex::new(false));
        let runner = authentication_runner(
            canary,
            Arc::clone(&calls),
            Arc::clone(&secret_seen),
            volume_output,
            container_output,
        );
        let mut provider = DockerFoundationProvider::with_runner(target(), Box::new(runner));
        let materialization = provider
            .publish_codex_authentication(&resources, authentication_snapshot(canary))
            .unwrap_or_else(|failure| {
                panic!(
                    "authentication publication failed: {failure:?}; calls: {:?}",
                    calls.lock().unwrap()
                )
            });
        assert!(*secret_seen.lock().unwrap());
        let calls = calls.lock().unwrap();
        assert!(calls.iter().flatten().all(|argument| {
            !argument
                .as_bytes()
                .windows(canary.len())
                .any(|window| window == canary)
        }));
        assert!(calls.iter().any(|call| {
            call.iter().any(|argument| argument == "--interactive")
                && call.iter().all(|argument| argument != "--tty")
                && call.iter().any(|argument| argument == "dd")
                && call.iter().any(|argument| argument == "conv=fsync,excl")
                && call.iter().any(|argument| argument == "oflag=nofollow")
        }));
        assert!(calls.iter().any(|call| {
            call.iter().any(|argument| argument == "mv")
                && call
                    .iter()
                    .any(|argument| argument == "/home/developer/.codex/auth.json")
        }));
        assert!(calls.iter().any(|call| {
            call.iter().any(|argument| argument == "chmod")
                && call.iter().any(|argument| argument == "0600")
        }));
        let rendered = serde_json::to_string(&materialization).unwrap();
        assert!(!rendered.contains("private-authentication-sentinel"));
        assert!(!rendered.contains(Digest::of_bytes(canary).as_str()));
        assert!(rendered.contains("\"secretFree\":true"));
        let value = serde_json::to_value(&materialization).unwrap();
        assert_eq!(
            value.pointer("/decision/outcome"),
            Some(&json!("synchronized"))
        );
        assert_eq!(
            value.pointer("/decision/sourceState"),
            Some(&json!("available"))
        );
        assert_eq!(
            value.pointer("/decision/action"),
            Some(&json!("replace-atomically"))
        );
        let receipt = value["receipt"].as_object().unwrap();
        assert_eq!(receipt.len(), 7);
        for field in [
            "receiptId",
            "projectionId",
            "targetId",
            "resultRef",
            "materializedAt",
            "ownershipId",
            "secretFree",
        ] {
            assert!(receipt.contains_key(field));
        }
    }

    #[test]
    fn ownership_mismatch_fails_before_secret_stdin_is_released() {
        let canary = b"must-not-cross-stdin";
        let (mut resources, volume_output, container_output) = recorded_resources();
        resources.container_ownership.creation_nonce = Id::new("forged-nonce").unwrap();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let secret_seen = Arc::new(Mutex::new(false));
        let runner = authentication_runner(
            canary,
            calls,
            Arc::clone(&secret_seen),
            volume_output,
            container_output,
        );
        let mut provider = DockerFoundationProvider::with_runner(target(), Box::new(runner));
        assert!(
            provider
                .publish_codex_authentication(&resources, authentication_snapshot(canary))
                .is_err()
        );
        assert!(!*secret_seen.lock().unwrap());
    }

    #[test]
    fn authentication_failure_removes_only_staging_and_never_replaces_target() {
        let canary = b"failed-authentication-publication";
        let (resources, volume_output, container_output) = recorded_resources();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let secret_seen = Arc::new(Mutex::new(false));
        let mut runner = authentication_runner(
            canary,
            Arc::clone(&calls),
            Arc::clone(&secret_seen),
            volume_output,
            container_output,
        );
        runner.fail_command = Some("sha256sum");
        let mut provider = DockerFoundationProvider::with_runner(target(), Box::new(runner));
        let failure = provider
            .publish_codex_authentication(&resources, authentication_snapshot(canary))
            .unwrap_err();
        assert!(failure.retryable);
        assert!(!failure.may_have_mutated);
        assert!(*secret_seen.lock().unwrap());
        let calls = calls.lock().unwrap();
        assert!(!calls.iter().any(|call| {
            call.iter().any(|argument| argument == "mv")
                && call
                    .iter()
                    .any(|argument| argument == "/home/developer/.codex/auth.json")
        }));
        assert!(calls.iter().any(|call| {
            call.iter().any(|argument| argument == "rm")
                && call
                    .iter()
                    .any(|argument| argument.contains("auth.json.spacesuit-staging-"))
        }));
    }

    #[test]
    fn an_ownership_label_mismatch_is_never_accepted_by_name() {
        let local_plan: WorkspacePlan = serde_json::from_value(json!({
            "workspaceId": "workspace-1",
            "runtimePath": "/workspace",
            "creation": {"mode": "local-only", "initialBranch": "main"},
            "durability": "durable",
            "pushPolicy": "disabled-until-user-configures"
        }))
        .unwrap();
        let request = ensure_request(PreparedWorkspace::Local(local_plan.clone()));
        let expected = ExpectedWorkspace::new(
            &target(),
            &metadata(),
            &request,
            Id::new(local_plan.workspace_id()).unwrap(),
            super::digest_json(&local_plan).unwrap(),
        )
        .unwrap();
        let mut labels = expected.volume_labels.clone();
        labels.insert(super::LABEL_OWNER.to_owned(), "different-owner".to_owned());
        let observed = VolumeObservation {
            name: expected.volume_name.clone(),
            driver: "local".to_owned(),
            labels,
        };
        assert!(!expected.volume_matches(&observed, true));
        assert!(!expected.volume_matches(&observed, false));

        let unlabeled: VolumeObservation = serde_json::from_value(json!({
            "Name": expected.volume_name,
            "Driver": "local",
            "Labels": null
        }))
        .unwrap();
        assert!(unlabeled.labels.is_empty());
        assert!(!expected.volume_matches(&unlabeled, false));
    }

    #[test]
    fn app_server_inspection_accepts_only_exact_owned_socket_processes() {
        let observed = parse_app_servers(
            b"  41 /opt/spacesuit/codex app-server --listen unix:///tmp/spacesuit-app-server/abc-1.sock\n  52 sleep infinity\n",
        )
        .unwrap();
        assert_eq!(
            observed,
            vec![ObservedAppServer {
                pid: 41,
                socket_path: "/tmp/spacesuit-app-server/abc-1.sock".to_owned(),
            }]
        );
        assert!(parse_app_servers(b"41 codex app-server --listen ws://0.0.0.0:4500\n").is_err());
        assert!(parse_app_servers(b"41 codex app-server\n").is_err());
    }
}
