//! TC-ACC-BACKEND-KUBERNETES-001: K04/K05/K07 subset, selected real authentication,
//! model work through the public headless command with forced bypass, and
//! upstream thread reuse after restart.
//! K11 observes closed exact-Pod replacement despite persistent startup tampering.
//! K23 adds Controller-owned idle activation and managed app-server continuation.
use super::*;
#[cfg(any(windows, target_os = "macos"))]
mod client_journeys;
pub(super) mod controller_loss;
mod external_kubernetes;
mod image_replacement;
mod live_inputs;
#[cfg(any(windows, target_os = "macos"))]
mod manual_k09;
mod native_cancel;
mod network;
mod outages;
mod outages_slack;
mod outages_token;
mod pod_replacement;
mod strong;
mod strong_tamper;
mod system_upgrade;
mod update;
use serde_json::{Value, json};
use spacesuit_core::backend::RuntimeResources;

const MODEL_OUTPUT_BYTES: u64 = 4 * 1024 * 1024;
const KUBERNETES_ENGINE_LIMITATION: &str = "Container-engine access is unavailable on Kubernetes; default-mode engine requests are ineffective.";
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

fn report_model_failure(stdout: &[u8], stderr: &[u8]) {
    let (mut valid, mut malformed, mut counts) = (0, 0, [0; 5]);
    let (mut terminal, mut process, mut exit) = ("missing".to_owned(), "missing".to_owned(), None);
    for line in stdout
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
    {
        let event = match serde_json::from_slice::<Value>(line) {
            Ok(event) if event["schema"] == "spacesuit.codex-event/v1" => event,
            _ => {
                malformed += 1;
                continue;
            }
        };
        valid += 1;
        let payload = &event["payload"];
        if event["kind"] == "status" {
            terminal = match payload["kind"].as_str() {
                Some(
                    kind @ ("natural" | "timed-out" | "cancelled" | "backpressure"
                    | "launch-failed"),
                ) => kind.to_owned(),
                _ => "unknown".to_owned(),
            };
            process = match payload["process"]["kind"].as_str() {
                Some(kind @ ("exit" | "signal" | "not-started")) => kind.to_owned(),
                _ => "missing".to_owned(),
            };
            exit = payload["process"]["exitCode"].as_u64();
        } else if event["kind"] == "upstream-event" {
            match payload["type"].as_str() {
                Some("thread.started") => counts[0] += 1,
                Some("turn.started") => counts[1] += 1,
                Some("turn.completed") => counts[2] += 1,
                Some("turn.failed") => counts[3] += 1,
                Some("error") => counts[4] += 1,
                _ => {}
            }
        }
    }
    let stderr = std::str::from_utf8(stderr).unwrap_or("").trim();
    let category = match stderr.lines().next_back().unwrap_or("").trim() {
        "OPS_BACKEND_FAILURE: the environment process exited unsuccessfully" => "child-exit",
        line if line.starts_with("CDX_INCOMPATIBLE:") => "event-contract",
        line if line.starts_with("CDX_UNSUPPORTED_ARGUMENT:") => "request-arguments",
        line if line.starts_with("OPS_INVALID_REQUEST:") => "invalid-request",
        line if line.starts_with("OPS_BACKEND_FAILURE:") => "backend",
        _ => "unclassified",
    };
    eprintln!(
        "model failure: valid={valid} malformed={malformed} terminal={terminal} process={process} exit={exit:?} thread_started={} turn_started={} completed={} failed={} errors={} stderr={category}",
        counts[0], counts[1], counts[2], counts[3], counts[4]
    );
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
    if outcome.termination != SupervisedTermination::Natural
        || outcome.process != (NativeProcessTermination::Exit { exit_code: 0 })
    {
        report_model_failure(&outcome.stdout, &outcome.stderr);
    }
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
    let mut completed = 0;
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
            Some("turn.completed") => completed += 1,
            Some("turn.failed" | "error") => {
                panic!("official model task failed; private event was not retained")
            }
            _ => {}
        }
    }
    assert_eq!(completed, 1, "expected exactly one upstream completion");
    started.expect("actual upstream thread identity")
}

