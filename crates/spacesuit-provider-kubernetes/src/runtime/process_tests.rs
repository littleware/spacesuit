use super::*;
use crate::runtime::boot::admission_tests::{admitted_resources, drifted_resources};
use serde_json::json;
use spacesuit_admission_supervisor::{ProcessObservation, SecurityFacts};
use spacesuit_core::{
    backend::RuntimeConnection,
    host_control::{AdmissionObservation, ObservationLoss},
    process::{
        CancellationToken, NativeProcessTermination, SupervisedTermination, SupervisionLimits,
        supervise_process,
    },
};
use std::{
    convert::Infallible,
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
};
use tungstenite::{Message, WebSocket, protocol::Role};

fn inspection(resources: &KubernetesResourceSet, runtime: &Digest) -> Inspection {
    let primary = &resources.physical().unwrap().primary;
    Inspection {
        admission_nonce_digest: primary.admission_nonce_digest.to_string(),
        supervisor_identity_digest: primary.supervisor_identity_digest.to_string(),
        state: AdmissionState::Open,
        complete: true,
        app_server_processes: vec![ProcessObservation {
            pid: 123,
            start_time_ticks: 456,
            runtime_artifact_digest: runtime.to_string(),
        }],
        process_generation: 7,
        security: SecurityFacts {
            uid: 1000,
            gid: 1000,
            root_is_mapped: true,
            no_new_privileges: true,
            seccomp_mode: 2,
            effective_capabilities: 0,
            permitted_capabilities: 0,
            bounding_capabilities: 0,
        },
    }
}

#[test]
fn retained_admission_allows_degraded_continuation_and_refuses_revocation_or_drift() {
    let resources = admitted_resources();
    for observation in [
        AdmissionObservation::Healthy,
        AdmissionObservation::Degraded(ObservationLoss::EngineUnavailable),
        AdmissionObservation::Stopped,
        AdmissionObservation::Revoked,
    ] {
        let mut admission = resources.admission_snapshot().unwrap().clone();
        admission.observation = observation;
        let observed = resources.clone().with_admission(Some(admission)).unwrap();
        assert_eq!(
            require_retained_admission(&observed).is_ok(),
            matches!(
                observation,
                AdmissionObservation::Healthy | AdmissionObservation::Degraded(_)
            )
        );
    }
    assert!(require_retained_admission(&resources.with_admission(None).unwrap()).is_err());
    assert!(require_retained_admission(&drifted_resources()).is_err());
}

#[test]
fn never_started_boot_allows_current_initialization_but_not_retained_access() {
    let resources = admitted_resources();
    let mut primary = inspection(&resources, &Digest::of_text("accepted-runtime"));
    primary.process_generation = 0;
    primary.app_server_processes.clear();
    for observation in [
        AdmissionObservation::Healthy,
        AdmissionObservation::Degraded(ObservationLoss::ApiUnavailable),
    ] {
        let mut admission = resources.admission_snapshot().unwrap().clone();
        admission.observation = observation;
        let resources = resources.clone().with_admission(Some(admission)).unwrap();
        assert!(require_retained_admission(&resources).is_ok());
        assert!(require_primary_access(&resources, &primary, RuntimeTransportAccess::New).is_ok());
        assert!(
            require_primary_access(&resources, &primary, RuntimeTransportAccess::Retained).is_err()
        );
        let mut drained = primary.clone();
        drained.process_generation = 7;
        assert!(
            require_primary_access(&resources, &drained, RuntimeTransportAccess::Retained).is_ok()
        );
    }
    for fault in ["closed", "incomplete", "nonce", "supervisor"] {
        let mut changed = primary.clone();
        match fault {
            "closed" => changed.state = AdmissionState::Closed,
            "incomplete" => changed.complete = false,
            "nonce" => changed.admission_nonce_digest = Digest::of_text("different").to_string(),
            "supervisor" => {
                changed.supervisor_identity_digest = Digest::of_text("different").to_string();
            }
            _ => unreachable!(),
        }
        assert!(
            require_primary_access(&resources, &changed, RuntimeTransportAccess::New).is_err(),
            "{fault}"
        );
    }
}

