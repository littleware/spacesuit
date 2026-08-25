use std::{thread, time::Duration};

use serde_json::{Value, json};
use spacesuit_core::{
    configuration::Digest,
    kubernetes_targets::{KubernetesTargetError, KubernetesTargetErrorCode},
    projections::SecretBytes,
};
use spacesuit_provider_docker::{DockerFoundationProvider, DockerResourceSet};

use crate::{
    CommandOutput, EnvironmentCommandChannel, EnvironmentFileAuthority, KubernetesUidDelete,
};

const PROXY_LIFETIME: &str = "30s";
const PROXY_OUTPUT_BOUND: usize = 64 * 1024;

pub struct DockerEnvironmentCommandChannel<'a> {
    provider: &'a mut DockerFoundationProvider,
    resources: DockerResourceSet,
}

impl<'a> DockerEnvironmentCommandChannel<'a> {
    #[must_use]
    pub fn new(provider: &'a mut DockerFoundationProvider, resources: DockerResourceSet) -> Self {
        Self {
            provider,
            resources,
        }
    }
}

impl EnvironmentCommandChannel for DockerEnvironmentCommandChannel<'_> {
    fn publish_secret_file(
        &mut self,
        target_path: &str,
        secret: SecretBytes,
        authority: EnvironmentFileAuthority,
    ) -> Result<(), KubernetesTargetError> {
        let result = match authority {
            EnvironmentFileAuthority::Controller => {
                self.provider
                    .publish_controller_secret_file(&self.resources, target_path, secret)
            }
            EnvironmentFileAuthority::Project => {
                self.provider
                    .publish_owned_secret_file(&self.resources, target_path, secret)
            }
        };
        result.map_err(|_| channel_error("Docker secret-file publication failed"))
    }

    fn remove_file(
        &mut self,
        target_path: &str,
        authority: EnvironmentFileAuthority,
    ) -> Result<(), KubernetesTargetError> {
        let result = match authority {
            EnvironmentFileAuthority::Controller => self
                .provider
                .remove_controller_file(&self.resources, target_path),
            EnvironmentFileAuthority::Project => self
                .provider
                .remove_owned_file(&self.resources, target_path),
        };
        result.map_err(|_| channel_error("Docker owned-file removal failed"))
    }

    fn replace_file(
        &mut self,
        staging_path: &str,
        target_path: &str,
    ) -> Result<(), KubernetesTargetError> {
        self.provider
            .replace_owned_file(&self.resources, staging_path, target_path)
            .map_err(|_| channel_error("Docker owned-file replacement failed"))
    }

    fn file_digest(&mut self, absolute_path: &str) -> Result<Digest, KubernetesTargetError> {
        self.provider
            .owned_container_file_digest(&self.resources, absolute_path)
            .map_err(|_| channel_error("Docker environment file inspection failed"))?
            .ok_or_else(|| KubernetesTargetError::tool("environment tool is unavailable"))
    }

    fn execute(
        &mut self,
        argv: &[String],
        stdin: Option<&[u8]>,
        maximum_output_bytes: usize,
    ) -> Result<CommandOutput, KubernetesTargetError> {
        let result = self
            .provider
            .run_controller_exec(
                &self.resources,
                argv,
                stdin.map(<[u8]>::to_vec),
                maximum_output_bytes,
            )
            .map_err(|_| channel_error("Docker environment command failed"))?;
        let exit_code = result
            .exit_code
            .ok_or_else(|| channel_error("Docker environment command had no exit status"))?;
        CommandOutput::new(exit_code, result.stdout, result.stderr)
    }

    fn execute_project(
        &mut self,
        argv: &[String],
        stdin: Option<&[u8]>,
        maximum_output_bytes: usize,
    ) -> Result<CommandOutput, KubernetesTargetError> {
        let result = self
            .provider
            .run_tty_free_exec(
                &self.resources,
                argv,
                stdin.map(<[u8]>::to_vec),
                maximum_output_bytes,
            )
            .map_err(|_| channel_error("Docker project command failed"))?;
        let exit_code = result
            .exit_code
            .ok_or_else(|| channel_error("Docker project command had no exit status"))?;
        CommandOutput::new(exit_code, result.stdout, result.stderr)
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
        let request_digest = Digest::of_json(
            &serde_json::to_value(requests)
                .map_err(|_| KubernetesTargetError::contract("UID delete batch is malformed"))?,
        )
        .map_err(|_| KubernetesTargetError::contract("UID delete batch is not canonical"))?;
        let socket = format!(
            "/run/spacesuit/controller/kubernetes/delete-{}.sock",
            &request_digest.as_str()[7..23]
        );
        self.remove_file(&socket, EnvironmentFileAuthority::Controller)?;
        let proxy_argv = vec![
            "/usr/bin/timeout".to_owned(),
            PROXY_LIFETIME.to_owned(),
            kubectl.to_owned(),
            format!("--kubeconfig={kubeconfig}"),
            "proxy".to_owned(),
            format!("--unix-socket={socket}"),
            "--accept-hosts=^localhost$".to_owned(),
        ];
        let proxy = self
            .provider
            .spawn_controller_exec(&self.resources, &proxy_argv)
            .map_err(|_| channel_error("Docker Kubernetes proxy could not start"))?;
        let operation = self.delete_through_proxy(&socket, requests);
        let reaped = proxy.wait_with_output().map_err(|_| {
            channel_error("Docker Kubernetes proxy could not be reaped after its bound")
        });
        let removed = self.remove_file(&socket, EnvironmentFileAuthority::Controller);
        if let Ok(output) = &reaped
            && (output.stdout.len() > PROXY_OUTPUT_BOUND
                || output.stderr.len() > PROXY_OUTPUT_BOUND)
        {
            return Err(channel_error(
                "Docker Kubernetes proxy exceeded its output bound",
            ));
        }
        if reaped.is_err() || removed.is_err() {
            return Err(channel_error(
                "Docker Kubernetes proxy cleanup did not complete exactly",
            ));
        }
        operation
    }
}

