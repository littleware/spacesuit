//! Bounded WP-026 release feedback; no K25 resource or qualification verdict.
use super::*;

fn local_exec_arguments(root: &Path, script: &str) -> Vec<String> {
    [
        "exec",
        "--project",
        root.to_str().unwrap(),
        "--timeout-seconds",
        "240",
        "--maximum-buffered-bytes",
        "4194304",
        "--maximum-retained-bytes",
        "4194304",
        "--",
        "/bin/sh",
        "-c",
        script,
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

fn local_exec(root: &Path, script: &str) -> Vec<u8> {
    let arguments = local_exec_arguments(root, script);
    command(
        &setting("SPACESUIT_K8S_TEST_CLI"),
        &arguments.iter().map(String::as_str).collect::<Vec<_>>(),
        true,
    )
}

fn timing(operation: &str, round: usize, started: Instant) {
    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
    eprintln!(
        "architecture_feedback phase={operation} round={round} samples=1 first_use={} elapsed_ms={elapsed_ms:.3} target_ms=600 target_miss={}",
        round == 1,
        elapsed_ms > 600.0
    );
}

fn register(
    fixture: &InstalledFixture,
    root: &Path,
    configuration: &Value,
    image: &str,
) -> Option<spacesuit_core::backend::ImageRootLayout> {
    eprintln!("architecture_feedback stage=helper_prepare_and_register");
    let started = Instant::now();
    let configuration =
        ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(configuration).unwrap())
            .unwrap();
    // Arrangement replaces only lookup of the already imported private image.
    // Every timed local-config command uses the unmodified public preparation path.
    let (prepared, administration) = crate::native_kubernetes::prepare_project_with_image_resolver::<Box<dyn std::error::Error>>(
        root, configuration, &fixture.runtime, false,
        |_, _architecture| ImagePin::new(image).map_err(Into::into),
    ).unwrap();
    let layout = prepared.image_root_layout.clone();
    assert!(
        prepared.authentication.is_some(),
        "selected Codex sign-in is unavailable"
    );
    crate::native_kubernetes::publish_sources(&administration, &prepared, false).unwrap();
    assert!(matches!(
        administration
            .controller_admin(&ControllerAdminRequest::RegisterProject {
                project: Box::new(prepared),
            })
            .unwrap(),
        ControllerAdminResponse::ProjectRegistered { .. }
    ));
    eprintln!(
        "architecture_feedback phase=registration samples=1 elapsed_ms={:.3} exact_image_cached=true environment_seeded=false",
        started.elapsed().as_secs_f64() * 1000.0
    );
    layout
}

fn normal_seed_pod(
    fixture: &InstalledFixture,
    project: &Id,
    layout: &spacesuit_core::backend::ImageRootLayout,
) -> Value {
    let pod = environment_pod(fixture, project);
    let init = pod["status"]["initContainerStatuses"]
        .as_array()
        .unwrap()
        .iter()
        .find(|container| container["name"] == "image-seed")
        .unwrap();
    assert_eq!(init["state"]["terminated"]["exitCode"], 0);
    let timestamp = |value: &Value| {
        value
            .as_str()
            .unwrap()
            .parse::<jiff::Timestamp>()
            .unwrap()
            .as_second()
    };
    let created = timestamp(&pod["metadata"]["creationTimestamp"]);
    let scheduled = timestamp(
        &pod["status"]["conditions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|condition| condition["type"] == "PodScheduled" && condition["status"] == "True")
            .unwrap()["lastTransitionTime"],
    );
    let seed_started = timestamp(&init["state"]["terminated"]["startedAt"]);
    let seed_finished = timestamp(&init["state"]["terminated"]["finishedAt"]);
    let main_started = timestamp(
        &pod["status"]["containerStatuses"]
            .as_array()
            .unwrap()
            .iter()
            .find(|container| container["name"] == "environment")
            .unwrap()["state"]["running"]["startedAt"],
    );
    let seed_log = kube(
        &[
            "logs",
            pod["metadata"]["name"].as_str().unwrap(),
            "-n",
            fixture.deployment.workload_namespace.name.as_str(),
            "-c",
            "image-seed",
        ],
        Vec::new(),
    );
    let measurements = std::str::from_utf8(&seed_log)
        .unwrap()
        .lines()
        .filter_map(|line| line.strip_prefix("spacesuit-seed "))
        .collect::<Vec<_>>();
    assert_eq!(measurements.len(), 1);
    let seconds = |name: &str| {
        measurements[0]
            .split_ascii_whitespace()
            .find_map(|field| field.strip_prefix(name))
            .unwrap()
            .parse::<f64>()
            .unwrap()
    };
    let copy_started = seconds("copy_start_seconds=");
    let copy_finished = seconds("copy_finish_seconds=");
    let flush_finished = seconds("flush_finish_seconds=");
    assert!(
        copy_started.is_finite()
            && copy_started <= copy_finished
            && copy_finished <= flush_finished
    );
    eprintln!(
        "architecture_feedback phase=normal_seed_breakdown create_to_schedule_seconds={} scheduled_to_storage_and_init_ready_seconds={} seed_container_seconds={} seed_to_main_seconds={} pod_timestamp_resolution_seconds=1 root_copy_ms={:.3} root_flush_ms={:.3} seed_clock_resolution_ms=10 copy_and_flush_nested_in_seed_container=true",
        scheduled - created,
        seed_started - scheduled,
        seed_finished - seed_started,
        main_started - seed_finished,
        (copy_finished - copy_started) * 1000.0,
        (flush_finished - copy_finished) * 1000.0,
    );
    let claim_name = pod["spec"]["volumes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|volume| volume["name"] == "environment")
        .unwrap()["persistentVolumeClaim"]["claimName"]
        .as_str()
        .unwrap();
    let claim = kubectl(&[
        "get",
        "pvc",
        claim_name,
        "-n",
        fixture.deployment.workload_namespace.name.as_str(),
    ]);
    assert_eq!(claim["status"]["phase"], "Bound");
    let events = kubectl(&[
        "get",
        "events",
        "-n",
        fixture.deployment.workload_namespace.name.as_str(),
        "--field-selector",
        &format!(
            "involvedObject.uid={}",
            claim["metadata"]["uid"].as_str().unwrap()
        ),
    ]);
    if let Some(event) = events["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| event["reason"] == "ProvisioningSucceeded")
    {
        let completed = if event["eventTime"].is_string() {
            &event["eventTime"]
        } else {
            &event["firstTimestamp"]
        };
        eprintln!(
            "architecture_feedback phase=normal_storage_provisioning pvc_creation_to_success_seconds={} timestamp_resolution_seconds=1 overlaps_pod_startup=true",
            timestamp(completed) - timestamp(&claim["metadata"]["creationTimestamp"])
        );
    } else {
        eprintln!(
            "architecture_feedback phase=normal_storage_provisioning event_timing=unavailable storage_bound=true"
        );
    }
    assert_eq!(
        serde_json::from_str::<Vec<String>>(
            init["state"]["terminated"]["message"].as_str().unwrap()
        )
        .unwrap(),
        layout.roots()
    );
    let primary = pod["spec"]["containers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|container| container["name"] == "environment")
        .unwrap();
    for root in layout.roots() {
        assert!(
            primary["volumeMounts"]
                .as_array()
                .unwrap()
                .iter()
                .any(|mount| mount["name"] == "environment"
                    && mount["mountPath"] == format!("/{root}")
                    && mount["subPath"] == format!("data/{root}"))
        );
    }
    let owner = pod["metadata"]["ownerReferences"]
        .as_array()
        .unwrap()
        .iter()
        .find(|owner| owner["kind"] == "StatefulSet")
        .unwrap();
    let workload = kubectl(&[
        "get",
        "statefulset",
        owner["name"].as_str().unwrap(),
        "-n",
        fixture.deployment.workload_namespace.name.as_str(),
    ]);
    assert_eq!(workload["metadata"]["uid"], owner["uid"]);
    assert!(workload["spec"]["template"]["spec"]["initContainers"].is_null());
    assert_eq!(workload["spec"]["updateStrategy"]["type"], "OnDelete");
    pod
}

fn storage_canary(project: &Id, script: &str) {
    let deadline = Instant::now() + Duration::from_secs(45);
    loop {
        let output = fixture_command(
            &setting("SPACESUIT_K8S_TEST_CLI"),
            &[
                "exec",
                "--registered-project",
                project.as_str(),
                "--timeout-seconds",
                "30",
                "--",
                "/bin/sh",
                "-c",
                script,
            ],
        )
        .run_supervised_secret(
            zeroize::Zeroizing::default(),
            SupervisionLimits::new(1024 * 1024, 64 * 1024, Duration::from_secs(45)).unwrap(),
            CancellationToken::default(),
        )
        .unwrap();
        assert_eq!(output.termination, SupervisedTermination::Natural);
        if output.process == (NativeProcessTermination::Exit { exit_code: 0 }) {
            return;
        }
        let diagnostic = std::str::from_utf8(&output.stderr).unwrap().trim();
        // This native lock refusal happens before open_exec starts the command.
        // Only these untimed synthetic canaries wait; unknown outcomes fail.
        assert!(
            diagnostic
                == "OPS_INVALID_REQUEST: environment state is being changed by another operation"
                && Instant::now() < deadline,
            "storage canary failed: {diagnostic}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn normal_persistence(
    fixture: &InstalledFixture,
    project: &Id,
    root: &Path,
    configuration: &Value,
    layout: &spacesuit_core::backend::ImageRootLayout,
    original_boot: &Value,
) {
    let first = normal_seed_pod(fixture, project, layout);
    assert_eq!(first["metadata"]["uid"], original_boot["pod"]);
    assert!(layout.roots().iter().any(|root| root == "etc"));
    let retained_claims = claims(&fixture.deployment);
    storage_canary(
        project,
        r#"set -eu
printf workspace-retained > /workspace/single-pod-workspace
printf codex-retained > /home/developer/.codex/single-pod-codex
sudo /bin/sh -c 'printf mounted-root-retained > /etc/single-pod-root; printf installed-retained > /usr/local/bin/single-pod-installed'
"#,
    );
    stop(project);
    launch(project);
    let restarted = environment_pod(fixture, project);
    assert_ne!(restarted["metadata"]["uid"], first["metadata"]["uid"]);
    assert!(restarted["spec"]["initContainers"].is_null());
    storage_canary(
        project,
        r#"set -eu
test "$(cat /workspace/single-pod-workspace)" = workspace-retained
test "$(cat /home/developer/.codex/single-pod-codex)" = codex-retained
test "$(cat /etc/single-pod-root)" = mounted-root-retained
test "$(cat /usr/local/bin/single-pod-installed)" = installed-retained
"#,
    );
    assert_eq!(claims(&fixture.deployment), retained_claims);
    eprintln!(
        "architecture_feedback single_pod_first_seed=PASS retained_restart=PASS workspace_codex_extra_root_installed_files=PASS"
    );

    stop(project);
    let replacement = setting("SPACESUIT_K8S_SINGLE_POD_REPLACEMENT_IMAGE");
    crate::project::write(
        &root.join(".devcontainer/spacesuit.compose.yaml"),
        &json!({"services":{"spacesuit":{"image":replacement}}}),
    )
    .unwrap();
    let replacement_layout = register(fixture, root, configuration, &replacement).unwrap();
    assert!(
        replacement_layout
            .roots()
            .iter()
            .any(|root| root == "single-pod-fixture")
    );
    launch(project);
    normal_seed_pod(fixture, project, &replacement_layout);
    storage_canary(
        project,
        r#"set -eu
test "$(cat /workspace/single-pod-workspace)" = workspace-retained
test "$(cat /home/developer/.codex/single-pod-codex)" = codex-retained
test "$(cat /single-pod-fixture/image-marker)" = replacement-image
test ! -e /etc/single-pod-root
test ! -e /usr/local/bin/single-pod-installed
"#,
    );
    assert_eq!(claims(&fixture.deployment), retained_claims);
    eprintln!(
        "architecture_feedback single_pod_offline_image_replacement=PASS captured_new_root=PASS workspace_codex_preserved=PASS"
    );
}

fn boot(fixture: &InstalledFixture, project: &Id) -> Value {
    let pod_identity = |pod: &Value| {
        let primary = pod["status"]["containerStatuses"]
            .as_array()
            .unwrap()
            .iter()
            .find(|container| container["name"] == "environment")
            .unwrap();
        assert_eq!(primary["ready"], true);
        json!({"pod":pod["metadata"]["uid"], "container":primary["containerID"], "restarts":primary["restartCount"]})
    };
    eprintln!("architecture_feedback stage=boot_witness_initial_pod");
    let pod = environment_pod(fixture, project);
    let mut identity = pod_identity(&pod);
    eprintln!("architecture_feedback stage=boot_witness_process_identity");
    let process = kube(
        &[
            "exec",
            "-n",
            fixture.deployment.workload_namespace.name.as_str(),
            pod["metadata"]["name"].as_str().unwrap(),
            "-c",
            "environment",
            "--",
            "/bin/sh",
            "-c",
            r#"set -eu
set -- $(/usr/bin/ps --no-headers -eo pid,args | awk '$2 == "/opt/spacesuit/codex-package/bin/codex" && $3 == "app-server" && $4 == "--listen" {print $1}')
test "$#" -eq 1
pid=$1
case "$pid" in ''|*[!0-9]*) exit 1;; esac
start() { awk '{sub(/^.*\) /, ""); print $20}' "/proc/$pid/stat"; }
ticks=$(start)
case "$ticks" in ''|*[!0-9]*) exit 1;; esac
test "$(tr '\000' '\n' <"/proc/$pid/cmdline" | sed -n '1,3p')" = "$(printf '%s\napp-server\n--listen' /opt/spacesuit/codex-package/bin/codex)"
test "$(start)" = "$ticks"
printf '%s %s\n' "$pid" "$ticks""#,
        ],
        Vec::new(),
    );
    let fields: Vec<_> = std::str::from_utf8(&process)
        .expect("process identity is not UTF-8")
        .split_ascii_whitespace()
        .collect();
    assert_eq!(fields.len(), 2, "expected one PID and start-time witness");
    let pid: u32 = fields[0].parse().expect("process PID is not numeric");
    let ticks: u64 = fields[1]
        .parse()
        .expect("process start time is not numeric");
    assert!(pid > 0 && ticks > 0);
    eprintln!("architecture_feedback stage=boot_witness_final_pod");
    assert_eq!(
        pod_identity(&environment_pod(fixture, project)),
        identity,
        "owned boot changed during process witness"
    );
    identity["process"] = json!([[pid, ticks]]);
    eprintln!("architecture_feedback stage=boot_witness_claims");
    identity["claims"] = json!(claims(&fixture.deployment));
    identity
}

fn check_reasoning(fixture: &InstalledFixture, project: &Id, expected: &str) {
    eprintln!("architecture_feedback stage=configuration_witness_pod expected={expected}");
    let pod = environment_pod(fixture, project);
    eprintln!("architecture_feedback stage=configuration_witness_read expected={expected}");
    let bytes = zeroize::Zeroizing::new(kube(
        &[
            "exec",
            "-n",
            fixture.deployment.workload_namespace.name.as_str(),
            pod["metadata"]["name"].as_str().unwrap(),
            "-c",
            "environment",
            "--",
            "/bin/sh",
            "-c",
            "set -eu; test -f \"$CODEX_HOME/config.toml\"; head -c 65537 \"$CODEX_HOME/config.toml\"",
        ],
        Vec::new(),
    ));
    assert!(
        bytes.len() <= 65536,
        "generated configuration exceeded witness bound"
    );
    // This fixture checks one generated root string, not arbitrary TOML. The
    // existing renderer writes root scalars before tables and JSON-quotes strings.
    let values: Vec<_> = std::str::from_utf8(&bytes)
        .expect("generated configuration is not UTF-8")
        .lines()
        .take_while(|line| !line.trim_start().starts_with('['))
        .filter_map(|line| line.split_once('='))
        .filter_map(|(key, value)| (key.trim() == "model_reasoning_effort").then_some(value.trim()))
        .collect();
    assert_eq!(
        values.len(),
        1,
        "expected exactly one generated root reasoning value"
    );
    let actual: String =
        serde_json::from_str(values[0]).expect("generated reasoning value is not a quoted string");
    assert_eq!(
        actual, expected,
        "selected reasoning setting was not applied"
    );
}

pub(in crate::installation::live_tests) fn failed_launch(
    fixture: &InstalledFixture,
    project: &Id,
    since: &str,
    controller: &Value,
    strong: bool,
) {
    let phase_read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let logs = zeroize::Zeroizing::new(controller_logs(fixture, since, controller));
        let mut totals = BTreeMap::new();
        phases(&logs, &mut totals, false, strong);
        let available = !totals.is_empty();
        for (phase, samples) in totals {
            if phase.starts_with("start.") {
                let elapsed_ms: f64 = samples.iter().sum();
                eprintln!(
                    "architecture_diagnostic phase={phase} occurrences={} elapsed_ms={elapsed_ms:.3} failed_launch=true",
                    samples.len()
                );
            }
        }
        available
    }));
    eprintln!(
        "architecture_diagnostic phases={}",
        phase_read.unwrap_or(false)
    );
    let workload_read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let namespace = &fixture.deployment.workload_namespace;
        assert_eq!(
            kubectl(&["get", "namespace", namespace.name.as_str()])["metadata"]["uid"],
            namespace.uid.as_str()
        );
        let before = environment_pod(fixture, project);
        for (key, expected) in [
            (
                "spacesuit.dev/runtime-id",
                fixture.deployment.runtime_id.as_str(),
            ),
            ("spacesuit.dev/namespace-uid", namespace.uid.as_str()),
        ] {
            assert_eq!(before["metadata"]["annotations"][key], expected);
        }
        let environment = |values: &Value| {
            values
                .as_array()
                .unwrap()
                .iter()
                .find(|value| value["name"] == "environment")
                .unwrap()
                .clone()
        };
        let container = environment(&before["spec"]["containers"]);
        let status = environment(&before["status"]["containerStatuses"]);
        let image = ImagePin::new(container["image"].as_str().unwrap()).unwrap();
        let image_id = status["imageID"]
            .as_str()
            .unwrap()
            .rsplit("sha256:")
            .next()
            .unwrap();
        let image_id = Digest::try_from(format!("sha256:{image_id}")).unwrap();
        let output = zeroize::Zeroizing::new(kube(
            &[
                "exec",
                "-n",
                namespace.name.as_str(),
                before["metadata"]["name"].as_str().unwrap(),
                "-c",
                "environment",
                "--",
                "/bin/sh",
                "-c",
                "set -eu; sha256sum /spacesuit/admission-supervisor; /spacesuit/admission-supervisor inspect-primary",
            ],
            Vec::new(),
        ));
        let raw = std::str::from_utf8(&output).unwrap();
        let (digest, inspection) = raw.split_once('\n').unwrap();
        let hash = digest.split_ascii_whitespace().next().unwrap();
        let hash = Digest::try_from(format!("sha256:{hash}")).unwrap();
        let inspection: Value =
            serde_json::from_str(inspection).expect("invalid supervisor diagnostic response");
        let state = inspection["state"]
            .as_str()
            .filter(|state| matches!(*state, "open" | "closed"))
            .expect("invalid supervisor diagnostic state");
        let complete = inspection["complete"]
            .as_bool()
            .expect("invalid supervisor diagnostic completeness");
        let generation = inspection["processGeneration"]
            .as_u64()
            .expect("invalid supervisor diagnostic generation");
        let process_count = inspection["appServerProcesses"]
            .as_array()
            .expect("invalid supervisor diagnostic processes")
            .len();
        let after = environment_pod(fixture, project);
        assert_eq!(before["metadata"]["uid"], after["metadata"]["uid"]);
        let after_status = environment(&after["status"]["containerStatuses"]);
        assert_eq!(status["restartCount"], after_status["restartCount"]);
        assert_eq!(status["containerID"], after_status["containerID"]);
        eprintln!(
            "architecture_diagnostic image={} image_id={} helper_sha256={hash} state={state} complete={complete} generation={generation} process_count={process_count}",
            image.as_str(),
            image_id.as_str()
        );
    }));
    eprintln!("architecture_diagnostic workload={}", workload_read.is_ok());
}

