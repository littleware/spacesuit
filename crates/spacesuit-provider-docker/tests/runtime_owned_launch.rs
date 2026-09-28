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
//! The client-attachment case runs on the Docker host with native OpenSSH and
//! owns a disposable client-ssh directory beside the canary; it never imports
//! a connection into Desktop or modifies the user's SSH configuration.
//! Controller cases require controller: { container_id, image }.
//! Supply a fresh disposable Controller running this checkout's Linux binary,
//! with --runtime-id equal to installation_id and label
//! io.github.littleware.spacesuit.fixture=installation_id. Its only persistent mount
//! is an anonymous state volume; the fixture runner removes container and volume
//! by exact ID even if this test fails. Supply the engine socket and matching
//! host context/endpoint arguments. image is the exact cached Controller image.
//! Its runner must remove exact owner+creation-nonce workload resources and the
//! Controller/state volume even on failure; no Hub network is involved.
//! The isolation case also owns project <installation_id>-other; storage cases
//! own projects with -cc/-cv/-vc/-vv suffixes. Failure cleanup must include those
//! exact owner labels. The storage read probe is named <installation_id>-read,
//! carries the Controller's fixture label and is otherwise automatically removed.
//! Retained lifecycle also requires SPACESUIT_WP024_HOLD_DOCKER pointing to the
//! Linux executable built from tests/fixtures/held_docker.rs using rustc. It
//! holds the fixture's Docker stop command to test responsive socket handling;
//! the helper is never installed in a product image or a user runtime.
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

struct HeldDocker<'a> {
    fixture: &'a Fixture,
    operation: &'static str,
}

impl<'a> HeldDocker<'a> {
    fn install(fixture: &'a Fixture, operation: &'static str) -> Self {
        fixture.check_controller();
        let helper = std::env::var("SPACESUIT_WP024_HOLD_DOCKER")
            .expect("SPACESUIT_WP024_HOLD_DOCKER must name the compiled Linux test helper");
        assert!(std::path::Path::new(&helper).is_absolute());
        assert_success(&fixture.docker(
            &[
                "cp",
                &helper,
                &format!("{}:/tmp/wp024-held-docker", fixture.controller_id()),
            ],
            None,
        ));
        let held = Self { fixture, operation };
        assert_success(&held.action("install"));
        held
    }

    fn action(&self, action: &str) -> SupervisedProcessOutcome {
        self.fixture.docker(
            &[
                "exec",
                "--user",
                "0",
                self.fixture.controller_id(),
                "/tmp/wp024-held-docker",
                "--fixture",
                &self.fixture.installation_id,
                action,
                self.operation,
            ],
            None,
        )
    }

    fn wait_entered(&self) {
        let deadline = std::time::Instant::now()
            + Duration::from_secs(
                if matches!(self.operation, "primary-start" | "service-start" | "clone") {
                    180
                } else {
                    5
                },
            );
        loop {
            if self.action("entered").process == (NativeProcessTermination::Exit { exit_code: 0 }) {
                return;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "worker did not enter held Docker command"
            );
            std::thread::sleep(Duration::from_millis(25));
        }
    }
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
    fn native_command(&self, program: &str) -> NativeCommand {
        let mut command = NativeCommand::new(program).unwrap();
        for name in [
            "PATH",
            "PATHEXT",
            "SystemRoot",
            "WINDIR",
            "USERPROFILE",
            "HOME",
            "TEMP",
            "TMP",
            "ProgramData",
            "DOCKER_CONFIG",
        ] {
            if let Some(value) = std::env::var_os(name) {
                command = command.env(name, value);
            }
        }
        command
    }

    fn docker_command(&self, args: &[&str]) -> NativeCommand {
        self.native_command("docker")
            .args(["--context", &self.docker_context])
            .args(args.iter().copied())
    }

    fn docker(&self, args: &[&str], input: Option<Vec<u8>>) -> SupervisedProcessOutcome {
        let result = self
            .docker_command(args)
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
        self.controller_request("admin", request)
    }

    fn controller_request<T: serde::de::DeserializeOwned>(
        &self,
        command: &str,
        request: &impl serde::Serialize,
    ) -> T {
        let result = self.docker(
            &[
                "exec",
                "-i",
                self.controller_id(),
                "/usr/local/bin/spacesuit-runtime-controller",
                command,
            ],
            Some(serde_json::to_vec(request).unwrap()),
        );
        assert_success(&result);
        serde_json::from_slice(&result.stdout).expect("typed Controller response")
    }

