//! K03/K22 installation subcheck: real projected credentials and system processes.
use super::*;
use k8s_openapi::api::core::v1::{PersistentVolumeClaim, Secret};
use spacesuit_core::runtime_control::{
    RuntimeControllerControlRequest, RuntimeControllerControlResponse, hub_control,
    private_tls::{ControlTlsIdentity, ControlTlsMaterial, ControlTlsRole},
    read_runtime_controller_frame, write_runtime_controller_frame,
};
use std::{
    io::{self, Write},
    net::TcpStream,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};

fn unavailable() -> crate::KubernetesError {
    crate::KubernetesError::new(
        crate::KubernetesReason::AdmissionFailed,
        "installed private control did not become ready",
    )
}

fn wait_ready(
    mut check: impl FnMut() -> Result<(), crate::KubernetesError>,
) -> Result<(), crate::KubernetesError> {
    let deadline = Instant::now() + Duration::from_secs(90);
    loop {
        match check() {
            Ok(()) => return Ok(()),
            Err(error) if Instant::now() >= deadline => return Err(error),
            Err(_) => thread::sleep(Duration::from_millis(250)),
        }
    }
}

pub(super) fn ready_system_pod(
    client: &KubernetesClient,
    deployment: &Deployment,
    component: &str,
) -> Result<PodSelection, crate::KubernetesError> {
    let pods: Api<Pod> = Api::namespaced(
        client.api.clone(),
        deployment.system_namespace.name.as_str(),
    );
    let name = ObjectName::new(format!("{component}-0"))?;
    let deadline = Instant::now() + Duration::from_secs(180);
    loop {
        if let Some(pod) = client.call(
            "observe system readiness",
            false,
            pods.get_opt(name.as_str()),
        )? && pod
            .status
            .as_ref()
            .and_then(|status| status.container_statuses.as_ref())
            .is_some_and(|containers| containers.len() == 1 && containers[0].ready)
        {
            return client.select_pod(
                deployment,
                &deployment.system_namespace,
                &name,
                &ObjectName::new(component)?,
            );
        }
        if Instant::now() >= deadline {
            return Err(unavailable());
        }
        thread::sleep(Duration::from_millis(250));
    }
}

pub(super) fn material(
    client: &KubernetesClient,
    deployment: &Deployment,
    name: &str,
) -> Result<ControlTlsMaterial, crate::KubernetesError> {
    let secrets: Api<Secret> = Api::namespaced(
        client.api.clone(),
        deployment.system_namespace.name.as_str(),
    );
    let mut data = client
        .call("read test control identity", false, secrets.get(name))?
        .data
        .ok_or_else(unavailable)?;
    let key = zeroize::Zeroizing::new(data.remove("key.der").ok_or_else(unavailable)?.0);
    ControlTlsMaterial::from_der(
        data.remove("ca.der").ok_or_else(unavailable)?.0,
        data.remove("cert.der").ok_or_else(unavailable)?.0,
        key.to_vec(),
    )
    .map_err(|_| unavailable())
}

// A single test exchange uses an ephemeral loopback socket and the owner's
// authenticated API forward. No relay process, extra Pod or retained key file.
pub(super) fn exchange<T>(
    client: &KubernetesClient,
    deployment: &Deployment,
    selected: &PodSelection,
    material: &ControlTlsMaterial,
    role: ControlTlsRole,
    request: impl FnOnce(&mut rustls::StreamOwned<rustls::ClientConnection, TcpStream>) -> io::Result<T>,
) -> Result<T, crate::KubernetesError> {
    let identity = ControlTlsIdentity::new(&deployment.target_fingerprint()?);
    exchange_with(
        client,
        deployment,
        selected,
        |socket| material.connect(&identity, role, socket, Duration::from_secs(5)),
        request,
    )
}

