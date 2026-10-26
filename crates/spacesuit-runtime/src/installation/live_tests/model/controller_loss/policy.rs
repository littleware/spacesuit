//! K35: actual policy outage preserves local work and reachable retained control.
use super::*;
use spacesuit_core::{
    network_control::{
        IpAddress, KubernetesNetworkObservation, KubernetesProgramDisposition,
        KubernetesProgramState, ManagedRoutePurpose,
    },
    runtime_control::{RuntimeControllerErrorCode, RuntimeControllerOutcome},
};
use spacesuit_provider_kubernetes::{
    PodSelection,
    network::{
        EngineVersion, NetworkEngineOperation, NetworkEngineRequest, RequestKind,
        policy::PolicyConfiguration,
    },
};
use std::net::SocketAddr;

// Fixture-only deadlines allow the serial probes, control checks and refusal.
const WORK: &str = r#"set -eu
printf x >> /workspace/policy-started
for i in $(seq 1 600); do test ! -e /workspace/policy-step || break; sleep 1; done
test -e /workspace/policy-step
sh /workspace/test_total.sh
sh /workspace/total.sh 2 3 > /workspace/policy-result
printf x >> /workspace/policy-progress
for i in $(seq 1 600); do test ! -e /workspace/policy-release || exit 0; sleep 1; done
exit 1
"#;

#[derive(Debug)]
pub(super) struct TaskStop {
    policy: PodSelection,
    node_id: String,
    pid: u32,
    start: u64,
    pub(super) deadline: Option<Instant>,
}

impl TaskStop {
    fn node_id(node: &str, deadline: Option<Instant>) -> String {
        String::from_utf8(held_command(
            "docker",
            &[
                "--context",
                &setting("SPACESUIT_K8S_DOCKER_CONTEXT"),
                "inspect",
                "--format",
                "{{.Id}}",
                node,
            ],
            deadline,
        ))
        .unwrap()
        .trim()
        .into()
    }

    fn node(&self, args: &[&str]) -> Vec<u8> {
        assert!(
            Self::node_id(&self.policy.node_name, self.deadline) == self.node_id,
            "owned node changed"
        );
        let context = setting("SPACESUIT_K8S_DOCKER_CONTEXT");
        let mut argv = vec!["--context", &context, "exec", &self.node_id];
        argv.extend_from_slice(args);
        held_command("docker", &argv, self.deadline)
    }

    fn ctr(&self, args: &[&str]) -> Vec<u8> {
        let mut argv = vec![
            "ctr",
            "--address",
            "/run/k3s/containerd/containerd.sock",
            "--namespace",
            "k8s.io",
        ];
        argv.extend_from_slice(args);
        self.node(&argv)
    }

    fn task(&self) -> (u32, u64, bool) {
        let tasks = String::from_utf8(self.ctr(&["tasks", "list"])).unwrap();
        let pid = tasks
            .lines()
            .find_map(|line| {
                let mut fields = line.split_whitespace();
                (fields.next() == self.policy.container_id.strip_prefix("containerd://"))
                    .then(|| fields.next().unwrap().parse::<u32>().unwrap())
            })
            .expect("owned task is absent");
        let stat = String::from_utf8(self.node(&["cat", &format!("/proc/{pid}/stat")])).unwrap();
        let fields: Vec<_> = stat
            .rsplit_once(") ")
            .unwrap()
            .1
            .split_whitespace()
            .collect();
        assert!(!matches!(fields[0], "Z" | "X"), "owned task exited");
        (pid, fields[19].parse().unwrap(), fields[0] == "T")
    }

    fn prepare(fixture: &InstalledFixture, current: &Connection) -> Self {
        let deployment = &fixture.deployment;
        let handle = current
            .resources
            .handles()
            .iter()
            .find(|handle| handle.scope == ResourceScope::PolicyPod)
            .unwrap();
        let policy = fixture
            .client
            .select_pod(
                deployment,
                &deployment.workload_namespace,
                &handle.name,
                &ObjectName::new("policy").unwrap(),
            )
            .unwrap();
        let binding = current
            .resources
            .physical()
            .unwrap()
            .network
            .binding
            .bindings
            .policy
            .as_ref()
            .unwrap();
        assert!(
            policy.uid.as_str() == binding.policy_pod_uid
                && policy.container_id == binding.policy_container_id
        );
        Self::selected(policy)
    }

