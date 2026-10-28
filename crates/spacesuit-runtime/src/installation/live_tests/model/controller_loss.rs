//! K31/K35 subset: real managed Codex control over a retained authenticated route
//! during Controller/API/engine observation loss. Other clients remain open.
use super::*;
pub(super) mod api;
mod drift;
mod engine;
mod oom;
mod policy;
mod service;
pub(in crate::installation::live_tests) mod worker;
use spacesuit_core::{
    backend::{RuntimeProvider, RuntimeResources},
    configuration::Digest,
    host_control::{AdmissionObservation, ObservationLoss},
};
use spacesuit_provider_kubernetes::{
    KubernetesResourceSet, KubernetesRuntimeProvider, ObjectName, ResourceKind, ResourceScope,
};
use std::{collections::BTreeMap, net::TcpStream, time::Instant};
use tungstenite::{Message, WebSocket, client::IntoClientRequest};

type Connection = crate::LaunchedEnvironment<KubernetesResourceSet>;
pub(super) const TESTS: &str = "set -eu\ntest \"$(sh /workspace/total.sh 2 3)\" = 5\ntest \"$(sh /workspace/total.sh)\" = 0\ntest \"$(sh /workspace/total.sh -4 7 1)\" = 4\n";

fn held_input(program: &str, args: &[&str], deadline: Instant, input: Vec<u8>) -> Option<Vec<u8>> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    let output = fixture_command(program, args)
        .run_supervised_secret(
            zeroize::Zeroizing::new(input),
            SupervisionLimits::new(1024 * 1024, 64 * 1024, remaining).unwrap(),
            CancellationToken::default(),
        )
        .unwrap();
    assert_eq!(
        output.termination,
        SupervisedTermination::Natural,
        "K07 hold expired"
    );
    (output.process == NativeProcessTermination::Exit { exit_code: 0 }).then_some(output.stdout)
}

fn held_command(program: &str, args: &[&str], deadline: Option<Instant>) -> Vec<u8> {
    match deadline {
        Some(deadline) => {
            held_input(program, args, deadline, Vec::new()).expect("K07 command failed")
        }
        None => command(program, args, true),
    }
}

fn held_kube(arguments: &[&str], deadline: Option<Instant>) -> Value {
    let context = setting("SPACESUIT_K8S_TEST_CONTEXT");
    let mut args = vec!["--context", &context];
    args.extend_from_slice(arguments);
    args.extend(["-o", "json"]);
    let bytes = held_command("kubectl", &args, deadline);
    if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    }
}

struct RestorationFailed;

pub(super) fn require_restored(result: &std::thread::Result<()>) {
    if let Err(failure) = result {
        assert!(
            !failure.is::<RestorationFailed>(),
            "K07 restoration uncertain; preserve runtime"
        );
    }
}