pub(super) fn exchange_with<T>(
    client: &KubernetesClient,
    deployment: &Deployment,
    selected: &PodSelection,
    authenticate: impl FnOnce(
        TcpStream,
    )
        -> io::Result<rustls::StreamOwned<rustls::ClientConnection, TcpStream>>,
    request: impl FnOnce(&mut rustls::StreamOwned<rustls::ClientConnection, TcpStream>) -> io::Result<T>,
) -> Result<T, crate::KubernetesError> {
    client.check_pod(deployment, selected)?;
    let pods: Api<Pod> = Api::namespaced(client.api.clone(), selected.namespace.name.as_str());
    let mut forward = client.call(
        "forward selected control endpoint",
        false,
        pods.portforward(selected.name.as_str(), &[crate::CONTROL_PORT]),
    )?;
    let mut stream = forward
        .take_stream(crate::CONTROL_PORT)
        .ok_or_else(unavailable)?;
    let executor = crate::client::executor()?;
    let (address, relay) = executor
        .block_on(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
            let address = listener.local_addr()?;
            let relay = tokio::spawn(async move {
                let _ = tokio::time::timeout(
                    super::renewal::RENEWAL_WAIT + Duration::from_secs(30),
                    async {
                        let (mut local, _) = listener.accept().await?;
                        tokio::io::copy_bidirectional(&mut local, &mut stream).await
                    },
                )
                .await;
            });
            Ok::<_, io::Error>((address, relay))
        })
        .map_err(|_| unavailable())?;
    let result = (|| {
        let socket = TcpStream::connect_timeout(&address, Duration::from_secs(2))?;
        let mut tls = authenticate(socket)?;
        request(&mut tls)
    })();
    forward.abort();
    relay.abort();
    executor.block_on(async {
        let _ = relay.await;
    });
    client.check_pod(deployment, selected)?;
    result.map_err(|_| unavailable())
}

/// Keeps an authenticated request incomplete through renewal. Small, bounded
/// writes prevent the ordinary idle timeout from standing in for revocation.
pub(super) struct HeldControlConnection {
    cancelled: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<Result<SystemTime, crate::KubernetesError>>>,
}

impl HeldControlConnection {
    pub(super) fn open(
        client: &KubernetesClient,
        deployment: &Deployment,
        selected: &PodSelection,
        material: ControlTlsMaterial,
        role: ControlTlsRole,
    ) -> Result<Self, crate::KubernetesError> {
        let heartbeat_interval = hub_control::IO_TIMEOUT / 2;
        assert!(
            super::renewal::RENEWAL_WAIT.as_millis() / heartbeat_interval.as_millis() + 2
                < hub_control::MAX_HEADER_BYTES as u128,
            "held request must remain incomplete throughout renewal observation"
        );
        let client = client.clone();
        let deployment = deployment.clone();
        let selected = selected.clone();
        let cancelled = Arc::new(AtomicBool::new(false));
        let stopping = cancelled.clone();
        let (started, ready) = mpsc::sync_channel(1);
        let worker = thread::spawn(move || {
            exchange(&client, &deployment, &selected, &material, role, |tls| {
                tls.write_all(&(hub_control::MAX_HEADER_BYTES as u32).to_be_bytes())?;
                tls.write_all(b" ")?;
                tls.flush()?;
                tls.sock.set_read_timeout(Some(Duration::from_millis(50)))?;
                started.send(()).map_err(io::Error::other)?;
                let deadline = Instant::now() + super::renewal::RENEWAL_WAIT;
                let mut heartbeat = Instant::now();
                let mut sent = 1;
                loop {
                    match tls.read(&mut [0_u8; 1]) {
                        Ok(0) => return Ok(SystemTime::now()),
                        Ok(_) => return Err(io::Error::other("incomplete request was dispatched")),
                        Err(error)
                            if matches!(
                                error.kind(),
                                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                            ) => {}
                        Err(error) if peer_closed(&error) => return Ok(SystemTime::now()),
                        Err(error) => return Err(error),
                    }
                    if stopping.load(Ordering::Acquire) || Instant::now() >= deadline {
                        return Err(io::Error::other("held control connection did not retire"));
                    }
                    if Instant::now() >= heartbeat {
                        if sent >= hub_control::MAX_HEADER_BYTES - 1 {
                            return Err(io::Error::other("held control request reached its bound"));
                        }
                        if let Err(error) = tls.write_all(b" ").and_then(|()| tls.flush()) {
                            return if peer_closed(&error) {
                                Ok(SystemTime::now())
                            } else {
                                Err(error)
                            };
                        }
                        sent += 1;
                        heartbeat = Instant::now() + heartbeat_interval;
                    }
                }
            })
        });
        let connection = Self {
            cancelled,
            worker: Some(worker),
        };
        ready
            .recv_timeout(Duration::from_secs(10))
            .map_err(|_| unavailable())?;
        Ok(connection)
    }