fn drained_child_ssh(fixture: &InstalledFixture, project: &Id, alias: &str, original: &Value) {
    eprintln!("architecture_feedback stage=drained_child_ssh_after_timed_paths");
    fixture.client.stop_controller(&fixture.deployment).unwrap();
    let pod = environment_pod(fixture, project);
    let selected = fixture
        .client
        .select_pod(
            &fixture.deployment,
            &fixture.deployment.workload_namespace,
            &ObjectName::new(pod["metadata"]["name"].as_str().unwrap()).unwrap(),
            &ObjectName::new("environment").unwrap(),
        )
        .unwrap();
    assert!(
        original["pod"] == selected.uid.as_str()
            && original["container"] == selected.container_id
            && original["restarts"] == selected.restart_count
    );
    let exchange = |verb: &str, input: Vec<u8>| {
        let reply = fixture
            .client
            .exec_captured(
                &fixture.deployment,
                &selected,
                &["/spacesuit/admission-supervisor".into(), verb.into()],
                zeroize::Zeroizing::new(input),
                65536,
                Duration::from_secs(8),
                CancellationToken::default(),
            )
            .unwrap();
        assert_eq!(reply.exit_code, Some(0));
        zeroize::Zeroizing::new(reply.stdout)
    };
    let inspect = || {
        serde_json::from_slice::<Value>(&exchange("inspect-primary", Vec::new()))
            .expect("invalid owned supervisor inspection")
    };
    let before = inspect();
    let generation = before["processGeneration"].as_u64().unwrap();
    assert!(
        generation > 0
            && before["state"] == "open"
            && before["complete"] == true
            && before["appServerProcesses"].as_array().unwrap().len() == 1
    );
    let same_primary = |current: &Value| {
        assert!(
            current["state"] == "open"
                && current["processGeneration"] == generation
                && current["admissionNonceDigest"] == before["admissionNonceDigest"]
                && current["supervisorIdentityDigest"] == before["supervisorIdentityDigest"],
            "owned supervisor identity changed during deliberate child drain"
        )
    };
    exchange(
        "stop-runtime",
        serde_json::to_vec(&json!({
            "admissionNonceDigest": before["admissionNonceDigest"], "processGeneration": generation
        }))
        .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        let current = inspect();
        same_primary(&current);
        if current["complete"] == true
            && current["appServerProcesses"].as_array().unwrap().is_empty()
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "owned Codex child drain did not complete"
        );
        std::thread::sleep(Duration::from_millis(25));
    }
    let output = command(
        "ssh",
        &[
            "-T",
            "-o",
            "BatchMode=yes",
            "-o",
            "ConnectTimeout=30",
            "-o",
            "ControlMaster=no",
            "-o",
            "ControlPath=none",
            alias,
            &format!("{CHECK} && printf 'spacesuit-drained-ssh\\n'"),
        ],
        true,
    );
    assert_eq!(output, b"spacesuit-drained-ssh\n");
    let after = inspect();
    same_primary(&after);
    assert!(
        after["complete"] == true && after["appServerProcesses"].as_array().unwrap().is_empty()
    );
    fixture
        .client
        .check_pod(&fixture.deployment, &selected)
        .unwrap();
    assert_eq!(json!(claims(&fixture.deployment)), original["claims"]);
    eprintln!(
        "architecture_feedback drained_child_saved_alias_ssh=PASS controller_stopped=true same_boot=true generation={generation} child_absent=true file_check_and_reply=true"
    );
    // Restore the Controller after the outage probe for the read-only removal preview.
    crate::KubernetesControllerAdministration::for_runtime(&fixture.runtime)
        .unwrap()
        .ensure_controller()
        .unwrap();
}

