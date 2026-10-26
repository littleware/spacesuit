//! TC-ACC-BACKEND-KUBERNETES-002 / K25 / NFR-PLATFORM-OPS-005.
//! Cached private candidate measurements require frozen-cell acceptance review.
use super::*;
use crate::tunnel::harness_receipt::MAX_BYTES;
use serde_json::{Value, json};
use std::{collections::BTreeMap, time::Instant};
mod observations;
use observations::{Group, Observations, Target, WINDOW_SECONDS};

const SAMPLES: usize = 20;
const CHECK: &str =
    "test \"$(cat /workspace/k25-value)\" = 42 && test \"$(sh /workspace/k25-answer.sh)\" = 42";

fn kube(arguments: &[&str], input: Vec<u8>) -> Vec<u8> {
    let context = setting("SPACESUIT_K8S_TEST_CONTEXT");
    let mut args = vec!["--context", &context];
    args.extend_from_slice(arguments);
    let output = fixture_command("kubectl", &args)
        .run_supervised_secret(
            zeroize::Zeroizing::new(input),
            SupervisionLimits::new(1024 * 1024, 1024 * 1024, Duration::from_secs(300)).unwrap(),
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
    let result = public_json(&[
        "launch",
        "--registered-project",
        project.as_str(),
        "--format",
        "json",
    ]);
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
    model::exec(
        project,
        &[
            "/bin/sh",
            "-c",
            &format!("test \"$(pwd)\" = /workspace && {CHECK}"),
        ],
        true,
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

fn distribution(name: &str, values: &[f64], target_ms: Option<f64>) {
    assert!(!values.is_empty(), "missing required samples");
    if target_ms.is_some() {
        assert_eq!(values.len(), SAMPLES);
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let count = sorted.len();
    let p95 = sorted[(count * 95).div_ceil(100) - 1];
    eprintln!(
        "K25 series={name} samples={count} p50_ms={:.3} p95_ms={p95:.3} max_ms={:.3} target_ms={target_ms:?} target_miss={}",
        sorted[count.div_ceil(2) - 1],
        sorted[count - 1],
        target_ms.is_some_and(|target| p95 > target)
    );
}

fn reference_cell(fixture: &InstalledFixture) -> Vec<String> {
    let version = public_json(&["--version", "--format", "json"]);
    let nodes = kubectl(&["get", "nodes"]);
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
        "K25 product_build={} docker_engine_version={} shared_host_cpus={} shared_host_memory_bytes={} node_count={} namespace_get_round_trip_max_ms={max_rtt:.3} api_rtt_target_met={} deployment_resources={}",
        version["product"],
        engine["ServerVersion"],
        engine["NCPU"],
        engine["MemTotal"],
        nodes["items"].as_array().unwrap().len(),
        max_rtt <= 50.0,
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
        ("k3d-spacesuit-wp026-impl-server-0", "server", 4_u64 << 30),
        ("k3d-spacesuit-wp026-impl-agent-0", "agent", 6_u64 << 30),
        ("k3d-spacesuit-wp026-impl-agent-1", "agent", 6_u64 << 30),
    ];
    let observed_nodes = nodes["items"].as_array().unwrap();
    assert_eq!(observed_nodes.len(), expected_nodes.len());
    let mut cgroup_roots = std::collections::BTreeSet::new();
    let mut cgroup_namespaces = std::collections::BTreeSet::new();
    for (name, role, ram_bytes) in expected_nodes {
        let node = observed_nodes
            .iter()
            .find(|node| node["metadata"]["name"] == name)
            .expect("frozen K25 node missing");
        assert!(role == "server" || node["spec"]["unschedulable"] != true);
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
        assert_eq!(
            allocation,
            json!([
                format!("/{name}"),
                "spacesuit-wp026-impl",
                role,
                "0-7",
                4_000_000_000_u64,
                ram_bytes,
                8_u64 << 30,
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
        let swap_bytes = (8_u64 << 30) - ram_bytes;
        let swap = swap_bytes.to_string();
        let mut cgroups: Vec<_> = cgroups.lines().collect();
        assert!(cgroup_roots.insert(cgroups.pop().unwrap().to_owned()));
        assert!(cgroup_namespaces.insert(cgroups.pop().unwrap().to_owned()));
        assert_eq!(
            cgroups,
            [
                "cgroup2fs",
                "0-7",
                "400000 100000",
                &ram,
                &swap,
                "0-7",
                &ram
            ],
            "K25 enforced cgroup allocation changed for {name}"
        );
        eprintln!(
            "K25 enforced_node={name} cpu_set=0-7 cpu_quota=4 ram_bytes={ram_bytes} swap_allowance_bytes={swap_bytes} kubepods_ram_bytes={ram_bytes}"
        );
    }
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
        "K25 enforced_allocation=verified shared_cpu_set=0-7 shared_ram_bytes=17179869184 server_count=1 agent_count=2 cpu_exclusive=false; per_node_capacity_is_not_additive_on_shared_host"
    );
    expected_nodes
        .iter()
        .map(|(name, _, _)| (*name).to_owned())
        .collect()
}

fn first_launch(fixture: &InstalledFixture, project: &Id) {
    // PVC status has no Bound transition timestamp. This measurement brackets
    // observation at 250 ms plus measured kubectl time; it is not backend timing.
    let namespace = fixture.deployment.workload_namespace.name.as_str();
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
        let launched = launched.unwrap();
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
        "K25 first_launch_ms={:.3} pvc_creation_to_observed_bound_upper_ms={:?} poll_ms=250 max_kubectl_observation_ms={:.3} first_pull=UNAVAILABLE_private_cached_candidates",
        started.elapsed().as_secs_f64() * 1000.0,
        bound.values().collect::<Vec<_>>(),
        max_rtt.as_secs_f64() * 1000.0
    );
    let volumes = kubectl(&["get", "pv"]);
    for volume in volumes["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|volume| volume["spec"]["claimRef"]["namespace"] == namespace)
    {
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
    eprintln!("K25 storage_attach=not_applicable observed_hostPath=true volume_attachments=0");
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

fn phases(
    fixture: &InstalledFixture,
    since: &str,
    before: &Value,
    totals: &mut BTreeMap<String, Vec<f64>>,
) {
    let namespace = fixture.deployment.system_namespace.name.as_str();
    let name = before["metadata"]["name"].as_str().unwrap();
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
            "--limit-bytes=65536",
        ],
        vec![],
    );
    let after = kubectl(&["get", "pod", name, "-n", namespace]);
    assert_eq!(after["metadata"]["uid"], before["metadata"]["uid"]);
    assert_eq!(
        after["status"]["containerStatuses"][0]["restartCount"],
        before["status"]["containerStatuses"][0]["restartCount"]
    );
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
    let mut roots: Vec<_> = records
        .iter()
        .filter(|fields| fields.get("phase") == Some(&"runtime.pending-launch"))
        .collect();
    roots.sort_by_key(|fields| fields["start_us"].parse::<u128>().unwrap());
    assert!(
        (1..=2).contains(&roots.len()),
        "expected initial launch and optional useful-work command launch root"
    );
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
    for fields in records
        .iter()
        .filter(|fields| operations.contains_key(fields["operation"]))
    {
        let phase = fields["phase"];
        assert!(
            phase
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || b".-".contains(&byte))
        );
        let start: u128 = fields["start_us"].parse().unwrap();
        let duration: u128 = fields["duration_us"].parse().unwrap();
        totals
            .entry(format!("{}.{}", operations[fields["operation"]], phase))
            .or_default()
            .push(duration as f64 / 1000.0);
        if operations[fields["operation"]] == "start" {
            intervals.insert(phase.to_owned(), (start, start + duration));
        }
    }
    assert!(
        intervals.contains_key("runtime.launch"),
        "required phase timing unavailable"
    );
    let admissions: Vec<_> = records
        .iter()
        .filter(|fields| {
            fields.get("phase") == Some(&"kubernetes.boot-open")
                && operations.get(fields["operation"]) == Some(&"start")
        })
        .collect();
    assert_eq!(
        admissions.len(),
        1,
        "K33 needs one successful admission operation"
    );
    let operation = admissions[0]["operation"];
    let phase = |name| {
        let matching: Vec<_> = records
            .iter()
            .filter(|fields| fields["operation"] == operation && fields["phase"] == name)
            .collect();
        assert_eq!(matching.len(), 1, "K33 phase missing or ambiguous: {name}");
        let start: u128 = matching[0]["start_us"].parse().unwrap();
        (
            start,
            start + matching[0]["duration_us"].parse::<u128>().unwrap(),
        )
    };
    let created = phase("kubernetes.policy-create");
    let started = phase("kubernetes.primary-start");
    let primary = phase("kubernetes.primary-network");
    let policy = phase("kubernetes.policy-network-readiness");
    let protection = phase("kubernetes.protection-readback");
    let preopen = phase("kubernetes.preopen-checks");
    let open = phase("kubernetes.boot-open");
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
    totals
        .entry("network-overlap".into())
        .or_default()
        .push(overlap as f64 / 1000.0);
}

fn native_rpc_summary(bytes: &[u8], read_ok: bool) -> Value {
    use crate::tunnel::harness_receipt::{MAX_RECORDS, Record};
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

pub(super) fn codex_console(
    project: &Id,
    thread: &str,
    continuation: Option<(&str, &mut dyn FnMut() -> bool)>,
) -> f64 {
    use base64::Engine;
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
    let inner = format!(
        "& {} -Cli {} -RegisteredProject {} -Thread {} -ResultPath {} -DeadlineSeconds 60{continuation_arguments}; exit $LASTEXITCODE",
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
    let files_removed = [
        &result_path,
        &completion_path,
        &completion_temporary,
        &rpc_receipt_path,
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
    result["readyMs"]
        .as_f64()
        .filter(|value| value.is_finite() && *value >= 0.0)
        .unwrap()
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
    while started.elapsed() < window || observations.covered_seconds() < WINDOW_SECONDS as f64 {
        assert!(
            started.elapsed() < window + Duration::from_secs(120),
            "ten-minute resource coverage unavailable"
        );
        let summaries: Vec<Value> = nodes
            .iter()
            .map(|node| {
                serde_json::from_slice(&kube(
                    &[
                        "get",
                        "--raw",
                        &format!("/api/v1/nodes/{node}/proxy/stats/summary"),
                    ],
                    vec![],
                ))
                .unwrap()
            })
            .collect();
        observations.push(&summaries).unwrap();
        if started.elapsed() >= window && observations.covered_seconds() >= WINDOW_SECONDS as f64 {
            break;
        }
        if active {
            model::exec(
                project,
                &[
                    "/bin/sh",
                    "-c",
                    "set -eu; n=$(cat /workspace/k25-active 2>/dev/null || printf 0); n=$((n+1)); printf '%s' \"$n\" > /workspace/k25-active; test \"$(cat /workspace/k25-active)\" = \"$n\"",
                ],
                true,
            );
            public_json(&["status", "--project", project.as_str(), "--format", "json"]);
        }
        // Kubelet summary is itself sampled. Five seconds avoids busy polling;
        // repeated timestamps are counted and never fabricated as zero CPU.
        std::thread::sleep(Duration::from_secs(5));
    }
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
            .report(
                if active {
                    "active_public_exec_and_status"
                } else {
                    "idle"
                },
                !active,
                started.elapsed()
            )
            .unwrap()
    );
    eprintln!(
        "K25 cluster_non_pod=node_container_root_minus_aggregate_pods disjoint_private_cgroups=verified includes_node_k3s_containerd; shared_Docker_VM_and_host_overhead=unmeasured"
    );
}

#[test]
#[ignore = "requires exclusive frozen k3d, imported pins, real signed-in Codex and Windows console adapter; >=20 minutes"]
fn cached_strong_launch_clients_and_resource_measurements() {
    let store = OperationsStore::for_current_user().unwrap();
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
        first_launch(&fixture, &primary);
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
        {
            let fixture = &fixture;
            let primary = &primary;
            let thread = thread.as_str();
            let expected_claims = claims(&fixture.deployment);
            bare_sample(fixture, primary);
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
            for sample in 0..=SAMPLES {
                let old_pod = environment_pod(fixture, primary);
                let owner: Value = serde_json::from_str(
                    old_pod["metadata"]["annotations"]["spacesuit.dev/resource-owner"]
                        .as_str()
                        .unwrap(),
                )
                .unwrap();
                stop(primary);
                let since = jiff::Timestamp::now().to_string();
                let before = Instant::now();
                receipt = launch(primary);
                assert_eq!(receipt["environmentId"], owner["environmentId"]);
                let launch_ready_ms = before.elapsed().as_secs_f64() * 1000.0;
                verify(primary);
                let elapsed = before.elapsed().as_secs_f64() * 1000.0;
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
                        "K25 start_sample={sample} useful_ms={elapsed:.3} launch_ready_ms={launch_ready_ms:.3} above_3s_goal={}",
                        elapsed > 3000.0
                    );
                    phases(fixture, &since, controller, &mut phase_totals);
                }
            }
            eprintln!(
                "K25 primary=strong start_command='spacesuit launch --registered-project <primary> --format json; spacesuit exec --registered-project <primary> -- /bin/sh -c <independent-file-test>' boundary=ready_receipt_and_independent_file_test_completion; launch_ready_ms=reported_separately; phase_intervals=nested_and_parallel_not_summed"
            );
            distribution("start", &starts, Some(15000.0));
            for (phase, samples) in phase_totals {
                distribution(&phase, &samples, None);
            }
            let pod = environment_pod(fixture, primary);
            let alias = receipt["desktopSshHost"].as_str().unwrap();
            let mut ssh = Vec::new();
            let mut status = Vec::new();
            let mut codex = Vec::new();
            for sample in 0..=SAMPLES {
                let before = Instant::now();
                command(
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
                    true,
                );
                let ssh_ms = before.elapsed().as_secs_f64() * 1000.0;
                let before = Instant::now();
                let observed =
                    public_json(&["status", "--project", primary.as_str(), "--format", "json"]);
                let status_ms = before.elapsed().as_secs_f64() * 1000.0;
                assert_eq!(observed["environmentId"], receipt["environmentId"]);
                let codex_ms = codex_console(primary, thread, None);
                assert_eq!(
                    environment_pod(fixture, primary)["metadata"]["uid"],
                    pod["metadata"]["uid"]
                );
                verify(primary);
                if sample > 0 {
                    ssh.push(ssh_ms);
                    status.push(status_ms);
                    codex.push(codex_ms);
                }
            }
            eprintln!(
                "K25 ssh_command='ssh -T -o BatchMode=yes -o ConnectTimeout=30 <Spacesuit-generated-alias> <independent-file-test>' boundary=authenticated_shell_file_test_exit; status_command='spacesuit status --project <primary> --format json' boundary=valid_exact_environment_receipt; codex_command='spacesuit launch --registered-project <primary> --connect -- resume <thread> --no-alt-screen -c tui.status_line=[\"thread-id\"] -c check_for_update_on_startup=false' boundary=fresh_status_card_exact_thread_host_alias_and_editable_composer; remote_workspace=independently_verified"
            );
            distribution("ssh_attachment", &ssh, Some(6000.0));
            distribution("status", &status, Some(1000.0));
            distribution("codex_attachment", &codex, Some(6000.0));
            resource_window(fixture, primary, &nodes, false);
            resource_window(fixture, primary, &nodes, true);
            assert_eq!(claims(&fixture.deployment), expected_claims);
            verify(primary);
            eprintln!(
                "K25 bounded_cached_measurements=complete acceptance=requires_frozen_cell_evidence_review; public_delivery=deferred; shared_Docker_VM_and_host_overhead=unmeasured; default_latency_distribution=unmeasured; active_workload=public_exec_file_edits_and_status_Controller_exercised_Hub_may_idle; between_sample_sleep_seconds=5 CPU_intervals=reported_observations; shared_Docker_sequence=T002_separate_evidence"
            );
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
    for project in [&primary, &companion] {
        assert!(store.read_project_runtime(project).unwrap().is_none());
    }
    if let Err(failure) = result {
        std::panic::resume_unwind(failure);
    }
}