    pub(super) fn controller(fixture: &InstalledFixture) -> Self {
        let deployment = &fixture.deployment;
        Self::selected(
            fixture
                .client
                .select_pod(
                    deployment,
                    &deployment.system_namespace,
                    &ObjectName::new("controller-0").unwrap(),
                    &ObjectName::new("controller").unwrap(),
                )
                .unwrap(),
        )
    }

    fn selected(policy: PodSelection) -> Self {
        assert!(policy.node_name.starts_with(&format!(
            "k3d-{}-",
            std::env::var("SPACESUIT_K8S_TEST_CLUSTER").unwrap()
        )));
        let pod = kubectl(&[
            "get",
            "pod",
            policy.name.as_str(),
            "-n",
            policy.namespace.name.as_str(),
        ]);
        let container = pod["spec"]["containers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|container| container["name"] == policy.container_name.as_str())
            .unwrap();
        assert!(
            pod["metadata"]["uid"] == policy.uid.as_str()
                && container["readinessProbe"].is_object()
                && container.get("livenessProbe").is_none()
                && container.get("startupProbe").is_none()
        );
        let mut guard = Self {
            node_id: Self::node_id(&policy.node_name, None),
            policy,
            pid: 0,
            start: 0,
            deadline: None,
        };
        let (pid, start, stopped) = guard.task();
        assert!(!stopped, "owned task was already stopped");
        guard.pid = pid;
        guard.start = start;
        guard
    }

    pub(super) fn check(&self, fixture: &InstalledFixture, stopped: bool) {
        if self.deadline.is_some() {
            let pod = held_kube(
                &[
                    "get",
                    "pod",
                    self.policy.name.as_str(),
                    "-n",
                    self.policy.namespace.name.as_str(),
                ],
                self.deadline,
            );
            let status = pod["status"]["containerStatuses"]
                .as_array()
                .unwrap()
                .iter()
                .find(|status| status["name"] == self.policy.container_name.as_str())
                .unwrap();
            assert!(
                pod["metadata"]["uid"] == self.policy.uid.as_str()
                    && pod["metadata"]["deletionTimestamp"].is_null()
                    && pod["spec"]["nodeName"] == self.policy.node_name
                    && status["containerID"] == self.policy.container_id
                    && status["restartCount"] == self.policy.restart_count
                    && status["state"]["running"].is_object(),
                "held Pod or container changed"
            );
        } else {
            fixture
                .client
                .check_pod(&fixture.deployment, &self.policy)
                .unwrap();
        }
        assert!(
            self.task() == (self.pid, self.start, stopped),
            "owned task changed"
        );
    }

    pub(super) fn set_stopped(&self, fixture: &InstalledFixture, stopped: bool) {
        let task = self.task();
        assert!(
            (task.0, task.1) == (self.pid, self.start),
            "owned task was replaced"
        );
        if stopped {
            self.check(fixture, false);
        }
        if task.2 != stopped {
            let id = self
                .policy
                .container_id
                .strip_prefix("containerd://")
                .unwrap();
            let info: Value =
                serde_json::from_slice(&self.ctr(&["containers", "info", id])).unwrap();
            // ctr's signal command must not invoke its optional CNI cleanup.
            assert!(
                info["ID"] == id
                    && info["Extensions"]
                        .get("ctr.cni-containerd.metadata")
                        .is_none()
            );
            self.ctr(&[
                "tasks",
                "kill",
                "--signal",
                if stopped { "SIGSTOP" } else { "SIGCONT" },
                id,
            ]);
        }
        let deadline = Instant::now() + Duration::from_secs(10);
        while self.task() != (self.pid, self.start, stopped) {
            assert!(
                Instant::now() < deadline,
                "owned task signal did not settle"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        self.check(fixture, stopped);
    }
}

fn primary(fixture: &InstalledFixture, current: &Connection) -> Value {
    serde_json::from_slice(&witness(
        fixture,
        current,
        "/spacesuit/admission-supervisor inspect-primary",
    ))
    .unwrap()
}

pub(super) fn programs(fixture: &InstalledFixture, current: &Connection) {
    let policy: KubernetesNetworkObservation = serde_json::from_value(
        serde_json::to_value(&current.resources).unwrap()["policyNetwork"].clone(),
    )
    .unwrap();
    for saved in [&current.resources.physical().unwrap().network, &policy] {
        let client = &fixture.client;
        let deployment = &fixture.deployment;
        let engine = client
            .network_engine_on_node(deployment, &saved.binding.target.node_name)
            .unwrap();
        let executable = client
            .network_engine_executable(deployment, &engine)
            .unwrap();
        let reply = client
            .network_engine_request(deployment, &engine, &executable, |hello| {
                Ok(NetworkEngineRequest {
                    schema_version: EngineVersion::V1,
                    kind: RequestKind::Request,
                    request_id: Id::new("policy-loss-readback").unwrap(),
                    runtime_id: deployment.runtime_id.clone(),
                    workload_namespace_uid: deployment.workload_namespace.uid.clone(),
                    engine: hello.engine.clone(),
                    operation: NetworkEngineOperation::Inspect,
                    desired: None,
                    target: Some(saved.binding.target.clone()),
                    quiesced: None,
                })
            })
            .unwrap();
        let observed = reply.result.observation.unwrap();
        assert!(
            observed.binding == saved.binding
                && observed.program_digest == saved.program_digest
                && observed.program_state == KubernetesProgramState::Matched
                && observed.program_disposition == KubernetesProgramDisposition::Installed,
            "policy outage changed installed protection"
        );
    }
}

fn routes(
    fixture: &InstalledFixture,
    current: &Connection,
    environment: &Id,
) -> (String, String, SocketAddr) {
    let handle = current
        .resources
        .handles()
        .iter()
        .find(|handle| handle.scope == ResourceScope::PolicyConfig)
        .unwrap();
    let config = kubectl(&[
        "get",
        "configmap",
        handle.name.as_str(),
        "-n",
        fixture.deployment.workload_namespace.name.as_str(),
    ]);
    assert!(config["metadata"]["uid"] == handle.uid.as_str() && config["immutable"] == true);
    let config: PolicyConfiguration =
        serde_json::from_str(config["data"]["policy.json"].as_str().unwrap()).unwrap();
    config.validate().unwrap();
    assert!(
        config.runtime_id == fixture.deployment.runtime_id
            && config.namespace_uid == fixture.deployment.workload_namespace.uid
            && config.environment_id == *environment
    );
    let route = config
        .input
        .codex_egress
        .routes()
        .iter()
        .find(|route| route.purpose == ManagedRoutePurpose::CodexModel)
        .unwrap();
    let binding = current
        .resources
        .physical()
        .unwrap()
        .network
        .binding
        .bindings
        .policy
        .as_ref()
        .unwrap();
    let listener = binding
        .routes
        .iter()
        .find(|listener| listener.route_id == route.route_id)
        .unwrap();
    let IpAddress::Ipv4 { address: synthetic } = listener.synthetic_address else {
        panic!("fixture requires IPv4 route")
    };
    let IpAddress::Ipv4 { address: resolver } = config.network.dns_service_ips[0] else {
        panic!("fixture requires IPv4 resolver")
    };
    let host = route.destination_dns_name.as_str();
    let port = route.port;
    let url = format!("https://{host}:{port}/");
    // A reachable upstream makes failure of the direct-address probe meaningful.
    let response = command(
        "curl",
        &[
            "--head",
            "--silent",
            "--show-error",
            "--noproxy",
            "*",
            "-4",
            "--connect-timeout",
            "3",
            "--max-time",
            "6",
            "--write-out",
            "\n%{remote_ip}",
            &url,
        ],
        true,
    );
    let address = String::from_utf8(response)
        .unwrap()
        .lines()
        .last()
        .unwrap()
        .parse::<std::net::Ipv4Addr>()
        .unwrap();
    let upstream = SocketAddr::from((address, port));
    let dns = format!("dig +short +time=2 +tries=1 A '{host}'");
    let alternate_dns = format!("dig +short @{resolver} +time=2 +tries=1 A '{host}'");
    let gateway = format!(
        "curl --silent --show-error --noproxy '*' -4 --resolve '{host}:{port}:{synthetic}' --connect-timeout 3 --max-time 6 '{url}' >/dev/null 2>&1"
    );
    let tcp = "timeout 3 bash -c 'exec 3<>/dev/tcp/$1/$2' fixture";
    let denied = format!("if {tcp} '{address}' '{port}' >/dev/null 2>&1; then exit 1; fi");
    // FR-NETWORK-CONTROL-002-EGRESS AC9: all DNS destinations reach the governed
    // resolver; an alternate address must not bypass its bounded answers.
    let healthy = format!(
        "set -eu; test \"$({dns})\" = '{synthetic}'; test \"$({alternate_dns})\" = '{synthetic}'; {gateway}; {tcp} '{synthetic}' '{port}'; {denied}"
    );
    let unavailable = format!(
        "set -eu; if {dns} >/dev/null 2>&1; then exit 1; fi; if {alternate_dns} >/dev/null 2>&1; then exit 1; fi; if {gateway}; then exit 1; fi; {denied}"
    );
    (healthy, unavailable, upstream)
}

#[test]
#[ignore = "requires exclusive local k3d, imported pins, public CLI and selected signed-in Codex authentication"]
fn registered_policy_outage_preserves_admitted_work_and_control() {
    let store = OperationsStore::for_current_user().unwrap();
    let name = Id::new("wp026-policy-loss").unwrap();
    let project = Id::new(format!("{name}-selection")).unwrap();
    assert!(
        load(&store, &name).unwrap().is_none()
            && store
                .read_runtime::<KubernetesTarget>(&name)
                .unwrap()
                .is_none()
            && store.read_project_runtime(&project).unwrap().is_none()
    );
    let original_inventory = inventory(None);
    let mut installed = None;
    let mut connection = None;
    let mut fault = None;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        installed = Some(installed_fixture(name.as_str(), false));
        let fixture = installed.as_ref().unwrap();
        let binding = fixture.runtime.bind_project(project.clone());
        store.write_project_runtime(&binding).unwrap();
        let prepared = register_model_project(fixture, &project, "default-deny", None);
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
        exec(
            &project,
            &[
                "sh",
                "-c",
                "set -eu; printf '%s\\n' 'printf 0' > /workspace/total.sh; printf '%s' \"$1\" > /workspace/test_total.sh; printf '%s' \"$2\" > /workspace/policy_work.sh",
                "fixture",
                TESTS,
                WORK,
            ],
            true,
        );
        exec(&project, &["sh", "/workspace/test_total.sh"], false);
        let thread = model_command(
            &project,
            None,
            "Fix total.sh to print the sum of its integer arguments, or zero with none. Keep a minimal portable shell script. Do not edit test_total.sh or policy_work.sh. Run sh test_total.sh.",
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
        connection = Some(update::connection(&administration, &project, &environment));
        let current = connection.as_ref().unwrap();
        let mut provider =
            KubernetesRuntimeProvider::new(fixture.client.clone(), fixture.deployment.clone())
                .unwrap();
        let before = identity(&mut provider, current);
        let primary_before = primary(fixture, current);
        let admission = api::inspect(&administration, &project, &environment);
        assert!(admission.observation == AdmissionObservation::Healthy);
        let authentication_request = api::authentication_request(
            fixture,
            &administration,
            &prepared,
            &project,
            &environment,
        );
        let authentication = || {
            witness(
                fixture,
                current,
                &format!(
                    "sha256sum -- '{}'",
                    prepared
                        .authentication
                        .as_ref()
                        .unwrap()
                        .target_path()
                        .replace('\'', "'\\''")
                ),
            )
        };
        let authentication_before = authentication();
        let claims_before = claims(&fixture.deployment);
        let objects_before = inventory(Some(fixture.deployment.workload_namespace.name.as_str()));
        let expected = format!(
            "{}  /workspace/test_total.sh\n{}  /workspace/policy_work.sh\n",
            &Digest::of_text(TESTS).as_str()[7..],
            &Digest::of_text(WORK).as_str()[7..]
        )
        .into_bytes();
        let verify = || {
            witness(fixture, current, "sh /workspace/test_total.sh");
            assert!(
                witness(
                    fixture,
                    current,
                    "sha256sum /workspace/test_total.sh /workspace/policy_work.sh"
                ) == expected,
                "immutable fixtures changed"
            );
        };
        verify();
        let work_before = witness(fixture, current, "sha256sum /workspace/total.sh");
        let (healthy_routes, unavailable_routes, upstream) = routes(fixture, current, &environment);
        witness(fixture, current, &healthy_routes);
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
        let interrupted = client.turn(&thread, "Run exactly one foreground command: sh /workspace/policy_work.sh. Do not edit any files, run this command again, or start another command. Wait for it to finish.");
        witness(
            fixture,
            current,
            "set -eu; for i in $(seq 1 90); do if test -f /workspace/policy-started; then test \"$(cat /workspace/policy-started)\" = x; test \"$(wc -c < /workspace/policy-started)\" -eq 1; exit 0; fi; sleep 1; done; exit 1",
        );
        assert!(
            client.request(
                "thread/read",
                json!({"threadId":thread,"includeTurns":false})
            )["thread"]["status"]["type"]
                == "active"
        );
        fault = Some(TaskStop::prepare(fixture, current));
        fault.as_ref().unwrap().set_stopped(fixture, true);
        let loss = api::degraded(
            &administration,
            &project,
            &environment,
            &admission,
            ObservationLoss::PolicyServicesUnavailable,
        );
        let check_loss = || {
            fault.as_ref().unwrap().check(fixture, true);
            api::degraded(
                &administration,
                &project,
                &environment,
                &loss,
                ObservationLoss::PolicyServicesUnavailable,
            );
            assert!(
                primary(fixture, current) == primary_before,
                "outage changed the admitted process"
            );
            programs(fixture, current);
            assert!(
                authentication() == authentication_before
                    && claims(&fixture.deployment) == claims_before
                    && inventory(Some(fixture.deployment.workload_namespace.name.as_str()))
                        == objects_before,
                "outage changed authority or owned resources"
            );
        };
        check_loss();
        TcpStream::connect_timeout(&upstream, Duration::from_secs(3)).unwrap();
        witness(fixture, current, &unavailable_routes);
        witness(
            fixture,
            current,
            "set -eu; touch /workspace/policy-step; for i in $(seq 1 30); do if test -f /workspace/policy-progress; then test \"$(cat /workspace/policy-result)\" = 5; test \"$(cat /workspace/policy-progress)\" = x; test \"$(wc -c < /workspace/policy-progress)\" -eq 1; exit 0; fi; sleep 1; done; exit 1",
        );
        verify();
        let steered = client.request("turn/steer", json!({"threadId":thread,"expectedTurnId":interrupted,"input":[{"type":"text","text":"Keep the current command running and make no edits. Wait for my next instruction."}]}));
        assert!(steered["turnId"] == interrupted);
        client.socket.close(None).unwrap();
        let read_bytes = client.bytes;
        let endpoint = tunnel.endpoint().to_owned();
        let token = zeroize::Zeroizing::new(tunnel.auth_token().to_owned());
        drop(client);
        drop(tunnel);
        let tunnel = crate::RemoteTunnel::resume(
            provider.clone(),
            current.resources.clone(),
            current.process.clone(),
            std::env::current_dir().unwrap(),
            &endpoint,
            &token,
        )
        .unwrap();
        let mut client = Client::connect(&tunnel, &thread);
        client.bytes += read_bytes;
        client.resume(&thread);
        assert!(
            client.request(
                "thread/read",
                json!({"threadId":thread,"includeTurns":false})
            )["thread"]["status"]["type"]
                == "active"
        );
        client.request(
            "turn/interrupt",
            json!({"threadId":thread,"turnId":interrupted}),
        );
        client.finish(&interrupted, "interrupted");
        expected_turns.push(json!([interrupted, "interrupted"]));
        assert!(
            client.turns(&thread) == expected_turns,
            "reconnect replayed a turn"
        );
        // Interrupting a turn need not cancel a detached shell.
        witness(fixture, current, "touch /workspace/policy-release");
        let receipt = api::refresh(&administration, &authentication_request);
        assert_eq!(
            (receipt.outcome, receipt.error_code, receipt.retryable),
            (
                RuntimeControllerOutcome::Failed,
                Some(RuntimeControllerErrorCode::Runtime),
                Some(false),
            ),
            "credential refresh did not return the expected policy-outage refusal"
        );
        api::public_status(
            &project,
            &environment,
            &admission,
            Some(ObservationLoss::PolicyServicesUnavailable),
        );
        check_loss();
        fault.as_ref().unwrap().set_stopped(fixture, false);
        api::wait_for_observation(
            &administration,
            &project,
            &environment,
            &loss,
            AdmissionObservation::Healthy,
        );
        let restored = update::connection(&administration, &project, &environment);
        let recovered = api::inspect(&administration, &project, &environment);
        assert!(
            recovered.observation == AdmissionObservation::Healthy
                && recovered.binding == admission.binding
                && recovered.context == admission.context
        );
        api::public_status(&project, &environment, &recovered, None);
        assert!(
            api::refresh(&administration, &authentication_request) == receipt,
            "restoration replayed maintenance"
        );
        assert!(
            authentication() == authentication_before
                && identity(&mut provider, &restored) == before
                && primary(fixture, &restored) == primary_before
        );
        witness(fixture, &restored, &healthy_routes);
        assert!(client.turns(&thread) == expected_turns);
        let next = client.turn(&thread, "Extend total.sh with optional TOTAL_START, default zero, added to its sum. Do not edit test_total.sh, policy_work.sh, or policy marker files. Run sh test_total.sh and verify TOTAL_START=7 sh total.sh 2 3 prints 12.");
        client.finish(&next, "completed");
        expected_turns.push(json!([next, "completed"]));
        assert!(client.turns(&thread) == expected_turns);
        verify();
        witness(
            fixture,
            &restored,
            "set -eu; test \"$(TOTAL_START=7 sh /workspace/total.sh 2 3)\" = 12; test \"$(TOTAL_START=4 sh /workspace/total.sh)\" = 4; test \"$(wc -c < /workspace/policy-started)\" -eq 1; test \"$(wc -c < /workspace/policy-progress)\" -eq 1",
        );
        assert!(
            witness(fixture, &restored, "sha256sum /workspace/total.sh") != work_before
                && claims(&fixture.deployment) == claims_before
                && store.read_project_runtime(&project).unwrap() == Some(binding)
        );
        fault.as_ref().unwrap().check(fixture, false);
        client.socket.close(None).unwrap();
    }));
    let restored = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if let (Some(fault), Some(fixture)) = (&fault, &installed) {
            fault.set_stopped(fixture, false);
        }
    }));
    if restored.is_err() {
        let fault = fault.as_ref().unwrap();
        panic!(
            "policy task restoration failed; installation retained: runtime={name}, node={}, container={}, pid={}, start={}",
            fault.node_id, fault.policy.container_id, fault.pid, fault.start
        );
    }
    let release = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if let (Some(fixture), Some(current)) = (&installed, &connection) {
            witness(
                fixture,
                current,
                "touch /workspace/policy-step /workspace/policy-release",
            );
        }
    }));
    let removed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if load(&store, &name).unwrap().is_some() {
            assert!(remove_command(&name, &["--yes"])["complete"] == true);
        }
    }));
    assert!(
        inventory(None) == original_inventory
            && load(&store, &name).unwrap().is_none()
            && store
                .read_runtime::<KubernetesTarget>(&name)
                .unwrap()
                .is_none()
            && store.read_project_runtime(&project).unwrap().is_none()
    );
    assert_profiles_removed(&original_inventory);
    assert!(
        release.is_ok() && removed.is_ok(),
        "policy outage cleanup failed"
    );
    if let Err(failure) = result {
        std::panic::resume_unwind(failure);
    }
    eprintln!(
        "{name}: actual policy outage blocked its DNS and gateway without direct fallback; local work, retained steering/interrupt/reconnect, credential refusal, same-boot recovery, useful same-thread model work and public uninstall passed"
    );
}
