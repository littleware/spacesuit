//! TC-ACC-BACKEND-KUBERNETES-002 / K25 / NFR-PLATFORM-OPS-005.
//! Cached private candidate measurements require frozen-cell acceptance review.
use super::*;
mod receipt_schema;
use receipt_schema::MAX_BYTES;
use serde_json::{Value, json};
use std::{collections::BTreeMap, time::Instant};
mod observations;
use observations::{Group, Observations, Target, WINDOW_SECONDS};
pub(in crate::installation::live_tests) mod architecture;
mod profiling;

const SAMPLES: usize = 20;
const CHECK: &str =
    "test \"$(cat /workspace/k25-value)\" = 42 && test \"$(sh /workspace/k25-answer.sh)\" = 42";

fn kube(arguments: &[&str], input: Vec<u8>) -> Vec<u8> {
    let context = setting("SPACESUIT_K8S_TEST_CONTEXT");
    let mut args = vec!["--context", &context];
    args.extend_from_slice(arguments);
    let stdout_limit = if arguments.first() == Some(&"logs") {
        profiling::LIMIT as u64
    } else {
        1024 * 1024
    };
    let output = fixture_command("kubectl", &args)
        .run_supervised_secret(
            zeroize::Zeroizing::new(input),
            SupervisionLimits::new(stdout_limit, stdout_limit, Duration::from_secs(300)).unwrap(),
            CancellationToken::default(),
        )
        .unwrap();
    assert_eq!(
        output.termination,
        SupervisedTermination::Natural,
        "K25 Kubernetes metadata command did not complete within its bounds"
    );
    assert_eq!(
        output.process,
        NativeProcessTermination::Exit { exit_code: 0 },
        "K25 Kubernetes metadata command failed; raw output was not retained"
    );
    output.stdout
}

fn kubectl(arguments: &[&str]) -> Value {
    let mut args = arguments.to_vec();
    args.extend(["-o", "json"]);
    serde_json::from_slice(&kube(&args, Vec::new())).unwrap()
}

fn public_json(arguments: &[&str]) -> Value {
    serde_json::from_slice(&command(
        &setting("SPACESUIT_K8S_TEST_CLI"),
        arguments,
        true,
    ))
    .unwrap()
}

fn launch(project: &Id) -> Value {
    measured_launch(project, None, true)
}

fn measured_launch(project: &Id, profile: Option<&mut Vec<u8>>, wait_ready: bool) -> Value {
    let mut arguments = vec![
        "launch",
        "--registered-project",
        project.as_str(),
        "--format",
        "json",
    ];
    if wait_ready {
        arguments.push("--wait-ready");
    }
    let result: Value = serde_json::from_slice(&profiling::command(
        &setting("SPACESUIT_K8S_TEST_CLI"),
        &arguments,
        profile,
    ))
    .unwrap();
    assert_eq!(result["state"], "ready");
    result
}

fn stop(project: &Id) {
    public_json(&[
        "stop",
        "--project",
        project.as_str(),
        "--session",
        "default",
        "--format",
        "json",
    ]);
}

fn verify(project: &Id) {
    measured_verify(project, None);
}

fn measured_verify(project: &Id, profile: Option<&mut Vec<u8>>) {
    let output_limit = (4 * 1024 * 1024).to_string();
    profiling::command(
        &setting("SPACESUIT_K8S_TEST_CLI"),
        &[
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
            "/bin/sh",
            "-c",
            &format!("test \"$(pwd)\" = /workspace && {CHECK}"),
        ],
        profile,
    );
}

fn environment_pod(fixture: &InstalledFixture, project: &Id) -> Value {
    let pods = kubectl(&[
        "get",
        "pods",
        "-n",
        fixture.deployment.workload_namespace.name.as_str(),
        "-l",
        "spacesuit.dev/scope=compute",
    ]);
    let matching: Vec<_> = pods["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|pod| {
            let owner: Value = serde_json::from_str(
                pod["metadata"]["annotations"]["spacesuit.dev/resource-owner"]
                    .as_str()
                    .unwrap(),
            )
            .unwrap();
            owner["projectId"] == project.as_str()
        })
        .collect();
    assert_eq!(matching.len(), 1, "expected exact project Pod");
    matching[0].clone()
}

