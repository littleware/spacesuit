use std::{
    fs,
    io::Write as _,
    path::PathBuf,
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use spacesuit_core::{
    configuration::Digest,
    host_control::Id,
    kubernetes_targets::{
        CredentialProvider, HostPathBase, HostPathSelection, KubernetesBoundaryLimits,
        KubernetesBoundaryNetwork, KubernetesBoundaryPlan, KubernetesBoundaryQuota,
        KubernetesBoundaryRule, KubernetesBoundaryVerb, KubernetesCredentialBinding,
        KubernetesCredentialMechanism, KubernetesServerIdentity, KubernetesTargetDeclaration,
        KubernetesTargetError, KubernetesTargetKind, KubernetesToolKind, KubernetesToolOperation,
        KubernetesToolSelection, KubernetesVersion, KubernetesVersionRange, OpaqueCredentialHandle,
    },
    projections::{SecretBytes, capture_kubeconfig},
};
use spacesuit_kubernetes_targets::{
    CommandOutput, EnvironmentCommandChannel, EnvironmentFileAuthority, KubernetesTargetController,
    KubernetesUidDelete,
};

#[test]
#[ignore = "requires one explicitly created external k3d cluster and local Docker image"]
fn environment_local_adapter_realizes_and_removes_external_k3d_boundary() {
    let context = required("SPACESUIT_WP012_DOCKER_CONTEXT");
    let image = required("SPACESUIT_WP012_IMAGE");
    let probe_image = required("SPACESUIT_WP012_PROBE_IMAGE");
    let linux_kubectl = PathBuf::from(required("SPACESUIT_WP012_KUBECTL_LINUX"));
    let kubeconfig_path = PathBuf::from(required("SPACESUIT_WP012_KUBECONFIG"));
    let endpoint = required("SPACESUIT_WP012_ENDPOINT");
    let tls_server_name = required("SPACESUIT_WP012_TLS_SERVER_NAME");
    let serial = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let temporary = std::env::temp_dir().join(format!("spacesuit-wp012-{serial}"));
    fs::create_dir(&temporary).unwrap();
    let container = format!("spacesuit-wp012-{serial}");
    docker(
        &context,
        [
            "container".to_owned(),
            "run".to_owned(),
            "--detach".to_owned(),
            "--name".to_owned(),
            container.clone(),
            "--network".to_owned(),
            "bridge".to_owned(),
            "--entrypoint".to_owned(),
            "/usr/bin/sleep".to_owned(),
            image.clone(),
            "600".to_owned(),
        ],
    );
    let _cleanup = ContainerCleanup::new(context.clone(), container.clone());
    docker(
        &context,
        [
            "cp".to_owned(),
            linux_kubectl.to_string_lossy().into_owned(),
            format!("{container}:/usr/local/bin/kubectl"),
        ],
    );
    docker(
        &context,
        [
            "container".to_owned(),
            "exec".to_owned(),
            "--user".to_owned(),
            "0".to_owned(),
            container.clone(),
            "chmod".to_owned(),
            "0555".to_owned(),
            "/usr/local/bin/kubectl".to_owned(),
        ],
    );

    let declaration = declaration(&kubeconfig_path, endpoint, tls_server_name, probe_image);
    let snapshot = capture_kubeconfig(&declaration, &temporary, &temporary).unwrap();
    let channel = LiveDockerChannel::new(context, container);
    let mut controller = KubernetesTargetController::new(channel, declaration.clone());
    let prepared = controller.prepare(snapshot).unwrap();
    let realized = controller.realize(prepared).unwrap();
    assert!(!realized.resources.is_empty());

    let cleanup_snapshot = capture_kubeconfig(&declaration, &temporary, &temporary).unwrap();
    let cleanup_controller = controller.prepare(cleanup_snapshot).unwrap();
    let observed_at = jiff::Timestamp::now().to_string();
    let inspection = controller
        .inspect(&realized, &cleanup_controller, observed_at)
        .unwrap();
    assert!(inspection.unowned_object_digests.is_empty());
    controller.remove(realized, cleanup_controller).unwrap();
    drop(controller);
    fs::remove_dir_all(temporary).unwrap();
}

fn declaration(
    source: &std::path::Path,
    endpoint: String,
    tls_server_name: String,
    probe_image: String,
) -> KubernetesTargetDeclaration {
    let source_value: Value = serde_yaml_ng::from_slice(&fs::read(source).unwrap()).unwrap();
    let context = source_value["current-context"].as_str().unwrap().to_owned();
    let cluster_name = source_value["contexts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["name"] == context)
        .unwrap()["context"]["cluster"]
        .as_str()
        .unwrap();
    let ca = source_value["clusters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["name"] == cluster_name)
        .unwrap()["cluster"]["certificate-authority-data"]
        .as_str()
        .unwrap();
    let ca = STANDARD.decode(ca).unwrap();
    let ca_digest = Digest::of_bytes(&ca);
    let cluster_identity_digest = Digest::of_json(&json!({
        "tlsServerName": tls_server_name,
        "caDigest": ca_digest,
    }))
    .unwrap();
    KubernetesTargetDeclaration {
        target_id: Id::new("development").unwrap(),
        kind: KubernetesTargetKind::ExternalK3d,
        source: HostPathSelection {
            base: HostPathBase::Absolute,
            path: source.to_string_lossy().into_owned(),
        },
        allowed_referenced_roots: Vec::new(),
        context,
        namespace: "spacesuit-wp012".to_owned(),
        target_path: "/home/developer/.kube/config".to_owned(),
        server: KubernetesServerIdentity {
            endpoint,
            tls_server_name,
            ca_digest,
        },
        cluster_identity_digest,
        credential: KubernetesCredentialBinding {
            mechanism: KubernetesCredentialMechanism::ClientCertificate,
            handle: OpaqueCredentialHandle {
                handle_id: Id::new("k3d-admin").unwrap(),
                provider: CredentialProvider::CertificateStore,
                identity_digest: Digest::of_text("k3d-admin"),
            },
        },
        version: KubernetesVersionRange::new(
            KubernetesVersion::new("1.30.0").unwrap(),
            KubernetesVersion::new("1.33.0").unwrap(),
        )
        .unwrap(),
        tools: vec![KubernetesToolSelection {
            tool_id: Id::new("kubectl").unwrap(),
            kind: KubernetesToolKind::Kubectl,
            expected_version: KubernetesVersion::new("1.34.1").unwrap(),
            check_argv: vec![
                "/usr/local/bin/kubectl".to_owned(),
                "version".to_owned(),
                "--client".to_owned(),
                "--output=json".to_owned(),
            ],
            operations: vec![KubernetesToolOperation::Api],
        }],
        boundary: KubernetesBoundaryPlan {
            probe_image: spacesuit_core::kubernetes_targets::KubernetesProbeImage {
                reference: probe_image
                    .split_once('@')
                    .expect("the live probe image is immutable")
                    .0
                    .to_owned(),
                digest: Digest::try_from(
                    probe_image
                        .split_once('@')
                        .expect("the live probe image is immutable")
                        .1
                        .to_owned(),
                )
                .unwrap(),
            },
            service_account_token_ttl_seconds: 900,
            rules: vec![KubernetesBoundaryRule {
                api_group: "core".to_owned(),
                resources: vec!["pods".to_owned()],
                verbs: vec![KubernetesBoundaryVerb::Get],
            }],
            quota: KubernetesBoundaryQuota {
                pods: 4,
                requests_cpu_milli: 1000,
                limits_cpu_milli: 2000,
                requests_memory_bytes: 1_073_741_824,
                limits_memory_bytes: 2_147_483_648,
                persistent_volume_claims: 0,
                requests_storage_bytes: 0,
            },
            limits: KubernetesBoundaryLimits {
                default_request_cpu_milli: 100,
                default_limit_cpu_milli: 500,
                maximum_cpu_milli: 1000,
                default_request_memory_bytes: 134_217_728,
                default_limit_memory_bytes: 536_870_912,
                maximum_memory_bytes: 1_073_741_824,
                default_ephemeral_storage_bytes: 268_435_456,
                maximum_ephemeral_storage_bytes: 1_073_741_824,
            },
            network: KubernetesBoundaryNetwork {
                default: "deny".to_owned(),
                allow_same_namespace_ingress: true,
                allow_same_namespace_egress: true,
                allow_cluster_dns: true,
                egress_cidrs: Vec::new(),
            },
        },
        aks_access: None,
        refresh: "explicit".to_owned(),
        plan_fingerprint: Digest::of_text("wp012-live-plan"),
        target_claim_id_digest: Digest::of_text("wp012-live-claim"),
    }
}

fn required(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} is required"))
}

fn docker<const N: usize>(context: &str, arguments: [String; N]) {
    let status = Command::new("docker")
        .args(["--context", context])
        .args(arguments)
        .status()
        .unwrap();
    assert!(status.success());
}

struct LiveDockerChannel {
    context: String,
    container: String,
}

impl LiveDockerChannel {
    fn new(context: String, container: String) -> Self {
        Self { context, container }
    }

    fn exec_command_as(&self, argv: &[String], interactive: bool, user: &str) -> Command {
        let mut command = Command::new("docker");
        command.args(["--context", self.context.as_str(), "container", "exec"]);
        if interactive {
            command.arg("--interactive");
        }
        command
            .args(["--user", user, self.container.as_str()])
            .args(argv);
        command
    }

    fn run_as(&self, argv: &[&str], user: &str) -> Result<(), KubernetesTargetError> {
        let argv = argv.iter().map(ToString::to_string).collect::<Vec<_>>();
        let status = self
            .exec_command_as(&argv, false, user)
            .status()
            .map_err(|_| KubernetesTargetError::partial("Docker test command could not start"))?;
        if status.success() {
            Ok(())
        } else {
            Err(KubernetesTargetError::partial(
                "Docker test command did not complete successfully",
            ))
        }
    }

    fn validate_file_path(
        path: &str,
        authority: EnvironmentFileAuthority,
    ) -> Result<(), KubernetesTargetError> {
        let prefix = match authority {
            EnvironmentFileAuthority::Controller => "/run/spacesuit/controller/kubernetes/",
            EnvironmentFileAuthority::Project => "/home/developer/",
        };
        let relative = path.strip_prefix(prefix).ok_or_else(|| {
            KubernetesTargetError::contract("test file is outside its authority root")
        })?;
        if relative.is_empty()
            || relative
                .split('/')
                .any(|part| part.is_empty() || part == "." || part == "..")
        {
            return Err(KubernetesTargetError::contract(
                "test file path is not canonical",
            ));
        }
        Ok(())
    }

    fn validate_absolute_file_path(path: &str) -> Result<(), KubernetesTargetError> {
        let relative = path
            .strip_prefix('/')
            .ok_or_else(|| KubernetesTargetError::contract("test file path is not absolute"))?;
        if relative.is_empty()
            || relative
                .split('/')
                .any(|part| part.is_empty() || part == "." || part == "..")
        {
            return Err(KubernetesTargetError::contract(
                "test absolute file path is not canonical",
            ));
        }
        Ok(())
    }

    fn execute_as(
        &self,
        argv: &[String],
        stdin: Option<&[u8]>,
        maximum_output_bytes: usize,
        user: &str,
    ) -> Result<CommandOutput, KubernetesTargetError> {
        let mut command = self.exec_command_as(argv, stdin.is_some(), user);
        command
            .stdin(if stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command
            .spawn()
            .map_err(|_| KubernetesTargetError::partial("environment command could not start"))?;
        if let Some(input) = stdin {
            child
                .stdin
                .take()
                .ok_or_else(|| KubernetesTargetError::partial("command input channel is absent"))?
                .write_all(input)
                .map_err(|_| KubernetesTargetError::partial("environment command input failed"))?;
        }
        let output = child
            .wait_with_output()
            .map_err(|_| KubernetesTargetError::partial("environment command was not reaped"))?;
        if output.stdout.len() > maximum_output_bytes || output.stderr.len() > maximum_output_bytes
        {
            return Err(KubernetesTargetError::partial(
                "environment command output exceeds the test bound",
            ));
        }
        let exit_code = output
            .status
            .code()
            .ok_or_else(|| KubernetesTargetError::partial("environment command was signaled"))?;
        CommandOutput::new(exit_code, output.stdout, output.stderr)
    }
}

impl EnvironmentCommandChannel for LiveDockerChannel {
    fn publish_secret_file(
        &mut self,
        target_path: &str,
        secret: SecretBytes,
        authority: EnvironmentFileAuthority,
    ) -> Result<(), KubernetesTargetError> {
        Self::validate_file_path(target_path, authority)?;
        let user = match authority {
            EnvironmentFileAuthority::Controller => "0:0",
            EnvironmentFileAuthority::Project => "developer",
        };
        let (parent, _) = target_path
            .rsplit_once('/')
            .ok_or_else(|| KubernetesTargetError::contract("test file has no parent"))?;
        self.run_as(&["mkdir", "--parents", parent], user)?;
        self.run_as(&["chmod", "0700", parent], user)?;
        self.run_as(&["test", "!", "-e", target_path], user)?;
        let expected = secret.expose(Digest::of_bytes);
        let argv = vec![
            "dd".to_owned(),
            format!("of={target_path}"),
            "bs=65536".to_owned(),
            "status=none".to_owned(),
            "conv=fsync,excl".to_owned(),
            "oflag=nofollow".to_owned(),
        ];
        let mut child = self
            .exec_command_as(&argv, true, user)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| KubernetesTargetError::partial("secret publication could not start"))?;
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| KubernetesTargetError::partial("secret input channel is absent"))?;
        secret
            .expose(|bytes| stdin.write_all(bytes))
            .map_err(|_| KubernetesTargetError::partial("secret publication was interrupted"))?;
        drop(stdin);
        let status = child
            .wait()
            .map_err(|_| KubernetesTargetError::partial("secret publication was not reaped"))?;
        if !status.success() {
            let _ = self.run_as(&["rm", "--force", target_path], user);
            return Err(KubernetesTargetError::partial(
                "secret publication did not complete successfully",
            ));
        }
        self.run_as(&["chmod", "0600", target_path], user)?;
        if self.file_digest(target_path)? != expected {
            return Err(KubernetesTargetError::partial(
                "published secret digest does not match",
            ));
        }
        Ok(())
    }

    fn remove_file(
        &mut self,
        target_path: &str,
        authority: EnvironmentFileAuthority,
    ) -> Result<(), KubernetesTargetError> {
        Self::validate_file_path(target_path, authority)?;
        let user = match authority {
            EnvironmentFileAuthority::Controller => "0:0",
            EnvironmentFileAuthority::Project => "developer",
        };
        self.run_as(&["test", "!", "-L", target_path], user)?;
        self.run_as(&["rm", "--force", target_path], user)
    }

    fn replace_file(
        &mut self,
        staging_path: &str,
        target_path: &str,
    ) -> Result<(), KubernetesTargetError> {
        Self::validate_file_path(staging_path, EnvironmentFileAuthority::Project)?;
        Self::validate_file_path(target_path, EnvironmentFileAuthority::Project)?;
        if staging_path.rsplit_once('/').map(|value| value.0)
            != target_path.rsplit_once('/').map(|value| value.0)
        {
            return Err(KubernetesTargetError::contract(
                "test file replacement crosses directories",
            ));
        }
        self.run_as(&["test", "-f", staging_path], "developer")?;
        self.run_as(
            &[
                "mv",
                "--force",
                "--no-target-directory",
                staging_path,
                target_path,
            ],
            "developer",
        )
    }

    fn file_digest(&mut self, absolute_path: &str) -> Result<Digest, KubernetesTargetError> {
        Self::validate_absolute_file_path(absolute_path)?;
        let argv = vec!["sha256sum".to_owned(), absolute_path.to_owned()];
        let output = self
            .exec_command_as(&argv, false, "0:0")
            .output()
            .map_err(|_| KubernetesTargetError::partial("file digest command could not start"))?;
        if !output.status.success() {
            return Err(KubernetesTargetError::tool(
                "environment tool file is unavailable",
            ));
        }
        let hash = std::str::from_utf8(&output.stdout)
            .ok()
            .and_then(|value| value.split_ascii_whitespace().next())
            .ok_or_else(|| KubernetesTargetError::partial("file digest response is malformed"))?;
        Digest::try_from(format!("sha256:{hash}"))
            .map_err(|_| KubernetesTargetError::partial("file digest response is invalid"))
    }

    fn execute(
        &mut self,
        argv: &[String],
        stdin: Option<&[u8]>,
        maximum_output_bytes: usize,
    ) -> Result<CommandOutput, KubernetesTargetError> {
        self.execute_as(argv, stdin, maximum_output_bytes, "0:0")
    }

    fn execute_project(
        &mut self,
        argv: &[String],
        stdin: Option<&[u8]>,
        maximum_output_bytes: usize,
    ) -> Result<CommandOutput, KubernetesTargetError> {
        self.execute_as(argv, stdin, maximum_output_bytes, "developer")
    }

    fn delete_uid_exact(
        &mut self,
        kubectl: &str,
        kubeconfig: &str,
        requests: &[KubernetesUidDelete],
    ) -> Result<(), KubernetesTargetError> {
        if requests.is_empty() {
            return Ok(());
        }
        let identity = requests
            .iter()
            .flat_map(|request| [request.api_path(), request.uid()])
            .collect::<String>();
        let digest = Digest::of_text(&identity);
        let socket = format!(
            "/run/spacesuit/controller/kubernetes/delete-{}.sock",
            &digest.as_str()[7..23]
        );
        self.remove_file(&socket, EnvironmentFileAuthority::Controller)?;
        let proxy_argv = vec![
            "/usr/bin/timeout".to_owned(),
            "15s".to_owned(),
            kubectl.to_owned(),
            format!("--kubeconfig={kubeconfig}"),
            "proxy".to_owned(),
            format!("--unix-socket={socket}"),
            "--accept-hosts=^localhost$".to_owned(),
        ];
        let mut proxy = self
            .exec_command_as(&proxy_argv, false, "0:0")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| KubernetesTargetError::partial("test Kubernetes proxy could not start"))?;
        let operation = self.delete_through_proxy(&socket, requests);
        let reaped = proxy
            .wait()
            .map_err(|_| KubernetesTargetError::partial("test Kubernetes proxy was not reaped"));
        let removed = self.remove_file(&socket, EnvironmentFileAuthority::Controller);
        if reaped.is_err() || removed.is_err() {
            return Err(KubernetesTargetError::partial(
                "test Kubernetes proxy cleanup was incomplete",
            ));
        }
        operation
    }
}

