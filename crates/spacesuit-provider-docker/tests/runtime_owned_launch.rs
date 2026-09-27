//! WP-024 live cases require an explicit, disposable fixture; no default runtime.
//! Set SPACESUIT_WP024_FIXTURE to a private local JSON descriptor with:
//! installation_id = "wp024-test-" plus 32 random hex digits; docker_context =
//! the selected local context ("default" inside a socket-mounted test container);
//! base_image = an exact cached sha256 image ID; engine_canary_source = a
//! nonempty writable synthetic file ending in /<installation_id>/canary.
//! The live test uses that exact file for RO/RW/auth metadata checks, never real
//! credentials, Desktop, online models, or a default Controller installation.
//! Run: cargo test --locked -p spacesuit-provider-docker --test
//! runtime_owned_launch live_ -- --ignored --test-threads=1.
//! Use each fixture serially, including across Windows and Linux test processes.
//! The private-transport case also requires controller: { container_id, image }.
//! Supply a fresh disposable Controller running this checkout's Linux binary,
//! with --runtime-id equal to installation_id and label
//! io.github.littleware.spacesuit.fixture=installation_id. Its only persistent mount
//! is an anonymous state volume; the fixture runner removes container and volume
//! by exact ID even if this test fails. No engine socket or host input mount is
//! needed for this publication-only test. image is its exact cached image ID.
use std::{io::Read as _, time::Duration};

