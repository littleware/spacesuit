//! Installed service recovery and connected clients with different observations.
//! The authenticated Kubernetes exec adapter runs the shipped session endpoint;
//! this does not repeat or substitute for the accepted Desktop/phone UI checks.
use super::*;
use spacesuit_radio::{EnvironmentAppServerPoll, EnvironmentSession};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

struct Endpoint {
    session: Option<EnvironmentSession<ChildStdout, ChildStdin>>,
    child: std::sync::Arc<std::sync::Mutex<Child>>,
    stop: Option<std::sync::mpsc::Sender<()>>,
    watchdog: Option<std::thread::JoinHandle<()>>,
    bytes: usize,
}

impl Endpoint {
    fn connect(
        fixture: &InstalledFixture,
        current: &Connection,
        project: &Id,
        cached: Value,
    ) -> Self {
        let pod = current
            .resources
            .handles()
            .iter()
            .find(|h| h.kind == ResourceKind::Pod && h.scope == ResourceScope::Compute)
            .unwrap();
        // The API-authenticated target and executable arguments select the real
        // endpoint. Only the connecting client's observations differ.
        let mut child = Command::new("kubectl")
            .args([
                "--kubeconfig",
                &setting("SPACESUIT_K8S_TEST_KUBECONFIG"),
                "--context",
                &setting("SPACESUIT_K8S_TEST_CONTEXT"),
                "exec",
                "-i",
                "-n",
                fixture.deployment.workload_namespace.name.as_str(),
                pod.name.as_str(),
                "-c",
                "environment",
                "--",
                "/usr/local/bin/spacesuit-agent-session",
                "--project-id",
                project.as_str(),
                "--environment-id",
                current.resources.environment_id().as_str(),
                "--app-server-id",
                current.process.app_server_instance_id.as_str(),
                "--environment-generation",
                &current.environment_generation.to_string(),
                "--app-server-socket",
                &current.process.socket_path,
                "--inbox-root",
                "/workspace/recovery-inbox",
                "--outbox-root",
                "/workspace/recovery-outbox",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let input = child.stdout.take().unwrap();
        let output = child.stdin.take().unwrap();
        let child = std::sync::Arc::new(std::sync::Mutex::new(child));
        let (stop, wait) = std::sync::mpsc::channel();
        let guarded = child.clone();
        let watchdog = std::thread::spawn(move || {
            if matches!(
                wait.recv_timeout(Duration::from_secs(300)),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout)
            ) {
                let _ = guarded.lock().unwrap().kill();
            }
        });
        let mut endpoint = Self {
            session: None,
            child,
            stop: Some(stop),
            watchdog: Some(watchdog),
            bytes: 0,
        };
        endpoint.session = Some(
            EnvironmentSession::connect(input, output, serde_json::from_value(cached).unwrap())
                .unwrap(),
        );
        let actual = endpoint.session.as_ref().unwrap().identity();
        assert_eq!(actual.project_id.as_str(), project.as_str());
        assert_eq!(
            actual.environment_id.as_str(),
            current.resources.environment_id().as_str()
        );
        assert_eq!(
            actual.app_server_id.as_str(),
            current.process.app_server_instance_id.as_str()
        );
        endpoint.send(json!({"id":1,"method":"initialize","params":{"clientInfo":{"name":"wp026-recovery","version":"1"},"capabilities":{"experimentalApi":true}}}));
        endpoint.reply(1);
        endpoint.send(json!({"method":"initialized"}));
        endpoint
    }

    fn send(&mut self, value: Value) {
        self.session
            .as_mut()
            .unwrap()
            .send_app_server(&value)
            .unwrap();
    }

    fn read(&mut self, deadline: Instant) -> Value {
        loop {
            assert!(
                Instant::now() < deadline,
                "installed session response deadline expired"
            );
            match self.session.as_mut().unwrap().poll_app_server().unwrap() {
                EnvironmentAppServerPoll::Message(value) => {
                    self.bytes += serde_json::to_vec(&value).unwrap().len();
                    assert!(self.bytes <= MODEL_OUTPUT_BYTES as usize);
                    assert!(
                        !(value.get("method").is_some() && value.get("id").is_some()),
                        "unexpected approval request"
                    );
                    return value;
                }
                EnvironmentAppServerPoll::Idle => std::thread::sleep(Duration::from_millis(20)),
                EnvironmentAppServerPoll::Closed => panic!("installed session closed"),
            }
        }
    }

    fn reply(&mut self, id: u64) -> Value {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let value = self.read(deadline);
            if value["id"] == id {
                assert!(
                    value.get("error").is_none(),
                    "installed request failed; private response omitted"
                );
                return value["result"].clone();
            }
        }
    }

