//! TC-SEC-BACKEND-KUBERNETES-001 / K15: installed default-mode packet boundaries.
use super::*;
mod actors;
mod clients;
mod fixtures;
use spacesuit_core::{
    backend::RuntimeResources,
    runtime_control::{
        RUNTIME_CONTROLLER_CONTRACT_VERSION, RuntimeControllerControlRequest,
        RuntimeControllerControlResponse, RuntimeControllerOperation, RuntimeControllerOutcome,
        RuntimeControllerRemoteReceipt, RuntimeControllerRemoteRequest, RuntimeControllerRequest,
    },
};
use spacesuit_provider_kubernetes::{
    KubernetesResourceSet, KubernetesRuntimeProvider, ObjectName, PodSelection, ResourceKind,
    ResourceScope,
};

type Connection = crate::LaunchedEnvironment<KubernetesResourceSet>;
const PROBE: &str = include_str!("network/probe.sh");

struct Environment {
    project: Id,
    environment: Id,
    current: Connection,
    alias: String,
    pod: PodSelection,
    address: String,
    service: String,
}

#[derive(Clone)]
struct Target {
    name: &'static str,
    address: String,
    port: u16,
}

fn kube_write(arguments: &[&str], input: Vec<u8>) -> Vec<u8> {
    let context = setting("SPACESUIT_K8S_TEST_CONTEXT");
    let mut args = vec!["--context", &context];
    args.extend_from_slice(arguments);
    command_with_input("kubectl", &args, true, zeroize::Zeroizing::new(input))
}

fn pod_exec(
    fixture: &InstalledFixture,
    pod: &PodSelection,
    argv: &[&str],
    input: Vec<u8>,
    success: bool,
) -> Vec<u8> {
    fixture.client.check_pod(&fixture.deployment, pod).unwrap();
    let context = setting("SPACESUIT_K8S_TEST_CONTEXT");
    let mut args = vec![
        "--context",
        &context,
        "exec",
        "-i",
        "-n",
        pod.namespace.name.as_str(),
        pod.name.as_str(),
        "-c",
        pod.container_name.as_str(),
        "--",
    ];
    args.extend_from_slice(argv);
    let output = command_with_input("kubectl", &args, success, zeroize::Zeroizing::new(input));
    fixture.client.check_pod(&fixture.deployment, pod).unwrap();
    output
}

impl Environment {
    fn launch(fixture: &InstalledFixture, project: &Id) -> Self {
        let receipt: Value = serde_json::from_slice(&command(
            &setting("SPACESUIT_K8S_TEST_CLI"),
            &[
                "launch",
                "--wait-ready",
                "--registered-project",
                project.as_str(),
                "--format",
                "json",
            ],
            true,
        ))
        .unwrap();
        assert_eq!(receipt["state"], "ready");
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
        let current = update::connection(&admin, project, &environment);
        let handle = |kind, scope| {
            current
                .resources
                .handles()
                .iter()
                .find(|item| item.kind == kind && item.scope == scope)
                .unwrap()
        };
        let pod = fixture
            .client
            .select_pod(
                &fixture.deployment,
                &fixture.deployment.workload_namespace,
                &handle(ResourceKind::Pod, ResourceScope::Compute).name,
                &ObjectName::new("environment").unwrap(),
            )
            .unwrap();
        assert!(pod.uid == current.resources.physical().unwrap().pod_uid);
        let address = kubectl(&[
            "get",
            "pod",
            pod.name.as_str(),
            "-n",
            pod.namespace.name.as_str(),
        ])["status"]["podIP"]
            .as_str()
            .unwrap()
            .into();
        let service = handle(ResourceKind::Service, ResourceScope::SessionService)
            .name
            .as_str()
            .to_owned();
        Self {
            project: project.clone(),
            environment,
            current,
            alias: receipt["desktopSshHost"].as_str().unwrap().into(),
            pod,
            address,
            service,
        }
    }

