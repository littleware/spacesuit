//! The one setup check uses a tiny owned claim and one temporary Pod at a time.
//! It runs without project data or credentials and removes its exact identities
//! before returning a qualification digest. No launch calls this module.
mod network;

use super::{DEFAULT_CAPABILITIES, metadata, objects, storage};
use crate::{
    ClusterFacts, Deployment, ImagePin, KubernetesClient, KubernetesError, KubernetesReason,
    ObjectName, ObjectUid, PodSelection,
};
use k8s_openapi::{
    api::core::v1::{PersistentVolumeClaim, Pod},
    apimachinery::pkg::apis::meta::v1::ObjectMeta,
};
use kube::{
    Api,
    api::{DeleteParams, Preconditions},
};
use serde_json::json;
use spacesuit_core::{configuration::Digest, host_control::Id, process::CancellationToken};
use std::{
    thread,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

const IO_DEADLINE: Duration = Duration::from_secs(120);
// First provisioning includes ConfigMap projection, the provisioner's reload
// and its reconciliation backoff. It has a separate bound from Pod startup.
const STORAGE_DEADLINE: Duration = Duration::from_secs(300);
const OUTPUT_LIMIT: usize = 16 * 1024;
const CONTAINER: &str = "installation-check";
const STORAGE_CHECK: &str = r#"set -eu
test "$(id -u)" = 1000
awk '$1 == 0 && $2 > 0 { found=1 } END { exit !found }' /proc/self/uid_map
grep -Eq '^Seccomp:[[:space:]]+2$' /proc/self/status
test ! -e /var/run/secrets/kubernetes.io/serviceaccount/token
test "$(sudo -n id -u)" = 0
if sudo -n nft list ruleset >/dev/null 2>&1; then exit 21; fi
if test -e /probe/marker; then
  test "$(cat /probe/marker)" = "$1"
else
  printf '%s' "$1" > /probe/marker.new
  sync -f /probe/marker.new
  mv /probe/marker.new /probe/marker
  sync -f /probe
fi
sudo -n apk add --no-cache sqlite >/dev/null 2>&1
test "$(sqlite3 /probe/state.db 'PRAGMA journal_mode=WAL;')" = wal
sqlite3 /probe/state.db 'CREATE TABLE IF NOT EXISTS canary(value INTEGER NOT NULL); INSERT INTO canary SELECT 17 WHERE NOT EXISTS(SELECT 1 FROM canary);'
test "$(sqlite3 /probe/state.db 'SELECT value FROM canary;')" = 17
sqlite3 /probe/state.db <<'SQL' &
BEGIN IMMEDIATE;
UPDATE canary SET value=17;
.shell touch /run/sqlite-locked
.shell sleep 3
COMMIT;
SQL
holder=$!
for attempt in $(seq 1 100); do test ! -e /run/sqlite-locked || break; sleep 0.05; done
test -e /run/sqlite-locked
if sqlite3 /probe/state.db 'BEGIN IMMEDIATE;' >/dev/null 2>&1; then exit 22; fi
wait "$holder"
test "$(sqlite3 /probe/state.db 'PRAGMA integrity_check;')" = ok
sync -f /probe/state.db
printf 'qualified\n'
"#;

fn failed(reason: KubernetesReason, detail: &'static str) -> KubernetesError {
    KubernetesError {
        reason,
        detail,
        may_have_mutated: true,
    }
}

fn identity(metadata: &ObjectMeta) -> Result<ObjectUid, KubernetesError> {
    ObjectUid::new(metadata.uid.clone().ok_or_else(|| {
        failed(
            KubernetesReason::ResourceConflict,
            "qualification object has no UID",
        )
    })?)
}

struct Probe<'a> {
    client: &'a KubernetesClient,
    deployment: &'a Deployment,
    name: ObjectName,
    uid: ObjectUid,
    selected: Option<PodSelection>,
    network: Option<network::Installed>,
}