use serde::Deserialize;
use serde_json::json;
use spacesuit_core::{
    configuration::{ConfigurationDocument, Digest, TargetAccess},
    host_control::Id,
    process::{
        CancellationToken, NativeCommand, NativeProcessTermination, SupervisedProcessOutcome,
        SupervisedTermination, SupervisionLimits,
    },
    projections::RuntimeLiveBinding,
    runtime_control::{PreparedProjectDefinition, ProjectUnavailableReason},
};
use spacesuit_provider_docker::{DockerFoundationProvider, DockerProduct, DockerTarget};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fixture {
    installation_id: String,
    docker_context: String,
    base_image: Digest,
    engine_canary_source: String,
    controller: Option<ControllerFixture>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ControllerFixture {
    container_id: String,
    image: Digest,
}

impl Fixture {
    fn validate(&self) -> Result<(), &'static str> {
        let suffix = self
            .installation_id
            .strip_prefix("wp024-test-")
            .ok_or("fixture installation must be task-owned")?;
        if suffix.len() != 32 || !suffix.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err("fixture installation requires a random 128-bit suffix");
        }
        Id::new(&self.docker_context).map_err(|_| "fixture context is invalid")?;
        if self.controller.as_ref().is_some_and(|controller| {
            controller.container_id.len() != 64
                || !controller
                    .container_id
                    .bytes()
                    .all(|byte| byte.is_ascii_hexdigit())
        }) {
            return Err("fixture Controller requires an exact container ID");
        }
        // Source names must belong to this disposable installation. The fixture
        // checks metadata only; real credentials must never be supplied here.
        let source = self.engine_canary_source.replace('\\', "/");
        if !source.ends_with(&format!("/{}/canary", self.installation_id)) {
            return Err("fixture canary must belong to this installation");
        }
        self.binding("source", "/workspace/check", TargetAccess::ReadOnly)
            .map_err(|_| "fixture source is invalid")?;
        Ok(())
    }
    fn load() -> Self {
        let path = std::env::var_os("SPACESUIT_WP024_FIXTURE")
            .expect("SPACESUIT_WP024_FIXTURE is required for live tests");
        let bytes = std::fs::read(path).expect("fixture descriptor must exist");
        assert!(bytes.len() <= 16 * 1024, "fixture descriptor exceeds limit");
        let fixture: Self = serde_json::from_slice(&bytes)
            .expect("fixture descriptor must match its documented schema");
        fixture.validate().expect("refusing non-disposable fixture");
        fixture
    }
    fn binding(
        &self,
        id: &str,
        target: &str,
        access: TargetAccess,
    ) -> Result<RuntimeLiveBinding, spacesuit_core::projections::ProjectionError> {
        RuntimeLiveBinding::new(
            Id::new(&self.installation_id).unwrap(),
            Id::new(&self.installation_id).unwrap(),
            Id::new(id).unwrap(),
            self.engine_canary_source.clone(),
            target.into(),
            access,
        )
    }
    fn definition(&self) -> PreparedProjectDefinition {
        let configuration = ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&json!({
            "schema_version":"1", "project":{"name":self.installation_id}, "workspace":{"mode":"local-only"}
        })).unwrap()).unwrap();
        serde_json::from_value(json!({
            "runtimeId":self.installation_id, "projectId":self.installation_id,
            "configuration":configuration.runtime_configuration().unwrap(),
            "imageIdentity":self.base_image,"platform":"linux/amd64",
            "projectQuota":{"maxEnvironments":2,"maxRunningEnvironments":2},
            "projections":[],
            "liveBindings":[
                self.binding("readonly", "/workspace/readonly", TargetAccess::ReadOnly).unwrap(),
                self.binding("write", "/workspace/write", TargetAccess::ReadWrite).unwrap(),
                self.binding("auth", "/home/developer/.codex/auth.json", TargetAccess::ReadWrite).unwrap()
            ]
        })).unwrap()
    }

    fn docker(&self, args: &[&str], input: Option<Vec<u8>>) -> SupervisedProcessOutcome {
        let mut command = NativeCommand::new("docker")
            .unwrap()
            .args(["--context", &self.docker_context])
            .args(args.iter().copied());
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
        let result = command
            .run_supervised(
                input,
                SupervisionLimits::new(1024 * 1024, 1024 * 1024, Duration::from_secs(30)).unwrap(),
                CancellationToken::default(),
            )
            .unwrap();
        assert_eq!(result.termination, SupervisedTermination::Natural);
        result
    }

    fn controller_id(&self) -> &str {
        &self
            .controller
            .as_ref()
            .expect("fixture Controller is required")
            .container_id
    }

    fn check_controller(&self) {
        let result = self.docker(&["container", "inspect", "--format",
            r#"{{json .Id}} {{json .Image}} {{json (index .Config.Labels "io.github.littleware.spacesuit.fixture")}}"#,
            self.controller_id()], None);
        assert_success(&result);
        let actual: Vec<String> = serde_json::Deserializer::from_slice(&result.stdout)
            .into_iter()
            .map(Result::unwrap)
            .collect();
        assert_eq!(
            actual,
            [
                self.controller_id(),
                self.controller.as_ref().unwrap().image.as_str(),
                &self.installation_id
            ]
        );
    }

    fn admin<T: serde::de::DeserializeOwned>(&self, request: &impl serde::Serialize) -> T {
        let result = self.docker(
            &[
                "exec",
                "-i",
                self.controller_id(),
                "/usr/local/bin/spacesuit-runtime-controller",
                "admin",
            ],
            Some(serde_json::to_vec(request).unwrap()),
        );
        assert_success(&result);
        serde_json::from_slice(&result.stdout).expect("typed private Controller response")
    }
}

fn assert_success(result: &SupervisedProcessOutcome) {
    assert_eq!(
        result.process,
        NativeProcessTermination::Exit { exit_code: 0 },
        "fixture Docker command failed: {}",
        String::from_utf8_lossy(&result.stderr)
    );
}

