//! K02/K27: single-installation ownership and closed-admission maintenance.
use super::*;
use k8s_openapi::api::core::v1::PersistentVolumeClaim;
use spacesuit_core::runtime_control::RuntimeControllerControlResponse;
use zeroize::Zeroizing;

pub(super) fn single_installation() {
    use crate::InstallationNamespaceRole;
    use std::sync::{Arc, Barrier};
    let gate = Arc::new(Barrier::new(2));
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let attempts = thread::scope(|scope| {
        (0..2)
            .map(|index| {
                let gate = gate.clone();
                scope.spawn(move || {
                    let name = Id::new(format!("single-installation-{nonce}-{index}")).unwrap();
                    let connection = crate::RuntimeConnection::new(
                        name.clone(),
                        Path::new(&std::env::var("SPACESUIT_K8S_TEST_KUBECONFIG").unwrap()),
                        std::env::var("SPACESUIT_K8S_TEST_CONTEXT").unwrap(),
                    )
                    .unwrap();
                    let client = KubernetesClient::connect(&connection).unwrap();
                    gate.wait();
                    let result = client.prepare_installation_namespace(
                        &name,
                        InstallationNamespaceRole::System,
                        None,
                    );
                    (client, name, result)
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect::<Vec<_>>()
    });
    let cleanup = Cleanup {
        client: attempts[0].0.clone(),
        namespaces: attempts
            .iter()
            .filter_map(|(_, _, result)| result.as_ref().ok().cloned())
            .collect(),
    };
    assert_eq!(
        cleanup.namespaces.len(),
        1,
        "exactly one concurrent setup may establish an installation"
    );
    let (winner, name, binding) = attempts
        .iter()
        .find(|(_, _, result)| result.is_ok())
        .unwrap();
    let binding = binding.as_ref().unwrap();
    assert_eq!(
        winner.find_installation(name).unwrap(),
        Some((name.clone(), binding.clone()))
    );
    assert_eq!(
        winner
            .prepare_installation_namespace(name, InstallationNamespaceRole::System, Some(binding))
            .unwrap(),
        *binding
    );
    let (other, other_name, _) = attempts
        .iter()
        .find(|(_, _, result)| result.is_err())
        .unwrap();
    assert!(other.find_installation(other_name).is_err());
    assert!(other.prepare_namespaces(other_name, None).is_err());
    winner.check_namespace(binding).unwrap();
    cleanup.finish();
    eprintln!("installation check: concurrent and later second-installation attempts were refused");
}

pub(super) fn check(
    client: &KubernetesClient,
    deployment: &Deployment,
) -> Result<(), crate::KubernetesError> {
    let claims: Api<PersistentVolumeClaim> = Api::namespaced(
        client.api.clone(),
        deployment.system_namespace.name.as_str(),
    );
    let claim = client.call(
        "bind retained Controller claim",
        false,
        claims.get("controller-state"),
    )?;
    let before = control::ready_system_pod(client, deployment, "controller")?;
    client.set_installation_removing(deployment, true)?;
    client.set_installation_removing(deployment, true)?;
    assert!(
        client
            .require_setup_available(&deployment.system_namespace)
            .is_err()
    );
    assert!(client.install_controller_workload(deployment).is_err());
    assert!(client.start_controller(deployment).is_err());
    client.start_controller_maintenance(deployment)?;
    let selected = client.select_pod(
        deployment,
        &deployment.system_namespace,
        &ObjectName::new("controller-0")?,
        &ObjectName::new("controller")?,
    )?;
    assert_ne!(before.uid, selected.uid);
    assert!(
        client
            .exchange_controller_admin(
                deployment,
                Zeroizing::new(br#"{"kind":"list-projects"}"#.to_vec()),
                false,
                CancellationToken::default(),
            )
            .is_err()
    );
    // Check the actual socket client, independently of the native mode guard.
    let health = client.exec_captured(
        deployment,
        &selected,
        &[
            "/usr/local/bin/spacesuit-runtime-controller",
            "health",
            "--admin-socket",
            "/run/spacesuit-runtime-controller-admin/admin.sock",
        ]
        .map(String::from),
        Zeroizing::new(Vec::new()),
        4096,
        Duration::from_secs(10),
        CancellationToken::default(),
    )?;
    assert_eq!(health.exit_code, Some(1));
    let projects = client.exchange_controller_admin_once(
        deployment,
        Zeroizing::new(br#"{"kind":"list-projects"}"#.to_vec()),
        CancellationToken::default(),
    )?;
    assert_eq!(projects.exit_code, Some(0));
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&projects.stdout).unwrap(),
        json!({"kind":"projects", "projects":[]})
    );
    let health = client.exchange_controller_request_once(
        deployment,
        Zeroizing::new(br#"{"kind":"health"}"#.to_vec()),
        CancellationToken::default(),
    )?;
    assert_eq!(health.exit_code, Some(0));
    let RuntimeControllerControlResponse::Healthy { capability } =
        serde_json::from_slice(&health.stdout).unwrap()
    else {
        panic!("retained Controller capability")
    };
    assert_eq!(capability.runtime_id, deployment.runtime_id);
    assert_eq!(capability.installation_quota, deployment.quotas);
    assert!(capability.environments.is_empty());
    client.start_controller_maintenance(deployment)?;
    client.check_pod(deployment, &selected)?;
    client.stop_controller(deployment)?;
    // A further cleanup invocation reuses the same claim and remains offline.
    client.start_controller_maintenance(deployment)?;
    let retained = client.call(
        "verify retained Controller claim",
        false,
        claims.get("controller-state"),
    )?;
    assert_eq!(retained.metadata.uid, claim.metadata.uid);
    assert_eq!(
        retained.spec.as_ref().unwrap().volume_name,
        claim.spec.unwrap().volume_name
    );
    client.stop_controller(deployment)?;
    client.set_installation_removing(deployment, false)?;
    client.require_setup_available(&deployment.system_namespace)?;
    client.install_controller_workload(deployment)?;
    client.start_controller(deployment)?;
    control::ready_system_pod(client, deployment, "controller")?;
    let restarted = client.exchange_controller_admin(
        deployment,
        Zeroizing::new(br#"{"kind":"list-projects"}"#.to_vec()),
        false,
        CancellationToken::default(),
    )?;
    assert_eq!(restarted.exit_code, Some(0));
    let restored = client.call(
        "verify reinstalled Controller claim",
        false,
        claims.get("controller-state"),
    )?;
    assert_eq!(restored.metadata.uid, retained.metadata.uid);
    assert_eq!(
        restored.spec.unwrap().volume_name,
        retained.spec.as_ref().unwrap().volume_name
    );
    client.stop_controller(deployment)?;
    eprintln!(
        "installation check: removal blocked setup; offline administration and reinstall preserved the exact claim"
    );
    Ok(())
}

pub(super) fn remove(
    client: &KubernetesClient,
    deployment: &Deployment,
    profile: &str,
) -> Result<(), crate::KubernetesError> {
    use k8s_openapi::api::core::v1::ConfigMap;
    let targets = client.installation_removal_targets(deployment)?;
    let nodes = client.node_removal_targets(deployment)?;
    let maps: Api<ConfigMap> = Api::namespaced(
        client.api.clone(),
        deployment.system_namespace.name.as_str(),
    );
    let canary = client.call(
        "create foreign-removal canary",
        true,
        maps.create(
            &PostParams::default(),
            &serde_json::from_value(
                json!({"metadata":{"name":"foreign-removal-canary"},"data":{"value":"preserved"}}),
            )
            .unwrap(),
        ),
    )?;
    assert_eq!(
        client
            .installation_removal_targets(deployment)
            .unwrap_err()
            .reason,
        crate::KubernetesReason::ResourceConflict
    );
    assert_eq!(
        client
            .remove_installation_claims(deployment, &targets)
            .unwrap_err()
            .reason,
        crate::KubernetesReason::ResourceConflict
    );
    let preserved = client.call(
        "verify foreign-removal canary",
        false,
        maps.get("foreign-removal-canary"),
    )?;
    assert_eq!(preserved.metadata.uid, canary.metadata.uid);
    assert_eq!(preserved.data, canary.data);
    client.call(
        "remove exact test canary",
        true,
        maps.delete(
            "foreign-removal-canary",
            &DeleteParams {
                preconditions: Some(Preconditions {
                    uid: canary.metadata.uid,
                    resource_version: preserved.metadata.resource_version,
                }),
                ..Default::default()
            },
        ),
    )?;
    client.stop_node_engine(deployment, &nodes.engine_uid)?;
    let context = std::env::var("SPACESUIT_K8S_DOCKER_CONTEXT").unwrap();
    for node in nodes.nodes.keys() {
        assert!(node.as_str().starts_with(&format!(
            "k3d-{}-",
            std::env::var("SPACESUIT_K8S_TEST_CLUSTER").unwrap()
        )));
        command(&[
            "--context",
            &context,
            "exec",
            node.as_str(),
            "test",
            "-f",
            "/var/lib/kubelet/seccomp/spacesuit/codex.json",
        ]);
    }
    client.install_node_engine(deployment, profile.to_owned())?;
    assert_eq!(client.node_removal_targets(deployment)?, nodes);
    client.set_installation_removing(deployment, true)?;
    client.remove_installation_claims(deployment, &targets)?;
    client.remove_node_files(deployment, &nodes)?;
    client.remove_node_files(deployment, &nodes)?;
    let storage = format!(
        "/var/lib/spacesuit-shared/{}",
        &Digest::of_text(deployment.runtime_id.as_str()).as_str()[7..39]
    );
    for node in nodes.nodes.keys() {
        command(&[
            "--context",
            &context,
            "exec",
            node.as_str(),
            "test",
            "!",
            "-e",
            "/var/lib/kubelet/seccomp/spacesuit/codex.json",
        ]);
        command(&[
            "--context",
            &context,
            "exec",
            node.as_str(),
            "test",
            "!",
            "-e",
            &storage,
        ]);
    }
    client.stop_node_engine(deployment, &nodes.engine_uid)?;
    client.remove_installation_namespaces(deployment, &targets)?;
    client.remove_installation_namespaces(deployment, &targets)?;
    client.retire_storage_configuration(deployment)?;
    eprintln!(
        "installation check: retained engine stop preserved the profile; complete cleanup reclaimed claims, node files, API objects and configuration; foreign objects blocked deletion"
    );
    Ok(())
}