fn distribution(name: &str, values: &[f64], target_ms: Option<f64>, measured_samples: usize) {
    if values.is_empty() {
        eprintln!("K25 series={name} samples=0 measurements=unavailable");
        return;
    }
    if values.len() < SAMPLES {
        eprintln!(
            "K25 series={name} samples={} individual_ms={values:?} target_ms={target_ms:?} requested_samples={measured_samples}",
            values.len()
        );
        return;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let count = sorted.len();
    let p95 = sorted[(count * 95).div_ceil(100) - 1];
    eprintln!(
        "K25 series={name} samples={count} p50_ms={:.3} p95_ms={p95:.3} max_ms={:.3} target_ms={target_ms:?} target_miss={} diagnostic_only={}",
        sorted[count.div_ceil(2) - 1],
        sorted[count - 1],
        target_ms.is_some_and(|target| p95 > target),
        measured_samples != SAMPLES,
    );
}

fn api_request_counts() -> Option<[u64; 3]> {
    // Stream the existing API metrics and retain only three aggregate counters.
    // These include every client and fixture check in the series window.
    let context = setting("SPACESUIT_K8S_TEST_CONTEXT");
    let output = fixture_command(
        "kubectl",
        &[
            "--context",
            &context,
            "--request-timeout=20s",
            "get",
            "--raw",
            "/metrics",
        ],
    )
    .run_supervised_secret(
        zeroize::Zeroizing::default(),
        SupervisionLimits::new(16 * 1024 * 1024, 4096, Duration::from_secs(30)).unwrap(),
        CancellationToken::default(),
    )
    .ok()?;
    if output.termination != SupervisedTermination::Natural
        || output.process != (NativeProcessTermination::Exit { exit_code: 0 })
    {
        return None;
    }
    let mut counts = [0_u64; 3];
    for line in std::str::from_utf8(&output.stdout).ok()?.lines() {
        let Some(sample) = line.strip_prefix("apiserver_request_total{") else {
            continue;
        };
        let (labels, value) = sample.split_once("} ")?;
        let value = value.parse::<f64>().ok()?;
        if !value.is_finite() || value < 0.0 || value.fract() != 0.0 || value >= u64::MAX as f64 {
            return None;
        }
        let has = |name: &str, value: &str| {
            labels
                .split(',')
                .any(|label| label == format!("{name}=\"{value}\""))
        };
        let index = if has("subresource", "exec") {
            2
        } else if ["GET", "LIST", "WATCH", "WATCHLIST"]
            .iter()
            .any(|v| has("verb", v))
        {
            0
        } else if ["CREATE", "UPDATE", "PATCH", "DELETE", "DELETECOLLECTION"]
            .iter()
            .any(|v| has("verb", v))
        {
            1
        } else {
            continue;
        };
        counts[index] = counts[index].checked_add(value as u64)?;
    }
    Some(counts)
}

fn report_api_requests(series: &str, before: Option<[u64; 3]>) {
    let observed = before
        .zip(api_request_counts())
        .and_then(|(before, after)| {
            Some([
                after[0].checked_sub(before[0])?,
                after[1].checked_sub(before[1])?,
                after[2].checked_sub(before[2])?,
            ])
        });
    match observed {
        Some([reads, mutations, exec]) => eprintln!(
            "K25 api_window series={series} reads={reads} mutations={mutations} exec={exec} scope=all_clients_and_fixture_checks attribution=aggregate native_controller_engine_split=unavailable"
        ),
        None => eprintln!("K25 api_window series={series} coverage=unavailable"),
    }
}

fn reference_cell(fixture: &InstalledFixture) -> Vec<String> {
    let version = public_json(&["--version", "--format", "json"]);
    let nodes = kubectl(&["get", "nodes"]);
    let cluster = setting("SPACESUIT_K8S_TEST_CLUSTER");
    assert_eq!(
        setting("SPACESUIT_K8S_TEST_CONTEXT"),
        format!("k3d-{cluster}")
    );
    let context = setting("SPACESUIT_K8S_DOCKER_CONTEXT");
    let docker = |arguments: &[&str]| {
        let mut args = vec!["--context", &context];
        args.extend_from_slice(arguments);
        command("docker", &args, true)
    };
    let engine: Value =
        serde_json::from_slice(&docker(&["info", "--format", "{{json .}}"])).unwrap();
    let mut round_trips = Vec::new();
    for _ in 0..5 {
        let start = Instant::now();
        fixture
            .client
            .check_namespace(&fixture.deployment.system_namespace)
            .unwrap();
        round_trips.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    let max_rtt = round_trips.into_iter().fold(0.0_f64, f64::max);
    eprintln!(
        "K25 product_build={} docker_engine_version={} shared_host_cpus={} shared_host_memory_bytes={} node_count={} namespace_get_round_trip_max_ms={max_rtt:.3} deployment_resources={}",
        version["product"],
        engine["ServerVersion"],
        engine["NCPU"],
        engine["MemTotal"],
        nodes["items"].as_array().unwrap().len(),
        serde_json::to_string(&fixture.deployment.resources).unwrap()
    );
    for node in nodes["items"].as_array().unwrap() {
        let info = &node["status"]["nodeInfo"];
        eprintln!(
            "K25 node kubelet={} runtime={} kernel={} architecture={} capacity={} allocatable={} control_plane={} schedulable={}",
            info["kubeletVersion"],
            info["containerRuntimeVersion"],
            info["kernelVersion"],
            info["architecture"],
            node["status"]["capacity"],
            node["status"]["allocatable"],
            node["metadata"]["labels"]
                .get("node-role.kubernetes.io/control-plane")
                .is_some(),
            node["spec"]["unschedulable"] != true
        );
    }
    let expected_nodes = [
        (format!("k3d-{cluster}-server-0"), "server"),
        (format!("k3d-{cluster}-agent-0"), "agent"),
        (format!("k3d-{cluster}-agent-1"), "agent"),
    ];
    let observed_nodes = nodes["items"].as_array().unwrap();
    assert_eq!(observed_nodes.len(), expected_nodes.len());
    let mut cgroup_roots = std::collections::BTreeSet::new();
    let mut cgroup_namespaces = std::collections::BTreeSet::new();
    let mut shared_cpu_set = None;
    let mut shared_ram_bytes = 0_u64;
    // The owner-selected Mac cell keeps OrbStack's lower memory allocation.
    // This verifies the frozen fixture, not a product minimum requirement.
    let selected_ram_bytes = if cfg!(target_os = "macos") { 8 } else { 16 } << 30;
    for (name, role) in &expected_nodes {
        let node = observed_nodes
            .iter()
            .find(|node| node["metadata"]["name"] == *name)
            .expect("frozen K25 node missing");
        assert!(*role == "server" || node["spec"]["unschedulable"] != true);
        assert_eq!(node["status"]["nodeInfo"]["operatingSystem"], "linux");
        assert_eq!(
            node["status"]["nodeInfo"]["architecture"],
            fixture.deployment.architecture().as_str()
        );
        let allocation: Value = serde_json::from_slice(&docker(&[
            "inspect",
            name,
            "--format",
            concat!(
                "[{{json .Name}},{{json (index .Config.Labels \"k3d.cluster\")}},",
                "{{json (index .Config.Labels \"k3d.role\")}},{{json .HostConfig.CpusetCpus}},",
                "{{.HostConfig.NanoCpus}},{{.HostConfig.Memory}},{{.HostConfig.MemorySwap}},{{json .HostConfig.CgroupnsMode}}]"
            ),
        ]))
        .unwrap();
        let cpu_set = allocation[3].as_str().unwrap();
        let cpu_ids: std::collections::BTreeSet<_> = cpu_set
            .split(',')
            .flat_map(|range| {
                let (first, last) = range.split_once('-').unwrap_or((range, range));
                let first = first.parse::<u32>().unwrap();
                let last = last.parse::<u32>().unwrap();
                assert!(first <= last);
                first..=last
            })
            .collect();
        assert_eq!(cpu_ids.len(), 8, "K25 requires eight shared allocated CPUs");
        assert_eq!(
            shared_cpu_set
                .get_or_insert_with(|| cpu_set.to_owned())
                .as_str(),
            cpu_set
        );
        let ram_bytes = allocation[5].as_u64().unwrap();
        let memory_and_swap_bytes = allocation[6].as_u64().unwrap();
        assert!((1..=selected_ram_bytes).contains(&ram_bytes));
        if cfg!(target_os = "macos") {
            assert_eq!(ram_bytes, (if *role == "server" { 2 } else { 3 }) << 30);
        }
        assert!(memory_and_swap_bytes >= ram_bytes);
        shared_ram_bytes += ram_bytes;
        assert_eq!(
            allocation,
            json!([
                format!("/{name}"),
                cluster,
                role,
                cpu_set,
                4_000_000_000_u64,
                ram_bytes,
                memory_and_swap_bytes,
                "private"
            ]),
            "K25 Docker allocation changed for {name}"
        );
        let cgroups = String::from_utf8(docker(&[
            "exec",
            name,
            "sh",
            "-ec",
            r#"stat -fc %T /sys/fs/cgroup
for f in cpuset.cpus.effective cpu.max memory.max memory.swap.max; do cat /sys/fs/cgroup/$f; done
cat /sys/fs/cgroup/kubepods/cpuset.cpus.effective /sys/fs/cgroup/kubepods/memory.max
readlink /proc/self/ns/cgroup
stat -c '%d:%i' /sys/fs/cgroup"#,
        ]))
        .unwrap();
        let ram = ram_bytes.to_string();
        let swap_bytes = memory_and_swap_bytes - ram_bytes;
        let swap = swap_bytes.to_string();
        let mut cgroups: Vec<_> = cgroups.lines().collect();
        assert!(cgroup_roots.insert(cgroups.pop().unwrap().to_owned()));
        assert!(cgroup_namespaces.insert(cgroups.pop().unwrap().to_owned()));
        // The node's parent limit bounds every descendant. A kubelet child
        // limit above it (or "max") does not expand the effective allocation.
        let kubepods_ram = *cgroups.last().unwrap();
        assert!(
            kubepods_ram == "max" || kubepods_ram.parse::<u64>().unwrap() >= ram_bytes,
            "K25 workload cgroup is smaller than the selected node allocation"
        );
        assert_eq!(
            cgroups,
            [
                "cgroup2fs",
                cpu_set,
                "400000 100000",
                &ram,
                &swap,
                cpu_set,
                kubepods_ram
            ],
            "K25 enforced cgroup allocation changed for {name}"
        );
        eprintln!(
            "K25 enforced_node={name} cpu_set={cpu_set} cpu_quota=4 ram_bytes={ram_bytes} swap_allowance_bytes={swap_bytes} kubepods_memory_max={kubepods_ram} node_uid={}",
            node["metadata"]["uid"]
        );
    }
    assert_eq!(shared_ram_bytes, selected_ram_bytes);
    for key in [
        "SPACESUIT_K8S_CONTROLLER_IMAGE",
        "SPACESUIT_K8S_ENGINE_IMAGE",
        "SPACESUIT_K8S_HUB_IMAGE",
        "SPACESUIT_K8S_NETWORK_TEST_IMAGE",
    ] {
        let pin = setting(key);
        let digest = pin.rsplit_once('@').expect("frozen digest pin").1;
        assert!(digest.starts_with("sha256:") && digest.len() == 71);
        eprintln!("K25 frozen_image={key} digest={digest}");
    }
    eprintln!(
        "K25 enforced_allocation=verified cluster={cluster} shared_cpu_set={} shared_ram_bytes={shared_ram_bytes} server_count=1 agent_count=2 cpu_exclusive=false; per_node_capacity_is_not_additive_on_shared_host",
        shared_cpu_set.unwrap()
    );
    expected_nodes
        .iter()
        .map(|(name, _)| name.clone())
        .collect()
}

fn first_launch(fixture: &InstalledFixture, project: &Id) {
    // PVC status has no Bound transition timestamp. This measurement brackets
    // observation at 250 ms plus measured kubectl time; it is not backend timing.
    let namespace = fixture.deployment.workload_namespace.name.as_str();
    let controller = kubectl(&[
        "get",
        "pod",
        "controller-0",
        "-n",
        fixture.deployment.system_namespace.name.as_str(),
    ]);
    let since = jiff::Timestamp::now().to_string();
    let started = Instant::now();
    let mut max_rtt = Duration::ZERO;
    let mut bound = BTreeMap::new();
    let version = kubectl(&["get", "pods", "-n", namespace])["metadata"]["resourceVersion"]
        .as_str()
        .unwrap()
        .to_owned();
    let watch_path =
        format!("/api/v1/namespaces/{namespace}/pods?watch=true&resourceVersion={version}");
    let cancelled = CancellationToken::default();
    let watched = std::thread::scope(|scope| {
        // Replay from the exact pre-launch resource version: complete_seed
        // deletes the initial unadmitted Pod before publishing the final one.
        let watcher = scope.spawn(|| {
            fixture_command(
                "kubectl",
                &[
                    "--context",
                    &setting("SPACESUIT_K8S_TEST_CONTEXT"),
                    "get",
                    "--raw",
                    &watch_path,
                ],
            )
            .run_supervised_secret(
                zeroize::Zeroizing::default(),
                SupervisionLimits::new(4 * 1024 * 1024, 4 * 1024 * 1024, Duration::from_secs(310))
                    .unwrap(),
                cancelled.clone(),
            )
            .unwrap()
        });
        let worker = scope.spawn(|| launch(project));
        while !worker.is_finished() {
            assert!(started.elapsed() < Duration::from_secs(300));
            let before = Instant::now();
            let claims = kubectl(&[
                "get",
                "pvc",
                "-n",
                namespace,
                "-l",
                "spacesuit.dev/scope=environment",
            ]);
            max_rtt = max_rtt.max(before.elapsed());
            for claim in claims["items"].as_array().unwrap() {
                if claim["status"]["phase"] == "Bound" {
                    let created: jiff::Timestamp = claim["metadata"]["creationTimestamp"]
                        .as_str()
                        .unwrap()
                        .parse()
                        .unwrap();
                    bound
                        .entry(claim["metadata"]["uid"].as_str().unwrap().to_owned())
                        .or_insert_with(|| {
                            (jiff::Timestamp::now().as_nanosecond() - created.as_nanosecond())
                                as f64
                                / 1e6
                        });
                }
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        let launched = worker.join();
        cancelled.cancel();
        let observed = watcher.join().unwrap();
        let launched = launched.unwrap_or_else(|failure| {
            architecture::failed_launch(fixture, project, &since, &controller, true);
            std::panic::resume_unwind(failure)
        });
        let release = launched["codexRelease"].as_str().unwrap();
        assert!(
            release.len() <= 64
                && release.starts_with(|character: char| character.is_ascii_digit())
                && release
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b".-".contains(&byte)),
            "managed Codex release metadata was invalid"
        );
        eprintln!("K25 managed_codex_release={release}");
        observed
    });
    let mut seeds = BTreeMap::new();
    let mut events = 0;
    let mut terminated_seeds = 0;
    let mut api_error = None;
    let mut invalid_event = false;
    let mut incomplete_final_event = false;
    let mut failed_seed = false;
    for event in serde_json::Deserializer::from_slice(&watched.stdout).into_iter::<Value>() {
        let event = match event {
            Ok(event) => event,
            Err(error) if error.is_eof() => {
                incomplete_final_event = true;
                break;
            }
            Err(_) => {
                invalid_event = true;
                break;
            }
        };
        events += 1;
        if event["type"] == "ERROR" {
            api_error = Some(event["object"]["code"].as_u64().unwrap_or(0));
            continue;
        }
        let pod = &event["object"];
        if pod["metadata"]["labels"]["spacesuit.dev/scope"] != "compute" {
            continue;
        }
        for init in pod["status"]["initContainerStatuses"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let state = &init["state"]["terminated"];
            if state.is_null() {
                continue;
            }
            terminated_seeds += 1;
            if state["exitCode"] != 0 {
                failed_seed = true;
                continue;
            }
            match (
                pod["metadata"]["uid"].as_str(),
                state["startedAt"]
                    .as_str()
                    .and_then(|time| time.parse::<jiff::Timestamp>().ok()),
                state["finishedAt"]
                    .as_str()
                    .and_then(|time| time.parse::<jiff::Timestamp>().ok()),
            ) {
                (Some(uid), Some(start), Some(finish)) if finish >= start => {
                    seeds.insert(
                        uid.to_owned(),
                        (finish.as_nanosecond() - start.as_nanosecond()) as f64 / 1e6,
                    );
                }
                _ => invalid_event = true,
            }
        }
    }
    let stderr = String::from_utf8_lossy(&watched.stderr);
    let category = if stderr.trim().is_empty() {
        "none"
    } else if stderr.contains("unknown flag:") {
        "unsupported_cli_flag"
    } else if stderr.contains("too old resource version") {
        "resource_version_expired"
    } else if stderr.contains("Unauthorized") || stderr.contains("Forbidden") {
        "authorization"
    } else if stderr.contains("timed out") || stderr.contains("deadline exceeded") {
        "timeout"
    } else if stderr.contains("Unable to connect") || stderr.contains("connection refused") {
        "transport"
    } else {
        "other"
    };
    let (process, exit_code) = match watched.process {
        NativeProcessTermination::Exit { exit_code } => ("exit", Some(exit_code)),
        NativeProcessTermination::Signal { .. } => ("signal", None),
    };
    eprintln!(
        "K25 seed_watch termination={:?} process={process} exit_code={exit_code:?} stderr_category={category} events={events} terminated_seed_events={terminated_seeds} exact_seed_pods={} api_error_code={api_error:?} incomplete_final_event={incomplete_final_event} invalid_event={invalid_event} failed_seed={failed_seed}",
        watched.termination,
        seeds.len()
    );
    assert_eq!(
        watched.termination,
        SupervisedTermination::Cancelled,
        "initial Pod watch was unavailable or exceeded its memory bound"
    );
    assert!(
        api_error.is_none() && !invalid_event && !failed_seed,
        "initial Pod watch did not provide valid successful seed evidence"
    );
    assert!(
        !bound.is_empty(),
        "first provisioning observation unavailable"
    );
    assert_eq!(seeds.len(), 1, "initial seed lifecycle was not observed");
    eprintln!(
        "K25 first_seed_ms={:?} timestamp_resolution_ms=1000",
        seeds.values().collect::<Vec<_>>()
    );
    eprintln!(
        "K25 first_launch_ms={:.3} pvc_creation_to_observed_bound_upper_ms={:?} poll_ms=250 max_kubectl_observation_ms={:.3} first_pull=not_measured image_source=locally_cached_immutable_candidates",
        started.elapsed().as_secs_f64() * 1000.0,
        bound.values().collect::<Vec<_>>(),
        max_rtt.as_secs_f64() * 1000.0
    );
    let volumes = kubectl(&["get", "pv"]);
    let selected_volumes: Vec<_> = volumes["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|volume| volume["spec"]["claimRef"]["namespace"] == namespace)
        .collect();
    assert!(
        !selected_volumes.is_empty(),
        "first environment PVs missing"
    );
    for volume in &selected_volumes {
        assert!(
            volume["spec"]["hostPath"].is_object(),
            "storage attach requires a separate applicable measurement"
        );
    }
    assert!(
        kubectl(&["get", "volumeattachments"])["items"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    eprintln!(
        "K25 storage_attach=not_applicable observed_hostPath=true owned_environment_pvs={} volume_attachments=0 reason=hostPath_has_no_separate_storage_attach_operation; mount_work_remains_in_launch_time",
        selected_volumes.len()
    );
}

fn bare_sample(fixture: &InstalledFixture, project: &Id) {
    let original = environment_pod(fixture, project);
    let namespace = fixture.deployment.workload_namespace.name.as_str();
    let original_claims = claims(&fixture.deployment);
    stop(project);
    kube(
        &[
            "wait",
            "--for=delete",
            "pod",
            original["metadata"]["name"].as_str().unwrap(),
            "-n",
            namespace,
            "--timeout=90s",
        ],
        vec![],
    );
    {
        let name = unique_id("wp026-k25-bare").unwrap();
        let mut spec = original["spec"].clone();
        let object = spec.as_object_mut().unwrap();
        object.remove("initContainers");
        object.remove("hostname");
        object.remove("subdomain");
        object.insert("restartPolicy".into(), json!("Never"));
        let container = spec["containers"][0].as_object_mut().unwrap();
        container.insert(
            "command".into(),
            json!(["/bin/sh", "-c", format!("{CHECK}; exec sleep 300")]),
        );
        for key in [
            "args",
            "startupProbe",
            "readinessProbe",
            "livenessProbe",
            "lifecycle",
        ] {
            container.remove(key);
        }
        let pod = json!({"apiVersion":"v1", "kind":"Pod", "metadata":{"name":name, "namespace":namespace, "labels":{"spacesuit.dev/k25-bare":name}}, "spec":spec});
        let before = Instant::now();
        let created: Value = serde_json::from_slice(&kube(
            &["create", "-f", "-", "-o", "json"],
            serde_json::to_vec(&pod).unwrap(),
        ))
        .unwrap();
        let uid = created["metadata"]["uid"].as_str().unwrap();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            kube(
                &[
                    "wait",
                    "--for=condition=Ready",
                    "pod",
                    name.as_str(),
                    "-n",
                    namespace,
                    "--timeout=120s",
                ],
                vec![],
            );
            kube(
                &[
                    "exec",
                    "-n",
                    namespace,
                    name.as_str(),
                    "--container",
                    "environment",
                    "--",
                    "/bin/sh",
                    "-c",
                    CHECK,
                ],
                vec![],
            );
            before.elapsed().as_secs_f64() * 1000.0
        }));
        // The API checks the exact created UID atomically. A replacement is
        // never deleted, and product restart waits for writer disappearance.
        let path = format!("/api/v1/namespaces/{namespace}/pods/{name}");
        kube(
            &["delete", "--raw", &path, "-f", "-"],
            serde_json::to_vec(
                &json!({"apiVersion":"v1","kind":"DeleteOptions","preconditions":{"uid":uid}}),
            )
            .unwrap(),
        );
        kube(
            &[
                "wait",
                "--for=delete",
                "pod",
                name.as_str(),
                "-n",
                namespace,
                "--timeout=90s",
            ],
            vec![],
        );
        let elapsed = result.expect("bare Pod measurement failed after exact cleanup");
        eprintln!(
            "K25 bare_pod_create_to_ready_and_independent_shell_check_ms={elapsed:.3} samples=1 image_storage_mounts_security_resources=same_stopped_environment"
        );
    }
    assert_eq!(claims(&fixture.deployment), original_claims);
    launch(project);
    verify(project);
}

fn controller_logs(fixture: &InstalledFixture, since: &str, before: &Value) -> Vec<u8> {
    let namespace = fixture.deployment.system_namespace.name.as_str();
    let name = before["metadata"]["name"].as_str().unwrap();
    let limit = format!("--limit-bytes={}", profiling::LIMIT);
    let logs = kube(
        &[
            "logs",
            "-n",
            namespace,
            name,
            "-c",
            "controller",
            "--since-time",
            since,
            &limit,
        ],
        vec![],
    );
    let after = kubectl(&["get", "pod", name, "-n", namespace]);
    assert_eq!(after["metadata"]["uid"], before["metadata"]["uid"]);
    assert_eq!(
        after["status"]["containerStatuses"][0]["restartCount"],
        before["status"]["containerStatuses"][0]["restartCount"]
    );
    assert!(
        logs.len() < profiling::LIMIT,
        "Controller diagnostic window reached its byte limit"
    );
    logs
}

fn phases(logs: &[u8], totals: &mut BTreeMap<String, Vec<f64>>, profile: bool, strong: bool) {
    if profile {
        profiling::report("start-and-proof", "controller", logs);
    }
    let lines: Vec<_> = logs
        .split(|byte| *byte == b'\n')
        .filter_map(|line| std::str::from_utf8(line).ok())
        .collect();
    let records: Vec<BTreeMap<_, _>> = lines
        .iter()
        .filter_map(|line| line.strip_prefix("spacesuit-phase "))
        .map(|line| {
            line.split_whitespace()
                .filter_map(|field| field.split_once('='))
                .collect()
        })
        .collect();
    if records.iter().any(|fields| {
        !fields.get("phase").is_some_and(|phase| {
            !phase.is_empty()
                && phase
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || b".-".contains(&byte))
        }) || fields
            .get("operation")
            .is_none_or(|operation| operation.is_empty())
            || fields
                .get("start_us")
                .and_then(|value| value.parse::<u128>().ok())
                .zip(
                    fields
                        .get("duration_us")
                        .and_then(|value| value.parse::<u128>().ok()),
                )
                .and_then(|(start, duration)| start.checked_add(duration))
                .is_none()
    }) {
        return profiling::partial("phase-extraction", "controller", "invalid-phase-metadata");
    }
    let mut roots: Vec<_> = records
        .iter()
        .filter(|fields| fields.get("phase") == Some(&"runtime.pending-launch"))
        .collect();
    roots.sort_by_key(|fields| fields["start_us"].parse::<u128>().unwrap());
    if !(1..=2).contains(&roots.len()) {
        return profiling::partial(
            "phase-extraction",
            "controller",
            "launch-roots-unavailable-or-ambiguous",
        );
    }
    let mut operations: BTreeMap<_, _> = roots
        .iter()
        .enumerate()
        .map(|(index, root)| {
            (
                root["operation"],
                if index == 0 { "start" } else { "proof" },
            )
        })
        .collect();
    let links: Vec<BTreeMap<_, _>> = lines
        .iter()
        .filter_map(|line| line.strip_prefix("spacesuit-phase-link "))
        .map(|line| {
            line.split_whitespace()
                .filter_map(|field| field.split_once('='))
                .collect()
        })
        .collect();
    if links
        .iter()
        .any(|link| !link.contains_key("parent") || !link.contains_key("operation"))
    {
        return profiling::partial("phase-extraction", "controller", "invalid-phase-link");
    }
    loop {
        let count = operations.len();
        for link in &links {
            if let Some(kind) = operations.get(link["parent"]).copied() {
                operations.insert(link["operation"], kind);
            }
        }
        if operations.len() == count {
            break;
        }
    }
    let mut intervals = BTreeMap::new();
    let mut observed_totals = BTreeMap::<String, Vec<f64>>::new();
    for fields in records
        .iter()
        .filter(|fields| operations.contains_key(fields["operation"]))
    {
        let phase = fields["phase"];
        let start: u128 = fields["start_us"].parse().unwrap();
        let duration: u128 = fields["duration_us"].parse().unwrap();
        observed_totals
            .entry(format!("{}.{}", operations[fields["operation"]], phase))
            .or_default()
            .push(duration as f64 / 1000.0);
        if operations[fields["operation"]] == "start" {
            intervals.insert(phase.to_owned(), (start, start + duration));
        }
    }
    if !intervals.contains_key("runtime.launch") {
        return profiling::partial("phase-extraction", "controller", "launch-phase-unavailable");
    }
    let admissions: Vec<_> = records
        .iter()
        .filter(|fields| {
            fields.get("phase") == Some(&"kubernetes.boot-open")
                && operations.get(fields["operation"]) == Some(&"start")
        })
        .collect();
    if admissions.len() != 1 {
        return profiling::partial(
            "phase-extraction",
            "controller",
            "admission-metadata-unavailable-or-ambiguous",
        );
    }
    let operation = admissions[0]["operation"];
    let phase = |name| {
        let matching: Vec<_> = records
            .iter()
            .filter(|fields| fields["operation"] == operation && fields["phase"] == name)
            .collect();
        if matching.len() != 1 {
            return None;
        }
        let start: u128 = matching[0]["start_us"].parse().unwrap();
        Some((
            start,
            start + matching[0]["duration_us"].parse::<u128>().unwrap(),
        ))
    };
    if strong {
        let [
            Some(created),
            Some(started),
            Some(primary),
            Some(policy),
            Some(protection),
            Some(preopen),
            Some(open),
        ] = [
            "kubernetes.policy-create",
            "kubernetes.primary-start",
            "kubernetes.primary-network",
            "kubernetes.policy-network-readiness",
            "kubernetes.protection-readback",
            "kubernetes.preopen-checks",
            "kubernetes.boot-open",
        ]
        .map(phase)
        else {
            return profiling::partial(
                "phase-extraction",
                "controller",
                "admission-phase-unavailable-or-ambiguous",
            );
        };
        assert!(created.1 <= started.0 && started.1 <= primary.0.min(policy.0));
        assert!(primary.1.max(policy.1) <= protection.0);
        assert!(protection.1 <= preopen.0 && preopen.1 <= open.0);
        let overlap = primary
            .1
            .min(policy.1)
            .saturating_sub(primary.0.max(policy.0));
        assert!(
            overlap > 0,
            "K33 did not observe parallel network admission"
        );
        observed_totals
            .entry("network-overlap".into())
            .or_default()
            .push(overlap as f64 / 1000.0);
    }
    for (phase, samples) in observed_totals {
        totals.entry(phase).or_default().extend(samples);
    }
}

#[test]
fn startup_phase_collection_respects_mode() {
    let normal = concat!(
        "spacesuit-phase operation=launch phase=runtime.pending-launch start_us=10 duration_us=1000\n",
        "spacesuit-phase operation=launch phase=runtime.launch start_us=20 duration_us=900\n",
        "spacesuit-phase operation=launch phase=kubernetes.seed-template-completion start_us=30 duration_us=100\n",
        "spacesuit-phase operation=launch phase=kubernetes.boot-open start_us=140 duration_us=10\n",
    );
    let mut normal_totals = BTreeMap::new();
    phases(normal.as_bytes(), &mut normal_totals, false, false);
    assert_eq!(normal_totals["start.runtime.launch"], vec![0.9]);
    assert_eq!(
        normal_totals["start.kubernetes.seed-template-completion"],
        vec![0.1]
    );
    let mut incomplete_strong = BTreeMap::new();
    phases(normal.as_bytes(), &mut incomplete_strong, false, true);
    assert!(incomplete_strong.is_empty());
    let strong = format!(
        "{normal}{}",
        concat!(
            "spacesuit-phase operation=launch phase=kubernetes.policy-create start_us=21 duration_us=5\n",
            "spacesuit-phase operation=launch phase=kubernetes.primary-start start_us=27 duration_us=5\n",
            "spacesuit-phase operation=launch phase=kubernetes.primary-network start_us=33 duration_us=5\n",
            "spacesuit-phase operation=launch phase=kubernetes.policy-network-readiness start_us=34 duration_us=6\n",
            "spacesuit-phase operation=launch phase=kubernetes.protection-readback start_us=41 duration_us=5\n",
            "spacesuit-phase operation=launch phase=kubernetes.preopen-checks start_us=47 duration_us=5\n",
        )
    );
    let mut strong_totals = BTreeMap::new();
    phases(strong.as_bytes(), &mut strong_totals, false, true);
    assert_eq!(strong_totals["start.runtime.launch"], vec![0.9]);
    assert_eq!(strong_totals["network-overlap"], vec![0.004]);
}

fn native_rpc_summary(bytes: &[u8], read_ok: bool) -> Value {
    use receipt_schema::{MAX_RECORDS, Record};
    let mut valid = read_ok && bytes.len() <= MAX_BYTES && bytes.ends_with(b"\n");
    let mut records = Vec::new();
    for line in bytes[..bytes.len().min(MAX_BYTES)].split_inclusive(|byte| *byte == b'\n') {
        let Ok(record) = serde_json::from_slice::<Record>(line) else {
            valid = false;
            break;
        };
        let shape = match (record.method, record.stage) {
            (None, "stream-start" | "stream-complete" | "capped") => {
                record.connection == 0 && record.request == 0
            }
            (None, "connection-open" | "connection-close") => {
                record.connection > 0 && record.request == 0
            }
            (
                Some("turn/start" | "turn/steer" | "thread/settings/update"),
                "received"
                | "forwarded"
                | "reply-result-received"
                | "reply-error-received"
                | "reply-forwarded",
            ) => record.connection > 0 && record.request > 0,
            _ => false,
        };
        if records.len() == MAX_RECORDS || record.version != 1 || !shape {
            valid = false;
            break;
        }
        records.push(record);
    }
    let mut requests = BTreeMap::<(u64, u64, &str), Vec<&str>>::new();
    for record in &records {
        if let Some(method) = record.method {
            requests
                .entry((record.connection, record.request, method))
                .or_default()
                .push(record.stage);
        }
    }
    let complete = valid
        && records.first().map(|record| record.stage) == Some("stream-start")
        && records.last().map(|record| record.stage) == Some("stream-complete")
        && !records.iter().any(|record| record.stage == "capped");
    let requests: Vec<_> = requests.into_iter().map(|((connection, request, method), stages)|
        json!({"connection":connection,"request":request,"method":method,"observedStages":stages})).collect();
    json!({"readSucceeded":read_ok,"complete":complete,"validatedRecords":records.len(),"requests":requests})
}

#[test]
fn native_rpc_summary_keeps_only_validated_metadata_and_marks_partial_capture() {
    let bytes = br#"{"version":1,"connection":0,"request":0,"method":null,"stage":"stream-start"}
{"version":1,"connection":1,"request":0,"method":null,"stage":"connection-open"}
{"version":1,"connection":1,"request":1,"method":"turn/start","stage":"received"}
{"version":1,"connection":1,"request":0,"method":null,"stage":"connection-close"}
{"version":1,"connection":0,"request":0,"method":null,"stage":"stream-complete"}
"#;
    let summary = native_rpc_summary(bytes, true);
    assert_eq!(summary["complete"], true);
    let observed = &summary["requests"][0]["observedStages"];
    assert_eq!(observed, &json!(["received"]));
    let broken = [bytes.as_slice(), b"{\"private\":\"secret\"}\n"].concat();
    let oversized = vec![b' '; MAX_BYTES + 1];
    for (input, read_ok) in [
        (&bytes[..bytes.len() - 1], true),
        (&broken, true),
        (&oversized, true),
        (bytes.as_slice(), false),
    ] {
        let summary = native_rpc_summary(input, read_ok);
        assert_eq!(summary["complete"], false);
        assert!(!summary.to_string().contains("secret"));
    }
}

#[cfg(windows)]
pub(super) fn codex_console(
    project: &Id,
    thread: &str,
    continuation: Option<(&str, &mut dyn FnMut() -> bool)>,
) -> f64 {
    measured_codex_console(project, thread, continuation, None, false)
}

#[cfg(windows)]
pub(super) fn continue_codex_console(
    project: &Id,
    thread: &str,
    prompt: &str,
    completed: &mut dyn FnMut() -> bool,
) {
    measured_codex_console(project, thread, Some((prompt, completed)), None, true);
}

#[cfg(target_os = "macos")]
pub(super) fn continue_codex_console(
    project: &Id,
    thread: &str,
    prompt: &str,
    completed: &mut dyn FnMut() -> bool,
) {
    mac::codex_console(project, thread, Some((prompt, completed)));
}

#[cfg(windows)]
fn measured_codex_console(
    project: &Id,
    thread: &str,
    continuation: Option<(&str, &mut dyn FnMut() -> bool)>,
    profile_capture: Option<&mut Vec<u8>>,
    continuation_only: bool,
) -> f64 {
    use base64::Engine;
    let profile = profile_capture.is_some();
    // A fresh hidden console isolates TUI bytes from captured test streams.
    // Only this task-owned compact result crosses the adapter boundary.
    let working = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .last()
        .unwrap()
        .join(unique_id("k25").unwrap().as_str());
    std::fs::create_dir(&working).unwrap();
    let result_path = working.join("result.json");
    let completion_path = working.join("completion");
    let completion_temporary = working.join("completion.pending");
    let rpc_receipt_path = working.join("native-rpc.jsonl");
    let profile_path = working.join("profile.log");
    let adapter = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/installation/live_tests/clients/codex-console.ps1");
    let quote = |text: &str| format!("'{}'", text.replace('\'', "''"));
    let continuation_arguments = continuation.as_ref().map_or(String::new(), |(prompt, _)| {
        format!(
            " -Prompt {} -CompletionPath {} -RpcReceiptPath {}",
            quote(prompt),
            quote(completion_path.to_str().unwrap()),
            quote(rpc_receipt_path.to_str().unwrap())
        )
    });
    let profile_arguments = if profile {
        format!(" -ProfilePath {}", quote(profile_path.to_str().unwrap()))
    } else {
        String::new()
    };
    let readiness_arguments = if continuation_only {
        " -ContinuationOnly"
    } else {
        ""
    };
    let inner = format!(
        "& {} -Cli {} -RegisteredProject {} -Thread {} -ResultPath {} -DeadlineSeconds 60{continuation_arguments}{profile_arguments}{readiness_arguments}; exit $LASTEXITCODE",
        quote(adapter.to_str().unwrap()),
        quote(&setting("SPACESUIT_K8S_TEST_CLI")),
        quote(project.as_str()),
        quote(thread),
        quote(result_path.to_str().unwrap())
    );
    let encoded = base64::engine::general_purpose::STANDARD.encode(
        inner
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>(),
    );
    let continuing = continuation.is_some();
    let wait = if continuing {
        format!(
            "$clock=[Diagnostics.Stopwatch]::StartNew(); while (-not $child.WaitForExit(100)) {{ if ((Test-Path -LiteralPath {0}) -and [IO.File]::ReadAllText({0}) -ceq 'abort') {{ if (-not $child.WaitForExit(10000)) {{ throw 'Client continuation aborted' }}; break }}; if ($clock.Elapsed.TotalSeconds -ge 330) {{ throw 'Client adapter deadline expired' }} }}",
            quote(completion_path.to_str().unwrap())
        )
    } else {
        "if (-not $child.WaitForExit(90000)) { throw 'Client adapter deadline expired' }".to_owned()
    };
    let wrapper = format!(
        "$ErrorActionPreference='Stop'; $child=$null; try {{ $child=Start-Process -FilePath (Get-Process -Id $PID).Path -ArgumentList @('-NoLogo','-NoProfile','-EncodedCommand','{encoded}') -WorkingDirectory {} -WindowStyle Hidden -PassThru; {wait}; exit $child.ExitCode }} finally {{ if ($child -and -not $child.HasExited) {{ $child.Kill($true); $null=$child.WaitForExit(5000) }}; if ($child) {{ $child.Dispose() }} }}",
        quote(working.to_str().unwrap())
    );
    let run = || {
        fixture_command("pwsh", &["-NoLogo", "-NoProfile", "-Command", &wrapper])
            .run_supervised_secret(
                zeroize::Zeroizing::default(),
                SupervisionLimits::new(
                    65536,
                    65536,
                    Duration::from_secs(if continuing { 345 } else { 105 }),
                )
                .unwrap(),
                CancellationToken::default(),
            )
    };
    let mut completion = Ok(());
    let mut publication = Ok(());
    let outcome = if let Some((_, completed)) = continuation {
        std::thread::scope(|scope| {
            let child = scope.spawn(run);
            completion = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let deadline = Instant::now() + Duration::from_secs(300);
                loop {
                    assert!(
                        !child.is_finished(),
                        "client adapter exited before completion"
                    );
                    if completed() {
                        break;
                    }
                    assert!(
                        Instant::now() < deadline,
                        "interactive model completion timed out"
                    );
                    std::thread::sleep(Duration::from_secs(2));
                }
            }));
            publication = std::fs::write(
                &completion_temporary,
                if completion.is_ok() {
                    "complete"
                } else {
                    "abort"
                },
            )
            .and_then(|()| std::fs::rename(&completion_temporary, &completion_path));
            child.join()
        })
    } else {
        Ok(run())
    };
    let bytes = std::fs::read(&result_path);
    let result = bytes
        .as_ref()
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(bytes).ok());
    let mut diagnostic = json!({"resultAvailable":bytes.is_ok(), "resultParsed":result.is_some()});
    if let Some(result) = &result {
        diagnostic["client"] = json!(if result["client"] == "codex" {
            "codex"
        } else {
            "unrecognized"
        });
        diagnostic["stage"] = json!(
            result["stage"]
                .as_str()
                .filter(
                    |stage| ["prepare", "attach", "continue", "complete", "cleanup"]
                        .contains(stage)
                )
                .unwrap_or("unrecognized")
        );
        for key in [
            "passed",
            "composerSeen",
            "configuredThreadSeen",
            "statusRequested",
            "statusCommandEchoed",
            "promptSubmitted",
            "finalNativeTurnStartErrorTextVisible",
            "finalUnavailableThreadTextVisible",
            "finalQueuedFollowupPromptVisible",
            "finalAfterToolPromptVisible",
            "finalAfterTurnPromptVisible",
            "completionObserved",
            "directoryFieldSeen",
            "expectedDirectorySeen",
            "expectedDirectoryFieldSeen",
            "sessionFieldSeen",
            "expectedSessionFieldSeen",
            "footerIdentityCurrent",
            "composerCurrent",
            "footerWaitingCurrent",
            "footerErrorCurrent",
            "settledAfterStatus",
            "freshStatusCardSeen",
            "pairingPromptSeen",
            "pairingDeclined",
            "footerNonEmptySeen",
            "expectedThreadAnywhere",
            "footerFormatMismatch",
            "waitingStateSeen",
            "knownErrorSeen",
            "trustPromptSeen",
            "updatePromptSeen",
            "finalConsoleRead",
        ] {
            diagnostic[key] = json!(result[key].as_bool());
        }
        for key in [
            "pollMs",
            "remainingProcessId",
            "consoleReads",
            "nonEmptyReads",
            "composerRowsMax",
            "spacesuitProcessId",
        ] {
            diagnostic[key] = json!(result[key].as_u64());
        }
        diagnostic["consoleGeometry"] =
            json!(result["consoleGeometry"].as_array().filter(|values| {
                values.len() == 6 && values.iter().all(|value| value.as_u64().is_some())
            }));
        diagnostic["finalPromptViewportCursorOffsets"] = json!(
            result["finalPromptViewportCursorOffsets"]
                .as_array()
                .filter(|values| values.iter().all(|value| value.as_i64().is_some()))
        );
        diagnostic["spacesuitExitCode"] = json!(result["spacesuitExitCode"].as_i64());
        diagnostic["finalConsoleFailureClass"] =
            json!(result["finalConsoleFailureClass"].as_str().filter(|class| {
                [
                    "unclassified",
                    "process-exit-error",
                    "native-start-error",
                    "tunnel-error",
                    "multiple",
                ]
                .contains(class)
            }));
        diagnostic["failureCode"] = json!(result["failureCode"].as_str().filter(|code| {
            [
                "console-state",
                "console-dimensions",
                "console-read",
                "console-input",
                "client-exited",
                "readiness-deadline",
                "command-deadline",
                "console-required",
                "console-open",
                "result-exists",
                "continuation-aborted",
                "completion-deadline",
                "unexpected",
                "cleanup-failed",
            ]
            .contains(code)
        }));
        for key in [
            "configuredThreadMs",
            "statusSubmittedMs",
            "readyMs",
            "spacesuitExitMs",
            "startBeforeMs",
            "startUtcMs",
            "startAfterMs",
            "readyBeforeMs",
            "readyUtcMs",
            "readyAfterMs",
        ] {
            diagnostic[key] = json!(
                result[key]
                    .as_f64()
                    .filter(|value| value.is_finite() && *value >= 0.0)
            );
        }
        diagnostic["failure"] = json!(match result["failure"].as_str() {
            Some(
                kind @ ("RuntimeException"
                | "MethodInvocationException"
                | "InvalidOperationException"
                | "Win32Exception"
                | "IOException"
                | "UnauthorizedAccessException"
                | "ParameterBindingException"
                | "ParameterBindingValidationException"
                | "CommandNotFoundException"
                | "FileNotFoundException"),
            ) => Some(kind),
            Some(_) => Some("unrecognized"),
            None => None,
        });
    }
    if continuing {
        use std::io::Read;
        let mut bytes = Vec::new();
        let read_ok = std::fs::File::open(&rpc_receipt_path)
            .and_then(|file| file.take((MAX_BYTES + 1) as u64).read_to_end(&mut bytes))
            .is_ok();
        diagnostic["nativeRpc"] = native_rpc_summary(&bytes, read_ok);
    }
    let profile_bytes = profile.then(|| {
        use std::io::Read;
        let mut bytes = Vec::new();
        std::fs::File::open(&profile_path)
            .and_then(|file| {
                file.take((profiling::LIMIT + 1) as u64)
                    .read_to_end(&mut bytes)
            })
            .map(|_| bytes)
    });
    let files_removed = [
        &result_path,
        &completion_path,
        &completion_temporary,
        &rpc_receipt_path,
        &profile_path,
    ]
    .map(std::fs::remove_file);
    let directory_removed = std::fs::remove_dir(&working);
    let files_removed_successfully = files_removed.iter().all(|result| {
        result.as_ref().map_or_else(
            |error| error.kind() == std::io::ErrorKind::NotFound,
            |_| true,
        )
    });
    let observed_outcome = outcome
        .as_ref()
        .ok()
        .and_then(|result| result.as_ref().ok());
    diagnostic["outerOutcomeAvailable"] = json!(observed_outcome.is_some());
    diagnostic["outerNaturalTermination"] = json!(
        observed_outcome
            .is_some_and(|outcome| outcome.termination == SupervisedTermination::Natural)
    );
    diagnostic["outerSuccessfulExit"] = json!(observed_outcome.is_some_and(|outcome| {
        outcome.process == NativeProcessTermination::Exit { exit_code: 0 }
    }));
    diagnostic["completionPublished"] = json!(continuing && publication.is_ok());
    diagnostic["filesRemoved"] = json!(files_removed_successfully);
    diagnostic["directoryRemoved"] = json!(directory_removed.is_ok());
    eprintln!(
        "{} client_adapter={diagnostic}",
        if continuing { "K23" } else { "K25" }
    );
    if let Err(panic) = completion {
        std::panic::resume_unwind(panic);
    }
    assert!(
        files_removed_successfully,
        "owned client files cleanup failed"
    );
    directory_removed.expect("owned client directory cleanup failed");
    publication.expect("client completion publication failed");
    let outcome = outcome
        .expect("client adapter worker panicked")
        .expect("client adapter supervision failed");
    assert_eq!(
        outcome.termination,
        SupervisedTermination::Natural,
        "client adapter timed out"
    );
    assert_eq!(
        outcome.process,
        NativeProcessTermination::Exit { exit_code: 0 },
        "actual client adapter failed; private output not retained"
    );
    let result = result.expect("client measurement result unavailable or invalid");
    assert!(result["passed"].as_bool() == Some(true));
    if continuing {
        assert!(result["promptSubmitted"].as_bool() == Some(true));
        assert!(result["completionObserved"].as_bool() == Some(true));
    }
    if let Some(capture) = profile_capture {
        match profile_bytes.unwrap() {
            Ok(bytes) if result["profileIncomplete"] != true => {
                *capture = bytes;
                if profiling::report("codex-attachment", "native", capture) {
                    profiling::native_timing(capture, &result);
                }
            }
            _ => profiling::partial("codex-attachment", "native", "profile-metadata-unavailable"),
        }
    }
    result["readyMs"]
        .as_f64()
        .filter(|value| value.is_finite() && *value >= 0.0)
        .unwrap()
}

