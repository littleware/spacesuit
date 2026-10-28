//! TC-INT-BACKEND-KUBERNETES-001 / K21: uncertainty while a worker can still
//! write, followed by observed death and automatic recovery.
use super::*;

fn kube(arguments: &[&str], input: Vec<u8>) {
    let context = setting("SPACESUIT_K8S_TEST_CONTEXT");
    let mut args = vec!["--context", &context];
    args.extend_from_slice(arguments);
    command_with_input("kubectl", &args, true, zeroize::Zeroizing::new(input));
}

fn docker(arguments: &[&str]) -> Vec<u8> {
    let context = setting("SPACESUIT_K8S_DOCKER_CONTEXT");
    let mut args = vec!["--context", &context];
    args.extend_from_slice(arguments);
    command("docker", &args, true)
}

fn node_ready(node: &Value) -> bool {
    node["status"]["conditions"]
        .as_array()
        .is_some_and(|conditions| {
            conditions
                .iter()
                .any(|item| item["type"] == "Ready" && item["status"] == "True")
        })
}

fn wait_for(mut check: impl FnMut() -> bool, seconds: u64, message: &str) {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    while !check() {
        assert!(Instant::now() < deadline, "{message}");
        std::thread::sleep(Duration::from_secs(3));
    }
}

// Cordon only for initial placement; restore every original value before loss.
fn schedulable(original: &Value, blocked: bool) {
    schedulable_until(original, blocked, None, None);
}

fn scheduling_restoration(original: &Value, current: &Value) -> Option<bool> {
    let complete = current == original;
    let mut cordoned = original.clone();
    cordoned["unschedulable"] = json!(true);
    if complete || current == &cordoned {
        return Some(complete);
    }
    if original["unschedulable"] == true {
        return None;
    }
    let automatic = |taint: &Value| {
        taint["key"] == "node.kubernetes.io/unschedulable"
            && taint["effect"] == "NoSchedule"
            && taint.get("value").is_none_or(|value| value == "")
    };
    let mut comparable = current.clone();
    let taints = comparable.get_mut("taints")?.as_array_mut()?;
    let original_taints = original.get("taints").and_then(Value::as_array);
    if original_taints.is_some_and(|taints| taints.iter().any(automatic))
        || taints.len() != original_taints.map_or(0, Vec::len) + 1
    {
        return None;
    }
    let index = taints.iter().position(automatic)?;
    taints.remove(index);
    if original.get("taints").is_none() {
        comparable.as_object_mut()?.remove("taints");
    }
    (comparable == *original || comparable == cordoned).then_some(false)
}