#[test]
fn retained_process_binds_generation_instance_runtime_and_exact_boot() {
    let resources = admitted_resources();
    let runtime = Digest::of_text("accepted-runtime");
    let instance = Id::new(format!("app-server-{}", resources.environment_id())).unwrap();
    let primary = inspection(&resources, &runtime);
    assert!(matches_boot(&resources, &primary));
    let process = retained_process(&resources, &instance, &runtime, 7, &primary)
        .unwrap()
        .unwrap();
    assert_eq!(process.pid, Some(123));
    assert_eq!(process.process_generation, 7);
    assert_eq!(
        process.primary_container_id,
        resources.primary_ownership().resource_id
    );
    for generation in [0, 6, 8] {
        assert!(retained_process(&resources, &instance, &runtime, generation, &primary).is_err());
    }
    assert!(
        retained_process(
            &resources,
            &Id::new("other").unwrap(),
            &runtime,
            7,
            &primary
        )
        .is_err()
    );
    assert!(
        retained_process(
            &resources,
            &instance,
            &Digest::of_text("different"),
            7,
            &primary
        )
        .is_err()
    );
    let mut changed = primary.clone();
    changed.admission_nonce_digest = Digest::of_text("new-boot").to_string();
    assert!(!matches_boot(&resources, &changed));
    changed = primary.clone();
    changed.supervisor_identity_digest = Digest::of_text("new-supervisor").to_string();
    assert!(!matches_boot(&resources, &changed));
    changed = primary.clone();
    changed
        .app_server_processes
        .push(changed.app_server_processes[0].clone());
    assert!(retained_process(&resources, &instance, &runtime, 7, &changed).is_err());
    changed.app_server_processes.clear();
    assert_eq!(
        retained_process(&resources, &instance, &runtime, 7, &changed).unwrap(),
        None
    );
    changed.process_generation += 1;
    assert!(retained_process(&resources, &instance, &runtime, 7, &changed).is_err());
}