#[cfg(target_os = "macos")]
fn measured_codex_console(
    project: &Id,
    thread: &str,
    continuation: Option<(&str, &mut dyn FnMut() -> bool)>,
    profile_capture: Option<&mut Vec<u8>>,
    _continuation_only: bool,
) -> f64 {
    if profile_capture.is_some() {
        profiling::partial(
            "codex-attachment",
            "native",
            "Mac-profile-capture-unavailable",
        );
    }
    mac::codex_console(project, thread, continuation)
}

fn resource_command(
    program: &str,
    arguments: &[&str],
    cancellation: &CancellationToken,
) -> Result<Vec<u8>, String> {
    let action = if program == "kubectl" {
        "summary"
    } else {
        arguments[0]
    };
    if cancellation.is_cancelled() {
        return Err(format!("resource {action} cancelled"));
    }
    let drain = Duration::from_secs(1);
    // Bound a hung command independently of the observation target.
    let timeout = Duration::from_secs(if program == "kubectl" { 30 } else { 300 });
    let before = Instant::now();
    let output = fixture_command(program, arguments)
        .run_supervised_secret(
            zeroize::Zeroizing::default(),
            SupervisionLimits::new(
                1024 * 1024,
                if program == "kubectl" {
                    1024 * 1024
                } else {
                    64 * 1024
                },
                timeout,
            )
            .unwrap()
            .with_drain_timeout(drain)
            .unwrap(),
            cancellation.clone(),
        )
        .map_err(|_| format!("resource {action} supervision failed"))?;
    if output.termination != SupervisedTermination::Natural
        || output.process != (NativeProcessTermination::Exit { exit_code: 0 })
    {
        return Err(format!(
            "resource {action} failed: elapsed_seconds={:.3} termination={:?} process={:?}",
            before.elapsed().as_secs_f64(),
            output.termination,
            output.process
        ));
    }
    Ok(output.stdout)
}