    fn restart_controller(&self) {
        assert_success(&self.docker(&["restart", "--timeout", "1", self.controller_id()], None));
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            let health = self.docker(
                &[
                    "exec",
                    self.controller_id(),
                    "/usr/local/bin/spacesuit-runtime-controller",
                    "health",
                ],
                None,
            );
            if health.process == (NativeProcessTermination::Exit { exit_code: 0 }) {
                return;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "Controller did not reopen"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn backend_state(&self) -> serde_json::Value {
        let file = format!(
            "{}:/var/lib/spacesuit/runtime-controller/docker/docker-runtime-state.json",
            self.controller_id()
        );
        let state = self.docker(&["cp", &file, "-"], None);
        assert_success(&state);
        let mut archive = tar::Archive::new(state.stdout.as_slice());
        let mut bytes = Vec::new();
        archive
            .entries()
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .read_to_end(&mut bytes)
            .unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    fn publish(
        &self,
        captured: &spacesuit_core::runtime_control::PreparedProjectPublication,
    ) -> spacesuit_core::runtime_control::PublicationReceipt {
        use spacesuit_core::runtime_control::{PublicationMode, PublicationReceipt};
        let project = captured.definition().project_id.as_str();
        let staged: PublicationReceipt = self.admin(
            &captured
                .begin_request(Id::new(format!("begin-{project}")).unwrap(), None)
                .unwrap(),
        );
        captured
            .write_chunks(&staged, |chunk| Ok(self.admin(&chunk)))
            .unwrap();
        self.admin(
            &captured
                .commit_request(
                    &staged,
                    Id::new(format!("publish-{project}")).unwrap(),
                    None,
                    PublicationMode::PublishLatest,
                )
                .unwrap(),
        )
    }

    fn launch_ready(
        &self,
        project: &str,
        revision: u64,
        key: &str,
    ) -> spacesuit_provider_docker::DockerResourceSet {
        use spacesuit_core::runtime_control::RuntimeLaunchStage;
        use spacesuit_provider_docker::DockerControllerAdminResponse;
        let DockerControllerAdminResponse::RuntimeLaunch { receipt: admitted } = self.admin(&json!({"kind":"launch-runtime", "request":{
            "contractVersion":"5.0.0", "operation":"create-runtime-environment", "runtimeId":self.installation_id,
            "projectId":project, "definitionRevision":revision, "idempotencyKey":key
        }})) else { panic!("expected launch admission") };
        let deadline = std::time::Instant::now() + Duration::from_secs(180);
        loop {
            let DockerControllerAdminResponse::RuntimeLaunch { receipt } = self.admin(&json!({"kind":"runtime-launch-status", "request":{
                "contractVersion":"5.0.0", "operation":"observe-operation", "runtimeId":self.installation_id,
                "projectId":project, "operationId":admitted.operation_id,"idempotencyKey":format!("observe-{key}")
            }})) else { panic!("expected launch status") };
            receipt.validate_for_session(false).unwrap();
            assert!(
                receipt.reason.is_none(),
                "launch failed: {:?}",
                receipt.reason
            );
            if receipt.stage == RuntimeLaunchStage::Completed {
                return serde_json::from_value(self.backend_state()["environments"][receipt.environment_id.as_str()]["resources"].clone()).unwrap();
            }
            assert!(
                std::time::Instant::now() < deadline,
                "launch did not finish"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn app_requests(
        &self,
        resources: &spacesuit_provider_docker::DockerResourceSet,
        requests: &[(&str, serde_json::Value)],
    ) -> Vec<serde_json::Value> {
        use spacesuit_core::backend::{Provider, ProviderRequest};
        use spacesuit_provider_docker::{
            AppServerRequest, DockerEnvironmentReadinessRegistration, DockerFoundationRequest,
            DockerFoundationResponse, app_server_requests,
        };
        let readiness: DockerEnvironmentReadinessRegistration = serde_json::from_value(
            self.backend_state()["environments"][resources.environment_id.as_str()]["readiness"]
                .clone(),
        )
        .unwrap();
        let mut provider = DockerFoundationProvider::new(
            DockerTarget::new(DockerProduct::DockerDesktop, &self.docker_context).unwrap(),
        );
        let response = provider
            .invoke(ProviderRequest {
                operation_id: Id::new("fixture-inspect").unwrap(),
                idempotency_key: Id::new("fixture-inspect-key").unwrap(),
                intent_digest: Digest::of_text("fixture-inspect"),
                payload: DockerFoundationRequest::InspectAppServer(
                    AppServerRequest::new(
                        resources.clone(),
                        readiness.app_server_instance_id,
                        readiness.app_server_process_generation,
                        readiness.app_server_runtime_digest,
                    )
                    .unwrap(),
                ),
            })
            .unwrap();
        let DockerFoundationResponse::AppServer(process) = response.payload else {
            panic!("expected app-server")
        };
        assert!(process.running);
        app_server_requests(&mut provider, resources, &process, requests).unwrap()
    }
}

fn assert_success(result: &SupervisedProcessOutcome) {
    assert_eq!(
        result.process,
        NativeProcessTermination::Exit { exit_code: 0 },
        "fixture command failed: {}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GitFixture {
    container: String,
    host: String,
    commits: [String; 2],
}

fn publish_git_projects(fixture: &Fixture) -> (GitFixture, Vec<(String, u64)>) {
    use spacesuit_core::{
        environment::Platform,
        projections::{compile_recorded_projection_manifest, prepare_projection_set},
        runtime_control::{PreparedProjectPublication, RuntimeControllerQuota},
    };
    let root = std::path::Path::new(&fixture.engine_canary_source)
        .parent()
        .unwrap();
    let git: GitFixture =
        serde_json::from_slice(&std::fs::read(root.join("git.json")).unwrap()).unwrap();
    let server = fixture.docker(
        &[
            "inspect",
            "--format",
            "{{index .Config.Labels \"io.github.littleware.spacesuit.fixture\"}}",
            &git.container,
        ],
        None,
    );
    assert_success(&server);
    assert_eq!(
        String::from_utf8(server.stdout).unwrap().trim(),
        fixture.installation_id
    );
    let copied = root.join("git-copy");
    std::fs::write(&copied, b"captured-git-launch-input").unwrap();
    let mut projects = Vec::new();
    for (index, repo) in ["a", "b"].iter().enumerate() {
        let project = if index == 0 {
            fixture.installation_id.clone()
        } else {
            format!("{}-other", fixture.installation_id)
        };
        let configuration = ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&json!({
            "schema_version":"1", "project":{"name":project},
            "workspace":{"mode":"remote","repository":{"url":format!("ssh://developer@{}:2222/tmp/wp024-git/repo-{repo}",git.host),"ref":"branch:work"}},
            "storage":{"workspace":if index == 0 {"container"} else {"volume"},"codex_home":"container"},
            "authentication":{"hosts":{(git.host.clone()):{"private_key_file":root.join("git-key"),"known_hosts_file":root.join("known_hosts")}}},
            "seed":{"files":[{"source":"git-copy","target":"/workspace/published"}]}
        })).unwrap()).unwrap();
        let prepared = prepare_projection_set(
            compile_recorded_projection_manifest(
                &configuration,
                Digest::of_text("git-fixture-plan"),
                configuration.configuration_digest(),
            )
            .unwrap(),
            root,
        )
        .unwrap();
        let captured = PreparedProjectPublication::capture(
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
        projects.push((
            project,
            fixture.publish(&captured).definition_revision.unwrap(),
        ));
    }
    for name in ["git-copy", "git-key", "known_hosts"] {
        std::fs::remove_file(root.join(name)).unwrap();
    }
    (git, projects)
}

// I01/I03: two synthetic SSH repositories, copied sources absent, and loss of
// the real start response before the owner can checkpoint resource handles.
// git.json describes the fixture-labelled bridge-only SSH server; keys are
// disposable files git-key/known_hosts beside the descriptor. No host ports.
#[test]
#[ignore = "requires a disposable Controller, synthetic Git server and held-Docker helper"]
fn live_controller_git_launch_recovers_started_compute_without_resetting_work() {
    use spacesuit_core::runtime_control::RuntimeLaunchStage;
    use spacesuit_provider_docker::{DockerControllerAdminResponse, DockerResourceSet};
    let fixture = Fixture::load();
    fixture.check_controller();
    let (git, projects) = publish_git_projects(&fixture);
    for (index, (project, revision)) in projects.iter().enumerate() {
        let held = HeldDocker::install(&fixture, "primary-start");
        let DockerControllerAdminResponse::RuntimeLaunch {receipt: admitted} = fixture.admin(&json!({"kind":"launch-runtime","request":{
            "contractVersion":"5.0.0","operation":"create-runtime-environment","runtimeId":fixture.installation_id,
            "projectId":project,"definitionRevision":revision,"idempotencyKey":format!("git-create-{index}")
        }})) else {panic!("expected Git launch admission")};
        held.wait_entered();
        let primary = fixture.docker(
            &[
                "ps",
                "--no-trunc",
                "--filter",
                &format!("label=dev.spacesuit.owner={project}"),
                "--filter",
                &format!(
                    "label=dev.spacesuit.environment={}",
                    admitted.environment_id
                ),
                "--filter",
                "label=dev.spacesuit.resource-kind=primary-container",
                "--format",
                "{{.ID}}",
            ],
            None,
        );
        assert_success(&primary);
        let primary = String::from_utf8(primary.stdout).unwrap().trim().to_owned();
        assert_eq!(primary.len(), 64);
        let head = fixture.docker(
            &[
                "exec",
                "--user",
                "developer",
                &primary,
                "git",
                "-C",
                "/workspace",
                "rev-parse",
                "HEAD",
            ],
            None,
        );
        assert_success(&head);
        assert_eq!(
            String::from_utf8(head.stdout).unwrap().trim(),
            git.commits[index]
        );
        // Kill only the disposable Controller while its Docker reply is held.
        assert_success(&fixture.docker(&["kill", fixture.controller_id()], None));
        assert_success(&fixture.docker(&["exec","--user","developer",&primary,"/bin/sh","-c",
            "cd /workspace && printf 'retained-edit' > selected && printf 'untracked-work' > untracked"],None));
        assert_success(&fixture.docker(&["start", fixture.controller_id()], None));
        assert_success(&held.action("release"));
        let deadline = std::time::Instant::now() + Duration::from_secs(90);
        let completed = loop {
            let DockerControllerAdminResponse::RuntimeLaunch {receipt} = fixture.admin(&json!({"kind":"runtime-launch-status","request":{
                "contractVersion":"5.0.0","operation":"observe-operation","runtimeId":fixture.installation_id,
                "projectId":project,"operationId":admitted.operation_id,"idempotencyKey":format!("git-status-{index}")
            }})) else {panic!("expected Git launch status")};
            assert!(
                receipt.reason.is_none(),
                "recovered Git launch failed: {:?}",
                receipt.reason
            );
            if receipt.stage == RuntimeLaunchStage::Completed {
                break receipt;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "Git recovery did not finish"
            );
            std::thread::sleep(Duration::from_millis(100));
        };
        assert_success(&held.action("restore"));
        assert_eq!(completed.environment_id, admitted.environment_id);
        let resources: DockerResourceSet = serde_json::from_value(
            fixture.backend_state()["environments"][completed.environment_id.as_str()]["resources"]
                .clone(),
        )
        .unwrap();
        assert_eq!(
            resources.compute_instance_id.as_ref().unwrap().as_str(),
            primary
        );
        for (path, bytes) in [
            ("selected", b"retained-edit".as_slice()),
            ("untracked", b"untracked-work".as_slice()),
            ("published", b"captured-git-launch-input".as_slice()),
        ] {
            let read = fixture.docker(
                &["exec", &primary, "cat", &format!("/workspace/{path}")],
                None,
            );
            assert_success(&read);
            assert_eq!(read.stdout, bytes);
        }
        let projects = fixture.app_requests(
            &resources,
            &[("project/list", json!({"limit":100,"cursor":null}))],
        );
        assert_eq!(
            projects[0]["data"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|p| p["roots"]
                    .as_array()
                    .is_some_and(|r| r.iter().any(|r| r["path"] == "/workspace")))
                .count(),
            1
        );
        delete_registered_environment(&fixture, &resources);
    }
    assert_eq!(
        std::fs::read(&fixture.engine_canary_source).unwrap(),
        fixture.installation_id.as_bytes()
    );
}

// I03: a real clone has initialized .git but cannot finish while the synthetic
// SSH server holds upload-pack. Kill the Controller at that observed boundary.
#[test]
#[ignore = "requires a disposable Controller, synthetic Git server and held-Docker helper"]
fn live_controller_interrupted_clone_recovers_only_unpublished_staging() {
    use spacesuit_core::runtime_control::RuntimeLaunchStage;
    use spacesuit_provider_docker::{DockerControllerAdminResponse, DockerResourceSet};
    let fixture = Fixture::load();
    fixture.check_controller();
    let (git, projects) = publish_git_projects(&fixture);
    // The server is already checked against this fixture's exact label. Its
    // only admitted commands name these two disposable repositories.
    assert_success(
        &fixture.docker(
            &["exec", "-i", "--user", "0", &git.container, "/bin/sh"],
            Some(
                br#"set -eu
cat > /tmp/wp024-git/pause-upload <<'SCRIPT'
set -eu
case "$SSH_ORIGINAL_COMMAND" in
  "git-upload-pack '/tmp/wp024-git/repo-a'"|"git-upload-pack '/tmp/wp024-git/repo-b'") ;;
  *) exit 1 ;;
esac
count=0
while [ -e /tmp/wp024-git/hold-upload ]; do
  touch /tmp/wp024-git/upload-waiting
  count=$((count + 1))
  [ "$count" -lt 200 ] || exit 1
  sleep 0.1
done
exec /bin/sh -c "$SSH_ORIGINAL_COMMAND"
SCRIPT
printf '\nForceCommand /bin/sh /tmp/wp024-git/pause-upload\n' >> /tmp/wp024-git/sshd_config
kill -HUP "$(cat /tmp/wp024-git/sshd.pid)"
"#
                .to_vec(),
            ),
        ),
    );
    for (index, (project, revision)) in projects.iter().enumerate() {
        let held = HeldDocker::install(&fixture, "clone");
        let DockerControllerAdminResponse::RuntimeLaunch { receipt: admitted } = fixture.admin(&json!({"kind":"launch-runtime","request":{
            "contractVersion":"5.0.0", "operation":"create-runtime-environment", "runtimeId":fixture.installation_id,
            "projectId":project, "definitionRevision":revision, "idempotencyKey":format!("interrupted-clone-{index}")
        }})) else {panic!("expected interrupted clone admission")};
        held.wait_entered();
        let helper = fixture.docker(
            &[
                "ps",
                "--no-trunc",
                "--filter",
                &format!("label=dev.spacesuit.owner={project}"),
                "--filter",
                &format!(
                    "label=dev.spacesuit.environment={}",
                    admitted.environment_id
                ),
                "--filter",
                "label=dev.spacesuit.resource-kind=workspace-initializer",
                "--format",
                "{{.ID}}",
            ],
            None,
        );
        assert_success(&helper);
        let helper = String::from_utf8(helper.stdout).unwrap().trim().to_owned();
        assert_eq!(helper.len(), 64);
        assert_success(&fixture.docker(
            &[
                "exec",
                &git.container,
                "touch",
                "/tmp/wp024-git/hold-upload",
            ],
            None,
        ));
        assert_success(&held.action("release"));
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            let waiting = fixture.docker(
                &[
                    "exec",
                    &git.container,
                    "test",
                    "-f",
                    "/tmp/wp024-git/upload-waiting",
                ],
                None,
            );
            if waiting.process == (NativeProcessTermination::Exit { exit_code: 0 }) {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "clone did not reach the held Git server"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_success(&fixture.docker(&["exec", &helper, "test", "-d", "/workspace/.git"], None));
        let incomplete = fixture.docker(
            &[
                "exec",
                "--user",
                "developer",
                &helper,
                "git",
                "-C",
                "/workspace",
                "rev-parse",
                "--verify",
                "HEAD",
            ],
            None,
        );
        assert_eq!(
            incomplete.process,
            NativeProcessTermination::Exit { exit_code: 128 }
        );
        let primary = fixture.docker(
            &[
                "ps",
                "--all",
                "--filter",
                &format!("label=dev.spacesuit.owner={project}"),
                "--filter",
                "label=dev.spacesuit.resource-kind=primary-container",
                "--format",
                "{{.ID}}",
            ],
            None,
        );
        assert_success(&primary);
        assert!(
            primary.stdout.is_empty(),
            "incomplete acquisition must not publish compute"
        );
        assert_success(&fixture.docker(&["kill", fixture.controller_id()], None));
        assert_success(&fixture.docker(
            &[
                "exec",
                &git.container,
                "rm",
                "/tmp/wp024-git/hold-upload",
                "/tmp/wp024-git/upload-waiting",
            ],
            None,
        ));
        assert_success(&fixture.docker(&["start", fixture.controller_id()], None));
        let deadline = std::time::Instant::now() + Duration::from_secs(120);
        let completed = loop {
            let DockerControllerAdminResponse::RuntimeLaunch { receipt } = fixture.admin(&json!({"kind":"runtime-launch-status","request":{
                "contractVersion":"5.0.0", "operation":"observe-operation", "runtimeId":fixture.installation_id,
                "projectId":project, "operationId":admitted.operation_id, "idempotencyKey":format!("clone-recovery-status-{index}")
            }})) else {panic!("expected clone recovery status")};
            assert!(
                receipt.reason.is_none(),
                "clone recovery failed: {:?}",
                receipt.reason
            );
            if receipt.stage == RuntimeLaunchStage::Completed {
                break receipt;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "clone recovery did not complete"
            );
            std::thread::sleep(Duration::from_millis(100));
        };
        assert_success(&held.action("restore"));
        assert_eq!(completed.environment_id, admitted.environment_id);
        assert_eq!(completed.operation_id, admitted.operation_id);
        assert_eq!(completed.attempt, 1);
        let resources: DockerResourceSet = serde_json::from_value(
            fixture.backend_state()["environments"][completed.environment_id.as_str()]["resources"]
                .clone(),
        )
        .unwrap();
        let primary = resources.compute_instance_id.as_ref().unwrap().as_str();
        let head = fixture.docker(
            &[
                "exec",
                "--user",
                "developer",
                primary,
                "git",
                "-C",
                "/workspace",
                "rev-parse",
                "HEAD",
            ],
            None,
        );
        assert_success(&head);
        assert_eq!(
            String::from_utf8(head.stdout).unwrap().trim(),
            git.commits[index]
        );
        let saved = fixture.docker(&["exec", primary, "cat", "/workspace/published"], None);
        assert_success(&saved);
        assert_eq!(saved.stdout, b"captured-git-launch-input");
        let projects = fixture.app_requests(
            &resources,
            &[("project/list", json!({"limit":100,"cursor":null}))],
        );
        assert!(projects[0]["data"].as_array().unwrap().iter().any(|p| {
            p["roots"]
                .as_array()
                .is_some_and(|r| r.iter().any(|r| r["path"] == "/workspace"))
        }));
        let removed = fixture.docker(&["inspect", &helper], None);
        assert_eq!(
            removed.process,
            NativeProcessTermination::Exit { exit_code: 1 }
        );
        delete_registered_environment(&fixture, &resources);
    }
}

// I04/I05: hold the acquisition command after workspace allocation. Cancellation
// fences the next provider effect; the current call may finish with stopped
// compute. Another real app-server remains usable throughout, without a model turn.
#[test]
#[ignore = "requires a disposable Controller, synthetic Git server and held-Docker helper"]
fn live_controller_cancel_during_git_acquisition_retains_work_and_client_access() {
    use spacesuit_core::runtime_control::{
        ProjectStatus, RuntimeControllerControlRequest, RuntimeControllerControlResponse,
        RuntimeLaunchDisposition, RuntimeLaunchReason, RuntimeLaunchStage,
    };
    use spacesuit_provider_docker::{DockerControllerAdminResponse, DockerResourceSet};
    let fixture = Fixture::load();
    fixture.check_controller();
    let (_, projects) = publish_git_projects(&fixture);
    let (project, revision) = &projects[0];
    let neighbor = fixture.launch_ready(&projects[1].0, projects[1].1, "neighbor-create");
    let started = fixture.app_requests(
        &neighbor,
        &[(
            "thread/start",
            json!({
                "cwd":"/workspace", "approvalPolicy":"never",
                "permissions":":danger-full-access", "ephemeral":false
            }),
        )],
    );
    let thread = started[0]["thread"]["id"].as_str().unwrap();
    let read_neighbor = || {
        let read = fixture.app_requests(
            &neighbor,
            &[(
                "thread/read",
                json!({
                    "threadId":thread, "includeTurns":false
                }),
            )],
        );
        assert_eq!(read[0]["thread"]["id"], thread);
    };
    let mut held = HeldDocker::install(&fixture, "inspect");
    held.wait_entered();
    let DockerControllerAdminResponse::RuntimeLaunch { receipt: admitted } = fixture.admin(&json!({"kind":"launch-runtime","request":{
        "contractVersion":"5.0.0", "operation":"create-runtime-environment", "runtimeId":fixture.installation_id,
        "projectId":project, "definitionRevision":revision, "idempotencyKey":"cancelled-git-create"
    }})) else { panic!("expected acquisition admission") };
    // Admit while background inspection owns the worker. After it finishes,
    // queued launch must run without another socket request waking the owner.
    assert_success(&held.action("hold-clone"));
    assert_success(&held.action("step"));
    held.operation = "clone";
    held.wait_entered();
    let status = json!({"kind":"runtime-launch-status","request":{
        "contractVersion":"5.0.0", "operation":"observe-operation", "runtimeId":fixture.installation_id,
        "projectId":project, "operationId":admitted.operation_id, "idempotencyKey":"cancelled-git-status"
    }});
    let start = std::time::Instant::now();
    let health: RuntimeControllerControlResponse =
        fixture.controller_request("request", &RuntimeControllerControlRequest::Health);
    assert!(matches!(
        health,
        RuntimeControllerControlResponse::Healthy { .. }
    ));
    assert!(start.elapsed() < Duration::from_secs(2));
    let start = std::time::Instant::now();
    let _: ProjectStatus = fixture.admin(&json!({
        "contractVersion":"5.0.0", "operation":"project-status", "runtimeId":fixture.installation_id,
        "projectId":project, "idempotencyKey":"project-status-during-clone"
    }));
    assert!(start.elapsed() < Duration::from_secs(2));
    let start = std::time::Instant::now();
    let DockerControllerAdminResponse::RuntimeLaunch { receipt: acquiring } =
        fixture.admin(&status)
    else {
        panic!("expected acquisition status")
    };
    assert!(start.elapsed() < Duration::from_secs(2));
    assert_eq!(acquiring.stage, RuntimeLaunchStage::InputsReady);
    let cancellation = json!({"kind":"cancel-runtime-launch","request":{
        "contractVersion":"5.0.0", "operation":"cancel-runtime-environment", "runtimeId":fixture.installation_id,
        "projectId":project, "operationId":admitted.operation_id, "idempotencyKey":"cancel-git"
    }});
    let start = std::time::Instant::now();
    let DockerControllerAdminResponse::RuntimeLaunch { receipt: accepted } =
        fixture.admin(&cancellation)
    else {
        panic!("expected cancellation acknowledgement")
    };
    assert!(start.elapsed() < Duration::from_secs(2));
    assert!(accepted.cancellation_requested);
    read_neighbor();
    assert_success(&held.action("release"));
    let deadline = std::time::Instant::now() + Duration::from_secs(90);
    let settled = loop {
        let DockerControllerAdminResponse::RuntimeLaunch { receipt } = fixture.admin(&status)
        else {
            panic!("expected cancellation status")
        };
        if receipt.reason == Some(RuntimeLaunchReason::Uncertain) {
            break receipt;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "cancellation did not settle: {:?}",
            receipt.reason
        );
        std::thread::sleep(Duration::from_millis(100));
    };
    assert_eq!(settled.stage, RuntimeLaunchStage::Uncertain);
    assert_eq!(settled.disposition, RuntimeLaunchDisposition::Uncertain);
    assert!(settled.cancellation_requested);
    assert!(settled.retryable);
    assert_success(&held.action("restore"));
    let primary = fixture.docker(
        &[
            "ps",
            "--all",
            "--no-trunc",
            "--filter",
            &format!("label=dev.spacesuit.owner={project}"),
            "--filter",
            &format!(
                "label=dev.spacesuit.environment={}",
                admitted.environment_id
            ),
            "--filter",
            "label=dev.spacesuit.resource-kind=primary-container",
            "--format",
            "{{.ID}}",
        ],
        None,
    );
    assert_success(&primary);
    let primary = String::from_utf8(primary.stdout).unwrap().trim().to_owned();
    assert_eq!(primary.len(), 64, "expected exactly one retained primary");
    let running = fixture.docker(
        &["inspect", "--format", "{{.State.Running}}", &primary],
        None,
    );
    assert_success(&running);
    assert_eq!(
        running.stdout, b"false\n",
        "cancel must fence the subsequent start"
    );
    // Even work saved into stopped compute must survive explicit retry.
    assert_success(&fixture.docker(
        &[
            "cp",
            &fixture.engine_canary_source,
            &format!("{primary}:/workspace/saved-after-cancel"),
        ],
        None,
    ));
    fixture.restart_controller();
    let DockerControllerAdminResponse::RuntimeLaunch { receipt: reopened } = fixture.admin(&status)
    else {
        panic!("expected reopened cancellation")
    };
    assert_eq!(reopened, settled);
    read_neighbor();
    let retry = json!({"kind":"retry-runtime-launch","request":{
        "contractVersion":"5.0.0", "operation":"retry-runtime-environment", "runtimeId":fixture.installation_id,
        "projectId":project, "operationId":admitted.operation_id, "idempotencyKey":"retry-cancelled-git"
    }});
    let DockerControllerAdminResponse::RuntimeLaunch { receipt: accepted } = fixture.admin(&retry)
    else {
        panic!("expected acquisition retry")
    };
    assert_eq!(accepted.attempt, 2);
    assert_eq!(accepted.environment_id, admitted.environment_id);
    assert_eq!(accepted.operation_id, admitted.operation_id);
    let deadline = std::time::Instant::now() + Duration::from_secs(90);
    let completed = loop {
        let DockerControllerAdminResponse::RuntimeLaunch { receipt } = fixture.admin(&status)
        else {
            panic!("expected retry status")
        };
        assert!(
            receipt.reason.is_none(),
            "acquisition retry failed: {:?}",
            receipt.reason
        );
        if receipt.stage == RuntimeLaunchStage::Completed {
            break receipt;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "acquisition retry did not finish"
        );
        std::thread::sleep(Duration::from_millis(100));
    };
    let resources: DockerResourceSet = serde_json::from_value(
        fixture.backend_state()["environments"][completed.environment_id.as_str()]["resources"]
            .clone(),
    )
    .unwrap();
    assert_eq!(
        resources.compute_instance_id.as_ref().unwrap().as_str(),
        primary
    );
    let saved = fixture.docker(
        &["exec", &primary, "cat", "/workspace/saved-after-cancel"],
        None,
    );
    assert_success(&saved);
    assert_eq!(saved.stdout, fixture.installation_id.as_bytes());
    read_neighbor();
    delete_registered_environment(&fixture, &resources);
    read_neighbor();
    delete_registered_environment(&fixture, &neighbor);
}

// TC-INT-HOST-CONTROL-001 I01/I02: the real Controller worker launches from
// retained inputs with no Hub/native worker, and registers the official project.
#[test]
#[ignore = "requires a fresh socket-mounted task-owned Controller in SPACESUIT_WP024_FIXTURE"]
fn live_controller_native_launch_consumes_retained_inputs_without_hub() {
    verify_controller_native_launch(LiveLaunch::Ready);
}

// I02: the two lifecycle owners consume one captured project and realize the
// same policy/data/services. Only allocated identity and transport facts differ.
#[test]
#[ignore = "requires a fresh socket-mounted task-owned Controller in SPACESUIT_WP024_FIXTURE"]
fn live_launch_placements_realize_the_same_prepared_project() {
    use spacesuit_core::{
        backend::{Provider, ProviderRequest, invoke_recorded_operation},
        environment::{EnvironmentInstanceId, Platform, prepare_environment_instance},
        host_control::{HostControlError, Journal},
        operations::{
            ContractRecordReference, DestructiveOperation, DestructivePreview, DurabilityScope,
            LifecycleState, OperationScope,
        },
        projections::{compile_projection_manifest, prepare_projection_set},
        runtime_control::{PreparedProjectPublication, RuntimeControllerQuota},
    };
    use spacesuit_provider_docker::{
        ContainerImage, DockerCleanupOperation, DockerFoundationRequest, DockerFoundationResponse,
        DockerLaunchCompute, DockerLaunchContent, EnsureWorkspaceRequest,
        accept_foundation_response, backend_observations, compile_launch_plan,
        configure_launch_workspace, configured_runtime_security, docker_environment_state,
        inspect_codex_for_launch, prepare_launch_workspace, projection_sources_digest,
        realize_launch_services, realize_launch_workspace,
    };
    let fixture = Fixture::load();
    fixture.check_controller();
    let root = std::path::Path::new(&fixture.engine_canary_source)
        .parent()
        .unwrap();
    let source = root.join("launch-copy");
    std::fs::write(&source, b"same-prepared-content").unwrap();
    let configuration = ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&json!({
        "schema_version":"1", "project":{"name":fixture.installation_id},
        "workspace":{"mode":"local-only"},
        "storage":{"workspace":"volume","codex_home":"volume"},
        "seed":{"files":[{"source":"launch-copy","target":"/workspace/canary","permissions":"0640"}]}
    })).unwrap()).unwrap();
    let target = DockerTarget::new(DockerProduct::DockerDesktop, &fixture.docker_context).unwrap();
    let mut provider = DockerFoundationProvider::new(target.clone());
    let response = provider
        .invoke(ProviderRequest {
            operation_id: Id::new("compare-discovery").unwrap(),
            idempotency_key: Id::new("compare-discovery-key").unwrap(),
            intent_digest: target.fingerprint().clone(),
            payload: DockerFoundationRequest::Discover,
        })
        .unwrap();
    let DockerFoundationResponse::Discovery(discovery) =
        accept_foundation_response(response).unwrap().payload
    else {
        panic!("expected backend discovery")
    };
    let now = jiff::Timestamp::now();
    let backend = backend_observations(
        &configuration,
        &discovery,
        &now.to_string(),
        &(now + jiff::SignedDuration::from_mins(5)).to_string(),
    )
    .unwrap();
    let plan = compile_launch_plan(&configuration, &backend, &[], &now.to_string()).unwrap();
    let prepared = prepare_projection_set(
        compile_projection_manifest(&configuration, &plan).unwrap(),
        root,
    )
    .unwrap();
    let captured = PreparedProjectPublication::capture(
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
    // The Controller restores this definition and uses this same plan compiler.
    // Use identical observation facts here so only publication semantics are compared.
    let restored = captured
        .definition()
        .configuration
        .clone()
        .into_document()
        .unwrap();
    let restored_plan = compile_launch_plan(
        &restored,
        &backend,
        &captured.definition().git_context_resolutions,
        &now.to_string(),
    )
    .unwrap();
    fn normalize_source_identity(value: &mut serde_json::Value, identity: &Digest) {
        match value {
            serde_json::Value::String(text) if text == identity.as_str() => {
                *text = "source-configuration".into();
            }
            serde_json::Value::Array(values) => {
                for value in values {
                    normalize_source_identity(value, identity);
                }
            }
            serde_json::Value::Object(values) => {
                for value in values.values_mut() {
                    normalize_source_identity(value, identity);
                }
            }
            _ => (),
        }
    }
    let normalized_plan = |plan: &spacesuit_core::configuration::ResolvedPlan,
                           configuration: &ConfigurationDocument| {
        let mut value = serde_json::to_value(plan).unwrap();
        // Authored YAML and normalized runtime policy have different source
        // identities. Preserve every authority, parameter, claim and component;
        // normalize only that provenance identity and the IDs derived from it.
        normalize_source_identity(&mut value, configuration.configuration_digest());
        value["planId"] = json!("derived-plan");
        value["fingerprint"] = json!("derived-plan");
        value
    };
    assert!(
        normalized_plan(&plan, &configuration) == normalized_plan(&restored_plan, &restored),
        "normalized lifecycle plans differ"
    );
    let publication = fixture.publish(&captured);
    std::fs::remove_file(&source).unwrap();
    let controlled = fixture.launch_ready(
        configuration.project_id(),
        publication.definition_revision.unwrap(),
        "compare-controller",
    );
    let instance = EnvironmentInstanceId::default();
    let environment = prepare_environment_instance(&configuration, &plan, &instance).unwrap();
    let workspace = prepare_launch_workspace(&configuration, &plan, None).unwrap();
    let source_digest = projection_sources_digest(&configuration, &prepared).unwrap();
    let request = configure_launch_workspace(
        EnsureWorkspaceRequest::new(
            Id::new(configuration.project_id()).unwrap(),
            Id::new(environment.environment_id()).unwrap(),
            Id::new("compare-local").unwrap(),
            ContainerImage::new(fixture.base_image.as_str()).unwrap(),
            environment.runtime_user(),
            workspace,
        )
        .unwrap()
        .with_projections(prepared.mounts, prepared.environment)
        .unwrap(),
        &configuration,
        &environment,
        &target,
        configured_runtime_security(&configuration, &target).unwrap(),
        None,
        None,
    )
    .unwrap();
    let journal_path = root.join("compare-local.jsonl");
    let mut journal = Journal::open(&journal_path).unwrap();
    let mut clock = || jiff::Timestamp::now().to_string();
    let mut identity = |step: &str, sequence: usize| Id::new(format!("local-{step}-{sequence}"));
    let mut committed = None;
    let launched = realize_launch_workspace::<HostControlError>(
        &mut provider,
        &mut journal,
        DockerLaunchCompute::Unrestricted {
            request: Box::new(request),
            intent_digest: plan.fingerprint().clone(),
            workspace_checkpoint: None,
        },
        None,
        DockerLaunchContent {
            configuration_digest: configuration.configuration_digest().clone(),
            source_digest,
            files: prepared.files,
            context: prepared.context_injection,
            requirements: prepared.managed_codex_requirements,
        },
        |resources| {
            committed = Some(resources.clone());
            Ok(())
        },
        |_, _, _| panic!("fresh launch cannot replace a prior service"),
        &mut identity,
        &mut clock,
    )
    .unwrap();
    let local = launched.resources;
    assert_eq!(committed.as_ref(), Some(&local));
    let runtime = inspect_codex_for_launch(&mut provider, &local).unwrap();
    let local_process = realize_launch_services::<HostControlError>(
        &mut provider,
        &mut journal,
        &local,
        &runtime.runtime_digest,
        None,
        configuration.project_id(),
        || Ok(()),
        &mut identity,
        &mut clock,
    )
    .unwrap();
    assert!(local_process.running);
    let mut controlled_runtime = inspect_codex_for_launch(&mut provider, &controlled).unwrap();
    assert_ne!(
        runtime.primary_container_id,
        controlled_runtime.primary_container_id
    );
    controlled_runtime.primary_container_id = runtime.primary_container_id.clone();
    assert_eq!(runtime, controlled_runtime);
    let controlled_process = provider
        .discover_app_server(
            &controlled,
            &Id::new(format!("app-server-{}", controlled.environment_id)).unwrap(),
            &runtime.runtime_digest,
        )
        .unwrap()
        .expect("Controller service is running");
    let normalized = |resources: &spacesuit_provider_docker::DockerResourceSet| {
        let mut value = serde_json::to_value(resources).unwrap();
        // Retain presence/absence of each storage and network resource. These
        // fields hold allocated identities or their ownership evidence only.
        for field in [
            "environmentId",
            "environmentInstanceId",
            "workspaceId",
            "creationNonce",
            "volumeName",
            "codexSessionVolumeName",
            "containerName",
            "computeInstanceId",
            "volumeOwnership",
            "codexSessionVolumeOwnership",
            "containerOwnership",
            "networkName",
            "networkOwnership",
        ] {
            if let Some(value) = value.get_mut(field) {
                *value = json!("allocated");
            }
        }
        value
    };
    assert_eq!(normalized(&local), normalized(&controlled));
    for (resources, process) in [(&local, &local_process), (&controlled, &controlled_process)] {
        assert!(
            provider
                .projection_files_match(resources, &launched.files)
                .unwrap()
        );
        let container = resources.container_ownership.resource_id.as_str();
        let image = fixture.docker(&["inspect", container, "--format", "{{.Image}}"], None);
        assert_success(&image);
        assert_eq!(
            String::from_utf8(image.stdout).unwrap().trim(),
            fixture.base_image.as_str()
        );
        let content = fixture.docker(
            &[
                "exec",
                container,
                "sh",
                "-c",
                "stat -c %a /workspace/canary; cat /workspace/canary",
            ],
            None,
        );
        assert_success(&content);
        assert_eq!(content.stdout, b"640\nsame-prepared-content");
        let repository = fixture.docker(
            &[
                "exec",
                container,
                "sh",
                "-c",
                "git -C /workspace symbolic-ref --short HEAD; git -C /workspace remote",
            ],
            None,
        );
        assert_success(&repository);
        assert_eq!(repository.stdout, b"main\n");
        let projects = spacesuit_provider_docker::app_server_requests(
            &mut provider,
            resources,
            process,
            &[("project/list", json!({"limit":100,"cursor":null}))],
        )
        .unwrap();
        assert_eq!(
            projects[0]["data"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|project| project["roots"]
                    .as_array()
                    .is_some_and(|roots| roots.iter().any(|root| root["path"] == "/workspace")))
                .count(),
            1
        );
    }
    let response = invoke_recorded_operation(
        &mut provider,
        &mut journal,
        ProviderRequest {
            operation_id: Id::new("local-stop").unwrap(),
            idempotency_key: Id::new("local-stop-key").unwrap(),
            intent_digest: Digest::of_json(&json!(local)).unwrap(),
            payload: DockerFoundationRequest::Stop(local),
        },
        &mut clock,
    )
    .unwrap();
    let DockerFoundationResponse::Workspace(stopped) =
        accept_foundation_response(response).unwrap().payload
    else {
        panic!("expected stopped resources")
    };
    let mut state = docker_environment_state(
        &discovery,
        &stopped,
        plan.fingerprint().clone(),
        ContractRecordReference::new(
            "IFC-BACKEND-DOCKER-PROVIDER-001",
            "1.0.0",
            "docker-resources",
            "compare-local",
            Digest::of_json(&json!(stopped)).unwrap(),
        )
        .unwrap(),
        None,
        clock(),
    )
    .unwrap();
    state.lifecycle = LifecycleState::Stopped;
    let preview = DestructivePreview::new(
        DestructiveOperation::Remove,
        OperationScope::Environment {
            project_id: state.project_id.clone(),
            environment_id: state.environment_id.clone(),
        },
        state.plan_fingerprint.clone(),
        vec![
            DurabilityScope::Compute,
            DurabilityScope::Workspace,
            DurabilityScope::CodexSession,
        ],
        &state.resources,
    )
    .unwrap();
    let (absent, removed) = DockerCleanupOperation::prepare(
        &state,
        &stopped,
        &preview,
        &preview.destructive_authorization_id,
    )
    .unwrap()
    .execute(
        &mut provider,
        &mut journal,
        Id::new("local-remove").unwrap(),
        &mut clock,
    )
    .unwrap();
    assert_eq!(absent.lifecycle, LifecycleState::Absent);
    assert_eq!(removed.removed_resources.len(), 4);
    // Local cleanup must leave the independently owned Controller environment usable.
    assert_success(&fixture.docker(
        &[
            "exec",
            controlled.container_ownership.resource_id.as_str(),
            "test",
            "-f",
            "/workspace/canary",
        ],
        None,
    ));
    verify_controller_deletion(&fixture, &controlled, RemovalState::Running);
    for args in [
        vec!["ps", "-a", "--filter"],
        vec!["volume", "ls", "--filter"],
        vec!["network", "ls", "--filter"],
    ] {
        let label = format!("label=dev.spacesuit.owner={}", fixture.installation_id);
        let mut args = args;
        args.extend([&label, "--format", "{{.ID}}"]);
        let remaining = fixture.docker(&args, None);
        assert_success(&remaining);
        assert!(remaining.stdout.is_empty());
    }
    drop(journal);
    std::fs::remove_file(&journal_path).unwrap();
    assert_eq!(
        std::fs::read(&fixture.engine_canary_source).unwrap(),
        fixture.installation_id.as_bytes()
    );
}

// TC-INT-HOST-CONTROL-001 I07: stop and explicit restart through the real
// control endpoint retain the same compute, workspace and Codex home.
#[test]
#[ignore = "requires a fresh socket-mounted task-owned Controller in SPACESUIT_WP024_FIXTURE"]
fn live_controller_stop_restart_preserves_workspace_and_codex_home() {
    verify_controller_native_launch(LiveLaunch::RetainedLifecycle);
}

// I03/I04/I07: background inspection stays read-only and responsive, service
// repair preserves compute, and a queued user stop wins over automatic repair.
#[test]
#[ignore = "requires a fresh task-owned Controller and SPACESUIT_WP024_HOLD_DOCKER"]
fn live_controller_service_recovery_preserves_compute_and_remains_responsive() {
    verify_controller_native_launch(LiveLaunch::ServiceRecovery);
}

// I04: an explicit retained observation cannot monopolize the state owner.
#[test]
#[ignore = "requires a fresh task-owned Controller and SPACESUIT_WP024_HOLD_DOCKER"]
fn live_controller_observation_remains_responsive_and_preserves_environment() {
    verify_controller_native_launch(LiveLaunch::EnvironmentObservation);
}

#[test]
#[ignore = "requires a fresh task-owned Controller and SPACESUIT_WP024_HOLD_DOCKER"]
fn live_controller_registration_remains_responsive_and_preserves_environment() {
    verify_controller_native_launch(LiveLaunch::EnvironmentRegistration);
}

// TC-INT-HOST-CONTROL-001 I04/I05: native no-effect completion must prove
// absence without blocking the Controller's health or metadata requests.
#[test]
#[ignore = "requires a fresh task-owned Controller and SPACESUIT_WP024_HOLD_DOCKER"]
fn live_controller_native_absence_remains_responsive_and_replays() {
    use spacesuit_core::runtime_control::{
        CreateFreshOperation, CreateFreshRequest, FreshHostRegistration, FreshOutcome,
        FreshTemplateCapability, ProjectStatus, RuntimeControllerControlRequest,
        RuntimeControllerControlResponse, RuntimeControllerErrorCode, RuntimeControllerQuota,
        RuntimeControllerRemoteRequest,
    };
    use spacesuit_provider_docker::{
        DockerControllerAdminRequest, DockerControllerAdminResponse, DockerFreshHostResult,
    };
    let fixture = Fixture::load();
    fixture.check_controller();
    let runtime = Id::new(&fixture.installation_id).unwrap();
    let host = Id::new("fixture-host").unwrap();
    let template = Id::new("fixture-template").unwrap();
    let revision = Digest::of_text("fixture-template");
    let registered: DockerControllerAdminResponse =
        fixture.admin(&DockerControllerAdminRequest::RegisterFreshHost {
            registration: FreshHostRegistration {
                contract_version: "3.0.0".into(),
                runtime_id: runtime.clone(),
                host_id: host.clone(),
                host_generation: 1,
                target_fingerprint: DockerTarget::new(
                    DockerProduct::DockerDesktop,
                    &fixture.docker_context,
                )
                .unwrap()
                .fingerprint()
                .clone(),
                templates: vec![FreshTemplateCapability {
                    project_id: runtime.clone(),
                    template_id: template.clone(),
                    template_revision: revision.clone(),
                    project_quota: RuntimeControllerQuota {
                        max_environments: 2,
                        max_running_environments: 2,
                    },
                    configured_ref: None,
                }],
            },
        });
    assert!(matches!(
        registered,
        DockerControllerAdminResponse::FreshHostRegistered { .. }
    ));
    let claim = std::thread::scope(|scope| {
        let waiting = scope.spawn(|| {
            fixture.admin::<DockerControllerAdminResponse>(
                &DockerControllerAdminRequest::WaitAndClaimFreshLaunch {
                    runtime_id: runtime.clone(),
                    host_id: host.clone(),
                    host_generation: 1,
                },
            )
        });
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            let health: RuntimeControllerControlResponse =
                fixture.controller_request("request", &RuntimeControllerControlRequest::Health);
            if matches!(health, RuntimeControllerControlResponse::Healthy { capability } if capability.fresh_host.as_ref().is_some_and(|host| host.available))
            {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "native claim waiter not available"
            );
            std::thread::sleep(Duration::from_millis(25));
        }
        let admitted: RuntimeControllerControlResponse = fixture.controller_request(
            "request",
            &RuntimeControllerControlRequest::Runtime {
                request: Box::new(RuntimeControllerRemoteRequest::CreateFresh(
                    CreateFreshRequest {
                        contract_version: "3.0.0".into(),
                        operation: CreateFreshOperation::CreateFreshEnvironment,
                        runtime_id: runtime.clone(),
                        host_id: host.clone(),
                        host_generation: 1,
                        project_id: runtime.clone(),
                        template_id: template,
                        template_revision: revision,
                        idempotency_key: Id::new("fixture-absent-launch").unwrap(),
                        source_ref: None,
                    },
                )),
            },
        );
        assert!(matches!(
            admitted,
            RuntimeControllerControlResponse::Runtime { .. }
        ));
        let DockerControllerAdminResponse::FreshClaim { claim } = waiting.join().unwrap() else {
            panic!("expected native claim")
        };
        claim
    });
    let request = DockerControllerAdminRequest::CompleteFreshLaunch {
        fence: claim.fence(),
        result: DockerFreshHostResult::NoEffect {
            error_code: RuntimeControllerErrorCode::Runtime,
        },
    };
    let held = HeldDocker::install(&fixture, "ls");
    let completed = std::thread::scope(|scope| {
        let completing = scope.spawn(|| fixture.admin::<DockerControllerAdminResponse>(&request));
        held.wait_entered();
        let start = std::time::Instant::now();
        let health: RuntimeControllerControlResponse =
            fixture.controller_request("request", &RuntimeControllerControlRequest::Health);
        assert!(matches!(
            health,
            RuntimeControllerControlResponse::Healthy { .. }
        ));
        assert!(start.elapsed() < Duration::from_secs(2));
        let start = std::time::Instant::now();
        let status: ProjectStatus = fixture.admin(&json!({
            "contractVersion":"5.0.0", "operation":"project-status", "runtimeId":runtime,
            "projectId":runtime, "idempotencyKey":"status-during-absence"
        }));
        assert!(status.capability.is_none());
        assert!(start.elapsed() < Duration::from_secs(2));
        assert!(!completing.is_finished());
        assert_success(&held.action("release"));
        completing.join().unwrap()
    });
    assert_success(&held.action("restore"));
    assert!(
        matches!(&completed, DockerControllerAdminResponse::FreshCompleted { receipt } if receipt.outcome == FreshOutcome::Failed)
    );
    fixture.restart_controller();
    assert_eq!(
        serde_json::to_value(fixture.admin::<DockerControllerAdminResponse>(&request)).unwrap(),
        serde_json::to_value(completed).unwrap()
    );
    assert_eq!(
        std::fs::read(&fixture.engine_canary_source).unwrap(),
        fixture.installation_id.as_bytes()
    );
    eprintln!(
        "Native absence inspection preserves responsive status, durable completion replay and host source"
    );
}

// I08 provider component: creation uses the Controller; removal calls the
// worker's provider entry point directly. This does not prove Delete admission.
#[test]
#[ignore = "requires a fresh socket-mounted task-owned Controller in SPACESUIT_WP024_FIXTURE"]
fn live_runtime_removal_deletes_exact_compute_and_volumes() {
    verify_controller_native_launch(LiveLaunch::RuntimeRemoval);
}

// I08: real public Controller deletion, including independently stopped or
// removed compute. No native cleanup worker participates.
#[test]
#[ignore = "requires a fresh task-owned Controller in SPACESUIT_WP024_FIXTURE"]
fn live_controller_deletes_running_environment() {
    verify_controller_native_launch(LiveLaunch::ControllerRemoval(RemovalState::Running));
}

#[test]
#[ignore = "requires a fresh task-owned Controller in SPACESUIT_WP024_FIXTURE"]
fn live_controller_deletes_stopped_environment() {
    verify_controller_native_launch(LiveLaunch::ControllerRemoval(RemovalState::Stopped));
}

#[test]
#[ignore = "requires a fresh task-owned Controller in SPACESUIT_WP024_FIXTURE"]
fn live_controller_deletes_absent_compute_and_retained_volumes() {
    verify_controller_native_launch(LiveLaunch::ControllerRemoval(RemovalState::Absent));
}

// I03/I05: a started service and its saved work survive Controller loss or
// cancellation before creation completes; retry keeps the same environment.
#[test]
#[ignore = "requires a fresh task-owned Controller and SPACESUIT_WP024_HOLD_DOCKER"]
fn live_controller_cancellation_preserves_started_service_and_saved_work() {
    verify_controller_native_launch(LiveLaunch::CancelStarted);
}

#[test]
#[ignore = "requires a fresh task-owned Controller and SPACESUIT_WP024_HOLD_DOCKER"]
fn live_controller_launch_recovery_preserves_started_service_and_saved_work() {
    verify_controller_native_launch(LiveLaunch::RecoverStarted);
}

// TC-INT-HOST-CONTROL-001 I03/I05: repair only the disposable image fault;
// explicit retry must preserve completed setup and launch the same workspace.
#[test]
#[ignore = "requires a fresh task-owned Controller and a fixture image with non-executable Codex"]
fn live_controller_retry_preserves_edited_workspace_after_service_failure() {
    verify_controller_native_launch(LiveLaunch::RetryFailed);
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum LiveLaunch {
    Ready,
    RetainedLifecycle,
    ServiceRecovery,
    EnvironmentObservation,
    EnvironmentRegistration,
    RuntimeRemoval,
    ControllerRemoval(RemovalState),
    CancelStarted,
    RecoverStarted,
    RetryFailed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum RemovalState {
    Running,
    Stopped,
    Absent,
}

// TC-INT-HOST-CONTROL-001 I06/I08: same-project and cross-project launches
// isolate writable state, and selected deletion preserves the other environments.
#[test]
#[ignore = "requires a fresh socket-mounted task-owned Controller in SPACESUIT_WP024_FIXTURE"]
fn live_controller_independent_environments_preserve_unselected_work() {
    use spacesuit_core::{
        environment::Platform,
        projections::{compile_recorded_projection_manifest, prepare_projection_set},
        runtime_control::{PreparedProjectPublication, RuntimeControllerQuota},
    };
    let fixture = Fixture::load();
    fixture.check_controller();
    let root = std::path::Path::new(&fixture.engine_canary_source)
        .parent()
        .unwrap();
    let projects = [
        fixture.installation_id.clone(),
        format!("{}-other", fixture.installation_id),
    ];
    let mut environments = Vec::new();
    for (index, project) in projects.iter().enumerate() {
        let configuration = ConfigurationDocument::from_yaml_bytes(
            &serde_json::to_vec(&json!({
                "schema_version":"1", "project":{"name":project}, "workspace":{"mode":"local-only"},
                "storage":{"workspace":"volume", "codex_home":"volume"}
            }))
            .unwrap(),
        )
        .unwrap();
        let prepared = prepare_projection_set(
            compile_recorded_projection_manifest(
                &configuration,
                Digest::of_text("fixture-plan"),
                configuration.configuration_digest(),
            )
            .unwrap(),
            root,
        )
        .unwrap();
        let captured = PreparedProjectPublication::capture(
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
        let published = fixture.publish(&captured);
        for number in 0..if index == 0 { 2 } else { 1 } {
            environments.push(fixture.launch_ready(
                project,
                published.definition_revision.unwrap(),
                &format!("create-{index}-{number}"),
            ));
        }
    }
    let mut threads = Vec::new();
    for (index, resources) in environments.iter().enumerate() {
        assert!(!resources.has_live_codex_authentication());
        assert!(resources.projection_mounts.is_empty());
        for other in &environments[..index] {
            assert_ne!(resources.environment_id, other.environment_id);
            assert_ne!(
                resources.container_ownership.resource_id,
                other.container_ownership.resource_id
            );
            assert_ne!(resources.volume_name, other.volume_name);
            assert_ne!(
                resources.codex_session_volume_name,
                other.codex_session_volume_name
            );
        }
        for path in ["/workspace/isolated", "/home/developer/.codex/isolated"] {
            assert_success(&fixture.docker(
                &[
                    "exec",
                    "-i",
                    "--user",
                    resources.runtime_user.as_str(),
                    resources.container_ownership.resource_id.as_str(),
                    "tee",
                    path,
                ],
                Some(format!("environment-{index}").into_bytes()),
            ));
        }
        let started = fixture.app_requests(resources, &[("thread/start", json!({"cwd":"/workspace","approvalPolicy":"never","permissions":":danger-full-access","ephemeral":false}))]);
        let thread = started[0]["thread"]["id"]
            .as_str()
            .expect("thread identity")
            .to_owned();
        assert!(!threads.contains(&thread));
        threads.push(thread);
    }
    fixture.restart_controller();
    for (index, resources) in environments.iter().enumerate() {
        for path in ["/workspace/isolated", "/home/developer/.codex/isolated"] {
            let read = fixture.docker(
                &[
                    "exec",
                    resources.container_ownership.resource_id.as_str(),
                    "cat",
                    path,
                ],
                None,
            );
            assert_success(&read);
            assert_eq!(read.stdout, format!("environment-{index}").as_bytes());
        }
        let read = fixture.app_requests(
            resources,
            &[(
                "thread/read",
                json!({"threadId":threads[index],"includeTurns":false}),
            )],
        );
        assert_eq!(read[0]["thread"]["id"], threads[index]);
    }
    for (index, resources) in environments.iter().enumerate() {
        verify_controller_deletion(&fixture, resources, RemovalState::Running);
        for (other_index, other) in environments.iter().enumerate().skip(index + 1) {
            for path in ["/workspace/isolated", "/home/developer/.codex/isolated"] {
                let read = fixture.docker(
                    &[
                        "exec",
                        other.container_ownership.resource_id.as_str(),
                        "cat",
                        path,
                    ],
                    None,
                );
                assert_success(&read);
                assert_eq!(read.stdout, format!("environment-{other_index}").as_bytes());
            }
            let read = fixture.app_requests(
                other,
                &[(
                    "thread/read",
                    json!({"threadId":threads[other_index],"includeTurns":false}),
                )],
            );
            assert_eq!(read[0]["thread"]["id"], threads[other_index]);
        }
    }
    eprintln!(
        "Three environments across two projects preserve distinct files, Codex homes and threads through Controller restart and selected deletion"
    );
}

// TC-INT-HOST-CONTROL-001 I10: actual Docker deletion follows each selected
// storage scope, and an explicit Fresh does not adopt an old environment's data.
#[test]
#[ignore = "requires a fresh socket-mounted task-owned Controller in SPACESUIT_WP024_FIXTURE"]
fn live_controller_storage_modes_preserve_only_owned_volumes_after_external_removal() {
    use spacesuit_core::{
        environment::Platform,
        projections::{compile_recorded_projection_manifest, prepare_projection_set},
        runtime_control::{
            PreparedProjectPublication, RuntimeControllerControlRequest,
            RuntimeControllerControlResponse, RuntimeControllerOperation, RuntimeControllerOutcome,
            RuntimeControllerQuota, RuntimeControllerRemoteReceipt, RuntimeControllerRemoteRequest,
            RuntimeControllerRequest,
        },
    };
    let fixture = Fixture::load();
    fixture.check_controller();
    let root = std::path::Path::new(&fixture.engine_canary_source)
        .parent()
        .unwrap();
    for (workspace_mode, home_mode) in [
        ("container", "container"),
        ("container", "volume"),
        ("volume", "container"),
        ("volume", "volume"),
    ] {
        let case = format!("{}{}", &workspace_mode[..1], &home_mode[..1]);
        let project = format!("{}-{case}", fixture.installation_id);
        let configuration = ConfigurationDocument::from_yaml_bytes(
            &serde_json::to_vec(&json!({
                "schema_version":"1", "project":{"name":project}, "workspace":{"mode":"local-only"},
                "storage":{"workspace":workspace_mode,"codex_home":home_mode}
            }))
            .unwrap(),
        )
        .unwrap();
        let prepared = prepare_projection_set(
            compile_recorded_projection_manifest(
                &configuration,
                Digest::of_text("fixture-plan"),
                configuration.configuration_digest(),
            )
            .unwrap(),
            root,
        )
        .unwrap();
        let captured = PreparedProjectPublication::capture(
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
        let published = fixture.publish(&captured);
        let old = fixture.launch_ready(
            &project,
            published.definition_revision.unwrap(),
            &format!("old-{case}"),
        );
        assert_eq!(old.volume_name.is_some(), workspace_mode == "volume");
        assert_eq!(
            old.codex_session_volume_name.is_some(),
            home_mode == "volume"
        );
        let marker = format!("storage-{case}");
        for path in [
            "/workspace/storage-marker",
            "/home/developer/.codex/storage-marker",
        ] {
            assert_success(&fixture.docker(
                &[
                    "exec",
                    "-i",
                    "--user",
                    old.runtime_user.as_str(),
                    old.container_ownership.resource_id.as_str(),
                    "tee",
                    path,
                ],
                Some(marker.as_bytes().to_vec()),
            ));
        }
        assert_success(&fixture.docker(
            &[
                "rm",
                "--force",
                old.container_ownership.resource_id.as_str(),
            ],
            None,
        ));
        fixture.restart_controller();
        let observe = RuntimeControllerRemoteRequest::Retained(RuntimeControllerRequest {
            contract_version: "3.0.0".into(),
            operation: RuntimeControllerOperation::ObserveEnvironment,
            runtime_id: Id::new(&fixture.installation_id).unwrap(),
            project_id: None,
            environment_id: old.environment_id.clone(),
            profile_generation: None,
            expected_environment_generation: None,
            idempotency_key: Id::new(format!("observe-removed-{case}")).unwrap(),
            retain_state: None,
        });
        let RuntimeControllerControlResponse::Runtime { receipt } = fixture.controller_request(
            "request",
            &RuntimeControllerControlRequest::Runtime {
                request: Box::new(observe.clone()),
            },
        ) else {
            panic!("expected observation")
        };
        receipt.validate_for_request(&observe).unwrap();
        let RuntimeControllerRemoteReceipt::Retained(receipt) = *receipt else {
            panic!("expected retained observation")
        };
        assert_eq!(receipt.outcome, RuntimeControllerOutcome::Observed);
        assert_eq!(receipt.running, Some(false));
        assert_eq!(receipt.retained_workspace, None);
        assert_eq!(receipt.retained_codex_home, None);
        let check_absent = || {
            let found = fixture.docker(
                &[
                    "container",
                    "ls",
                    "--all",
                    "--quiet",
                    "--filter",
                    &format!("label=dev.spacesuit.environment={}", old.environment_id),
                ],
                None,
            );
            assert_success(&found);
            assert!(
                found.stdout.is_empty(),
                "removed compute was automatically recreated"
            );
        };
        let check_volumes = || {
            for volume in [
                old.volume_name.as_deref(),
                old.codex_session_volume_name.as_deref(),
            ]
            .into_iter()
            .flatten()
            {
                let labels = fixture.docker(
                    &["volume", "inspect", "--format", "{{json .Labels}}", volume],
                    None,
                );
                assert_success(&labels);
                let labels: serde_json::Value = serde_json::from_slice(&labels.stdout).unwrap();
                assert_eq!(labels["dev.spacesuit.owner"], project);
                assert_eq!(
                    labels["dev.spacesuit.environment"],
                    old.environment_id.as_str()
                );
                assert_eq!(
                    labels["dev.spacesuit.creation-nonce"],
                    old.creation_nonce.as_str()
                );
                let read = fixture.docker(
                    &[
                        "run",
                        "--rm",
                        "--pull",
                        "never",
                        "--name",
                        &format!("{}-read", fixture.installation_id),
                        "--label",
                        &format!(
                            "io.github.littleware.spacesuit.fixture={}",
                            fixture.installation_id
                        ),
                        "--network",
                        "none",
                        "--read-only",
                        "--cap-drop",
                        "ALL",
                        "--security-opt",
                        "no-new-privileges",
                        "--cpus",
                        "1",
                        "--memory",
                        "128m",
                        "--user",
                        old.runtime_user.as_str(),
                        "--mount",
                        &format!("type=volume,source={volume},target=/retained,readonly"),
                        "--entrypoint",
                        "cat",
                        fixture.base_image.as_str(),
                        "/retained/storage-marker",
                    ],
                    None,
                );
                assert_success(&read);
                assert_eq!(read.stdout, marker.as_bytes());
            }
        };
        check_absent();
        check_volumes();
        let fresh = fixture.launch_ready(
            &project,
            published.definition_revision.unwrap(),
            &format!("fresh-{case}"),
        );
        assert_ne!(fresh.environment_id, old.environment_id);
        assert_eq!(fresh.volume_name.is_some(), workspace_mode == "volume");
        assert_eq!(
            fresh.codex_session_volume_name.is_some(),
            home_mode == "volume"
        );
        for (old_name, fresh_name) in [
            (old.volume_name.as_ref(), fresh.volume_name.as_ref()),
            (
                old.codex_session_volume_name.as_ref(),
                fresh.codex_session_volume_name.as_ref(),
            ),
        ] {
            if old_name.is_some() {
                assert_ne!(fresh_name, old_name);
            }
        }
        for path in [
            "/workspace/storage-marker",
            "/home/developer/.codex/storage-marker",
        ] {
            assert_success(&fixture.docker(
                &[
                    "exec",
                    fresh.container_ownership.resource_id.as_str(),
                    "test",
                    "!",
                    "-e",
                    path,
                ],
                None,
            ));
        }
        check_absent();
        check_volumes();
        delete_registered_environment(&fixture, &old);
        assert_success(&fixture.docker(
            &[
                "exec",
                fresh.container_ownership.resource_id.as_str(),
                "test",
                "-d",
                "/workspace",
            ],
            None,
        ));
        delete_registered_environment(&fixture, &fresh);
        eprintln!(
            "Storage {workspace_mode}/{home_mode}: exact retained volume bytes, absent compute, independent Fresh and selected cleanup passed"
        );
    }
}

fn verify_client_attachment(
    fixture: &Fixture,
    resources: &spacesuit_provider_docker::DockerResourceSet,
    process: &spacesuit_provider_docker::AppServerProcess,
) {
    use spacesuit_provider_docker::{
        DockerControllerAdminRequest, DockerControllerAdminResponse, DockerRuntimeClientRequest,
    };
    let client = std::path::Path::new(&fixture.engine_canary_source)
        .parent()
        .unwrap()
        .join("client-ssh");
    std::fs::create_dir(&client).unwrap();
    let key_path = client.join("key");
    let key = fixture
        .native_command("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-C", "", "-f"])
        .arg(&key_path)
        .run_supervised(
            None,
            SupervisionLimits::new(4096, 4096, Duration::from_secs(15)).unwrap(),
            CancellationToken::default(),
        )
        .unwrap();
    assert_success(&key);
    let public_key = std::fs::read_to_string(client.join("key.pub"))
        .unwrap()
        .split_whitespace()
        .take(2)
        .collect::<Vec<_>>()
        .join(" ");
    let request = DockerControllerAdminRequest::AttachRuntimeClient {
        request: DockerRuntimeClientRequest {
            contract_version: "5.0.0".into(),
            runtime_id: Id::new(&fixture.installation_id).unwrap(),
            project_id: resources.owner_id.clone(),
            environment_id: resources.environment_id.clone(),
            public_key,
        },
    };
    let DockerControllerAdminResponse::RuntimeClient { connection } = fixture.admin(&request)
    else {
        panic!("client attachment did not complete")
    };
    assert_eq!(connection.resources, *resources);
    assert_eq!(connection.process, *process);
    let endpoint = &connection.ssh.endpoint;
    assert_eq!(endpoint.host_address, "127.0.0.1");
    assert_ne!(endpoint.host_port, 0);
    let known_hosts = client.join("known_hosts");
    std::fs::write(
        &known_hosts,
        format!("wp024-client {}\n", connection.ssh.host_public_key),
    )
    .unwrap();
    let configuration = client.join("config");
    std::fs::write(&configuration, b"").unwrap();
    let ssh = |command: &str| {
        fixture
            .native_command("ssh")
            .arg("-F")
            .arg(&configuration)
            .arg("-i")
            .arg(&key_path)
            .args([
                "-T",
                "-l",
                endpoint.runtime_user.as_str(),
                "-p",
                &endpoint.host_port.to_string(),
                "-o",
                "ProxyCommand=none",
                "-o",
                "ProxyJump=none",
                "-o",
                "HostKeyAlias=wp024-client",
                "-o",
                "BatchMode=yes",
                "-o",
                "IdentitiesOnly=yes",
                "-o",
                "IdentityAgent=none",
                "-o",
                "StrictHostKeyChecking=yes",
                "-o",
                &format!(
                    "UserKnownHostsFile=\"{}\"",
                    known_hosts.to_str().unwrap().replace('\\', "/")
                ),
                "-o",
                "GlobalKnownHostsFile=none",
                "-o",
                "ConnectTimeout=5",
                &endpoint.host_address,
                command,
            ])
    };
    let read_workspace = || {
        let read = ssh("cat /workspace/canary")
            .run_supervised(
                None,
                SupervisionLimits::new(4096, 4096, Duration::from_secs(15)).unwrap(),
                CancellationToken::default(),
            )
            .unwrap();
        assert_success(&read);
        assert_eq!(read.stdout, b"edited-after-launch");
    };
    let remote_status = || {
        let results = spacesuit_provider_docker::app_server_requests_via_proxy(
            &ssh("codex app-server proxy"),
            &[("remoteControl/status/read", json!({}))],
        )
        .unwrap();
        let status = spacesuit_core::codex::RemoteStatus::from_response(&results[0]).unwrap();
        assert_eq!(status.state(), "disabled");
        assert_eq!(status.environment_id(), None);
    };
    let tunnel = spacesuit_provider_docker::RemoteTunnel::start_with_proxy(
        ssh("codex app-server proxy"),
        std::path::Path::new(&fixture.engine_canary_source)
            .parent()
            .unwrap()
            .to_owned(),
    )
    .unwrap();
    let docker_tunnel = spacesuit_provider_docker::RemoteTunnel::start(
        DockerFoundationProvider::new(
            DockerTarget::new(DockerProduct::DockerDesktop, &fixture.docker_context).unwrap(),
        ),
        resources.clone(),
        process.clone(),
        std::path::Path::new(&fixture.engine_canary_source)
            .parent()
            .unwrap()
            .to_owned(),
    )
    .unwrap();
    verify_tunnel_status(&docker_tunnel);
    drop(docker_tunnel);
    read_workspace();
    remote_status();
    verify_tunnel_status(&tunnel);
    // Existing authenticated clients remain usable while lifecycle ownership is
    // offline. No native resource record or new admission is needed to connect.
    assert_success(&fixture.docker(&["stop", "--timeout", "1", fixture.controller_id()], None));
    remote_status();
    verify_tunnel_status(&tunnel);
    read_workspace();
    // Native exec/headless clients use inspected connection facts without
    // taking lifecycle ownership. Exercise real file work while that owner is down.
    let mut provider = DockerFoundationProvider::new(
        DockerTarget::new(DockerProduct::DockerDesktop, &fixture.docker_context).unwrap(),
    );
    let marker = b"literal command input; $HOME stays literal\n";
    for (argv, input) in [
        (
            vec!["tee", "/workspace/execution-marker"],
            Some(marker.to_vec()),
        ),
        (vec!["cat", "/workspace/execution-marker"], None),
    ] {
        let child = provider
            .spawn_tty_free_exec(
                &connection.resources,
                &argv.into_iter().map(str::to_owned).collect::<Vec<_>>(),
            )
            .unwrap();
        let result = spacesuit_core::process::supervise_child(
            child,
            input,
            SupervisionLimits::new(4096, 4096, Duration::from_secs(15)).unwrap(),
            CancellationToken::default(),
        )
        .unwrap();
        assert_success(&result);
        assert_eq!(result.stdout, marker);
    }
    let version = provider
        .spawn_headless_codex(
            &connection.resources,
            &connection.runtime,
            &["--version".to_owned()],
        )
        .unwrap();
    let version = spacesuit_core::process::supervise_child(
        version,
        None,
        SupervisionLimits::new(4096, 4096, Duration::from_secs(15)).unwrap(),
        CancellationToken::default(),
    )
    .unwrap();
    assert_success(&version);
    assert_eq!(
        String::from_utf8(version.stdout).unwrap().trim(),
        format!("codex-cli {}", connection.runtime.release)
    );
    fixture.restart_controller();
    let DockerControllerAdminResponse::RuntimeClient {
        connection: retried,
    } = fixture.admin(&request)
    else {
        panic!("client attachment retry did not complete")
    };
    assert_eq!(retried.ssh, connection.ssh);
    assert_eq!(retried.process, *process);
    assert_eq!(retried.resources, *resources);
    read_workspace();
    remote_status();
    verify_tunnel_status(&tunnel);
    drop(tunnel);
    for name in ["key", "key.pub", "known_hosts", "config"] {
        std::fs::remove_file(client.join(name)).unwrap();
    }
    std::fs::remove_dir(&client).unwrap();
}

fn verify_tunnel_status(tunnel: &spacesuit_provider_docker::RemoteTunnel) {
    use tungstenite::{Message, client::IntoClientRequest, http::HeaderValue};
    let connect = |token: &str| {
        let stream =
            std::net::TcpStream::connect(tunnel.endpoint().strip_prefix("ws://").unwrap()).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(15)))
            .unwrap();
        stream
            .set_write_timeout(Some(Duration::from_secs(15)))
            .unwrap();
        let mut request = tunnel.endpoint().into_client_request().unwrap();
        request.headers_mut().insert(
            "authorization",
            HeaderValue::from_str(&format!("Bearer {token}")).unwrap(),
        );
        tungstenite::client(request, stream).map_err(Box::new)
    };
    let unauthorized = connect("wrong-token").unwrap_err();
    assert!(
        matches!(*unauthorized, tungstenite::HandshakeError::Failure(
        tungstenite::Error::Http(response)) if response.status() == tungstenite::http::StatusCode::UNAUTHORIZED)
    );
    let (mut socket, _) = connect(tunnel.auth_token()).unwrap();
    for (id, method, params) in [
        (
            1,
            "initialize",
            json!({"clientInfo":{"name":"spacesuit-fixture","version":"1"},"capabilities":{"experimentalApi":true}}),
        ),
        (2, "remoteControl/status/read", json!({})),
    ] {
        socket
            .send(Message::Text(
                json!({"id":id,"method":method,"params":params})
                    .to_string()
                    .into(),
            ))
            .unwrap();
        loop {
            let Message::Text(text) = socket.read().unwrap() else {
                continue;
            };
            let response: serde_json::Value = serde_json::from_str(&text).unwrap();
            if response["id"] != id {
                continue;
            }
            assert!(response.get("error").is_none());
            if id == 2 {
                let status =
                    spacesuit_core::codex::RemoteStatus::from_response(&response["result"])
                        .unwrap();
                assert_eq!(status.state(), "disabled");
            }
            break;
        }
        if id == 1 {
            socket
                .send(Message::Text(
                    json!({"method":"initialized"}).to_string().into(),
                ))
                .unwrap();
        }
    }
    socket.close(None).unwrap();
    tunnel.check_health().unwrap();
}

fn verify_controller_native_launch(scenario: LiveLaunch) {
    use spacesuit_core::{
        backend::{Provider, ProviderRequest},
        environment::Platform,
        projections::{compile_recorded_projection_manifest, prepare_projection_set},
        runtime_control::{
            PreparedProjectPublication, PublicationMode, PublicationReceipt,
            RuntimeControllerQuota, RuntimeLaunchStage,
        },
    };
    use spacesuit_provider_docker::{
        AppServerRequest, DockerControllerAdminResponse, DockerEnvironmentReadinessRegistration,
        DockerFoundationRequest, DockerFoundationResponse, DockerResourceSet, app_server_requests,
    };
    let fixture = Fixture::load();
    fixture.check_controller();
    let root = std::path::Path::new(&fixture.engine_canary_source)
        .parent()
        .unwrap();
    assert_eq!(
        std::fs::read(&fixture.engine_canary_source).unwrap(),
        fixture.installation_id.as_bytes()
    );
    let copied = root.join("launch-copy");
    {
        use std::io::Write as _;
        let mut file = std::fs::File::create_new(&copied).unwrap();
        file.write_all(b"retained-launch-canary").unwrap();
    }
    let mut config = json!({
        "schema_version":"1", "project":{"name":fixture.installation_id},
        "workspace":{"mode":"local-only"},
        "seed":{"files":[{"source":"launch-copy","target":"/workspace/canary"}]}
    });
    if matches!(
        scenario,
        LiveLaunch::RuntimeRemoval | LiveLaunch::ControllerRemoval(_)
    ) {
        config["storage"] = json!({"workspace":"volume", "codex_home":"volume"});
    }
    let configuration =
        ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&config).unwrap()).unwrap();
    let prepared = prepare_projection_set(
        compile_recorded_projection_manifest(
            &configuration,
            Digest::of_text("fixture-plan"),
            configuration.configuration_digest(),
        )
        .unwrap(),
        root,
    )
    .unwrap();
    std::fs::remove_file(&copied).unwrap();
    let captured = PreparedProjectPublication::capture(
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
    let staged: PublicationReceipt = fixture.admin(
        &captured
            .begin_request(Id::new("launch-begin").unwrap(), None)
            .unwrap(),
    );
    captured
        .write_chunks(&staged, |chunk| Ok(fixture.admin(&chunk)))
        .unwrap();
    let published: PublicationReceipt = fixture.admin(
        &captured
            .commit_request(
                &staged,
                Id::new("launch-publish").unwrap(),
                None,
                PublicationMode::PublishLatest,
            )
            .unwrap(),
    );
    let held_service = matches!(
        scenario,
        LiveLaunch::CancelStarted | LiveLaunch::RecoverStarted
    )
    .then(|| HeldDocker::install(&fixture, "service-start"));
    let create = json!({"kind":"launch-runtime", "request":{
        "contractVersion":"5.0.0", "operation":"create-runtime-environment",
        "runtimeId":fixture.installation_id, "projectId":configuration.project_id(),
        "definitionRevision":published.definition_revision, "idempotencyKey":"fixture-create"
    }});
    let DockerControllerAdminResponse::RuntimeLaunch { receipt: admitted } = fixture.admin(&create)
    else {
        panic!("expected admitted native launch")
    };
    let status = json!({"kind":"runtime-launch-status", "request":{
        "contractVersion":"5.0.0", "operation":"observe-operation", "runtimeId":fixture.installation_id,
        "projectId":configuration.project_id(), "operationId":admitted.operation_id, "idempotencyKey":"fixture-observe"
    }});
    let started_service = held_service.as_ref().map(|held| {
        held.wait_entered();
        let resources: DockerResourceSet = serde_json::from_value(
            fixture.backend_state()["launches"][admitted.operation_id.as_str()]["resources"].clone(),
        ).unwrap();
        let mut provider = DockerFoundationProvider::new(
            DockerTarget::new(DockerProduct::DockerDesktop, &fixture.docker_context).unwrap(),
        );
        let runtime = spacesuit_provider_docker::inspect_codex_for_launch(&mut provider, &resources).unwrap();
        let process = provider.discover_app_server(
            &resources, &Id::new(format!("app-server-{}", resources.environment_id)).unwrap(), &runtime.runtime_digest,
        ).unwrap().expect("started service must be observable before its reply");
        let thread = app_server_requests(&mut provider, &resources, &process, &[("thread/start", json!({
            "cwd":"/workspace", "approvalPolicy":"never", "permissions":":danger-full-access", "ephemeral":false,
        }))]).unwrap()[0]["thread"]["id"].as_str().unwrap().to_owned();
        assert_success(&fixture.docker(
            &["exec", "-i", resources.container_ownership.resource_id.as_str(), "tee", "/workspace/starting-work"],
            Some(fixture.installation_id.as_bytes().to_vec()),
        ));
        if scenario == LiveLaunch::CancelStarted {
            let started = std::time::Instant::now();
            let DockerControllerAdminResponse::RuntimeLaunch { receipt } = fixture.admin(&json!({"kind":"cancel-runtime-launch", "request":{
                "contractVersion":"5.0.0", "operation":"cancel-runtime-environment", "runtimeId":fixture.installation_id,
                "projectId":configuration.project_id(), "operationId":admitted.operation_id,"idempotencyKey":"fixture-cancel"
            }})) else { panic!("expected cancellation") };
            assert!(receipt.cancellation_requested);
            assert!(started.elapsed() < Duration::from_secs(2));
        } else {
            assert_success(&fixture.docker(&["kill", fixture.controller_id()], None));
            fixture.restart_controller();
        }
        assert_success(&held.action("release"));
        (process, thread)
    });
    let deadline = std::time::Instant::now() + Duration::from_secs(180);
    let expect_failure = matches!(
        scenario,
        LiveLaunch::CancelStarted | LiveLaunch::RetryFailed
    );
    let mut completed = loop {
        let DockerControllerAdminResponse::RuntimeLaunch { receipt } = fixture.admin(&status)
        else {
            panic!("expected private launch observation")
        };
        receipt.validate_for_session(false).unwrap();
        if expect_failure && receipt.reason.is_some() {
            assert_eq!(receipt.stage, RuntimeLaunchStage::FailedRetained);
            break receipt;
        }
        assert!(
            receipt.reason.is_none(),
            "Controller launch failed at {:?}: {:?}",
            receipt.stage,
            receipt.reason
        );
        if receipt.stage == RuntimeLaunchStage::Completed {
            assert!(
                !expect_failure,
                "fixture did not cause the required service failure"
            );
            break receipt;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "Controller launch did not complete: {:?}",
            receipt.stage
        );
        std::thread::sleep(Duration::from_millis(250));
    };
    assert_eq!(completed.environment_id, admitted.environment_id);
    assert!(!copied.exists());
    // Read only this disposable Controller's bounded provider record, then use
    // the existing read-only provider inspection and authenticated RPC client.
    let mut state = fixture.backend_state();
    let record = if expect_failure {
        &state["launches"][completed.operation_id.as_str()]
    } else {
        &state["environments"][completed.environment_id.as_str()]
    };
    let resources: DockerResourceSet = serde_json::from_value(record["resources"].clone()).unwrap();
    assert_eq!(resources.owner_id.as_str(), configuration.project_id());
    assert_eq!(resources.creation_nonce, completed.operation_id);
    assert!(resources.private_control_ingress.is_none());
    let container = resources.container_ownership.resource_id.as_str();
    let canary = fixture.docker(&["exec", container, "cat", "/workspace/canary"], None);
    assert_success(&canary);
    assert_eq!(canary.stdout, b"retained-launch-canary");
    if scenario == LiveLaunch::RetryFailed {
        assert_success(&fixture.docker(
            &[
                "exec",
                "--user",
                resources.runtime_user.as_str(),
                container,
                "test",
                "!",
                "-x",
                "/opt/spacesuit/codex-package/bin/codex",
            ],
            None,
        ));
    }
    if expect_failure {
        assert_success(&fixture.docker(
            &[
                "exec",
                "-i",
                "--user",
                resources.runtime_user.as_str(),
                container,
                "tee",
                "/workspace/canary",
            ],
            Some(b"edited-after-failure".to_vec()),
        ));
    }
    if scenario == LiveLaunch::RetryFailed {
        assert_success(&fixture.docker(
            &[
                "exec",
                "--user",
                "root",
                container,
                "chmod",
                "0555",
                "/opt/spacesuit/codex-package/bin/codex",
            ],
            None,
        ));
    }
    if expect_failure {
        if scenario == LiveLaunch::CancelStarted {
            assert!(completed.cancellation_requested);
            assert_eq!(
                completed.reason,
                Some(spacesuit_core::runtime_control::RuntimeLaunchReason::FailedRetained)
            );
        }
        fixture.restart_controller();
        let retry = json!({"kind":"retry-runtime-launch", "request":{
            "contractVersion":"5.0.0", "operation":"retry-runtime-environment", "runtimeId":fixture.installation_id,
            "projectId":configuration.project_id(), "operationId":completed.operation_id,"idempotencyKey":"fixture-retry"
        }});
        let DockerControllerAdminResponse::RuntimeLaunch { receipt: accepted } =
            fixture.admin(&retry)
        else {
            panic!("retry not accepted")
        };
        assert_eq!(accepted.attempt, 2);
        assert_eq!(accepted.environment_id, completed.environment_id);
        let deadline = std::time::Instant::now() + Duration::from_secs(60);
        loop {
            let DockerControllerAdminResponse::RuntimeLaunch { receipt } = fixture.admin(&status)
            else {
                panic!("retry status unavailable")
            };
            assert!(
                receipt.reason.is_none(),
                "retry failed: {:?}",
                receipt.reason
            );
            if receipt.stage == RuntimeLaunchStage::Completed {
                completed = receipt;
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "retry did not complete"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
        let DockerControllerAdminResponse::RuntimeLaunch { receipt: replayed } =
            fixture.admin(&retry)
        else {
            panic!("retry replay unavailable")
        };
        assert_eq!(replayed, accepted);
        state = fixture.backend_state();
        let retried: DockerResourceSet = serde_json::from_value(
            state["environments"][completed.environment_id.as_str()]["resources"].clone(),
        )
        .unwrap();
        assert_eq!(retried, resources);
        let edited = fixture.docker(&["exec", container, "cat", "/workspace/canary"], None);
        assert_success(&edited);
        assert_eq!(edited.stdout, b"edited-after-failure");
    }
    let record = &state["environments"][completed.environment_id.as_str()];
    let readiness: DockerEnvironmentReadinessRegistration =
        serde_json::from_value(record["readiness"].clone()).unwrap();
    assert!(readiness.desktop_authorized_public_key.is_none());
    assert!(readiness.radio_authorized_public_key.is_none());
    assert!(readiness.ssh_endpoint.is_none());
    assert!(readiness.ssh_host_public_key.is_none());
    let mut provider = DockerFoundationProvider::new(
        DockerTarget::new(DockerProduct::DockerDesktop, &fixture.docker_context).unwrap(),
    );
    let inspection = AppServerRequest::new(
        resources.clone(),
        readiness.app_server_instance_id,
        readiness.app_server_process_generation,
        readiness.app_server_runtime_digest,
    )
    .unwrap();
    let inspect_request = || ProviderRequest {
        operation_id: Id::new("fixture-inspect").unwrap(),
        idempotency_key: Id::new("fixture-inspect-key").unwrap(),
        intent_digest: Digest::of_text("fixture-inspect"),
        payload: DockerFoundationRequest::InspectAppServer(inspection.clone()),
    };
    let response = provider.invoke(inspect_request()).unwrap();
    let DockerFoundationResponse::AppServer(process) = response.payload else {
        panic!("expected app-server observation")
    };
    assert!(process.running);
    if let Some((original, thread)) = &started_service {
        assert_eq!(&process, original);
        let saved = fixture.docker(
            &["exec", container, "cat", "/workspace/starting-work"],
            None,
        );
        assert_success(&saved);
        assert_eq!(saved.stdout, fixture.installation_id.as_bytes());
        let read = app_server_requests(
            &mut provider,
            &resources,
            &process,
            &[(
                "thread/read",
                json!({"threadId":thread, "includeTurns":false}),
            )],
        )
        .unwrap();
        assert_eq!(read[0]["thread"]["id"], *thread);
    }
    let projects = app_server_requests(
        &mut provider,
        &resources,
        &process,
        &[("project/list", json!({"limit":100,"cursor":null}))],
    )
    .unwrap();
    assert_eq!(
        projects[0]["data"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|project| project["roots"]
                .as_array()
                .is_some_and(|roots| roots.iter().any(|root| root["path"] == "/workspace")))
            .count(),
        1
    );
    assert_success(&fixture.docker(
        &[
            "exec",
            "-i",
            "--user",
            resources.runtime_user.as_str(),
            container,
            "tee",
            "/workspace/canary",
        ],
        Some(b"edited-after-launch".to_vec()),
    ));
    fixture.restart_controller();
    let DockerControllerAdminResponse::RuntimeLaunch { receipt: replayed } = fixture.admin(&create)
    else {
        panic!("expected replayed admission")
    };
    assert_eq!(replayed.stage, RuntimeLaunchStage::Completed);
    assert_eq!(replayed.operation_id, completed.operation_id);
    assert_eq!(replayed.environment_id, completed.environment_id);
    let response = provider.invoke(inspect_request()).unwrap();
    let DockerFoundationResponse::AppServer(resumed) = response.payload else {
        panic!("expected resumed process")
    };
    assert!(resumed.running);
    assert_eq!(resumed.pid, process.pid);
    let edited = fixture.docker(&["exec", container, "cat", "/workspace/canary"], None);
    assert_success(&edited);
    assert_eq!(edited.stdout, b"edited-after-launch");
    assert_eq!(
        app_server_requests(
            &mut provider,
            &resources,
            &resumed,
            &[("project/list", json!({"limit":100,"cursor":null}))]
        )
        .unwrap(),
        projects
    );
    let resumed = if scenario == LiveLaunch::ServiceRecovery {
        verify_service_recovery(&fixture, &resources, &resumed, &projects)
    } else {
        resumed
    };
    if scenario == LiveLaunch::EnvironmentObservation {
        verify_environment_observation(&fixture, &resources);
    }
    if scenario == LiveLaunch::EnvironmentRegistration {
        verify_environment_registration(&fixture, &resources);
    }
    if scenario == LiveLaunch::Ready {
        verify_client_attachment(&fixture, &resources, &resumed);
    }
    if matches!(
        scenario,
        LiveLaunch::RetainedLifecycle
            | LiveLaunch::ServiceRecovery
            | LiveLaunch::EnvironmentObservation
            | LiveLaunch::EnvironmentRegistration
    ) {
        verify_retained_lifecycle(
            &fixture,
            &resources,
            &resumed,
            &completed.environment_id,
            &projects,
            scenario == LiveLaunch::ServiceRecovery,
        );
    }
    if let LiveLaunch::ControllerRemoval(state) = scenario {
        verify_controller_deletion(&fixture, &resources, state);
    }
    if scenario == LiveLaunch::RuntimeRemoval {
        assert!(resources.volume_name.is_some());
        assert!(resources.codex_session_volume_name.is_some());
        let journal_path = root.join("removal.jsonl");
        let execute = |provider: &mut DockerFoundationProvider,
                       journal: &mut spacesuit_core::host_control::Journal| {
            provider
                .remove_runtime_environment(
                    &resources,
                    None,
                    &Id::new("fixture-remove-authority").unwrap(),
                    &Id::new("fixture-remove").unwrap(),
                    journal,
                    &mut || jiff::Timestamp::now().to_string(),
                )
                .unwrap()
        };
        let mut journal = spacesuit_core::host_control::Journal::open(&journal_path).unwrap();
        let removed = execute(&mut provider, &mut journal);
        assert_eq!(removed.environment_id, completed.environment_id);
        assert_eq!(removed.removed_resources.len(), 4);
        drop(journal);
        let mut reopened = spacesuit_core::host_control::Journal::open(&journal_path).unwrap();
        assert_eq!(execute(&mut provider, &mut reopened), removed);
        drop(reopened);
        for kind in ["container", "volume", "network"] {
            let filter = format!("label=dev.spacesuit.owner={}", fixture.installation_id);
            let mut args = vec![kind, "ls", "-q", "--filter", &filter];
            if kind == "container" {
                args.push("--all");
            }
            let actual = fixture.docker(&args, None);
            assert_success(&actual);
            assert!(
                actual.stdout.is_empty(),
                "owned {kind} remains after removal"
            );
        }
        assert_eq!(
            std::fs::read(&fixture.engine_canary_source).unwrap(),
            fixture.installation_id.as_bytes()
        );
        std::fs::remove_file(journal_path).unwrap();
        eprintln!(
            "Runtime removal stopped and removed exact compute, network and both volumes; replay accepted absence and preserved the host canary"
        );
    }
    if let Some(held) = held_service {
        assert_success(&held.action("restore"));
        delete_registered_environment(&fixture, &resources);
    }
    eprintln!(
        "Controller-owned launch and restart preserve file edits, process and official project; no Hub or Desktop enrollment"
    );
}

fn verify_controller_deletion(
    fixture: &Fixture,
    resources: &spacesuit_provider_docker::DockerResourceSet,
    state: RemovalState,
) {
    let container = resources.container_ownership.resource_id.as_str();
    match state {
        RemovalState::Running => {}
        RemovalState::Stopped => {
            assert_success(&fixture.docker(&["stop", "--time", "1", container], None))
        }
        RemovalState::Absent => {
            assert_success(&fixture.docker(&["rm", "--force", container], None))
        }
    }
    delete_registered_environment(fixture, resources);
    eprintln!(
        "Controller deleted {state:?} environment and volumes; replay, project registration and host canary preserved"
    );
}

fn delete_registered_environment(
    fixture: &Fixture,
    resources: &spacesuit_provider_docker::DockerResourceSet,
) {
    use spacesuit_core::runtime_control::*;
    use spacesuit_provider_docker::DockerControllerAdminResponse;
    let before = fixture.backend_state();
    let preview_request = json!({
        "kind":"preview-runtime-removal", "operation":"remove", "runtimeId":fixture.installation_id,
        "projectId":resources.owner_id, "environmentId":resources.environment_id,
        "scopes":["compute", "workspace", "codex-session", "engine"]
    });
    let DockerControllerAdminResponse::RuntimeRemovalPreview { fence, preview, .. } =
        fixture.admin(&preview_request)
    else {
        panic!("expected owned removal preview")
    };
    assert!(fence.is_some());
    assert!(!preview.candidates.is_empty());
    assert_eq!(
        preview.selected_candidates().count(),
        preview.candidates.len()
    );
    let RuntimeControllerControlResponse::Healthy { capability } =
        fixture.controller_request("request", &RuntimeControllerControlRequest::Health)
    else {
        panic!("expected healthy Controller");
    };
    let environment = capability
        .environments
        .into_iter()
        .find(|entry| entry.environment_id == resources.environment_id)
        .unwrap();
    let request = RuntimeControllerRemoteRequest::Retained(RuntimeControllerRequest {
        contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.into(),
        operation: RuntimeControllerOperation::DeleteEnvironment,
        runtime_id: environment.runtime_id,
        project_id: Some(environment.project_id.clone()),
        environment_id: environment.environment_id,
        profile_generation: Some(environment.profile_generation),
        expected_environment_generation: Some(environment.environment_generation),
        idempotency_key: Id::new(format!("delete-{}", resources.environment_id)).unwrap(),
        retain_state: Some(false),
    });
    let invoke = || {
        let RuntimeControllerControlResponse::Runtime { receipt } = fixture.controller_request(
            "request",
            &RuntimeControllerControlRequest::Runtime {
                request: Box::new(request.clone()),
            },
        ) else {
            panic!("expected deletion response");
        };
        receipt.validate_for_request(&request).unwrap();
        let RuntimeControllerRemoteReceipt::Retained(receipt) = *receipt else {
            panic!("expected retained receipt");
        };
        receipt
    };
    assert_eq!(invoke().outcome, RuntimeControllerOutcome::Pending);
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    let deleted = loop {
        let receipt = invoke();
        if receipt.outcome == RuntimeControllerOutcome::Deleted {
            break receipt;
        }
        assert_eq!(receipt.outcome, RuntimeControllerOutcome::Pending);
        assert!(
            std::time::Instant::now() < deadline,
            "Controller did not finish deletion"
        );
        let response: RuntimeControllerControlResponse =
            fixture.controller_request("request", &RuntimeControllerControlRequest::Health);
        assert!(matches!(
            response,
            RuntimeControllerControlResponse::Healthy { .. }
        ));
        std::thread::sleep(Duration::from_millis(100));
    };
    fixture.restart_controller();
    assert_eq!(invoke(), deleted);
    let DockerControllerAdminResponse::RuntimeRemovalPreview { fence, preview, .. } =
        fixture.admin(&preview_request)
    else {
        panic!("expected completed removal preview")
    };
    assert!(fence.is_none());
    assert!(preview.candidates.is_empty());
    let backend = fixture.backend_state();
    let realization =
        before["environments"][resources.environment_id.as_str()]["realizationDigest"]
            .as_str()
            .unwrap();
    for (field, key) in [
        ("environments", resources.environment_id.as_str()),
        ("realizations", realization),
        ("launches", resources.creation_nonce.as_str()),
    ] {
        let mut expected = before[field].as_object().cloned().unwrap_or_default();
        expected.remove(key);
        assert_eq!(
            backend[field].as_object().cloned().unwrap_or_default(),
            expected,
            "selected {field} cleanup changed unrelated records"
        );
    }
    let status: ProjectStatus = fixture.admin(&ProjectStatusRequest {
        contract_version: "5.0.0".into(),
        operation: ProjectStatusOperation::Status,
        runtime_id: Id::new(&fixture.installation_id).unwrap(),
        project_id: environment.project_id,
        idempotency_key: Id::new("fixture-deleted-project-status").unwrap(),
    });
    assert!(
        status.capability.is_some(),
        "project registration must survive deletion"
    );
    for kind in ["container", "network", "volume"] {
        let owner = format!("label=dev.spacesuit.owner={}", resources.owner_id);
        let environment = format!(
            "label=dev.spacesuit.environment={}",
            resources.environment_id
        );
        let mut args = vec![
            kind,
            "ls",
            "-q",
            "--filter",
            &owner,
            "--filter",
            &environment,
        ];
        if kind == "container" {
            args.push("--all");
        }
        let remaining = fixture.docker(&args, None);
        assert_success(&remaining);
        assert!(
            remaining.stdout.is_empty(),
            "owned {kind} remains after deletion"
        );
    }
    assert_eq!(
        std::fs::read(&fixture.engine_canary_source).unwrap(),
        fixture.installation_id.as_bytes()
    );
}

fn verify_environment_registration(
    fixture: &Fixture,
    resources: &spacesuit_provider_docker::DockerResourceSet,
) {
    use spacesuit_core::runtime_control::{
        ProjectStatus, RegisteredEnvironmentProfile, RuntimeControllerControlRequest,
        RuntimeControllerControlResponse, RuntimeControllerQuota,
    };
    use spacesuit_provider_docker::{
        DOCKER_RUNTIME_BACKEND_KIND, DockerControllerAdminRequest, DockerControllerAdminResponse,
        DockerEnvironmentReadinessRegistration, DockerRuntimeRealization,
    };
    let state = fixture.backend_state();
    let record = &state["environments"][resources.environment_id.as_str()];
    let realization: DockerRuntimeRealization = serde_json::from_value(
        state["realizations"][record["realizationDigest"].as_str().unwrap()].clone(),
    )
    .unwrap();
    let readiness: DockerEnvironmentReadinessRegistration =
        serde_json::from_value(record["readiness"].clone()).unwrap();
    let generation = record["environmentGeneration"].as_u64().unwrap();
    let quota = RuntimeControllerQuota {
        max_environments: 2,
        max_running_environments: 2,
    };
    let profile = RegisteredEnvironmentProfile {
        contract_version: "3.0.0".into(),
        profile_id: realization.profile_id.clone(),
        runtime_id: realization.runtime_id.clone(),
        project_id: realization.project_id.clone(),
        generation: realization.profile_generation,
        backend_kind: Id::new(DOCKER_RUNTIME_BACKEND_KIND).unwrap(),
        realization_digest: realization.digest().unwrap(),
        project_quota: quota,
    };
    let expected = DockerControllerAdminResponse::Registered {
        profile_id: profile.profile_id.clone(),
        profile_generation: profile.generation,
        app_server_process_generation: readiness.app_server_process_generation,
    };
    for request in [
        DockerControllerAdminRequest::ReconcileEnvironment {
            plan_fingerprint: realization.plan_fingerprint.clone(),
            project_quota: quota,
            environment_generation: generation,
            readiness: readiness.clone(),
            resources: Box::new(resources.clone()),
        },
        DockerControllerAdminRequest::ImportEnvironment {
            profile,
            realization,
            environment_generation: generation,
            readiness,
            resources: Box::new(resources.clone()),
        },
    ] {
        let held = HeldDocker::install(fixture, "inspect");
        held.wait_entered();
        std::thread::scope(|scope| {
            let registering =
                scope.spawn(|| fixture.admin::<DockerControllerAdminResponse>(&request));
            std::thread::sleep(Duration::from_millis(100));
            assert_success(&held.action("step"));
            held.wait_entered();
            let start = std::time::Instant::now();
            let health: RuntimeControllerControlResponse =
                fixture.controller_request("request", &RuntimeControllerControlRequest::Health);
            assert!(matches!(
                health,
                RuntimeControllerControlResponse::Healthy { .. }
            ));
            assert!(start.elapsed() < Duration::from_secs(2));
            let start = std::time::Instant::now();
            let _: ProjectStatus = fixture.admin(&json!({
                "contractVersion":"5.0.0", "operation":"project-status", "runtimeId":fixture.installation_id,
                "projectId":resources.owner_id, "idempotencyKey":"status-during-registration"
            }));
            assert!(start.elapsed() < Duration::from_secs(2));
            assert!(!registering.is_finished());
            assert_success(&held.action("release"));
            assert_eq!(
                serde_json::to_value(registering.join().unwrap()).unwrap(),
                serde_json::to_value(&expected).unwrap()
            );
        });
        assert_success(&held.action("restore"));
        assert_eq!(
            serde_json::to_value(fixture.admin::<DockerControllerAdminResponse>(&request)).unwrap(),
            serde_json::to_value(&expected).unwrap()
        );
    }
    let edited = fixture.docker(
        &[
            "exec",
            resources.container_ownership.resource_id.as_str(),
            "cat",
            "/workspace/canary",
        ],
        None,
    );
    assert_success(&edited);
    assert_eq!(edited.stdout, b"edited-after-launch");
    eprintln!(
        "Native reconcile/import inspections preserve responsive status, registration identity and workspace edits"
    );
}

fn verify_environment_observation(
    fixture: &Fixture,
    resources: &spacesuit_provider_docker::DockerResourceSet,
) {
    use spacesuit_core::runtime_control::{
        ProjectStatus, RuntimeControllerControlRequest, RuntimeControllerControlResponse,
        RuntimeControllerOperation, RuntimeControllerOutcome, RuntimeControllerRemoteReceipt,
        RuntimeControllerRemoteRequest, RuntimeControllerRequest,
    };
    let request = RuntimeControllerRemoteRequest::Retained(RuntimeControllerRequest {
        contract_version: "3.0.0".into(),
        operation: RuntimeControllerOperation::ObserveEnvironment,
        runtime_id: Id::new(&fixture.installation_id).unwrap(),
        project_id: None,
        environment_id: resources.environment_id.clone(),
        profile_generation: None,
        expected_environment_generation: None,
        idempotency_key: Id::new("fixture-explicit-observation").unwrap(),
        retain_state: None,
    });
    let held = HeldDocker::install(fixture, "inspect");
    held.wait_entered();
    std::thread::scope(|scope| {
        let observing = scope.spawn(|| {
            fixture.controller_request::<RuntimeControllerControlResponse>(
                "request",
                &RuntimeControllerControlRequest::Runtime {
                    request: Box::new(request.clone()),
                },
            )
        });
        // Release the background inspection once. The queued request takes
        // precedence, and its Docker inspection is held again by the helper.
        std::thread::sleep(Duration::from_millis(100));
        assert_success(&held.action("step"));
        held.wait_entered();
        let started = std::time::Instant::now();
        let health: RuntimeControllerControlResponse =
            fixture.controller_request("request", &RuntimeControllerControlRequest::Health);
        assert!(matches!(
            health,
            RuntimeControllerControlResponse::Healthy { .. }
        ));
        assert!(started.elapsed() < Duration::from_secs(2));
        let started = std::time::Instant::now();
        let _: ProjectStatus = fixture.admin(&json!({
            "contractVersion":"5.0.0", "operation":"project-status", "runtimeId":fixture.installation_id,
            "projectId":resources.owner_id, "idempotencyKey":"status-during-explicit-observation"
        }));
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(!observing.is_finished());
        assert_success(&held.action("release"));
        let RuntimeControllerControlResponse::Runtime { receipt } = observing.join().unwrap()
        else {
            panic!("expected observation receipt");
        };
        receipt.validate_for_request(&request).unwrap();
        let RuntimeControllerRemoteReceipt::Retained(receipt) = *receipt else {
            unreachable!()
        };
        assert_eq!(receipt.outcome, RuntimeControllerOutcome::Observed);
        assert_eq!(receipt.running, Some(true));
        assert_eq!(receipt.environment_id, resources.environment_id);
    });
    assert_success(&held.action("restore"));
    let edited = fixture.docker(
        &[
            "exec",
            resources.container_ownership.resource_id.as_str(),
            "cat",
            "/workspace/canary",
        ],
        None,
    );
    assert_success(&edited);
    assert_eq!(edited.stdout, b"edited-after-launch");
    eprintln!(
        "Explicit observation leaves health/project status responsive and preserves the environment and edits"
    );
}

fn verify_service_recovery(
    fixture: &Fixture,
    resources: &spacesuit_provider_docker::DockerResourceSet,
    prior: &spacesuit_provider_docker::AppServerProcess,
    projects: &[serde_json::Value],
) -> spacesuit_provider_docker::AppServerProcess {
    use spacesuit_core::{
        backend::{Provider, ProviderRequest},
        runtime_control::{
            ProjectStatus, RuntimeControllerControlRequest, RuntimeControllerControlResponse,
        },
    };
    use spacesuit_provider_docker::{
        AppServerRequest, DockerEnvironmentReadinessRegistration, DockerFoundationRequest,
        DockerFoundationResponse, app_server_requests,
    };
    let container = resources.container_ownership.resource_id.as_str();
    let started_at = || {
        let result = fixture.docker(
            &["inspect", "--format", "{{.State.StartedAt}}", container],
            None,
        );
        assert_success(&result);
        result.stdout
    };
    let started = started_at();
    let capability = || {
        let RuntimeControllerControlResponse::Healthy { capability } =
            fixture.controller_request("request", &RuntimeControllerControlRequest::Health)
        else {
            panic!("expected healthy Controller");
        };
        capability
            .environments
            .into_iter()
            .find(|environment| environment.environment_id == resources.environment_id)
            .unwrap()
    };
    let held = HeldDocker::install(fixture, "inspect");
    held.wait_entered();
    assert_success(&fixture.docker(
        &[
            "exec",
            "--user",
            resources.runtime_user.as_str(),
            container,
            "/bin/sh",
            "-c",
            "kill -TERM \"$1\"",
            "sh",
            &prior.pid.unwrap().to_string(),
        ],
        None,
    ));
    let start = std::time::Instant::now();
    let current = capability();
    assert!(start.elapsed() < Duration::from_secs(2));
    let start = std::time::Instant::now();
    let _: ProjectStatus = fixture.admin(&json!({
        "contractVersion":"5.0.0", "operation":"project-status", "runtimeId":current.runtime_id,
        "projectId":current.project_id, "idempotencyKey":"status-during-service-inspection"
    }));
    assert!(start.elapsed() < Duration::from_secs(2));
    assert_success(&held.action("release"));
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        if capability().app_server_process_generation > prior.process_generation {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "service recovery did not complete"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_success(&held.action("restore"));
    assert_eq!(
        started_at(),
        started,
        "service recovery must not restart compute"
    );
    let state = fixture.backend_state();
    let record = &state["environments"][resources.environment_id.as_str()];
    let readiness: DockerEnvironmentReadinessRegistration =
        serde_json::from_value(record["readiness"].clone()).unwrap();
    let mut provider = DockerFoundationProvider::new(
        DockerTarget::new(DockerProduct::DockerDesktop, &fixture.docker_context).unwrap(),
    );
    let response = provider
        .invoke(ProviderRequest {
            operation_id: Id::new("recovery-inspect").unwrap(),
            idempotency_key: Id::new("recovery-inspect-key").unwrap(),
            intent_digest: Digest::of_text("recovery-inspect"),
            payload: DockerFoundationRequest::InspectAppServer(
                AppServerRequest::new(
                    resources.clone(),
                    readiness.app_server_instance_id,
                    readiness.app_server_process_generation,
                    readiness.app_server_runtime_digest,
                )
                .unwrap(),
            ),
        })
        .unwrap();
    let DockerFoundationResponse::AppServer(recovered) = response.payload else {
        panic!("expected recovered app-server");
    };
    assert!(recovered.running);
    assert_eq!(
        app_server_requests(
            &mut provider,
            resources,
            &recovered,
            &[("project/list", json!({"limit":100,"cursor":null}))]
        )
        .unwrap(),
        projects
    );
    let canary = fixture.docker(&["exec", container, "cat", "/workspace/canary"], None);
    assert_success(&canary);
    assert_eq!(canary.stdout, b"edited-after-launch");
    eprintln!(
        "Background inspection remains responsive; service recovery preserves compute, workspace edits and the official project"
    );
    recovered
}

fn verify_retained_lifecycle(
    fixture: &Fixture,
    resources: &spacesuit_provider_docker::DockerResourceSet,
    process: &spacesuit_provider_docker::AppServerProcess,
    environment_id: &Id,
    projects: &[serde_json::Value],
    hold_inspection: bool,
) {
    use spacesuit_core::{
        backend::{Provider, ProviderRequest},
        runtime_control::{
            RUNTIME_CONTROLLER_CONTRACT_VERSION, RuntimeControllerControlRequest,
            RuntimeControllerControlResponse, RuntimeControllerOperation, RuntimeControllerOutcome,
            RuntimeControllerRemoteReceipt, RuntimeControllerRemoteRequest,
            RuntimeControllerRequest,
        },
    };
    use spacesuit_provider_docker::{
        AppServerRequest, DockerEnvironmentReadinessRegistration, DockerFoundationRequest,
        DockerFoundationResponse, DockerResourceSet, app_server_requests,
    };
    let container = resources.container_ownership.resource_id.as_str();
    assert_success(&fixture.docker(
        &[
            "exec",
            "-i",
            "--user",
            resources.runtime_user.as_str(),
            container,
            "tee",
            "/home/developer/.codex/retained-canary",
        ],
        Some(b"retained-codex-home".to_vec()),
    ));
    let capability = || {
        let RuntimeControllerControlResponse::Healthy { capability } =
            fixture.controller_request("request", &RuntimeControllerControlRequest::Health)
        else {
            panic!("expected Controller health snapshot")
        };
        capability.validate().unwrap();
        assert_eq!(capability.environments.len(), 1);
        let environment = capability.environments.into_iter().next().unwrap();
        assert_eq!(&environment.environment_id, environment_id);
        environment
    };
    let request = |operation, key: &str| {
        let current = capability();
        RuntimeControllerRemoteRequest::Retained(RuntimeControllerRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.into(),
            operation,
            runtime_id: current.runtime_id,
            project_id: Some(current.project_id),
            environment_id: current.environment_id,
            profile_generation: Some(current.profile_generation),
            expected_environment_generation: Some(current.environment_generation),
            idempotency_key: Id::new(key).unwrap(),
            retain_state: (operation == RuntimeControllerOperation::StopEnvironment)
                .then_some(true),
        })
    };
    let invoke = |request: &RuntimeControllerRemoteRequest| {
        let RuntimeControllerControlResponse::Runtime { receipt } = fixture.controller_request(
            "request",
            &RuntimeControllerControlRequest::Runtime {
                request: Box::new(request.clone()),
            },
        ) else {
            panic!("expected retained lifecycle response")
        };
        receipt.validate_for_request(request).unwrap();
        let RuntimeControllerRemoteReceipt::Retained(receipt) = *receipt else {
            panic!("expected retained lifecycle receipt")
        };
        receipt
    };
    assert!(capability().running);
    assert!(capability().restart_supported);
    let stop = request(RuntimeControllerOperation::StopEnvironment, "fixture-stop");
    // Stopping compute cannot depend on an agent responding or reporting Idle.
    assert_success(&fixture.docker(
        &[
            "exec",
            "--user",
            resources.runtime_user.as_str(),
            container,
            "kill",
            "-STOP",
            &process.pid.unwrap().to_string(),
        ],
        None,
    ));
    // Hold only this disposable Controller's Docker stop command. Exercise the
    // actual sockets while its worker is blocked, without any product test hook.
    let held = HeldDocker::install(fixture, if hold_inspection { "inspect" } else { "stop" });
    if hold_inspection {
        held.wait_entered();
    }
    let stopped = std::thread::scope(|scope| {
        let first = scope.spawn(|| invoke(&stop));
        if !hold_inspection {
            held.wait_entered();
        }
        let replay = scope.spawn(|| invoke(&stop));
        let started = std::time::Instant::now();
        assert!(
            capability().running,
            "health reports the last committed state"
        );
        assert!(started.elapsed() < Duration::from_secs(2));
        let RuntimeControllerRemoteRequest::Retained(request) = &stop else {
            unreachable!()
        };
        let started = std::time::Instant::now();
        let _: spacesuit_core::runtime_control::ProjectStatus = fixture.admin(&json!({
            "contractVersion":"5.0.0", "operation":"project-status", "runtimeId":request.runtime_id,
            "projectId":request.project_id, "idempotencyKey":"status-during-stop"
        }));
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(
            !first.is_finished() && !replay.is_finished(),
            "both callers await the final retained result"
        );
        assert_success(&held.action("release"));
        let result = first.join().unwrap();
        assert_eq!(replay.join().unwrap(), result);
        result
    });
    let calls = held.action("calls");
    assert_success(&calls);
    assert_eq!(calls.stdout, b"s", "concurrent replay shares the same stop");
    assert_success(&held.action("restore"));
    assert_eq!(stopped.outcome, RuntimeControllerOutcome::StoppedRetained);
    assert_eq!(stopped.running, Some(false));
    assert_eq!(stopped.retained_workspace, Some(true));
    assert_eq!(stopped.retained_codex_home, Some(true));
    fixture.restart_controller();
    assert!(!capability().running);
    let actual = fixture.docker(
        &["inspect", "--format", "{{.State.Running}}", container],
        None,
    );
    assert_success(&actual);
    assert_eq!(String::from_utf8(actual.stdout).unwrap().trim(), "false");
    assert_eq!(invoke(&stop), stopped);

    let restart = request(
        RuntimeControllerOperation::RestartEnvironment,
        "fixture-restart",
    );
    let restarted = invoke(&restart);
    assert_eq!(restarted.outcome, RuntimeControllerOutcome::Restarted);
    assert_eq!(restarted.running, Some(true));
    assert!(capability().running);
    let state = fixture.backend_state();
    let record = &state["environments"][environment_id.as_str()];
    let resumed_resources: DockerResourceSet =
        serde_json::from_value(record["resources"].clone()).unwrap();
    assert_eq!(&resumed_resources, resources);
    for (path, expected) in [
        ("/workspace/canary", "edited-after-launch"),
        (
            "/home/developer/.codex/retained-canary",
            "retained-codex-home",
        ),
    ] {
        let actual = fixture.docker(&["exec", container, "cat", path], None);
        assert_success(&actual);
        assert_eq!(actual.stdout, expected.as_bytes());
    }
    let readiness: DockerEnvironmentReadinessRegistration =
        serde_json::from_value(record["readiness"].clone()).unwrap();
    let mut provider = DockerFoundationProvider::new(
        DockerTarget::new(DockerProduct::DockerDesktop, &fixture.docker_context).unwrap(),
    );
    let inspect = || ProviderRequest {
        operation_id: Id::new("retained-inspect").unwrap(),
        idempotency_key: Id::new("retained-inspect-key").unwrap(),
        intent_digest: Digest::of_text("retained-inspect"),
        payload: DockerFoundationRequest::InspectAppServer(
            AppServerRequest::new(
                resources.clone(),
                readiness.app_server_instance_id.clone(),
                readiness.app_server_process_generation,
                readiness.app_server_runtime_digest.clone(),
            )
            .unwrap(),
        ),
    };
    let DockerFoundationResponse::AppServer(process) = provider.invoke(inspect()).unwrap().payload
    else {
        panic!("expected restarted app-server")
    };
    assert!(process.running);
    assert_eq!(
        app_server_requests(
            &mut provider,
            resources,
            &process,
            &[("project/list", json!({"limit":100,"cursor":null}))]
        )
        .unwrap(),
        projects
    );
    fixture.restart_controller();
    assert_eq!(invoke(&restart), restarted);
    // A replayed stop reports its original result; it must not stop newer work.
    assert_eq!(invoke(&stop), stopped);
    let DockerFoundationResponse::AppServer(replayed) = provider.invoke(inspect()).unwrap().payload
    else {
        panic!("expected replayed app-server")
    };
    assert!(replayed.running);
    assert_eq!(replayed.pid, process.pid);
    eprintln!(
        "Retained stop stays stopped; explicit restart preserves compute, saved files and official project; request replay has no repeated effects"
    );
}

// TC-CON-HOST-CONTROL-003 C02/C09, TC-INT-HOST-CONTROL-001 I16 and
// TC-SEC-HOST-CONTROL-001 S01/S04: real private transport and process restart.
// Complete create/delete cycles release applied inputs before unregistering.
#[test]
#[ignore = "requires a fresh task-owned Controller in SPACESUIT_WP024_FIXTURE"]
fn live_controller_launch_cycles_release_inputs_and_resources() {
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
        "container":{"engine":{"host":"deny"}},
        "seed":{"files":[{"source":"publication-copy","target":"/workspace/canary"}]},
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

        fixture.restart_controller();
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
        let resources = fixture.launch_ready(
            project.as_str(),
            receipt.definition_revision.unwrap(),
            &format!("cycle-{cycle}"),
        );
        let file = fixture.docker(
            &[
                "exec",
                resources.container_ownership.resource_id.as_str(),
                "cat",
                "/workspace/canary",
            ],
            None,
        );
        assert_success(&file);
        assert_eq!(file.stdout, payload);
        delete_registered_environment(&fixture, &resources);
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

// TC-INT-HOST-CONTROL-001 I11: unavailable inputs fail before environment
// allocation, retain their exact typed reason, and do not recreate host paths.
#[test]
#[ignore = "requires a fresh task-owned Controller in SPACESUIT_WP024_FIXTURE"]
fn live_controller_preserves_failure_reason_for_unavailable_inputs() {
    use spacesuit_core::{
        environment::Platform,
        projections::{compile_recorded_projection_manifest, prepare_projection_set},
        runtime_control::{
            PreparedProjectPublication, RuntimeControllerQuota, RuntimeLaunchReason,
            RuntimeLaunchStage,
        },
    };
    use spacesuit_provider_docker::DockerControllerAdminResponse;
    let fixture = Fixture::load();
    fixture.check_controller();
    let root = std::path::Path::new(&fixture.engine_canary_source)
        .parent()
        .unwrap();
    let source = root.join("availability-canary");
    assert!(!source.exists());
    std::fs::write(&source, fixture.installation_id.as_bytes()).unwrap();
    for (kind, reason) in [
        ("image", RuntimeLaunchReason::ImageUnavailable),
        ("file", RuntimeLaunchReason::InputUnavailable),
    ] {
        let project = format!("{}-{kind}", fixture.installation_id);
        let configuration = ConfigurationDocument::from_yaml_bytes(
            &serde_json::to_vec(&json!({
                "schema_version":"1", "project":{"name":project}, "workspace":{"mode":"local-only"},
                "container":{"engine":{"host":"deny"}},
                "mounts":{"read_only":[{"source":source,"target":"/workspace/reference"}]}
            }))
            .unwrap(),
        )
        .unwrap();
        let prepared = prepare_projection_set(
            compile_recorded_projection_manifest(
                &configuration,
                Digest::of_text("fixture-plan"),
                configuration.configuration_digest(),
            )
            .unwrap(),
            root,
        )
        .unwrap();
        let image = if kind == "image" {
            Digest::of_text(&project)
        } else {
            fixture.base_image.clone()
        };
        let mut captured = PreparedProjectPublication::capture(
            Id::new(&fixture.installation_id).unwrap(),
            &configuration,
            image,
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
        let published = fixture.publish(&captured);
        if kind == "file" {
            std::fs::remove_file(&source).unwrap();
        }
        drop(captured);
        drop(prepared);
        let create = json!({"kind":"launch-runtime", "request":{
            "contractVersion":"5.0.0", "operation":"create-runtime-environment", "runtimeId":fixture.installation_id,
            "projectId":project,"definitionRevision":published.definition_revision.unwrap(), "idempotencyKey":format!("create-{kind}")
        }});
        let DockerControllerAdminResponse::RuntimeLaunch { receipt: admitted } =
            fixture.admin(&create)
        else {
            panic!("expected launch admission")
        };
        let status = json!({"kind":"runtime-launch-status", "request":{
            "contractVersion":"5.0.0", "operation":"observe-operation", "runtimeId":fixture.installation_id,
            "projectId":project, "operationId":admitted.operation_id,"idempotencyKey":format!("observe-{kind}")
        }});
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        let failed = loop {
            let DockerControllerAdminResponse::RuntimeLaunch { receipt } = fixture.admin(&status)
            else {
                panic!("expected launch status")
            };
            if let Some(observed) = receipt.reason {
                assert_eq!(observed, reason);
                break receipt;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "input failure did not settle"
            );
            std::thread::sleep(Duration::from_millis(100));
        };
        assert_eq!(failed.reason, Some(reason));
        failed.validate_for_session(false).unwrap();
        assert_eq!(failed.environment_id, admitted.environment_id);
        fixture.restart_controller();
        let DockerControllerAdminResponse::RuntimeLaunch { receipt: replayed } =
            fixture.admin(&status)
        else {
            panic!("expected failure replay")
        };
        assert_eq!(replayed, failed);
        let _: DockerControllerAdminResponse = fixture.admin(&json!({"kind":"cancel-runtime-launch", "request":{
            "contractVersion":"5.0.0", "operation":"cancel-runtime-environment", "runtimeId":fixture.installation_id,
            "projectId":project, "operationId":admitted.operation_id, "idempotencyKey":format!("cancel-{kind}")
        }}));
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        loop {
            let DockerControllerAdminResponse::RuntimeLaunch { receipt } = fixture.admin(&status)
            else {
                panic!("expected cancellation status")
            };
            if receipt.stage == RuntimeLaunchStage::FailedNoEffect {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "cancellation did not prove absence"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
        for resource in ["container", "network", "volume"] {
            let mut args = vec![resource, "ls", "--quiet"];
            if resource == "container" {
                args.push("--all");
            }
            let owner = format!("label=dev.spacesuit.owner={project}");
            args.extend(["--filter", &owner]);
            let remaining = fixture.docker(&args, None);
            assert_success(&remaining);
            assert!(remaining.stdout.is_empty());
        }
    }
    assert!(!source.exists(), "missing mount source must remain absent");
    assert_eq!(
        std::fs::read(&fixture.engine_canary_source).unwrap(),
        fixture.installation_id.as_bytes()
    );
}

// TC-CON-HOST-CONTROL-003 C07 / TC-INT-HOST-CONTROL-001 I15:
// registered live files propagate both ways; copied auth remains independent.
#[cfg(windows)]
#[test]
#[ignore = "requires a fresh task-owned Controller in SPACESUIT_WP024_FIXTURE"]
fn live_controller_preserves_live_and_copied_auth_files() {
    use spacesuit_core::{
        environment::Platform,
        projections::{
            AuthenticationCapture, capture_authentication, compile_recorded_projection_manifest,
            prepare_projection_set,
        },
        runtime_control::{PreparedProjectPublication, RuntimeControllerQuota},
    };
    let fixture = Fixture::load();
    fixture.check_controller();
    let source = std::path::Path::new(&fixture.engine_canary_source);
    assert_eq!(
        std::fs::read(source).unwrap(),
        fixture.installation_id.as_bytes()
    );
    let auth_source = source.parent().unwrap().join("auth-canary");
    assert!(
        !auth_source.exists(),
        "fixture must own a fresh auth canary"
    );
    let initial = br#"{"OPENAI_API_KEY":"synthetic-initial-canary"}"#;
    let host_update = br#"{"OPENAI_API_KEY":"synthetic-host-canary"}"#;
    let container_update = br#"{"OPENAI_API_KEY":"synthetic-container-canary"}"#;
    let mut provider = DockerFoundationProvider::new(
        DockerTarget::new(DockerProduct::DockerDesktop, &fixture.docker_context).unwrap(),
    );
    for copy in [false, true] {
        std::fs::write(&auth_source, initial).unwrap();
        let project = if copy {
            format!("{}-copy", fixture.installation_id)
        } else {
            fixture.installation_id.clone()
        };
        let mut auth = json!({"file":auth_source});
        if copy {
            auth["mode"] = json!("copy");
        }
        let configuration = ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&json!({
            "schema_version":"1", "project":{"name":project}, "workspace":{"mode":"local-only"},
            "container":{"engine":{"host":"deny"}}, "authentication":{"codex":auth},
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
        let intent = prepared.authentication.as_ref().unwrap();
        let auth_target = intent.target_path().to_owned();
        let snapshot = if copy {
            let AuthenticationCapture::Available(snapshot) =
                capture_authentication(intent.clone(), None)
            else {
                panic!("synthetic auth capture unavailable");
            };
            Some(snapshot)
        } else {
            None
        };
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
            snapshot.as_ref(),
        )
        .unwrap();
        provider
            .resolve_runtime_live_sources(&mut captured)
            .unwrap();
        assert_eq!(prepared.mounts, original_bindings);
        let publication = fixture.publish(&captured);
        drop(captured);
        drop(prepared);
        drop(snapshot);
        if copy {
            std::fs::remove_file(&auth_source).unwrap();
        }
        let resources = fixture.launch_ready(
            &project,
            publication.definition_revision.unwrap(),
            &format!("auth-create-{project}"),
        );
        let container = resources.container_ownership.resource_id.as_str();
        let read_auth = || {
            let read = fixture.docker(&["exec", container, "cat", &auth_target], None);
            assert_success(&read);
            read.stdout
        };
        assert_eq!(read_auth(), initial);
        std::fs::write(&auth_source, host_update).unwrap();
        assert_eq!(
            read_auth(),
            if copy {
                initial.as_slice()
            } else {
                host_update.as_slice()
            }
        );
        assert_success(&fixture.docker(
            &[
                "exec",
                "-i",
                "--user",
                resources.runtime_user.as_str(),
                container,
                "tee",
                &auth_target,
            ],
            Some(container_update.to_vec()),
        ));
        assert_eq!(read_auth(), container_update);
        assert_eq!(
            std::fs::read(&auth_source).unwrap(),
            if copy {
                host_update.as_slice()
            } else {
                container_update.as_slice()
            }
        );
        let readonly = fixture.docker(
            &[
                "exec",
                "-i",
                "--user",
                resources.runtime_user.as_str(),
                container,
                "tee",
                "/workspace/readonly",
            ],
            Some(b"must-not-write".to_vec()),
        );
        assert_ne!(
            readonly.process,
            NativeProcessTermination::Exit { exit_code: 0 }
        );
        fixture.restart_controller();
        assert_eq!(read_auth(), container_update);
        delete_registered_environment(&fixture, &resources);
        assert_eq!(
            std::fs::read(&auth_source).unwrap(),
            if copy {
                host_update.as_slice()
            } else {
                container_update.as_slice()
            }
        );
    }
    std::fs::remove_file(auth_source).unwrap();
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