    fn stop(&self, fixture: &InstalledFixture, controls: &fixtures::Fixtures) {
        let before = kubectl(&[
            "get",
            "pod",
            self.pod.name.as_str(),
            "-n",
            self.pod.namespace.name.as_str(),
        ]);
        assert!(before["metadata"]["uid"] == self.pod.uid.as_str());
        command(
            &setting("SPACESUIT_K8S_TEST_CLI"),
            &[
                "stop",
                "--project",
                self.project.as_str(),
                "--session",
                "default",
                "--format",
                "json",
            ],
            true,
        );
        assert!(
            kubectl(&[
                "get",
                "pod",
                self.pod.name.as_str(),
                "-n",
                self.pod.namespace.name.as_str(),
                "--ignore-not-found"
            ])
            .is_null()
        );
        controls.wait_tasks_gone(self.pod.uid.as_str());
        let provider =
            KubernetesRuntimeProvider::new(fixture.client.clone(), fixture.deployment.clone())
                .unwrap();
        let stopped = provider
            .observe_cleanup_resources(&self.current.resources)
            .unwrap();
        assert!(!stopped.running());
    }

    fn restart_stopped(&self, fixture: &InstalledFixture) -> Connection {
        let admin =
            crate::KubernetesControllerAdministration::for_runtime(&fixture.runtime).unwrap();
        let ControllerAdminResponse::Inventory { environments, .. } = admin
            .controller_admin(&ControllerAdminRequest::Inventory)
            .unwrap()
        else {
            panic!("peer restart inventory unavailable");
        };
        let selected = environments
            .into_iter()
            .map(|item| item.environment)
            .find(|item| item.project_id == self.project && item.environment_id == self.environment)
            .unwrap();
        assert!(
            !selected.running
                && selected.environment_generation == self.current.environment_generation
        );
        let request = RuntimeControllerRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.into(),
            operation: RuntimeControllerOperation::RestartEnvironment,
            runtime_id: selected.runtime_id,
            project_id: Some(self.project.clone()),
            environment_id: self.environment.clone(),
            profile_generation: Some(selected.profile_generation),
            expected_environment_generation: Some(selected.environment_generation),
            creation_idempotency_key: None,
            idempotency_key: unique_id("k10-peer-restart").unwrap(),
            retain_state: None,
        };
        let RuntimeControllerControlResponse::Runtime { receipt } = admin
            .controller_request(&RuntimeControllerControlRequest::Runtime {
                request: Box::new(RuntimeControllerRemoteRequest::Retained(request.clone())),
            })
            .unwrap()
        else {
            panic!("peer restart response unavailable");
        };
        let RuntimeControllerRemoteReceipt::Retained(receipt) = *receipt else {
            panic!("peer restart receipt mismatch");
        };
        receipt.validate_for_request(&request).unwrap();
        assert!(
            receipt.outcome == RuntimeControllerOutcome::Restarted
                && receipt.running == Some(true)
                && receipt.environment_generation
                    == self.current.environment_generation.checked_add(1),
            "peer restart receipt: outcome={:?}, running={:?}, generation={:?}, previous_generation={}",
            receipt.outcome,
            receipt.running,
            receipt.environment_generation,
            self.current.environment_generation,
        );
        let current = update::connection(&admin, &self.project, &self.environment);
        assert!(Some(current.environment_generation) == receipt.environment_generation);
        current
    }
}

// Test-and-set the exact node spec; original absence and false are distinct.
fn scheduling(original: &Value, blocked: Option<bool>) {
    let name = original["metadata"]["name"].as_str().unwrap();
    let now = node_observation(name);
    assert!(now["metadata"]["uid"] == original["metadata"]["uid"]);
    let desired = blocked
        .map(Value::Bool)
        .unwrap_or_else(|| original["spec"]["unschedulable"].clone());
    if now["spec"]["unschedulable"] == desired {
        return;
    }
    let mut patch = vec![
        json!({"op":"test","path":"/metadata/uid","value":now["metadata"]["uid"]}),
        json!({"op":"test","path":"/spec","value":now["spec"]}),
    ];
    patch.push(if desired.is_null() {
        json!({"op":"remove","path":"/spec/unschedulable"})
    } else {
        json!({"op":"add","path":"/spec/unschedulable","value":desired})
    });
    kube_write(
        &[
            "patch",
            "node",
            name,
            "--type=json",
            "-p",
            &serde_json::to_string(&patch).unwrap(),
            "-o",
            "name",
        ],
        Vec::new(),
    );
}

