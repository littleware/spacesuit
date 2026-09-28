//! Native project administration through the existing private Controller client.

use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};
use spacesuit_core::{
    configuration::ConfigurationDocument,
    environment::Platform,
    host_control::{HostControlError, Id},
    projections::{AuthenticationSnapshot, PreparedProjectionSet},
    runtime_control::{
        AbortPublicationOperation, AbortPublicationRequest, PreparedProjectPublication,
        ProjectStatus, ProjectStatusOperation, ProjectStatusRequest, PublicationMode,
        PublicationOutcome, PublicationReceipt, UnregisterProjectOperation,
        UnregisterProjectRequest,
    },
};
use spacesuit_provider_docker::{
    ContainerImage, DockerControllerAdminRequest as Request,
    DockerControllerAdminResponse as Response, DockerFoundationProvider, DockerHostArchitecture,
    DockerRadioHubStatus, DockerRadioSystem, DockerTarget,
};

use super::{CommandError, foundation, radio, runtime};

#[derive(Debug, Args)]
pub struct ProjectCommand {
    #[command(subcommand)]
    command: ProjectOperation,
}

#[derive(Debug, Subcommand)]
enum ProjectOperation {
    /// Capture the configured inputs and publish a launch definition; create no environment.
    Register(RegisterArguments),
    /// Inspect registration and launch eligibility without capturing inputs.
    Status(ProjectArguments),
    /// Remove an unused launch definition and its owned copied inputs.
    Unregister(ProjectArguments),
}

#[derive(Debug, Args)]
struct ProjectArguments {
    #[arg(long = "project", value_name = "PATH", value_parser = super::native_path::parse)]
    project_root: Option<PathBuf>,
    #[arg(long, value_enum, default_value = "human")]
    format: foundation::LaunchOutputFormat,
}

#[derive(Debug, Args)]
struct RegisterArguments {
    #[command(flatten)]
    project: ProjectArguments,
    #[command(flatten)]
    overrides: foundation::ProjectOverrideArguments,
}

impl ProjectCommand {
    pub fn run(self) -> Result<(), CommandError> {
        let (arguments, overrides) = match &self.command {
            ProjectOperation::Register(register) => (&register.project, register.overrides.clone()),
            ProjectOperation::Status(project) | ProjectOperation::Unregister(project) => {
                (project, foundation::ProjectOverrideArguments::default())
            }
        };
        let root = foundation::resolve_project_root(arguments.project_root.as_deref())?;
        let project = foundation::prepare_project(&root, &overrides.resolve(&root))?;
        let target = runtime::selected_target(&project.configuration)?;
        let system = DockerRadioSystem::open(target.clone(), radio::radio_system_root()?)?;
        require_controller(system.runtime_controller_status()?)?;
        let mut admin = |request| system.controller_admin(&request);
        let project_id = Id::new(project.configuration.project_id())?;
        match self.command {
            ProjectOperation::Status(_) => {
                let status = status(&project_id, &mut admin)?;
                render_status(&status, arguments.format)?;
            }
            ProjectOperation::Unregister(_) => {
                let request = UnregisterProjectRequest {
                    contract_version: "5.0.0".into(),
                    operation: UnregisterProjectOperation::Unregister,
                    runtime_id: Id::new(radio::LOCAL_RUNTIME_ID)?,
                    project_id,
                    idempotency_key: operation_key("unregister")?,
                };
                let Response::ProjectUnregistered(receipt) =
                    admin(Request::UnregisterProject(request.clone()))?
                else {
                    return Err(HostControlError::invalid(
                        "project unregister was not acknowledged",
                    )
                    .into());
                };
                if receipt.contract_version != request.contract_version
                    || receipt.runtime_id != request.runtime_id
                    || receipt.project_id != request.project_id
                    || receipt.idempotency_key != request.idempotency_key
                {
                    return Err(HostControlError::provider_contract_mismatch().into());
                }
                if arguments.format == foundation::LaunchOutputFormat::Json {
                    print_json(&receipt)?;
                } else {
                    println!("Project {} unregistered.", receipt.project_id);
                }
            }
            ProjectOperation::Register(_) => {
                let published = register_project(
                    &project,
                    target,
                    PublicationMode::PublishLatest,
                    false,
                    &mut admin,
                )?;
                let receipt = published.receipt;
                if arguments.format == foundation::LaunchOutputFormat::Json {
                    print_json(&receipt)?;
                } else {
                    println!(
                        "Project {} registered at revision {}.",
                        receipt.project_id,
                        receipt.definition_revision.expect("validated commit")
                    );
                    render_status(&status(&receipt.project_id, &mut admin)?, arguments.format)?;
                }
            }
        }
        Ok(())
    }
}

