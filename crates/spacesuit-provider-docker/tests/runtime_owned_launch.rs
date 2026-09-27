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
use serde::Deserialize;
use serde_json::json;
use spacesuit_core::{
    configuration::{ConfigurationDocument, Digest, TargetAccess},
    host_control::Id,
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
    };
    assert!(fixture.validate().is_ok());
    fixture.installation_id = "local-runtime".into();
    assert!(fixture.validate().is_err());
    fixture.installation_id = id.into();
    fixture.engine_canary_source = "/user/auth.json".into();
    assert!(fixture.validate().is_err());
}
