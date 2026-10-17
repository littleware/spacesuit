//! Authenticated API-exec exchange with the one selected engine incarnation.
use k8s_openapi::api::core::v1::Pod;
use kube::{Api, api::ListParams};
use spacesuit_core::{backend::RuntimeConnection as _, configuration::Digest};
use std::time::Instant;

use super::{contract::mismatch, *};
use crate::{
    Deployment, KubernetesClient, KubernetesError, KubernetesReason, ObjectName, PodSelection,
};

impl KubernetesClient {
    /// Setup observes the executable identity through the pinned, read-only
    /// engine image and the existing authenticated hello. No target operation
    /// is sent. Subsequent exchanges compare against this qualified identity.
    pub fn network_engine_executable(
        &self,
        deployment: &Deployment,
        selected: &PodSelection,
    ) -> Result<Digest, KubernetesError> {
        Ok(self
            .network_engine_hello(deployment, selected)?
            .executable_digest)
    }

    pub fn network_engine_hello(
        &self,
        deployment: &Deployment,
        selected: &PodSelection,
    ) -> Result<NetworkEngineHello, KubernetesError> {
        if self.network_engine_on_node(deployment, &selected.node_name)? != *selected {
            return Err(mismatch("qualified engine changed during selection"));
        }
        let argv = [
            "/usr/local/bin/spacesuit-runtime-controller",
            "network-engine",
            "connect",
            "--container-id",
            &selected.container_id,
        ]
        .map(String::from);
        let mut channel = self.exec_stream(deployment, selected, &argv, true, false)?;
        channel
            .set_deadline(Instant::now() + crate::client::API_DEADLINE)
            .map_err(|_| unavailable(false))?;
        let mut reader = channel.take_stdout().ok_or_else(|| unavailable(false))?;
        let hello: NetworkEngineHello =
            read_engine_frame(&mut reader).map_err(|error| frame_failure(error, false))?;
        validate_hello(&hello, selected, &hello.executable_digest)?;
        self.check_pod(deployment, selected)?;
        Ok(hello)
    }

    pub fn network_engine_on_node(
        &self,
        deployment: &Deployment,
        node: &str,
    ) -> Result<PodSelection, KubernetesError> {
        self.check_installation(deployment)?;
        let namespace = &deployment.network_engine.namespace;
        let pods: Api<Pod> = Api::namespaced(self.api.clone(), namespace.name.as_str());
        let selector = format!(
            "{}=network-engine,{}={}",
            crate::installation::COMPONENT_LABEL,
            crate::installation::RUNTIME_LABEL,
            &Digest::of_text(deployment.runtime_id.as_str()).as_str()[7..39]
        );
        let list = self.call(
            "select node engine",
            false,
            pods.list(
                &ListParams::default()
                    .labels(&selector)
                    .fields(&format!("spec.nodeName={node}")),
            ),
        )?;
        let mut ready = list.items.into_iter().filter(|pod| {
            pod.metadata.deletion_timestamp.is_none()
                && pod.spec.as_ref().is_some_and(|spec| {
                    spec.node_name.as_deref() == Some(node)
                        && spec.containers.len() == 1
                        && spec.containers[0].name == "network-engine"
                        && spec.containers[0].image.as_deref()
                            == Some(deployment.network_engine.image.as_str())
                })
                && pod
                    .status
                    .as_ref()
                    .and_then(|status| status.conditions.as_ref())
                    .is_some_and(|conditions| {
                        conditions.iter().any(|condition| {
                            condition.type_ == "Ready" && condition.status == "True"
                        })
                    })
        });
        let selected = ready.next().ok_or_else(|| unavailable(false))?;
        if ready.next().is_some() {
            return Err(mismatch("node engine selection is ambiguous"));
        }
        let uid = selected
            .metadata
            .uid
            .ok_or_else(|| mismatch("engine UID is absent"))?;
        let current = self.select_pod(
            deployment,
            namespace,
            &ObjectName::new(
                selected
                    .metadata
                    .name
                    .ok_or_else(|| mismatch("engine name is absent"))?,
            )?,
            &ObjectName::new("network-engine")?,
        )?;
        if current.uid.as_str() != uid {
            return Err(mismatch("node engine changed during selection"));
        }
        Ok(current)
    }