#[test]
#[ignore = "requires owned k3d, imported release pins, selected Codex authentication and a frozen release CLI; bounded architecture feedback"]
fn focused_release_running_paths_and_startup_breakdown() {
    release_feedback(true, 3);
}

#[test]
#[ignore = "requires owned k3d, imported release pins, selected Codex authentication and a frozen release CLI; one normal-mode first-launch measurement"]
fn focused_release_normal_first_launch() {
    release_feedback(false, 0);
}

fn handoff_command(
    arguments: &[&str],
    registry_fixture: bool,
    codex_home: &Path,
) -> (Value, zeroize::Zeroizing<Vec<u8>>, f64) {
    let mut command = fixture_command(&setting("SPACESUIT_K8S_TEST_CLI"), arguments)
        .env("CODEX_HOME", codex_home.as_os_str());
    if registry_fixture {
        let paths = std::iter::once(std::path::PathBuf::from(setting(
            "SPACESUIT_K8S_REGISTRY_FIXTURE_DIRECTORY",
        )))
        .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap()))
        .collect::<Vec<_>>();
        command = command.env("PATH", std::env::join_paths(paths).unwrap());
    }
    let started = Instant::now();
    let output = command
        .run_supervised_secret(
            zeroize::Zeroizing::default(),
            SupervisionLimits::new(1024 * 1024, 1024 * 1024, Duration::from_secs(300)).unwrap(),
            CancellationToken::default(),
        )
        .unwrap();
    let stderr = zeroize::Zeroizing::new(output.stderr);
    assert_eq!(output.termination, SupervisedTermination::Natural);
    if output.process != (NativeProcessTermination::Exit { exit_code: 0 }) {
        for line in std::str::from_utf8(&stderr).unwrap().lines() {
            if line.starts_with("spacesuit-phase ") {
                eprintln!("{line}");
            } else if let Some((code, message)) = line.split_once(':')
                && code.len() <= 64
                && code
                    .bytes()
                    .all(|byte| byte.is_ascii_uppercase() || byte == b'_')
            {
                let category = if message.trim()
                    == "environment state is being changed by another operation"
                {
                    "environment_set_busy"
                } else {
                    "unclassified"
                };
                eprintln!("handoff_feedback command_error_code={code} category={category}");
            }
        }
    }
    assert_eq!(
        output.process,
        NativeProcessTermination::Exit { exit_code: 0 },
        "native handoff command failed; private output discarded"
    );
    let result = serde_json::from_slice(&output.stdout).unwrap();
    (result, stderr, started.elapsed().as_secs_f64() * 1000.0)
}

