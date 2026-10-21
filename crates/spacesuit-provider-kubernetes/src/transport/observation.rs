//! One finite read-only observation. Only fixed inspection entrypoints can use
//! the initial Namespace validation; effects keep the ordinary transport fences.
use super::*;
use crate::{
    PrivilegeMode,
    network::{self, policy},
};
use spacesuit_core::{
    backend::CapturedExecResult, codex::package, host_control::Id,
    network_control::KubernetesNetworkTarget,
};
use zeroize::Zeroizing;

pub(crate) const IMAGE_METADATA_LIMIT: usize = 16 * 1024;
pub(crate) const PACKAGE_METADATA_LIMIT: usize = 96 * 1024;
const METADATA_SCRIPT: &str = r#"set -eu
"$1" image-runtime
printf '\0'
printf '\0' >&2
shift
exec "$@"
"#;

fn metadata_command(mode: PrivilegeMode) -> Vec<String> {
    let mut argv = [
        "/bin/sh",
        "-c",
        METADATA_SCRIPT,
        "spacesuit-runtime-metadata",
        EXECUTABLE,
    ]
    .map(str::to_owned)
    .to_vec();
    // The protected image reader and wrapper retain the runtime user's UID.
    if mode != PrivilegeMode::Strong {
        argv.extend(["/usr/bin/sudo", "-n", "--"].map(str::to_owned));
    }
    argv.extend(package::runtime_facts_command());
    argv
}

pub(crate) struct ReadObservation<'a> {
    client: &'a KubernetesClient,
    deployment: &'a Deployment,
}

impl<'a> ReadObservation<'a> {
    pub(crate) fn new(
        client: &'a KubernetesClient,
        deployment: &'a Deployment,
    ) -> Result<Self, KubernetesError> {
        client.check_installation(deployment)?;
        Ok(Self { client, deployment })
    }

    pub(crate) fn finish(self) -> Result<(), KubernetesError> {
        self.client.check_installation(self.deployment)
    }

    pub(crate) fn check_pod(&self, selected: &PodSelection) -> Result<(), KubernetesError> {
        self.client.check_current_pod(self.deployment, selected)
    }

    pub(crate) fn resource(
        &self,
        recorded: &crate::ResourceHandle,
    ) -> Result<Option<crate::ResourceHandle>, KubernetesError> {
        self.client
            .read_resource_metadata(self.deployment, recorded)?
            .map(|metadata| recorded.observe(self.deployment, &metadata))
            .transpose()
    }

    pub(crate) fn pod(
        &self,
        recorded: &crate::ResourceHandle,
    ) -> Result<Option<Pod>, KubernetesError> {
        recorded.check_deployment(self.deployment)?;
        if recorded.kind != crate::ResourceKind::Pod {
            return Err(changed());
        }
        let pods: Api<Pod> = Api::namespaced(
            self.client.api.clone(),
            self.deployment.workload_namespace.name.as_str(),
        );
        let pod = self.client.call(
            "read exact environment Pod",
            false,
            pods.get_opt(recorded.name.as_str()),
        )?;
        if let Some(pod) = &pod {
            recorded.observe(self.deployment, &pod.metadata)?;
        }
        Ok(pod)
    }

    // Only fixed reads immediately following a fresh Pod selection use this.
    fn open_after_selection(
        &self,
        selected: &PodSelection,
        argv: &[String],
    ) -> Result<AttachedProcess, KubernetesError> {
        let process = self
            .client
            .open_selected_exec(selected, argv, true, false)?;
        if let Err(error) = self.check_pod(selected) {
            process.abort();
            return Err(error);
        }
        Ok(process)
    }

    fn captured(
        &self,
        selected: &PodSelection,
        argv: &[String],
        input: Zeroizing<Vec<u8>>,
        maximum: usize,
        timeout: Duration,
    ) -> Result<CapturedExecResult, KubernetesError> {
        self.check_pod(selected)?;
        self.captured_after_selection(selected, argv, input, maximum, timeout)
    }

    fn captured_after_selection(
        &self,
        selected: &PodSelection,
        argv: &[String],
        input: Zeroizing<Vec<u8>>,
        maximum: usize,
        timeout: Duration,
    ) -> Result<CapturedExecResult, KubernetesError> {
        let result = self.client.capture_selected(
            selected,
            input,
            maximum,
            timeout,
            CancellationToken::default(),
            || self.open_after_selection(selected, argv),
        )?;
        self.check_pod(selected)?;
        Ok(result)
    }

    pub(crate) fn primary_after_selection(
        &self,
        selected: &PodSelection,
    ) -> Result<CapturedExecResult, KubernetesError> {
        self.captured_after_selection(
            selected,
            &[EXECUTABLE.into(), "inspect-primary".into()],
            Zeroizing::default(),
            16 * 1024,
            Duration::from_secs(5),
        )
    }