// TC-CON-HOST-CONTROL-003 C02/C09, TC-INT-HOST-CONTROL-001 I16 and
// TC-SEC-HOST-CONTROL-001 S01/S04: real private transport and process restart.
// This proves publication durability/cleanup, not Controller-owned launch.
#[test]
#[ignore = "requires a fresh task-owned Controller in SPACESUIT_WP024_FIXTURE"]
fn live_private_publication_survives_restart_and_unregisters_exact_inputs() {
    use spacesuit_core::{
        environment::Platform,
        projections::{compile_recorded_projection_manifest, prepare_projection_set},
        runtime_control::{
            PreparedProjectPublication, PreparedRuntimeOutput, ProjectStatus,
            ProjectStatusOperation, ProjectStatusRequest, ProjectUnregistrationReceipt,
            PublicationMode, PublicationReceipt, RuntimeControllerQuota,
            UnregisterProjectOperation, UnregisterProjectRequest,
        },
    };
    let fixture = Fixture::load();
    fixture.check_controller();
    let source = std::path::Path::new(&fixture.engine_canary_source);
    assert_eq!(
        std::fs::read(source).unwrap(),
        fixture.installation_id.as_bytes()
    );
    let root = source.parent().unwrap();
    let copied = root.join("publication-copy");
    let payload = vec![b'x'; 140_000]; // Multiple real frames; synthetic file only.
    {
        use std::io::Write as _;
        let mut file = std::fs::File::create_new(&copied).unwrap();
        file.write_all(&payload).unwrap();
    }
    let configuration = ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&json!({
        "schema_version":"1", "project":{"name":fixture.installation_id},
        "workspace":{"mode":"local-only"},
        "seed":{"files":[{"source":"publication-copy","target":"/workspace/canary"}]},
        "authentication":{"codex":{"file":fixture.engine_canary_source}},
        "mounts":{"read_only":[{"source":fixture.engine_canary_source,"target":"/workspace/readonly"}]}
    })).unwrap()).unwrap();
    let manifest = compile_recorded_projection_manifest(
        &configuration,
        Digest::of_text("fixture-plan"),
        configuration.configuration_digest(),
    )
    .unwrap();
    let prepared = prepare_projection_set(manifest, root).unwrap();
    std::fs::remove_file(&copied).unwrap();
    let runtime = Id::new(&fixture.installation_id).unwrap();
    let project = Id::new(configuration.project_id()).unwrap();
    let mut captured = PreparedProjectPublication::capture(
        runtime.clone(),
        &configuration,
        fixture.base_image.clone(),
        Platform::LinuxAmd64,
        RuntimeControllerQuota {
            max_environments: 2,
            max_running_environments: 2,
        },
        &prepared,
        None,
    )
    .unwrap();
    DockerFoundationProvider::new(
        DockerTarget::new(DockerProduct::DockerDesktop, &fixture.docker_context).unwrap(),
    )
    .resolve_runtime_live_sources(&mut captured)
    .unwrap();
    let object = captured
        .definition()
        .projections
        .iter()
        .flat_map(|p| &p.outputs)
        .find_map(|output| match output {
            PreparedRuntimeOutput::File {
                reference, target, ..
            } if target == "/workspace/canary" => Some(&reference.object_id),
            _ => None,
        })
        .expect("captured canary object");
    let status_request = ProjectStatusRequest {
        contract_version: "5.0.0".into(),
        operation: ProjectStatusOperation::Status,
        runtime_id: runtime.clone(),
        project_id: project.clone(),
        idempotency_key: Id::new("fixture-status").unwrap(),
    };
    for cycle in 0..3 {
        let before: ProjectStatus = fixture.admin(&status_request);
        assert!(before.capability.is_none());
        let begin = captured
            .begin_request(Id::new(format!("fixture-begin-{cycle}")).unwrap(), None)
            .unwrap();
        let staged: PublicationReceipt = fixture.admin(&begin);
        captured
            .write_chunks(&staged, |chunk| Ok(fixture.admin(&chunk)))
            .unwrap();
        let commit = captured
            .commit_request(
                &staged,
                Id::new(format!("fixture-commit-{cycle}")).unwrap(),
                None,
                PublicationMode::PublishLatest,
            )
            .unwrap();
        let receipt: PublicationReceipt = fixture.admin(&commit);
        let registered: ProjectStatus = fixture.admin(&status_request);
        assert_eq!(
            Some(registered.capability.as_ref().unwrap().definition_revision),
            receipt.definition_revision
        );
        let directory = format!(
            "{}:/var/lib/spacesuit/runtime-controller/controller/publication-inputs/{}",
            fixture.controller_id(),
            &Digest::of_text(staged.publication_id.as_str()).as_str()[7..]
        );
        let object_path = format!(
            "{directory}/{}.object",
            &Digest::of_text(object.as_str()).as_str()[7..]
        );

        assert_success(&fixture.docker(&["restart", "--time", "1", fixture.controller_id()], None));
        // A bounded readiness check allows the actual process to reopen its socket.
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            let health = fixture.docker(
                &[
                    "exec",
                    fixture.controller_id(),
                    "/usr/local/bin/spacesuit-runtime-controller",
                    "health",
                ],
                None,
            );
            if health.process == (NativeProcessTermination::Exit { exit_code: 0 }) {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "fixture Controller did not reopen"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(fixture.admin::<PublicationReceipt>(&commit), receipt);
        assert_eq!(fixture.admin::<ProjectStatus>(&status_request), registered);
        let bytes = fixture.docker(&["cp", &object_path, "-"], None);
        assert_success(&bytes);
        let mut archive = tar::Archive::new(bytes.stdout.as_slice());
        let mut entries = archive.entries().unwrap();
        let mut entry = entries.next().unwrap().unwrap();
        assert_eq!(entry.header().mode().unwrap() & 0o777, 0o600);
        let mut actual = Vec::new();
        entry.read_to_end(&mut actual).unwrap();
        assert!(actual == payload, "copied publication bytes changed");
        assert!(entries.next().is_none());

        if cycle == 0 {
            for (user, command) in [("65532:65532", "admin"), ("0:0", "request")] {
                let denied = fixture.docker(
                    &[
                        "exec",
                        "-i",
                        "--user",
                        user,
                        fixture.controller_id(),
                        "/usr/local/bin/spacesuit-runtime-controller",
                        command,
                    ],
                    Some(serde_json::to_vec(&begin).unwrap()),
                );
                assert_eq!(
                    denied.process,
                    NativeProcessTermination::Exit { exit_code: 1 }
                );
            }
        }
        let unregister = UnregisterProjectRequest {
            contract_version: "5.0.0".into(),
            operation: UnregisterProjectOperation::Unregister,
            runtime_id: runtime.clone(),
            project_id: project.clone(),
            idempotency_key: Id::new(format!("fixture-unregister-{cycle}")).unwrap(),
        };
        let removed: ProjectUnregistrationReceipt = fixture.admin(&unregister);
        assert_eq!(
            fixture.admin::<ProjectUnregistrationReceipt>(&unregister),
            removed
        );
        assert!(
            fixture
                .admin::<ProjectStatus>(&status_request)
                .capability
                .is_none()
        );
        let absent = fixture.docker(&["cp", &directory, "-"], None);
        assert_eq!(
            absent.process,
            NativeProcessTermination::Exit { exit_code: 1 }
        );
        assert!(String::from_utf8_lossy(&absent.stderr).contains("Could not find"));
        assert_eq!(
            std::fs::read(source).unwrap(),
            fixture.installation_id.as_bytes()
        );
        assert!(!copied.exists());
    }
}

