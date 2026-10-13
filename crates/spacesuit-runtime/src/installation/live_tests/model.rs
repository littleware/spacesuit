//! TC-ACC-BACKEND-KUBERNETES-001: K04/K05/K07 subset, selected real authentication,
//! model work through the public headless command with forced bypass, and
//! upstream thread reuse after restart.
//! K23 adds Controller-owned idle activation and managed app-server continuation.
use super::*;
mod controller_loss;
mod external_kubernetes;
mod image_replacement;
mod live_inputs;
mod strong;
mod strong_tamper;
mod system_upgrade;
mod update;
use serde_json::{Value, json};

const MODEL_OUTPUT_BYTES: u64 = 4 * 1024 * 1024;
const TEST_SOURCE: &str = "import unittest\nfrom total import total\n\nclass TotalTests(unittest.TestCase):\n    def test_sum(self):\n        self.assertEqual(total([2, 3]), 5)\n        self.assertEqual(total([]), 0)\n        self.assertEqual(total([-4, 7, 1]), 4)\n\nif __name__ == '__main__':\n    unittest.main()\n";

pub(super) fn model_command(project: &Id, thread: Option<&str>, prompt: &str) -> String {
    let cli = setting("SPACESUIT_K8S_TEST_CLI");
    let output_limit = MODEL_OUTPUT_BYTES.to_string();
    let mut args = vec![
        "codex",
        "--registered-project",
        project.as_str(),
        "--timeout-seconds",
        "240",
        "--maximum-buffered-bytes",
        &output_limit,
        "--maximum-retained-bytes",
        &output_limit,
        "--format",
        "jsonl",
        "--stdin",
    ];
    if let Some(thread) = thread {
        args.extend(["--", "resume", thread]);
    }
    // Upstream output is a private data plane. Retain it only in process and
    // report bounded status, never model text, authentication or a transcript.
    let outcome = fixture_command(&cli, &args)
        .run_supervised_secret(
            zeroize::Zeroizing::new(prompt.as_bytes().to_vec()),
            SupervisionLimits::new(
                MODEL_OUTPUT_BYTES,
                MODEL_OUTPUT_BYTES,
                Duration::from_secs(300),
            )
            .unwrap(),
            CancellationToken::default(),
        )
        .unwrap();
    assert_eq!(
        outcome.termination,
        SupervisedTermination::Natural,
        "model command did not complete within its bound"
    );
    assert_eq!(
        outcome.process,
        NativeProcessTermination::Exit { exit_code: 0 },
        "official model command failed; private output was not retained"
    );
    let mut started = None;
    let mut completed = false;
    for line in outcome
        .stdout
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
    {
        let envelope: Value = serde_json::from_slice(line).expect("public headless JSONL event");
        assert!(
            envelope["schema"] == "spacesuit.codex-event/v1",
            "public headless event schema did not match"
        );
        if envelope["kind"] != "upstream-event" {
            continue;
        }
        let event = &envelope["payload"];
        match event["type"].as_str() {
            Some("thread.started") => {
                assert!(started.is_none(), "multiple upstream threads started");
                started = event["thread_id"].as_str().map(str::to_owned);
            }
            Some("turn.completed") => completed = true,
            Some("turn.failed" | "error") => {
                panic!("official model task failed; private event was not retained")
            }
            _ => {}
        }
    }
    assert!(completed, "upstream completion was not observed");
    started.expect("actual upstream thread identity")
}

pub(super) fn exec(project: &Id, argv: &[&str], success: bool) -> Vec<u8> {
    let output_limit = MODEL_OUTPUT_BYTES.to_string();
    let mut args = vec![
        "exec",
        "--registered-project",
        project.as_str(),
        "--timeout-seconds",
        "240",
        "--maximum-buffered-bytes",
        &output_limit,
        "--maximum-retained-bytes",
        &output_limit,
        "--",
    ];
    args.extend_from_slice(argv);
    command(&setting("SPACESUIT_K8S_TEST_CLI"), &args, success)
}

pub(super) fn register_model_project(
    fixture: &InstalledFixture,
    project: &Id,
    network: &str,
    attribution: Option<&str>,
) -> crate::PreparedProject {
    register_model_project_with_kubeconfig(fixture, project, network, attribution, None)
}