    pub(super) fn require_closed(mut self) -> Result<SystemTime, crate::KubernetesError> {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !self.worker.as_ref().unwrap().is_finished() {
            if Instant::now() >= deadline {
                return Err(unavailable());
            }
            thread::sleep(Duration::from_millis(20));
        }
        self.worker
            .take()
            .unwrap()
            .join()
            .map_err(|_| unavailable())?
    }
}

impl Drop for HeldControlConnection {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn peer_closed(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::UnexpectedEof
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::BrokenPipe
    )
}

pub(super) fn controller_health(
    client: &KubernetesClient,
    deployment: &Deployment,
    selected: &PodSelection,
    material: &ControlTlsMaterial,
) -> Result<(), crate::KubernetesError> {
    let response = exchange(
        client,
        deployment,
        selected,
        material,
        ControlTlsRole::Hub,
        |tls| {
            write_runtime_controller_frame(&mut *tls, &RuntimeControllerControlRequest::Health)?;
            read_runtime_controller_frame::<RuntimeControllerControlResponse>(tls)
        },
    )?;
    let RuntimeControllerControlResponse::Healthy { capability } = response else {
        return Err(unavailable());
    };
    capability.validate().map_err(|_| unavailable())?;
    assert_eq!(capability.runtime_id, deployment.runtime_id);
    Ok(())
}

fn hub_request(
    client: &KubernetesClient,
    deployment: &Deployment,
    selected: &PodSelection,
    material: &ControlTlsMaterial,
    action: hub_control::HubControlAction,
    body: &[u8],
) -> Result<serde_json::Value, crate::KubernetesError> {
    let response = exchange(
        client,
        deployment,
        selected,
        material,
        ControlTlsRole::Controller,
        |tls| {
            hub_control::write_frame(
                tls,
                &serde_json::to_vec(&hub_control::HubControlHeader { action })
                    .map_err(io::Error::other)?,
                hub_control::MAX_HEADER_BYTES,
            )?;
            hub_control::write_frame(tls, body, hub_control::MAX_BODY_BYTES)?;
            hub_control::read_frame(tls, hub_control::MAX_RESPONSE_BYTES)
        },
    )?;
    let response: serde_json::Value =
        serde_json::from_slice(&response).map_err(|_| unavailable())?;
    if response["ok"] != true {
        return Err(unavailable());
    }
    Ok(response)
}

pub(super) fn hub_health(
    client: &KubernetesClient,
    deployment: &Deployment,
    selected: &PodSelection,
    material: &ControlTlsMaterial,
) -> Result<(), crate::KubernetesError> {
    let response = hub_request(
        client,
        deployment,
        selected,
        material,
        hub_control::HubControlAction::Status,
        &[],
    )?;
    if response.pointer("/result/status/ready") == Some(&json!(true)) {
        Ok(())
    } else {
        Err(unavailable())
    }
}

