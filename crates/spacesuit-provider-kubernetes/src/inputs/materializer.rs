//! A finite helper sees one source directory, no cluster credential or server.
use super::*;
use crate::{
    KubernetesClient, PodSelection,
    installation::{metadata, objects},
};
use k8s_openapi::api::core::v1::Pod;
use kube::{
    Api,
    api::{DeleteParams, Preconditions},
};
use serde_json::json;
use spacesuit_core::{
    process::CancellationToken,
    projections::{ProjectionMount, materialize::live},
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use zeroize::Zeroizing;

const BINARY: &str = "/usr/local/bin/spacesuit-runtime-controller";
const CONTAINER: &str = "source";

impl KubernetesClient {
    /// Registration seeds absent sources. Refresh is a separately explicit
    /// action; retained sources are never captured or uploaded during seed.
    pub fn materialize_sources(
        &self,
        deployment: &Deployment,
        mounts: &[ProjectionMount],
        expected: &PreparedSourceBindings,
        refresh: bool,
    ) -> Result<usize, KubernetesError> {
        let observed = self.prepare_source_bindings(deployment, mounts)?;
        if &observed != expected {
            return Err(invalid());
        }
        let mut selected = BTreeSet::new();
        let mut published = 0;
        for mount in mounts {
            let source = expected
                .bindings
                .iter()
                .find(|source| source.source_id == *mount.projection_id())
                .ok_or_else(invalid)?;
            if selected.insert(&source.binding.relative_path) {
                published += usize::from(self.materialize_source(
                    deployment,
                    mount,
                    &source.binding,
                    refresh,
                )?);
            }
        }
        Ok(published)
    }

    fn materialize_source(
        &self,
        deployment: &Deployment,
        mount: &ProjectionMount,
        binding: &ClusterInputBinding,
        refresh: bool,
    ) -> Result<bool, KubernetesError> {
        self.require_setup_available(&deployment.system_namespace)?;
        let directory = binding
            .relative_path
            .strip_suffix("/data")
            .ok_or_else(invalid)?;
        let nonce = Digest::of_text(&format!(
            "{}:{:?}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|_| invalid())?
        ));
        let name = ObjectName::new(format!("source-{}", &nonce.as_str()[7..39]))?;
        let mut desired: Pod = serde_json::from_value(json!({
            "apiVersion":"v1", "kind":"Pod",
            "spec": {
                "hostUsers":false, "restartPolicy":"Never", "activeDeadlineSeconds":600,
                "nodeSelector":deployment.node_selector(),
                "automountServiceAccountToken":false, "serviceAccountName":deployment.workload_service_account_name,
                "enableServiceLinks":false, "terminationGracePeriodSeconds":30,
                "securityContext":{"runAsUser":1000,"runAsGroup":1000,"runAsNonRoot":true,
                    "fsGroup":1000,"fsGroupChangePolicy":"OnRootMismatch","seccompProfile":{"type":"RuntimeDefault"}},
                "containers":[{"name":CONTAINER,"image":deployment.images.controller.as_str(),
                    "imagePullPolicy":"IfNotPresent", "command":[BINARY,"maintenance"],
                    "securityContext":{"runAsNonRoot":true,"readOnlyRootFilesystem":true,
                        "allowPrivilegeEscalation":false,"capabilities":{"drop":["ALL"]}},
                    "resources":crate::installation::resources(deployment.resources.controller),
                    "volumeMounts":[{"name":"source","mountPath":"/source","subPath":directory}]}],
                "volumes":[{"name":"source","persistentVolumeClaim":{"claimName":binding.claim_name}}]
            }
        })).map_err(|_| invalid())?;
        desired.metadata = metadata(
            deployment,
            &deployment.workload_namespace,
            name.as_str(),
            "source-helper",
        );
        let pods: Api<Pod> = Api::namespaced(
            self.api.clone(),
            deployment.workload_namespace.name.as_str(),
        );
        let created = self.call(
            "create selected source helper",
            true,
            pods.create(&Default::default(), &desired),
        )?;
        objects::require_owned(
            &created.metadata,
            deployment,
            &deployment.workload_namespace,
        )?;
        let uid = created.metadata.uid.clone().ok_or_else(invalid)?;
        let result = (|| {
            let selected = self.wait_source_helper(deployment, &pods, &name, &uid)?;
            let observed = self.prepare_source_bindings(deployment, std::slice::from_ref(mount))?;
            if observed.bindings.first().map(|source| &source.binding) != Some(binding) {
                return Err(invalid());
            }
            let kind = match binding.entry_type {
                InputEntryType::File => "file",
                InputEntryType::Directory => "directory",
            };
            let prefix = [
                BINARY.to_owned(),
                "source-materialize".to_owned(),
                "--kind".to_owned(),
                kind.to_owned(),
            ];
            let inspected = self.exec_captured(
                deployment,
                &selected,
                &[prefix.as_slice(), &["inspect".to_owned()]].concat(),
                Zeroizing::default(),
                4096,
                Duration::from_secs(30),
                CancellationToken::default(),
            )?;
            if inspected.exit_code != Some(0)
                || ![b"present\n".as_slice(), b"absent\n".as_slice()]
                    .contains(&inspected.stdout.as_slice())
            {
                return Err(invalid());
            }
            if !refresh && inspected.stdout == b"present\n" {
                return Ok(false);
            }
            let content = live::capture(mount).map_err(|_| {
                KubernetesError::new(
                    KubernetesReason::StateIncompatible,
                    "selected host source cannot be captured safely",
                )
            })?;
            let digest = Digest::of_bytes(&content);
            let action = if refresh { "refresh" } else { "seed" };
            let result = self.exec_captured(
                deployment,
                &selected,
                &[
                    prefix.as_slice(),
                    &["--digest".to_owned(), digest.to_string(), action.to_owned()],
                ]
                .concat(),
                content,
                4096,
                Duration::from_secs(120),
                CancellationToken::default(),
            )?;
            if result.exit_code != Some(0) || result.stdout != b"complete\n" {
                return Err(KubernetesError {
                    reason: KubernetesReason::StateIncompatible,
                    detail: "live-source publication is incomplete; its partial result is not retried",
                    may_have_mutated: true,
                });
            }
            Ok(true)
        })();
        let cleanup = self.remove_source_helper(&pods, &name, &uid);
        match (result, cleanup) {
            (Ok(value), Ok(())) => Ok(value),
            (Err(_), Err(_)) => Err(KubernetesError {
                reason: KubernetesReason::StateIncompatible,
                detail: "live-source publication is incomplete and helper removal is unconfirmed",
                may_have_mutated: true,
            }),
            (Err(error), Ok(())) => Err(error),
            (Ok(_), Err(error)) => Err(error),
        }
    }

    fn wait_source_helper(
        &self,
        deployment: &Deployment,
        pods: &Api<Pod>,
        name: &ObjectName,
        uid: &str,
    ) -> Result<PodSelection, KubernetesError> {
        let deadline = Instant::now() + Duration::from_secs(90);
        loop {
            let pod = self.call(
                "observe selected source helper",
                false,
                pods.get(name.as_str()),
            )?;
            objects::require_owned(&pod.metadata, deployment, &deployment.workload_namespace)?;
            if pod.metadata.uid.as_deref() != Some(uid) {
                return Err(invalid());
            }
            match pod
                .status
                .as_ref()
                .and_then(|status| status.phase.as_deref())
            {
                Some("Running") => {
                    return crate::transport::select(
                        deployment,
                        &deployment.workload_namespace,
                        pod,
                        &ObjectName::new(CONTAINER)?,
                    );
                }
                Some("Failed" | "Succeeded") => return Err(invalid()),
                _ if Instant::now() >= deadline => {
                    return Err(KubernetesError::new(
                        KubernetesReason::ApiUnavailable,
                        "selected source helper did not become ready",
                    ));
                }
                _ => std::thread::sleep(Duration::from_millis(100)),
            }
        }
    }

    fn remove_source_helper(
        &self,
        pods: &Api<Pod>,
        name: &ObjectName,
        uid: &str,
    ) -> Result<(), KubernetesError> {
        self.call(
            "remove exact source helper",
            true,
            pods.delete(
                name.as_str(),
                &DeleteParams {
                    preconditions: Some(Preconditions {
                        uid: Some(uid.into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            ),
        )?;
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let remaining = self.call(
                "confirm source helper removal",
                false,
                pods.get_opt(name.as_str()),
            )?;
            if remaining
                .as_ref()
                .is_none_or(|pod| pod.metadata.uid.as_deref() != Some(uid))
            {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(KubernetesError {
                    reason: KubernetesReason::ApiUnavailable,
                    detail: "source helper removal is not confirmed",
                    may_have_mutated: true,
                });
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}
