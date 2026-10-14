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

#[cfg(windows)]
fn verify_terminal_resize(alias: &str) {
    use base64::Engine;
    let working = std::env::temp_dir().join(unique_id("spacesuit-tty").unwrap().as_str());
    std::fs::create_dir(&working).unwrap();
    let result_path = working.join("result.json");
    let adapter = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/installation/live_tests/clients/ssh-resize.ps1");
    let quote = |text: &str| format!("'{}'", text.replace('\'', "''"));
    let inner = format!(
        "& {} -SshAlias {} -ResultPath {}; exit $LASTEXITCODE",
        quote(adapter.to_str().unwrap()),
        quote(alias),
        quote(result_path.to_str().unwrap())
    );
    let encoded = base64::engine::general_purpose::STANDARD.encode(
        inner
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>(),
    );
    let wrapper = format!(
        "$ErrorActionPreference='Stop'; $child=$null; try {{ $child=Start-Process -FilePath (Get-Process -Id $PID).Path -ArgumentList @('-NoLogo','-NoProfile','-EncodedCommand','{encoded}') -WorkingDirectory {} -WindowStyle Hidden -PassThru; if (-not $child.WaitForExit(105000)) {{ throw 'Terminal adapter deadline expired' }}; exit $child.ExitCode }} finally {{ if ($child -and -not $child.HasExited) {{ $child.Kill($true); $null=$child.WaitForExit(5000) }}; if ($child) {{ $child.Dispose() }} }}",
        quote(working.to_str().unwrap())
    );
    let outcome = fixture_command("pwsh", &["-NoLogo", "-NoProfile", "-Command", &wrapper])
        .run_supervised_secret(
            zeroize::Zeroizing::default(),
            SupervisionLimits::new(65536, 65536, Duration::from_secs(120)).unwrap(),
            CancellationToken::default(),
        )
        .unwrap();
    let bytes = std::fs::read(&result_path);
    if bytes.is_ok() {
        std::fs::remove_file(&result_path).unwrap();
    }
    std::fs::remove_dir(&working).expect("owned terminal result cleanup failed");
    let result: Value = serde_json::from_slice(&bytes.expect("terminal result missing")).unwrap();
    eprintln!("K05 native SSH terminal: {result}");
    assert_eq!(outcome.termination, SupervisedTermination::Natural);
    assert_eq!(
        outcome.process,
        NativeProcessTermination::Exit { exit_code: 0 }
    );
    assert_eq!(result["passed"], true);
    assert_eq!(result["sameShell"], true);
    assert_eq!(result["forcedCleanup"], false);
}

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
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    register_model_configuration(fixture, configuration, root)
}