pub(in crate::installation::live_tests) fn schedulable_until(
    original: &Value,
    blocked: bool,
    deadline: Option<Instant>,
    changed: Option<&mut Vec<Value>>,
) {
    let name = original["metadata"]["name"].as_str().unwrap();
    let current = if deadline.is_some() {
        held_kube(&["get", "node", name], deadline)
    } else {
        node_observation(name)
    };
    assert!(current["metadata"]["uid"] == original["metadata"]["uid"]);
    if deadline.is_some() {
        assert!(if blocked {
            current["spec"] == original["spec"]
        } else {
            scheduling_restoration(&original["spec"], &current["spec"]).is_some()
        });
    }
    let restored = || {
        if !blocked && let Some(deadline) = deadline {
            loop {
                let observed = held_kube(&["get", "node", name], Some(deadline));
                assert_eq!(observed["metadata"]["uid"], original["metadata"]["uid"]);
                if scheduling_restoration(&original["spec"], &observed["spec"])
                    .expect("K07 node scheduling changed during restoration")
                {
                    break;
                }
                assert!(Instant::now() < deadline, "K07 node restoration expired");
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    };
    let desired = if blocked {
        json!(true)
    } else {
        original["spec"]["unschedulable"].clone()
    };
    if current["spec"]["unschedulable"] == desired {
        restored();
        return;
    }
    assert!(current["spec"]["unschedulable"].as_bool().unwrap_or(false) != blocked);
    let mut patch = vec![
        json!({"op":"test","path":"/metadata/uid","value":current["metadata"]["uid"]}),
        json!({"op":"test","path":"/spec","value":current["spec"]}),
    ];
    patch.push(if desired.is_null() {
        json!({"op":"remove","path":"/spec/unschedulable"})
    } else {
        json!({"op":"add","path":"/spec/unschedulable","value":desired})
    });
    if let Some(changed) = changed {
        changed.push(original.clone());
    }
    held_command(
        "kubectl",
        &[
            "--context",
            &setting("SPACESUIT_K8S_TEST_CONTEXT"),
            "patch",
            "node",
            name,
            "--type=json",
            "-p",
            &serde_json::to_string(&patch).unwrap(),
            "--output=name",
        ],
        deadline,
    );
    restored();
}

#[test]
fn k07_scheduling_restoration_keeps_unrelated_state() {
    let taint = json!({"key":"node.kubernetes.io/unschedulable","effect":"NoSchedule","timeAdded":"2026-10-16T00:00:00Z"});
    let existing = json!({"key":"reserved","effect":"NoSchedule","value":"keep"});
    for original in [
        json!({}),
        json!({"unschedulable":false}),
        json!({"taints":[]}),
        json!({"taints":[existing]}),
    ] {
        assert_eq!(scheduling_restoration(&original, &original), Some(true));
        let mut cordoned = original.clone();
        cordoned["unschedulable"] = json!(true);
        assert_eq!(scheduling_restoration(&original, &cordoned), Some(false));
        for pending in [original.clone(), cordoned] {
            let mut current = pending;
            let mut taints = original["taints"].as_array().cloned().unwrap_or_default();
            let added = taints.len();
            taints.push(taint.clone());
            current["taints"] = json!(taints);
            assert_eq!(scheduling_restoration(&original, &current), Some(false));
            for (field, value) in [
                ("value", json!("unexpected")),
                ("effect", json!("NoExecute")),
                ("key", json!("other")),
            ] {
                let mut changed = current.clone();
                changed["taints"][added][field] = value;
                assert_eq!(scheduling_restoration(&original, &changed), None);
            }
            let mut changed = current.clone();
            taints.push(taint.clone());
            changed["taints"] = json!(taints);
            assert_eq!(scheduling_restoration(&original, &changed), None);
            changed = current.clone();
            changed["podCIDR"] = json!("192.0.2.0/24");
            assert_eq!(scheduling_restoration(&original, &changed), None);
            if added != 0 {
                changed = current.clone();
                changed["taints"][0]["value"] = json!("changed");
                assert_eq!(scheduling_restoration(&original, &changed), None);
            }
            current["taints"][added]["value"] = json!("");
            assert_eq!(scheduling_restoration(&original, &current), Some(false));
        }
    }
    assert_eq!(
        scheduling_restoration(
            &json!({"unschedulable":true}),
            &json!({"unschedulable":true,"taints":[taint]})
        ),
        None
    );
}

struct Worker {
    name: String,
    id: String,
    uid: Value,
    netns: String,
    engine: String,
    primary: String,
    containers: Vec<String>,
    pod_uid: Value,
    table: String,
    addresses: String,
    cold: bool,
}

impl Worker {
    fn prepare(fixture: &InstalledFixture, current: &Connection) -> Self {
        let physical = current.resources.physical().unwrap();
        let name = physical.network.binding.target.node_name.clone();
        assert!(name.starts_with(&format!(
            "k3d-{}-agent-",
            std::env::var("SPACESUIT_K8S_TEST_CLUSTER").unwrap()
        )));
        let inspected: Value = serde_json::from_slice(&docker(&["inspect", &name])).unwrap();
        let inspected = &inspected[0];
        let network = inspected["HostConfig"]["NetworkMode"].as_str().unwrap();
        assert!(
            inspected["HostConfig"]["PidMode"] == ""
                && inspected["HostConfig"]["CgroupnsMode"] == "private"
                && network != "host"
                && !network.starts_with("container:"),
            "cold-stop proof requires the fixture's private process and network namespaces"
        );
        let node = node_observation(&name);
        assert!(node_ready(&node));
        let pods = kubectl(&[
            "get",
            "pods",
            "-n",
            fixture.deployment.workload_namespace.name.as_str(),
            "-l",
            "spacesuit.dev/scope=compute",
        ]);
        let pods = pods["items"].as_array().unwrap();
        assert!(pods.len() == 1);
        let pod = &pods[0];
        assert!(
            pod["spec"]["nodeName"] == name
                && pod["metadata"]["uid"] == physical.pod_uid.as_str()
                && pod["metadata"]["annotations"]["kubernetes.io/config.mirror"].is_null()
                && pod["metadata"]["ownerReferences"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|owner| owner["kind"] == "StatefulSet")
        );
        let containers = pod["status"]["containerStatuses"]
            .as_array()
            .unwrap()
            .iter()
            .chain(
                pod["status"]["initContainerStatuses"]
                    .as_array()
                    .into_iter()
                    .flatten(),
            )
            .map(|status| {
                status["containerID"]
                    .as_str()
                    .unwrap()
                    .strip_prefix("containerd://")
                    .unwrap()
                    .to_owned()
            })
            .collect::<Vec<_>>();
        let engine = fixture
            .client
            .network_engine_on_node(&fixture.deployment, &name)
            .unwrap();
        let servers = node_observations(&["-l", "node-role.kubernetes.io/control-plane=true"]);
        let servers = servers["items"].as_array().unwrap();
        assert!(servers.len() == 1, "fixture expects one API server");
        let server = &servers[0];
        let server_name = server["metadata"]["name"].as_str().unwrap();
        let server_url = format!("K3S_URL=https://{server_name}:6443");
        assert!(
            inspected["Config"]["Env"]
                .as_array()
                .unwrap()
                .iter()
                .any(|value| value.as_str() == Some(server_url.as_str()))
        );
        let server_ip = server["status"]["addresses"]
            .as_array()
            .unwrap()
            .iter()
            .find(|address| address["type"] == "InternalIP")
            .unwrap()["address"]
            .as_str()
            .unwrap()
            .parse::<std::net::Ipv4Addr>()
            .unwrap();
        let service_ip =
            kubectl(&["get", "service", "kubernetes", "-n", "default"])["spec"]["clusterIP"]
                .as_str()
                .unwrap()
                .parse::<std::net::Ipv4Addr>()
                .unwrap();
        let mut nonce = [0_u8; 16];
        getrandom::getrandom(&mut nonce).unwrap();
        let mut worker = Self {
            name,
            id: inspected["Id"].as_str().unwrap().into(),
            uid: node["metadata"]["uid"].clone(),
            netns: String::new(),
            engine: engine
                .container_id
                .strip_prefix("containerd://")
                .unwrap()
                .into(),
            primary: physical
                .container_id
                .strip_prefix("containerd://")
                .unwrap()
                .into(),
            containers,
            pod_uid: pod["metadata"]["uid"].clone(),
            table: format!("wp026_worker_{}", &Digest::of_bytes(&nonce).as_str()[7..31]),
            addresses: format!("{{ {server_ip}, {service_ip} }}"),
            cold: false,
        };
        worker.netns =
            String::from_utf8(worker.node(&["stat", "-Lc", "%d:%i", "/proc/1/ns/net"])).unwrap();
        // CRI does not restart absent tasks. Exclude the separate containerd
        // restart monitor for every recorded container of the old Pod.
        for container in &worker.containers {
            let info: Value =
                serde_json::from_slice(&worker.ctr(&["containers", "info", container])).unwrap();
            assert!(info["Labels"]["containerd.io/restart.status"].is_null());
        }
        worker
    }

    fn inspected(&self) -> Value {
        let value: Value = serde_json::from_slice(&docker(&["inspect", &self.name])).unwrap();
        assert!(value[0]["Id"] == self.id, "owned worker container changed");
        value[0].clone()
    }

    fn node(&self, arguments: &[&str]) -> Vec<u8> {
        assert!(self.inspected()["State"]["Running"] == true);
        let mut args = vec!["exec", self.id.as_str()];
        args.extend_from_slice(arguments);
        docker(&args)
    }

    fn task_pid(&self, container: &str) -> String {
        String::from_utf8(self.ctr(&["tasks", "list"]))
            .unwrap()
            .lines()
            .find_map(|line| {
                let fields = line.split_whitespace().collect::<Vec<_>>();
                (fields.first() == Some(&container)).then(|| {
                    assert!(fields.len() == 3 && fields[2] == "RUNNING");
                    fields[1].parse::<u32>().unwrap().to_string()
                })
            })
            .expect("exact old task is running")
    }

    fn ctr(&self, arguments: &[&str]) -> Vec<u8> {
        let mut args = vec![
            "ctr",
            "--address",
            "/run/k3s/containerd/containerd.sock",
            "-n",
            "k8s.io",
        ];
        args.extend_from_slice(arguments);
        self.node(&args)
    }

    fn nft(&self, arguments: &[&str]) -> Vec<u8> {
        assert!(self.node(&["stat", "-Lc", "%d:%i", "/proc/1/ns/net"]) == self.netns.as_bytes());
        let pid = self.task_pid(&self.engine);
        let mut args = vec![
            "sh",
            "-c",
            r#"set -eu
case $(uname -m) in x86_64) SPACESUIT_FIXTURE_LOADER=ld-linux-x86-64.so.2;; aarch64) SPACESUIT_FIXTURE_LOADER=ld-linux-aarch64.so.1;; *) exit 1;; esac
export SPACESUIT_FIXTURE_LOADER
exec 8<"/proc/$1/root/usr"
ctr --address /run/k3s/containerd/containerd.sock -n k8s.io tasks list | awk -v task="$2" -v pid="$1" '$1 == task && $2 == pid && $3 == "RUNNING" { found=1 } END { exit !found }'
shift 2
exec /proc/self/fd/8/lib/${SPACESUIT_FIXTURE_LOADER:?} --library-path /proc/self/fd/8/lib /proc/self/fd/8/bin/nft "$@""#,
            "fixture",
            &pid,
            &self.engine,
        ];
        args.extend_from_slice(arguments);
        self.node(&args)
    }

    fn block(&self) {
        // The agent tunnel and local API load-balancer both reach this one
        // server. Storage and the host's independent Docker path stay usable.
        self.nft(&[&format!("add table inet {}; add chain inet {} out {{ type filter hook output priority -150; policy accept; }}; add rule inet {} out ip daddr {} tcp dport {{ 443, 6443, 6444 }} counter reject with tcp reset", self.table, self.table, self.table, self.addresses)]);
    }

    fn heartbeat(&self) -> u64 {
        let pid = self.task_pid(&self.primary);
        let value = self.node(&["sh", "-c", "set -eu; exec 9<\"/proc/$1/root\"; ctr --address /run/k3s/containerd/containerd.sock -n k8s.io tasks list | awk -v task=\"$2\" -v pid=\"$1\" '$1 == task && $2 == pid && $3 == \"RUNNING\" { found=1 } END { exit !found }'; cat /proc/self/fd/9/workspace/worker-heartbeat", "fixture", &pid, &self.primary]);
        String::from_utf8(value).unwrap().trim().parse().unwrap()
    }

    fn confirm_dead(&self) {
        let state = &self.inspected()["State"];
        assert!(
            state["Running"] == false && state["Restarting"] == false && state["Pid"] == 0,
            "owned worker death was not established"
        );
    }

    fn release_dead_node(&self, fixture: &InstalledFixture) {
        self.confirm_dead();
        let node = node_observation(&self.name);
        if !node.is_null() {
            assert!(
                node["metadata"]["uid"] == self.uid,
                "old Node ownership changed"
            );
            kube(&["delete", "--raw", &format!("/api/v1/nodes/{}", self.name), "-f", "-"],
                serde_json::to_vec(&json!({"apiVersion":"v1","kind":"DeleteOptions","preconditions":{"uid":self.uid}})).unwrap());
        }
        wait_for(
            || {
                self.confirm_dead();
                let pods = kubectl(&[
                    "get",
                    "pods",
                    "-n",
                    fixture.deployment.workload_namespace.name.as_str(),
                ]);
                pods["items"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|pod| pod["metadata"]["uid"] != self.pod_uid)
            },
            300,
            "ordinary Kubernetes GC did not release the dead worker's Pod",
        );
    }

    fn restore(&mut self, fixture: &InstalledFixture) -> Value {
        let restored = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.restore_checked(fixture)
        }));
        match restored {
            Ok(uid) => uid,
            Err(failure) => {
                if self.cold {
                    self.inspected();
                    docker(&["stop", "--time", "20", &self.id]);
                    self.confirm_dead();
                }
                std::panic::resume_unwind(failure);
            }
        }
    }

    fn restore_checked(&mut self, fixture: &InstalledFixture) -> Value {
        if self.inspected()["State"]["Running"] != true {
            self.cold = true;
            // Also finish the fence during cleanup if the main test failed
            // after stop. Never rejoin with the old API Pod still authorized.
            self.release_dead_node(fixture);
            docker(&["start", &self.id]);
            assert!(
                self.node(&["stat", "-Lc", "%d:%i", "/proc/1/ns/net"]) != self.netns.as_bytes(),
                "rejoined worker inherited the partitioned network namespace"
            );
        } else if !self.cold {
            let tables: Value =
                serde_json::from_slice(&self.nft(&["-j", "list", "tables"])).unwrap();
            if tables["nftables"]
                .as_array()
                .unwrap()
                .iter()
                .any(|entry| entry.pointer("/table/name") == Some(&json!(self.table)))
            {
                self.nft(&["delete", "table", "inet", &self.table]);
            }
        }
        wait_for(
            || node_ready(&node_observation(&self.name)),
            300,
            "owned worker did not rejoin",
        );
        let node = node_observation(&self.name);
        if self.cold {
            assert!(
                node["metadata"]["uid"] != self.uid,
                "dead Node identity was reused"
            );
            let tasks = String::from_utf8(self.ctr(&["tasks", "list"])).unwrap();
            for line in tasks.lines() {
                let fields = line.split_whitespace().collect::<Vec<_>>();
                assert!(
                    !(fields.len() == 3
                        && fields[2] == "RUNNING"
                        && self.containers.iter().any(|id| id == fields[0])),
                    "stale Pod task restarted"
                );
            }
        } else {
            assert!(node["metadata"]["uid"] == self.uid);
        }
        node["metadata"]["uid"].clone()
    }
}