fn report_handoff_phases(sample: usize, command: &str, bytes: &[u8]) {
    let mut totals = BTreeMap::<&str, (usize, u128)>::new();
    for line in std::str::from_utf8(bytes).unwrap().lines() {
        let Some(line) = line.strip_prefix("spacesuit-phase ") else {
            continue;
        };
        let fields: BTreeMap<_, _> = line
            .split_whitespace()
            .map(|field| field.split_once('=').unwrap())
            .collect();
        assert_eq!(fields.len(), 4);
        let phase = fields["phase"];
        assert!(
            phase
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || b".-".contains(&byte))
        );
        fields["start_us"].parse::<u128>().unwrap();
        let duration = fields["duration_us"].parse::<u128>().unwrap();
        let entry = totals.entry(phase).or_default();
        entry.0 += 1;
        entry.1 += duration;
    }
    assert!(!totals.is_empty(), "native timing metadata is unavailable");
    for (phase, (count, duration)) in totals {
        eprintln!(
            "handoff_feedback sample={sample} command={command} native_phase={phase} occurrences={count} elapsed_ms={:.3} intervals=nested_not_additive",
            duration as f64 / 1000.0
        );
    }
}

#[test]
#[ignore = "requires owned k3d, frozen release artifacts and the exact local registry fixture; two real CLI registrations/fresh launches"]
fn focused_release_native_handoff() {
    native_handoff(false);
}