#[track_caller]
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

fn marker_snapshot(project: &Id, temporary_present: bool) -> Vec<u8> {
    exec(
        project,
        &[
            "python3",
            "-c",
            r#"import hashlib, os, pathlib, sys
for root in ['/usr', '/etc', os.environ['HOME'], '/workspace', os.environ['HOME'] + '/.codex']:
    print(hashlib.sha256(pathlib.Path(root, '.spacesuit-k07-marker').read_bytes()).hexdigest())
temporary = pathlib.Path('/tmp/.spacesuit-k07-marker')
assert temporary.read_bytes() == b'marker-4\n' if sys.argv[1] == 'present' else not temporary.exists()
"#,
            if temporary_present {
                "present"
            } else {
                "absent"
            },
        ],
        true,
    )
}

fn restart_retained_model(
    fixture: &InstalledFixture,
    project: &Id,
    before: &spacesuit_provider_kubernetes::KubernetesResourceSet,
    idle: Duration,
) -> crate::LaunchedEnvironment<spacesuit_provider_kubernetes::KubernetesResourceSet> {
    use spacesuit_provider_kubernetes::{ResourceKind, ResourceScope};
    use std::time::Instant;

    let namespace = fixture.deployment.workload_namespace.name.as_str();
    let expected_claims = claims(&fixture.deployment);
    let workload = before
        .handles()
        .iter()
        .find(|handle| {
            handle.kind == ResourceKind::StatefulSet && handle.scope == ResourceScope::Compute
        })
        .unwrap();
    command(
        &setting("SPACESUIT_K8S_TEST_CLI"),
        &[
            "stop",
            "--project",
            project.as_str(),
            "--session",
            "default",
            "--format",
            "json",
        ],
        true,
    );
    let stopped = || {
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
        assert_eq!(claims(&fixture.deployment), expected_claims);
    };
    stopped();
    fixture.client.stop_controller(&fixture.deployment).unwrap();
    fixture
        .client
        .start_controller(&fixture.deployment)
        .unwrap();
    wait_ready(&fixture.client, &fixture.deployment).unwrap();
    let interval = idle + Duration::from_secs(1);
    let deadline = Instant::now() + interval;
    loop {
        stopped();
        if Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_secs(3));
    }
    let after = controller_loss::launch_retained(fixture, project, before);
    assert_eq!(claims(&fixture.deployment), expected_claims);
    let old = before.physical().unwrap();
    let new = after.resources.physical().unwrap();
    assert!(
        new.pod_uid != old.pod_uid
            && new.primary.admission_nonce_digest != old.primary.admission_nonce_digest
            && new.primary.complete
            && new.primary.app_server_processes.len() == 1
            && new.security == old.security
            && after.resources.admission_snapshot().unwrap().observation
                == spacesuit_core::host_control::AdmissionObservation::Healthy
    );
    assert!(after.resources.handles().iter().any(|handle| {
        handle.kind == ResourceKind::StatefulSet
            && handle.scope == ResourceScope::Compute
            && handle.uid == workload.uid
            && handle.name == workload.name
    }));
    let pods = kubectl(&["get", "pods", "-n", namespace]);
    let primaries: Vec<_> = pods["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|pod| {
            pod["metadata"]["ownerReferences"]
                .as_array()
                .is_some_and(|owners| {
                    owners.iter().any(|owner| {
                        owner["uid"] == workload.uid.as_str() && owner["controller"] == true
                    })
                })
        })
        .collect();
    assert!(primaries.len() == 1 && primaries[0]["metadata"]["uid"] == new.pod_uid.as_str());
    eprintln!(
        "K07: stopped workload and exact claims survived Controller restart and {} seconds; original saved launch admitted the witnessed closed boot",
        interval.as_secs()
    );
    after
}

pub(super) fn register_model_project(
    fixture: &InstalledFixture,
    project: &Id,
    network: &str,
    attribution: Option<&str>,
) -> crate::PreparedProject {
    register_model_project_with_kubeconfig(fixture, project, network, attribution, None)
}