impl KubernetesClient {
    pub fn qualify_installation(
        &self,
        deployment: &Deployment,
        facts: &ClusterFacts,
        image: &ImagePin,
        operation: &Id,
    ) -> Result<Digest, KubernetesError> {
        self.check_installation(deployment)?;
        let name = ObjectName::new(format!(
            "check-{}",
            &Digest::of_text(operation.as_str()).as_str()[7..39]
        ))?;
        let namespace = &deployment.workload_namespace;
        let claims: Api<PersistentVolumeClaim> =
            Api::namespaced(self.api.clone(), namespace.name.as_str());
        let claim = objects::reconcile(
            self,
            deployment,
            namespace,
            &claims,
            &storage::claim(deployment, namespace, name.as_str(), 1, true),
        )?;
        let claim_uid = identity(&claim.metadata)?;
        let result = (|| {
            let version = self.call(
                "check installation API version",
                false,
                self.api.apiserver_version(),
            )?;
            if !version.git_version.starts_with("v1.36.") {
                return Err(failed(
                    KubernetesReason::UnsupportedCapability,
                    "installation check requires Kubernetes 1.36",
                ));
            }
            wait_claim(self, deployment, &claims, &name, &claim_uid)?;
            let mut executable = None;
            for node in &facts.nodes {
                let engine = wait(IO_DEADLINE, || {
                    self.network_engine_on_node(deployment, &node.name)
                })?;
                let observed = self.network_engine_executable(deployment, &engine)?;
                if executable
                    .as_ref()
                    .is_some_and(|expected| expected != &observed)
                {
                    return Err(failed(
                        KubernetesReason::ResourceConflict,
                        "nodes run different namespace-engine executables",
                    ));
                }
                executable = Some(observed.clone());
                let pod_name = ObjectName::new(format!(
                    "{}-{}",
                    name.as_str(),
                    &Digest::of_text(&node.name).as_str()[7..15]
                ))?;
                let desired = probe_pod(deployment, image, &pod_name, &name, &node.name)?;
                let pods: Api<Pod> = Api::namespaced(self.api.clone(), namespace.name.as_str());
                let pod = objects::reconcile(self, deployment, namespace, &pods, &desired)?;
                let mut probe = Probe {
                    client: self,
                    deployment,
                    name: pod_name,
                    uid: identity(&pod.metadata)?,
                    selected: None,
                    network: None,
                };
                let checked = (|| {
                    let selected = wait(IO_DEADLINE, || {
                        self.check_installation(deployment)?;
                        let pod = self.call(
                            "observe installation check startup",
                            false,
                            pods.get(probe.name.as_str()),
                        )?;
                        if identity(&pod.metadata)? != probe.uid
                            || !pod.spec.as_ref().is_some_and(|spec| {
                                spec.node_name.as_deref() == Some(&node.name)
                                    && spec.containers.len() == 1
                                    && spec.containers[0].image.as_deref() == Some(image.as_str())
                            })
                        {
                            return Err(failed(
                                KubernetesReason::ResourceConflict,
                                "installation check Pod identity changed",
                            ));
                        }
                        let running = pod
                            .status
                            .as_ref()
                            .and_then(|status| status.container_statuses.as_ref())
                            .is_some_and(|statuses| {
                                statuses.iter().any(|status| {
                                    status.name == CONTAINER
                                        && status
                                            .state
                                            .as_ref()
                                            .is_some_and(|state| state.running.is_some())
                                })
                            });
                        if !running {
                            return Err(failed(
                                KubernetesReason::SchedulingBlocked,
                                "installation check Pod startup is pending",
                            ));
                        }
                        crate::transport::select(
                            deployment,
                            namespace,
                            pod,
                            &ObjectName::new(CONTAINER)?,
                        )
                    })?;
                    if selected.uid != probe.uid || selected.node_name != node.name {
                        return Err(failed(
                            KubernetesReason::TargetMismatch,
                            "qualification Pod changed before execution",
                        ));
                    }
                    probe.selected = Some(selected.clone());
                    // Positive and negative packet controls run once in setup,
                    // before any real project or credential reaches the runtime.
                    let installed = network::prepare(
                        self, deployment, &selected, &engine, &observed, operation,
                    )?;
                    probe.network = Some(installed);
                    network::check(self, deployment, &selected, probe.network.as_ref().unwrap())?;
                    let output = self.qualification_exec(
                        deployment,
                        &selected,
                        &[
                            "/bin/sh",
                            "-c",
                            STORAGE_CHECK,
                            "spacesuit-installation-check",
                            operation.as_str(),
                        ],
                    )?;
                    if output != b"qualified\n" {
                        return Err(failed(
                            KubernetesReason::StorageUnavailable,
                            "storage, user namespace or Codex sandbox check failed",
                        ));
                    }
                    Ok(())
                })();
                let cleanup = probe.finish();
                checked?;
                cleanup?;
            }
            let executable = executable.ok_or_else(|| {
                failed(
                    KubernetesReason::SchedulingBlocked,
                    "installation has no qualified node",
                )
            })?;
            self.check_installation(deployment)?;
            Digest::of_json(&json!({
                "kubernetes": version.git_version, "nodes": facts.nodes,
                "storageClass": deployment.storage.class_name,
                "storage": {"idmapped": true, "fsyncRename": true, "sqliteWalLocking": true, "sharedNodeAccess": true},
                "hostUsers": false, "profileDigest": facts.profile_digest,
                "engineExecutable": executable,
            })).map_err(|_| failed(KubernetesReason::StateIncompatible, "qualification facts could not be canonicalized"))
        })();
        // A claim is removed only after every check Pod has terminated. PVC
        // protection also keeps a failed cleanup visible instead of discarding it.
        let cleanup = delete_claim(self, deployment, &name, &claim_uid);
        let digest = result?;
        cleanup?;
        Ok(digest)
    }