#[test]
#[ignore = "requires owned k3d and frozen release artifacts; normal workspace, useful exec, SSH completion and retained persistence"]
fn focused_release_async_native_handoff() {
    native_handoff(true);
}

fn native_handoff(asynchronous: bool) {
    let total = Instant::now();
    let store = OperationsStore::for_current_user().unwrap();
    let prefix = if asynchronous {
        "wp026-async-handoff"
    } else {
        "wp026-handoff"
    };
    let name = Id::new(prefix).unwrap();
    let projects = [1, 2].map(|sample| Id::new(format!("{prefix}-{sample}")).unwrap());
    assert!(load(&store, &name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
    let ssh = std::path::PathBuf::from(setting(if cfg!(windows) { "USERPROFILE" } else { "HOME" }))
        .join(".ssh/spacesuit");
    for project in &projects {
        assert!(store.read_project_runtime(project).unwrap().is_none());
        for suffix in ["key", "key.pub", "conf"] {
            assert!(
                !ssh.join(format!("{project}.{suffix}"))
                    .try_exists()
                    .unwrap()
            );
        }
    }
    let original = object_identities(&["get", "nodes,namespaces,pv"]);
    let root = std::env::temp_dir().join(unique_id("spacesuit-handoff").unwrap().as_str());
    std::fs::create_dir(&root).unwrap();
    let codex_home = root.join("codex-home");
    std::fs::create_dir(&codex_home).unwrap();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let fixture = installed_fixture(name.as_str(), false);
        let image = ContainerImage::new(setting("SPACESUIT_K8S_NETWORK_TEST_IMAGE")).unwrap();
        // Independent image/layout witness, outside registration and launch timings.
        let layout = crate::installation::inspect_image_root_layout(&image, fixture.deployment.architecture()).unwrap();
        let system = kubectl(&[
            "get",
            "pods",
            "-n",
            fixture.deployment.system_namespace.name.as_str(),
        ]);
        let controller = system["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|pod| pod["spec"]["containers"][0]["name"] == "controller")
            .unwrap();
        for (index, project) in projects.iter().enumerate() {
            let sample = index + 1;
            let project_root = root.join(project.as_str());
            let directory = project_root.join(".devcontainer");
            std::fs::create_dir_all(&directory).unwrap();
            crate::project::write(&directory.join("spacesuit.yaml"), &json!({
                "schema_version":"1", "project":{"name":project}, "runtime":fixture.runtime.name,
                "workspace":{"mode":"local-only"},
                "authentication":{"codex":{"file":setting("SPACESUIT_K8S_CODEX_AUTH_FILE"),"mode":"copy"}},
                "container":{"engine":{"host":"deny","private":{"enabled":false}}},
                "network":{"mode":"default-allow"},
                "agents":{"codex":{"auto_update":false,"personal_instructions":false,"reasoning_effort":"low"}}
            })).unwrap();
            crate::project::write(
                &directory.join("spacesuit.compose.yaml"),
                &json!({
                    "services":{"spacesuit":{"image":image.as_str()}}
                }),
            )
            .unwrap();
            let before_claims = claims(&fixture.deployment);
            let (_, registration_phases, registration_ms) = handoff_command(
                &[
                    "project",
                    "register",
                    "--project",
                    project_root.to_str().unwrap(),
                    "--format",
                    "json",
                ],
                true,
                &codex_home,
            );
            assert!(store.read_project_runtime(project).unwrap().is_some());
            assert_eq!(claims(&fixture.deployment), before_claims);
            assert!(
                kubectl(&[
                    "get",
                    "pods",
                    "-n",
                    fixture.deployment.workload_namespace.name.as_str(),
                    "-l",
                    "spacesuit.dev/scope=compute"
                ])["items"]
                    .as_array()
                    .unwrap()
                    .is_empty()
            );
            let public_key_path = ssh.join(format!("{project}.key.pub"));
            let public_key = std::fs::read(&public_key_path).unwrap();
            assert!(!public_key.is_empty());
            assert!(ssh.join(format!("{project}.key")).is_file());
            assert!(!ssh.join(format!("{project}.conf")).try_exists().unwrap());
            report_handoff_phases(sample, "register", &registration_phases);
            let since = jiff::Timestamp::now().to_string();
            let started = Instant::now();
            let mut arguments = vec![
                "launch",
                "--registered-project",
                project.as_str(),
                "--format",
                "json",
            ];
            if !asynchronous {
                arguments.push("--wait-ready");
            }
            let (receipt, native_phases, launch_ms) =
                handoff_command(&arguments, false, &codex_home);
            assert_eq!(
                receipt["state"],
                if asynchronous {
                    "workspace-ready"
                } else {
                    "ready"
                }
            );
            if asynchronous {
                assert_eq!(receipt["services"], "pending");
                assert!(receipt["appServerGeneration"].is_null());
            } else {
                assert_eq!(receipt["appServerGeneration"].as_u64(), Some(1));
            }
            model::exec(
                project,
                &[
                    "/bin/sh",
                    "-c",
                    &format!(
                        "set -eu; test \"$(pwd)\" = /workspace; printf 42 > /workspace/k25-value; printf '#!/bin/sh\\nprintf 42\\n' > /workspace/k25-answer.sh; {CHECK}"
                    ),
                ],
                true,
            );
            let useful_ms = started.elapsed().as_secs_f64() * 1000.0;
            if asynchronous {
                let alias = receipt["desktopSshHost"].as_str().unwrap();
                assert_eq!(
                    command(
                        "ssh",
                        &[
                            "-T",
                            "-o",
                            "BatchMode=yes",
                            "-o",
                            "ControlMaster=no",
                            "-o",
                            "ControlPath=none",
                            alias,
                            "test \"$(cat /workspace/k25-value)\" = 42 && printf 42"
                        ],
                        true
                    ),
                    b"42"
                );
                let ssh_ready_ms = started.elapsed().as_secs_f64() * 1000.0;
                arguments.push("--wait-ready");
                let (ready, _, _) = handoff_command(&arguments, false, &codex_home);
                assert_eq!(ready["state"], "ready");
                assert_eq!(ready["appServerGeneration"].as_u64(), Some(1));
                eprintln!(
                    "handoff_feedback sample={sample} workspace_ms={launch_ms:.3} useful_ms={useful_ms:.3} checked_ssh_ready_ms={ssh_ready_ms:.3} observed_full_ready_ms={:.3} saved_alias_bootstrap=PASS",
                    started.elapsed().as_secs_f64() * 1000.0
                );
            }
            assert_eq!(std::fs::read(&public_key_path).unwrap(), public_key);
            eprintln!(
                "handoff_feedback sample={sample} registration_ms={registration_ms:.3} public_launch_ms={launch_ms:.3} useful_shell_ms={useful_ms:.3} actual_cli_registration=true registry_lookup=arranged_private_pin native_key_prepared_and_reused=true registration_created_no_environment_or_pvc=true no_model_turn=true"
            );
            report_handoff_phases(sample, "launch", &native_phases);
            let logs = zeroize::Zeroizing::new(controller_logs(&fixture, &since, controller));
            let mut totals = BTreeMap::new();
            phases(&logs, &mut totals, false, false);
            assert_eq!(totals["start.runtime.pending-launch"].len(), 1);
            let pending_ms = totals["start.runtime.pending-launch"][0];
            eprintln!(
                "handoff_feedback sample={sample} controller_pending_ms={pending_ms:.3} asynchronous={asynchronous}"
            );
            for (phase, values) in totals {
                if phase.starts_with("start.") {
                    eprintln!(
                        "handoff_feedback sample={sample} controller_phase={phase} occurrences={} elapsed_ms={:.3} intervals=nested_not_additive",
                        values.len(),
                        values.iter().sum::<f64>()
                    );
                }
            }
            let first = normal_seed_pod(&fixture, project, &layout);
            if sample == 1 {
                let retained = claims(&fixture.deployment);
                storage_canary(
                    project,
                    r#"set -eu
printf retained > /workspace/handoff-workspace
printf retained > /home/developer/.codex/handoff-codex
sudo /bin/sh -c 'printf retained > /etc/handoff-root; printf retained > /usr/local/bin/handoff-installed'
"#,
                );
                stop(project);
                let mut restart_arguments = vec![
                    "launch",
                    "--registered-project",
                    project.as_str(),
                    "--format",
                    "json",
                ];
                if !asynchronous {
                    restart_arguments.push("--wait-ready");
                }
                let restart_started = Instant::now();
                let (receipt, _, restart_ms) =
                    handoff_command(&restart_arguments, false, &codex_home);
                assert_eq!(
                    receipt["state"],
                    if asynchronous {
                        "workspace-ready"
                    } else {
                        "ready"
                    }
                );
                let restarted = environment_pod(&fixture, project);
                assert_ne!(restarted["metadata"]["uid"], first["metadata"]["uid"]);
                assert!(restarted["spec"]["initContainers"].is_null());
                storage_canary(
                    project,
                    r#"set -eu
for file in /workspace/handoff-workspace /home/developer/.codex/handoff-codex /etc/handoff-root /usr/local/bin/handoff-installed; do test "$(cat "$file")" = retained; done
"#,
                );
                let restart_useful_ms = restart_started.elapsed().as_secs_f64() * 1000.0;
                if asynchronous {
                    restart_arguments.push("--wait-ready");
                    let (ready, _, _) = handoff_command(&restart_arguments, false, &codex_home);
                    assert_eq!(ready["state"], "ready");
                }
                assert_eq!(claims(&fixture.deployment), retained);
                eprintln!(
                    "handoff_feedback retained_restart=PASS workspace_codex_root_installed_files=PASS exact_claims_unchanged=true workspace_ms={restart_ms:.3} useful_ms={restart_useful_ms:.3} observed_full_ready_ms={:.3}",
                    restart_started.elapsed().as_secs_f64() * 1000.0
                );
            }
            stop(project);
        }
    }));
    if load(&store, &name).unwrap().is_some() {
        assert_eq!(remove_command(&name, &["--yes"])["complete"], true);
    }
    assert!(load(&store, &name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
    for project in &projects {
        assert!(store.read_project_runtime(project).unwrap().is_none());
        for suffix in ["key", "key.pub", "conf"] {
            assert!(
                !ssh.join(format!("{project}.{suffix}"))
                    .try_exists()
                    .unwrap()
            );
        }
        let directory = root.join(project.as_str()).join(".devcontainer");
        for name in ["spacesuit.yaml", "spacesuit.compose.yaml"] {
            let path = directory.join(name);
            if path.try_exists().unwrap() {
                std::fs::remove_file(path).unwrap();
            }
        }
        if directory.try_exists().unwrap() {
            std::fs::remove_dir(&directory).unwrap();
        }
        let project_root = root.join(project.as_str());
        if project_root.try_exists().unwrap() {
            std::fs::remove_dir(project_root).unwrap();
        }
    }
    let declarations = codex_home.join("codex-app");
    for name in ["config.json", "config.spacesuit.lock"] {
        let path = declarations.join(name);
        if path.try_exists().unwrap() {
            if name == "config.json" {
                let config: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
                assert!(config["remoteConnections"].as_array().unwrap().is_empty());
            }
            std::fs::remove_file(path).unwrap();
        }
    }
    if declarations.try_exists().unwrap() {
        std::fs::remove_dir(declarations).unwrap();
    }
    std::fs::remove_dir(&codex_home).unwrap();
    std::fs::remove_dir(&root).unwrap();
    assert_eq!(object_identities(&["get", "nodes,namespaces,pv"]), original);
    assert_profiles_removed(&original);
    eprintln!(
        "handoff_feedback planned_samples=2 cleanup=PASS total_ms={:.3} evidence_outcome={}",
        total.elapsed().as_secs_f64() * 1000.0,
        if result.is_ok() { "PASS" } else { "FAIL" }
    );
    if let Err(failure) = result {
        std::panic::resume_unwind(failure);
    }
}

fn release_feedback(strong: bool, running_rounds: usize) {
    let total = Instant::now();
    let authentication = setting("SPACESUIT_K8S_CODEX_AUTH_FILE");
    let store = OperationsStore::for_current_user().unwrap();
    let name = Id::new("wp026-architecture").unwrap();
    let project = Id::new(if strong {
        "wp026-architecture-strong"
    } else {
        "wp026-architecture-normal"
    })
    .unwrap();
    assert!(load(&store, &name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
    assert!(store.read_project_runtime(&project).unwrap().is_none());
    let original = object_identities(&["get", "nodes,namespaces,pv"]);
    let root = std::env::temp_dir().join(unique_id("spacesuit-architecture").unwrap().as_str());
    std::fs::create_dir(&root).unwrap();
    let directory = root.join(".devcontainer");
    std::fs::create_dir(&directory).unwrap();
    let configuration_path = directory.join("spacesuit.yaml");
    let compose_path = directory.join("spacesuit.compose.yaml");
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        eprintln!("architecture_feedback stage=installation_setup");
        let fixture = installed_fixture(name.as_str(), false);
        let configuration = json!({
            "schema_version":"1", "project":{"name":project}, "runtime":fixture.runtime.name,
            "workspace":{"mode":"local-only"},
            "authentication":{"codex":{"file":authentication,"mode":"copy"}},
            "container":{"engine":{"host":"deny","private":{"enabled":false}}},
            "network":{"mode":if strong { "default-deny" } else { "default-allow" }},
            "agents":{"codex":{"auto_update":false,"personal_instructions":false,"reasoning_effort":"low"}}
        });
        crate::project::write(&compose_path, &json!({"services":{"spacesuit":{"image":setting("SPACESUIT_K8S_NETWORK_TEST_IMAGE")}}})).unwrap();
        crate::project::write(&configuration_path, &configuration).unwrap();
        fixture
            .store
            .write_project_runtime(&fixture.runtime.bind_project(project.clone()))
            .unwrap();
        let registration_claims = claims(&fixture.deployment);
        let registered_layout = register(
            &fixture,
            &root,
            &configuration,
            &setting("SPACESUIT_K8S_NETWORK_TEST_IMAGE"),
        );
        assert!(
            kubectl(&[
                "get",
                "pods",
                "-n",
                fixture.deployment.workload_namespace.name.as_str(),
                "-l",
                "spacesuit.dev/scope=compute"
            ])["items"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        assert_eq!(claims(&fixture.deployment), registration_claims);
        let system = kubectl(&[
            "get",
            "pods",
            "-n",
            fixture.deployment.system_namespace.name.as_str(),
        ]);
        let controller = system["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|pod| pod["spec"]["containers"][0]["name"] == "controller")
            .expect("owned Controller Pod");
        let since = jiff::Timestamp::now().to_string();
        let setup_ms = total.elapsed().as_secs_f64() * 1000.0;
        eprintln!("architecture_feedback stage=first_public_launch");
        let started = Instant::now();
        let receipt = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            measured_launch(&project, None, !strong)
        })) {
            Ok(receipt) => receipt,
            Err(failure) => {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    failed_launch(&fixture, &project, &since, controller, strong);
                }));
                std::panic::resume_unwind(failure);
            }
        };
        let first_launch_ms = started.elapsed().as_secs_f64() * 1000.0;
        let alias = receipt["desktopSshHost"].as_str().expect("saved SSH alias");
        eprintln!(
            "architecture_feedback phase=first_launch samples=1 setup_ms={setup_ms:.3} elapsed_ms={first_launch_ms:.3} source=public_registered_selection seeded_before_launch=false"
        );
        eprintln!("architecture_feedback stage=registered_seed_exec");
        let seed = format!(
            "set -eu; test \"$(pwd)\" = /workspace; printf 42 > /workspace/k25-value; printf '#!/bin/sh\\nprintf 42\\n' > /workspace/k25-answer.sh; {CHECK}"
        );
        model::exec(&project, &["/bin/sh", "-c", &seed], true);
        let first_useful_shell_ms = started.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(receipt["appServerGeneration"].as_u64(), Some(1));
        eprintln!(
            "architecture_feedback phase=first_useful_shell samples=1 elapsed_ms={first_useful_shell_ms:.3} boundary=initial_launch_through_registered_seed_and_file_check returned_first_process_generation=1 no_model_turn=true"
        );
        check_reasoning(&fixture, &project, "low");
        let original_boot = boot(&fixture, &project);
        for round in 1..=running_rounds {
            eprintln!("architecture_feedback stage=unchanged_public_local_exec round={round}");
            let started = Instant::now();
            local_exec(
                &root,
                &format!("set -eu; test \"$(pwd)\" = /workspace; {CHECK}"),
            );
            timing("unchanged_public_local_exec", round, started);
            eprintln!("architecture_feedback stage=unchanged_saved_alias_ssh round={round}");
            let started = Instant::now();
            command(
                "ssh",
                &[
                    "-T",
                    "-o",
                    "BatchMode=yes",
                    "-o",
                    "ConnectTimeout=30",
                    "-o",
                    "ControlMaster=no",
                    "-o",
                    "ControlPath=none",
                    alias,
                    CHECK,
                ],
                true,
            );
            timing("unchanged_saved_alias_fresh_ssh", round, started);
            eprintln!("architecture_feedback stage=ordinary_status round={round}");
            let started = Instant::now();
            let status =
                public_json(&["status", "--project", project.as_str(), "--format", "json"]);
            timing("ordinary_status", round, started);
            let status: spacesuit_core::operations::EnvironmentStatusReport =
                serde_json::from_value(status).unwrap();
            status.validate().unwrap();
            assert_eq!(
                status.environment_id.as_str(),
                receipt["environmentId"].as_str().unwrap()
            );
            let current = status.current.expect("current bounded status observation");
            assert!(current.compute_running && current.app_server_running == Some(true));
            assert_eq!(
                boot(&fixture, &project),
                original_boot,
                "unchanged command replaced owned boot, process or storage"
            );
            eprintln!(
                "architecture_feedback phase=unchanged round={round} pod_container_process_storage_continuity=PASS"
            );
        }
        eprintln!("architecture_feedback stage=startup_phase_read_after_timed_paths");
        let logs = zeroize::Zeroizing::new(controller_logs(&fixture, &since, controller));
        let mut phase_totals = BTreeMap::new();
        phases(&logs, &mut phase_totals, false, strong);
        assert!(
            phase_totals.contains_key("start.runtime.launch")
                && phase_totals.contains_key("start.kubernetes.seed-template-completion"),
            "first-launch phase attribution is unavailable"
        );
        for (phase, samples) in phase_totals {
            if phase.starts_with("start.") || phase == "network-overlap" {
                let elapsed_ms: f64 = samples.iter().sum();
                eprintln!(
                    "architecture_feedback startup_phase={phase} occurrences={} elapsed_ms={elapsed_ms:.3} intervals=nested_and_parallel_not_additive",
                    samples.len()
                );
            }
        }
        if running_rounds > 0 {
            drained_child_ssh(&fixture, &project, alias, &original_boot);
        }
        if !strong {
            normal_persistence(
                &fixture,
                &project,
                &root,
                &configuration,
                registered_layout.as_ref().unwrap(),
                &original_boot,
            );
        }
        eprintln!(
            "architecture_feedback unchanged_rounds={running_rounds} first_launches=1 environments=1 strong={strong} hub=false profiling=false full_K25=false offline_image_replacement_exercised={} no_model_turn=true",
            !strong
        );
    }));
    let cleanup = Instant::now();
    eprintln!("architecture_feedback stage=public_uninstall_and_exact_cleanup");
    if load(&store, &name).unwrap().is_some() {
        assert_eq!(remove_command(&name, &["--yes"])["complete"], true);
    }
    assert!(load(&store, &name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
    assert!(store.read_project_runtime(&project).unwrap().is_none());
    assert_eq!(object_identities(&["get", "nodes,namespaces,pv"]), original);
    assert_profiles_removed(&original);
    for file in [&configuration_path, &compose_path] {
        if file.try_exists().unwrap() {
            std::fs::remove_file(file).unwrap();
        }
    }
    std::fs::remove_dir(&directory).unwrap();
    std::fs::remove_dir(&root).unwrap();
    eprintln!(
        "architecture_feedback cleanup_ms={:.3} total_ms={:.3} cleanup=PASS evidence_outcome={}",
        cleanup.elapsed().as_secs_f64() * 1000.0,
        total.elapsed().as_secs_f64() * 1000.0,
        if result.is_ok() { "PASS" } else { "FAIL" }
    );
    if let Err(failure) = result {
        std::panic::resume_unwind(failure);
    }
}