impl LiveDockerChannel {
    fn delete_through_proxy(
        &mut self,
        socket: &str,
        requests: &[KubernetesUidDelete],
    ) -> Result<(), KubernetesTargetError> {
        let version_url = "http://localhost/version";
        let mut ready = false;
        for _ in 0..20 {
            let output = self.execute(
                &live_curl_argv(socket, version_url, &["--fail", "--max-time", "1"]),
                None,
                64 * 1024,
            );
            if output.is_ok_and(|output| output.exit_code() == 0) {
                ready = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        if !ready {
            return Err(KubernetesTargetError::partial(
                "test Kubernetes proxy was not ready",
            ));
        }
        for request in requests {
            let url = format!("http://localhost{}", request.api_path());
            let body = serde_json::to_vec(&json!({
                "apiVersion": "v1",
                "kind": "DeleteOptions",
                "preconditions": {"uid": request.uid()},
                "gracePeriodSeconds": 0,
                "propagationPolicy": "Foreground",
            }))
            .unwrap();
            let output = self.execute(
                &live_curl_argv(
                    socket,
                    &url,
                    &[
                        "--fail-with-body",
                        "--max-time",
                        "5",
                        "--request",
                        "DELETE",
                        "--header",
                        "Content-Type: application/json",
                        "--data-binary",
                        "@-",
                    ],
                ),
                Some(&body),
                64 * 1024,
            )?;
            let response: Value = serde_json::from_slice(output.stdout()).unwrap();
            let status_receipt = response.get("status").and_then(Value::as_str) == Some("Success")
                && response.pointer("/details/uid").and_then(Value::as_str) == Some(request.uid());
            let object_receipt = response.pointer("/metadata/uid").and_then(Value::as_str)
                == Some(request.uid())
                && response
                    .pointer("/metadata/deletionTimestamp")
                    .and_then(Value::as_str)
                    .is_some();
            if output.exit_code() != 0 || (!status_receipt && !object_receipt) {
                return Err(KubernetesTargetError::ownership(
                    "test UID-exact deletion was refused",
                ));
            }
            let mut absent = false;
            for _ in 0..30 {
                let status = self.execute(
                    &live_curl_argv(
                        socket,
                        &url,
                        &[
                            "--max-time",
                            "1",
                            "--output",
                            "/dev/null",
                            "--write-out",
                            "%{http_code}",
                        ],
                    ),
                    None,
                    64 * 1024,
                )?;
                if status.exit_code() == 0 && status.stdout() == b"404" {
                    absent = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            if !absent {
                return Err(KubernetesTargetError::partial(
                    "test UID-exact deletion did not converge",
                ));
            }
        }
        Ok(())
    }
}

fn live_curl_argv(socket: &str, url: &str, options: &[&str]) -> Vec<String> {
    let mut argv = vec![
        "/usr/bin/curl".to_owned(),
        "--silent".to_owned(),
        "--show-error".to_owned(),
        "--unix-socket".to_owned(),
        socket.to_owned(),
    ];
    argv.extend(options.iter().map(ToString::to_string));
    argv.push(url.to_owned());
    argv
}

struct ContainerCleanup {
    context: String,
    container: Option<String>,
}

impl ContainerCleanup {
    fn new(context: String, container: String) -> Self {
        Self {
            context,
            container: Some(container),
        }
    }
}

impl Drop for ContainerCleanup {
    fn drop(&mut self) {
        let Some(container) = self.container.take() else {
            return;
        };
        let _ = Command::new("docker")
            .args(["--context", &self.context, "container", "rm", "--force"])
            .arg(container)
            .status();
    }
}