#[test]
#[ignore = "requires the local k3d fixture and current Controller, Hub and environment image pins"]
fn installed_private_control_survives_independent_hub_restart() {
    let (client, facts, mut deployment, mut cleanup) = installed_engine_fixture("control-check");
    let mut protected_work = None;
    deployment.storage.environment_gib = 8;
    deployment.radio_enabled = true;
    deployment.images.hub =
        Some(ImagePin::new(std::env::var("SPACESUIT_K8S_HUB_IMAGE").unwrap()).unwrap());
    deployment.storage.hub_gib = Some(1);
    deployment.resources.hub = Some(deployment.resources.controller);
    deployment.control_tls = Some(crate::ControlTls {
        controller_secret_name: ObjectName::new("controller-tls").unwrap(),
        hub_secret_name: ObjectName::new("hub-tls").unwrap(),
    });
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        deployment.validate()?;
        client.prepare_storage(&deployment)?;
        client.install_authority(&deployment)?;
        client.prepare_control_secrets(&deployment)?;
        let image = ImagePin::new(std::env::var("SPACESUIT_K8S_NETWORK_TEST_IMAGE").unwrap())?;
        deployment.default_runtime.qualification_digest = client.qualify_installation(
            &deployment,
            &facts,
            &image,
            &Id::new("qualify-control-installation").unwrap(),
        )?;
        let address = client
            .install_controller_workload(&deployment)?
            .ok_or_else(unavailable)?;
        client.install_hub_workload(&deployment, address)?;
        let controller = ready_system_pod(&client, &deployment, "controller")?;
        let hub = ready_system_pod(&client, &deployment, "hub")?;
        eprintln!("control check: installed Pods are ready; waiting for private endpoints");
        let controller_identity = material(&client, &deployment, "controller-tls")?;
        let hub_identity = material(&client, &deployment, "hub-tls")?;
        assert_eq!(controller_identity.generation(), hub_identity.generation());
        wait_ready(|| controller_health(&client, &deployment, &controller, &hub_identity))?;
        wait_ready(|| hub_health(&client, &deployment, &hub, &controller_identity))?;
        let denied = exchange(
            &client,
            &deployment,
            &hub,
            &controller_identity,
            ControlTlsRole::Controller,
            |tls| {
                hub_control::write_frame(
                    tls,
                    br#"{"action":"enable"}"#,
                    hub_control::MAX_HEADER_BYTES,
                )?;
                hub_control::write_frame(tls, &[], hub_control::MAX_BODY_BYTES)?;
                let response = hub_control::read_frame(tls, hub_control::MAX_RESPONSE_BYTES)?;
                serde_json::from_slice::<serde_json::Value>(&response).map_err(io::Error::other)
            },
        )?;
        assert_eq!(denied["ok"], false);
        assert_eq!(denied.pointer("/error/code"), Some(&json!("HUB_ACTION")));
        let status = hub_request(
            &client,
            &deployment,
            &hub,
            &controller_identity,
            hub_control::HubControlAction::Status,
            &[],
        )?;
        assert_eq!(
            status.pointer("/result/status/enabled"),
            Some(&json!(false))
        );
        wait_ready(|| client.hub_ingress(&deployment).map(|_| ()))?;
        let original_ingress = client.hub_ingress(&deployment)?;
        super::authority::check(&client, &deployment, &controller, &hub)?;
        wait_ready(|| client.check_hub_readiness(&deployment))?;
        let credential = hub_request(
            &client,
            &deployment,
            &hub,
            &controller_identity,
            hub_control::HubControlAction::EnsureEnvironmentCredential,
            br#"{"credentialRef":"control-check-environment"}"#,
        )?;
        assert_eq!(
            credential.pointer("/result/kind"),
            Some(&json!("environment-credential"))
        );
        eprintln!("control check: both installed endpoints authenticated their projected peers");
        let claims: Api<PersistentVolumeClaim> = Api::namespaced(
            client.api.clone(),
            deployment.system_namespace.name.as_str(),
        );
        let claim = client.call("observe Hub state claim", false, claims.get("hub-state"))?;
        client.set_hub_running(&deployment, false)?;
        let pods: Api<Pod> = Api::namespaced(
            client.api.clone(),
            deployment.system_namespace.name.as_str(),
        );
        let deadline = Instant::now() + Duration::from_secs(90);
        while let Some(current) =
            client.call("observe independent Hub stop", false, pods.get_opt("hub-0"))?
        {
            assert_eq!(current.metadata.uid.as_deref(), Some(hub.uid.as_str()));
            if Instant::now() >= deadline {
                return Err(unavailable());
            }
            thread::sleep(Duration::from_millis(250));
        }
        controller_health(&client, &deployment, &controller, &hub_identity)?;
        assert!(client.hub_ingress(&deployment).is_err());
        wait_ready(|| client.check_hub_readiness(&deployment))?;
        client.set_hub_running(&deployment, true)?;
        let restarted = ready_system_pod(&client, &deployment, "hub")?;
        assert_ne!(restarted.uid, hub.uid);
        wait_ready(|| hub_health(&client, &deployment, &restarted, &controller_identity))?;
        wait_ready(|| client.check_hub_readiness(&deployment))?;
        wait_ready(|| client.hub_ingress(&deployment).map(|_| ()))?;
        let current_ingress = client.hub_ingress(&deployment)?;
        assert_ne!(current_ingress, original_ingress);
        assert!(
            current_ingress
                .iter()
                .all(|route| route.provider_handle.as_str() == restarted.uid.as_str())
        );
        let retained = hub_request(
            &client,
            &deployment,
            &restarted,
            &controller_identity,
            hub_control::HubControlAction::EnsureEnvironmentCredential,
            br#"{"credentialRef":"control-check-environment","retained":true}"#,
        )?;
        assert!(
            retained == credential,
            "Hub restart changed the retained credential"
        );
        assert_eq!(
            ready_system_pod(&client, &deployment, "controller")?,
            controller
        );
        assert_eq!(
            client
                .call(
                    "confirm retained Hub state claim",
                    false,
                    claims.get("hub-state")
                )?
                .metadata
                .uid,
            claim.metadata.uid
        );
        assert_eq!(
            material(&client, &deployment, "controller-tls")?.generation(),
            controller_identity.generation()
        );
        eprintln!(
            "control check: Hub restart retained storage, credentials and the Controller process"
        );
        super::renewal::check(
            &client,
            &deployment,
            &controller,
            &restarted,
            &mut protected_work,
        )?;
        Ok::<_, crate::KubernetesError>(())
    }));
    let work_completion = protected_work
        .as_mut()
        .map(|work| work.finish(&client, &deployment))
        .transpose();
    if work_completion.is_err() {
        eprintln!("control check: protected work did not finish normally; exact cleanup follows");
    }
    let removed = (|| {
        if let Some(work) = protected_work.as_ref() {
            work.remove()?;
        }
        let installation = client.installation_removal_targets(&deployment)?;
        let nodes = client.node_removal_targets(&deployment)?;
        client.set_installation_removing(&deployment, true)?;
        client.stop_hub(&deployment)?;
        client.stop_controller(&deployment)?;
        client.remove_installation_claims(&deployment, &installation)?;
        client.remove_node_files(&deployment, &nodes)?;
        client.stop_node_engine(&deployment, &nodes.engine_uid)
    })();
    if let Err(error) = removed {
        cleanup.namespaces.clear();
        panic!("control fixture cleanup incomplete; installation retained: {error}");
    }
    cleanup.finish_with_storage(&deployment);
    match result {
        Ok(result) => result.expect("installed private control check failed"),
        Err(panic) => std::panic::resume_unwind(panic),
    }
    work_completion.expect("renewal protected work did not finish normally");
}