fn register_model_project_with_kubeconfig(
    fixture: &InstalledFixture,
    project: &Id,
    network: &str,
    attribution: Option<&str>,
    kubeconfig: Option<&Path>,
) -> crate::PreparedProject {
    let auth_file = setting("SPACESUIT_K8S_CODEX_AUTH_FILE");
    let mut configuration = json!({
        "schema_version":"1", "project":{"name":project}, "runtime":fixture.runtime.name,
        "workspace":{"mode":"local-only"}, "authentication":{"codex":{"file":auth_file,"mode":"copy"}},
        "container":{"engine":{"host":"deny","private":{"enabled":false}}},
        "network":{"mode":network}, "agents":{"codex":{"auto_update":false}}
    });
    if let Some(attribution) = attribution {
        configuration["agents"]["codex"]["commit_attribution"] = json!(attribution);
    }
    if let Some(source) = kubeconfig {
        configuration["kubeconfig"] = json!({
            "context":"k28-selected",
            "seed":{"enabled":true,"mode":"config","source":source},
            "rewrite_loopback":{"enabled":true,"host":"host.docker.internal","tls_server_name":"127.0.0.1"}
        });
    }
    let configuration =
        ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&configuration).unwrap())
            .unwrap();
    register_model_configuration(fixture, configuration, &std::env::current_dir().unwrap())
}

fn register_model_configuration(
    fixture: &InstalledFixture,
    configuration: ConfigurationDocument,
    root: &Path,
) -> crate::PreparedProject {
    let configuration = configuration
        .with_kubernetes_backend(&fixture.deployment.backend_configuration().unwrap())
        .unwrap();
    let mounts = spacesuit_core::projections::prepare_live_mounts(&configuration, root).unwrap();
    let discovery = fixture
        .client
        .discover_runtime(&fixture.deployment)
        .unwrap();
    let sources = fixture
        .client
        .prepare_source_bindings(&fixture.deployment, &mounts)
        .unwrap();
    let binding = discovery
        .plan_binding(&fixture.deployment, &sources)
        .unwrap();
    let now = jiff::Timestamp::now();
    let observed_at = now.to_string();
    let backend = discovery
        .capabilities(
            &configuration,
            &observed_at,
            &(now + Duration::from_secs(3600)).to_string(),
        )
        .unwrap();
    let selector = OperationalSelector::policy_for_project(configuration.project_id()).unwrap();
    let target_claims = projection_target_claims(&configuration).unwrap();
    let plan = compile_resolved_plan(
        &configuration,
        &CompilationInputs {
            selector: &selector,
            backend: &backend,
            provider_binding: Some(&binding),
            target_claims: &target_claims,
            reserved_target_claims: &[],
            observed_now: &observed_at,
            git_context_resolutions: &[],
            owner_command_bindings: &[],
            owner_command_consents: &[],
        },
    )
    .unwrap();
    let mut prepared = crate::PreparedProject {
        runtime_id: fixture.runtime.runtime_id.clone(),
        target_fingerprint: fixture.runtime.target.fingerprint().clone(),
        workspace: spacesuit_core::workspace::prepare_workspace(&configuration, &plan).unwrap(),
        projections: prepare_projection_set(
            compile_projection_manifest(&configuration, &plan).unwrap(),
            root,
        )
        .unwrap(),
        configuration,
        plan_fingerprint: plan.fingerprint().clone(),
        plan,
        image: ContainerImage::new(setting("SPACESUIT_K8S_NETWORK_TEST_IMAGE")).unwrap(),
        codex_image_refresh_allowed: false,
        authentication: None,
        codex_egress: None,
        dev_container_attach: DevContainerAttachIdentity::for_project_root(root).unwrap(),
        project_quota: fixture.deployment.quotas,
    };
    assert!(
        prepared.projections.mounts == mounts,
        "prepared live mount selection changed"
    );
    prepared.capture_authentication().unwrap();
    if spacesuit_core::projections::configured_authentication_delivery(&prepared.configuration)
        .unwrap()
        == Some(spacesuit_core::projections::AuthenticationDelivery::Copy)
    {
        assert!(
            prepared.authentication.is_some(),
            "selected Codex sign-in is unavailable"
        );
    }
    prepared
        .validate(&fixture.runtime.runtime_id, &fixture.runtime.target)
        .unwrap();
    let administration =
        crate::KubernetesControllerAdministration::for_runtime(&fixture.runtime).unwrap();
    crate::native_kubernetes::publish_sources(&administration, &prepared, false).unwrap();
    let request = ControllerAdminRequest::RegisterProject {
        project: Box::new(prepared),
    };
    assert!(matches!(
        administration.controller_admin(&request).unwrap(),
        ControllerAdminResponse::ProjectRegistered { .. }
    ));
    let ControllerAdminRequest::RegisterProject { project } = request else {
        unreachable!()
    };
    *project
}