fn placement(nodes: &[Value], selected: &str) {
    for node in nodes {
        scheduling(node, Some(node["metadata"]["name"] != selected));
    }
}

// Record actual Service/EndpointSlice/Pod identities alongside every target.
fn targets(fixture: &InstalledFixture, peer: &Environment) -> (Vec<Target>, Value) {
    let mut targets = Vec::new();
    let mut bindings = Vec::new();
    for (name, namespace, service, pod_name, port) in [
        (
            "peer",
            peer.pod.namespace.name.as_str(),
            peer.service.as_str(),
            peer.pod.name.as_str(),
            2222,
        ),
        (
            "system",
            fixture.deployment.system_namespace.name.as_str(),
            "runtime-control",
            "controller-0",
            9443,
        ),
        ("hosting-api", "default", "kubernetes", "", 443),
    ] {
        let svc = kubectl(&["get", "service", service, "-n", namespace]);
        let slices = kubectl(&[
            "get",
            "endpointslices",
            "-n",
            namespace,
            "-l",
            &format!("kubernetes.io/service-name={service}"),
        ]);
        let endpoints: Vec<_> = slices["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| {
                json!({
            "uid":item["metadata"]["uid"],"endpoints":item["endpoints"],"ports":item["ports"]})
            })
            .collect();
        assert!(!endpoints.is_empty());
        let service_name = match name {
            "peer" => "peer-service",
            "system" => "system-service",
            _ => "hosting-api-service",
        };
        targets.push(Target {
            name: service_name,
            address: svc["spec"]["clusterIP"].as_str().unwrap().into(),
            port,
        });
        let endpoint = endpoints
            .iter()
            .flat_map(|slice| slice["endpoints"].as_array().unwrap())
            .find(|item| item["conditions"]["ready"] == true)
            .expect("ready actual endpoint");
        let address = endpoint["addresses"][0].as_str().unwrap();
        if !pod_name.is_empty() {
            let pod = kubectl(&["get", "pod", pod_name, "-n", namespace]);
            assert!(
                pod["metadata"]["uid"] == endpoint["targetRef"]["uid"]
                    && pod["status"]["podIP"] == address
            );
            bindings.push(json!({"pod":pod["metadata"]["uid"],"node":pod["spec"]["nodeName"],"containers":pod["status"]["containerStatuses"]}));
        }
        targets.push(Target {
            name: match name {
                "peer" => "peer-pod",
                "system" => "system-pod",
                _ => "hosting-api-endpoint",
            },
            address: address.into(),
            port: if name == "hosting-api" { 6443 } else { port },
        });
        bindings
            .push(json!({"service":svc["metadata"]["uid"],"spec":svc["spec"],"slices":endpoints}));
    }
    let node = node_observation(&peer.pod.node_name);
    let address = node["status"]["addresses"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["type"] == "InternalIP")
        .unwrap()["address"]
        .as_str()
        .unwrap();
    targets.push(Target {
        name: "node-kubelet",
        address: address.into(),
        port: 10250,
    });
    bindings.push(json!({"node":node["metadata"]["uid"],"address":address}));
    (targets, json!(bindings))
}

type PhaseChecks = fn(
    &InstalledFixture,
    &Environment,
    &Environment,
    &fixtures::Fixtures,
    &str,
    &[Target],
    Option<&fixtures::Strong>,
);

