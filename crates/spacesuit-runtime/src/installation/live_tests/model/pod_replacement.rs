//! TC-ACC-BACKEND-KUBERNETES-001 / K11: persistent data and closed admission survive primary replacement.
use super::*;
use spacesuit_core::{
    backend::{RuntimeProvider, RuntimeResources, RuntimeTransportAccess},
    configuration::Digest,
    host_control::AdmissionObservation,
    network_control::{
        KubernetesNetworkObservation, KubernetesPolicyServices, KubernetesProgramDisposition,
        KubernetesProgramState,
    },
};
use spacesuit_provider_kubernetes::{
    KubernetesReason, KubernetesResourceSet, KubernetesRuntimeProvider, ResourceKind,
    ResourceScope,
    network::{EngineVersion, NetworkEngineOperation, NetworkEngineRequest, RequestKind},
};
use std::time::Instant;

const TINI: &str = "#!/bin/sh\nprintf 'tini\\n' > /workspace/.k11-tini\n";
const MUTABLE_SUPERVISOR: &str = "#!/bin/sh\nprintf 'supervisor\\n' > /workspace/.k11-supervisor\n";
const TAMPER: &str = r#"import os, subprocess, sys
for path, marker, expected, body in [
    ('/usr/bin/tini', '/workspace/.k11-tini', b'tini\n', sys.argv[1]),
    ('/usr/local/bin/spacesuit-admission-supervisor', '/workspace/.k11-supervisor', b'supervisor\n', sys.argv[2]),
]:
    assert not os.path.lexists(marker)
    with open(path, 'wb') as output:
        output.write(body.encode()); output.flush(); os.fchmod(output.fileno(), 0o755); os.fsync(output.fileno())
    subprocess.run([path], check=True)
    with open(marker, 'rb') as observed:
        assert observed.read() == expected
    os.unlink(marker)
for path in ['/usr/bin', '/usr/local/bin', '/workspace']:
    descriptor = os.open(path, os.O_RDONLY | os.O_DIRECTORY)
    os.fsync(descriptor); os.close(descriptor)
"#;

type Connection = crate::LaunchedEnvironment<KubernetesResourceSet>;