    pub(crate) fn runtime_metadata(
        &self,
        selected: &PodSelection,
        mode: PrivilegeMode,
    ) -> Result<CapturedExecResult, KubernetesError> {
        self.captured(
            selected,
            &metadata_command(mode),
            Zeroizing::default(),
            IMAGE_METADATA_LIMIT + PACKAGE_METADATA_LIMIT + 2,
            Duration::from_secs(10),
        )
    }

    pub(crate) fn runtime_user_check_after_selection(
        &self,
        selected: &PodSelection,
    ) -> Result<CapturedExecResult, KubernetesError> {
        self.captured_after_selection(
            selected,
            &package::runtime_user_check_command(),
            Zeroizing::default(),
            PACKAGE_METADATA_LIMIT,
            Duration::from_secs(5),
        )
    }

    pub(crate) fn policy(
        &self,
        selected: &PodSelection,
    ) -> Result<CapturedExecResult, KubernetesError> {
        let mut input = Zeroizing::new(Vec::new());
        network::write_engine_frame(&mut *input, &policy::PolicyRequest::Inspect)
            .map_err(|_| network::engine_unavailable(false))?;
        self.captured(
            selected,
            &[
                policy::BINARY.into(),
                "policy-services".into(),
                "request".into(),
            ],
            input,
            network::MAX_ENGINE_FRAME_BYTES + 4,
            Duration::from_secs(8),
        )
    }