#[test]
#[ignore = "requires idle local k3d, imported pins, public CLI and an explicitly selected signed-in Codex authentication file"]
fn registered_model_work_preserves_thread_through_restart_and_idle_update() {
    let fixture = installed_fixture("wp026-model-command", false);
    let project = fixture
        .runtime
        .bind_project(Id::new("wp026-model-selection").unwrap());
    assert!(
        fixture
            .store
            .read_project_runtime(&project.project_id)
            .unwrap()
            .is_none()
    );
    fixture.store.write_project_runtime(&project).unwrap();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        register_model_project(&fixture, &project.project_id, "default-allow", None);
        command(
            &setting("SPACESUIT_K8S_TEST_CLI"),
            &[
                "launch",
                "--registered-project",
                project.project_id.as_str(),
                "--format",
                "json",
            ],
            true,
        );
        exec(
            &project.project_id,
            &["sudo", "apk", "add", "--no-cache", "python3"],
            true,
        );
        exec(
            &project.project_id,
            &[
                "/bin/sh",
                "-c",
                "set -eu; printf '%s\n' 'def total(values):' '    return sum(values[:-1])' > /workspace/total.py; printf '%s' \"$1\" > /workspace/test_total.py; git -C /workspace add total.py test_total.py; git -C /workspace -c user.name=Fixture -c user.email=fixture@example.invalid commit -qm fixture",
                "create-fixture",
                TEST_SOURCE,
            ],
            true,
        );
        exec(
            &project.project_id,
            &["python3", "-m", "unittest", "-v"],
            false,
        );
        let tests_digest = exec(
            &project.project_id,
            &["sha256sum", "/workspace/test_total.py"],
            true,
        );
        let thread = model_command(
            &project.project_id,
            None,
            "Fix total.py so total returns the sum of all supplied values. Keep the change minimal, do not edit test_total.py, and run python3 -m unittest -v.",
        );
        exec(
            &project.project_id,
            &["python3", "-m", "unittest", "-v"],
            true,
        );
        assert_eq!(
            exec(
                &project.project_id,
                &["sha256sum", "/workspace/test_total.py"],
                true
            ),
            tests_digest
        );
        let first_change = exec(
            &project.project_id,
            &["sha256sum", "/workspace/total.py"],
            true,
        );
        let before_claims = claims(&fixture.deployment);
        let before = kubectl(&[
            "get",
            "pods",
            "-n",
            fixture.deployment.workload_namespace.name.as_str(),
        ]);
        let pod_uid = before["items"][0]["metadata"]["uid"].clone();
        eprintln!(
            "model check: public headless Codex with forced bypass changed the fixture and independent tests passed"
        );
        command(
            &setting("SPACESUIT_K8S_TEST_CLI"),
            &[
                "stop",
                "--project",
                project.project_id.as_str(),
                "--session",
                "default",
                "--format",
                "json",
            ],
            true,
        );
        command(
            &setting("SPACESUIT_K8S_TEST_CLI"),
            &[
                "launch",
                "--registered-project",
                project.project_id.as_str(),
                "--format",
                "json",
            ],
            true,
        );
        assert_eq!(claims(&fixture.deployment), before_claims);
        let after = kubectl(&[
            "get",
            "pods",
            "-n",
            fixture.deployment.workload_namespace.name.as_str(),
        ]);
        assert_ne!(after["items"][0]["metadata"]["uid"], pod_uid);
        assert_eq!(
            exec(
                &project.project_id,
                &["sha256sum", "/workspace/total.py"],
                true
            ),
            first_change
        );
        exec(
            &project.project_id,
            &["python3", "-m", "unittest", "-v"],
            true,
        );
        let resumed = model_command(
            &project.project_id,
            Some(&thread),
            "Extend total.py with an optional keyword-only start argument defaulting to zero, added to the total. Do not edit test_total.py. Run the existing tests and check total([2, 3], start=7) == 12.",
        );
        assert_eq!(resumed, thread);
        assert_ne!(
            exec(
                &project.project_id,
                &["sha256sum", "/workspace/total.py"],
                true
            ),
            first_change
        );
        assert_eq!(
            exec(
                &project.project_id,
                &["sha256sum", "/workspace/test_total.py"],
                true
            ),
            tests_digest
        );
        exec(
            &project.project_id,
            &["python3", "-m", "unittest", "-v"],
            true,
        );
        exec(
            &project.project_id,
            &[
                "python3",
                "-c",
                "from total import total; assert total([2,3], start=7)==12; assert total([], start=4)==4",
            ],
            true,
        );
        eprintln!(
            "model check: same upstream thread made a second verified edit after Pod replacement; installed Python and exact claims survived"
        );
        update::continue_after_idle_update(&fixture, &project.project_id, &thread);
    }));
    if result.is_ok() {
        remove_command(&fixture.runtime.name, &["--retain-state", "--yes"]);
    }
    let removed = remove_command(&fixture.runtime.name, &["--yes"]);
    assert_eq!(removed["complete"], true);
    assert!(
        load(&fixture.store, &fixture.runtime.name)
            .unwrap()
            .is_none()
    );
    assert!(
        fixture
            .store
            .read_project_runtime(&project.project_id)
            .unwrap()
            .is_none()
    );
    result.expect("real model fixture failed; owned runtime was removed");
}
