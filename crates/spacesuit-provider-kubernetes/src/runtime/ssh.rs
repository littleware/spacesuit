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

const SSH_READY_SCRIPT: &str = r#"
set -eu
/usr/bin/timeout --signal=KILL 5 /bin/sh -c '
    mkdir -p -m 0700 "$1" &&
    ln -sfn "$2" "$1/app-server-control.sock" &&
    test -S "$1/app-server-control.sock"
' spacesuit-codex-control-socket "$1" "$2"
/usr/bin/timeout --signal=KILL 8 /bin/sh -c '
    while ! printf "%s" "$1" | /usr/bin/cmp -s - /spacesuit/keys/authorized_keys; do
        /usr/bin/sleep 0.05
    done
' spacesuit-projected-ssh-keys "$3"
exec /usr/bin/timeout --signal=KILL 3 /usr/bin/ssh-keyscan -T 2 -p 2222 -t ed25519 127.0.0.1
"#;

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
        if access == RuntimeTransportAccess::Retained {
            return self
                .spawn_tty_free_exec(
                    resources,
                    &[
                        spacesuit_admission_supervisor::EXECUTABLE.into(),
                        "ssh-relay".into(),
                    ],
                )
                .map(crate::transport::NativeExecution::into_stream);
        }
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
            // Only this batch's SSH scan reaches stdout. Projection polling stays
            // inside its finite command and compares the complete public bytes.
            let scanned = self.captured(
                &selected,
                &[
                    "/bin/sh".into(),
                    "-c".into(),
                    SSH_READY_SCRIPT.into(),
                    "spacesuit-ssh-ready".into(),
                    format!(
                        "/home/{}/.codex/app-server-control",
                        resources.runtime_user().as_str()
                    ),
                    process.socket_path.clone(),
                    keys,
                ],
                Zeroizing::default(),
                8192,
                Duration::from_secs(16),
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

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::SSH_READY_SCRIPT;
    use std::{
        fs,
        os::unix::{fs::PermissionsExt, net::UnixListener},
        path::PathBuf,
        process::Command,
        sync::atomic::{AtomicU64, Ordering},
        time::{Duration, Instant},
    };

    const KEY: &str = "ssh-ed25519 synthetic-desktop\n";
    const SCAN: &str = "[127.0.0.1]:2222 ssh-ed25519 synthetic-host\n";
    static NEXT: AtomicU64 = AtomicU64::new(0);

    struct Fixture {
        root: PathBuf,
        _listener: UnixListener,
    }

    impl Fixture {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "spacesuit ssh's ready-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&root).unwrap();
            let listener = UnixListener::bind(root.join("codex.sock")).unwrap();
            let fixture = Self {
                root,
                _listener: listener,
            };
            fixture.scanner(&format!(
                "test \"$*\" = '-T 2 -p 2222 -t ed25519 127.0.0.1'\nprintf '%s' '{SCAN}'"
            ));
            fixture
        }

        fn scanner(&self, body: &str) {
            let path = self.root.join("scanner");
            fs::write(
                &path,
                format!("#!/bin/sh\nset -eu\n: > \"${{0%/*}}/scanned\"\n{body}\n"),
            )
            .unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        }

        fn command(&self, keys: &str) -> Command {
            // Only the test copy substitutes disposable files and a scanner.
            // Production retains its fixed projection and executable paths.
            let quote = |name| {
                format!(
                    "'{}'",
                    self.root
                        .join(name)
                        .to_str()
                        .unwrap()
                        .replace('\'', "'\\''")
                )
            };
            // The projection path sits inside the outer single-quoted sh -c
            // argument, so preserve its inner quoting through that shell too.
            let projection = quote("authorized_keys").replace('\'', "'\\''");
            let script = SSH_READY_SCRIPT
                .replace("/spacesuit/keys/authorized_keys", &projection)
                .replace("/usr/bin/ssh-keyscan", &quote("scanner"));
            let mut command = Command::new("/bin/sh");
            command
                .args(["-c", &script, "spacesuit-ssh-ready"])
                .arg(self.root.join("control"))
                .arg(self.root.join("codex.sock"))
                .arg(keys);
            command
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.root).unwrap();
        }
    }

    #[test]
    fn ssh_batch_preserves_exact_public_lines_and_scanner_output() {
        for keys in [
            KEY.to_owned(),
            format!(
                "{KEY}from=\"10.0.0.2\",restrict,command=\"/usr/local/bin/spacesuit-agent-session --project-id sample\" ssh-ed25519 synthetic-radio\n"
            ),
        ] {
            let fixture = Fixture::new();
            fs::write(fixture.root.join("authorized_keys"), &keys).unwrap();
            let output = fixture.command(&keys).output().unwrap();
            assert!(output.status.success(), "{:?}", output.stderr);
            assert_eq!(output.stdout, SCAN.as_bytes());
            assert_eq!(
                fs::read_link(fixture.root.join("control/app-server-control.sock")).unwrap(),
                fixture.root.join("codex.sock")
            );
        }
    }

    #[test]
    fn ssh_batch_reopens_projection_until_exact_bytes_arrive() {
        let fixture = Fixture::new();
        let root = fixture.root.clone();
        let publication = std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(5);
            while !root.join("control/app-server-control.sock").exists() {
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(10));
            }
            std::thread::sleep(Duration::from_millis(100));
            assert!(!root.join("scanned").exists());
            fs::write(root.join("next_keys"), KEY).unwrap();
            fs::rename(root.join("next_keys"), root.join("authorized_keys")).unwrap();
        });
        let output = fixture.command(KEY).output();
        publication.join().unwrap();
        let output = output.unwrap();
        assert!(output.status.success(), "{:?}", output.stderr);
        assert_eq!(output.stdout, SCAN.as_bytes());
    }

    #[test]
    fn ssh_batch_rejects_changed_or_missing_newlines_before_scanning() {
        let fixture = Fixture::new();
        for projected in [
            KEY.trim_end().to_owned(),
            format!("{KEY}\n"),
            "wrong\n".into(),
        ] {
            fs::write(fixture.root.join("authorized_keys"), projected).unwrap();
            let started = Instant::now();
            let output = fixture.command(KEY).output().unwrap();
            assert!(!output.status.success());
            assert!(output.stdout.is_empty());
            assert!(!fixture.root.join("scanned").exists());
            assert!(started.elapsed() < Duration::from_secs(12));
        }
    }

    #[test]
    fn ssh_batch_propagates_alias_and_scanner_failures() {
        let fixture = Fixture::new();
        fs::write(fixture.root.join("authorized_keys"), KEY).unwrap();
        fs::remove_file(fixture.root.join("codex.sock")).unwrap();
        assert!(!fixture.command(KEY).status().unwrap().success());
        assert!(!fixture.root.join("scanned").exists());

        let fixture = Fixture::new();
        fs::write(fixture.root.join("authorized_keys"), KEY).unwrap();
        fixture.scanner("exit 7");
        assert_eq!(fixture.command(KEY).status().unwrap().code(), Some(7));
        fixture.scanner("exec /usr/bin/sleep 30");
        let started = Instant::now();
        assert!(!fixture.command(KEY).status().unwrap().success());
        assert!(started.elapsed() < Duration::from_secs(6));
    }
}