impl DockerEnvironmentCommandChannel<'_> {
    fn delete_through_proxy(
        &mut self,
        socket: &str,
        requests: &[KubernetesUidDelete],
    ) -> Result<(), KubernetesTargetError> {
        let version_url = "http://localhost/version".to_owned();
        let mut ready = false;
        for _ in 0..20 {
            let output = self.execute(
                &curl_argv(socket, &version_url, &["--fail", "--max-time", "1"]),
                None,
                PROXY_OUTPUT_BOUND,
            );
            if output.is_ok_and(|output| output.exit_code() == 0) {
                ready = true;
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        if !ready {
            return Err(channel_error(
                "Docker Kubernetes proxy did not become ready within its bound",
            ));
        }
        let mut deleted_urls = Vec::with_capacity(requests.len());
        for request in requests {
            let url = format!("http://localhost{}", request.api_path());
            let body = serde_json::to_vec(&json!({
                "apiVersion": "v1",
                "kind": "DeleteOptions",
                "preconditions": {"uid": request.uid()},
                "gracePeriodSeconds": 0,
                "propagationPolicy": "Foreground",
            }))
            .map_err(|_| KubernetesTargetError::contract("UID delete request is malformed"))?;
            let output = self.execute(
                &curl_argv(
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
                PROXY_OUTPUT_BOUND,
            )?;
            let response: Value = serde_json::from_slice(output.stdout())
                .map_err(|_| KubernetesTargetError::partial("UID delete response is malformed"))?;
            let status_receipt = response.get("status").and_then(Value::as_str) == Some("Success")
                && response.pointer("/details/uid").and_then(Value::as_str) == Some(request.uid());
            let object_receipt = response.pointer("/metadata/uid").and_then(Value::as_str)
                == Some(request.uid())
                && response
                    .pointer("/metadata/deletionTimestamp")
                    .and_then(Value::as_str)
                    .is_some();
            let successful = output.exit_code() == 0 && (status_receipt || object_receipt);
            if !successful {
                return Err(KubernetesTargetError::ownership(
                    "UID-exact Kubernetes boundary cleanup was refused",
                ));
            }
            deleted_urls.push(url);
        }
        for url in deleted_urls {
            self.wait_until_absent(socket, &url)?;
        }
        Ok(())
    }

    fn wait_until_absent(&mut self, socket: &str, url: &str) -> Result<(), KubernetesTargetError> {
        for _ in 0..200 {
            let output = self.execute(
                &curl_argv(
                    socket,
                    url,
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
                PROXY_OUTPUT_BOUND,
            )?;
            if output.exit_code() == 0 && output.stdout() == b"404" {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(100));
        }
        Err(KubernetesTargetError::partial(
            "UID-exact Kubernetes deletion did not converge within its bound",
        ))
    }
}

fn curl_argv(socket: &str, url: &str, options: &[&str]) -> Vec<String> {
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

fn channel_error(message: &'static str) -> KubernetesTargetError {
    KubernetesTargetError {
        code: KubernetesTargetErrorCode::K8sRealizationPartial,
        message,
        retryable: true,
        details_digest: Digest::of_text(message),
        redacted: true,
    }
}