fn register_model_configuration(
    fixture: &InstalledFixture,
    configuration: ConfigurationDocument,
    root: &Path,
) -> crate::PreparedProject {
    // Only registry lookup is supplied by the imported private candidate.
    // Configuration, projections, authentication and validation use native preparation.
    let (prepared, administration) =
        crate::native_kubernetes::prepare_project_with_image_resolver::<Box<dyn std::error::Error>>(
            root,
            configuration,
            &fixture.runtime,
            false,
            |_| ImagePin::new(setting("SPACESUIT_K8S_NETWORK_TEST_IMAGE")).map_err(Into::into),
        )
        .unwrap();
    if spacesuit_core::projections::configured_authentication_delivery(&prepared.configuration)
        .unwrap()
        == Some(spacesuit_core::projections::AuthenticationDelivery::Copy)
    {
        assert!(
            prepared.authentication.is_some(),
            "selected Codex sign-in is unavailable"
        );
    }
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
    use spacesuit_provider_kubernetes::{KubernetesRuntimeProvider, ResourceKind, ResourceScope};
    use std::time::Instant;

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
        let prepared = register_model_project(&fixture, &project.project_id, "default-allow", None);
        let launch: Value = serde_json::from_slice(&command(
            &setting("SPACESUIT_K8S_TEST_CLI"),
            &[
                "launch",
                "--registered-project",
                project.project_id.as_str(),
                "--format",
                "json",
            ],
            true,
        ))
        .unwrap();
        assert_eq!(launch["state"], "ready");
        #[cfg(windows)]
        verify_terminal_resize(launch["desktopSshHost"].as_str().unwrap());
        exec(
            &project.project_id,
            &["sudo", "apk", "add", "--no-cache", "python3"],
            true,
        );
        exec(
            &project.project_id,
            &[
                "sudo",
                "python3",
                "-c",
                "import errno, os\ntry:\n    os.mkdir('/spacesuit-k07-root')\nexcept OSError as error:\n    assert error.errno == errno.EROFS\nelse:\n    raise AssertionError('top-level directory creation succeeded')",
            ],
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
        let environment = Id::new(
            spacesuit_core::environment::derive_environment_id(
                project.project_id.as_str(),
                &Default::default(),
            )
            .unwrap(),
        )
        .unwrap();
        let administration =
            crate::KubernetesControllerAdministration::for_runtime(&fixture.runtime).unwrap();
        let current = update::connection(&administration, &project.project_id, &environment);
        let mut provider =
            KubernetesRuntimeProvider::new(fixture.client.clone(), fixture.deployment.clone())
                .unwrap();
        let identity = controller_loss::identity(&mut provider, &current);
        let resumed = update::rpc(
            &mut provider,
            &current,
            "thread/resume",
            json!({"threadId":thread,"cwd":"/workspace","approvalPolicy":"never","sandbox":"danger-full-access"}),
        );
        assert!(resumed.pointer("/thread/id").and_then(Value::as_str) == Some(thread.as_str()));
        let warm: Value = serde_json::from_slice(&command(
            &setting("SPACESUIT_K8S_TEST_CLI"),
            &[
                "launch",
                "--registered-project",
                project.project_id.as_str(),
                "--format",
                "json",
            ],
            true,
        ))
        .unwrap();
        assert!(warm["state"] == "ready" && warm["environmentId"] == environment.as_str());
        let reused = update::connection(&administration, &project.project_id, &environment);
        assert!(controller_loss::identity(&mut provider, &reused) == identity);
        let history = update::rpc(
            &mut provider,
            &reused,
            "thread/read",
            json!({"threadId":thread,"includeTurns":false}),
        );
        assert!(history.pointer("/thread/id").and_then(Value::as_str) == Some(thread.as_str()));
        assert_eq!(claims(&fixture.deployment), before_claims);
        let before = kubectl(&[
            "get",
            "pods",
            "-n",
            fixture.deployment.workload_namespace.name.as_str(),
        ]);
        assert_eq!(before["items"].as_array().unwrap().len(), 1);
        let pod_uid = before["items"][0]["metadata"]["uid"].clone();
        let workload = reused
            .resources
            .handles()
            .iter()
            .find(|handle| {
                handle.kind == ResourceKind::StatefulSet && handle.scope == ResourceScope::Compute
            })
            .unwrap();
        eprintln!(
            "model check: first verified edit and read-only root passed; warm public launch preserved the single environment, managed process lifetime and upstream thread"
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
        let stopped = || {
            let namespace = fixture.deployment.workload_namespace.name.as_str();
            let observed = kubectl(&[
                "get",
                "statefulset",
                workload.name.as_str(),
                "-n",
                namespace,
            ]);
            assert!(
                observed["metadata"]["uid"] == workload.uid.as_str()
                    && observed["spec"]["replicas"] == 0
            );
            assert!(
                kubectl(&["get", "pods", "-n", namespace])["items"]
                    .as_array()
                    .unwrap()
                    .is_empty()
            );
            assert_eq!(claims(&fixture.deployment), before_claims);
        };
        stopped();
        fixture.client.stop_controller(&fixture.deployment).unwrap();
        fixture
            .client
            .start_controller(&fixture.deployment)
            .unwrap();
        wait_ready(&fixture.client, &fixture.deployment).unwrap();
        let interval = Duration::from_secs(prepared.configuration.codex_update_idle_seconds() + 1);
        let deadline = Instant::now() + interval;
        loop {
            stopped();
            if Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_secs(3));
        }
        eprintln!(
            "model check: stopped environment and exact claims survived Controller restart and {} seconds with zero replicas and no environment Pod",
            interval.as_secs()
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