fn model_project_configuration(fixture: &InstalledFixture, project: &Id, network: &str) -> Value {
    json!({
        "schema_version":"1", "project":{"name":project}, "runtime":fixture.runtime.name,
        "workspace":{"mode":"local-only"}, "authentication":{"codex":{"file":setting("SPACESUIT_K8S_CODEX_AUTH_FILE"),"mode":"copy"}},
        "container":{"engine":{"host":"deny","private":{"enabled":false}}},
        "network":{"mode":network}, "agents":{"codex":{"auto_update":false}}
    })
}

fn register_model_project_with_kubeconfig(
    fixture: &InstalledFixture,
    project: &Id,
    network: &str,
    attribution: Option<&str>,
    kubeconfig: Option<&Path>,
) -> crate::PreparedProject {
    let mut configuration = model_project_configuration(fixture, project, network);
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
            |_, _architecture| ImagePin::new(setting("SPACESUIT_K8S_NETWORK_TEST_IMAGE")).map_err(Into::into),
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
    model_work(true);
}

#[test]
#[ignore = "current-release client/restart subcheck; does not qualify package update or complete K23"]
fn registered_current_model_work_preserves_thread_through_restart() {
    model_work(false);
}

fn model_work(include_update: bool) {
    use spacesuit_provider_kubernetes::{KubernetesRuntimeProvider, ResourceKind, ResourceScope};

    if !cfg!(any(windows, target_os = "macos")) {
        panic!("K23 interactive proof requires a supported native console adapter");
    }
    let fixture = installed_fixture("wp026-model-command", false);
    let project = fixture
        .runtime
        .bind_project(unique_id("wp026-model-selection").unwrap());
    assert!(
        fixture
            .store
            .read_project_runtime(&project.project_id)
            .unwrap()
            .is_none()
    );
    fixture.store.write_project_runtime(&project).unwrap();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let configuration = ConfigurationDocument::from_yaml_bytes(
            &serde_json::to_vec(&json!({
                "schema_version":"1", "project":{"name":project.project_id}, "runtime":fixture.runtime.name,
                "workspace":{"mode":"local-only"},
                "authentication":{"codex":{"file":setting("SPACESUIT_K8S_CODEX_AUTH_FILE"),"mode":"copy"}},
                "container":{"engine":{"host":"raw","private":{"enabled":true}}},
                "network":{"mode":"default-allow"}, "agents":{"codex":{"auto_update":false}}
            }))
            .unwrap(),
        )
        .unwrap();
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .unwrap();
        let prepared = register_model_configuration(&fixture, configuration, root);
        let launch: Value = serde_json::from_slice(&command(
            &setting("SPACESUIT_K8S_TEST_CLI"),
            &[
                "launch",
                "--wait-ready",
                "--registered-project",
                project.project_id.as_str(),
                "--format",
                "json",
            ],
            true,
        ))
        .unwrap();
        assert_eq!(launch["state"], "ready");
        for (deep, format) in [(false, "human"), (false, "json"), (true, "human"), (true, "json")] {
            let mut arguments = vec![
                "status", "--project", project.project_id.as_str(), "--format", format,
            ];
            if deep { arguments.push("--deep"); }
            let output = fixture_command(
                &setting("SPACESUIT_K8S_TEST_CLI"),
                &arguments,
            )
            .run_supervised_secret(
                zeroize::Zeroizing::default(),
                SupervisionLimits::new(1024 * 1024, 64 * 1024, Duration::from_secs(300)).unwrap(),
                CancellationToken::default(),
            )
            .unwrap();
            assert!(
                output.termination == SupervisedTermination::Natural
                    && output.process == (NativeProcessTermination::Exit { exit_code: 0 }),
                "public status failed; private output omitted"
            );
            let note_stream = if format == "human" {
                &output.stdout
            } else {
                &output.stderr
            };
            let text = std::str::from_utf8(note_stream)
                .unwrap_or_else(|_| panic!("invalid status text; private output omitted"));
            assert_eq!(
                text.lines()
                    .filter(|line| *line == KUBERNETES_ENGINE_LIMITATION)
                    .count(),
                1
            );
            if format == "json" && !deep {
                use spacesuit_core::operations::EnvironmentStatusReport;
                let report: EnvironmentStatusReport = serde_json::from_slice(&output.stdout)
                    .unwrap_or_else(|_| panic!("invalid current status report; private output omitted"));
                assert!(report.validate().is_ok()
                    && report.project_id == project.project_id
                    && report.environment_id.as_str() == launch["environmentId"].as_str().unwrap()
                    && report.current.as_ref().is_some_and(|current|
                        current.compute_running && current.app_server_running == Some(true)));
            } else if format == "json" {
                use spacesuit_core::operations::{EnvironmentCompatibilityReport, SchemaSupport};
                let report: EnvironmentCompatibilityReport = serde_json::from_slice(&output.stdout)
                    .unwrap_or_else(|_| panic!("invalid status report; private output omitted"));
                assert!(
                    report.validate(&SchemaSupport::current()).is_ok()
                        && report.project_id == project.project_id
                        && report.environment_id.as_str()
                            == launch["environmentId"].as_str().unwrap()
                        && report
                            .backend
                            .as_ref()
                            .is_some_and(|backend| backend.provider == "kubernetes"),
                    "public status changed its selection or backend"
                );
            }
        }
        #[cfg(windows)]
        verify_terminal_resize(launch["desktopSshHost"].as_str().unwrap());
        #[cfg(target_os = "macos")]
        super::mac::resize(launch["desktopSshHost"].as_str().unwrap());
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
                "exec sudo python3 -c \"$1\" \"$HOME\"",
                "create-persistence-markers",
                r#"import errno, os, pathlib, sys
try:
    os.mkdir('/spacesuit-k07-root')
except OSError as error:
    assert error.errno == errno.EROFS
else:
    raise AssertionError('top-level directory creation succeeded')
for index, root in enumerate(['/usr', '/etc', sys.argv[1], '/workspace', '/tmp', sys.argv[1] + '/.codex']):
    with pathlib.Path(root, '.spacesuit-k07-marker').open('xb') as output:
        output.write(f'marker-{index}\n'.encode()); output.flush()
        os.fchmod(output.fileno(), 0o644); os.fsync(output.fileno())
    parent = os.open(root, os.O_RDONLY | os.O_DIRECTORY)
    os.fsync(parent); os.close(parent)
"#,
            ],
            true,
        );
        let markers = marker_snapshot(&project.project_id, true);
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
        native_cancel::run(&fixture, &current, &project.project_id, &mut provider);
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
                "--wait-ready",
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
        eprintln!(
            "model check: first verified edit and read-only root passed; warm public launch preserved the single environment, managed process lifetime and upstream thread"
        );
        assert!(marker_snapshot(&project.project_id, true) == markers);
        restart_retained_model(
            &fixture,
            &project.project_id,
            &reused.resources,
            Duration::from_secs(prepared.configuration.codex_update_idle_seconds()),
        );
        assert!(marker_snapshot(&project.project_id, false) == markers);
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
        exec(
            &project.project_id,
            &[
                "sh",
                "-c",
                "set -eu; printf 'marker-4\\n' > /tmp/.spacesuit-k07-marker; sync -f /tmp/.spacesuit-k07-marker; sync -f /tmp",
            ],
            true,
        );
        pod_replacement::replace(&fixture, &project.project_id, &environment);
        let resumed = model_command(
            &project.project_id,
            Some(&thread),
            "Extend total.py with an optional keyword-only start argument defaulting to zero, added to the total. Do not edit test_total.py. Run the existing tests and check total([2, 3], start=7) == 12.",
        );
        assert_eq!(resumed, thread);
        let second_change = exec(
            &project.project_id,
            &["sha256sum", "/workspace/total.py"],
            true,
        );
        assert_ne!(second_change, first_change);
        let verify_work = || {
            assert!(marker_snapshot(&project.project_id, false) == markers);
            let paths = [
                "sha256sum",
                "/workspace/total.py",
                "/workspace/test_total.py",
            ];
            assert!(
                exec(&project.project_id, &paths, true)
                    == [second_change.as_slice(), tests_digest.as_slice()].concat()
            );
            exec(
                &project.project_id,
                &[
                    "python3",
                    "-c",
                    r#"import subprocess
subprocess.run(['apk', 'info', '-e', 'python3'], check=True, stdout=subprocess.DEVNULL)
subprocess.run(['python3', '-m', 'unittest', '-v'], check=True)
from total import total
assert total([2,3], start=7) == 12 and total([], start=4) == 4
"#,
                ],
                true,
            );
        };
        verify_work();
        eprintln!(
            "model check: same upstream thread made a second verified edit after Pod replacement; installed Python and exact claims survived"
        );
        let namespace = fixture.deployment.workload_namespace.name.as_str();
        let before_volume = update::connection(&administration, &project.project_id, &environment);
        let original_pod = kubectl(&["get", "pods", "-n", namespace])["items"][0].clone();
        let originals = original_pod["spec"]["containers"].as_array().unwrap();
        let original_container = originals
            .iter()
            .find(|c| c["name"] == "environment")
            .unwrap();
        let original_mounts = original_container["volumeMounts"].as_array().unwrap();
        let original_volumes = original_pod["spec"]["volumes"].as_array().unwrap();
        let completed_turns = |history: Value| {
            assert!(history["thread"]["id"] == thread);
            let turns = history["thread"]["turns"].as_array().unwrap();
            assert!(
                turns.len() == 2
                    && turns.iter().all(|turn| {
                        turn["id"].as_str().is_some_and(|id| !id.is_empty())
                            && turn["status"] == "completed"
                            && turn["completedAt"].as_i64().is_some()
                            && turn["error"].is_null()
                    })
            );
            turns
                .iter()
                .map(|turn| turn["id"].clone())
                .collect::<Vec<_>>()
        };
        let retained_turns = completed_turns(update::rpc(
            &mut provider,
            &before_volume,
            "thread/read",
            json!({"threadId":thread,"includeTurns":true}),
        ));
        assert!(retained_turns[0] != retained_turns[1]);
        let mut configuration: Value =
            serde_json::from_slice(&prepared.configuration.canonical_bytes().unwrap()).unwrap();
        configuration["storage"] = json!({"workspace":"volume","codex_home":"volume"});
        command(
            &setting("SPACESUIT_K8S_TEST_CLI"),
            &[
                "stop",
                "--project",
                project.project_id.as_str(),
                "--session",
                "default",
            ],
            true,
        );
        let volume_prepared = register_model_configuration(
            &fixture,
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&configuration).unwrap())
                .unwrap(),
            root,
        );
        command(
            &setting("SPACESUIT_K8S_TEST_CLI"),
            &[
                "launch",
                "--wait-ready",
                "--registered-project",
                project.project_id.as_str(),
            ],
            true,
        );
        let volume_claims = claims(&fixture.deployment);
        assert!(
            volume_claims.len() == before_claims.len() + 2
                && before_claims
                    .iter()
                    .all(|claim| volume_claims.contains(claim))
        );
        let mut verify_volumes = || {
            let current = update::connection(&administration, &project.project_id, &environment);
            let physical = current.resources.physical().unwrap();
            let original = before_volume.resources.physical().unwrap();
            assert!(
                physical.primary.complete
                    && physical.pod_uid != original.pod_uid
                    && physical.primary.admission_nonce_digest
                        != original.primary.admission_nonce_digest
                    && current.resources.admission_snapshot().unwrap().observation
                        == spacesuit_core::host_control::AdmissionObservation::Healthy
            );
            let handles = current.resources.handles();
            for prior in reused.resources.handles().iter().filter(|handle| {
                matches!(
                    handle.kind,
                    ResourceKind::StatefulSet | ResourceKind::PersistentVolumeClaim
                )
            }) {
                assert!(handles.iter().any(|h| h.kind == prior.kind
                    && h.scope == prior.scope
                    && h.uid == prior.uid
                    && h.name == prior.name));
            }
            let pods = kubectl(&["get", "pods", "-n", namespace]);
            assert!(pods["items"].as_array().unwrap().len() == 1);
            let pod = &pods["items"][0];
            assert!(
                pod["metadata"]["uid"] == physical.pod_uid.as_str()
                    && pod["spec"]["hostUsers"] == false
                    && pod["spec"]["securityContext"] == original_pod["spec"]["securityContext"]
            );
            let containers = pod["spec"]["containers"].as_array().unwrap();
            let container = containers
                .iter()
                .find(|c| c["name"] == "environment")
                .unwrap();
            for key in ["image", "command", "securityContext"] {
                assert!(container[key] == original_container[key]);
            }
            assert!(
                container["securityContext"]["readOnlyRootFilesystem"] == true
                    && container["command"] == json!(["/spacesuit/admission-supervisor", "serve"])
            );
            let mounts = container["volumeMounts"].as_array().unwrap();
            let volumes = pod["spec"]["volumes"].as_array().unwrap();
            assert!(mounts.iter().all(|mount| !matches!(
                mount["mountPath"].as_str(),
                Some("/" | "/spacesuit" | "/spacesuit/admission-supervisor")
            )));
            for path in ["/spacesuit/ssh", "/spacesuit/keys"] {
                let mount = mounts.iter().find(|m| m["mountPath"] == path).unwrap();
                let original = original_mounts
                    .iter()
                    .find(|m| m["mountPath"] == path)
                    .unwrap();
                assert!(mount == original && mount["readOnly"] == true);
                assert!(
                    volumes.iter().find(|v| v["name"] == mount["name"])
                        == original_volumes
                            .iter()
                            .find(|v| v["name"] == original["name"])
                );
            }
            for (scope, path, subpath) in [
                (ResourceScope::Environment, "/usr", "data/usr"),
                (ResourceScope::Environment, "/etc", "data/etc"),
                (ResourceScope::Environment, "/home", "data/home"),
                (ResourceScope::Workspace, "/workspace", "data"),
                (ResourceScope::CodexHome, "/home/developer/.codex", "data"),
            ] {
                let claim = handles
                    .iter()
                    .find(|handle| {
                        handle.kind == ResourceKind::PersistentVolumeClaim && handle.scope == scope
                    })
                    .unwrap();
                let matching: Vec<_> = mounts
                    .iter()
                    .filter(|mount| mount["mountPath"] == path)
                    .collect();
                assert!(
                    matching.len() == 1
                        && matching[0]["subPath"] == subpath
                        && matching[0]["readOnly"] != true
                );
                let volume = volumes
                    .iter()
                    .find(|volume| volume["name"] == matching[0]["name"])
                    .unwrap();
                assert!(volume["persistentVolumeClaim"]["claimName"] == claim.name.as_str());
                if scope != ResourceScope::Environment {
                    assert!(
                        volume_claims
                            .iter()
                            .any(|value| value["uid"] == claim.uid.as_str()
                                && !before_claims.contains(value))
                    );
                }
            }
            assert!(claims(&fixture.deployment) == volume_claims);
            verify_work();
            exec(
                &project.project_id,
                &[
                    "python3",
                    "-c",
                    r#"import os, pathlib
mounts = [line.split() for line in pathlib.Path('/proc/self/mountinfo').read_text().splitlines()]
for path in ['/workspace', os.environ['HOME'] + '/.codex']:
    selected = [mount for mount in mounts if mount[4] == path]
    assert len(selected) == 1 and 'rw' in selected[0][5].split(',')
assert any(mount[4] == '/' and 'ro' in mount[5].split(',') for mount in mounts)
assert not any(mount[4] in ['/spacesuit', '/spacesuit/admission-supervisor'] for mount in mounts)
"#,
                ],
                true,
            );
            let history = update::rpc(
                &mut provider,
                &current,
                "thread/read",
                json!({"threadId":thread,"includeTurns":true}),
            );
            assert!(completed_turns(history) == retained_turns);
        };
        verify_volumes();
        let migrated = update::connection(&administration, &project.project_id, &environment);
        restart_retained_model(
            &fixture,
            &project.project_id,
            &migrated.resources,
            Duration::from_secs(volume_prepared.configuration.codex_update_idle_seconds()),
        );
        verify_volumes();
        eprintln!(
            "K07: separate workspace and Codex-home volumes retained exact claims, mounts, five fsynced markers, installed Python, tested edits and the original two-turn history"
        );
        if include_update {
            update::continue_after_idle_update(
                &fixture,
                &project.project_id,
                &thread,
                Duration::from_secs(prepared.configuration.codex_update_idle_seconds()),
            );
        } else {
            #[cfg(any(windows, target_os = "macos"))]
            {
                let current = update::connection(&administration, &project.project_id, &environment);
                update::verify_native_continuation(&mut provider, &current, &project.project_id, &thread);
            }
            eprintln!("current-release client/restart subcheck; package update and complete K23 remain unproven");
        }
    }));
    controller_loss::require_restored(&result);
    if result.is_ok() {
        remove_command(&fixture.runtime.name, &["--retain-state", "--yes"]);
    }
    let removed = remove_command(&fixture.runtime.name, &["--yes"]);
    assert_eq!(removed["complete"], true);
    assert!(
        !kubectl(&["get", "pv"])["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|volume| {
                volume["spec"]["storageClassName"] == json!(fixture.deployment.storage.class_name)
            })
    );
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

