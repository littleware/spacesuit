//! TC-CON-BACKEND-KUBERNETES-001: real kube-rs exec framing, without a cluster.
use super::*;
use crate::{client::executor, installation::workloads};
use kube::{Client, Config};
use serde_json::json;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};
use tungstenite::{Message, WebSocket, protocol::Role};

#[derive(Clone, Copy, Debug)]
enum Fault {
    None,
    LostReply,
    ReplacedPod,
    ReplacedNamespace,
    ForeignPod,
    Forbidden,
    ServingPod,
    ResumedServer,
    ReplacedNamespaceBeforeInput,
    ReplacedContainerBeforeInput,
    Removing,
    WrongImage,
    Stopped,
    Maintenance,
    Starting,
    Unhealthy,
}

#[derive(Default)]
struct Exchange {
    execs: usize,
    input: Vec<u8>,
    finished: bool,
    metadata_gets: usize,
    patches: usize,
    pod_reads: usize,
    workload: k8s_openapi::api::apps::v1::StatefulSet,
}

struct ApiFixture {
    address: SocketAddr,
    stop: Arc<AtomicBool>,
    exchange: Arc<Mutex<Exchange>>,
    server: Option<thread::JoinHandle<()>>,
}

impl ApiFixture {
    fn new(deployment: &Deployment, fault: Fault, command: &'static str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let config = workloads::configuration(deployment).unwrap();
        let mut workload = workloads::controller_workload(deployment, &config);
        workload.metadata.uid = Some("00000000-0000-0000-0000-000000000080".into());
        workload.metadata.resource_version = Some("7".into());
        workload.metadata.generation = Some(1);
        let spec = workload.spec.as_mut().unwrap();
        if command.ends_with("-once") || matches!(fault, Fault::Maintenance) {
            spec.template.spec.as_mut().unwrap().containers[0].command =
                Some(MAINTENANCE_COMMAND.map(String::from).to_vec());
        }
        if matches!(fault, Fault::WrongImage) {
            spec.template.spec.as_mut().unwrap().containers[0].image =
                Some("unselected-image".into());
        }
        if matches!(fault, Fault::Stopped) {
            spec.replicas = Some(0);
        }
        workload.status = Some(
            serde_json::from_value(json!({
                "replicas":spec.replicas.unwrap_or(1), "observedGeneration":1
            }))
            .unwrap(),
        );
        let exchange = Arc::new(Mutex::new(Exchange {
            workload,
            ..Exchange::default()
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let state = exchange.clone();
        let stopped = stop.clone();
        let deployment = deployment.clone();
        let server = thread::spawn(move || {
            let mut connections = Vec::new();
            for socket in listener.incoming() {
                let socket = socket.unwrap();
                if stopped.load(Ordering::Acquire) {
                    break;
                }
                let deployment = deployment.clone();
                let state = state.clone();
                connections.push(thread::spawn(move || {
                    respond(socket, &deployment, fault, &state, command);
                }));
            }
            for connection in connections {
                connection.join().unwrap();
            }
        });
        Self {
            address,
            stop,
            exchange,
            server: Some(server),
        }
    }

    fn client(&self, deployment: &Deployment) -> KubernetesClient {
        let _entered = executor().unwrap().enter();
        let config = Config::new(format!("http://{}", self.address).parse().unwrap());
        KubernetesClient::with_test_api(
            deployment.runtime_id.clone(),
            Client::try_from(config).unwrap(),
        )
    }
}

impl Drop for ApiFixture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = TcpStream::connect(self.address);
        let result = self.server.take().unwrap().join();
        if !thread::panicking() {
            result.unwrap();
        }
    }
}

fn respond(
    socket: TcpStream,
    deployment: &Deployment,
    fault: Fault,
    state: &Mutex<Exchange>,
    command: &str,
) {
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    socket
        .set_write_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut reader = BufReader::new(socket);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap().to_owned();
    let uri: http::Uri = parts.next().unwrap().parse().unwrap();
    let mut key = None;
    let mut content_length = 0;
    loop {
        line.clear();
        reader.read_line(&mut line).unwrap();
        if line == "\r\n" {
            break;
        }
        let (name, value) = line.split_once(':').unwrap();
        if name.eq_ignore_ascii_case("sec-websocket-key") {
            key = Some(value.trim().to_owned());
        } else if name.eq_ignore_ascii_case("content-length") {
            content_length = value.trim().parse().unwrap();
        }
    }
    let mut request_body = vec![0; content_length];
    reader.read_exact(&mut request_body).unwrap();
    let mut socket = reader.into_inner();
    let system = deployment.system_namespace.name.as_str();
    if uri.path() == format!("/api/v1/namespaces/{system}/pods/controller-0/exec") {
        assert_eq!(method, "GET");
        let query = uri.query().unwrap();
        assert!(query.contains("container=controller"));
        assert!(query.contains("stdin=true") && query.contains("stdout=true"));
        assert!(query.contains("stderr=true"));
        assert!(!query.contains("tty=true"));
        assert_eq!(
            query.matches("command=").count(),
            match command {
                "admin" => 6,
                "request" => 2,
                _ => 4,
            }
        );
        assert!(
            query
                .split('&')
                .any(|part| part == format!("command={command}"))
        );
        assert!(query.contains("command=%2Fusr%2Flocal%2Fbin%2Fspacesuit-runtime-controller"));
        if command == "admin" {
            assert!(
                query.contains("command=%2Frun%2Fspacesuit-runtime-controller-admin%2Fadmin.sock")
            );
        }
        if command != "request" {
            assert!(query.contains("command=--deployment"));
            assert!(query.contains("command=%2Fetc%2Fspacesuit%2Fdeployment%2Fdeployment.json"));
        }
        state.lock().unwrap().execs += 1;
        let accept = tungstenite::handshake::derive_accept_key(key.unwrap().as_bytes());
        write!(socket, "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\nSec-WebSocket-Protocol: v5.channel.k8s.io\r\n\r\n").unwrap();
        let mut stream = WebSocket::from_raw_socket(socket, Role::Server, None);
        loop {
            let bytes = match stream.read() {
                Ok(Message::Binary(bytes)) => bytes,
                _ if matches!(
                    fault,
                    Fault::ReplacedNamespaceBeforeInput | Fault::ReplacedContainerBeforeInput
                ) =>
                {
                    return;
                }
                other => panic!("binary input: {other:?}"),
            };
            if bytes.as_ref() == [255, 0] {
                break;
            }
            assert_eq!(bytes[0], 0);
            state.lock().unwrap().input.extend_from_slice(&bytes[1..]);
        }
        state.lock().unwrap().finished = true;
        if matches!(fault, Fault::LostReply) {
            stream.close(None).unwrap();
        } else {
            stream
                .send(Message::binary(
                    [&[1][..], b"{\"kind\":\"shutting-down\"}"].concat(),
                ))
                .unwrap();
            stream
                .send(Message::binary([&[2][..], b"bounded diagnostic"].concat()))
                .unwrap();
            stream
                .send(Message::binary(
                    [&[3][..], br#"{"status":"Success"}"#].concat(),
                ))
                .unwrap();
        }
        return;
    }
    // Recovery may patch only the installed exact Controller StatefulSet.
    let mut state = state.lock().unwrap();
    let completed = state.finished;
    let opened = state.execs > 0;
    if method == "GET" {
        state.metadata_gets += 1;
    } else {
        assert_eq!(method, "PATCH");
        assert_eq!(
            uri.path(),
            format!("/apis/apps/v1/namespaces/{system}/statefulsets/controller")
        );
        let mut workload: k8s_openapi::api::apps::v1::StatefulSet =
            serde_json::from_slice(&request_body).unwrap();
        workload.status = Some(
            serde_json::from_value(json!({
                "replicas":workload.spec.as_ref().unwrap().replicas.unwrap_or(1),
                "observedGeneration":workload.metadata.generation.unwrap()
            }))
            .unwrap(),
        );
        state.workload = workload;
        state.patches += 1;
    }
    let mut code = "200 OK";
    let value = if matches!(fault, Fault::Forbidden) {
        code = "403 Forbidden";
        json!({"apiVersion":"v1", "kind":"Status", "code":403, "status":"Failure", "reason":"Forbidden"})
    } else if let Some(namespace) = [
        &deployment.system_namespace,
        &deployment.workload_namespace,
        &deployment.network_engine.namespace,
    ]
    .into_iter()
    .find(|namespace| uri.path() == format!("/api/v1/namespaces/{}", namespace.name.as_str()))
    {
        let uid = if (completed && matches!(fault, Fault::ReplacedNamespace))
            || (opened && matches!(fault, Fault::ReplacedNamespaceBeforeInput))
        {
            "00000000-0000-0000-0000-000000000099"
        } else {
            namespace.uid.as_str()
        };
        let mut namespace = json!({"apiVersion":"v1", "kind":"Namespace", "metadata":{"name":namespace.name, "uid":uid}});
        if matches!(fault, Fault::Removing) {
            namespace["metadata"]["annotations"] = json!({"spacesuit.dev/removing":"true"});
        }
        namespace
    } else {
        let mut workload = state.workload.clone();
        if completed && matches!(fault, Fault::ResumedServer) {
            workload
                .spec
                .as_mut()
                .unwrap()
                .template
                .spec
                .as_mut()
                .unwrap()
                .containers[0]
                .command = Some(CONTROLLER_COMMAND.map(String::from).to_vec());
        }
        if uri.path() == format!("/apis/apps/v1/namespaces/{system}/statefulsets/controller") {
            serde_json::to_value(workload).unwrap()
        } else {
            assert_eq!(
                uri.path(),
                format!("/api/v1/namespaces/{system}/pods/controller-0")
            );
            state.pod_reads += 1;
            if workload.spec.as_ref().unwrap().replicas == Some(0) {
                code = "404 Not Found";
                json!({"apiVersion":"v1", "kind":"Status", "code":404, "status":"Failure", "reason":"NotFound"})
            } else {
                let mut pod = serde_json::to_value(workload.spec.unwrap().template).unwrap();
                if matches!(fault, Fault::ServingPod) {
                    pod["spec"]["containers"][0]["command"] = json!(CONTROLLER_COMMAND);
                }
                pod["apiVersion"] = "v1".into();
                pod["kind"] = "Pod".into();
                pod["metadata"]["name"] = "controller-0".into();
                pod["metadata"]["namespace"] = system.into();
                pod["metadata"]["uid"] = if completed && matches!(fault, Fault::ReplacedPod) {
                    "00000000-0000-0000-0000-000000000099"
                } else if state.patches > 0
                    || (matches!(fault, Fault::Starting) && state.pod_reads > 1)
                {
                    "00000000-0000-0000-0000-000000000082"
                } else {
                    "00000000-0000-0000-0000-000000000081"
                }
                .into();
                pod["metadata"]["ownerReferences"] = json!([{"apiVersion":"apps/v1", "kind":"StatefulSet", "name":"controller", "uid":"00000000-0000-0000-0000-000000000080", "controller":true}]);
                if matches!(fault, Fault::ForeignPod) {
                    pod["metadata"]["ownerReferences"][0]["uid"] =
                        "00000000-0000-0000-0000-000000000099".into();
                }
                pod["spec"]["nodeName"] = "worker".into();
                pod["status"] = json!({"containerStatuses":[{"name":"controller", "containerID":"containerd://selected", "image":"fixture", "imageID":"fixture", "ready":true, "restartCount":0, "state":{"running":{}}}]});
                if opened && matches!(fault, Fault::ReplacedContainerBeforeInput) {
                    pod["status"]["containerStatuses"][0]["containerID"] =
                        "containerd://replacement".into();
                }
                if matches!(fault, Fault::Starting) && state.pod_reads == 1 {
                    pod["status"]["containerStatuses"][0]["ready"] = false.into();
                }
                if matches!(fault, Fault::Unhealthy) {
                    pod["status"]["containerStatuses"][0]["state"] =
                        json!({"terminated":{"exitCode":1}});
                }
                pod
            }
        }
    };
    let body = serde_json::to_vec(&value).unwrap();
    write!(socket, "HTTP/1.1 {code}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
    socket.write_all(&body).unwrap();
}

#[test]
fn native_admin_delivers_binary_input_and_eof_through_the_fixed_socket_adapter() {
    let deployment: Deployment = serde_json::from_value(crate::test_support::deployment()).unwrap();
    let fixture = ApiFixture::new(&deployment, Fault::None, "admin");
    let client = fixture.client(&deployment);
    let input: Vec<u8> = (0..=255).cycle().take(2 * 1024 * 1024).collect();
    let result = client
        .exchange_controller_admin(
            &deployment,
            Zeroizing::new(input.clone()),
            true,
            CancellationToken::default(),
        )
        .unwrap();
    assert_eq!(result.exit_code, Some(0));
    assert_eq!(result.stdout, br#"{"kind":"shutting-down"}"#);
    assert_eq!(result.stderr, b"bounded diagnostic");
    let exchange = fixture.exchange.lock().unwrap();
    assert_eq!(exchange.execs, 1);
    assert_eq!(exchange.input, input);
}

#[test]
fn changed_identity_and_reply_loss_stay_uncertain_without_transport_replay() {
    let deployment: Deployment = serde_json::from_value(crate::test_support::deployment()).unwrap();
    for fault in [
        Fault::LostReply,
        Fault::ReplacedPod,
        Fault::ReplacedNamespace,
    ] {
        let fixture = ApiFixture::new(&deployment, fault, "admin");
        let error = fixture
            .client(&deployment)
            .exchange_controller_admin(
                &deployment,
                Zeroizing::new(b"opaque private input".to_vec()),
                false,
                CancellationToken::default(),
            )
            .unwrap_err();
        assert!(error.may_have_mutated);
        assert!(!spacesuit_core::backend::ProviderFailure::from(error).retryable);
        assert_eq!(fixture.exchange.lock().unwrap().execs, 1);
    }
}

#[test]
fn foreign_or_unreadable_installation_receives_no_private_input() {
    let deployment: Deployment = serde_json::from_value(crate::test_support::deployment()).unwrap();
    for fault in [Fault::ForeignPod, Fault::Forbidden] {
        let fixture = ApiFixture::new(&deployment, fault, "admin");
        let error = fixture
            .client(&deployment)
            .exchange_controller_admin(
                &deployment,
                Zeroizing::new(b"opaque private input".to_vec()),
                false,
                CancellationToken::default(),
            )
            .unwrap_err();
        assert!(!error.may_have_mutated);
        assert_eq!(fixture.exchange.lock().unwrap().execs, 0);
    }
}

#[test]
fn offline_administration_uses_the_retained_target_without_a_serving_controller() {
    // K27: the same binary and generated deployment, private stdin and exact Pod.
    let deployment: Deployment = serde_json::from_value(crate::test_support::deployment()).unwrap();
    for command in ["admin-once", "request-once"] {
        let fixture = ApiFixture::new(&deployment, Fault::None, command);
        let client = fixture.client(&deployment);
        let body = Zeroizing::new(b"private one-shot operation".to_vec());
        let result = if command == "admin-once" {
            client.exchange_controller_admin_once(&deployment, body, CancellationToken::default())
        } else {
            client.exchange_controller_request_once(&deployment, body, CancellationToken::default())
        }
        .unwrap();
        assert_eq!(result.exit_code, Some(0));
        assert_eq!(
            fixture.exchange.lock().unwrap().input,
            b"private one-shot operation"
        );
    }
}

#[test]
fn cleanup_rejects_a_serving_or_stale_pod_before_sending_input() {
    let deployment: Deployment = serde_json::from_value(crate::test_support::deployment()).unwrap();
    for (command, fault) in [("admin", Fault::None), ("admin-once", Fault::ServingPod)] {
        let fixture = ApiFixture::new(&deployment, fault, command);
        let error = fixture
            .client(&deployment)
            .exchange_controller_admin_once(
                &deployment,
                Zeroizing::new(b"private cleanup".to_vec()),
                CancellationToken::default(),
            )
            .unwrap_err();
        assert!(!error.may_have_mutated);
        assert_eq!(fixture.exchange.lock().unwrap().execs, 0);
    }
}

#[test]
fn changed_controller_mode_leaves_cleanup_uncertain_without_replay() {
    let deployment: Deployment = serde_json::from_value(crate::test_support::deployment()).unwrap();
    let fixture = ApiFixture::new(&deployment, Fault::ResumedServer, "admin-once");
    let error = fixture
        .client(&deployment)
        .exchange_controller_admin_once(
            &deployment,
            Zeroizing::new(b"private cleanup".to_vec()),
            CancellationToken::default(),
        )
        .unwrap_err();
    assert!(error.may_have_mutated);
    assert_eq!(fixture.exchange.lock().unwrap().execs, 1);
}

#[test]
fn serving_exchange_reuses_healthy_selection_and_starts_only_when_allowed() {
    let deployment: Deployment = serde_json::from_value(crate::test_support::deployment()).unwrap();
    for (fault, expected_patches) in [
        (Fault::None, 0),
        (Fault::Starting, 0),
        (Fault::Stopped, 1),
        (Fault::Maintenance, 2),
    ] {
        let fixture = ApiFixture::new(&deployment, fault, "request");
        let result = fixture
            .client(&deployment)
            .exchange_controller_request(
                &deployment,
                Zeroizing::new(b"private control request".to_vec()),
                true,
                CancellationToken::default(),
            )
            .unwrap();
        assert_eq!(result.exit_code, Some(0));
        let exchange = fixture.exchange.lock().unwrap();
        assert_eq!(exchange.patches, expected_patches, "{fault:?}");
        assert_eq!(exchange.execs, 1);
        assert_eq!(exchange.input, b"private control request");
        if matches!(fault, Fault::None) {
            assert!(
                exchange.metadata_gets <= 20,
                "healthy exchange reads: {}",
                exchange.metadata_gets
            );
        }
    }
}

#[test]
fn read_only_and_one_shot_exchanges_do_not_start_a_controller() {
    let deployment: Deployment = serde_json::from_value(crate::test_support::deployment()).unwrap();
    for fault in [Fault::Stopped, Fault::Maintenance] {
        let fixture = ApiFixture::new(&deployment, fault, "request");
        let result = fixture.client(&deployment).exchange_controller_request(
            &deployment,
            Zeroizing::new(b"private query".to_vec()),
            false,
            CancellationToken::default(),
        );
        assert!(result.is_err());
        let exchange = fixture.exchange.lock().unwrap();
        assert_eq!(exchange.patches, 0);
        assert_eq!(exchange.execs, 0);
    }
    let fixture = ApiFixture::new(&deployment, Fault::Stopped, "request-once");
    let result = fixture
        .client(&deployment)
        .exchange_controller_request_once(
            &deployment,
            Zeroizing::new(b"private offline query".to_vec()),
            CancellationToken::default(),
        );
    assert!(result.is_err());
    assert_eq!(fixture.exchange.lock().unwrap().patches, 0);
    assert_eq!(fixture.exchange.lock().unwrap().execs, 0);
}

#[test]
fn healthy_exchange_keeps_setup_guard_pin_and_unhealthy_rejection() {
    let deployment: Deployment = serde_json::from_value(crate::test_support::deployment()).unwrap();
    for fault in [Fault::Removing, Fault::WrongImage, Fault::Unhealthy] {
        let fixture = ApiFixture::new(&deployment, fault, "admin");
        let error = fixture
            .client(&deployment)
            .exchange_controller_admin(
                &deployment,
                Zeroizing::new(b"private mutation".to_vec()),
                true,
                CancellationToken::default(),
            )
            .unwrap_err();
        assert!(!error.may_have_mutated);
        let exchange = fixture.exchange.lock().unwrap();
        assert_eq!(exchange.patches, 0);
        assert_eq!(exchange.execs, 0);
        assert!(exchange.input.is_empty());
    }
}

#[test]
fn namespace_or_container_replacement_after_upgrade_receives_no_input() {
    let deployment: Deployment = serde_json::from_value(crate::test_support::deployment()).unwrap();
    for fault in [
        Fault::ReplacedNamespaceBeforeInput,
        Fault::ReplacedContainerBeforeInput,
    ] {
        let fixture = ApiFixture::new(&deployment, fault, "admin");
        let result = fixture.client(&deployment).exchange_controller_admin(
            &deployment,
            Zeroizing::new(b"private mutation".to_vec()),
            true,
            CancellationToken::default(),
        );
        assert!(result.is_err());
        let exchange = fixture.exchange.lock().unwrap();
        assert_eq!(exchange.execs, 1);
        assert!(exchange.input.is_empty());
        assert_eq!(exchange.patches, 0);
    }
}