pub(super) fn launch_retained(
    fixture: &InstalledFixture,
    project: &Id,
    before: &KubernetesResourceSet,
) -> Connection {
    use spacesuit_core::network_control::{KubernetesNetworkObservation, KubernetesPolicyServices};
    use spacesuit_provider_kubernetes::network::{
        policy::{PolicyObservation, PolicyRequest},
        read_engine_frame, write_engine_frame,
    };

    let ns = fixture.deployment.workload_namespace.name.as_str();
    let old = before.physical().unwrap();
    let compute = |kind| {
        before
            .handles()
            .iter()
            .find(|h| h.kind == kind && h.scope == ResourceScope::Compute)
            .unwrap()
    };
    let primary = compute(ResourceKind::Pod);
    let workload = compute(ResourceKind::StatefulSet);
    let policy = before
        .handles()
        .iter()
        .find(|h| h.scope == ResourceScope::PolicyPod);
    let nodes = node_observations(&[])["items"].as_array().unwrap().clone();
    assert_eq!(nodes.len(), 3);
    for suffix in ["server-0", "agent-0", "agent-1"] {
        let name = format!("k3d-{}-{suffix}", setting("SPACESUIT_K8S_TEST_CLUSTER"));
        assert!(nodes.iter().any(|node| node["metadata"]["name"] == name));
    }
    let mut controller = policy::TaskStop::controller(fixture);
    let mut launch = None;
    let mut cordoned = Vec::new();
    let cancellation = CancellationToken::default();
    let context = setting("SPACESUIT_K8S_TEST_CONTEXT");
    let pod = |name: &str, deadline| {
        held_kube(
            &["get", "pod", name, "-n", ns, "--ignore-not-found"],
            Some(deadline),
        )
    };
    let status = |pod: &Value, name: &str| {
        pod["status"]["containerStatuses"]
            .as_array()
            .and_then(|items| items.iter().find(|item| item["name"] == name))
            .cloned()
            .unwrap_or(Value::Null)
    };
    let identity = |pod: &Value, name: &str| {
        let status = status(pod, name);
        assert!(pod["metadata"]["deletionTimestamp"].is_null() && status["restartCount"] == 0);
        (
            pod["metadata"]["uid"].clone(),
            status["containerID"].clone(),
        )
    };
    let inspect = |name: &str, container: &str, executable: &[&str], input: Vec<u8>, deadline| {
        let mut args = vec![
            "--context",
            &context,
            "exec",
            "-i",
            "-n",
            ns,
            name,
            "-c",
            container,
            "--",
        ];
        args.extend_from_slice(executable);
        held_input("kubectl", &args, deadline, input)
    };
    let inspect_policy = |name: &str, deadline| {
        let mut input = Vec::new();
        write_engine_frame(&mut input, &PolicyRequest::Inspect).unwrap();
        inspect(
            name,
            "policy",
            &[
                "/usr/local/bin/spacesuit-runtime-controller",
                "policy-services",
                "request",
            ],
            input,
            deadline,
        )
        .map(|bytes| read_engine_frame::<PolicyObservation>(bytes.as_slice()).unwrap())
    };
    let held = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        for node in &nodes {
            worker::schedulable_until(
                node,
                true,
                Some(Instant::now() + Duration::from_secs(15)),
                Some(&mut cordoned),
            );
        }
        let deadline = Instant::now() + Duration::from_secs(90);
        controller.deadline = Some(deadline);
        let cli = setting("SPACESUIT_K8S_TEST_CLI");
        let project = project.to_string();
        let cancel = cancellation.clone();
        launch = Some(std::thread::spawn(move || {
            let args = [
                "launch",
                "--registered-project",
                &project,
                "--format",
                "json",
            ];
            fixture_command(&cli, &args)
                .run_supervised_secret(
                    zeroize::Zeroizing::default(),
                    SupervisionLimits::new(1024 * 1024, 64 * 1024, Duration::from_secs(120))
                        .unwrap(),
                    cancel,
                )
                .unwrap()
        }));
        let pending = loop {
            assert!(
                Instant::now() < deadline && !launch.as_ref().unwrap().is_finished(),
                "K07 launch did not remain pending"
            );
            let set = held_kube(
                &["get", "statefulset", workload.name.as_str(), "-n", ns],
                Some(deadline),
            );
            assert_eq!(set["metadata"]["uid"], workload.uid.as_str());
            let next = pod(primary.name.as_str(), deadline);
            if set["spec"]["replicas"] == 1 && !next.is_null() {
                let owners = next["metadata"]["ownerReferences"].as_array().unwrap();
                assert!(
                    owners
                        .iter()
                        .any(|owner| owner["uid"] == workload.uid.as_str()
                            && owner["kind"] == "StatefulSet"
                            && owner["controller"] == true)
                        && next["metadata"]["uid"] != old.pod_uid.as_str()
                        && next["spec"]["nodeName"].is_null()
                        && !status(&next, "environment")["state"]["running"].is_object()
                );
                break next;
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        controller.set_stopped(fixture, true);
        let same = pod(primary.name.as_str(), deadline);
        assert!(
            same["metadata"]["uid"] == pending["metadata"]["uid"]
                && same["spec"]["nodeName"].is_null()
        );
        controller.check(fixture, true);
        for node in &cordoned {
            worker::schedulable_until(node, false, Some(deadline), None);
        }
        let (running, inspected) = loop {
            assert!(
                Instant::now() < deadline,
                "K07 successor did not become inspectable"
            );
            let next = pod(primary.name.as_str(), deadline);
            assert_eq!(next["metadata"]["uid"], pending["metadata"]["uid"]);
            if status(&next, "environment")["state"]["running"].is_object()
                && let Some(bytes) = inspect(
                    primary.name.as_str(),
                    "environment",
                    &["/spacesuit/admission-supervisor", "inspect-primary"],
                    Vec::new(),
                    deadline,
                )
            {
                let observed: Value = serde_json::from_slice(&bytes).unwrap();
                assert!(
                    observed["complete"] == true
                        && observed["state"] == "closed"
                        && observed["appServerProcesses"] == json!([])
                        && observed["processGeneration"] == 0
                        && observed["admissionNonceDigest"]
                            != old.primary.admission_nonce_digest.as_str()
                        && observed["supervisorIdentityDigest"]
                            != old.primary.supervisor_identity_digest.as_str()
                );
                break (next, observed);
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        let inactive = policy.map(|handle| {
            loop {
                assert!(
                    Instant::now() < deadline,
                    "K07 policy successor did not become inspectable"
                );
                let next = pod(handle.name.as_str(), deadline);
                assert!(!next.is_null() && next["metadata"]["uid"] != handle.uid.as_str());
                if status(&next, "policy")["state"]["running"].is_object()
                    && let Some(observed) = inspect_policy(handle.name.as_str(), deadline)
                {
                    assert!(
                        !observed.healthy && observed.binding.is_none() && observed.peer.is_none()
                    );
                    let captured = identity(&next, "policy");
                    assert_eq!(
                        identity(&pod(handle.name.as_str(), deadline), "policy"),
                        captured
                    );
                    break (captured, observed.nonce);
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        let captured = identity(&running, "environment");
        assert_eq!(
            identity(&pod(primary.name.as_str(), deadline), "environment"),
            captured
        );
        controller.check(fixture, true);
        controller.set_stopped(fixture, false);
        let addresses = running["status"]["podIPs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|ip| ip["ip"].as_str().unwrap().to_owned())
            .collect::<std::collections::BTreeSet<_>>();
        (captured, inspected, inactive, addresses)
    }));
    // Attempt every restoration before joining the owned launch or allowing public cleanup.
    controller.deadline = Some(Instant::now() + Duration::from_secs(30));
    let mut restored = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        controller.set_stopped(fixture, false)
    }))
    .is_ok();
    for node in &cordoned {
        restored &= std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            worker::schedulable_until(
                node,
                false,
                Some(Instant::now() + Duration::from_secs(15)),
                None,
            )
        }))
        .is_ok();
    }
    if held.is_err() || !restored {
        cancellation.cancel();
    }
    let launched = launch.map(|thread| thread.join());
    if !restored {
        eprintln!("K07 recovery required: {controller:?}");
        for node in &nodes {
            eprintln!(
                "Node {} UID {} original unschedulable {}",
                node["metadata"]["name"], node["metadata"]["uid"], node["spec"]["unschedulable"]
            );
        }
        std::panic::panic_any(RestorationFailed);
    }
    let (captured, inspected, inactive, addresses) =
        held.unwrap_or_else(|failure| std::panic::resume_unwind(failure));
    let launched = launched.unwrap().unwrap();
    assert!(
        launched.termination == SupervisedTermination::Natural
            && launched.process == NativeProcessTermination::Exit { exit_code: 0 }
    );
    controller.deadline = None;
    controller.check(fixture, false);
    let administration =
        crate::KubernetesControllerAdministration::for_runtime(&fixture.runtime).unwrap();
    let after = update::connection(&administration, project, before.environment_id());
    let current = after.resources.physical().unwrap();
    assert!(
        captured == (json!(current.pod_uid), json!(current.container_id))
            && current.restart_count == 0
            && inspected["admissionNonceDigest"] == current.primary.admission_nonce_digest.as_str()
            && inspected["supervisorIdentityDigest"]
                == current.primary.supervisor_identity_digest.as_str()
    );
    if let Some(((uid, container), nonce)) = inactive {
        let observed = inspect_policy(
            policy.unwrap().name.as_str(),
            Instant::now() + Duration::from_secs(15),
        )
        .unwrap();
        let peer = observed.peer.as_ref().unwrap();
        let peer_addresses = serde_json::to_value(&peer.pod_addresses).unwrap();
        assert_eq!(
            addresses,
            peer_addresses
                .as_array()
                .unwrap()
                .iter()
                .map(|ip| ip["address"].as_str().unwrap().to_owned())
                .collect::<std::collections::BTreeSet<_>>()
        );
        let binding = current.network.binding.bindings.policy.as_ref().unwrap();
        let baseline: KubernetesNetworkObservation = serde_json::from_value(
            serde_json::to_value(&after.resources).unwrap()["policyNetwork"].clone(),
        )
        .unwrap();
        assert!(
            observed.healthy
                && observed.nonce == nonce
                && observed.peer.as_ref() == Some(&current.network.binding.target)
                && observed.binding.as_ref() == Some(binding)
                && json!(binding.policy_pod_uid) == uid
                && json!(binding.policy_container_id) == container
                && binding.policy_boot_nonce_digest == nonce
                && baseline.program_digest.as_ref() == Some(&binding.baseline_program_digest)
                && current.network.policy_services == KubernetesPolicyServices::Healthy
                && current.network.listener_binding_digest.as_ref()
                    == Some(&binding.canonical_digest().unwrap())
        );
        policy::programs(fixture, &after);
    }
    after
}

pub(super) struct Client {
    socket: WebSocket<TcpStream>,
    pub(super) thread: String,
    pub(super) observed_hooks: Vec<Value>,
    next: u64,
    bytes: usize,
    completed: BTreeMap<String, String>,
}