fn resource_window(fixture: &InstalledFixture, project: &Id, nodes: &[String], active: bool) {
    let pods = kubectl(&["get", "pods", "--all-namespaces"]);
    let compute: Vec<_> = pods["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|pod| {
            pod["metadata"]["namespace"] == fixture.deployment.workload_namespace.name.as_str()
                && pod["metadata"]["labels"]["spacesuit.dev/scope"] == "compute"
        })
        .collect();
    assert_eq!(
        compute.len(),
        2,
        "resource window requires two environments"
    );
    assert!(compute.iter().all(|pod| {
        pod["spec"]["containers"].as_array().unwrap().len() == 1
            && pod["status"]["conditions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|condition| condition["type"] == "Ready" && condition["status"] == "True")
    }));
    let mut targets = Vec::new();
    for pod in pods["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|pod| pod["status"]["phase"] == "Running")
    {
        for container in pod["spec"]["containers"].as_array().unwrap() {
            let name = container["name"].as_str().unwrap();
            let namespace = pod["metadata"]["namespace"].as_str().unwrap();
            let group = if namespace == fixture.deployment.system_namespace.name.as_str()
                && matches!(name, "controller" | "hub")
            {
                Group::ControlPlane
            } else if [
                fixture.deployment.system_namespace.name.as_str(),
                fixture.deployment.workload_namespace.name.as_str(),
                fixture.deployment.network_engine.namespace.name.as_str(),
            ]
            .contains(&namespace)
            {
                Group::OtherProduct
            } else {
                Group::Infrastructure
            };
            targets.push(Target {
                uid: pod["metadata"]["uid"].as_str().unwrap().to_owned(),
                container: name.to_owned(),
                group,
            });
        }
    }
    assert_eq!(
        targets
            .iter()
            .filter(|target| target.group == Group::ControlPlane)
            .count(),
        2,
        "actual Hub and Controller required"
    );
    for name in ["controller", "hub"] {
        assert_eq!(
            targets
                .iter()
                .filter(|target| target.group == Group::ControlPlane && target.container == name)
                .count(),
            1
        );
    }
    let expected_targets: std::collections::BTreeSet<_> = targets
        .iter()
        .map(|target| (target.uid.clone(), target.container.clone()))
        .collect();
    let started = Instant::now();
    let mut observations =
        Observations::new(targets, nodes.to_vec(), jiff::Timestamp::now()).unwrap();
    let window = Duration::from_secs(WINDOW_SECONDS);
    let cancellation = CancellationToken::default();
    let stop_work = CancellationToken::default();
    let context = setting("SPACESUIT_K8S_TEST_CONTEXT");
    let cli = setting("SPACESUIT_K8S_TEST_CLI");
    let (sampled, worked) = std::thread::scope(|scope| {
        let worker = active.then(|| scope.spawn(|| {
            let worked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<usize, String> {
                let output_limit = (4 * 1024 * 1024).to_string();
                let mut completed = 0;
                while completed == 0 || !stop_work.is_cancelled() {
                    resource_command(&cli, &[
                        "exec", "--registered-project", project.as_str(),
                        "--timeout-seconds", "240", "--maximum-buffered-bytes", &output_limit,
                        "--maximum-retained-bytes", &output_limit, "--", "/bin/sh", "-c",
                        "set -eu; n=$(cat /workspace/k25-active 2>/dev/null || printf 0); n=$((n+1)); printf '%s' \"$n\" > /workspace/k25-active; test \"$(cat /workspace/k25-active)\" = \"$n\"",
                    ], &cancellation)?;
                    let status = resource_command(&cli, &[
                        "status", "--project", project.as_str(), "--format", "json",
                    ], &cancellation)?;
                    serde_json::from_slice::<Value>(&status)
                        .map_err(|_| "active resource status returned invalid JSON".to_owned())?;
                    completed += 1;
                    // The owner wakes this wait when observation ends.
                    std::thread::park_timeout(Duration::from_secs(5));
                }
                Ok(completed)
            }));
            if !matches!(worked, Ok(Ok(_))) {
                cancellation.cancel();
            }
            worked.unwrap_or_else(|failure| std::panic::resume_unwind(failure))
        }));
        let sampled = std::panic::catch_unwind(std::panic::AssertUnwindSafe(
            || -> Result<Duration, String> {
                loop {
                    if worker.as_ref().is_some_and(|worker| worker.is_finished()) {
                        return Err(
                            "active resource workload ended before measurement completed".into(),
                        );
                    }
                    let summaries: Result<Vec<Value>, String> = nodes
                        .iter()
                        .map(|node| {
                            let bytes = resource_command(
                                "kubectl",
                                &[
                                    "--context",
                                    &context,
                                    "get",
                                    "--raw",
                                    &format!("/api/v1/nodes/{node}/proxy/stats/summary"),
                                ],
                                &cancellation,
                            )?;
                            serde_json::from_slice(&bytes)
                                .map_err(|_| "resource Summary returned invalid JSON".to_owned())
                        })
                        .collect();
                    observations.push(&summaries?)?;
                    let elapsed = started.elapsed();
                    if elapsed >= window {
                        return Ok(elapsed);
                    }
                    // Kubelet caches samples; retain repeats without inventing zero-CPU intervals.
                    std::thread::sleep(Duration::from_secs(5));
                }
            },
        ));
        stop_work.cancel();
        // A telemetry error ends observation; let any active operation finish.
        let worked = worker.map(|worker| {
            worker.thread().unpark();
            worker.join()
        });
        (sampled, worked)
    });
    cancellation.cancel();
    // Retain coverage before any later identity, usefulness or budget assertion can fail.
    eprintln!(
        "K25 resource_coverage active={active} elapsed_seconds={:.3} {}",
        started.elapsed().as_secs_f64(),
        observations.coverage_diagnostics()
    );
    if let Ok(Err(error)) = &sampled {
        eprintln!("K25 resource_sampler_error={error} measurements=partial acceptance=unproven");
    }
    if let Some(Ok(Err(error))) = &worked {
        eprintln!("K25 resource_workload_error={error}");
    }
    let window_name = if active {
        "active_public_exec_and_status"
    } else {
        "idle"
    };
    let verified = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if let Some(worked) = worked {
            let completed = worked
                .unwrap_or_else(|failure| std::panic::resume_unwind(failure))
                .unwrap();
            assert!(
                completed > 0,
                "active resource window completed no useful-work rounds"
            );
            eprintln!("K25 active_completed_exec_and_status_rounds={completed}");
        }
        let measured_elapsed = sampled
            .unwrap_or_else(|failure| std::panic::resume_unwind(failure))
            .unwrap_or_else(|_| started.elapsed());
        let final_pods = kubectl(&["get", "pods", "--all-namespaces"]);
        let final_targets: std::collections::BTreeSet<_> = final_pods["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|pod| pod["status"]["phase"] == "Running")
            .flat_map(|pod| {
                pod["spec"]["containers"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(move |container| {
                        (
                            pod["metadata"]["uid"].as_str().unwrap().to_owned(),
                            container["name"].as_str().unwrap().to_owned(),
                        )
                    })
            })
            .collect();
        assert_eq!(
            final_targets, expected_targets,
            "Running Pod/container target set changed during resource window"
        );
        for before in pods["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|pod| pod["status"]["phase"] == "Running")
        {
            let after = final_pods["items"]
                .as_array()
                .unwrap()
                .iter()
                .find(|pod| pod["metadata"]["uid"] == before["metadata"]["uid"])
                .expect("observed Pod was replaced during resource window");
            for container in before["status"]["containerStatuses"].as_array().unwrap() {
                let current = after["status"]["containerStatuses"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|value| value["name"] == container["name"])
                    .unwrap();
                assert_eq!(current["restartCount"], container["restartCount"]);
                assert_eq!(current["containerID"], container["containerID"]);
                assert_eq!(current["ready"], true);
            }
        }
        eprintln!(
            "K25 {}",
            observations
                .report(window_name, !active, measured_elapsed)
                .unwrap()
        );
        eprintln!(
            "K25 cluster_non_pod=node_container_root_minus_aggregate_pods published_timestamp_alignment=whole_seconds disjoint_private_cgroups=verified includes_node_k3s_containerd; shared_Docker_VM_and_host_overhead=unmeasured"
        );
    }));
    if let Err(failure) = verified {
        eprintln!(
            "K25 {}",
            observations.partial_report(window_name, started.elapsed())
        );
        std::panic::resume_unwind(failure);
    }
}