    fn qualification_exec(
        &self,
        deployment: &Deployment,
        selected: &PodSelection,
        argv: &[&str],
    ) -> Result<Vec<u8>, KubernetesError> {
        let output = self.exec_captured(
            deployment,
            selected,
            &argv
                .iter()
                .map(|item| (*item).to_owned())
                .collect::<Vec<_>>(),
            Zeroizing::new(Vec::new()),
            OUTPUT_LIMIT,
            IO_DEADLINE,
            CancellationToken::default(),
        )?;
        if output.exit_code != Some(0) {
            return Err(failed(
                KubernetesReason::UnsupportedCapability,
                if argv.first() == Some(&"/spacesuit/admission-supervisor") {
                    "installation network-facts command did not pass"
                } else {
                    "installation storage and sandbox command did not pass"
                },
            ));
        }
        Ok(output.stdout)
    }
}

fn probe_pod(
    deployment: &Deployment,
    image: &ImagePin,
    name: &ObjectName,
    claim: &ObjectName,
    node: &str,
) -> Result<Pod, KubernetesError> {
    serde_json::from_value(json!({
        "apiVersion": "v1", "kind": "Pod", "metadata": metadata(deployment, &deployment.workload_namespace, name.as_str(), "installation-check"),
        "spec": {
            "nodeName": node, "hostUsers": false, "automountServiceAccountToken": false,
                "nodeSelector":deployment.node_selector(),
            "serviceAccountName": deployment.workload_service_account_name,
            "enableServiceLinks": false, "restartPolicy": "Never", "terminationGracePeriodSeconds": 10,
            "securityContext": {"runAsUser":1000,"runAsGroup":1000,"fsGroup":1000},
            "containers": [{"name":CONTAINER,"image":image,"imagePullPolicy":"IfNotPresent",
                "command":["/bin/sh","-ec","trap 'exit 0' TERM; while test ! -e /run/qualification.done; do sleep 1; done"],
                "resources":{"requests":{"cpu":"50m","memory":"128Mi"},"limits":{"cpu":"500m","memory":"1024Mi","ephemeral-storage":"512Mi"}},
                "securityContext":{"runAsUser":1000,"runAsGroup":1000,"allowPrivilegeEscalation":true,
                    "capabilities":{"drop":["ALL"],"add":DEFAULT_CAPABILITIES},
                    "seccompProfile":{"type":"Localhost","localhostProfile":"spacesuit/codex.json"}},
                "volumeMounts":[{"name":"check","mountPath":"/probe"},{"name":"run","mountPath":"/run"}]
            }],
            "volumes":[{"name":"check","persistentVolumeClaim":{"claimName":claim}},
                {"name":"run","emptyDir":{"medium":"Memory","sizeLimit":"16Mi"}}]
        }
    })).map_err(|_| failed(KubernetesReason::StateIncompatible, "installation check Pod is invalid"))
}