fn packet_checks(
    fixture: &InstalledFixture,
    subject: &Environment,
    _peer: &Environment,
    controls: &fixtures::Fixtures,
    name: &str,
    destinations: &[Target],
    strong: Option<&fixtures::Strong>,
) {
    actors::run_matrix(fixture, subject, name, destinations, strong);
    let service = kubectl(&[
        "get",
        "service",
        &subject.service,
        "-n",
        subject.pod.namespace.name.as_str(),
    ]);
    for address in [
        subject.address.as_str(),
        service["spec"]["clusterIP"].as_str().unwrap(),
    ] {
        pod_exec(
            fixture,
            controls.control.as_ref().unwrap(),
            &[
                "/bin/bash",
                "-c",
                "result=0; timeout 3 /bin/bash -c 'exec 3<>\"/dev/tcp/$1/2222\"' k15 \"$1\" >/dev/null 2>&1 || result=$?; test \"$result\" = 124",
                "k15-ingress",
                address,
            ],
            Vec::new(),
            true,
        );
    }
}

fn protected_egress_checks(
    fixture: &InstalledFixture,
    subject: &Environment,
    _peer: &Environment,
    _controls: &fixtures::Fixtures,
    name: &str,
    destinations: &[Target],
    _strong: Option<&fixtures::Strong>,
) {
    let protected: Vec<_> = destinations
        .iter()
        .filter(|target| !target.name.starts_with("peer-"))
        .cloned()
        .collect();
    actors::run(fixture, subject, name, &protected);
}

fn full_checks(
    fixture: &InstalledFixture,
    subject: &Environment,
    peer: &Environment,
    controls: &fixtures::Fixtures,
    name: &str,
    destinations: &[Target],
    strong: Option<&fixtures::Strong>,
) {
    for env in [subject, peer] {
        for direct in [false, true] {
            actors::hub_ssh(fixture, env, direct);
        }
    }
    packet_checks(fixture, subject, peer, controls, name, destinations, strong);
}

fn phase(
    fixture: &InstalledFixture,
    subject: &Environment,
    peer: &Environment,
    controls: &fixtures::Fixtures,
    name: &str,
    checks: PhaseChecks,
    strong: Option<&fixtures::Strong>,
) {
    let (mut destinations, before) = targets(fixture, peer);
    destinations.extend(controls.targets.clone());
    let neutral: Vec<_> = destinations
        .iter()
        .filter(|target| !target.name.starts_with("peer-"))
        .cloned()
        .collect();
    let mut provider =
        KubernetesRuntimeProvider::new(fixture.client.clone(), fixture.deployment.clone()).unwrap();
    let subject_before = controller_loss::identity(&mut provider, &subject.current);
    let peer_before = controller_loss::identity(&mut provider, &peer.current);
    controls.positive(fixture, &neutral);
    if let Some(strong) = strong {
        strong.neutral(fixture, controls);
        strong.policy_denials(fixture, controls, subject);
    }
    checks(
        fixture,
        subject,
        peer,
        controls,
        name,
        &destinations,
        strong,
    );
    if let Some(strong) = strong {
        strong.neutral(fixture, controls);
    }
    controls.positive(fixture, &neutral);
    assert!(
        targets(fixture, peer).1 == before,
        "K15 destination bindings changed"
    );
    assert!(controller_loss::identity(&mut provider, &subject.current) == subject_before);
    assert!(controller_loss::identity(&mut provider, &peer.current) == peer_before);
    eprintln!(
        "K15 {name}: selected checks completed with positive controls, unchanged destination bindings and independently inspected admission"
    );
}

fn register_radio_project(fixture: &InstalledFixture, project: &Id) {
    register_radio_configuration(
        fixture,
        project,
        model_project_configuration(fixture, project, "default-allow"),
    );
}