#[test]
fn status_and_restart_require_owned_scaled_down_workload_and_confirmed_pod_absence() {
    // A missing Pod alone is unknown, including replacement/transition races.
    for (kind, fault) in ["status", "running", "configured-exec"]
        .into_iter()
        .flat_map(|kind| {
            [
                "none",
                "replicas",
                "workload-owner",
                "pod-returned",
                "forbidden",
                "unavailable",
                "namespace",
            ]
            .into_iter()
            .map(move |fault| (kind, fault))
        })
        .chain([
            ("environment", "none"),
            ("environment", "pod-returned"),
            ("environment", "namespace"),
        ])
    {
        let resources = admitted_resources();
        let deployment: Deployment =
            serde_json::from_value(crate::test_support::deployment()).unwrap();
        let workload = handle(
            &resources,
            ResourceKind::StatefulSet,
            ResourceScope::Compute,
        )
        .unwrap();
        let metadata_for = |resource: &crate::ResourceHandle| {
            let mut metadata = super::super::objects::metadata(
                &deployment,
                &resource.owner,
                resource.scope,
                &resource.intent_digest,
            );
            metadata.name = Some(resource.name.as_str().to_owned());
            metadata.uid = Some(resource.uid.as_str().to_owned());
            metadata.resource_version = Some("42".into());
            metadata
        };
        let mut metadata = metadata_for(workload);
        metadata.generation = Some(1);
        if fault == "workload-owner" {
            metadata.uid = Some("00000000-0000-0000-0000-000000000099".into());
        }
        let workload_body = json!({"apiVersion":"apps/v1", "kind":"StatefulSet", "metadata":metadata,
            "spec":{"replicas":if fault == "replicas" {1} else {0}, "selector":{"matchLabels":{}}, "serviceName":"environment", "template":{"metadata":{},"spec":{"containers":[]}}},
            "status":{"replicas":0,"observedGeneration":1}});
        let namespaces = [
            deployment.system_namespace.clone(),
            deployment.workload_namespace.clone(),
            deployment.network_engine.namespace.clone(),
        ];
        let absence_confirmed = AtomicBool::new(false);
        let pod_reads = AtomicUsize::new(0);
        let workload_path = format!(
            "/apis/apps/v1/namespaces/{}/statefulsets/{}",
            deployment.workload_namespace.name.as_str(),
            workload.name.as_str()
        );
        let pod = handle(&resources, ResourceKind::Pod, ResourceScope::Compute).unwrap();
        let pod_path = format!(
            "/api/v1/namespaces/{}/pods/{}",
            deployment.workload_namespace.name.as_str(),
            pod.name.as_str()
        );
        let returned_pod = json!({"apiVersion":"v1","kind":"Pod","metadata":metadata_for(pod)});
        let retained_objects = resources
            .handles()
            .iter()
            .filter_map(|resource| {
                let (collection, object_kind) = match resource.kind {
                    ResourceKind::PersistentVolumeClaim => {
                        ("persistentvolumeclaims", "PersistentVolumeClaim")
                    }
                    ResourceKind::Service => ("services", "Service"),
                    _ => return None,
                };
                Some((
                    format!(
                        "/api/v1/namespaces/{}/{collection}/{}",
                        deployment.workload_namespace.name.as_str(),
                        resource.name.as_str()
                    ),
                    json!({"apiVersion":"v1","kind":object_kind,"metadata":metadata_for(resource)}),
                ))
            })
            .collect::<Vec<_>>();
        let service = tower::service_fn(move |request: http::Request<kube::client::Body>| {
            assert_eq!(request.method(), http::Method::GET);
            let path = request.uri().path();
            let (status, body) = if let Some(namespace) = namespaces
                .iter()
                .find(|namespace| path == format!("/api/v1/namespaces/{}", namespace.name.as_str()))
            {
                let uid = if fault == "namespace" && absence_confirmed.load(Ordering::Relaxed) {
                    "00000000-0000-0000-0000-000000000099"
                } else {
                    namespace.uid.as_str()
                };
                (
                    200,
                    json!({"apiVersion":"v1","kind":"Namespace","metadata":{"name":namespace.name,"uid":uid}}),
                )
            } else if path == workload_path {
                (200, workload_body.clone())
            } else if let Some((_, body)) = retained_objects
                .iter()
                .find(|(expected, _)| expected == path)
            {
                (200, body.clone())
            } else {
                assert_eq!(path, pod_path);
                let count = pod_reads.fetch_add(1, Ordering::Relaxed);
                if count > 0 {
                    absence_confirmed.store(true, Ordering::Relaxed);
                }
                if fault == "pod-returned" && count > 0 {
                    (200, returned_pod.clone())
                } else {
                    let (code, reason) = match fault {
                        "forbidden" => (403, "Forbidden"),
                        "unavailable" => (503, "ServiceUnavailable"),
                        _ => (404, "NotFound"),
                    };
                    (
                        code,
                        json!({"apiVersion":"v1","kind":"Status","status":"Failure","reason":reason,"code":code}),
                    )
                }
            };
            let response = http::Response::builder()
                .status(status)
                .body(kube::client::Body::from(serde_json::to_vec(&body).unwrap()))
                .unwrap();
            async move { Ok::<_, Infallible>(response) }
        });
        let client = {
            let _entered = crate::client::executor().unwrap().enter();
            KubernetesClient::with_test_api(
                deployment.runtime_id.clone(),
                kube::Client::new(service, "unused"),
            )
        };
        let provider = KubernetesRuntimeProvider::new(client, deployment).unwrap();
        let request = AppServerRequest::new(
            resources.clone(),
            Id::new(format!("app-server-{}", resources.environment_id())).unwrap(),
            7,
            Digest::of_text("accepted-runtime"),
        )
        .unwrap();
        let result = match kind {
            "running" => provider
                .observe_running_app_server(
                    &request.resources,
                    &request.instance_id,
                    &request.runtime_digest,
                    request.process_generation,
                )
                .map(|process| assert!(process.is_none())),
            "status" => provider.observe_environment_status(&request).map(|status| {
                assert!(!status.compute_running);
                assert_eq!(status.app_server_running, Some(false));
            }),
            "configured-exec" => provider
                .spawn_configured_exec(&request, &["/bin/printf".into(), "bounded-output".into()])
                .map(|execution| assert!(execution.is_none())),
            "environment" => provider
                .observe_environment(&resources)
                .map(|observed| assert!(observed.compute_stopped())),
            _ => unreachable!(),
        };
        if fault == "none" {
            result.unwrap();
        } else if kind == "environment" && fault == "pod-returned" {
            assert_eq!(
                result.unwrap_err().reason,
                KubernetesReason::FencingRequired
            );
        } else {
            assert!(
                result.is_err(),
                "{fault} must remain unknown ({kind} observation)"
            );
        }
    }
}

#[derive(Default)]
struct PrimaryExchange {
    namespaces: usize,
    pods: usize,
    execs: usize,
    completed: bool,
    namespace_changed: bool,
    stdin: Vec<u8>,
    input_checks: Option<(usize, usize)>,
    stop: bool,
}

struct PrimaryApi {
    address: SocketAddr,
    state: Arc<Mutex<PrimaryExchange>>,
    server: Option<thread::JoinHandle<()>>,
}

const SSH_RESPONSE: &[u8] = b"SSH-2.0-fixture\r\n\0\xff\x01\x80";

