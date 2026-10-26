#![cfg(unix)]
//! TC-CON-BACKEND-KUBERNETES-001 / TC-SEC-BACKEND-KUBERNETES-001, K22.
//! Runs the real Hub with disposable projected credentials and its normal owner
//! queue. This is transport qualification, not Kubernetes installation acceptance.
#[allow(dead_code)]
#[path = "../../spacesuit-provider-kubernetes/tests/support/mod.rs"]
mod support;

use spacesuit_core::runtime_control::{
    RUNTIME_CONTROLLER_CONTRACT_VERSION, RuntimeControllerCapabilitySnapshot,
    RuntimeControllerControlRequest, RuntimeControllerControlResponse, RuntimeControllerQuota,
    hub_control,
    private_tls::{ControlTlsAcceptor, ControlTlsIdentity, ControlTlsMaterial, ControlTlsRole},
    read_runtime_controller_frame, write_runtime_controller_frame,
};
use spacesuit_provider_kubernetes::{ControlCertificates, Deployment};
use spacesuit_radio::{HubAdminResponse, HubAdminResult, HubConfig, HubControlConfig};
use std::{
    fs,
    io::{self, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

struct Controller {
    address: SocketAddr,
    acceptor: ControlTlsAcceptor,
    stopping: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Controller {
    fn start(deployment: &Deployment, certificates: &ControlCertificates) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let acceptor = ControlTlsAcceptor::default();
        acceptor
            .install(
                &certificates.controller_material().unwrap(),
                &certificates.identity(),
                ControlTlsRole::Controller,
            )
            .unwrap();
        let stopping = Arc::new(AtomicBool::new(false));
        let stopped = stopping.clone();
        let server = acceptor.clone();
        let response = RuntimeControllerControlResponse::Healthy {
            capability: Box::new(RuntimeControllerCapabilitySnapshot {
                contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.into(),
                runtime_id: deployment.runtime_id.clone(),
                installation_quota: RuntimeControllerQuota {
                    max_environments: 2,
                    max_running_environments: 1,
                },
                environments: Vec::new(),
                projects: Vec::new(),
                unfinished_launch: None,
            }),
        };
        let worker = thread::spawn(move || {
            while !stopped.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((socket, _)) => {
                        if let Ok(mut stream) = server.accept(socket, hub_control::IO_TIMEOUT) {
                            let request: RuntimeControllerControlRequest =
                                read_runtime_controller_frame(&mut stream).unwrap();
                            assert_eq!(request, RuntimeControllerControlRequest::Health);
                            write_runtime_controller_frame(&mut stream, &response).unwrap();
                            stream.confirm_request().unwrap();
                        }
                    }
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        thread::park_timeout(Duration::from_millis(25))
                    }
                    Err(error) => panic!("Controller fixture listener failed: {error}"),
                }
            }
        });
        Self {
            address,
            acceptor,
            stopping,
            worker: Some(worker),
        }
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::Release);
        self.acceptor.close().unwrap();
        if let Some(worker) = self.worker.take() {
            worker.thread().unpark();
            worker.join().unwrap();
        }
    }
}

struct Hub {
    root: PathBuf,
    config: HubConfig,
    worker: Option<thread::JoinHandle<Result<(), spacesuit_radio::HubRuntimeError>>>,
}

impl Drop for Hub {
    fn drop(&mut self) {
        let _ = spacesuit_radio::invoke_hub_admin(&self.config.socket, "shutdown", &[]);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        fs::remove_dir_all(&self.root).unwrap();
    }
}

fn project(
    directory: &Path,
    generation: &str,
    certificates: &ControlCertificates,
    deployment: &Deployment,
) {
    let destination = directory.join(generation);
    fs::create_dir(&destination).unwrap();
    let secret = certificates
        .secrets(deployment)
        .unwrap()
        .into_iter()
        .nth(1)
        .unwrap();
    for (name, bytes) in secret.data.unwrap() {
        fs::write(destination.join(name), bytes.0).unwrap();
    }
    symlink(generation, directory.join("..next")).unwrap();
    fs::rename(directory.join("..next"), directory.join("..data")).unwrap();
}

fn exchange(
    stream: &mut (impl Read + Write),
    action: &str,
    body: &[u8],
) -> io::Result<HubAdminResponse> {
    let header = serde_json::to_vec(&serde_json::json!({"action":action})).unwrap();
    hub_control::write_frame(stream, &header, hub_control::MAX_HEADER_BYTES)?;
    hub_control::write_frame(stream, body, hub_control::MAX_BODY_BYTES)?;
    let response = hub_control::read_frame(stream, hub_control::MAX_RESPONSE_BYTES)?;
    serde_json::from_slice(&response).map_err(io::Error::other)
}

fn request(
    address: SocketAddr,
    material: &ControlTlsMaterial,
    identity: &ControlTlsIdentity,
    action: &str,
    body: &[u8],
) -> io::Result<HubAdminResponse> {
    let socket = TcpStream::connect_timeout(&address, hub_control::IO_TIMEOUT)?;
    let mut stream = material.connect(
        identity,
        ControlTlsRole::Controller,
        socket,
        hub_control::IO_TIMEOUT,
    )?;
    exchange(&mut stream, action, body)
}

fn wait_for(description: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !condition() {
        assert!(Instant::now() < deadline, "{description}");
        thread::sleep(Duration::from_millis(25));
    }
}