impl Client {
    pub(super) fn connect(
        tunnel: &crate::RemoteTunnel<KubernetesResourceSet>,
        thread: &str,
    ) -> Self {
        let address = tunnel
            .endpoint()
            .strip_prefix("ws://")
            .unwrap()
            .parse()
            .unwrap();
        let stream = TcpStream::connect_timeout(&address, Duration::from_secs(10)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        stream
            .set_write_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let mut request = tunnel.endpoint().into_client_request().unwrap();
        request.headers_mut().insert(
            "authorization",
            format!("Bearer {}", tunnel.auth_token()).parse().unwrap(),
        );
        let config = tungstenite::protocol::WebSocketConfig::default()
            .max_message_size(Some(MODEL_OUTPUT_BYTES as usize))
            .max_frame_size(Some(MODEL_OUTPUT_BYTES as usize));
        let (socket, _) = tungstenite::client::client_with_config(request, stream, Some(config))
            .unwrap_or_else(|_| panic!("retained authentication failed"));
        let mut client = Self {
            socket,
            thread: thread.to_owned(),
            observed_hooks: Vec::new(),
            next: 0,
            bytes: 0,
            completed: BTreeMap::new(),
        };
        client.request("initialize", json!({"clientInfo":{"name":"spacesuit-controller-loss","version":env!("CARGO_PKG_VERSION")},"capabilities":{"experimentalApi":true}}));
        client.send(json!({"method":"initialized"}));
        client
    }

    fn send(&mut self, value: Value) {
        self.socket
            .send(Message::Text(value.to_string().into()))
            .unwrap_or_else(|_| panic!("retained request write failed"));
    }

    fn read(&mut self, deadline: Instant) -> Value {
        loop {
            assert!(
                Instant::now() < deadline,
                "retained response deadline expired"
            );
            let message = match self.socket.read() {
                Ok(message) => message,
                Err(tungstenite::Error::Io(error))
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                    ) =>
                {
                    continue;
                }
                Err(_) => panic!("retained connection failed; private output omitted"),
            };
            self.bytes += message.len();
            assert!(
                self.bytes <= MODEL_OUTPUT_BYTES as usize,
                "retained output exceeded its bound"
            );
            if let Message::Text(text) = message {
                let value: Value = serde_json::from_str(&text).expect("official JSON frame");
                assert!(
                    !(value.get("method").is_some() && value.get("id").is_some()),
                    "unexpected upstream request with forced bypass"
                );
                if value["method"] == "hook/completed" {
                    self.observed_hooks.push(value.clone());
                }
                if value["method"] == "turn/completed" {
                    assert!(
                        value["params"]["threadId"] == self.thread,
                        "completion belongs to another thread"
                    );
                    self.completed.insert(
                        value["params"]["turn"]["id"].as_str().unwrap().to_owned(),
                        value["params"]["turn"]["status"]
                            .as_str()
                            .unwrap()
                            .to_owned(),
                    );
                }
                return value;
            }
            assert!(
                !matches!(message, Message::Close(_)),
                "retained route closed"
            );
        }
    }

    pub(super) fn request(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        self.send(json!({"id":self.next,"method":method,"params":params}));
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let value = self.read(deadline);
            if value["id"] == self.next {
                assert!(
                    value.get("error").is_none(),
                    "official request failed; private response omitted"
                );
                return value["result"].clone();
            }
        }
    }

    pub(super) fn turn(&mut self, thread: &str, prompt: &str) -> String {
        self.request(
            "turn/start",
            json!({"threadId":thread,"input":[{"type":"text","text":prompt}]}),
        )["turn"]["id"]
            .as_str()
            .expect("actual turn identity")
            .to_owned()
    }

    pub(super) fn finish(&mut self, turn: &str, expected: &str) {
        self.finish_with_timeout(turn, expected, Duration::from_secs(240));
    }

    pub(super) fn finish_with_timeout(&mut self, turn: &str, expected: &str, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        while !self.completed.contains_key(turn) {
            self.read(deadline);
        }
        let observed = match self.completed[turn].as_str() {
            "completed" => "completed",
            "interrupted" => "interrupted",
            "failed" => "failed",
            "inProgress" => "inProgress",
            _ => "unrecognized",
        };
        assert_eq!(observed, expected, "unexpected actual turn outcome");
    }

    pub(super) fn resume(&mut self, thread: &str) {
        let response = self.request("thread/resume", json!({"threadId":thread,"cwd":"/workspace","approvalPolicy":"never","sandbox":"danger-full-access"}));
        assert!(
            response["thread"]["id"] == thread,
            "upstream thread changed"
        );
    }

    pub(super) fn turns(&mut self, thread: &str) -> Vec<Value> {
        let response = self.request(
            "thread/read",
            json!({"threadId":thread,"includeTurns":true}),
        );
        assert!(
            response["thread"]["id"] == thread,
            "upstream thread changed"
        );
        response["thread"]["turns"]
            .as_array()
            .unwrap()
            .iter()
            .map(|turn| json!([turn["id"], turn["status"]]))
            .collect()
    }
}

fn inventory(namespace: Option<&str>) -> Vec<[String; 3]> {
    let args = match namespace {
        Some(namespace) => vec![
            "get",
            "pods,statefulsets,pvc,secrets,services,configmaps",
            "-n",
            namespace,
        ],
        None => vec!["get", "nodes,namespaces,pv"],
    };
    object_identities(&args)
}

pub(super) fn identity(provider: &mut KubernetesRuntimeProvider, current: &Connection) -> Value {
    let resources = provider
        .observe_cleanup_resources(&current.resources)
        .unwrap();
    let physical = resources.physical().unwrap();
    let recorded = serde_json::to_value(&resources).unwrap();
    let policy = &recorded["policyNetwork"];
    assert!(resources.running() && physical.primary.complete);
    json!({"resources":resources.identity_fingerprint().unwrap(),"boot":resources.compute_instance_id(),
        "pod":physical.pod_uid,"container":physical.container_id,"restarts":physical.restart_count,"image":physical.image_digest,"artifact":physical.runtime_artifact_digest,
        "nonce":physical.primary.admission_nonce_digest,"supervisor":physical.primary.supervisor_identity_digest,
        "network":physical.network.binding,"program":physical.network.program_digest,"protection":[physical.network.program_state,physical.network.program_disposition,physical.network.policy_services],
        "listener":physical.network.listener_binding_digest,"process":current.process,
        "policy":[policy["binding"],policy["programDigest"],policy["listenerBindingDigest"]],
        "lifetime":provider.process_lifetime(&resources,&current.process).unwrap(),
        "runtime":current.runtime,"generation":current.environment_generation})
}

pub(super) fn witness(fixture: &InstalledFixture, current: &Connection, script: &str) -> Vec<u8> {
    let pod = current
        .resources
        .handles()
        .iter()
        .find(|handle| handle.kind == ResourceKind::Pod && handle.scope == ResourceScope::Compute)
        .unwrap();
    let selected = fixture
        .client
        .select_pod(
            &fixture.deployment,
            &fixture.deployment.workload_namespace,
            &pod.name,
            &ObjectName::new("environment").unwrap(),
        )
        .unwrap();
    let physical = current.resources.physical().unwrap();
    assert!(
        selected.uid == physical.pod_uid
            && selected.container_id == physical.container_id
            && u32::try_from(selected.restart_count).unwrap() == physical.restart_count,
        "witness boot changed"
    );
    let output = fixture
        .client
        .exec_captured(
            &fixture.deployment,
            &selected,
            &["sh".into(), "-c".into(), script.into()],
            zeroize::Zeroizing::default(),
            MODEL_OUTPUT_BYTES as usize,
            Duration::from_secs(120),
            CancellationToken::default(),
        )
        .unwrap();
    assert!(
        output.exit_code == Some(0),
        "independent witness failed; private output omitted"
    );
    output.stdout
}