    fn edit(&mut self, thread: &str, marker: &str) -> String {
        self.send(json!({"id":2,"method":"thread/resume","params":{"threadId":thread,"cwd":"/workspace","approvalPolicy":"never","sandbox":"danger-full-access"}}));
        assert_eq!(self.reply(2)["thread"]["id"], thread);
        let prompt = format!(
            "Append exactly '# {marker}' followed by a newline to total.sh. Do not change its behavior or test_total.sh. Run sh test_total.sh."
        );
        self.send(json!({"id":3,"method":"turn/start","params":{"threadId":thread,"input":[{"type":"text","text":prompt}]}}));
        let turn = self.reply(3)["turn"]["id"].as_str().unwrap().to_owned();
        let deadline = Instant::now() + Duration::from_secs(240);
        loop {
            let value = self.read(deadline);
            if value["method"] == "turn/completed" {
                assert!(
                    value["params"]["threadId"] == thread && value["params"]["turn"]["id"] == turn
                );
                assert_eq!(value["params"]["turn"]["status"], "completed");
                return turn;
            }
        }
    }
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        self.session.take();
        let _ = self.stop.take().unwrap().send(());
        let _ = self.watchdog.take().unwrap().join();
        let mut child = self.child.lock().unwrap();
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn inspect(fixture: &InstalledFixture, current: &Connection) -> Value {
    serde_json::from_slice(&witness(
        fixture,
        current,
        "/spacesuit/admission-supervisor inspect-primary",
    ))
    .unwrap()
}

#[test]
#[ignore = "requires the owned native Kubernetes cell and official model authentication"]
fn registered_service_recovery_and_connected_clients() {
    let store = OperationsStore::for_current_user().unwrap();
    let name = Id::new("wp026-service-recovery").unwrap();
    let project = Id::new("wp026-service-recovery-selection").unwrap();
    assert!(load(&store, &name).unwrap().is_none());
    assert!(store.read_project_runtime(&project).unwrap().is_none());
    let baseline = inventory(None);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let fixture = installed_fixture(name.as_str(), false);
        store
            .write_project_runtime(&fixture.runtime.bind_project(project.clone()))
            .unwrap();
        register_model_project(&fixture, &project, "default-allow", None);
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
                "set -eu; printf '%s\\n' 'printf \"%s\\n\" \"${1:-0}\"' > /workspace/total.sh; printf '%s' \"$1\" > /workspace/test_total.sh; mkdir -m 700 /workspace/recovery-inbox /workspace/recovery-outbox",
                "fixture",
                TESTS,
            ],
            true,
        );
        exec(&project, &["sh", "/workspace/test_total.sh"], false);
        let thread = model_command(
            &project,
            None,
            "Fix total.sh to sum all integer arguments, or zero with no arguments. Keep it a minimal portable shell script. Do not edit test_total.sh. Run sh test_total.sh.",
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
        let admin =
            crate::KubernetesControllerAdministration::for_runtime(&fixture.runtime).unwrap();
        let before = update::connection(&admin, &project, &environment);
        let mut provider =
            KubernetesRuntimeProvider::new(fixture.client.clone(), fixture.deployment.clone())
                .unwrap();
        let lifetime = provider
            .process_lifetime(&before.resources, &before.process)
            .unwrap();
        let retained_claims = claims(&fixture.deployment);
        let key_fingerprint = format!(
            "set -eu; ssh-keygen -y -P '' -f /home/{}/.codex/spacesuit-ssh/host_key | sha256sum",
            before.resources.runtime_user()
        );
        let keys = witness(&fixture, &before, &key_fingerprint);
        let tests = witness(&fixture, &before, "sha256sum /workspace/test_total.sh");
        assert_eq!(
            tests,
            format!(
                "{}  /workspace/test_total.sh\n",
                &Digest::of_text(TESTS).as_str()[7..]
            )
            .into_bytes()
        );
        let mut expected_turns = {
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
        let healthy = inspect(&fixture, &before);
        assert_eq!(healthy["appServerProcesses"][0]["pid"], lifetime.pid);
        assert_eq!(
            healthy["appServerProcesses"][0]["startTimeTicks"],
            lifetime.start_time
        );
        let idle = Instant::now();
        eprintln!(
            "service recovery: healthy idle begins {}",
            jiff::Timestamp::now()
        );
        std::thread::sleep(Duration::from_secs(70));
        assert_eq!(
            inspect(&fixture, &before)["appServerProcesses"],
            healthy["appServerProcesses"],
            "healthy idle restarted the service"
        );
        eprintln!(
            "service recovery: healthy idle {:.3}s preserved the managed process",
            idle.elapsed().as_secs_f64()
        );
        let fault = Instant::now();
        eprintln!("service recovery: fault begins {}", jiff::Timestamp::now());
        // A hard child kill intentionally terminates the Kubernetes boot. Use
        // the supervisor's existing graceful stop to arrange a missing service
        // in still-running compute, without requesting Controller recovery.
        let stop = json!({
            "admissionNonceDigest": healthy["admissionNonceDigest"],
            "processGeneration": healthy["processGeneration"],
        });
        witness(
            &fixture,
            &before,
            &format!("printf '%s' '{stop}' | /spacesuit/admission-supervisor stop-runtime"),
        );
        let mut absent_at = None;
        let recovered = loop {
            let observed = inspect(&fixture, &before);
            let processes = observed["appServerProcesses"].as_array().unwrap();
            if processes.is_empty() {
                absent_at.get_or_insert(fault.elapsed());
            }
            if processes.len() == 1
                && processes != healthy["appServerProcesses"].as_array().unwrap()
            {
                break fault.elapsed();
            }
            assert!(
                fault.elapsed() < Duration::from_secs(240),
                "automatic service recovery did not complete"
            );
            std::thread::sleep(Duration::from_secs(1));
        };
        assert!(
            absent_at.is_some(),
            "missing service was not independently observed"
        );
        // No Controller request or launch ran between the fault and this
        // independent observation of its automatic replacement service.
        std::thread::sleep(Duration::from_secs(2));
        let after = update::connection(&admin, &project, &environment);
        let old = before.resources.physical().unwrap();
        let new = after.resources.physical().unwrap();
        assert!(
            old.pod_uid == new.pod_uid
                && old.container_id == new.container_id
                && old.restart_count == new.restart_count
        );
        assert_eq!(
            before.resources.compute_instance_id(),
            after.resources.compute_instance_id()
        );
        assert_eq!(claims(&fixture.deployment), retained_claims);
        assert_eq!(witness(&fixture, &after, &key_fingerprint), keys);
        let tunnel = crate::RemoteTunnel::start(
            provider.clone(),
            after.resources.clone(),
            after.process.clone(),
            std::env::current_dir().unwrap(),
        )
        .unwrap();
        let mut observer = Client::connect(&tunnel, &thread);
        observer.resume(&thread);
        assert_eq!(
            observer.turns(&thread),
            expected_turns,
            "service recovery replayed work"
        );
        for (cached, marker) in [
            (
                json!({"projectId":project,"environmentId":environment,"appServerId":before.process.app_server_instance_id,"environmentGeneration":before.environment_generation}),
                "recovery-earlier-client",
            ),
            (
                json!({"projectId":project,"environmentId":environment,"appServerId":"client-observed-later-service","environmentGeneration":after.environment_generation + 100}),
                "recovery-later-client",
            ),
        ] {
            let mut client = Endpoint::connect(&fixture, &after, &project, cached);
            let turn = client.edit(&thread, marker);
            expected_turns.push(json!([turn, "completed"]));
            witness(
                &fixture,
                &after,
                &format!(
                    "set -eu; cd /workspace; sh test_total.sh; test \"$(grep -Fxc '# {marker}' total.sh)\" = 1"
                ),
            );
            assert_eq!(
                witness(&fixture, &after, "sha256sum /workspace/test_total.sh"),
                tests
            );
        }
        assert_eq!(
            observer.turns(&thread),
            expected_turns,
            "connected clients duplicated or lost a turn"
        );
        observer.socket.close(None).unwrap();
        eprintln!(
            "service recovery: absence observed at {:.3}s; replacement observed at {:.3}s; same compute, claims, SSH keys and thread; two clients with different observations completed independently checked edits without resynchronization",
            absent_at.unwrap().as_secs_f64(),
            recovered.as_secs_f64()
        );
    }));
    if load(&store, &name).unwrap().is_some() {
        assert_eq!(remove_command(&name, &["--yes"])["complete"], true);
    }
    assert_eq!(inventory(None), baseline);
    assert!(store.read_project_runtime(&project).unwrap().is_none());
    assert_profiles_removed(&baseline);
    if let Err(failure) = result {
        std::panic::resume_unwind(failure);
    }
    eprintln!("service recovery: public uninstall and exact baseline restoration passed");
}