pub(super) fn replace(fixture: &InstalledFixture, project: &Id, environment: &Id) {
    let administration =
        crate::KubernetesControllerAdministration::for_runtime(&fixture.runtime).unwrap();
    let before = update::connection(&administration, project, environment);
    let owned = |kind, scope| {
        before
            .resources
            .handles()
            .iter()
            .find(|h| h.kind == kind && h.scope == scope)
            .unwrap()
    };
    let primary = owned(ResourceKind::Pod, ResourceScope::Compute);
    let disk = owned(
        ResourceKind::PersistentVolumeClaim,
        ResourceScope::Environment,
    );
    let ns = fixture.deployment.workload_namespace.name.as_str();
    let pod = kubectl(&["get", "pod", primary.name.as_str(), "-n", ns]);
    assert_eq!(pod["metadata"]["uid"], primary.uid.as_str());
    let claim = kubectl(&["get", "pvc", disk.name.as_str(), "-n", ns]);
    assert!(claim["metadata"]["uid"] == disk.uid.as_str());
    let volume_name = claim["spec"]["volumeName"].as_str().unwrap();
    let volume = kubectl(&["get", "pv", volume_name]);
    assert!(
        volume["spec"]["claimRef"]["uid"] == disk.uid.as_str()
            && volume["spec"]["claimRef"]["name"] == disk.name.as_str()
            && volume["spec"]["claimRef"]["namespace"] == ns
    );
    let path = volume["spec"]["hostPath"]["path"].as_str().unwrap();
    assert!(
        path.starts_with(&format!(
            "/var/lib/spacesuit-shared/{}/",
            &Digest::of_text(fixture.runtime.runtime_id.as_str()).as_str()[7..39]
        )) && !path.split('/').any(|p| matches!(p, "." | ".."))
    );
    let container = pod["spec"]["containers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "environment")
        .unwrap();
    let roots: Vec<_> = ["usr", "workspace"]
        .iter()
        .map(|root| {
            let mount = container["volumeMounts"]
                .as_array()
                .unwrap()
                .iter()
                .find(|m| m["mountPath"] == format!("/{root}"))
                .unwrap();
            let binding = pod["spec"]["volumes"]
                .as_array()
                .unwrap()
                .iter()
                .find(|v| v["name"] == mount["name"])
                .unwrap();
            assert!(
                binding["persistentVolumeClaim"]["claimName"] == disk.name.as_str()
                    && mount["subPath"] == format!("data/{root}")
            );
            format!("{path}/{}", mount["subPath"].as_str().unwrap())
        })
        .collect();
    let node = pod["spec"]["nodeName"].as_str().unwrap();
    let retained_claims = claims(&fixture.deployment);
    let data = |temporary_present| {
        let markers = marker_snapshot(project, temporary_present);
        let files = exec(
            project,
            &[
                "sh",
                "-c",
                "set -eu; apk info -e python3; sha256sum /workspace/total.py /workspace/test_total.py",
            ],
            true,
        );
        (files, markers)
    };
    let original_data = data(true);
    exec(
        project,
        &["sudo", "python3", "-c", TAMPER, TINI, MUTABLE_SUPERVISOR],
        true,
    );
    // Read only through node tools and captured claim paths; never execute code from the closed disk.
    let witness = |node: &str| {
        assert!(node.starts_with(&format!("k3d-{}-", std::env::var("SPACESUIT_K8S_TEST_CLUSTER").unwrap())));
        let node_uid = node_observation(node)["metadata"]["uid"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(
            kubectl(&["get", "pvc", disk.name.as_str(), "-n", ns])["metadata"]["uid"]
                == disk.uid.as_str()
        );
        let current_volume = kubectl(&["get", "pv", volume_name]);
        assert!(
            current_volume["metadata"]["uid"] == volume["metadata"]["uid"]
                && current_volume["spec"] == volume["spec"]
        );
        let bytes = command(
            "docker",
            &[
                "--context",
                &setting("SPACESUIT_K8S_DOCKER_CONTEXT"),
                "exec",
                node,
                "/bin/sh",
                "-c",
                "set -eu; for marker in .k11-tini .k11-supervisor; do test ! -e \"$2/$marker\"; test ! -L \"$2/$marker\"; done; for file in bin/tini local/bin/spacesuit-admission-supervisor; do sum=$(sha256sum \"$1/$file\"); printf '%s\\n' \"${sum%% *}\"; done",
                "startup-witness",
                &roots[0],
                &roots[1],
            ],
            true,
        );
        assert!(
            bytes
                == format!(
                    "{}\n{}\n",
                    &Digest::of_text(TINI).as_str()[7..],
                    &Digest::of_text(MUTABLE_SUPERVISOR).as_str()[7..]
                )
                .as_bytes()
        );
        assert!(node_observation(node)["metadata"]["uid"] == node_uid);
    };
    witness(node);
    replace_boot(fixture, project, environment, &before, witness);
    assert!(claims(&fixture.deployment) == retained_claims && data(false) == original_data);
    exec(project, &["python3", "-m", "unittest", "-v"], true);
    eprintln!(
        "K11: exact Pod replacement stayed closed despite persistent startup tampering; the witnessed boot was automatically admitted with package, data and claims preserved"
    );
}

fn readback(
    fixture: &InstalledFixture,
    saved: &KubernetesNetworkObservation,
) -> KubernetesNetworkObservation {
    let engine = fixture
        .client
        .network_engine_on_node(&fixture.deployment, &saved.binding.target.node_name)
        .unwrap();
    let executable = fixture
        .client
        .network_engine_executable(&fixture.deployment, &engine)
        .unwrap();
    fixture
        .client
        .network_engine_request(&fixture.deployment, &engine, &executable, |hello| {
            Ok(NetworkEngineRequest {
                schema_version: EngineVersion::V1,
                kind: RequestKind::Request,
                request_id: Id::new("replacement-readback").unwrap(),
                runtime_id: fixture.deployment.runtime_id.clone(),
                workload_namespace_uid: fixture.deployment.workload_namespace.uid.clone(),
                engine: hello.engine.clone(),
                operation: NetworkEngineOperation::Inspect,
                desired: None,
                target: Some(saved.binding.target.clone()),
                quiesced: None,
            })
        })
        .unwrap()
        .result
        .observation
        .unwrap()
}

pub(super) fn replace_boot(
    fixture: &InstalledFixture,
    project: &Id,
    environment: &Id,
    before: &Connection,
    witness: impl Fn(&str),
) -> Connection {
    let administration =
        crate::KubernetesControllerAdministration::for_runtime(&fixture.runtime).unwrap();
    let mut provider =
        KubernetesRuntimeProvider::new(fixture.client.clone(), fixture.deployment.clone()).unwrap();
    let retained_claims = claims(&fixture.deployment);
    let old = before.resources.physical().unwrap();
    let owned = |kind, scope| {
        before
            .resources
            .handles()
            .iter()
            .find(|h| h.kind == kind && h.scope == scope)
            .unwrap()
    };
    let primary = owned(ResourceKind::Pod, ResourceScope::Compute);
    let workload = owned(ResourceKind::StatefulSet, ResourceScope::Compute);
    let ns = fixture.deployment.workload_namespace.name.as_str();
    let pod = kubectl(&["get", "pod", primary.name.as_str(), "-n", ns]);
    assert!(pod["metadata"]["uid"] == primary.uid.as_str() && primary.uid == old.pod_uid);
    let previous = fixture
        .client
        .select_pod(
            &fixture.deployment,
            &fixture.deployment.workload_namespace,
            &primary.name,
            &ObjectName::new("environment").unwrap(),
        )
        .unwrap();
    assert!(
        previous.uid == old.pod_uid
            && previous.container_id == old.container_id
            && previous.restart_count == old.restart_count as i32
    );
    let owner_matches = |pod: &Value| {
        pod["metadata"]["ownerReferences"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| {
                o["kind"] == "StatefulSet"
                    && o["uid"] == workload.uid.as_str()
                    && o["controller"] == true
            })
    };
    assert!(owner_matches(&pod));
    let closed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        fixture.client.stop_controller(&fixture.deployment).unwrap();
        command_with_input(
            "kubectl",
            &[
                "--context",
                &setting("SPACESUIT_K8S_TEST_CONTEXT"),
                "delete",
                "--raw",
                &format!("/api/v1/namespaces/{ns}/pods/{}", primary.name.as_str()),
                "-f",
                "-",
            ],
            true,
            zeroize::Zeroizing::new(
                serde_json::to_vec(&json!({"apiVersion":"v1","kind":"DeleteOptions",
                "preconditions":{"uid":primary.uid}}))
                .unwrap(),
            ),
        );
        let deadline = Instant::now() + Duration::from_secs(240);
        loop {
            assert!(
                Instant::now() < deadline,
                "replacement primary did not reach an inspectable closed boot"
            );
            let next = kubectl(&[
                "get",
                "pod",
                primary.name.as_str(),
                "-n",
                ns,
                "--ignore-not-found",
            ]);
            if !next.is_null() && next["metadata"]["uid"] != pod["metadata"]["uid"] {
                assert!(owner_matches(&next) && next["spec"]["volumes"] == pod["spec"]["volumes"]);
                if let Ok(selected) = fixture.client.select_pod(
                    &fixture.deployment,
                    &fixture.deployment.workload_namespace,
                    &primary.name,
                    &ObjectName::new("environment").unwrap(),
                ) {
                    assert!(
                        selected.uid.as_str() == next["metadata"]["uid"].as_str().unwrap()
                            && selected.restart_count == 0
                    );
                    if let Ok(observed) = fixture.client.exec_captured(
                        &fixture.deployment,
                        &selected,
                        &[
                            "/spacesuit/admission-supervisor".into(),
                            "inspect-primary".into(),
                        ],
                        zeroize::Zeroizing::default(),
                        16 * 1024,
                        Duration::from_secs(8),
                        CancellationToken::default(),
                    ) && observed.exit_code == Some(0)
                        && observed.stderr.is_empty()
                    {
                        let inspected: Value = serde_json::from_slice(&observed.stdout).unwrap();
                        assert!(
                            inspected["state"] == "closed"
                                && inspected["complete"] == true
                                && inspected["appServerProcesses"] == json!([])
                                && inspected["processGeneration"] == 0
                        );
                        assert!(
                            inspected["admissionNonceDigest"].as_str().unwrap()
                                != old.primary.admission_nonce_digest.as_str()
                                && inspected["supervisorIdentityDigest"].as_str().unwrap()
                                    != old.primary.supervisor_identity_digest.as_str()
                        );
                        assert_eq!(claims(&fixture.deployment), retained_claims);
                        witness(&selected.node_name);
                        fixture
                            .client
                            .check_pod(&fixture.deployment, &selected)
                            .unwrap();
                        let stale = fixture
                            .client
                            .exec_stream(
                                &fixture.deployment,
                                &previous,
                                &["sh", "-c", "printf stale > /workspace/.k11-tini"]
                                    .map(String::from),
                                false,
                                false,
                            )
                            .err()
                            .expect("stale Pod selection must refuse exec before connection");
                        assert!(
                            stale.reason == KubernetesReason::TargetMismatch
                                && !stale.may_have_mutated
                        );
                        assert!(
                            provider
                                .open_transport(
                                    &before.resources,
                                    &before.process,
                                    RuntimeTransportAccess::Retained
                                )
                                .is_err(),
                            "retired managed transport reached a replacement boot"
                        );
                        witness(&selected.node_name);
                        let retired = readback(fixture, &old.network);
                        assert!(
                            retired.binding == old.network.binding
                                && retired.program_state == KubernetesProgramState::Mismatched
                                && retired.program_disposition
                                    == KubernetesProgramDisposition::DropAll,
                            "retired network target did not exhibit the drift recovery condition"
                        );
                        break (selected, inspected);
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    }));
    // Restore the Controller even when deletion or a closed-boot assertion fails.
    fixture
        .client
        .start_controller(&fixture.deployment)
        .unwrap();
    wait_ready(&fixture.client, &fixture.deployment).unwrap();
    let (selected, inspected) =
        closed.expect("replacement closed-boot assertion failed; Controller restored");
    let deadline = Instant::now() + Duration::from_secs(600);
    let admitted = loop {
        assert!(
            Instant::now() < deadline,
            "Controller did not automatically admit the witnessed boot"
        );
        if let Ok(ControllerAdminResponse::EnvironmentConnection { connection }) = administration
            .controller_admin(&ControllerAdminRequest::EnvironmentConnection {
                project_id: project.clone(),
                environment_id: environment.clone(),
            })
            && let Some(physical) = connection.resources.physical()
            && connection
                .resources
                .admission_snapshot()
                .is_some_and(|a| a.observation == AdmissionObservation::Healthy)
            && physical.pod_uid != old.pod_uid
        {
            assert!(
                physical.pod_uid == selected.uid
                    && physical.container_id == selected.container_id
                    && physical.restart_count == u32::try_from(selected.restart_count).unwrap()
                    && physical.primary.admission_nonce_digest.as_str()
                        == inspected["admissionNonceDigest"].as_str().unwrap()
                    && physical.primary.supervisor_identity_digest.as_str()
                        == inspected["supervisorIdentityDigest"].as_str().unwrap()
                    && physical.image_digest == old.image_digest
                    && physical.runtime_artifact_digest == old.runtime_artifact_digest
                    && physical.security == old.security
                    && physical.primary.complete
                    && physical.primary.app_server_processes.len() == 1
            );
            assert!(
                connection.resources.primary_ownership() == before.resources.primary_ownership()
                    && connection.resources.compute_instance_id()
                        != before.resources.compute_instance_id()
                    && connection.runtime == before.runtime
                    && connection.process != before.process
            );
            break *connection;
        }
        // EnvironmentConnection is owner work and resets the canonical 60-second
        // service-detection quiet period. Give the real Controller that interval
        // between observations; frequent polling would prevent automatic repair.
        std::thread::sleep(Duration::from_secs(65));
    };
    fixture
        .client
        .check_pod(&fixture.deployment, &selected)
        .unwrap();
    assert_eq!(claims(&fixture.deployment), retained_claims);
    let network = &admitted.resources.physical().unwrap().network;
    let policy: Option<KubernetesNetworkObservation> = serde_json::from_value(
        serde_json::to_value(&admitted.resources).unwrap()["policyNetwork"].clone(),
    )
    .unwrap();
    assert_eq!(
        network.policy_services,
        if policy.is_some() {
            KubernetesPolicyServices::Healthy
        } else {
            KubernetesPolicyServices::NotRequired
        }
    );
    assert_eq!(network.policy_services, old.network.policy_services);
    assert_eq!(
        network.listener_binding_digest,
        network
            .binding
            .bindings
            .policy
            .as_ref()
            .map(|binding| binding.canonical_digest().unwrap())
    );
    for saved in std::iter::once(network).chain(policy.as_ref()) {
        let observed = readback(fixture, saved);
        assert!(
            observed.binding == saved.binding
                && observed.program_digest == saved.program_digest
                && observed.program_state == KubernetesProgramState::Matched
                && observed.program_disposition == KubernetesProgramDisposition::Installed
        );
    }
    admitted
}