// TC-INT-HOST-CONTROL-001 I11: isolated engine metadata checks, not full launch.
#[test]
#[ignore = "requires SPACESUIT_WP024_FIXTURE with an exact local image and disposable canary"]
fn live_engine_inputs_preserve_sources_and_report_missing_inputs() {
    let mut fixture = Fixture::load();
    let target = DockerTarget::new(DockerProduct::DockerDesktop, &fixture.docker_context).unwrap();
    let mut provider = DockerFoundationProvider::new(target);
    fixture.engine_canary_source = provider
        .runtime_live_source(&fixture.engine_canary_source)
        .unwrap();
    let operation = Id::new("input-check").unwrap();
    let definition = fixture.definition();
    assert_eq!(
        provider.check_runtime_project_inputs(&definition, &operation),
        Ok(())
    );
    let mut missing_image = definition.clone();
    missing_image.image_identity =
        Digest::of_text(&format!("unavailable-{}", fixture.installation_id));
    assert_eq!(
        provider.check_runtime_project_inputs(&missing_image, &operation),
        Err(ProjectUnavailableReason::ImageUnavailable)
    );
    let mut missing_source = definition.clone();
    missing_source.live_bindings = vec![
        RuntimeLiveBinding::new(
            Id::new(&fixture.installation_id).unwrap(),
            Id::new(&fixture.installation_id).unwrap(),
            Id::new("missing").unwrap(),
            format!("{}-absent", fixture.engine_canary_source),
            "/workspace/missing".into(),
            TargetAccess::ReadOnly,
        )
        .unwrap(),
    ];
    assert_eq!(
        provider.check_runtime_project_inputs(&missing_source, &operation),
        Err(ProjectUnavailableReason::InputUnavailable)
    );
    assert_eq!(
        provider.check_runtime_project_inputs(&definition, &operation),
        Ok(())
    );
}