fn wait_claim(
    client: &KubernetesClient,
    deployment: &Deployment,
    claims: &Api<PersistentVolumeClaim>,
    name: &ObjectName,
    uid: &ObjectUid,
) -> Result<(), KubernetesError> {
    let deadline = Instant::now() + STORAGE_DEADLINE;
    loop {
        client.check_installation(deployment)?;
        let claim = client.call(
            "observe installation check storage",
            false,
            claims.get(name.as_str()),
        )?;
        objects::require_owned(&claim.metadata, deployment, &deployment.workload_namespace)?;
        if &identity(&claim.metadata)? != uid {
            return Err(failed(
                KubernetesReason::ResourceConflict,
                "installation check claim was replaced during provisioning",
            ));
        }
        if claim
            .status
            .as_ref()
            .and_then(|status| status.phase.as_deref())
            == Some("Bound")
        {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(failed(
                KubernetesReason::StorageUnavailable,
                "installation check claim provisioning has not completed",
            ));
        }
        crate::client::wait_change(
            client,
            claims,
            name.as_str(),
            claim.metadata.resource_version.as_deref(),
            deadline,
        )?;
    }
}

fn wait<T>(
    duration: Duration,
    mut read: impl FnMut() -> Result<T, KubernetesError>,
) -> Result<T, KubernetesError> {
    let deadline = Instant::now() + duration;
    loop {
        match read() {
            Ok(value) => return Ok(value),
            Err(error)
                if !matches!(
                    error.reason,
                    KubernetesReason::ApiUnavailable
                        | KubernetesReason::SchedulingBlocked
                        | KubernetesReason::StorageUnavailable
                ) =>
            {
                return Err(error);
            }
            Err(error) if Instant::now() >= deadline => return Err(error),
            Err(_) => thread::sleep(Duration::from_millis(250)),
        }
    }
}