pub(super) struct NativePublication {
    pub(super) receipt: PublicationReceipt,
    pub(super) requires_native_owner: bool,
}

pub(super) fn register_project(
    project: &foundation::PreparedProject,
    target: DockerTarget,
    mode: PublicationMode,
    rebuild: bool,
    admin: impl FnMut(Request) -> Result<Response, HostControlError>,
) -> Result<NativePublication, CommandError> {
    let prepared = runtime::prepare_native_project(
        target,
        &project.canonical_root,
        &project.configuration,
        None,
    )?;
    let platform = match prepared.discovery.runtime.host_architecture {
        DockerHostArchitecture::Amd64 => Platform::LinuxAmd64,
        DockerHostArchitecture::Arm64 => Platform::LinuxArm64,
    };
    let image = runtime::prepare_native_project_image(
        &project.configuration,
        &prepared.target,
        &prepared.local_project_root,
        platform,
        rebuild,
    )?;
    let receipt = publish(
        &project.configuration,
        &prepared.target,
        &image,
        platform,
        &prepared.projections,
        prepared.authentication.as_ref(),
        mode,
        admin,
    )?;
    Ok(receipt)
}

/// Initialization owns only the frozen project files. This separate follow-up
/// captures inputs only after confirming that runtime management is enabled.
pub(super) fn register_after_init(root: &Path) -> Result<Option<PublicationReceipt>, CommandError> {
    let project = foundation::prepare_project(root, &Default::default())?;
    let target = runtime::selected_target(&project.configuration)?;
    let system = DockerRadioSystem::open(target.clone(), radio::radio_system_root()?)?;
    let mut admin = |request| system.controller_admin(&request);
    let Some(mode) = init_registration_mode(
        &project.configuration,
        system.runtime_controller_status()?,
        &mut admin,
    )?
    else {
        return Ok(None);
    };
    register_project(&project, target, mode, false, admin).map(|published| Some(published.receipt))
}

fn init_registration_mode(
    configuration: &ConfigurationDocument,
    observed: DockerRadioHubStatus,
    admin: impl FnMut(Request) -> Result<Response, HostControlError>,
) -> Result<Option<PublicationMode>, HostControlError> {
    if observed == DockerRadioHubStatus::Absent {
        return Ok(None);
    }
    require_controller(observed)?;
    let mode = native_publication_mode(configuration);
    if mode == PublicationMode::LaunchOnly
        && status(&Id::new(configuration.project_id())?, admin)?
            .capability
            .is_some()
    {
        // Init creates no environment, so an opt-out needs no transient inputs.
        return Ok(None);
    }
    Ok(Some(mode))
}

pub(super) fn native_publication_mode(configuration: &ConfigurationDocument) -> PublicationMode {
    if configuration.project_registration_auto_update() {
        PublicationMode::PublishLatest
    } else {
        PublicationMode::LaunchOnly
    }
}

fn require_controller(status: DockerRadioHubStatus) -> Result<(), HostControlError> {
    match status {
        DockerRadioHubStatus::Healthy => Ok(()),
        DockerRadioHubStatus::Absent => Err(HostControlError::invalid(
            "runtime management is disabled; enable it with spacesuit radio remote-lifecycle enable before registering a project",
        )),
        _ => Err(HostControlError::invalid(
            "the enabled Runtime Controller is unavailable",
        )),
    }
}

pub(super) fn publish_native_launch(
    configuration: &ConfigurationDocument,
    target: &DockerTarget,
    image: &ContainerImage,
    platform: Platform,
    projections: &PreparedProjectionSet,
    authentication: Option<&AuthenticationSnapshot>,
) -> Result<(), CommandError> {
    let system = DockerRadioSystem::open(target.clone(), radio::radio_system_root()?)?;
    let observed = system.runtime_controller_status()?;
    if observed == DockerRadioHubStatus::Absent {
        return Ok(());
    }
    require_controller(observed)?;
    publish(
        configuration,
        target,
        image,
        platform,
        projections,
        authentication,
        native_publication_mode(configuration),
        |request| system.controller_admin(&request),
    )?;
    Ok(())
}