#[cfg(any(windows, target_os = "macos"))]
pub(in crate::installation::live_tests) fn assert_no_hosting_tokens(
    fixture: &InstalledFixture,
    project: &Id,
) {
    let environment = Id::new(
        spacesuit_core::environment::derive_environment_id(project.as_str(), &Default::default())
            .unwrap(),
    )
    .unwrap();
    let administration =
        crate::KubernetesControllerAdministration::for_runtime(&fixture.runtime).unwrap();
    let connection = update::connection(&administration, project, &environment);
    let resources = &connection.resources;
    let namespace = &fixture.deployment.workload_namespace;
    assert_eq!(
        resources
            .handles()
            .iter()
            .filter(|handle| {
                handle.kind == ResourceKind::Pod && handle.scope == ResourceScope::Compute
            })
            .count(),
        1,
        "K14 requires exactly one selected primary"
    );
    for handle in resources.handles().iter().filter(|handle| {
        handle.kind == ResourceKind::Pod
            && matches!(
                handle.scope,
                ResourceScope::Compute | ResourceScope::PolicyPod
            )
    }) {
        assert_eq!(handle.namespace_uid, namespace.uid);
        let container = if handle.scope == ResourceScope::PolicyPod {
            "policy"
        } else {
            "environment"
        };
        let selected = fixture
            .client
            .select_pod(
                &fixture.deployment,
                namespace,
                &handle.name,
                &ObjectName::new(container).unwrap(),
            )
            .unwrap();
        assert_eq!(selected.uid, handle.uid, "K14 selected Pod changed");
        let observed = held_kube(
            &[
                "get",
                "pod",
                handle.name.as_str(),
                "-n",
                namespace.name.as_str(),
            ],
            Some(Instant::now() + Duration::from_secs(10)),
        );
        assert_eq!(observed["metadata"]["uid"], handle.uid.as_str());
        assert_eq!(observed["spec"]["automountServiceAccountToken"], false);
        assert!(
            !observed["spec"]["volumes"]
                .as_array()
                .unwrap()
                .iter()
                .any(|volume| {
                    volume["projected"]["sources"]
                        .as_array()
                        .is_some_and(|sources| {
                            sources
                                .iter()
                                .any(|source| source.get("serviceAccountToken").is_some())
                        })
                }),
            "K14 workload projected a hosting credential"
        );
        // Policy uses the distroless Controller image. Inspect its real mounted
        // root through the exact containerd task without adding an executable.
        let context = setting("SPACESUIT_K8S_DOCKER_CONTEXT");
        assert!(
            selected
                .node_name
                .starts_with(&format!("k3d-{}-", setting("SPACESUIT_K8S_TEST_CLUSTER")))
        );
        let bounded = |arguments: &[&str]| {
            let output = fixture_command("docker", arguments)
                .run_supervised_secret(
                    zeroize::Zeroizing::default(),
                    SupervisionLimits::new(1024, 1024, Duration::from_secs(10)).unwrap(),
                    CancellationToken::default(),
                )
                .unwrap();
            assert!(
                output.termination == SupervisedTermination::Natural
                    && output.process == (NativeProcessTermination::Exit { exit_code: 0 })
                    && output.stderr.is_empty(),
                "K14 mounted token inspection failed"
            );
            output.stdout
        };
        let node = bounded(&[
            "--context",
            &context,
            "inspect",
            "--format",
            "{{.Id}}",
            &selected.node_name,
        ]);
        let node = std::str::from_utf8(&node).unwrap().trim();
        assert!(node.len() == 64 && node.bytes().all(|byte| byte.is_ascii_hexdigit()));
        let output = bounded(&[
            "--context",
            &context,
            "exec",
            node,
            "sh",
            "-c",
            r#"set -eu
task() { ctr --address /run/k3s/containerd/containerd.sock --namespace k8s.io tasks list | awk -v id="$1" '$1 == id && $3 == "RUNNING" { print $2; found++ } END { if (found != 1) exit 1 }'; }
pid=$(task "$1")
start=$(sed 's/.*) //' "/proc/$pid/stat" | awk '{print $20}')
exec 9<"/proc/$pid/root"
root=$(stat -Lc '%d:%i' /proc/self/fd/9)
mountns=$(stat -Lc '%d:%i' "/proc/$pid/ns/mnt")
test "$(task "$1")" = "$pid"
test "$(sed 's/.*) //' "/proc/$pid/stat" | awk '{print $20}')" = "$start"
test "$(stat -Lc '%d:%i' "/proc/$pid/root")" = "$root"
awk '$5 == "/run/secrets/kubernetes.io/serviceaccount" || $5 == "/var/run/secrets/kubernetes.io/serviceaccount" { found=1 } END { exit found }' "/proc/$pid/mountinfo"
absent() { path=$1; shift; for part in "$@"; do path="$path/$part"; test ! -L "$path" || return 1; if test ! -e "$path"; then return 0; fi; done; return 1; }
base=/proc/self/fd/9
test ! -L "$base/var"
if test -L "$base/var/run"; then
    case "$(readlink "$base/var/run")" in /run|../run) absent "$base" run secrets kubernetes.io serviceaccount token;; *) exit 1;; esac
else
    absent "$base" var run secrets kubernetes.io serviceaccount token
fi
if test "$2" = policy; then
    test -d "$base/run" && test ! -L "$base/run"
    test -d "$base/run/spacesuit" && test ! -L "$base/run/spacesuit"
    test "$(stat -f -c %T "$base/run/spacesuit")" = tmpfs
    blocks=$(stat -f -c %b "$base/run/spacesuit")
    fragment=$(stat -f -c %S "$base/run/spacesuit")
    test "$((blocks * fragment))" -eq 16777216
    printf '%s\n' policy-scratch-tmpfs-bytes=16777216
fi
test "$(task "$1")" = "$pid"
test "$(sed 's/.*) //' "/proc/$pid/stat" | awk '{print $20}')" = "$start"
test "$(stat -Lc '%d:%i' "/proc/$pid/root")" = "$root"
test "$(stat -Lc '%d:%i' "/proc/$pid/ns/mnt")" = "$mountns"
"#,
            "token-check",
            selected.container_id.strip_prefix("containerd://").unwrap(),
            container,
        ]);
        if container == "policy" {
            assert_eq!(output, b"policy-scratch-tmpfs-bytes=16777216\n");
            eprintln!("K20: exact policy scratch is tmpfs with 16 MiB actual capacity");
        } else {
            assert!(output.is_empty());
        }
        fixture
            .client
            .check_pod(&fixture.deployment, &selected)
            .unwrap();
        eprintln!("K14: exact {container} Pod has no hosting token projection or mounted token");
    }
}