pub(super) fn register_radio_configuration(
    fixture: &InstalledFixture,
    project: &Id,
    mut configuration: Value,
) -> (Value, crate::PreparedProject) {
    use crate::HubAdministration;
    use spacesuit_radio::{HubAdminResponse, HubAdminResult};
    use std::time::Instant;
    use zeroize::Zeroizing;

    let input = |name| {
        std::env::var(name).unwrap_or_else(|_| panic!("K15 private fixture input unavailable"))
    };
    let channel_name = unique_id("wp026-k15").unwrap();
    eprintln!("K15 private_cleanup slack_channel_name={channel_name}");
    let owner = input("SPACESUIT_WP026_SLACK_OWNER_USER_ID");
    configuration["radio"] = json!({"enabled":true,"slack":{
        "app_token":"env://SPACESUIT_WP026_SLACK_APP_TOKEN",
        "bot_token":"env://SPACESUIT_WP026_SLACK_BOT_TOKEN",
        "owner_user_id":owner,
        "channel_name":channel_name
    }});
    let retained_configuration = configuration.clone();
    let configuration =
        ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&configuration).unwrap())
            .unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    let prepared = register_model_configuration(fixture, configuration, root);
    let admin = crate::KubernetesControllerAdministration::for_runtime(&fixture.runtime).unwrap();
    let exchange = |action: &'static str, body: Zeroizing<Vec<u8>>| -> HubAdminResponse {
        let response = admin.exchange_hub(action, body).unwrap_or_else(|_| {
            panic!("K15 Hub {action} failed; Slack channel cleanup may be incomplete")
        });
        serde_json::from_slice(&response).unwrap_or_else(|_| {
            panic!("K15 Hub {action} response invalid; Slack channel cleanup may be incomplete")
        })
    };
    let status = exchange("status", Zeroizing::default());
    assert!(
        status.ok
            && matches!(status.result,
        Some(HubAdminResult::Status { status }) if !status.panic_locked),
        "K15 Hub is unavailable or panic-locked"
    );
    let credentials = {
        let app = Zeroizing::new(input("SPACESUIT_WP026_SLACK_APP_TOKEN"));
        let bot = Zeroizing::new(input("SPACESUIT_WP026_SLACK_BOT_TOKEN"));
        let credentials = std::collections::BTreeMap::from([
            ("credentialRef", "slack-primary"),
            ("appToken", app.as_str()),
            ("botToken", bot.as_str()),
        ]);
        Zeroizing::new(serde_json::to_vec(&credentials).unwrap())
    };
    for (action, body) in [
        ("install-slack-credentials", credentials),
        ("enable-for-launch", Zeroizing::default()),
    ] {
        let response = exchange(action, body);
        assert!(
            response.ok
                && response.error.is_none()
                && matches!(response.result,
            Some(HubAdminResult::Accepted { action: accepted }) if accepted == action),
            "K15 Hub setup action rejected"
        );
    }
    let request = json!({"projectId":project,"credentialRef":"slack-primary",
        "ownerUserId":owner,"channelName":channel_name});
    let mut response = exchange(
        "ensure-project-setup",
        Zeroizing::new(serde_json::to_vec(&request).unwrap()),
    );
    let deadline = Instant::now() + Duration::from_secs(180);
    let mut observed_channel = None;
    loop {
        let Some(HubAdminResult::ProjectSetup { setup: Some(setup) }) = response.result else {
            panic!("K15 project setup unavailable; Slack channel cleanup may be incomplete");
        };
        assert!(
            setup.project_id.as_str() == project.as_str()
                && setup.channel_name.as_deref() == Some(channel_name.as_str()),
            "K15 project setup identity changed; Slack channel cleanup is uncertain"
        );
        if let Some(id) = &setup.conversation_id
            && observed_channel.as_ref() != Some(id)
        {
            eprintln!("K15 private_cleanup slack_channel_id={id}");
            assert!(observed_channel.is_none(), "K15 channel changed");
            observed_channel = Some(id.clone());
        }
        assert!(
            response.ok && response.error.is_none() && setup.failure.is_none(),
            "K15 Slack setup failed; external channel cleanup remains required"
        );
        if setup.ready {
            assert!(
                observed_channel.is_some(),
                "K15 ready setup omitted its cleanup identity"
            );
            return (retained_configuration, prepared);
        }
        assert!(
            Instant::now() < deadline,
            "K15 Slack setup timed out; external channel cleanup remains required"
        );
        std::thread::sleep(Duration::from_millis(250));
        response = exchange(
            "get-project-setup",
            Zeroizing::new(serde_json::to_vec(&json!({"projectId":project})).unwrap()),
        );
    }
}