// TC-CON-HOST-CONTROL-003 C07: native capture uses the same selected-engine
// resolver as project registration, without changing the native live sources.
#[cfg(windows)]
#[test]
#[ignore = "requires SPACESUIT_WP024_FIXTURE and the selected local Windows engine"]
fn live_native_publication_resolves_bindings_without_changing_sources() {
    use spacesuit_core::{
        environment::Platform,
        projections::{compile_recorded_projection_manifest, prepare_projection_set},
        runtime_control::{PreparedProjectPublication, RuntimeControllerQuota},
    };
    let fixture = Fixture::load();
    let source = std::path::Path::new(&fixture.engine_canary_source);
    let original = std::fs::read(source).unwrap();
    assert_eq!(
        original,
        fixture.installation_id.as_bytes(),
        "only a synthetic canary may be used"
    );
    let configuration = ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&json!({
        "schema_version":"1", "project":{"name":fixture.installation_id}, "workspace":{"mode":"local-only"},
        "authentication":{"codex":{"file":fixture.engine_canary_source}},
        "mounts":{"read_only":[{"source":fixture.engine_canary_source,"target":"/workspace/readonly"}]}
    })).unwrap()).unwrap();
    let manifest = compile_recorded_projection_manifest(
        &configuration,
        Digest::of_text("fixture-plan"),
        configuration.configuration_digest(),
    )
    .unwrap();
    let prepared = prepare_projection_set(manifest, source.parent().unwrap()).unwrap();
    let original_bindings = prepared.mounts.clone();
    let mut captured = PreparedProjectPublication::capture(
        Id::new(&fixture.installation_id).unwrap(),
        &configuration,
        fixture.base_image.clone(),
        Platform::LinuxAmd64,
        RuntimeControllerQuota {
            max_environments: 2,
            max_running_environments: 2,
        },
        &prepared,
        None,
    )
    .unwrap();
    let mut provider = DockerFoundationProvider::new(
        DockerTarget::new(DockerProduct::DockerDesktop, &fixture.docker_context).unwrap(),
    );
    provider
        .resolve_runtime_live_sources(&mut captured)
        .unwrap();
    assert_eq!(captured.definition().live_bindings.len(), 2);
    for binding in &captured.definition().live_bindings {
        assert!(binding.source().starts_with("/run/desktop/mnt/host/"));
        assert_eq!(
            binding.access(),
            if binding.target().ends_with("/auth.json") {
                TargetAccess::ReadWrite
            } else {
                TargetAccess::ReadOnly
            }
        );
    }
    assert_eq!(
        provider.check_runtime_project_inputs(
            captured.definition(),
            &Id::new("native-capture-check").unwrap()
        ),
        Ok(())
    );
    assert_eq!(prepared.mounts, original_bindings);
    assert_eq!(std::fs::read(source).unwrap(), original);
}

// TC-SEC-HOST-CONTROL-001 S07: live qualification cannot target default/user state.
#[test]
fn live_fixture_requires_explicit_task_ownership_and_exact_image() {
    let id = "wp024-test-0123456789abcdef0123456789abcdef";
    let mut fixture = Fixture {
        installation_id: id.into(),
        docker_context: "default".into(),
        base_image: Digest::of_text("fixture-image"),
        engine_canary_source: format!("/tmp/{id}/canary"),
        controller: None,
    };
    assert!(fixture.validate().is_ok());
    fixture.installation_id = "local-runtime".into();
    assert!(fixture.validate().is_err());
    fixture.installation_id = id.into();
    fixture.engine_canary_source = "/user/auth.json".into();
    assert!(fixture.validate().is_err());
}