#[test]
#[ignore = "requires exclusive frozen k3d, imported pins, real signed-in Codex and native console adapter; >=20 minutes"]
fn cached_strong_launch_clients_and_resource_measurements() {
    cached_strong_measurements(Some(SAMPLES), &[false, true]);
}

#[test]
#[ignore = "requires exclusive frozen k3d, imported pins and real signed-in Codex; 20 latency samples without resource windows"]
fn cached_strong_latency_measurements() {
    cached_strong_measurements(Some(SAMPLES), &[]);
}

#[test]
#[ignore = "requires exclusive frozen k3d, imported pins and real signed-in Codex; two diagnostic samples, not K25 acceptance"]
fn cached_strong_latency_diagnostics() {
    cached_strong_measurements(Some(2), &[]);
}

#[test]
#[ignore = "requires owned frozen k3d, imported pins and real signed-in Codex; two full ten-minute windows"]
fn cached_strong_resource_measurements() {
    cached_strong_measurements(None, &[false, true]);
}

#[test]
#[ignore = "requires owned frozen k3d, imported pins and real signed-in Codex; active ten-minute window only"]
fn cached_strong_active_resource_measurements() {
    cached_strong_measurements(None, &[true]);
}

#[test]
#[ignore = "requires owned k3d, imported pins, public CLI and selected Codex authentication; one focused feedback sample"]
fn retained_strong_start_useful_command_and_status_feedback() {
    let total = Instant::now();
    let store = OperationsStore::for_current_user().unwrap();
    let name = Id::new("wp026-feedback").unwrap();
    let project = Id::new("wp026-feedback-strong").unwrap();
    assert!(load(&store, &name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
    assert!(store.read_project_runtime(&project).unwrap().is_none());
    let original = object_identities(&["get", "nodes,namespaces,pv"]);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // Keep ordinary installation qualification; omit the broad K25 journey.
        let fixture = installed_fixture(name.as_str(), false);
        fixture
            .store
            .write_project_runtime(&fixture.runtime.bind_project(project.clone()))
            .unwrap();
        model::register_model_project(&fixture, &project, "default-deny", None);
        // Public exec performs the first launch and seeds only synthetic files.
        model::exec(
            &project,
            &[
                "/bin/sh",
                "-c",
                "set -eu; printf 42 > /workspace/k25-value; printf '#!/bin/sh\\nprintf 42\\n' > /workspace/k25-answer.sh",
            ],
            true,
        );
        let old = environment_pod(&fixture, &project);
        let owner: Value = serde_json::from_str(
            old["metadata"]["annotations"]["spacesuit.dev/resource-owner"]
                .as_str()
                .unwrap(),
        )
        .unwrap();
        let expected_claims = claims(&fixture.deployment);
        let setup_ms = total.elapsed().as_secs_f64() * 1000.0;
        let started = Instant::now();
        stop(&project);
        let stop_ms = started.elapsed().as_secs_f64() * 1000.0;
        let started = Instant::now();
        let receipt = measured_launch(&project, None, true);
        let launch_ms = started.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(receipt["environmentId"], owner["environmentId"]);
        let current = environment_pod(&fixture, &project);
        assert_ne!(current["metadata"]["uid"], old["metadata"]["uid"]);
        assert!(
            current["spec"]["initContainers"]
                .as_array()
                .is_none_or(Vec::is_empty)
        );
        assert_eq!(claims(&fixture.deployment), expected_claims);
        let started = Instant::now();
        measured_verify(&project, None);
        let useful_ms = started.elapsed().as_secs_f64() * 1000.0;
        let started = Instant::now();
        let status = public_json(&["status", "--project", project.as_str(), "--format", "json"]);
        let status_ms = started.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(status["environmentId"], receipt["environmentId"]);
        let after = environment_pod(&fixture, &project);
        assert_eq!(after["metadata"]["uid"], current["metadata"]["uid"]);
        for field in ["containerID", "restartCount"] {
            assert_eq!(
                after["status"]["containerStatuses"][0][field],
                current["status"]["containerStatuses"][0][field]
            );
        }
        assert_eq!(claims(&fixture.deployment), expected_claims);
        eprintln!(
            "focused_feedback samples=1 setup_and_first_seed_ms={setup_ms:.3} stop_ms={stop_ms:.3} retained_launch_ready_ms={launch_ms:.3} independent_useful_exec_ms={useful_ms:.3} status_ms={status_ms:.3} source=public_saved_selection strong=true hub=false environments=1 profiling=false full_K25=false before_after_comparability=unestablished"
        );
    }));
    let cleanup = Instant::now();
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
    eprintln!(
        "focused_feedback cleanup_ms={:.3} total_ms={:.3} outcome={}",
        cleanup.elapsed().as_secs_f64() * 1000.0,
        total.elapsed().as_secs_f64() * 1000.0,
        if result.is_ok() { "PASS" } else { "FAIL" }
    );
    if let Err(failure) = result {
        std::panic::resume_unwind(failure);
    }
}