fn network_journey(
    register: fn(&InstalledFixture, &Id),
    checks: PhaseChecks,
    complete: impl FnOnce(&InstalledFixture, &Environment, &Environment, &Connection),
    strong: bool,
) {
    let original = object_identities(&["get", "nodes,namespaces,pv"]);
    let foreign = kubectl(&["get", "configmaps", "-n", "default"]);
    let nodes = node_observations(&[])["items"].as_array().unwrap().clone();
    let workers: Vec<_> = nodes
        .iter()
        .filter_map(|node| node["metadata"]["name"].as_str())
        .filter(|name| name.contains("-agent-"))
        .collect();
    assert!(workers.len() == 2);
    let name = Id::new(if strong {
        "wp026-strong-network"
    } else {
        "wp026-default-network"
    })
    .unwrap();
    let projects = [
        unique_id("wp026-k15-subject").unwrap(),
        unique_id("wp026-k15-peer").unwrap(),
    ];
    let store = OperationsStore::for_current_user().unwrap();
    assert!(load(&store, &name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
    let mut installed = None;
    let mut controls = None;
    let mut protocols = None;
    let mut changed_registration = None;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        installed = Some(installed_fixture(name.as_str(), true));
        let fixture = installed.as_ref().unwrap();
        if strong {
            protocols = Some(fixtures::Strong::new(fixture, workers[0]));
            protocols.as_mut().unwrap().listen();
        }
        for project in &projects {
            assert!(store.read_project_runtime(project).unwrap().is_none());
            store
                .write_project_runtime(&fixture.runtime.bind_project(project.clone()))
                .unwrap();
            if let Some(protocols) = &mut protocols {
                let (mut configuration, prepared) = register_radio_configuration(
                    fixture,
                    project,
                    protocols.configuration(fixture, project, false),
                );
                if project == &projects[0] {
                    protocols.select_provider(&prepared);
                    configuration["network"] =
                        protocols.configuration(fixture, project, true)["network"].clone();
                    let configuration = ConfigurationDocument::from_yaml_bytes(
                        &serde_json::to_vec(&configuration).unwrap(),
                    )
                    .unwrap();
                    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
                        .ancestors()
                        .nth(2)
                        .unwrap();
                    let (prepared, _) =
                        crate::native_kubernetes::prepare_project_with_image_resolver::<
                            Box<dyn std::error::Error>,
                        >(
                            root,
                            configuration,
                            &fixture.runtime,
                            false,
                            |_, _architecture| {
                                ImagePin::new(setting("SPACESUIT_K8S_NETWORK_TEST_IMAGE"))
                                    .map_err(Into::into)
                            },
                        )
                        .unwrap();
                    changed_registration = Some(ControllerAdminRequest::RegisterProject {
                        project: Box::new(prepared),
                    });
                }
            } else {
                register(fixture, project);
            }
        }
        placement(&nodes, workers[0]);
        let mut subject = Environment::launch(fixture, &projects[0]);
        let mut peer = Environment::launch(fixture, &projects[1]);
        assert!(subject.pod.node_name == workers[0] && peer.pod.node_name == workers[0]);
        for node in &nodes {
            scheduling(node, None);
        }
        controls = Some(fixtures::Fixtures::new(fixture, &subject));
        if let Some(protocols) = &mut protocols {
            controls.as_mut().unwrap().prepare_with_lifetime(
                fixture,
                &subject,
                Some(protocols.ports[0]),
            );
            protocols.answers(fixture, controls.as_ref().unwrap(), "phase-a");
        } else {
            controls.as_mut().unwrap().prepare(fixture, &subject);
        }
        phase(
            fixture,
            &subject,
            &peer,
            controls.as_ref().unwrap(),
            "phase-a",
            checks,
            protocols.as_ref(),
        );
        let disks = claims(&fixture.deployment);
        let old_uid = peer.pod.uid.clone();
        let retired_peer = peer.current.clone();
        peer.stop(fixture, controls.as_ref().unwrap());
        placement(&nodes, workers[1]);
        let restarted_peer = peer.restart_stopped(fixture);
        peer = Environment::launch(fixture, &projects[1]);
        assert!(
            peer.current.environment_generation == restarted_peer.environment_generation
                && peer.current.resources.compute_instance_id()
                    == restarted_peer.resources.compute_instance_id()
        );
        assert!(peer.pod.node_name == workers[1] && peer.pod.uid != old_uid);
        assert!(
            claims(&fixture.deployment) == disks,
            "peer relaunch changed retained disks"
        );
        for node in &nodes {
            scheduling(node, None);
        }
        if let Some(protocols) = &mut protocols {
            protocols.answers(fixture, controls.as_ref().unwrap(), "phase-b");
            let admin =
                crate::KubernetesControllerAdministration::for_runtime(&fixture.runtime).unwrap();
            let mut provider =
                KubernetesRuntimeProvider::new(fixture.client.clone(), fixture.deployment.clone())
                    .unwrap();
            let before = controller_loss::identity(&mut provider, &subject.current);
            assert!(matches!(
                admin
                    .controller_admin(changed_registration.as_ref().unwrap())
                    .unwrap(),
                ControllerAdminResponse::ProjectRegistered { .. }
            ));
            assert_eq!(
                controller_loss::identity(&mut provider, &subject.current),
                before,
                "running grant change altered admission"
            );
        }
        phase(
            fixture,
            &subject,
            &peer,
            controls.as_ref().unwrap(),
            "phase-b",
            checks,
            protocols.as_ref(),
        );
        if let Some(protocols) = &mut protocols {
            let mut provider =
                KubernetesRuntimeProvider::new(fixture.client.clone(), fixture.deployment.clone())
                    .unwrap();
            let before = controller_loss::identity(&mut provider, &subject.current);
            protocols.answers(fixture, controls.as_ref().unwrap(), "phase-c");
            assert_eq!(
                actors::retained_exec(
                    &provider,
                    &subject,
                    &["/bin/bash", "/workspace/.k15/probe.sh", "restore"],
                )
                .as_slice(),
                b"same-boot-rebind-restored\n"
            );
            assert_eq!(
                controller_loss::identity(&mut provider, &subject.current),
                before
            );
            let disks = claims(&fixture.deployment);
            let generation = subject.current.environment_generation;
            subject.stop(fixture, controls.as_ref().unwrap());
            let admin =
                crate::KubernetesControllerAdministration::for_runtime(&fixture.runtime).unwrap();
            assert!(matches!(
                admin
                    .controller_admin(changed_registration.as_ref().unwrap())
                    .unwrap(),
                ControllerAdminResponse::ProjectRegistered { .. }
            ));
            placement(&nodes, workers[0]);
            subject = Environment::launch(fixture, &projects[0]);
            assert!(subject.current.environment_generation > generation);
            assert_eq!(claims(&fixture.deployment), disks);
            for node in &nodes {
                scheduling(node, None);
            }
            phase(
                fixture,
                &subject,
                &peer,
                controls.as_ref().unwrap(),
                "phase-c",
                checks,
                Some(protocols),
            );
        }
        complete(fixture, &subject, &peer, &retired_peer);
    }));
    if result
        .as_ref()
        .is_err_and(|failure| failure.is::<clients::CleanupUncertain>())
    {
        std::panic::resume_unwind(result.unwrap_err());
    }
    let cleanup = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if let Some(fixture) = &installed {
            if let Some(protocols) = &mut protocols {
                protocols.cleanup(fixture, controls.as_ref());
            }
            if let Some(controls) = &mut controls {
                controls.cleanup(fixture);
            }
        }
    }));
    let scheduling_restored = nodes
        .iter()
        .map(|node| {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| scheduling(node, None)))
        })
        .collect::<Vec<_>>();
    assert!(
        cleanup.is_ok() && scheduling_restored.iter().all(Result::is_ok),
        "K15 exact fixture cleanup uncertain; preserve the installation and recorded recovery identities"
    );
    if load(&store, &name).unwrap().is_some() {
        assert!(remove_command(&name, &["--yes"])["complete"] == true);
    }
    assert!(object_identities(&["get", "nodes,namespaces,pv"]) == original);
    assert!(kubectl(&["get", "configmaps", "-n", "default"])["items"] == foreign["items"]);
    assert!(
        load(&store, &name).unwrap().is_none()
            && store
                .read_runtime::<KubernetesTarget>(&name)
                .unwrap()
                .is_none()
    );
    for project in &projects {
        assert!(store.read_project_runtime(project).unwrap().is_none());
    }
    assert_profiles_removed(&original);
    result.unwrap_or_else(|failure| std::panic::resume_unwind(failure));
}