    /// The expected executable digest comes from qualification of the selected
    /// system image. Complete the hello binding before transmitting any request.
    pub fn network_engine_request(
        &self,
        deployment: &Deployment,
        selected: &PodSelection,
        expected_executable: &Digest,
        request: impl FnOnce(&NetworkEngineHello) -> Result<NetworkEngineRequest, KubernetesError>,
    ) -> Result<NetworkEngineResponse, KubernetesError> {
        if selected.namespace != deployment.network_engine.namespace
            || selected.container_name.as_str() != "network-engine"
        {
            return Err(mismatch(
                "network control requires the selected engine container",
            ));
        }
        let deadline = Instant::now() + crate::client::API_DEADLINE;
        let argv = [
            "/usr/local/bin/spacesuit-runtime-controller",
            "network-engine",
            "connect",
            "--container-id",
            &selected.container_id,
        ]
        .map(String::from);
        let mut channel = self.exec_stream(deployment, selected, &argv, true, false)?;
        channel
            .set_deadline(deadline)
            .map_err(|_| unavailable(false))?;
        let mut reader = channel.take_stdout().ok_or_else(|| unavailable(false))?;
        let mut writer = channel.take_stdin().ok_or_else(|| unavailable(false))?;
        let hello: NetworkEngineHello =
            read_engine_frame(&mut reader).map_err(|error| frame_failure(error, false))?;
        validate_hello(&hello, selected, expected_executable)?;
        self.check_pod(deployment, selected)?;
        let request = request(&hello)?;
        request.validate(
            &deployment.runtime_id,
            &deployment.workload_namespace.uid,
            &hello.engine,
        )?;
        let mutation = request.operation != NetworkEngineOperation::Inspect;
        write_engine_frame(&mut writer, &request).map_err(|_| unavailable(mutation))?;
        let response: NetworkEngineResponse =
            read_engine_frame(&mut reader).map_err(|error| frame_failure(error, mutation))?;
        response.validate_for(&request).map_err(|mut error| {
            error.may_have_mutated = mutation;
            error
        })?;
        self.check_pod(deployment, selected).map_err(|mut error| {
            error.may_have_mutated = mutation;
            error
        })?;
        if Instant::now() >= deadline {
            return Err(unavailable(mutation));
        }
        Ok(response)
    }
}

fn frame_failure(error: std::io::Error, may_have_mutated: bool) -> KubernetesError {
    let mut failure = match error.kind() {
        std::io::ErrorKind::InvalidData => mismatch("engine frame is invalid"),
        _ => unavailable(may_have_mutated),
    };
    failure.may_have_mutated = may_have_mutated;
    failure
}

fn validate_hello(
    hello: &NetworkEngineHello,
    selected: &PodSelection,
    executable: &Digest,
) -> Result<(), KubernetesError> {
    hello
        .engine
        .validate()
        .map_err(|_| mismatch("engine hello identity is invalid"))?;
    if hello.engine.namespace_uid != selected.namespace.uid.as_str()
        || hello.engine.pod_uid != selected.uid.as_str()
        || hello.engine.container_id != selected.container_id
        || hello.engine.node_name != selected.node_name
        || &hello.executable_digest != executable
    {
        return Err(mismatch(
            "engine hello does not match the API-selected executable and container",
        ));
    }
    Ok(())
}

fn unavailable(may_have_mutated: bool) -> KubernetesError {
    KubernetesError {
        reason: KubernetesReason::ApiUnavailable,
        detail: "namespace engine exchange is unavailable",
        may_have_mutated,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_frames_distinguish_invalid_evidence_from_lost_transport() {
        for (frame, reason) in [
            (Vec::new(), KubernetesReason::ApiUnavailable),
            (vec![0, 0, 0, 2, b'{'], KubernetesReason::ApiUnavailable),
            (vec![0, 0, 0, 1, b'{'], KubernetesReason::TargetMismatch),
            (
                vec![0, 0, 0, 2, b'{', b'}'],
                KubernetesReason::TargetMismatch,
            ),
            (vec![0, 0, 0, 0], KubernetesReason::TargetMismatch),
        ] {
            let error = read_engine_frame::<NetworkEngineHello>(frame.as_slice())
                .map_err(|error| frame_failure(error, false))
                .unwrap_err();
            assert_eq!(error.reason, reason);
            assert!(!error.may_have_mutated);
            for mutation in [false, true] {
                let error = read_engine_frame::<NetworkEngineResponse>(frame.as_slice())
                    .map_err(|error| frame_failure(error, mutation))
                    .unwrap_err();
                assert_eq!(error.reason, reason);
                assert_eq!(error.may_have_mutated, mutation);
            }
        }
    }

    #[test]
    fn hello_rejects_replaced_container_or_unqualified_executable() {
        let request: NetworkEngineRequest =
            serde_json::from_value(crate::test_support::network_request()).unwrap();
        let deployment: Deployment =
            serde_json::from_value(crate::test_support::deployment()).unwrap();
        let selected = PodSelection {
            namespace: deployment.network_engine.namespace,
            name: ObjectName::new("network-engine-node").unwrap(),
            uid: crate::ObjectUid::new(request.engine.pod_uid.clone()).unwrap(),
            container_name: ObjectName::new("network-engine").unwrap(),
            container_id: request.engine.container_id.clone(),
            restart_count: 0,
            node_name: request.engine.node_name.clone(),
        };
        let executable = Digest::of_text("qualified executable");
        let mut hello = NetworkEngineHello {
            schema_version: EngineVersion::V1,
            kind: HelloKind::Hello,
            engine: request.engine,
            executable_digest: executable.clone(),
        };
        validate_hello(&hello, &selected, &executable).unwrap();
        hello.executable_digest = Digest::of_text("changed executable");
        assert!(validate_hello(&hello, &selected, &executable).is_err());
        hello.executable_digest = executable.clone();
        hello.engine.container_id = "containerd://replacement".into();
        assert!(validate_hello(&hello, &selected, &executable).is_err());
    }
}