impl Probe<'_> {
    fn finish(self) -> Result<(), KubernetesError> {
        let api: Api<Pod> = Api::namespaced(
            self.client.api.clone(),
            self.deployment.workload_namespace.name.as_str(),
        );
        if let Some(selected) = &self.selected {
            let stopped = self.client.qualification_exec(
                self.deployment,
                selected,
                &["/usr/bin/touch", "/run/qualification.done"],
            );
            // The marker can stop the primary before exec's final identity
            // check. Cleanup depends on exact termination, not that reply.
            let terminated = wait(IO_DEADLINE, || {
                self.client.check_installation(self.deployment)?;
                let pod = self.client.call(
                    "observe installation check termination",
                    false,
                    api.get(self.name.as_str()),
                )?;
                if identity(&pod.metadata)? != self.uid {
                    return Err(failed(
                        KubernetesReason::ResourceConflict,
                        "installation check Pod was replaced",
                    ));
                }
                let status = pod
                    .status
                    .and_then(|status| status.container_statuses)
                    .and_then(|statuses| {
                        statuses.into_iter().find(|status| status.name == CONTAINER)
                    })
                    .filter(|status| status.container_id.as_deref() == Some(&selected.container_id))
                    .and_then(|status| status.state.and_then(|state| state.terminated))
                    .ok_or_else(|| {
                        failed(
                            KubernetesReason::SchedulingBlocked,
                            "installation check termination is pending",
                        )
                    })?;
                Digest::of_json(&json!({"podUid":self.uid,"containerId":selected.container_id,"termination":status}))
                    .map_err(|_| failed(KubernetesReason::StateIncompatible, "termination observation is invalid"))
            })
            .map_err(|observation| stopped.err().unwrap_or(observation))?;
            if let Some(network) = self.network {
                network.remove(self.client, self.deployment, terminated)?;
            }
        }
        self.client.check_installation(self.deployment)?;
        let current = self.client.call(
            "read exact installation check Pod",
            false,
            api.get_opt(self.name.as_str()),
        )?;
        if let Some(current) = current {
            if identity(&current.metadata)? != self.uid {
                return Err(failed(
                    KubernetesReason::ResourceConflict,
                    "installation check Pod was replaced",
                ));
            }
            self.client.call(
                "remove exact installation check Pod",
                true,
                api.delete(
                    self.name.as_str(),
                    &DeleteParams {
                        preconditions: Some(Preconditions {
                            uid: Some(self.uid.as_str().into()),
                            resource_version: current.metadata.resource_version,
                        }),
                        ..Default::default()
                    },
                ),
            )?;
        }
        wait(IO_DEADLINE, || {
            self.client.check_installation(self.deployment)?;
            match self.client.call(
                "confirm installation check Pod removal",
                false,
                api.get_opt(self.name.as_str()),
            )? {
                None => Ok(()),
                Some(pod) if identity(&pod.metadata)? != self.uid => Err(failed(
                    KubernetesReason::ResourceConflict,
                    "installation check Pod was replaced during cleanup",
                )),
                Some(_) => Err(failed(
                    KubernetesReason::SchedulingBlocked,
                    "installation check Pod removal is pending",
                )),
            }
        })
    }
}

