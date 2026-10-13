//! Publish keys only to the exact admitted Pod. Kubelet projects the public
//! annotation; the existing supervised SSH service reads that immutable path.
use super::*;
use k8s_openapi::api::core::v1::Pod;
use kube::{
    Api,
    api::{Patch, PatchParams},
};
use spacesuit_core::{
    backend::{
        RuntimeSshEndpoint, RuntimeSshReady, RuntimeTransportAccess, normalize_ed25519_public_key,
        restricted_radio_authorized_key,
    },
    codex::AppServerProcess,
    network_control::{IpAddress, PrivateControlIngress},
};
use zeroize::Zeroizing;

fn invalid() -> KubernetesError {
    failure(
        KubernetesReason::AdmissionFailed,
        "current environment SSH identity is not ready",
    )
}

impl KubernetesRuntimeProvider {
    /// Open only the SSH endpoint of the currently admitted, exactly owned boot.
    pub fn open_ssh_transport(
        &self,
        resources: &KubernetesResourceSet,
        access: RuntimeTransportAccess,
    ) -> Result<crate::KubernetesStream, KubernetesError> {
        let (selected, _, _) = self.current_primary(resources, access)?;
        self.client.forward_ssh(&self.deployment, &selected)
    }

    pub fn start_environment_ssh(
        &self,
        resources: &KubernetesResourceSet,
        process: &AppServerProcess,
        desktop: Option<&[u8]>,
        radio: Option<(&[u8], u64)>,
    ) -> Result<RuntimeSshReady, KubernetesError> {
        self.ensure_environment_ssh(resources, process, desktop, radio, None)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn restore_environment_ssh(
        &self,
        resources: &KubernetesResourceSet,
        process: &AppServerProcess,
        desktop: Option<&[u8]>,
        radio: Option<&[u8]>,
        generation: u64,
        expected: &RuntimeSshReady,
    ) -> Result<RuntimeSshReady, KubernetesError> {
        if !resources.accepts_ssh_endpoint(&expected.endpoint) {
            return Err(invalid());
        }
        self.ensure_environment_ssh(
            resources,
            process,
            desktop,
            radio.map(|key| (key, generation)),
            Some(&expected.host_public_key),
        )
    }

    fn ensure_environment_ssh(
        &self,
        resources: &KubernetesResourceSet,
        process: &AppServerProcess,
        desktop: Option<&[u8]>,
        radio: Option<(&[u8], u64)>,
        expected_host: Option<&str>,
    ) -> Result<RuntimeSshReady, KubernetesError> {
        let (selected, primary, network) =
            self.current_primary(resources, RuntimeTransportAccess::New)?;
        let lifetime = self.observed_codex_process_lifetime(resources, process, &primary)?;
        let desktop = desktop
            .map(|key| normalize_ed25519_public_key(key).ok_or_else(invalid))
            .transpose()?;
        let mut keys = desktop.clone().into_iter().collect::<Vec<_>>();
        if let Some((key, generation)) = radio {
            if !self.deployment.radio_enabled {
                return Err(invalid());
            }
            let key = normalize_ed25519_public_key(key).ok_or_else(invalid)?;
            if desktop.as_ref() == Some(&key) {
                return Err(invalid());
            }
            let expected = PrivateControlIngress::radio_hub_ssh().map_err(|_| invalid())?;
            if resources.private_control_ingress() != Some(&expected) {
                return Err(invalid());
            }
            let mut addresses = Vec::new();
            for binding in &network.binding.bindings.private_control_ingress {
                binding.validate_against(&expected).map_err(|_| invalid())?;
                addresses.push(match binding.source_address {
                    IpAddress::Ipv4 { address } => std::net::IpAddr::V4(address),
                    IpAddress::Ipv6 { address } => std::net::IpAddr::V6(address),
                });
            }
            keys.push(
                restricted_radio_authorized_key(resources, process, generation, &key, &addresses)
                    .ok_or_else(invalid)?,
            );
        }
        if keys.is_empty() {
            return Err(invalid());
        }
        let keys = format!("{}\n", keys.join("\n"));
        let host = self.captured(
            &selected,
            &[
                "/usr/bin/ssh-keygen".into(),
                "-y".into(),
                "-P".into(),
                String::new(),
                "-f".into(),
                format!(
                    "/home/{}/.codex/spacesuit-ssh/host_key",
                    resources.runtime_user().as_str()
                ),
            ],
            Zeroizing::default(),
            2048,
            Duration::from_secs(5),
        )?;
        let host_public_key = (host.exit_code == Some(0))
            .then(|| normalize_ed25519_public_key(&host.stdout))
            .flatten()
            .ok_or_else(invalid)?;
        if expected_host.is_some_and(|expected| expected != host_public_key)
            || desktop.as_ref() == Some(&host_public_key)
            || radio.is_some_and(|(key, _)| {
                normalize_ed25519_public_key(key).as_ref() == Some(&host_public_key)
            })
        {
            return Err(invalid());
        }

        let pod = handle(resources, ResourceKind::Pod, ResourceScope::Compute)?;
        let api: Api<Pod> = Api::namespaced(
            self.client.api.clone(),
            self.deployment.workload_namespace.name.as_str(),
        );
        let current = self.client.call(
            "read exact SSH key target",
            false,
            api.get(pod.name.as_str()),
        )?;
        let observed = pod.observe(&self.deployment, &current.metadata)?;
        if current
            .metadata
            .annotations
            .as_ref()
            .and_then(|annotations| annotations.get(objects::KEYS))
            != Some(&keys)
        {
            self.client.check_pod(&self.deployment, &selected)?;
            let patch = serde_json::json!({"metadata":{"uid":pod.uid,"resourceVersion":observed.resource_version,"annotations":{objects::KEYS:&keys}}});
            let published = self.client.call(
                "publish boot-bound SSH keys",
                true,
                api.patch(
                    pod.name.as_str(),
                    &PatchParams::default(),
                    &Patch::Merge(&patch),
                ),
            )?;
            pod.observe(&self.deployment, &published.metadata)
                .map_err(after_mutation)?;
        }
        (|| {
            // Official SSH clients use Codex's standard control-socket name.
            // Publish the same alias as Docker, bound to this observed listener.
            let control = self.captured(
                &selected,
                &[
                    "/bin/sh".into(),
                    "-c".into(),
                    "mkdir -p -m 0700 \"$1\" && ln -sfn \"$2\" \"$1/app-server-control.sock\" && test -S \"$1/app-server-control.sock\"".into(),
                    "spacesuit-codex-control-socket".into(),
                    format!("/home/{}/.codex/app-server-control", resources.runtime_user().as_str()),
                    process.socket_path.clone(),
                ],
                Zeroizing::default(),
                2048,
                Duration::from_secs(5),
            )?;
            if control.exit_code != Some(0) {
                return Err(invalid());
            }
            let deadline = std::time::Instant::now() + Duration::from_secs(8);
            loop {
                let projected = self.captured(
                    &selected,
                    &[
                        "/usr/bin/cat".into(),
                        "/spacesuit/keys/authorized_keys".into(),
                    ],
                    Zeroizing::default(),
                    8192,
                    Duration::from_secs(2),
                )?;
                if projected.exit_code == Some(0) && projected.stdout == keys.as_bytes() {
                    break;
                }
                if std::time::Instant::now() >= deadline {
                    return Err(invalid());
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            let scanned = self.captured(
                &selected,
                &[
                    "/usr/bin/ssh-keyscan".into(),
                    "-T".into(),
                    "2".into(),
                    "-p".into(),
                    "2222".into(),
                    "-t".into(),
                    "ed25519".into(),
                    "127.0.0.1".into(),
                ],
                Zeroizing::default(),
                8192,
                Duration::from_secs(3),
            )?;
            let matches = std::str::from_utf8(&scanned.stdout)
                .ok()
                .is_some_and(|output| {
                    output.lines().any(|line| {
                        let mut parts = line.split_ascii_whitespace();
                        let _ = parts.next();
                        match (parts.next(), parts.next()) {
                            (Some(kind), Some(encoded)) => {
                                normalize_ed25519_public_key(format!("{kind} {encoded}").as_bytes())
                                    .as_ref()
                                    == Some(&host_public_key)
                            }
                            _ => false,
                        }
                    })
                });
            if scanned.exit_code != Some(0)
                || !matches
                || self.codex_process_lifetime(resources, process)? != lifetime
            {
                return Err(invalid());
            }
            let endpoint = resources.radio_ssh_endpoint().map_err(|_| invalid())?;
            Ok(RuntimeSshReady {
                endpoint: RuntimeSshEndpoint {
                    host_address: endpoint.host.clone(),
                    host_port: endpoint.port,
                    runtime_user: endpoint.runtime_user.clone(),
                },
                radio_endpoint: radio.map(|_| endpoint),
                host_public_key,
            })
        })()
        .map_err(after_mutation)
    }
}