impl PrimaryApi {
    fn new(
        deployment: &Deployment,
        request: &AppServerRequest<KubernetesResourceSet>,
        fault: &'static str,
        command: &'static str,
    ) -> Self {
        let resources = &request.resources;
        let recorded = handle(resources, ResourceKind::Pod, ResourceScope::Compute).unwrap();
        let physical = resources.physical().unwrap();
        let mut metadata = super::super::objects::metadata(
            deployment,
            &recorded.owner,
            recorded.scope,
            &recorded.intent_digest,
        );
        metadata.name = Some(recorded.name.as_str().to_owned());
        metadata.uid = Some(recorded.uid.as_str().to_owned());
        metadata.resource_version = Some("42".into());
        let pod = json!({"apiVersion":"v1","kind":"Pod","metadata":metadata,
            "spec":{"nodeName":"worker","containers":[{"name":"environment","image":"fixture"}]},
            "status":{"containerStatuses":[{"name":"environment","containerID":physical.container_id,
                "image":"fixture","imageID":"fixture","ready":true,"restartCount":physical.restart_count,"state":{"running":{}}}]}});
        let primary = serde_json::to_vec(&inspection(resources, &request.runtime_digest)).unwrap();
        let arguments = match command {
            "inspect-primary" => vec![EXECUTABLE.into(), command.into()],
            "exec-start" | "exec-start-configured" | "ssh-relay" => {
                let mut argv = vec![
                    EXECUTABLE.into(),
                    if command == "ssh-relay" {
                        "exec-start"
                    } else {
                        command
                    }
                    .into(),
                    physical.primary.admission_nonce_digest.to_string(),
                    physical.primary.supervisor_identity_digest.to_string(),
                ];
                if command == "exec-start-configured" {
                    argv.extend([
                        request.process_generation.to_string(),
                        request.runtime_digest.to_string(),
                    ]);
                }
                argv.extend(if command == "ssh-relay" {
                    ["--", EXECUTABLE, "ssh-relay"].map(str::to_owned)
                } else {
                    ["--", "/bin/printf", "bounded-output"].map(str::to_owned)
                });
                argv
            }
            _ => unreachable!(),
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let state = Arc::new(Mutex::new(PrimaryExchange::default()));
        let exchange = state.clone();
        let facts = Arc::new((deployment.clone(), pod, primary, arguments));
        let server = thread::spawn(move || {
            // An open exec waits while kube-rs makes its post-upgrade Pod GET.
            let mut connections = Vec::new();
            for socket in listener.incoming() {
                let socket = socket.unwrap();
                if exchange.lock().unwrap().stop {
                    break;
                }
                let (facts, exchange) = (facts.clone(), exchange.clone());
                connections.push(thread::spawn(move || {
                    serve_primary(
                        socket,
                        &facts.0,
                        facts.1.clone(),
                        &facts.2,
                        &facts.3,
                        fault,
                        &exchange,
                    )
                }));
            }
            for connection in connections {
                connection.join().unwrap();
            }
        });
        Self {
            address,
            state,
            server: Some(server),
        }
    }

    fn client(&self, deployment: &Deployment) -> KubernetesClient {
        let _entered = crate::client::executor().unwrap().enter();
        let config = kube::Config::new(format!("http://{}", self.address).parse().unwrap());
        KubernetesClient::with_test_api(
            deployment.runtime_id.clone(),
            kube::Client::try_from(config).unwrap(),
        )
    }

    fn counts(&self) -> (usize, usize, usize) {
        let state = self.state.lock().unwrap();
        (state.namespaces, state.pods, state.execs)
    }
}

impl Drop for PrimaryApi {
    fn drop(&mut self) {
        self.state.lock().unwrap().stop = true;
        let _ = TcpStream::connect(self.address);
        let result = self.server.take().unwrap().join();
        if !thread::panicking() {
            result.unwrap();
        }
    }
}

fn serve_primary(
    socket: TcpStream,
    deployment: &Deployment,
    mut pod: serde_json::Value,
    primary: &[u8],
    arguments: &[String],
    fault: &str,
    exchange: &Mutex<PrimaryExchange>,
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
    assert_eq!(parts.next(), Some("GET"));
    let uri: http::Uri = parts.next().unwrap().parse().unwrap();
    let mut key = None;
    loop {
        line.clear();
        assert!(reader.read_line(&mut line).unwrap() > 0);
        if line == "\r\n" {
            break;
        }
        let (name, value) = line.split_once(':').unwrap();
        if name.eq_ignore_ascii_case("sec-websocket-key") {
            key = Some(value.trim().to_owned());
        }
    }
    let mut socket = reader.into_inner();
    let pod_path = format!(
        "/api/v1/namespaces/{}/pods/{}",
        deployment.workload_namespace.name.as_str(),
        pod["metadata"]["name"].as_str().unwrap()
    );
    if uri.path() == format!("{pod_path}/exec") {
        let query = uri.query().unwrap();
        assert!(
            query.contains("container=environment")
                && query.contains("stdin=true")
                && query.contains("stdout=true")
                && query.contains("stderr=true")
        );
        assert!(!query.contains("tty=true"));
        let commands: Vec<_> = query
            .split('&')
            .filter_map(|part| part.strip_prefix("command="))
            .collect();
        let expected: Vec<_> = arguments
            .iter()
            .map(|argument| argument.replace('/', "%2F").replace(':', "%3A"))
            .collect();
        assert_eq!(commands, expected);
        let native = matches!(
            arguments[1].as_str(),
            "exec-start" | "exec-start-configured"
        );
        {
            let mut state = exchange.lock().unwrap();
            state.execs += 1;
            state.completed = false;
        }
        let accept = tungstenite::handshake::derive_accept_key(key.unwrap().as_bytes());
        write!(socket, "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\nSec-WebSocket-Protocol: v5.channel.k8s.io\r\n\r\n").unwrap();
        let mut stream = WebSocket::from_raw_socket(socket, Role::Server, None);
        if native {
            if fault == "missing-prefix" {
                stream
                    .send(Message::binary(
                        [&[3][..], br#"{"status":"Success"}"#].concat(),
                    ))
                    .unwrap();
                return;
            }
            // NativeExecution waits for the identity before exposing stdin.
            // Send it before post-upgrade checks so those checks guard input.
            let pid: u32 = if matches!(fault, "zero-prefix" | "zero-pid") {
                0
            } else {
                123
            };
            let start: u64 = if matches!(fault, "zero-prefix" | "zero-start") {
                0
            } else {
                456
            };
            let sent = stream.send(Message::binary(
                [&[1][..], &pid.to_be_bytes(), &start.to_be_bytes()].concat(),
            ));
            if sent.is_err() && fault.ends_with("-upgrade") {
                return;
            }
            sent.unwrap();
            if matches!(fault, "zero-prefix" | "zero-pid" | "zero-start") {
                let _ = stream.send(Message::binary(
                    [&[3][..], br#"{"status":"Success"}"#].concat(),
                ));
                return;
            }
        }
        loop {
            match stream.read() {
                Ok(Message::Binary(bytes)) if bytes.as_ref() == [255, 0] => break,
                Ok(Message::Binary(bytes)) if native => {
                    assert_eq!(bytes.first(), Some(&0));
                    let mut state = exchange.lock().unwrap();
                    if bytes.len() > 1 {
                        let checks = (state.namespaces, state.pods);
                        state.input_checks.get_or_insert(checks);
                        state.stdin.extend_from_slice(&bytes[1..]);
                    }
                }
                Ok(Message::Binary(bytes)) => assert_eq!(bytes.as_ref(), [0]),
                _ if matches!(fault, "pod-upgrade" | "container-upgrade")
                    || native && fault == "namespace-upgrade" =>
                {
                    return;
                }
                other => panic!("exec stdin: {other:?}"),
            }
        }
        exchange.lock().unwrap().completed = true;
        let output = if arguments.last().map(String::as_str) == Some("ssh-relay") {
            SSH_RESPONSE
        } else if native {
            &b"bounded-output"[..]
        } else {
            primary
        };
        stream
            .send(Message::binary([&[1][..], output].concat()))
            .unwrap();
        stream
            .send(Message::binary(
                [&[3][..], br#"{"status":"Success"}"#].concat(),
            ))
            .unwrap();
        return;
    }
    let mut state = exchange.lock().unwrap();
    let changed = (fault.ends_with("-upgrade") && state.execs > 0)
        || (fault.ends_with("-result") && state.completed);
    let body = if let Some(namespace) = [
        &deployment.system_namespace,
        &deployment.workload_namespace,
        &deployment.network_engine.namespace,
    ]
    .into_iter()
    .find(|namespace| uri.path() == format!("/api/v1/namespaces/{}", namespace.name.as_str()))
    {
        state.namespaces += 1;
        let uid = if state.namespace_changed || (changed && fault.starts_with("namespace-")) {
            "00000000-0000-0000-0000-000000000099"
        } else {
            namespace.uid.as_str()
        };
        json!({"apiVersion":"v1","kind":"Namespace","metadata":{"name":namespace.name,"uid":uid}})
    } else {
        assert_eq!(uri.path(), pod_path);
        state.pods += 1;
        if changed && fault.starts_with("pod-") {
            pod["metadata"]["uid"] = "00000000-0000-0000-0000-000000000099".into();
        }
        if changed && fault.starts_with("container-") {
            pod["status"]["containerStatuses"][0]["containerID"] =
                "containerd://replacement".into();
        }
        pod
    };
    drop(state);
    let body = serde_json::to_vec(&body).unwrap();
    write!(socket, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
    socket.write_all(&body).unwrap();
}

fn primary_request() -> AppServerRequest<KubernetesResourceSet> {
    let resources = admitted_resources();
    AppServerRequest::new(
        resources.clone(),
        Id::new(format!("app-server-{}", resources.environment_id())).unwrap(),
        7,
        Digest::of_text("accepted-runtime"),
    )
    .unwrap()
}

fn observe_primary(
    provider: &KubernetesRuntimeProvider,
    request: &AppServerRequest<KubernetesResourceSet>,
    kind: &str,
) -> Result<(), KubernetesError> {
    match kind {
        "running" => provider
            .observe_running_app_server(
                &request.resources,
                &request.instance_id,
                &request.runtime_digest,
                request.process_generation,
            )
            .map(|process| assert_eq!(process.unwrap().pid, Some(123))),
        "primary" => provider
            .current_primary(&request.resources, RuntimeTransportAccess::Retained)
            .map(|(_, primary, _)| assert_eq!(primary.app_server_processes[0].pid, 123)),
        "status" => provider.observe_environment_status(request).map(|status| {
            assert!(status.compute_running);
            assert_eq!(status.app_server_running, Some(true));
        }),
        _ => unreachable!(),
    }
}

#[test]
fn provider_construction_validates_binding_without_network_io() {
    let deployment: Deployment = serde_json::from_value(crate::test_support::deployment()).unwrap();
    let fixture = PrimaryApi::new(&deployment, &primary_request(), "none", "inspect-primary");
    KubernetesRuntimeProvider::new(fixture.client(&deployment), deployment.clone()).unwrap();
    let mut client = fixture.client(&deployment);
    client.runtime_id = Id::new("different-runtime").unwrap();
    assert_eq!(
        KubernetesRuntimeProvider::new(client, deployment)
            .err()
            .unwrap()
            .reason,
        KubernetesReason::TargetMismatch
    );
    assert_eq!(fixture.counts(), (0, 0, 0));
}

#[test]
fn primary_observations_use_nine_gets_and_one_exec_per_independent_call() {
    for kind in ["running", "primary", "status"] {
        let deployment: Deployment =
            serde_json::from_value(crate::test_support::deployment()).unwrap();
        let request = primary_request();
        let fixture = PrimaryApi::new(&deployment, &request, "none", "inspect-primary");
        let provider =
            KubernetesRuntimeProvider::new(fixture.client(&deployment), deployment).unwrap();
        for calls in 1..=2 {
            observe_primary(&provider, &request, kind).unwrap();
            assert_eq!(fixture.counts(), (6 * calls, 3 * calls, calls), "{kind}");
        }
        fixture.state.lock().unwrap().namespace_changed = true;
        assert!(
            observe_primary(&provider, &request, kind).is_err(),
            "{kind}"
        );
        assert_eq!(
            fixture.counts(),
            (15, 6, 2),
            "{kind} must refresh before another exec"
        );
    }
}

#[test]
fn primary_observations_reject_replacement_after_upgrade_or_result() {
    // Status deliberately tolerates unavailable process detail, but must never
    // turn a replaced compute identity into a partially successful observation.
    for (kind, fault) in [
        ("running", "pod-result"),
        ("primary", "namespace-result"),
        ("status", "pod-upgrade"),
        ("status", "container-upgrade"),
        ("status", "namespace-upgrade"),
        ("status", "pod-result"),
        ("status", "container-result"),
        ("status", "namespace-result"),
    ] {
        let deployment: Deployment =
            serde_json::from_value(crate::test_support::deployment()).unwrap();
        let request = primary_request();
        let fixture = PrimaryApi::new(&deployment, &request, fault, "inspect-primary");
        let provider =
            KubernetesRuntimeProvider::new(fixture.client(&deployment), deployment).unwrap();
        assert!(
            observe_primary(&provider, &request, kind).is_err(),
            "{kind}/{fault}"
        );
        let state = fixture.state.lock().unwrap();
        assert_eq!(state.execs, 1, "{kind}/{fault}");
        assert_eq!(
            state.completed,
            !matches!(fault, "pod-upgrade" | "container-upgrade"),
            "{kind}/{fault}"
        );
    }
}

#[test]
fn retained_ssh_uses_one_guarded_stream_and_drains_binary_response_after_stdin_eof() {
    let deployment: Deployment = serde_json::from_value(crate::test_support::deployment()).unwrap();
    let request = primary_request();
    let fixture = PrimaryApi::new(&deployment, &request, "none", "ssh-relay");
    let provider = KubernetesRuntimeProvider::new(fixture.client(&deployment), deployment).unwrap();
    let mut stream = provider
        .open_ssh_transport(&request.resources, RuntimeTransportAccess::Retained)
        .unwrap();
    stream
        .set_deadline(std::time::Instant::now() + Duration::from_secs(5))
        .unwrap();
    assert_eq!(fixture.counts(), (6, 2, 1));
    assert!(fixture.state.lock().unwrap().stdin.is_empty());
    let mut input = stream.take_stdin().unwrap();
    input.write_all(b"private-client\0\xff\x80").unwrap();
    drop(input);
    let mut response = Vec::new();
    stream
        .take_stdout()
        .unwrap()
        .read_to_end(&mut response)
        .unwrap();
    assert_eq!(response, SSH_RESPONSE);
    assert_eq!(stream.wait_exit().unwrap().exit_code, Some(0));
    assert_eq!(fixture.counts(), (6, 2, 1));
    let state = fixture.state.lock().unwrap();
    assert_eq!(state.stdin, b"private-client\0\xff\x80");
    assert_eq!(state.input_checks, Some((6, 2)));
    assert!(state.completed, "the response follows stdin half-close");
}

#[test]
fn retained_ssh_refuses_unknown_guard_or_replaced_target_without_exposing_input() {
    for (fault, reason) in [
        ("missing-prefix", KubernetesReason::AdmissionFailed),
        ("zero-prefix", KubernetesReason::AdmissionFailed),
        ("namespace-upgrade", KubernetesReason::TargetMismatch),
        ("pod-upgrade", KubernetesReason::TargetMismatch),
        ("container-upgrade", KubernetesReason::TargetMismatch),
    ] {
        let deployment: Deployment =
            serde_json::from_value(crate::test_support::deployment()).unwrap();
        let request = primary_request();
        let fixture = PrimaryApi::new(&deployment, &request, fault, "ssh-relay");
        let provider =
            KubernetesRuntimeProvider::new(fixture.client(&deployment), deployment).unwrap();
        let error = provider
            .open_ssh_transport(&request.resources, RuntimeTransportAccess::Retained)
            .err()
            .unwrap();
        assert_eq!(error.reason, reason, "{fault}");
        assert!(error.may_have_mutated, "{fault}");
        assert_eq!(
            fixture.counts(),
            (6, if fault == "namespace-upgrade" { 1 } else { 2 }, 1),
            "{fault}"
        );
        let state = fixture.state.lock().unwrap();
        assert!(state.stdin.is_empty(), "{fault}");
        assert_eq!(state.input_checks, None, "{fault}");
        assert!(!state.completed, "{fault}");
    }
}

#[test]
fn native_exec_uses_eight_gets_and_one_guarded_launch() {
    for command in ["exec-start", "exec-start-configured"] {
        let deployment: Deployment =
            serde_json::from_value(crate::test_support::deployment()).unwrap();
        let request = primary_request();
        let fixture = PrimaryApi::new(&deployment, &request, "none", command);
        let provider =
            KubernetesRuntimeProvider::new(fixture.client(&deployment), deployment).unwrap();
        let execution = spawn_primary_exec(&provider, &request, command)
            .unwrap()
            .unwrap();
        assert_eq!(fixture.counts(), (6, 2, 1));
        assert!(fixture.state.lock().unwrap().stdin.is_empty());
        let output = supervise_process(
            execution,
            Some(b"private-input".to_vec()),
            SupervisionLimits::new(1024, 1024, Duration::from_secs(5)).unwrap(),
            CancellationToken::default(),
        )
        .unwrap();
        assert_eq!(output.termination, SupervisedTermination::Natural);
        assert_eq!(
            output.process,
            NativeProcessTermination::Exit { exit_code: 0 }
        );
        assert_eq!(output.stdout, b"bounded-output");
        assert!(output.stderr.is_empty());
        assert_eq!(fixture.counts(), (6, 2, 1));
        let state = fixture.state.lock().unwrap();
        assert_eq!(state.stdin, b"private-input");
        assert_eq!(state.input_checks, Some((6, 2)));
        assert!(state.completed);
    }
}

fn spawn_primary_exec(
    provider: &KubernetesRuntimeProvider,
    request: &AppServerRequest<KubernetesResourceSet>,
    command: &str,
) -> Result<Option<crate::transport::NativeExecution>, KubernetesError> {
    let arguments = ["/bin/printf".into(), "bounded-output".into()];
    match command {
        "exec-start" => provider
            .spawn_tty_free_exec(&request.resources, &arguments)
            .map(Some),
        "exec-start-configured" => provider.spawn_configured_exec(request, &arguments),
        _ => unreachable!(),
    }
}

#[test]
fn native_exec_rejects_replacement_after_upgrade_without_exposing_input() {
    for (command, fault) in ["exec-start", "exec-start-configured"]
        .into_iter()
        .flat_map(|command| {
            ["pod-upgrade", "container-upgrade", "namespace-upgrade"].map(|fault| (command, fault))
        })
    {
        let deployment: Deployment =
            serde_json::from_value(crate::test_support::deployment()).unwrap();
        let request = primary_request();
        let fixture = PrimaryApi::new(&deployment, &request, fault, command);
        let provider =
            KubernetesRuntimeProvider::new(fixture.client(&deployment), deployment).unwrap();
        let error = spawn_primary_exec(&provider, &request, command)
            .err()
            .unwrap();
        assert_eq!(error.reason, KubernetesReason::TargetMismatch, "{fault}");
        assert!(error.may_have_mutated, "{fault}");
        assert_eq!(
            fixture.counts(),
            (6, if fault == "namespace-upgrade" { 1 } else { 2 }, 1),
            "{fault}"
        );
        let state = fixture.state.lock().unwrap();
        assert_eq!(state.execs, 1, "{fault}");
        assert!(state.stdin.is_empty(), "{fault}");
        assert_eq!(state.input_checks, None, "{fault}");
        assert!(!state.completed, "{fault}");
    }
}

#[test]
fn native_exec_without_valid_process_identity_is_unknown_and_not_replayed() {
    for (command, fault) in ["exec-start", "exec-start-configured"]
        .into_iter()
        .flat_map(|command| {
            ["missing-prefix", "zero-pid", "zero-start"].map(|fault| (command, fault))
        })
        .chain([("exec-start", "zero-prefix")])
    {
        let deployment: Deployment =
            serde_json::from_value(crate::test_support::deployment()).unwrap();
        let request = primary_request();
        let fixture = PrimaryApi::new(&deployment, &request, fault, command);
        let provider =
            KubernetesRuntimeProvider::new(fixture.client(&deployment), deployment).unwrap();
        let error = spawn_primary_exec(&provider, &request, command)
            .err()
            .unwrap();
        assert_eq!(
            error.reason,
            KubernetesReason::AdmissionFailed,
            "{command}/{fault}"
        );
        assert!(error.may_have_mutated, "{command}/{fault}");
        assert_eq!(fixture.counts(), (6, 2, 1));
        let state = fixture.state.lock().unwrap();
        assert!(state.stdin.is_empty());
        assert_eq!(state.input_checks, None);
    }
}

#[test]
fn configured_exec_accepts_only_typed_not_started_without_exposing_input() {
    let deployment: Deployment = serde_json::from_value(crate::test_support::deployment()).unwrap();
    let request = primary_request();
    let fixture = PrimaryApi::new(
        &deployment,
        &request,
        "zero-prefix",
        "exec-start-configured",
    );
    let provider = KubernetesRuntimeProvider::new(fixture.client(&deployment), deployment).unwrap();
    assert!(
        spawn_primary_exec(&provider, &request, "exec-start-configured")
            .unwrap()
            .is_none()
    );
    assert_eq!(fixture.counts(), (6, 2, 1));
    let state = fixture.state.lock().unwrap();
    assert!(state.stdin.is_empty());
    assert_eq!(state.input_checks, None);
    assert!(!state.completed);
}

#[test]
fn configured_exec_rejects_invalid_request_before_provider_io() {
    for fault in ["instance", "generation", "arguments", "admission"] {
        let deployment: Deployment =
            serde_json::from_value(crate::test_support::deployment()).unwrap();
        let mut request = primary_request();
        let fixture = PrimaryApi::new(&deployment, &request, "none", "exec-start-configured");
        let provider =
            KubernetesRuntimeProvider::new(fixture.client(&deployment), deployment).unwrap();
        let mut arguments = vec!["/bin/printf".into(), "bounded-output".into()];
        match fault {
            "instance" => request.instance_id = Id::new("another-app-server").unwrap(),
            "generation" => request.process_generation = 0,
            "arguments" => arguments.clear(),
            "admission" => request.resources = drifted_resources(),
            _ => unreachable!(),
        }
        assert!(
            provider
                .spawn_configured_exec(&request, &arguments)
                .is_err(),
            "{fault}"
        );
        assert_eq!(fixture.counts(), (0, 0, 0), "{fault}");
    }
}
