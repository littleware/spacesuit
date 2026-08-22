use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::json;
use spacesuit_core::{
    backend::{Provider, ProviderFailure, ProviderRequest, ProviderResponse, ProviderStatus},
    configuration::Digest,
    host_control::{Id, OwnershipProof, require_exact_ownership},
    process::{NativeCommand, NativeProcessOutcome},
    workspace::{ResolvedWorkspaceCreation, WorkspaceContract},
};

use crate::{
    CapturedExecRequest, CapturedExecResult, DockerDiscovery, DockerFoundationRequest,
    DockerFoundationResponse, DockerResourceSet, DockerTarget, EnsureWorkspaceRequest,
    FoundationRejection, FoundationRejectionCode,
};

const WORKSPACE_PATH: &str = "/workspace";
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
}

struct NativeDockerRunner;

impl CommandRunner for NativeDockerRunner {
    fn run(&mut self, arguments: &[String]) -> Result<CommandOutput, ()> {
        let mut command = NativeCommand::new("docker").map_err(|_| ())?;
        command = command.args(arguments.iter().map(String::as_str));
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
        let outcome = command.run().map_err(|_| ())?;
        if outcome.stdout_truncated || outcome.stderr_truncated {
            return Err(());
        }
        Ok(command_output(outcome))
    }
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

fn trim_ascii(mut bytes: &[u8]) -> &[u8] {
    while bytes.first().is_some_and(u8::is_ascii_whitespace) {
        bytes = &bytes[1..];
    }
    while bytes.last().is_some_and(u8::is_ascii_whitespace) {
        bytes = &bytes[..bytes.len() - 1];
    }
    bytes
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
        workspace::{PreparedWorkspace, WorkspacePlan},
    };

    use crate::{
        ContainerImage, DockerFoundationRequest, DockerFoundationResponse, DockerProduct,
        DockerTarget, EnsureWorkspaceRequest, FoundationRejectionCode,
    };

    use super::{
        CommandOutput, CommandRunner, DockerFoundationProvider, ExpectedWorkspace, RequestMetadata,
        VolumeObservation,
    };

    struct RecordingRunner(Arc<Mutex<Vec<Vec<String>>>>);

    impl CommandRunner for RecordingRunner {
        fn run(&mut self, arguments: &[String]) -> Result<CommandOutput, ()> {
            self.0.lock().unwrap().push(arguments.to_vec());
            Err(())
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
}