fn controller_absent(fixture: &InstalledFixture, uid: &Value) {
    let namespace = fixture.deployment.system_namespace.name.as_str();
    let controller = kubectl(&["get", "statefulset", "controller", "-n", namespace]);
    assert!(controller["metadata"]["uid"] == *uid && controller["spec"]["replicas"] == 0);
    assert!(
        kubectl(&["get", "pods", "-n", namespace])["items"]
            .as_array()
            .unwrap()
            .is_empty(),
        "Controller writer is still present"
    );
}

fn hub_absent(fixture: &InstalledFixture, uid: &Value) {
    let namespace = fixture.deployment.system_namespace.name.as_str();
    let workload = kubectl(&["get", "statefulset", "hub", "-n", namespace]);
    assert!(workload["metadata"]["uid"] == *uid && workload["spec"]["replicas"] == 0);
    assert!(
        kubectl(&["get", "pod", "hub-0", "-n", namespace, "--ignore-not-found"]).is_null(),
        "Hub writer is still present"
    );
    assert!(fixture.client.hub_ingress(&fixture.deployment).is_err());
    assert!(
        fixture
            .client
            .exchange_hub_admin(
                &fixture.deployment,
                "status",
                zeroize::Zeroizing::default(),
                CancellationToken::default(),
            )
            .is_err(),
        "Radio administration remained available while the Hub was absent"
    );
}

#[test]
#[ignore = "requires idle local k3d, imported pins, public CLI and selected signed-in Codex authentication"]
fn registered_model_control_continues_during_controller_loss() {
    run_loss(Loss::Controller);
}

#[test]
#[ignore = "requires idle local k3d, imported pins, public CLI and selected authentication; no model request"]
fn registered_controller_absence_refuses_new_authority() {
    run_loss(Loss::ControllerRefusal);
}

#[test]
#[ignore = "requires idle local k3d, imported pins, public CLI and selected signed-in Codex authentication"]
fn registered_model_control_continues_during_hub_loss() {
    run_loss(Loss::Hub);
}

#[test]
#[ignore = "requires idle local k3d, imported pins, public CLI and selected signed-in Codex authentication"]
fn registered_model_control_continues_during_api_observation_loss() {
    run_loss(Loss::Api);
}

#[test]
#[ignore = "requires idle local k3d, imported pins, public CLI and selected signed-in Codex authentication"]
fn registered_model_control_continues_during_engine_observation_loss() {
    run_loss(Loss::Engine);
}

#[derive(Clone, Copy, PartialEq)]
enum Loss {
    Controller,
    ControllerRefusal,
    Hub,
    Api,
    Engine,
}