#[cfg(windows)]
#[test]
#[ignore = "requires exclusive k3d, imported pins, public CLI, signed-in Codex and Windows console"]
fn native_same_thread_input_diagnostic() {
    use spacesuit_provider_kubernetes::KubernetesRuntimeProvider;

    let store = OperationsStore::for_current_user().unwrap();
    let name = Id::new("wp026-k23-input").unwrap();
    let project = Id::new("wp026-k23-input-selection").unwrap();
    assert!(load(&store, &name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
    assert!(store.read_project_runtime(&project).unwrap().is_none());
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let fixture = installed_fixture(name.as_str(), false);
        fixture
            .store
            .write_project_runtime(&fixture.runtime.bind_project(project.clone()))
            .unwrap();
        register_model_project(&fixture, &project, "default-allow", None);
        let thread = model_command(
            &project,
            None,
            "Create /workspace/k23-value containing exactly 42 with no newline. Make no other edits.",
        );
        assert_eq!(
            exec(&project, &["cat", "/workspace/k23-value"], true),
            b"42"
        );
        let environment = Id::new(
            spacesuit_core::environment::derive_environment_id(
                project.as_str(),
                &Default::default(),
            )
            .unwrap(),
        )
        .unwrap();
        let administration =
            crate::KubernetesControllerAdministration::for_runtime(&fixture.runtime).unwrap();
        let connection = update::connection(&administration, &project, &environment);
        let mut provider =
            KubernetesRuntimeProvider::new(fixture.client.clone(), fixture.deployment.clone())
                .unwrap();
        let resumed = update::rpc(
            &mut provider,
            &connection,
            "thread/resume",
            json!({"threadId":thread,"cwd":"/workspace","approvalPolicy":"never","sandbox":"danger-full-access"}),
        );
        assert!(resumed["thread"]["id"] == thread);

        let prior = resumed["thread"]["turns"].as_array().unwrap();
        assert!(!prior.is_empty(), "seed history is empty");
        let before = connection;
        let before_claims = claims(&fixture.deployment);
        let release = setting("SPACESUIT_K8S_CODEX_RELEASE");
        let digest = setting("SPACESUIT_K8S_CODEX_PACKAGE_DIGEST");
        assert_eq!(
            spacesuit_core::codex::is_newer(&release, &before.runtime.release),
            Some(true)
        );
        command(
            &setting("SPACESUIT_K8S_TEST_CLI"),
            &[
                "codex",
                "--registered-project",
                project.as_str(),
                "--format",
                "json",
                "update",
            ],
            true,
        );
        let deadline = std::time::Instant::now() + Duration::from_secs(300);
        loop {
            let ControllerAdminResponse::CodexUpdateStatus { status } = administration
                .controller_admin(&ControllerAdminRequest::CodexUpdateStatus {
                    project_id: project.clone(),
                    environment_id: environment.clone(),
                })
                .unwrap()
            else {
                panic!("Controller update status is unavailable")
            };
            assert_ne!(status.phase, crate::CodexUpdatePhase::Failed);
            if status.phase == crate::CodexUpdatePhase::Applied {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "ordinary idle update timed out"
            );
            std::thread::sleep(Duration::from_secs(2));
        }
        let connection = update::connection(&administration, &project, &environment);
        assert!(before.resources.compute_instance_id().is_some());
        assert_eq!(
            connection.resources.compute_instance_id(),
            before.resources.compute_instance_id()
        );
        assert_eq!(connection.resources.handles(), before.resources.handles());
        assert_eq!(claims(&fixture.deployment), before_claims);
        assert_eq!(
            connection.process.process_generation,
            before.process.process_generation + 1
        );
        assert_eq!(connection.process.runtime_digest.as_str(), digest);
        assert_eq!(connection.runtime.release, release);
        let after = update::rpc(
            &mut provider,
            &connection,
            "thread/resume",
            json!({"threadId":thread,"cwd":"/workspace","approvalPolicy":"never","sandbox":"danger-full-access"}),
        );
        assert!(after["thread"]["id"] == thread);
        let turns = after["thread"]["turns"].as_array().unwrap();
        assert!(
            turns.len() >= prior.len() && turns.iter().zip(prior).all(|(a, b)| a["id"] == b["id"]),
            "updated thread lost or reordered seed history"
        );
        let notice = format!(
            "Spacesuit: Codex updated from {} to {}. Your conversation is ready to continue.",
            before.runtime.release, release
        );
        let deadline = std::time::Instant::now() + Duration::from_secs(120);
        loop {
            let history = update::rpc(
                &mut provider,
                &connection,
                "thread/read",
                json!({"threadId":thread,"includeTurns":true}),
            );
            let count = history["thread"]["turns"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|turn| turn["status"] == "completed")
                .flat_map(|turn| turn["items"].as_array().unwrap())
                .filter(|item| {
                    item["type"] == "commandExecution"
                        && item["source"] == "userShell"
                        && item["aggregatedOutput"]
                            .as_str()
                            .is_some_and(|output| output.trim_end_matches('\n') == notice)
                        && item["status"] == "completed"
                        && item["exitCode"] == 0
                })
                .count();
            if count > 0 {
                assert_eq!(count, 1);
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "update notice did not complete"
            );
            std::thread::sleep(Duration::from_secs(2));
        }
        update::observe_interactive_continuation(
            &mut provider,
            &connection,
            &project,
            &thread,
            "Change /workspace/k23-value to exactly 43, no newline.",
            || {
                assert_eq!(
                    exec(&project, &["cat", "/workspace/k23-value"], true),
                    b"43"
                );
            },
        );
        eprintln!(
            "K23 input diagnostic: same-thread continuation and independent file change passed; K23 remains unproven"
        );
    }));
    if load(&store, &name).unwrap().is_some() {
        let preview = preview_removal(&store, &name, false).unwrap();
        assert_eq!(remove_command(&name, &["--yes"])["complete"], true);
        for binding in &preview.namespaces {
            assert!(
                kubectl(&[
                    "get",
                    "namespace",
                    binding.name.as_str(),
                    "--ignore-not-found"
                ])
                .is_null()
            );
        }
    }
    assert!(load(&store, &name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
    assert!(store.read_project_runtime(&project).unwrap().is_none());
    if let Err(failure) = result {
        std::panic::resume_unwind(failure);
    }
}