// Recovery only: a terminated test has no in-memory resource receipt or native
// registration. Recover its source-known creation key through ordinary cleanup,
// then remove the complete installation. First verify the owned cell and restore
// the exact renewal fault; this selector does not produce acceptance evidence.
#[test]
#[ignore = "requires explicit interrupted control fixture identity and verified owned cell"]
fn remove_interrupted_private_control_fixture() {
    recover_private_control_fixture(false);
}

#[test]
#[ignore = "requires exact retained control fixture identities and original candidate images"]
fn resume_interrupted_private_control_renewal() {
    recover_private_control_fixture(true);
}

fn recover_private_control_fixture(resume_renewal: bool) {
    let setting = |key| std::env::var(key).expect("explicit control recovery binding");
    let runtime = Id::new(setting("SPACESUIT_K8S_RECOVERY_RUNTIME_ID")).unwrap();
    assert!(runtime.as_str().starts_with("control-check-"));
    let connection = crate::RuntimeConnection::new(
        runtime.clone(),
        Path::new(&setting("SPACESUIT_K8S_TEST_KUBECONFIG")),
        setting("SPACESUIT_K8S_TEST_CONTEXT"),
    )
    .unwrap();
    let client = KubernetesClient::connect(&connection).unwrap();
    let (discovered, system) = client.find_installation(&runtime).unwrap().unwrap();
    assert_eq!(discovered, runtime);
    assert_eq!(
        system.uid.as_str(),
        setting("SPACESUIT_K8S_RECOVERY_SYSTEM_UID")
    );
    let deployment = client.read_deployment(&system).unwrap();
    assert_eq!(deployment.runtime_id, runtime);
    for (binding, variable) in [
        (
            &deployment.workload_namespace,
            "SPACESUIT_K8S_RECOVERY_WORKLOAD_UID",
        ),
        (
            &deployment.network_engine.namespace,
            "SPACESUIT_K8S_RECOVERY_ENGINE_NAMESPACE_UID",
        ),
    ] {
        assert_eq!(binding.uid.as_str(), setting(variable));
        client.check_namespace(binding).unwrap();
    }
    let nodes = client.node_removal_targets(&deployment).unwrap();
    let installation = client.installation_removal_targets(&deployment).unwrap();
    let provider =
        crate::KubernetesRuntimeProvider::new(client.clone(), deployment.clone()).unwrap();
    let project = Id::new("renewal-work").unwrap();
    let instance = spacesuit_core::environment::EnvironmentInstanceId::default();
    let effects = [spacesuit_core::backend::effect_identity(
        &Id::new("create-renewal-work").unwrap(),
        "realize",
    )
    .unwrap()];
    let selected = provider
        .preview_creation_resources(&project, &instance, &effects)
        .unwrap();
    eprintln!(
        "control recovery: exact installation bound; {} creation resources selected",
        selected.len()
    );
    let remove_work = || {
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            match provider.remove_creation_resources(&project, &instance, &effects, None) {
                Ok(()) => break,
                Err(error)
                    if error.reason == crate::KubernetesReason::FencingRequired
                        && Instant::now() < deadline =>
                {
                    thread::sleep(Duration::from_millis(250));
                }
                Err(error) => return Err(error),
            }
        }
        assert!(
            provider
                .preview_creation_resources(&project, &instance, &effects)?
                .is_empty()
        );
        Ok::<_, crate::KubernetesError>(())
    };
    let mut renewal = None;
    let mut work_completion = None;
    let result = (|| {
        if resume_renewal {
            remove_work()?;
            let mut protected_work = None;
            renewal = Some(std::panic::catch_unwind(std::panic::AssertUnwindSafe(
                || {
                    let controller = ready_system_pod(&client, &deployment, "controller")?;
                    let hub = ready_system_pod(&client, &deployment, "hub")?;
                    super::renewal::check(
                        &client,
                        &deployment,
                        &controller,
                        &hub,
                        &mut protected_work,
                    )
                },
            )));
            work_completion = Some(
                protected_work
                    .as_mut()
                    .map(|work| work.finish(&client, &deployment))
                    .transpose(),
            );
        }
        client.set_installation_removing(&deployment, true)?;
        remove_work()?;
        eprintln!("control recovery: exact environment compute and creation resources removed");
        client.stop_hub(&deployment)?;
        client.stop_controller(&deployment)?;
        client.remove_installation_claims(&deployment, &installation)?;
        // All writers are absent. Replacing/stopping this exact engine also
        // releases namespace descriptors whose old receipt died with the test.
        client.remove_node_files(&deployment, &nodes)?;
        client.stop_node_engine(&deployment, &nodes.engine_uid)?;
        client.remove_installation_namespaces(&deployment, &installation)?;
        client.retire_storage_configuration(&deployment)?;
        let namespaces: Api<Namespace> = Api::all(client.api.clone());
        for binding in [
            &deployment.system_namespace,
            &deployment.workload_namespace,
            &deployment.network_engine.namespace,
        ] {
            assert!(
                client
                    .call(
                        "confirm recovered fixture namespace absence",
                        false,
                        namespaces.get_opt(binding.name.as_str()),
                    )?
                    .is_none()
            );
        }
        Ok::<_, crate::KubernetesError>(())
    })();
    result.expect("interrupted control fixture cleanup incomplete; preserve recovery bindings");
    if let Some(renewal) = renewal {
        work_completion
            .unwrap()
            .expect("renewal work did not finish normally");
        match renewal {
            Ok(result) => result.expect("continued certificate renewal failed"),
            Err(failure) => std::panic::resume_unwind(failure),
        }
        eprintln!(
            "control recovery: continued renewal and protected work passed; complete owned cleanup confirmed"
        );
    } else {
        eprintln!(
            "control recovery: complete owned installation cleanup confirmed; interrupted acceptance remains unproven"
        );
    }
}