#[test]
fn hub_serves_controller_handlers_and_retires_projected_trust_without_stopping_owner_admin() {
    let mut value = support::deployment();
    value["radioEnabled"] = true.into();
    value["images"]["hub"] = value["images"]["controller"].clone();
    value["storage"]["hubGiB"] = 1.into();
    value["resources"]["hub"] = value["resources"]["controller"].clone();
    value["controlTls"] =
        serde_json::json!({"controllerSecretName":"controller-tls","hubSecretName":"hub-tls"});
    let deployment: Deployment = serde_json::from_value(value).unwrap();
    deployment.validate().unwrap();
    let old = ControlCertificates::issue(&deployment, SystemTime::now()).unwrap();
    let next = ControlCertificates::issue(&deployment, SystemTime::now()).unwrap();
    let controller = Controller::start(&deployment, &old);
    let identity = old.identity();
    let root = std::env::temp_dir().join(format!(
        "ss-kube-hub-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    let directory = root.join("tls");
    fs::create_dir(&directory).unwrap();
    project(&directory, "generation-1", &old, &deployment);
    let reservation = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = reservation.local_addr().unwrap();
    let mut config = HubConfig::new(
        root.join("state"),
        root.join("secrets"),
        root.join("hub.sock"),
    )
    .unwrap();
    config.private_control = Some(HubControlConfig {
        address,
        installation: deployment.target_fingerprint().unwrap(),
        tls_directory: directory.clone(),
    });
    config.runtime_controller = spacesuit_radio::RuntimeControllerClient::private_tls(
        controller.address,
        &deployment.target_fingerprint().unwrap(),
        directory.clone(),
    )
    .unwrap();
    drop(reservation);
    let worker_config = config.clone();
    let hub = Hub {
        root,
        config,
        worker: Some(thread::spawn(move || {
            spacesuit_radio::run_hub(worker_config)
                .inspect_err(|error| eprintln!("Hub fixture exited: {error:?}"))
        })),
    };
    let old_material = old.controller_material().unwrap();
    let next_material = next.controller_material().unwrap();
    wait_for("Hub did not accept the first projected identity", || {
        request(address, &old_material, &identity, "status", &[]).is_ok_and(|response| response.ok)
    });
    wait_for(
        "disabled Hub did not confirm the Controller protocol",
        || controller.acceptor.confirmed_generation().unwrap() == Some(old.generation()),
    );

    let denied = request(address, &old_material, &identity, "enable", &[]).unwrap();
    assert!(!denied.ok);
    assert_eq!(denied.error.unwrap().code, "HUB_ACTION");
    let status = request(address, &old_material, &identity, "status", &[]).unwrap();
    assert!(
        matches!(status.result, Some(HubAdminResult::Status { status }) if status.ready && !status.enabled)
    );
    let credential = request(
        address,
        &old_material,
        &identity,
        "ensure-environment-credential",
        br#"{"credentialRef":"environment-1","retained":false,"knownHost":null}"#,
    )
    .unwrap();
    assert!(credential.ok);
    assert!(
        matches!(credential.result, Some(HubAdminResult::EnvironmentCredential { credential_ref, public_key }) if credential_ref.as_str() == "environment-1" && public_key.starts_with("ssh-ed25519 "))
    );

    // Hold an authenticated connection while Kubernetes-style projection swaps
    // the trust generation. Old open and newly attempted sessions must close.
    let socket = TcpStream::connect_timeout(&address, hub_control::IO_TIMEOUT).unwrap();
    let mut held = old_material
        .connect(
            &identity,
            ControlTlsRole::Controller,
            socket,
            hub_control::IO_TIMEOUT,
        )
        .unwrap();
    controller
        .acceptor
        .install(
            &next.controller_material().unwrap(),
            &identity,
            ControlTlsRole::Controller,
        )
        .unwrap();
    project(&directory, "generation-2", &next, &deployment);
    wait_for("Hub did not load renewed projected trust", || {
        request(address, &next_material, &identity, "status", &[]).is_ok_and(|response| response.ok)
    });
    wait_for(
        "disabled Hub did not confirm renewed Controller trust",
        || controller.acceptor.confirmed_generation().unwrap() == Some(next.generation()),
    );
    assert!(!matches!(held.read(&mut [0_u8; 1]), Ok(count) if count > 0));
    assert!(request(address, &old_material, &identity, "status", &[]).is_err());

    controller.acceptor.close().unwrap();
    controller
        .acceptor
        .install(
            &next.controller_material().unwrap(),
            &identity,
            ControlTlsRole::Controller,
        )
        .unwrap();
    wait_for(
        "idle Hub did not confirm a restarted Controller with unchanged trust",
        || controller.acceptor.confirmed_generation().unwrap() == Some(next.generation()),
    );

    fs::remove_file(directory.join("..data")).unwrap();
    wait_for(
        "Hub retained trust after projection became unavailable",
        || request(address, &next_material, &identity, "status", &[]).is_err(),
    );
    assert!(
        spacesuit_radio::invoke_hub_admin(&hub.config.socket, "status", &[])
            .unwrap()
            .ok
    );
    project(&directory, "generation-3", &next, &deployment);
    wait_for("Hub did not recover its valid projection", || {
        request(address, &next_material, &identity, "status", &[]).is_ok_and(|response| response.ok)
    });
}