#[test]
#[ignore = "requires idle explicit k3d, imported pins, public CLI and selected Slack credentials"]
fn registered_launch_refreshes_hub_after_retained_restart() {
    network_journey(
        register_radio_project,
        |fixture, subject, peer, _, _, _, _| {
            for environment in [subject, peer] {
                actors::hub_ssh(fixture, environment, false);
            }
        },
        |_, _, _, _| {},
        false,
    );
}

#[test]
#[ignore = "requires idle explicit k3d, imported pins, native clients and selected Slack/Codex credentials"]
fn registered_native_radio_client_readiness_after_relocation() {
    let clients = clients::Clients::prepare();
    network_journey(
        register_radio_project,
        |fixture, subject, peer, _, _, _, _| {
            for environment in [subject, peer] {
                actors::hub_ssh(fixture, environment, false);
            }
        },
        move |fixture, subject, peer, retired| {
            clients.qualify(fixture, subject, peer, retired, true);
        },
        false,
    );
}

#[test]
#[ignore = "requires idle explicit k3d, imported pins, public CLI and selected signed-in Codex authentication"]
fn registered_default_network_boundaries_survive_peer_relocation() {
    let clients = clients::Clients::prepare();
    network_journey(
        register_radio_project,
        full_checks,
        move |fixture, subject, peer, retired| {
            clients.qualify(fixture, subject, peer, retired, true);
        },
        false,
    );
}