#[test]
#[ignore = "requires owned frozen k3d, imported pins and selected Codex authentication; first environment provisioning only"]
fn first_environment_storage_measurements() {
    let store = OperationsStore::for_current_user().unwrap();
    let name = Id::new("wp026-k25-storage").unwrap();
    let project = Id::new("wp026-k25-storage-strong").unwrap();
    assert!(load(&store, &name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
    assert!(store.read_project_runtime(&project).unwrap().is_none());
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let fixture = installed_fixture(name.as_str(), true);
        reference_cell(&fixture);
        let binding = fixture.runtime.bind_project(project.clone());
        fixture.store.write_project_runtime(&binding).unwrap();
        model::register_model_project(&fixture, &project, "default-deny", None);
        first_launch(&fixture, &project);
        let expected_claims = claims(&fixture.deployment);
        let before = environment_pod(&fixture, &project);
        model::exec(
            &project,
            &[
                "/bin/sh",
                "-c",
                "set -eu; printf 42 > /workspace/k25-value; printf '#!/bin/sh\nprintf 42\n' > /workspace/k25-answer.sh",
            ],
            true,
        );
        verify(&project);
        assert_eq!(claims(&fixture.deployment), expected_claims);
        assert_eq!(
            environment_pod(&fixture, &project)["metadata"]["uid"],
            before["metadata"]["uid"]
        );
        eprintln!(
            "K25 first_provisioning=observed_upper_bound useful_work=independent_public_exec_file_test boot_and_claims=unchanged; no_model_turn_or_latency_series_executed"
        );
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
    assert!(store.read_project_runtime(&project).unwrap().is_none());
    if let Err(failure) = result {
        std::panic::resume_unwind(failure);
    }
}

// Focused admission feedback: no model turn, client matrix or resource window.
fn admission_phases(logs: &[u8], sample: usize) {
    for line in String::from_utf8_lossy(logs).lines() {
        let Some(fields) = line.strip_prefix("spacesuit-phase ") else {
            continue;
        };
        let fields: BTreeMap<_, _> = fields
            .split_whitespace()
            .filter_map(|field| field.split_once('='))
            .collect();
        if let (Some(phase), Some(duration)) = (fields.get("phase"), fields.get("duration_us"))
            && matches!(
                *phase,
                "kubernetes.boot-prepare"
                    | "kubernetes.protection-readback"
                    | "kubernetes.preopen-checks"
                    | "kubernetes.boot-open"
                    | "kubernetes.boot-admitted"
            )
            && let Ok(duration) = duration.parse::<u64>()
        {
            eprintln!("admission_feedback sample={sample} phase={phase} duration_us={duration}");
        }
    }
}

#[test]
#[ignore = "requires the owned local k3d cell and imported private candidates"]
fn strong_warm_start_admission_feedback() {
    let store = OperationsStore::for_current_user().unwrap();
    let original = object_identities(&["get", "nodes,namespaces,pv"]);
    let name = Id::new("wp026-k25").unwrap();
    let project = Id::new("wp026-k25-strong").unwrap();
    assert!(load(&store, &name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
    assert!(store.read_project_runtime(&project).unwrap().is_none());
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let fixture = installed_fixture(name.as_str(), true);
        fixture
            .store
            .write_project_runtime(&fixture.runtime.bind_project(project.clone()))
            .unwrap();
        model::register_model_project(&fixture, &project, "default-deny", None);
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
        let mut previous = None;
        let mut retained_claims = None;
        // The preserved campaign failed at retained start 13 including warm-up.
        for sample in 0..=14 {
            let since = jiff::Timestamp::now().to_string();
            let before = Instant::now();
            let attempt =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| launch(&project)));
            let elapsed = before.elapsed().as_secs_f64() * 1000.0;
            let logs = controller_logs(&fixture, &since, controller);
            admission_phases(&logs, sample);
            eprintln!(
                "admission_feedback sample={sample} ready_ms={elapsed:.3} passed={}",
                attempt.is_ok()
            );
            if let Err(failure) = attempt {
                std::panic::resume_unwind(failure);
            }
            let current = environment_pod(&fixture, &project);
            let current_claims = claims(&fixture.deployment);
            if let Some(old) = previous.as_ref() {
                assert_ne!(&current["metadata"]["uid"], old);
                assert_eq!(Some(&current_claims), retained_claims.as_ref());
                assert!(
                    current["spec"]["initContainers"]
                        .as_array()
                        .is_none_or(Vec::is_empty)
                );
                verify(&project);
            } else {
                model::exec(
                    &project,
                    &[
                        "/bin/sh",
                        "-c",
                        "printf 42 > /workspace/k25-value; printf '#!/bin/sh\\nprintf 42\\n' > /workspace/k25-answer.sh",
                    ],
                    true,
                );
                retained_claims = Some(current_claims);
            }
            previous = Some(current["metadata"]["uid"].clone());
            stop(&project);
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
    assert!(store.read_project_runtime(&project).unwrap().is_none());
    assert_eq!(object_identities(&["get", "nodes,namespaces,pv"]), original);
    assert_profiles_removed(&original);
    if let Err(failure) = result {
        std::panic::resume_unwind(failure);
    }
}

fn cached_strong_measurements(latency_samples: Option<usize>, windows: &[bool]) {
    assert!(matches!(latency_samples, None | Some(2 | SAMPLES)));
    let selected = std::env::var("SPACESUIT_K25_SERIES").unwrap_or_else(|_| "all".into());
    assert!(matches!(
        selected.as_str(),
        "all" | "bare" | "start" | "clients" | "codex" | "ssh" | "status"
    ));
    let include_latency = latency_samples.is_some();
    let measured_samples = latency_samples.unwrap_or(0);
    let store = OperationsStore::for_current_user().unwrap();
    let original = object_identities(&["get", "nodes,namespaces,pv"]);
    let name = Id::new("wp026-k25").unwrap();
    let primary = Id::new("wp026-k25-strong").unwrap();
    let companion = Id::new("wp026-k25-default").unwrap();
    assert!(load(&store, &name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
    for project in [&primary, &companion] {
        assert!(store.read_project_runtime(project).unwrap().is_none());
    }
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let fixture = installed_fixture(name.as_str(), true);
        let nodes = reference_cell(&fixture);
        for (project, network) in [(&primary, "default-deny"), (&companion, "default-allow")] {
            let binding = fixture.runtime.bind_project(project.clone());
            fixture.store.write_project_runtime(&binding).unwrap();
            model::register_model_project(&fixture, project, network, None);
        }
        if include_latency {
            first_launch(&fixture, &primary);
        } else {
            launch(&primary);
        }
        launch(&companion);
        model::exec(
            &primary,
            &[
                "/bin/sh",
                "-c",
                "printf 41 > /workspace/k25-value; printf '#!/bin/sh\nprintf 41\n' > /workspace/k25-answer.sh",
            ],
            true,
        );
        let thread = model::model_command(
            &primary,
            None,
            "Change /workspace/k25-value to contain 42 and /workspace/k25-answer.sh to print 42. Verify both using /bin/sh. Make no other edits.",
        );
        verify(&primary);
        model::controller_loss::assert_no_hosting_tokens(&fixture, &primary);
        model::controller_loss::assert_no_hosting_tokens(&fixture, &companion);
        let expected_claims = claims(&fixture.deployment);
        if include_latency {
            let fixture = &fixture;
            let primary = &primary;
            let thread = thread.as_str();
            if matches!(selected.as_str(), "all" | "bare") {
                eprintln!("K25 step=bare state=running");
                let requests = api_request_counts();
                bare_sample(fixture, primary);
                report_api_requests("bare", requests);
                eprintln!("K25 step=bare state=complete");
            }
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
            let mut starts = Vec::new();
            let mut phase_totals = BTreeMap::new();
            let mut receipt = Value::Null;
            if matches!(selected.as_str(), "all" | "start") {
                eprintln!("K25 step=start state=running samples={measured_samples}");
                let requests = api_request_counts();
                for sample in 0..=measured_samples {
                    let profile = measured_samples != SAMPLES && sample > 0;
                    let (mut launch_profile, mut proof_profile) = (Vec::new(), Vec::new());
                    let old_pod = environment_pod(fixture, primary);
                    let owner: Value = serde_json::from_str(
                        old_pod["metadata"]["annotations"]["spacesuit.dev/resource-owner"]
                            .as_str()
                            .unwrap(),
                    )
                    .unwrap();
                    stop(primary);
                    let since = jiff::Timestamp::now().to_string();
                    let capture =
                        profile.then(|| profiling::ControllerCapture::start(fixture, controller));
                    let before = Instant::now();
                    let attempt = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        measured_launch(primary, profile.then_some(&mut launch_profile), true)
                    }));
                    receipt = match attempt {
                        Ok(receipt) => receipt,
                        Err(failure) => {
                            let logs = controller_logs(fixture, &since, controller);
                            admission_phases(&logs, sample);
                            std::panic::resume_unwind(failure);
                        }
                    };
                    assert_eq!(receipt["environmentId"], owner["environmentId"]);
                    let launch_ready_ms = before.elapsed().as_secs_f64() * 1000.0;
                    measured_verify(primary, profile.then_some(&mut proof_profile));
                    let elapsed = before.elapsed().as_secs_f64() * 1000.0;
                    if profile {
                        profiling::report("launch", "native", &launch_profile);
                        profiling::report("proof-exec", "native", &proof_profile);
                    }
                    let captured = capture.map(profiling::ControllerCapture::finish);
                    let current = environment_pod(fixture, primary);
                    assert_ne!(current["metadata"]["uid"], old_pod["metadata"]["uid"]);
                    assert!(
                        current["spec"]["initContainers"]
                            .as_array()
                            .is_none_or(Vec::is_empty),
                        "cached retained boot must not repeat the first image seed"
                    );
                    assert_eq!(claims(&fixture.deployment), expected_claims);
                    if sample > 0 {
                        starts.push(elapsed);
                        eprintln!(
                            "K25 start_sample={sample} useful_ms={elapsed:.3} launch_ready_ms={launch_ready_ms:.3} useful_above_3s_goal={} launch_ready_above_3s_goal={}",
                            elapsed > 3000.0,
                            launch_ready_ms > 3000.0,
                        );
                        let logs = captured
                            .unwrap_or_else(|| controller_logs(fixture, &since, controller));
                        phases(&logs, &mut phase_totals, profile, true);
                    }
                }
                eprintln!(
                    "K25 primary=strong start_command='spacesuit launch --registered-project <primary> --format json; spacesuit exec --registered-project <primary> -- /bin/sh -c <independent-file-test>' boundary=ready_receipt_and_independent_file_test_completion; launch_ready_ms=reported_separately; phase_intervals=nested_and_parallel_not_summed"
                );
                distribution("start", &starts, Some(15000.0), measured_samples);
                for (phase, samples) in phase_totals {
                    distribution(&phase, &samples, None, measured_samples);
                }
                report_api_requests("start", requests);
                eprintln!("K25 step=start state=complete");
            }
            for (series, target_ms) in [("codex", 6000.0), ("ssh", 6000.0), ("status", 1000.0)] {
                if !matches!(selected.as_str(), "all" | "clients") && selected != series {
                    continue;
                }
                // An individually selected attachment still targets a ready boot.
                if receipt.is_null() {
                    receipt = launch(primary);
                }
                let pod = environment_pod(fixture, primary);
                let alias = receipt["desktopSshHost"].as_str().unwrap();
                let mut values = Vec::new();
                eprintln!("K25 step={series} state=running samples={measured_samples}");
                let requests = api_request_counts();
                for sample in 0..=measured_samples {
                    let profile = measured_samples != SAMPLES && sample > 0;
                    let mut native_profile = Vec::new();
                    let capture =
                        profile.then(|| profiling::ControllerCapture::start(fixture, controller));
                    let before = Instant::now();
                    let elapsed = match series {
                        "codex" => measured_codex_console(
                            primary,
                            thread,
                            None,
                            profile.then_some(&mut native_profile),
                            false,
                        ),
                        "ssh" => {
                            profiling::command(
                                "ssh",
                                &[
                                    "-T",
                                    "-o",
                                    "BatchMode=yes",
                                    "-o",
                                    "ConnectTimeout=30",
                                    alias,
                                    CHECK,
                                ],
                                profile.then_some(&mut native_profile),
                            );
                            before.elapsed().as_secs_f64() * 1000.0
                        }
                        "status" => {
                            let observed: Value = serde_json::from_slice(&profiling::command(
                                &setting("SPACESUIT_K8S_TEST_CLI"),
                                &["status", "--project", primary.as_str(), "--format", "json"],
                                profile.then_some(&mut native_profile),
                            ))
                            .unwrap();
                            let elapsed = before.elapsed().as_secs_f64() * 1000.0;
                            assert_eq!(observed["environmentId"], receipt["environmentId"]);
                            elapsed
                        }
                        _ => unreachable!(),
                    };
                    if let Some(capture) = capture {
                        profiling::report(series, "native", &native_profile);
                        profiling::report(series, "controller", &capture.finish());
                    }
                    assert_eq!(
                        environment_pod(fixture, primary)["metadata"]["uid"],
                        pod["metadata"]["uid"]
                    );
                    assert_eq!(claims(&fixture.deployment), expected_claims);
                    verify(primary);
                    if sample > 0 {
                        eprintln!("K25 series={series} sample={sample} elapsed_ms={elapsed:.3}");
                        values.push(elapsed);
                    }
                }
                distribution(series, &values, Some(target_ms), measured_samples);
                report_api_requests(series, requests);
                eprintln!("K25 step={series} state=complete");
            }
            eprintln!(
                "K25 ssh_command='ssh -T -o BatchMode=yes -o ConnectTimeout=30 <Spacesuit-generated-alias> <independent-file-test>' boundary=authenticated_shell_file_test_exit; status_command='spacesuit status --project <primary> --format json' boundary=valid_exact_environment_receipt; codex_command='spacesuit launch --registered-project <primary> --connect -- resume <thread> --no-alt-screen -c tui.status_line=[\"thread-id\"] -c check_for_update_on_startup=false' boundary=fresh_status_card_exact_thread_host_alias_and_editable_composer; remote_workspace=independently_verified"
            );
        }
        let mut failed_window = None;
        for &active in windows {
            eprintln!(
                "K25 step={} state=running",
                if active {
                    "active-resources"
                } else {
                    "idle-resources"
                }
            );
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                resource_window(&fixture, &primary, &nodes, active);
            }));
            eprintln!(
                "K25 resource_window={} result={}",
                if active { "active" } else { "idle" },
                if outcome.is_ok() { "PASS" } else { "FAIL" }
            );
            if let Err(failure) = outcome {
                failed_window.get_or_insert(failure);
            }
        }
        assert_eq!(claims(&fixture.deployment), expected_claims);
        verify(&primary);
        if let Some(failure) = failed_window {
            std::panic::resume_unwind(failure);
        }
        eprintln!(
            "K25 completed_resource_windows={} latency_series_executed={include_latency} latency_samples={measured_samples} diagnostic_only={} acceptance=requires_frozen_cell_evidence_review; public_delivery=deferred; shared_Docker_VM_and_host_overhead=unmeasured; default_latency_distribution=unmeasured; active_workload=public_exec_file_edits_and_status_Controller_exercised_Hub_may_idle; between_sample_sleep_seconds=5 active_work_sampling=independent CPU_intervals=reported_observations; shared_Docker_sequence=T002_separate_evidence",
            windows
                .iter()
                .map(|active| if *active { "active" } else { "idle" })
                .collect::<Vec<_>>()
                .join(","),
            latency_samples.is_some_and(|count| count != SAMPLES),
        );
    }));
    if load(&store, &name).unwrap().is_some() {
        if result.is_ok() {
            // Finish fixture lifecycle transitions before public removal takes
            // its preview. Changed selections still fail the product guard.
            for project in [&primary, &companion] {
                stop(project);
            }
        }
        assert_eq!(remove_command(&name, &["--yes"])["complete"], true);
    }
    assert!(load(&store, &name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
    for project in [&primary, &companion] {
        assert!(store.read_project_runtime(project).unwrap().is_none());
    }
    assert_eq!(object_identities(&["get", "nodes,namespaces,pv"]), original);
    assert_profiles_removed(&original);
    if let Err(failure) = result {
        std::panic::resume_unwind(failure);
    }
}