    pub(crate) fn network(
        &self,
        target: &KubernetesNetworkTarget,
    ) -> Result<network::NetworkEngineResponse, KubernetesError> {
        let selected = self
            .client
            .select_current_network_engine(self.deployment, &target.node_name)?;
        let argv = [
            "/usr/local/bin/spacesuit-runtime-controller",
            "network-engine",
            "connect",
            "--container-id",
            &selected.container_id,
        ]
        .map(String::from);
        let deadline = Instant::now() + crate::client::API_DEADLINE;
        let mut channel =
            KubernetesClient::stream_from_process(self.open_after_selection(&selected, &argv)?)?;
        channel
            .set_deadline(deadline)
            .map_err(|_| network::engine_unavailable(false))?;
        let mut reader = channel
            .take_stdout()
            .ok_or_else(|| network::engine_unavailable(false))?;
        let mut writer = channel
            .take_stdin()
            .ok_or_else(|| network::engine_unavailable(false))?;
        let hello: network::NetworkEngineHello = network::read_engine_frame(&mut reader)
            .map_err(|error| network::frame_failure(error, false))?;
        network::validate_hello(&hello, &selected, &hello.executable_digest)?;
        self.check_pod(&selected)?;
        let request = network::NetworkEngineRequest {
            schema_version: network::EngineVersion::V1,
            kind: network::RequestKind::Request,
            request_id: Id::new(format!("inspect-{}", target.pod_uid)).map_err(|_| changed())?,
            runtime_id: self.deployment.runtime_id.clone(),
            workload_namespace_uid: self.deployment.workload_namespace.uid.clone(),
            engine: hello.engine,
            operation: network::NetworkEngineOperation::Inspect,
            desired: None,
            target: Some(target.clone()),
            quiesced: None,
        };
        request.validate(
            &self.deployment.runtime_id,
            &self.deployment.workload_namespace.uid,
            &request.engine,
        )?;
        network::write_engine_frame(&mut writer, &request)
            .map_err(|_| network::engine_unavailable(false))?;
        let response: network::NetworkEngineResponse = network::read_engine_frame(&mut reader)
            .map_err(|error| network::frame_failure(error, false))?;
        response.validate_for(&request)?;
        self.check_pod(&selected)?;
        if Instant::now() >= deadline {
            return Err(network::engine_unavailable(false));
        }
        Ok(response)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{
        convert::Infallible,
        sync::{Mutex, atomic::AtomicUsize},
    };

    // TC-ACC-BACKEND-KUBERNETES-002 / K25: batching preserves both privilege modes.
    #[test]
    fn metadata_elevates_only_default_runtime_facts() {
        for mode in [PrivilegeMode::Default, PrivilegeMode::Strong] {
            let argv = metadata_command(mode);
            assert_eq!(argv[0], "/bin/sh");
            assert_eq!(argv[4], EXECUTABLE);
            let mut facts = package::runtime_facts_command();
            if mode == PrivilegeMode::Default {
                facts.splice(0..0, ["/usr/bin/sudo", "-n", "--"].map(str::to_owned));
            }
            assert_eq!(argv[5..], facts);
        }
    }

    #[test]
    fn read_scope_reuses_namespaces_but_checks_targets_and_result_acceptance() {
        // TC-CON-BACKEND-KUBERNETES-001: reuse is local to reads; replacement
        // at result acceptance or an independent request cannot reuse authority.
        for fault in [0, 1, 2, 3] {
            let deployment: Deployment =
                serde_json::from_value(crate::test_support::deployment()).unwrap();
            let namespace = &deployment.workload_namespace;
            let pod: Pod = serde_json::from_value(json!({"apiVersion":"v1","kind":"Pod",
                "metadata":{"name":"primary-0","namespace":namespace.name,
                    "uid":"00000000-0000-0000-0000-000000000010","annotations":{
                        RUNTIME_ANNOTATION:deployment.runtime_id,NAMESPACE_ANNOTATION:namespace.uid}},
                "spec":{"containers":[{"name":"environment","image":"fixture"}],"nodeName":"worker"},
                "status":{"containerStatuses":[{"name":"environment","containerID":"containerd://first",
                    "image":"fixture","imageID":"fixture","ready":true,"restartCount":0,"state":{"running":{}}}]}
            })).unwrap();
            let selected = select(
                &deployment,
                namespace,
                pod.clone(),
                &ObjectName::new("environment").unwrap(),
            )
            .unwrap();
            let namespaces = [
                deployment.system_namespace.clone(),
                deployment.workload_namespace.clone(),
                deployment.network_engine.namespace.clone(),
            ];
            let changed = Arc::new(AtomicBool::new(false));
            let active_fault = changed.clone();
            let reads = Arc::new(Mutex::new(Vec::new()));
            let recorded = reads.clone();
            let namespace_reads = Arc::new(AtomicUsize::new(0));
            let count = namespace_reads.clone();
            let service = tower::service_fn(move |request: http::Request<kube::client::Body>| {
                assert_eq!(request.method(), http::Method::GET);
                recorded
                    .lock()
                    .unwrap()
                    .push(request.uri().path().to_owned());
                let mut status = 200;
                let body = if let Some(namespace) = namespaces.iter().find(|namespace| {
                    request.uri().path()
                        == format!("/api/v1/namespaces/{}", namespace.name.as_str())
                }) {
                    count.fetch_add(1, Ordering::Relaxed);
                    if active_fault.load(Ordering::Acquire) && fault == 3 {
                        status = 503;
                        json!({"apiVersion":"v1","kind":"Status","status":"Failure","reason":"ServiceUnavailable","code":503})
                    } else {
                        let uid = if active_fault.load(Ordering::Acquire) && fault == 1 {
                            "00000000-0000-0000-0000-000000000099"
                        } else {
                            namespace.uid.as_str()
                        };
                        json!({"apiVersion":"v1","kind":"Namespace","metadata":{"name":namespace.name,"uid":uid}})
                    }
                } else {
                    let mut pod = pod.clone();
                    if active_fault.load(Ordering::Acquire) && fault == 2 {
                        pod.status
                            .as_mut()
                            .unwrap()
                            .container_statuses
                            .as_mut()
                            .unwrap()[0]
                            .container_id = Some("containerd://replacement".into());
                    }
                    serde_json::to_value(pod).unwrap()
                };
                let response = http::Response::builder()
                    .status(status)
                    .body(kube::client::Body::from(serde_json::to_vec(&body).unwrap()))
                    .unwrap();
                async move { Ok::<_, Infallible>(response) }
            });
            let client = {
                let _entered = executor().unwrap().enter();
                KubernetesClient::with_test_api(
                    deployment.runtime_id.clone(),
                    kube::Client::new(service, "unused"),
                )
            };
            let observation = ReadObservation::new(&client, &deployment).unwrap();
            observation.check_pod(&selected).unwrap();
            assert_eq!(namespace_reads.load(Ordering::Relaxed), 3);
            changed.store(true, Ordering::Release);
            if fault == 2 {
                assert_eq!(
                    observation.check_pod(&selected).unwrap_err().reason,
                    KubernetesReason::TargetMismatch
                );
            } else if fault == 0 {
                observation.check_pod(&selected).unwrap();
                observation.finish().unwrap();
                assert_eq!(namespace_reads.load(Ordering::Relaxed), 6);
                assert_eq!(reads.lock().unwrap().len(), 8);
            } else {
                let reason = if fault == 1 {
                    KubernetesReason::TargetMismatch
                } else {
                    KubernetesReason::ApiUnavailable
                };
                assert_eq!(observation.finish().unwrap_err().reason, reason);
                assert_eq!(
                    ReadObservation::new(&client, &deployment)
                        .err()
                        .unwrap()
                        .reason,
                    reason
                );
            }
        }
    }
}