fn status(
    project_id: &Id,
    mut admin: impl FnMut(Request) -> Result<Response, HostControlError>,
) -> Result<ProjectStatus, HostControlError> {
    let request = ProjectStatusRequest {
        contract_version: "5.0.0".into(),
        operation: ProjectStatusOperation::Status,
        runtime_id: Id::new(radio::LOCAL_RUNTIME_ID)?,
        project_id: project_id.clone(),
        idempotency_key: operation_key("status")?,
    };
    let Response::ProjectStatus(status) = admin(Request::ProjectStatus(request.clone()))? else {
        return Err(HostControlError::invalid("project status is unavailable"));
    };
    if status.contract_version != request.contract_version
        || status.runtime_id != request.runtime_id
        || status.project_id != request.project_id
        || status.idempotency_key != request.idempotency_key
        || status.capability.as_ref().is_some_and(|capability| {
            capability.runtime_id != request.runtime_id
                || capability.project_id != request.project_id
                || capability.definition_revision == 0
                || capability.launchable == capability.reason.is_some()
        })
    {
        return Err(HostControlError::provider_contract_mismatch());
    }
    Ok(status)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn publish(
    configuration: &ConfigurationDocument,
    target: &DockerTarget,
    image: &ContainerImage,
    platform: Platform,
    projections: &PreparedProjectionSet,
    authentication: Option<&AuthenticationSnapshot>,
    mode: PublicationMode,
    mut admin: impl FnMut(Request) -> Result<Response, HostControlError>,
) -> Result<NativePublication, HostControlError> {
    let captured = capture_publication(
        configuration,
        target,
        image,
        platform,
        projections,
        authentication,
        &mut admin,
    )?;
    let requires_native_owner =
        spacesuit_core::runtime_control::runtime_inputs_require_native_owner(
            configuration,
            &captured.definition().live_bindings,
        );
    Ok(NativePublication {
        receipt: upload(&captured, mode, admin)?,
        requires_native_owner,
    })
}

#[allow(clippy::too_many_arguments)]
fn capture_publication(
    configuration: &ConfigurationDocument,
    target: &DockerTarget,
    image: &ContainerImage,
    platform: Platform,
    projections: &PreparedProjectionSet,
    authentication: Option<&AuthenticationSnapshot>,
    mut admin: impl FnMut(Request) -> Result<Response, HostControlError>,
) -> Result<PreparedProjectPublication, HostControlError> {
    let Response::InstallationQuota { quota } = admin(Request::QueryInstallationQuota {})? else {
        return Err(HostControlError::invalid("runtime quota is unavailable"));
    };
    quota.validate()?;
    let mut captured = PreparedProjectPublication::capture(
        Id::new(radio::LOCAL_RUNTIME_ID)?,
        configuration,
        image.digest(),
        platform,
        quota,
        projections,
        authentication,
    )?;
    let mut provider = DockerFoundationProvider::new(target.clone());
    provider.resolve_runtime_live_sources(&mut captured)?;
    Ok(captured)
}

pub(super) fn publish_maintenance(
    configuration: &ConfigurationDocument,
    applied: &spacesuit_core::runtime_control::PreparedProjectDefinition,
    plan: spacesuit_core::configuration::Digest,
    target: &DockerTarget,
    maintenance: spacesuit_core::runtime_control::RuntimeMaintenance,
    admin: impl FnMut(Request) -> Result<Response, HostControlError>,
) -> Result<PublicationReceipt, CommandError> {
    use spacesuit_core::{
        projections::{
            AuthenticationCapture, capture_authentication, compile_recorded_projection_manifest,
            configured_authentication_intent, prepare_authentication_mount,
            prepare_generated_projection_files,
        },
        runtime_control::RuntimeMaintenance,
    };
    let recorded = applied.configuration.clone().into_document()?;
    let manifest = compile_recorded_projection_manifest(
        configuration,
        plan.clone(),
        recorded.configuration_digest(),
    )?;
    let mut inputs = PreparedProjectionSet {
        git_context_resolutions: applied.git_context_resolutions.clone(),
        empty_trees: Default::default(),
        mounts: Vec::new(),
        environment: Vec::new(),
        files: Vec::new(),
        context_injection: Vec::new(),
        forwarded_secrets: Vec::new(),
        authentication: None,
        managed_codex_requirements: None,
    };
    let mut authentication = None;
    match maintenance {
        RuntimeMaintenance::SyncGenerated => {
            inputs.files = prepare_generated_projection_files(manifest)?
        }
        RuntimeMaintenance::RefreshAuthentication => {
            let intent =
                configured_authentication_intent(configuration, plan)?.ok_or_else(|| {
                    HostControlError::invalid("the configuration has no authentication source")
                })?;
            if let Some(binding) = prepare_authentication_mount(&intent)? {
                inputs.mounts.push(binding);
            } else {
                let AuthenticationCapture::Available(snapshot) =
                    capture_authentication(intent.clone(), None)
                else {
                    return Err(HostControlError::invalid(
                        "authentication source is unavailable; the environment was not changed",
                    )
                    .into());
                };
                authentication = Some(snapshot);
            }
            inputs.authentication = Some(intent);
        }
        RuntimeMaintenance::UpdateCodex => {
            return Err(
                HostControlError::invalid("Codex update does not capture host inputs").into(),
            );
        }
    }
    let mut captured = PreparedProjectPublication::capture_maintenance(
        applied,
        configuration,
        &inputs,
        authentication.as_ref(),
        maintenance,
    )?;
    DockerFoundationProvider::new(target.clone()).resolve_runtime_live_sources(&mut captured)?;
    Ok(upload(&captured, PublicationMode::LaunchOnly, admin)?)
}

fn upload(
    captured: &PreparedProjectPublication,
    mode: PublicationMode,
    mut admin: impl FnMut(Request) -> Result<Response, HostControlError>,
) -> Result<PublicationReceipt, HostControlError> {
    let expected = status(&captured.definition().project_id, &mut admin)?
        .capability
        .map(|capability| capability.definition_revision);
    let begin = captured.begin_request(operation_key("publish")?, expected)?;
    let begin_reply = match admin(Request::BeginProjectPublication(begin.clone())) {
        Ok(reply) => reply,
        // Recover a lost staging acknowledgement without allocating another
        // operation or reserving its input quota twice.
        Err(_) => admin(Request::BeginProjectPublication(begin.clone()))?,
    };
    let staged = publication_reply(begin_reply)?;
    if staged.idempotency_key != begin.idempotency_key {
        return Err(HostControlError::provider_contract_mismatch());
    }
    // Validate the staging scope before any bytes or cleanup request use it.
    let commit = captured.commit_request(&staged, operation_key("commit")?, expected, mode)?;
    let result = (|| {
        captured.write_chunks(&staged, |chunk| {
            publication_reply(admin(Request::WriteProjectPublication(chunk))?)
        })?;
        let reply = admin(Request::CommitProjectPublication(commit.clone()));
        // A lost commit response can be resolved by repeating that exact
        // immutable request. Never turn an uncertain commit into a new update.
        let reply = match reply {
            Ok(reply) => reply,
            Err(_) => admin(Request::CommitProjectPublication(commit.clone()))?,
        };
        let receipt = publication_reply(reply)?;
        if receipt.contract_version != "5.0.0"
            || receipt.runtime_id != staged.runtime_id
            || receipt.project_id != staged.project_id
            || receipt.publication_id != staged.publication_id
            || receipt.idempotency_key != commit.idempotency_key
            || receipt.outcome != PublicationOutcome::Committed
            || receipt
                .definition_revision
                .is_none_or(|revision| revision == 0)
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        Ok(receipt)
    })();
    if result.is_err() {
        let request = AbortPublicationRequest {
            contract_version: "5.0.0".into(),
            operation: AbortPublicationOperation::Abort,
            runtime_id: staged.runtime_id,
            project_id: staged.project_id,
            publication_id: staged.publication_id,
            idempotency_key: operation_key("abort")?,
        };
        let cleanup = admin(Request::AbortProjectPublication(request.clone()));
        if !matches!(cleanup, Ok(Response::ProjectPublication(ref receipt)) if receipt.contract_version == request.contract_version
            && receipt.runtime_id == request.runtime_id && receipt.project_id == request.project_id
            && receipt.publication_id == request.publication_id && receipt.idempotency_key == request.idempotency_key
            && receipt.outcome == PublicationOutcome::Aborted && receipt.definition_revision.is_none())
        {
            return Err(HostControlError::invalid(
                "project publication failed; its retained operation requires recovery before input cleanup",
            ));
        }
    }
    result
}

fn publication_reply(response: Response) -> Result<PublicationReceipt, HostControlError> {
    match response {
        Response::ProjectPublication(receipt) => Ok(receipt),
        _ => Err(HostControlError::invalid(
            "project publication was rejected",
        )),
    }
}

pub(super) fn operation_key(operation: &str) -> Result<Id, HostControlError> {
    let mut bytes = [0_u8; 16];
    getrandom::getrandom(&mut bytes)
        .map_err(|_| HostControlError::invalid("project operation identity is unavailable"))?;
    Id::new(format!(
        "project-{operation}-{}",
        bytes
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    ))
}

fn render_status(
    status: &ProjectStatus,
    format: foundation::LaunchOutputFormat,
) -> Result<(), HostControlError> {
    if format == foundation::LaunchOutputFormat::Json {
        return print_json(status);
    }
    match &status.capability {
        None => println!("Project {} is not registered.", status.project_id),
        Some(capability) => {
            println!(
                "Project {}: revision {}, launchable: {}.",
                status.project_id, capability.definition_revision, capability.launchable
            );
            if let Some(reason) = capability.reason {
                println!(
                    "Reason: {}.",
                    serde_json::to_value(reason)
                        .map_err(|_| HostControlError::provider_contract_mismatch())?
                        .as_str()
                        .unwrap_or("unavailable")
                );
            }
        }
    }
    Ok(())
}

fn print_json(value: &impl serde::Serialize) -> Result<(), HostControlError> {
    println!(
        "{}",
        serde_json::to_string_pretty(value)
            .map_err(|_| HostControlError::provider_contract_mismatch())?
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;
    use serde_json::json;
    use spacesuit_core::{
        configuration::{CompilationInputs, Digest, OperationalSelector, compile_resolved_plan},
        projections::{
            compile_projection_manifest, prepare_projection_set, projection_target_claims,
        },
        runtime_control::{RuntimeController, RuntimeControllerQuota},
    };
    use spacesuit_provider_docker::{
        DockerDaemonMode, DockerDiscovery, DockerEndpointKind, DockerHostOperatingSystem,
        DockerProduct, DockerRuntimeIdentity,
    };
    use std::fs;

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "spacesuit-wp024-cli-{}",
                operation_key("fixture").unwrap()
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn open(&self) -> RuntimeController {
            RuntimeController::open(
                self.0.join("controller"),
                Id::new(radio::LOCAL_RUNTIME_ID).unwrap(),
                RuntimeControllerQuota {
                    max_environments: 4,
                    max_running_environments: 4,
                },
            )
            .unwrap()
        }
        fn prepare(&self, contents: &[u8]) -> (ConfigurationDocument, PreparedProjectionSet) {
            fs::write(self.0.join("canary"), contents).unwrap();
            let configuration = ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&json!({
                "schema_version":"1", "project":{"name":"cli-publication","registration":{"autoUpdate":false}},
                "workspace":{"mode":"local-only"},
                "seed":{"files":[{"source":"canary","target":"/workspace/canary"}]}
            })).unwrap()).unwrap();
            let target =
                DockerTarget::new(DockerProduct::DockerDesktop, "fixture-unreachable").unwrap();
            let discovery = DockerDiscovery {
                target: target.clone(),
                runtime: DockerRuntimeIdentity {
                    target_fingerprint: target.fingerprint().clone(),
                    product: DockerProduct::DockerDesktop,
                    version: "29.3.1".into(),
                    host_os: DockerHostOperatingSystem::Windows,
                    host_architecture: DockerHostArchitecture::Amd64,
                    context_id: Id::new("fixture-unreachable").unwrap(),
                    engine_api: "1.52".into(),
                    endpoint_kind: DockerEndpointKind::WindowsNamedPipe,
                    daemon_mode: DockerDaemonMode::Rootful,
                    storage_driver: "overlayfs".into(),
                    snapshotter: Some("io.containerd.snapshotter.v1".into()),
                    nvidia_gpu_support: false,
                },
            };
            let backend = runtime::backend_observations(
                &configuration,
                &discovery,
                "2026-09-26T00:00:00Z",
                "2026-09-26T00:05:00Z",
            )
            .unwrap();
            let selector =
                OperationalSelector::policy_for_project(configuration.project_id()).unwrap();
            let claims = projection_target_claims(&configuration).unwrap();
            let plan = compile_resolved_plan(
                &configuration,
                &CompilationInputs {
                    selector: &selector,
                    backend: &backend,
                    target_claims: &claims,
                    reserved_target_claims: &[],
                    observed_now: "2026-09-26T00:01:00Z",
                    git_context_resolutions: &[],
                    owner_command_bindings: &[],
                    owner_command_consents: &[],
                },
            )
            .unwrap();
            let prepared = prepare_projection_set(
                compile_projection_manifest(&configuration, &plan).unwrap(),
                &self.0,
            )
            .unwrap();
            fs::remove_file(self.0.join("canary")).unwrap();
            (configuration, prepared)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            assert_eq!(self.0.parent(), Some(std::env::temp_dir().as_path()));
            assert!(
                self.0
                    .file_name()
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .starts_with("spacesuit-wp024-cli-")
            );
            fs::remove_dir_all(&self.0).unwrap();
        }
    }
    fn exchange(
        controller: &mut RuntimeController,
        request: Request,
    ) -> Result<Response, HostControlError> {
        // Traverse the real private wire representation, including chunk encoding.
        let bytes = zeroize::Zeroizing::new(serde_json::to_vec(&request).unwrap());
        let request = serde_json::from_slice(&bytes).unwrap();
        let response = match request {
            Request::ProjectStatus(request) => {
                Response::ProjectStatus(controller.project_status(&request)?)
            }
            Request::QueryInstallationQuota {} => Response::InstallationQuota {
                quota: controller.installation_quota(),
            },
            Request::BeginProjectPublication(request) => {
                Response::ProjectPublication(controller.begin_project_publication(request)?)
            }
            Request::WriteProjectPublication(request) => {
                Response::ProjectPublication(controller.write_project_publication(&request)?)
            }
            Request::CommitProjectPublication(request) => {
                Response::ProjectPublication(controller.commit_project_publication(&request)?)
            }
            Request::AbortProjectPublication(request) => {
                Response::ProjectPublication(controller.abort_project_publication(&request)?)
            }
            Request::UnregisterProject(request) => {
                Response::ProjectUnregistered(controller.unregister_project(&request)?)
            }
            _ => panic!("project administration must not provision a workload or worker"),
        };
        Ok(serde_json::from_slice(&serde_json::to_vec(&response).unwrap()).unwrap())
    }
    fn image() -> ContainerImage {
        ContainerImage::new(Digest::of_text("fixture-image").as_str()).unwrap()
    }

    // C01/C04: init publishes an initial registration even with opt-out, but
    // does not capture or upload a throwaway definition for an existing one.
    #[test]
    fn initialization_registration_respects_enablement_and_existing_opt_out() {
        let fixture = Fixture::new();
        let mut controller = fixture.open();
        let (configuration, prepared) = fixture.prepare(b"initial inputs");
        assert_eq!(
            init_registration_mode(&configuration, DockerRadioHubStatus::Absent, |_| {
                panic!("disabled runtime must not receive administration")
            })
            .unwrap(),
            None
        );
        assert!(
            init_registration_mode(&configuration, DockerRadioHubStatus::Stopped, |_| {
                panic!("unavailable runtime must not receive administration")
            })
            .is_err()
        );
        let mode =
            init_registration_mode(&configuration, DockerRadioHubStatus::Healthy, |request| {
                exchange(&mut controller, request)
            })
            .unwrap()
            .unwrap();
        assert_eq!(mode, PublicationMode::LaunchOnly);
        let receipt = publish(
            &configuration,
            &DockerTarget::new(DockerProduct::DockerDesktop, "fixture-unreachable").unwrap(),
            &image(),
            Platform::LinuxAmd64,
            &prepared,
            None,
            mode,
            |request| exchange(&mut controller, request),
        )
        .unwrap()
        .receipt;
        assert_eq!(
            init_registration_mode(&configuration, DockerRadioHubStatus::Healthy, |request| {
                assert!(matches!(request, Request::ProjectStatus(_)));
                exchange(&mut controller, request)
            })
            .unwrap(),
            None
        );
        assert_eq!(
            controller.published_project_revision(&receipt.project_id),
            Some(1)
        );
        let enabled = ConfigurationDocument::from_yaml_bytes(b"schema_version: '1'\nproject:\n  name: cli-publication\nworkspace:\n  mode: local-only\n").unwrap();
        assert_eq!(
            init_registration_mode(&enabled, DockerRadioHubStatus::Healthy, |_| {
                panic!("default-on registration does not need an early status query")
            })
            .unwrap(),
            Some(PublicationMode::PublishLatest)
        );
    }

    // TC-CON-HOST-CONTROL-003 C02/C04: real native capture, publication and
    // reopening, with copied sources absent and no engine/user installation.
    #[test]
    fn publication_preserves_opt_out_and_explicit_registration_replaces_latest() {
        let fixture = Fixture::new();
        let mut controller = fixture.open();
        let (configuration, prepared) = fixture.prepare(b"first retained bytes");
        assert!(!configuration.project_registration_auto_update());
        let first = publish(
            &configuration,
            &DockerTarget::new(DockerProduct::DockerDesktop, "fixture-unreachable").unwrap(),
            &image(),
            Platform::LinuxAmd64,
            &prepared,
            None,
            PublicationMode::LaunchOnly,
            |request| exchange(&mut controller, request),
        )
        .unwrap()
        .receipt;
        assert_eq!(first.definition_revision, Some(1));
        let (configuration, prepared) = fixture.prepare(b"changed local bytes");
        let local = publish(
            &configuration,
            &DockerTarget::new(DockerProduct::DockerDesktop, "fixture-unreachable").unwrap(),
            &image(),
            Platform::LinuxAmd64,
            &prepared,
            None,
            PublicationMode::LaunchOnly,
            |request| exchange(&mut controller, request),
        )
        .unwrap()
        .receipt;
        assert_eq!(local.definition_revision, Some(2));
        assert_eq!(
            controller.published_project_revision(&first.project_id),
            Some(1)
        );
        drop(controller);
        let mut controller = fixture.open();
        let observed = status(&first.project_id, |request| {
            exchange(&mut controller, request)
        })
        .unwrap();
        let capability = observed.capability.unwrap();
        assert_eq!(capability.definition_revision, 1);
        assert!(!capability.launchable);
        let latest = publish(
            &configuration,
            &DockerTarget::new(DockerProduct::DockerDesktop, "fixture-unreachable").unwrap(),
            &image(),
            Platform::LinuxAmd64,
            &prepared,
            None,
            PublicationMode::PublishLatest,
            |request| exchange(&mut controller, request),
        )
        .unwrap()
        .receipt;
        assert_eq!(
            controller.published_project_revision(&first.project_id),
            latest.definition_revision
        );
        let identical = publish(
            &configuration,
            &DockerTarget::new(DockerProduct::DockerDesktop, "fixture-unreachable").unwrap(),
            &image(),
            Platform::LinuxAmd64,
            &prepared,
            None,
            PublicationMode::PublishLatest,
            |request| exchange(&mut controller, request),
        )
        .unwrap()
        .receipt;
        assert_eq!(identical.definition_revision, latest.definition_revision);
        controller
            .unregister_project(&UnregisterProjectRequest {
                contract_version: "5.0.0".into(),
                operation: UnregisterProjectOperation::Unregister,
                runtime_id: first.runtime_id,
                project_id: first.project_id.clone(),
                idempotency_key: operation_key("unregister").unwrap(),
            })
            .unwrap();
        assert!(
            status(&first.project_id, |request| exchange(
                &mut controller,
                request
            ))
            .unwrap()
            .capability
            .is_none()
        );
        assert_eq!(
            fs::read_dir(fixture.0.join("controller/publication-inputs"))
                .unwrap()
                .count(),
            0
        );
    }

    // C05/C09: the same immutable commit recovers a lost acknowledgement.
    #[test]
    fn lost_commit_acknowledgement_does_not_publish_a_second_revision() {
        let fixture = Fixture::new();
        let mut controller = fixture.open();
        let (configuration, prepared) = fixture.prepare(b"captured once");
        let mut commits = Vec::new();
        let receipt = publish(
            &configuration,
            &DockerTarget::new(DockerProduct::DockerDesktop, "fixture-unreachable").unwrap(),
            &image(),
            Platform::LinuxAmd64,
            &prepared,
            None,
            PublicationMode::PublishLatest,
            |request| {
                let commit = match &request {
                    Request::CommitProjectPublication(request) => Some(request.clone()),
                    _ => None,
                };
                let response = exchange(&mut controller, request)?;
                if let Some(commit) = commit {
                    commits.push(commit);
                    if commits.len() == 1 {
                        return Err(HostControlError::backend_failure(false));
                    }
                }
                Ok(response)
            },
        )
        .unwrap()
        .receipt;
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0], commits[1]);
        assert_eq!(receipt.definition_revision, Some(1));
    }

    // C05/I16: failed upload aborts only its staging and preserves prior latest.
    #[test]
    fn failed_upload_is_collected_and_keeps_existing_registration() {
        let fixture = Fixture::new();
        let mut controller = fixture.open();
        let (configuration, prepared) = fixture.prepare(b"retained");
        let first = publish(
            &configuration,
            &DockerTarget::new(DockerProduct::DockerDesktop, "fixture-unreachable").unwrap(),
            &image(),
            Platform::LinuxAmd64,
            &prepared,
            None,
            PublicationMode::PublishLatest,
            |request| exchange(&mut controller, request),
        )
        .unwrap()
        .receipt;
        let (configuration, prepared) = fixture.prepare(b"not committed");
        let mut writes = 0;
        let mut aborts = 0;
        let result = publish(
            &configuration,
            &DockerTarget::new(DockerProduct::DockerDesktop, "fixture-unreachable").unwrap(),
            &image(),
            Platform::LinuxAmd64,
            &prepared,
            None,
            PublicationMode::PublishLatest,
            |request| {
                if matches!(request, Request::WriteProjectPublication(_)) {
                    writes += 1;
                    if writes == 2 {
                        return Err(HostControlError::backend_failure(false));
                    }
                }
                if matches!(request, Request::AbortProjectPublication(_)) {
                    aborts += 1;
                }
                exchange(&mut controller, request)
            },
        );
        assert!(result.is_err());
        assert_eq!(aborts, 1);
        assert_eq!(
            controller.published_project_revision(&first.project_id),
            first.definition_revision
        );
        assert_eq!(
            fs::read_dir(fixture.0.join("controller/publication-inputs"))
                .unwrap()
                .count(),
            1
        );
    }

    // C09/S05: do not upload or delete based on another project's receipt.
    #[test]
    fn crossed_staging_receipt_stops_before_upload_or_cleanup() {
        let fixture = Fixture::new();
        let mut controller = fixture.open();
        let (configuration, prepared) = fixture.prepare(b"private canary");
        let result = publish(
            &configuration,
            &DockerTarget::new(DockerProduct::DockerDesktop, "fixture-unreachable").unwrap(),
            &image(),
            Platform::LinuxAmd64,
            &prepared,
            None,
            PublicationMode::PublishLatest,
            |request| {
                assert!(!matches!(
                    request,
                    Request::WriteProjectPublication(_) | Request::AbortProjectPublication(_)
                ));
                let beginning = matches!(request, Request::BeginProjectPublication(_));
                let mut response = exchange(&mut controller, request)?;
                if beginning && let Response::ProjectPublication(receipt) = &mut response {
                    receipt.project_id = Id::new("other").unwrap();
                }
                Ok(response)
            },
        );
        assert!(result.is_err());
        assert!(
            controller
                .published_project_revision(&Id::new(configuration.project_id()).unwrap())
                .is_none()
        );
    }

    #[test]
    fn command_registry_and_disabled_runtime_are_explicit() {
        for operation in ["register", "status", "unregister"] {
            assert!(
                crate::commands::Cli::try_parse_from([
                    "spacesuit",
                    "project",
                    operation,
                    "--project",
                    ".",
                    "--format",
                    "json"
                ])
                .is_ok()
            );
        }
        assert!(require_controller(DockerRadioHubStatus::Healthy).is_ok());
        for state in [
            DockerRadioHubStatus::Absent,
            DockerRadioHubStatus::Stopped,
            DockerRadioHubStatus::Starting,
            DockerRadioHubStatus::Unhealthy,
        ] {
            assert!(require_controller(state).is_err());
        }
    }
}