fn run_loss(loss: Loss) {
    let store = OperationsStore::for_current_user().unwrap();
    let name = Id::new(match loss {
        Loss::Controller => "wp026-controller-loss",
        Loss::ControllerRefusal => "wp026-controller-refusal",
        Loss::Hub => "wp026-hub-loss",
        Loss::Api => "wp026-api-loss",
        Loss::Engine => "wp026-engine-loss",
    })
    .unwrap();
    let project = Id::new(format!("{name}-selection")).unwrap();
    assert!(load(&store, &name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
    assert!(store.read_project_runtime(&project).unwrap().is_none());
    let original_inventory = inventory(None);
    let mut installed = None;
    let mut connection = None;
    let mut partition = None;
    let mut engine_fault = None;
    let cause = match loss {
        Loss::Controller | Loss::ControllerRefusal | Loss::Hub => None,
        Loss::Api => Some(ObservationLoss::ApiUnavailable),
        Loss::Engine => Some(ObservationLoss::EngineUnavailable),
    };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        installed = Some(installed_fixture(name.as_str(), loss == Loss::Hub));
        let fixture = installed.as_ref().unwrap();
        let binding = fixture.runtime.bind_project(project.clone());
        store.write_project_runtime(&binding).unwrap();
        let prepared = register_model_project(fixture, &project, "default-deny", None);
        let cli = setting("SPACESUIT_K8S_TEST_CLI");
        #[cfg(windows)]
        let launch_observation = (
            jiff::Timestamp::now().to_string(),
            kubectl(&[
                "get",
                "pod",
                "controller-0",
                "-n",
                fixture.deployment.system_namespace.name.as_str(),
            ]),
        );
        let launched = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            command(
                &cli,
                &[
                    "launch",
                    "--registered-project",
                    project.as_str(),
                    "--format",
                    "json",
                ],
                true,
            );
        }));
        if let Err(failure) = launched {
            #[cfg(windows)]
            crate::installation::live_tests::performance::architecture::failed_launch(
                fixture,
                &project,
                &launch_observation.0,
                &launch_observation.1,
                true,
            );
            std::panic::resume_unwind(failure);
        }
        exec(
            &project,
            &[
                "sh",
                "-c",
                "set -eu; printf '%s\\n' 'printf \"%s\\n\" \"${1:-0}\"' > /workspace/total.sh; printf '%s' \"$1\" > /workspace/test_total.sh; git -C /workspace add total.sh test_total.sh; git -C /workspace -c user.name=Fixture -c user.email=fixture@example.invalid commit -qm fixture",
                "fixture",
                TESTS,
            ],
            true,
        );
        let expected_tests = format!(
            "{}  /workspace/test_total.sh\n",
            &Digest::of_text(TESTS).as_str()[7..]
        )
        .into_bytes();
        assert!(exec(&project, &["sha256sum", "/workspace/test_total.sh"], true) == expected_tests);
        exec(&project, &["sh", "/workspace/test_total.sh"], false);
        let thread = if loss == Loss::ControllerRefusal {
            exec(
                &project,
                &[
                    "sh",
                    "-c",
                    "printf '%s\\n' 'sum=0; for n; do sum=$((sum + n)); done; printf \"%s\\n\" \"$sum\"' > /workspace/total.sh",
                ],
                true,
            );
            String::new()
        } else {
            model_command(
                &project,
                None,
                "Fix total.sh to print the sum of all integer arguments, or zero with no arguments. Keep it a minimal portable shell script. Do not edit test_total.sh. Run sh test_total.sh.",
            )
        };
        exec(&project, &["sh", "/workspace/test_total.sh"], true);
        assert!(
            exec(&project, &["sha256sum", "/workspace/test_total.sh"], true) == expected_tests,
            "initial model changed immutable tests"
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
        let admitted = || {
            let ControllerAdminResponse::Inventory { environments, .. } = administration
                .controller_admin(&ControllerAdminRequest::Inventory)
                .unwrap()
            else {
                panic!("Controller inventory unavailable")
            };
            let environment = environments
                .iter()
                .find(|item| item.environment.environment_id == environment)
                .unwrap();
            json!({"plan":environment.plan_fingerprint,"authentication":environment.authentication_source_version,
                "environment":environment.environment.environment_id,"generation":environment.environment.environment_generation})
        };
        let admitted_before = admitted();
        connection = Some(update::connection(&administration, &project, &environment));
        let current = connection.as_ref().unwrap();
        let mut provider =
            KubernetesRuntimeProvider::new(fixture.client.clone(), fixture.deployment.clone())
                .unwrap();
        let before = identity(&mut provider, current);
        let admission_before = cause.as_ref().map(|_| {
            let before = api::inspect(&administration, &project, &environment);
            assert!(
                before.observation == AdmissionObservation::Healthy,
                "observation loss requires healthy initial admission"
            );
            before
        });
        let authority = api::requests(fixture, &administration, &prepared, &project, &environment);
        let absent_requests = matches!(loss, Loss::Controller | Loss::ControllerRefusal)
            .then(|| api::controller_absence_requests(fixture, &prepared, &authority));
        let configuration_path = format!(
            "/home/{}/.codex/config.toml",
            current.resources.runtime_user()
        );
        let configuration_before = witness(
            fixture,
            current,
            &format!("sha256sum '{configuration_path}'"),
        );
        let authentication = || {
            let path = prepared.authentication.as_ref().unwrap().target_path();
            witness(
                fixture,
                current,
                &format!("sha256sum -- '{}'", path.replace('\'', "'\\''")),
            )
        };
        let authentication_before = Some(authentication());
        let claims_before = claims(&fixture.deployment);
        let objects_before = inventory(Some(fixture.deployment.workload_namespace.name.as_str()));
        let verify = |extra: &str| {
            let output = witness(
                fixture,
                current,
                &format!(
                    "set -eu; cd /workspace; sh test_total.sh; {extra}; sha256sum /workspace/total.sh"
                ),
            );
            assert!(
                witness(fixture, current, "sha256sum /workspace/test_total.sh") == expected_tests,
                "immutable tests changed"
            );
            output
        };
        let first = verify(":");
        let controller_uid = kubectl(&[
            "get",
            "statefulset",
            "controller",
            "-n",
            fixture.deployment.system_namespace.name.as_str(),
        ])["metadata"]["uid"]
            .clone();
        if loss == Loss::ControllerRefusal {
            // Close only the added authority-refusal delta; the model selector
            // retains the separate real same-thread control proof.
            witness(
                fixture,
                current,
                r#"set -eu
test ! -e /workspace/authority-progress
test ! -e /workspace/authority-release
test ! -e /workspace/authority-finished
(set -eu; i=0; while test "$i" -lt 90 && test ! -e /workspace/authority-release; do
    sh /workspace/test_total.sh
    i=$((i + 1)); printf '%s\n' "$i" > /workspace/authority-progress
    sleep 1
done
test -e /workspace/authority-release
touch /workspace/authority-finished) </dev/null >/dev/null 2>&1 &
"#,
            );
            let progress = witness(
                fixture,
                current,
                "set -eu; for i in $(seq 1 50); do if test -s /workspace/authority-progress; then cat /workspace/authority-progress; exit 0; fi; sleep 0.1; done; exit 1",
            );
            let progress: u64 = std::str::from_utf8(&progress)
                .unwrap()
                .trim()
                .parse()
                .unwrap();
            fixture.client.stop_controller(&fixture.deployment).unwrap();
            controller_absent(fixture, &controller_uid);
            api::deny_without_controller(fixture, absent_requests.as_ref().unwrap());
            witness(
                fixture,
                current,
                &format!(
                    "set -eu; for i in $(seq 1 50); do if test \"$(cat /workspace/authority-progress)\" -gt {progress}; then sh /workspace/test_total.sh; test ! -e /workspace/authority-finished; exit 0; fi; sleep 0.1; done; exit 1"
                ),
            );
            controller_absent(fixture, &controller_uid);
            assert!(
                inventory(Some(fixture.deployment.workload_namespace.name.as_str()))
                    == objects_before
                    && claims(&fixture.deployment) == claims_before
                    && identity(&mut provider, current) == before
                    && authentication() == *authentication_before.as_ref().unwrap()
                    && witness(
                        fixture,
                        current,
                        &format!("sha256sum '{configuration_path}'")
                    ) == configuration_before,
                "absent Controller changed resources or admitted authority"
            );
            witness(
                fixture,
                current,
                "set -eu; touch /workspace/authority-release; for i in $(seq 1 50); do test ! -e /workspace/authority-finished || exit 0; sleep 0.1; done; exit 1",
            );
            fixture
                .client
                .start_controller(&fixture.deployment)
                .unwrap();
            wait_ready(&fixture.client, &fixture.deployment).unwrap();
            let restored = update::connection(&administration, &project, &environment);
            assert!(
                identity(&mut provider, &restored) == before
                    && admitted() == admitted_before
                    && claims(&fixture.deployment) == claims_before
                    && inventory(Some(fixture.deployment.workload_namespace.name.as_str()))
                        == objects_before
                    && authentication() == *authentication_before.as_ref().unwrap()
                    && witness(
                        fixture,
                        current,
                        &format!("sha256sum '{configuration_path}'")
                    ) == configuration_before,
                "Controller restoration changed retained authority or resources"
            );
            assert_eq!(verify(":"), first);
            assert_eq!(store.read_project_runtime(&project).unwrap(), Some(binding));
            return;
        }
        let hub = (loss == Loss::Hub).then(|| {
            let controller = fixture
                .client
                .select_pod(
                    &fixture.deployment,
                    &fixture.deployment.system_namespace,
                    &ObjectName::new("controller-0").unwrap(),
                    &ObjectName::new("controller").unwrap(),
                )
                .unwrap();
            let selected = fixture
                .client
                .select_pod(
                    &fixture.deployment,
                    &fixture.deployment.system_namespace,
                    &ObjectName::new("hub-0").unwrap(),
                    &ObjectName::new("hub").unwrap(),
                )
                .unwrap();
            let workload = kubectl(&[
                "get",
                "statefulset",
                "hub",
                "-n",
                fixture.deployment.system_namespace.name.as_str(),
            ]);
            assert!(fixture.client.hub_ingress(&fixture.deployment).is_ok());
            (controller, selected, workload["metadata"]["uid"].clone())
        });
        let tunnel = crate::RemoteTunnel::start(
            provider.clone(),
            current.resources.clone(),
            current.process.clone(),
            std::env::current_dir().unwrap(),
        )
        .unwrap();
        let mut client = Client::connect(&tunnel, &thread);
        client.resume(&thread);
        let mut expected_turns = client.turns(&thread);
        match loss {
            Loss::Controller => fixture.client.stop_controller(&fixture.deployment).unwrap(),
            Loss::ControllerRefusal => unreachable!(),
            Loss::Hub => {
                fixture
                    .client
                    .set_hub_running(&fixture.deployment, false)
                    .unwrap();
                let deadline = Instant::now() + Duration::from_secs(90);
                loop {
                    let pod = held_kube(
                        &[
                            "get",
                            "pod",
                            "hub-0",
                            "-n",
                            fixture.deployment.system_namespace.name.as_str(),
                            "--ignore-not-found",
                        ],
                        Some(deadline),
                    );
                    if pod.is_null() {
                        break;
                    }
                    assert_eq!(pod["metadata"]["uid"], hub.as_ref().unwrap().1.uid.as_str());
                    assert!(
                        Instant::now() < deadline,
                        "Hub stop did not confirm absence"
                    );
                    std::thread::sleep(Duration::from_millis(250));
                }
            }
            Loss::Api => {
                partition = Some(api::Partition::prepare(fixture));
                partition.as_ref().unwrap().block(fixture);
            }
            Loss::Engine => {
                engine_fault = Some(engine::RoleFault::prepare(fixture, current));
                engine_fault.as_ref().unwrap().block(fixture);
            }
        }
        let loss_anchor = admission_before.as_ref().map(|before| {
            api::degraded(
                &administration,
                &project,
                &environment,
                before,
                cause.unwrap(),
            )
        });
        let check_loss = || match loss {
            Loss::Controller => controller_absent(fixture, &controller_uid),
            Loss::ControllerRefusal => unreachable!(),
            Loss::Hub => {
                let (controller, _, uid) = hub.as_ref().unwrap();
                hub_absent(fixture, uid);
                fixture
                    .client
                    .check_pod(&fixture.deployment, controller)
                    .unwrap();
                assert_eq!(
                    admitted(),
                    admitted_before,
                    "Hub loss changed admitted authority"
                );
            }
            Loss::Api | Loss::Engine => {
                api::degraded(
                    &administration,
                    &project,
                    &environment,
                    loss_anchor.as_ref().unwrap(),
                    cause.unwrap(),
                );
                if let Some(partition) = &partition {
                    partition.check(fixture);
                }
                if let Some(fault) = &engine_fault {
                    fault.check(fixture);
                }
                assert!(
                    admitted() == admitted_before
                        && authentication() == *authentication_before.as_ref().unwrap(),
                    "observation loss changed admitted authority"
                );
            }
        };
        check_loss();
        let authority_attempt =
            cause.map(|cause| api::deny_authority(&administration, &authority, cause));
        if cause.is_some() {
            check_loss();
            api::public_status(
                &project,
                &environment,
                admission_before.as_ref().unwrap(),
                cause,
            );
            assert!(
                inventory(Some(fixture.deployment.workload_namespace.name.as_str()))
                    == objects_before
                    && claims(&fixture.deployment) == claims_before
                    && identity(&mut provider, current) == before,
                "observation loss or authority request changed admitted resources"
            );
        }
        let turn = client.turn(&thread, "First run a shell command that creates /workspace/control-busy and waits up to 180 seconds for /workspace/control-release. Keep that shell command in the foreground until the marker exists. Then add optional environment variable TOTAL_START to total.sh, defaulting to zero, added to its sum. Keep test_total.sh unchanged and run it. Wait for my steering before choosing any additional behavior.");
        witness(
            fixture,
            current,
            "set -eu; for i in $(seq 1 90); do test ! -f /workspace/control-busy || exit 0; sleep 1; done; exit 1",
        );
        let active = client.request(
            "thread/read",
            json!({"threadId":thread,"includeTurns":false}),
        );
        assert!(
            active["thread"]["status"]["type"] == "active",
            "turn was not busy before steering"
        );
        if let Some(requests) = &absent_requests {
            check_loss();
            api::deny_without_controller(fixture, requests);
            check_loss();
            assert!(
                inventory(Some(fixture.deployment.workload_namespace.name.as_str()))
                    == objects_before
                    && claims(&fixture.deployment) == claims_before
                    && identity(&mut provider, current) == before
                    && witness(
                        fixture,
                        current,
                        &format!("sha256sum '{configuration_path}'")
                    ) == configuration_before,
                "authority changed while the Controller was absent and work was active"
            );
        }
        let steered = client.request("turn/steer", json!({"threadId":thread,"expectedTurnId":turn,"input":[{"type":"text","text":"Also add TOTAL_FACTOR, defaulting to one: print TOTAL_START plus TOTAL_FACTOR times the sum of arguments. Keep test_total.sh unchanged. Verify TOTAL_START=7 TOTAL_FACTOR=2 sh total.sh 2 3 prints 17."}]}));
        assert!(steered["turnId"] == turn, "steer targeted another turn");
        witness(fixture, current, "touch /workspace/control-release");
        eprintln!("control-loss check: completing the steered edit");
        client.finish(&turn, "completed");
        let positive = "test \"$(TOTAL_START=7 TOTAL_FACTOR=2 sh total.sh 2 3)\" = 17; test \"$(TOTAL_START=4 TOTAL_FACTOR=3 sh total.sh)\" = 4";
        let second = verify(positive);
        assert!(second != first, "no second useful edit");
        check_loss();
        assert!(
            identity(&mut provider, current) == before,
            "admitted identity changed during useful work"
        );
        let interrupted = client.turn(&thread, "Run a shell command creating /workspace/interrupt-busy and waiting up to 180 seconds for /workspace/interrupt-release. Use exec_command with yield_time_ms 30000, or an equivalent synchronous shell call with a 300000 ms timeout. Do not background the command or yield it early. Do not change any other files or end the turn while the command is waiting.");
        witness(
            fixture,
            current,
            "set -eu; for i in $(seq 1 90); do test ! -f /workspace/interrupt-busy || exit 0; sleep 1; done; exit 1",
        );
        let active = client.request(
            "thread/read",
            json!({"threadId":thread,"includeTurns":false}),
        );
        assert_eq!(
            active["thread"]["status"]["type"], "active",
            "interruption fixture ended before the control action"
        );
        eprintln!("control-loss check: interrupting an independently observed active turn");
        client.request(
            "turn/interrupt",
            json!({"threadId":thread,"turnId":interrupted}),
        );
        client.finish(&interrupted, "interrupted");
        // Upstream turn interruption need not cancel a detached shell.
        witness(fixture, current, "touch /workspace/interrupt-release");
        expected_turns.extend([
            json!([turn, "completed"]),
            json!([interrupted, "interrupted"]),
        ]);
        assert!(
            client.turns(&thread) == expected_turns,
            "unexpected or replayed turn"
        );
        client.socket.close(None).unwrap();
        let read_bytes = client.bytes;
        drop(client);
        let mut resumed = Client::connect(&tunnel, &thread);
        resumed.bytes += read_bytes;
        resumed.resume(&thread);
        assert!(
            resumed.turns(&thread) == expected_turns,
            "reconnect replayed or changed a turn"
        );
        let final_turn = resumed.turn(&thread, "Extend total.sh with optional TOTAL_NEGATE: when exactly 1, negate the final result including TOTAL_START. Otherwise preserve current behavior. Keep test_total.sh unchanged. Run its tests and verify TOTAL_START=7 TOTAL_FACTOR=2 TOTAL_NEGATE=1 sh total.sh 2 3 prints -17.");
        eprintln!("control-loss check: completing the reconnect edit");
        resumed.finish(&final_turn, "completed");
        let third = verify(&format!(
            "{positive}; test \"$(TOTAL_START=7 TOTAL_FACTOR=2 TOTAL_NEGATE=1 sh total.sh 2 3)\" = -17; test \"$(TOTAL_START=4 TOTAL_FACTOR=3 TOTAL_NEGATE=1 sh total.sh)\" = -4"
        ));
        assert!(third != second, "reconnected model made no useful edit");
        expected_turns.push(json!([final_turn, "completed"]));
        assert!(
            resumed.turns(&thread) == expected_turns,
            "post-reconnect work replayed or changed a turn"
        );
        check_loss();
        assert!(
            inventory(Some(fixture.deployment.workload_namespace.name.as_str())) == objects_before
                && claims(&fixture.deployment) == claims_before,
            "observation-loss continuation changed owned resources"
        );
        assert!(
            identity(&mut provider, current) == before,
            "reconnect changed admitted identity"
        );
        resumed.socket.close(None).unwrap();
        drop(resumed);
        drop(tunnel);
        if let Some(partition) = &partition {
            partition.restore(fixture);
        }
        if let Some(fault) = &engine_fault {
            fault.restore(fixture);
        }
        if loss == Loss::Hub {
            fixture
                .client
                .set_hub_running(&fixture.deployment, true)
                .unwrap();
        }
        fixture
            .client
            .start_controller(&fixture.deployment)
            .unwrap();
        wait_ready(&fixture.client, &fixture.deployment).unwrap();
        if let Some((controller, old_hub, uid)) = &hub {
            fixture
                .client
                .check_pod(&fixture.deployment, controller)
                .unwrap();
            let next = fixture
                .client
                .select_pod(
                    &fixture.deployment,
                    &fixture.deployment.system_namespace,
                    &ObjectName::new("hub-0").unwrap(),
                    &ObjectName::new("hub").unwrap(),
                )
                .unwrap();
            assert_ne!(next.uid, old_hub.uid);
            assert_eq!(
                kubectl(&[
                    "get",
                    "statefulset",
                    "hub",
                    "-n",
                    fixture.deployment.system_namespace.name.as_str()
                ])["metadata"]["uid"],
                *uid
            );
            assert!(
                fixture
                    .client
                    .hub_ingress(&fixture.deployment)
                    .unwrap()
                    .iter()
                    .all(|route| route.provider_handle.as_str() == next.uid.as_str())
            );
            let reply = fixture
                .client
                .exchange_hub_admin(
                    &fixture.deployment,
                    "status",
                    zeroize::Zeroizing::default(),
                    CancellationToken::default(),
                )
                .unwrap();
            assert_eq!(reply.exit_code, Some(0));
            let status: spacesuit_radio::HubAdminResponse =
                serde_json::from_slice(&reply.stdout).unwrap();
            assert!(status.ok, "Radio administration did not recover");
        }
        if let Some(anchor) = &loss_anchor {
            api::wait_for_observation(
                &administration,
                &project,
                &environment,
                anchor,
                AdmissionObservation::Healthy,
            );
        }
        let restored = update::connection(&administration, &project, &environment);
        if let Some(before_admission) = &admission_before {
            if let Some(partition) = &partition {
                partition.controller_unchanged(fixture);
            }
            if let Some(fault) = &engine_fault {
                fault.unchanged(fixture);
            }
            let admission = api::inspect(&administration, &project, &environment);
            assert!(
                admission.observation == AdmissionObservation::Healthy
                    && admission.binding == before_admission.binding
                    && admission.context == before_admission.context,
                "restoration did not verify the original admission"
            );
            api::public_status(&project, &environment, &admission, None);
            api::unchanged_attempt(
                &administration,
                &authority.0,
                authority_attempt.as_ref().unwrap(),
            );
            assert!(
                authentication() == *authentication_before.as_ref().unwrap(),
                "restoration or cached request changed delivered credentials"
            );
        }
        {
            let tunnel = crate::RemoteTunnel::start(
                provider.clone(),
                restored.resources.clone(),
                restored.process.clone(),
                std::env::current_dir().unwrap(),
            )
            .unwrap();
            let mut recovered = Client::connect(&tunnel, &thread);
            recovered.resume(&thread);
            assert!(
                recovered.turns(&thread) == expected_turns,
                "restoration replayed a turn"
            );
            recovered.socket.close(None).unwrap();
        }
        assert!(
            identity(&mut provider, &restored) == before
                && admitted() == admitted_before
                && claims(&fixture.deployment) == claims_before
                && inventory(Some(fixture.deployment.workload_namespace.name.as_str()))
                    == objects_before
                && witness(
                    fixture,
                    current,
                    &format!("sha256sum '{configuration_path}'")
                ) == configuration_before,
            "restoration changed admitted identity, authority or claims"
        );
        assert!(store.read_project_runtime(&project).unwrap() == Some(binding));
        assert!(verify(positive) == third);
        // Native exec activates an environment. API loss deliberately retains
        // another session's uncertain launch until cleanup; recovery above uses
        // the original admitted connection and independently verifies its work.
        if loss != Loss::Api {
            exec(&project, &["sh", "/workspace/test_total.sh"], true);
        }
    }));
    // All sockets/tunnel workers unwind before fault restoration. A failed
    // restoration retains its installation and tools for recovery.
    let release = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if let (Some(fixture), Some(current)) = (&installed, &connection) {
            witness(
                fixture,
                current,
                "set -eu; touch /workspace/control-release /workspace/interrupt-release /workspace/authority-release; if test -e /workspace/authority-progress; then for i in $(seq 1 50); do test ! -e /workspace/authority-finished || exit 0; sleep 0.1; done; exit 1; fi",
            );
        }
    }));
    let partition_restored = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if let (Some(partition), Some(fixture)) = (&partition, &installed) {
            partition.restore(fixture);
        }
    }));
    if partition_restored.is_err() {
        partition.as_ref().unwrap().report_cleanup_failure();
    }
    let engine_restored = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if let (Some(fault), Some(fixture)) = (&engine_fault, &installed) {
            fault.restore(fixture);
        }
    }));
    if engine_restored.is_err() {
        engine_fault
            .as_ref()
            .unwrap()
            .report_cleanup_failure(installed.as_ref().unwrap());
    }
    let restored = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if let Some(fixture) = &installed {
            if loss == Loss::Hub {
                fixture
                    .client
                    .set_hub_running(&fixture.deployment, true)
                    .unwrap();
            }
            fixture
                .client
                .start_controller(&fixture.deployment)
                .unwrap();
            wait_ready(&fixture.client, &fixture.deployment).unwrap();
        }
    }));
    assert!(
        restored.is_ok(),
        "Controller or Hub restoration failed; installation retained for recovery"
    );
    let removed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if load(&store, &name).unwrap().is_some() {
            assert!(remove_command(&name, &["--yes"])["complete"] == true);
        }
    }));
    assert!(
        inventory(None) == original_inventory,
        "original Node, namespace or PV inventory changed"
    );
    assert!(load(&store, &name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
    assert!(store.read_project_runtime(&project).unwrap().is_none());
    assert_profiles_removed(&original_inventory);
    assert!(
        removed.is_ok() && release.is_ok() && restored.is_ok(),
        "observation-loss cleanup failed"
    );
    if let Err(failure) = result {
        std::panic::resume_unwind(failure);
    }
    if loss == Loss::ControllerRefusal {
        eprintln!(
            "{name}: four Controller-absent authority requests refused while deterministic durable work continued; boot, config, authentication, inventory and claims preserved; restore and public uninstall passed"
        );
    } else {
        eprintln!(
            "{name}: real edits, steering, interrupt and retained authenticated reconnect preserved the admitted boot; immutable independent tests passed during loss; public uninstall and exact cleanup passed"
        );
    }
}