#[test]
#[ignore = "requires idle owned two-worker k3d, shared fixture storage, imported pins and selected signed-in Codex authentication"]
fn registered_model_recovers_after_fenced_worker_death() {
    let store = OperationsStore::for_current_user().unwrap();
    let name = Id::new("wp026-worker-loss").unwrap();
    let project = Id::new("wp026-worker-loss-selection").unwrap();
    assert!(
        load(&store, &name).unwrap().is_none()
            && store
                .read_runtime::<KubernetesTarget>(&name)
                .unwrap()
                .is_none()
            && store.read_project_runtime(&project).unwrap().is_none()
    );
    let mut original = inventory(None);
    let mut installed = None;
    let mut cordoned = Vec::new();
    let mut worker = None;
    let mut current = None;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        installed = Some(installed_fixture(name.as_str(), false));
        let fixture = installed.as_ref().unwrap();
        let controller = fixture
            .client
            .select_pod(
                &fixture.deployment,
                &fixture.deployment.system_namespace,
                &ObjectName::new("controller-0").unwrap(),
                &ObjectName::new("controller").unwrap(),
            )
            .unwrap();
        assert!(
            controller.node_name.starts_with(&format!(
                "k3d-{}-server-",
                std::env::var("SPACESUIT_K8S_TEST_CLUSTER").unwrap()
            )),
            "system components must start on the fixture server"
        );
        let nodes = node_observations(&[]);
        let nodes = nodes["items"].as_array().unwrap();
        let workers = nodes
            .iter()
            .filter(|node| {
                node["metadata"]["name"]
                    .as_str()
                    .unwrap()
                    .starts_with(&format!(
                        "k3d-{}-agent-",
                        std::env::var("SPACESUIT_K8S_TEST_CLUSTER").unwrap()
                    ))
            })
            .collect::<Vec<_>>();
        assert!(
            workers.len() == 2
                && nodes.iter().all(|node| node_ready(node)
                    && node["spec"]["unschedulable"].as_bool() != Some(true))
        );
        let selected = workers
            .iter()
            .find(|node| node["metadata"]["name"] != controller.node_name)
            .unwrap()["metadata"]["name"]
            .as_str()
            .unwrap()
            .to_owned();
        let other_worker = workers
            .iter()
            .find(|node| node["metadata"]["name"] != selected)
            .unwrap()["metadata"]["name"]
            .as_str()
            .unwrap()
            .to_owned();
        for node in nodes
            .iter()
            .filter(|node| node["metadata"]["name"] != selected)
        {
            cordoned.push(node.clone());
            schedulable(node, true);
        }
        let binding = fixture.runtime.bind_project(project.clone());
        store.write_project_runtime(&binding).unwrap();
        register_model_project(fixture, &project, "default-allow", None);
        command(
            &setting("SPACESUIT_K8S_TEST_CLI"),
            &[
                "launch",
                "--registered-project",
                project.as_str(),
                "--format",
                "json",
            ],
            true,
        );
        for node in &cordoned {
            schedulable(node, false);
        }
        cordoned.clear();
        exec(
            &project,
            &[
                "sh",
                "-c",
                "set -eu; printf '%s\\n' 'printf \"%s\\n\" \"${1:-0}\"' > /workspace/total.sh; printf '%s' \"$1\" > /workspace/test_total.sh; sudo apk add --no-cache sqlite >/dev/null; sudo sh -c 'printf usr > /usr/worker-marker; printf etc > /etc/worker-marker; sync -f /usr/worker-marker; sync -f /etc/worker-marker'; printf home > \"$HOME/worker-marker\"; printf workspace > /workspace/worker-marker; sync -f \"$HOME/worker-marker\"; sync -f /workspace/worker-marker",
                "fixture",
                TESTS,
            ],
            true,
        );
        let thread = model_command(
            &project,
            None,
            "Fix total.sh to print the sum of all integer arguments, or zero with no arguments. Keep it minimal portable shell. Do not edit test_total.sh. Run sh test_total.sh.",
        );
        exec(&project, &["sh", "/workspace/test_total.sh"], true);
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
        current = Some(update::connection(&administration, &project, &environment));
        let before = current.as_ref().unwrap();
        let old = before.resources.physical().unwrap();
        assert!(old.network.binding.target.node_name == selected);
        assert!(
            witness(fixture, before, "sha256sum /workspace/test_total.sh")
                == format!(
                    "{}  /workspace/test_total.sh\n",
                    &Digest::of_text(TESTS).as_str()[7..]
                )
                .as_bytes()
        );
        let manifest = "set -eu; apk info -e sqlite >/dev/null; sqlite3 --version; sha256sum /usr/bin/sqlite3 /usr/worker-marker /etc/worker-marker \"$HOME/worker-marker\" /workspace/worker-marker /workspace/test_total.sh; sh /workspace/test_total.sh";
        let markers = witness(fixture, before, manifest);
        let old_code = witness(fixture, before, "sha256sum /workspace/total.sh");
        let old_claims = claims(&fixture.deployment);
        let old_admission = api::inspect(&administration, &project, &environment);
        assert!(old_admission.observation == AdmissionObservation::Healthy);
        let provider =
            KubernetesRuntimeProvider::new(fixture.client.clone(), fixture.deployment.clone())
                .unwrap();
        let old_turns = {
            let tunnel = crate::RemoteTunnel::start(
                provider.clone(),
                before.resources.clone(),
                before.process.clone(),
                std::env::current_dir().unwrap(),
            )
            .unwrap();
            let mut client = Client::connect(&tunnel, &thread);
            client.resume(&thread);
            let turns = client.turns(&thread);
            client.socket.close(None).unwrap();
            turns
        };
        witness(
            fixture,
            before,
            "set -eu; printf '0\\n' > /workspace/worker-heartbeat; sync -f /workspace/total.sh; sync -f /workspace/test_total.sh; nohup sh -c 'set -eu; n=0; while ! test -e /workspace/worker-release; do n=$((n+1)); printf \"%s\\n\" \"$n\" > /workspace/worker-heartbeat.next; sync -f /workspace/worker-heartbeat.next; mv /workspace/worker-heartbeat.next /workspace/worker-heartbeat; sync -f /workspace; sleep 1; done' >/dev/null 2>&1 </dev/null &",
        );
        worker = Some(Worker::prepare(fixture, before));
        let fault = worker.as_mut().unwrap();
        wait_for(
            || fault.heartbeat() > 0,
            30,
            "independent writer did not start",
        );
        fault.block();
        let first = fault.heartbeat();
        wait_for(
            || !node_ready(&node_observation(&fault.name)),
            150,
            "worker control partition was not observed",
        );
        let admission = api::inspect(&administration, &project, &environment);
        assert!(
            matches!(admission.observation, AdmissionObservation::Degraded(_))
                && admission.binding == old_admission.binding,
            "worker uncertainty was not exposed against the same admitted boot"
        );
        for _ in 0..5 {
            let pods = kubectl(&[
                "get",
                "pods",
                "-n",
                fixture.deployment.workload_namespace.name.as_str(),
                "-l",
                "spacesuit.dev/scope=compute",
            ]);
            let pods = pods["items"].as_array().unwrap();
            assert!(
                pods.len() == 1 && pods[0]["metadata"]["uid"] == fault.pod_uid,
                "successor appeared while the old writer could run"
            );
            assert!(fault.heartbeat() > first, "partitioned old writer stopped");
            std::thread::sleep(Duration::from_secs(3));
        }
        assert!(claims(&fixture.deployment) == old_claims);
        docker(&["stop", "--time", "20", &fault.id]);
        fault.confirm_dead();
        fault.cold = true;
        fault.release_dead_node(fixture);
        let recovery_quiet = Duration::from_secs(
            include_str!(
                "../../../../../../../spec/modules/host-control/specs/SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER.md"
            )
            .lines()
            .find_map(|line| line.strip_prefix("retained_service_detection_quiet_seconds:"))
            .unwrap()
            .trim()
            .parse()
            .unwrap(),
        );
        assert!(!recovery_quiet.is_zero());
        let deadline = Instant::now() + Duration::from_secs(600);
        let recovered = loop {
            // Owner requests must leave a full interval for automatic detection.
            let wait = recovery_quiet + Duration::from_millis(100);
            assert!(
                Instant::now() + wait < deadline,
                "Controller did not automatically recover on the other worker"
            );
            std::thread::sleep(wait);
            fault.confirm_dead();
            let Ok(ControllerAdminResponse::EnvironmentConnection { connection }) = administration
                .controller_admin(&ControllerAdminRequest::EnvironmentConnection {
                    project_id: project.clone(),
                    environment_id: environment.clone(),
                })
            else {
                continue;
            };
            let Some(physical) = connection.resources.physical() else {
                continue;
            };
            if physical.pod_uid == old.pod_uid {
                continue;
            }
            assert!(
                physical.network.binding.target.node_name == other_worker,
                "replacement did not land on the other worker; fixture scheduling cannot qualify K21"
            );
            let admission = connection.resources.admission_snapshot().unwrap();
            if admission.observation != AdmissionObservation::Healthy {
                continue;
            }
            assert!(
                physical.primary.complete
                    && physical.primary.admission_nonce_digest
                        != old.primary.admission_nonce_digest
                    && physical.primary.supervisor_identity_digest
                        != old.primary.supervisor_identity_digest
                    && connection.resources.compute_instance_id()
                        != before.resources.compute_instance_id()
                    && connection.runtime == before.runtime
                    && connection.resources.primary_ownership()
                        == before.resources.primary_ownership()
            );
            break *connection;
        };
        let after = &recovered;
        assert!(
            claims(&fixture.deployment) == old_claims
                && witness(fixture, after, manifest) == markers
        );
        let counter = witness(fixture, after, "cat /workspace/worker-heartbeat");
        std::thread::sleep(Duration::from_secs(4));
        assert!(
            witness(fixture, after, "cat /workspace/worker-heartbeat") == counter,
            "old writer remained active after cold stop"
        );
        let new_uid = fault.restore(fixture);
        original
            .iter_mut()
            .find(|item| item[0] == "Node" && item[1] == fault.name)
            .unwrap()[2] = new_uid.as_str().unwrap().into();
        assert!(
            witness(fixture, after, "cat /workspace/worker-heartbeat") == counter
                && claims(&fixture.deployment) == old_claims
        );
        let tunnel = crate::RemoteTunnel::start(
            provider,
            after.resources.clone(),
            after.process.clone(),
            std::env::current_dir().unwrap(),
        )
        .unwrap();
        let mut client = Client::connect(&tunnel, &thread);
        client.resume(&thread);
        assert!(
            client.turns(&thread) == old_turns,
            "worker recovery replayed or changed a historical turn"
        );
        let mut turns = old_turns;
        let turn = client.turn(&thread, "Extend total.sh with TOTAL_FACTOR, defaulting to one, multiplying the sum. Keep test_total.sh unchanged. Run it and verify TOTAL_FACTOR=3 sh total.sh 2 3 prints 15.");
        client.finish(&turn, "completed");
        turns.push(json!([turn, "completed"]));
        assert!(
            client.turns(&thread) == turns,
            "worker recovery replayed or changed a turn"
        );
        client.socket.close(None).unwrap();
        assert!(
            witness(fixture, after, manifest) == markers
                && witness(fixture, after, "sha256sum /workspace/total.sh") != old_code
        );
        witness(
            fixture,
            after,
            "set -eu; test \"$(TOTAL_FACTOR=3 sh /workspace/total.sh 2 3)\" = 15; test \"$(TOTAL_FACTOR=3 sh /workspace/total.sh)\" = 0",
        );
        assert!(
            update::connection(&administration, &project, &environment)
                .resources
                .compute_instance_id()
                == after.resources.compute_instance_id()
        );
    }));
    // Restore scheduling independently of setup success. Keep a failed fence's
    // installation available; never start an old worker before old Pod release.
    let restored = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        for node in &cordoned {
            schedulable(node, false);
        }
        if let (Some(fault), Some(fixture)) = (&mut worker, &installed) {
            let uid = fault.restore(fixture);
            original
                .iter_mut()
                .find(|item| item[0] == "Node" && item[1] == fault.name)
                .unwrap()[2] = uid.as_str().unwrap().into();
            if !fault.cold {
                witness(
                    fixture,
                    current.as_ref().unwrap(),
                    "touch /workspace/worker-release",
                );
            }
        }
    }));
    if restored.is_err() {
        if let Some(fault) = &worker {
            panic!(
                "worker restoration failed; installation retained: container {}, old Node UID {}, old netns {}, table {}, cold {}",
                fault.id,
                fault.uid,
                fault.netns.trim(),
                fault.table,
                fault.cold
            );
        }
        panic!("worker placement restoration failed; installation retained");
    }
    if load(&store, &name).unwrap().is_some() {
        assert!(remove_command(&name, &["--yes"])["complete"] == true);
    }
    assert!(
        inventory(None) == original,
        "original inventory changed beyond the verified worker Node re-registration"
    );
    assert!(
        load(&store, &name).unwrap().is_none()
            && store
                .read_runtime::<KubernetesTarget>(&name)
                .unwrap()
                .is_none()
            && store.read_project_runtime(&project).unwrap().is_none()
    );
    assert_profiles_removed(&original);
    if let Err(failure) = result {
        std::panic::resume_unwind(failure);
    }
    eprintln!(
        "worker loss: independent old writer survived control partition; no successor under uncertainty; exact cold stop and ordinary Node/Pod release preceded automatic recovery, preserved disk/package/thread and useful edit; worker rejoin and public uninstall passed"
    );
}