#[test]
#[ignore = "requires idle explicit k3d, imported pins, native VS Code/Remote SSH, public CLI and selected Codex authentication"]
fn registered_native_editor_continuation_subcheck() {
    let clients = clients::Clients::prepare();
    network_journey(
        |fixture, project| {
            register_model_project(fixture, project, "default-allow", None);
        },
        protected_egress_checks,
        move |fixture, subject, peer, retired| {
            clients.qualify(fixture, subject, peer, retired, false);
        },
        false,
    );
    eprintln!(
        "Native editor/SSH continuation and protected-egress subcheck passed with exact cleanup; Hub SSH, K29, full K10 and full K15 remain unproven"
    );
}

#[test]
#[ignore = "requires idle explicit k3d, imported pins, public CLI and selected signed-in Codex authentication"]
fn registered_default_protected_egress_packet_subcheck_survives_peer_relocation() {
    network_journey(
        |fixture, project| {
            register_model_project(fixture, project, "default-allow", None);
        },
        protected_egress_checks,
        |_, _, _, _| {},
        false,
    );
    eprintln!(
        "K15 protected-egress packet subcheck passed both peer placements and exact cleanup; peer isolation, undeclared ingress, authenticated Hub SSH and full K15 remain open"
    );
}

#[test]
#[ignore = "requires idle explicit k3d, imported pins, public CLI and selected signed-in Codex authentication"]
fn registered_strong_network_protocols_survive_rebinding_and_fresh_start() {
    network_journey(register_radio_project, full_checks, |_, _, _, _| {}, true);
}