fn delete_claim(
    client: &KubernetesClient,
    deployment: &Deployment,
    name: &ObjectName,
    uid: &ObjectUid,
) -> Result<(), KubernetesError> {
    client.check_installation(deployment)?;
    let api: Api<PersistentVolumeClaim> = Api::namespaced(
        client.api.clone(),
        deployment.workload_namespace.name.as_str(),
    );
    if let Some(current) = client.call(
        "read exact installation check claim",
        false,
        api.get_opt(name.as_str()),
    )? {
        if &identity(&current.metadata)? != uid {
            return Err(failed(
                KubernetesReason::ResourceConflict,
                "installation check claim was replaced",
            ));
        }
        client.call(
            "remove exact installation check claim",
            true,
            api.delete(
                name.as_str(),
                &DeleteParams {
                    preconditions: Some(Preconditions {
                        uid: Some(uid.as_str().into()),
                        resource_version: current.metadata.resource_version,
                    }),
                    ..Default::default()
                },
            ),
        )?;
    }
    wait(IO_DEADLINE, || {
        client.check_installation(deployment)?;
        match client.call(
            "confirm installation check claim removal",
            false,
            api.get_opt(name.as_str()),
        )? {
            None => Ok(()),
            Some(claim) if &identity(&claim.metadata)? != uid => Err(failed(
                KubernetesReason::ResourceConflict,
                "installation check claim was replaced during cleanup",
            )),
            Some(_) => Err(failed(
                KubernetesReason::StorageUnavailable,
                "installation check claim removal is pending",
            )),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use kube::{Client, client::Body};
    use std::{
        convert::Infallible,
        sync::{Arc, Mutex},
    };

    #[test]
    fn cleanup_observes_original_termination_after_stop_exec_becomes_unavailable() {
        let deployment: Deployment =
            serde_json::from_value(crate::test_support::deployment()).unwrap();
        let name = ObjectName::new("check-stopped").unwrap();
        let uid = ObjectUid::new("00000000-0000-0000-0000-000000000080").unwrap();
        let image = ImagePin::new(format!("example.test/base@sha256:{}", "a".repeat(64))).unwrap();
        let selected = PodSelection {
            namespace: deployment.workload_namespace.clone(),
            name: name.clone(),
            uid: uid.clone(),
            container_name: ObjectName::new(CONTAINER).unwrap(),
            container_id: "containerd://original-check".into(),
            restart_count: 0,
            node_name: "check-node".into(),
        };
        let mut pod = serde_json::to_value(
            probe_pod(&deployment, &image, &name, &name, &selected.node_name).unwrap(),
        )
        .unwrap();
        pod["metadata"]["uid"] = json!(uid);
        pod["metadata"]["resourceVersion"] = json!("7");
        pod["status"] = json!({"phase":"Succeeded", "containerStatuses":[{
            "name":CONTAINER, "image":image, "imageID":"check-image", "ready":false,
            "restartCount":0, "containerID":selected.container_id,
            "state":{"terminated":{"exitCode":0,"reason":"Completed"}}
        }]});
        let namespaces = [
            deployment.system_namespace.clone(),
            deployment.workload_namespace.clone(),
            deployment.network_engine.namespace.clone(),
        ];
        let path = format!(
            "/api/v1/namespaces/{}/pods/{}",
            deployment.workload_namespace.name.as_str(),
            name.as_str()
        );
        let deleted = Arc::new(Mutex::new(false));
        let observed = deleted.clone();
        let service = tower::service_fn(move |request: http::Request<Body>| {
            let namespaces = namespaces.clone();
            let path = path.clone();
            let pod = pod.clone();
            let deleted = deleted.clone();
            async move {
                let method = request.method().clone();
                let requested_path = request.uri().path().to_owned();
                let body = request.into_body().collect_bytes().await.unwrap();
                let mut deleted = deleted.lock().unwrap();
                let mut status = http::StatusCode::OK;
                let response = if let Some(namespace) = namespaces.iter().find(|namespace| {
                    requested_path == format!("/api/v1/namespaces/{}", namespace.name.as_str())
                }) {
                    assert_eq!(method, http::Method::GET);
                    json!({"apiVersion":"v1","kind":"Namespace","metadata":{"name":namespace.name,"uid":namespace.uid}})
                } else {
                    assert_eq!(requested_path, path, "cleanup must not replay exec");
                    if method == http::Method::DELETE {
                        let options: serde_json::Value = serde_json::from_slice(&body).unwrap();
                        assert_eq!(options["preconditions"]["uid"], pod["metadata"]["uid"]);
                        assert_eq!(options["preconditions"]["resourceVersion"], "7");
                        assert!(!*deleted);
                        *deleted = true;
                        json!({"apiVersion":"v1","kind":"Status","status":"Success","code":200})
                    } else {
                        assert_eq!(method, http::Method::GET);
                        if *deleted {
                            status = http::StatusCode::NOT_FOUND;
                            json!({"apiVersion":"v1","kind":"Status","status":"Failure","reason":"NotFound","code":404})
                        } else {
                            pod
                        }
                    }
                };
                Ok::<_, Infallible>(
                    http::Response::builder()
                        .status(status)
                        .body(Body::from(serde_json::to_vec(&response).unwrap()))
                        .unwrap(),
                )
            }
        });
        let api = {
            let _entered = crate::client::executor().unwrap().enter();
            Client::new(service, "unused")
        };
        let client = KubernetesClient::with_test_api(deployment.runtime_id.clone(), api);
        Probe {
            client: &client,
            deployment: &deployment,
            name,
            uid,
            selected: Some(selected),
            network: None,
        }
        .finish()
        .unwrap();
        assert!(*observed.lock().unwrap());
    }

    #[test]
    fn storage_readiness_watches_binding_and_refuses_a_replaced_claim() {
        // K01/K19: expiration and disconnects relist the original claim.
        // A watch is consumed one event at a time, without collecting history.
        for replaced in [false, true] {
            let deployment: Deployment =
                serde_json::from_value(crate::test_support::deployment()).unwrap();
            let name = ObjectName::new("check-storage").unwrap();
            let uid = ObjectUid::new("00000000-0000-0000-0000-000000000080").unwrap();
            let mut claim = storage::claim(
                &deployment,
                &deployment.workload_namespace,
                name.as_str(),
                1,
                true,
            );
            claim.metadata.uid = Some(uid.as_str().into());
            claim.metadata.resource_version = Some("7".into());
            let mut pending = serde_json::to_value(claim).unwrap();
            pending["status"] = json!({"phase":"Pending"});
            let mut bound = pending.clone();
            bound["status"]["phase"] = "Bound".into();
            bound["spec"]["volumeName"] = "check-volume".into();
            bound["metadata"]["resourceVersion"] = "11".into();
            if replaced {
                bound["metadata"]["uid"] = "00000000-0000-0000-0000-000000000081".into();
            }
            let observed = Arc::new(Mutex::new((pending, 0, 0)));
            let state = observed.clone();
            let namespaces = [
                deployment.system_namespace.clone(),
                deployment.workload_namespace.clone(),
                deployment.network_engine.namespace.clone(),
            ];
            let claim_path = format!(
                "/api/v1/namespaces/{}/persistentvolumeclaims",
                deployment.workload_namespace.name.as_str(),
            );
            let service = tower::service_fn(move |request: http::Request<Body>| {
                assert_eq!(request.method(), http::Method::GET);
                let mut state = state.lock().unwrap();
                let path = request.uri().path();
                let mut status = http::StatusCode::OK;
                let body = if let Some(namespace) = namespaces.iter().find(|namespace| {
                    path == format!("/api/v1/namespaces/{}", namespace.name.as_str())
                }) {
                    json!({"apiVersion":"v1", "kind":"Namespace", "metadata":{
                        "name":namespace.name, "uid":namespace.uid}})
                    .to_string()
                } else if path == claim_path {
                    let query = request.uri().query().unwrap();
                    let watch = state.1;
                    assert!(
                        watch < 4,
                        "watch recovery exceeded its expected request bound"
                    );
                    assert_eq!(state.2, watch + 1, "a watch did not follow an exact GET");
                    assert!(
                        query.contains("watch=true")
                            && query.contains(&format!("resourceVersion={}", 7 + watch))
                            && query
                                .replace("%3D", "=")
                                .contains("fieldSelector=metadata.name=check-storage")
                    );
                    state.1 += 1;
                    state.0["metadata"]["resourceVersion"] = json!((8 + watch).to_string());
                    let expired = json!({"apiVersion":"v1", "kind":"Status", "status":"Failure",
                        "reason":"Expired", "message":"selected watch expired", "code":410});
                    match watch {
                        0 => {
                            status = http::StatusCode::GONE;
                            expired.to_string()
                        }
                        1 => format!("{}\n", json!({"type":"ERROR", "object":expired})),
                        2 => String::new(),
                        3 => {
                            state.0 = bound.clone();
                            format!(
                                "{}\nthis second event must not be consumed\n",
                                json!({"type":"MODIFIED", "object":bound})
                            )
                        }
                        _ => unreachable!(),
                    }
                } else {
                    assert_eq!(path, format!("{claim_path}/check-storage"));
                    state.2 += 1;
                    state.0.to_string()
                };
                let response = http::Response::builder()
                    .status(status)
                    .body(Body::from(body.into_bytes()))
                    .unwrap();
                async move { Ok::<_, Infallible>(response) }
            });
            let api = {
                let _entered = crate::client::executor().unwrap().enter();
                Client::new(service, "unused")
            };
            let claims = Api::namespaced(api.clone(), deployment.workload_namespace.name.as_str());
            let client = KubernetesClient::with_test_api(deployment.runtime_id.clone(), api);
            let result = wait_claim(&client, &deployment, &claims, &name, &uid);
            if replaced {
                assert_eq!(
                    result.unwrap_err().reason,
                    KubernetesReason::ResourceConflict
                );
            } else {
                result.unwrap();
            }
            let observed = observed.lock().unwrap();
            assert_eq!((observed.1, observed.2), (4, 5));
        }
    }
}
