//! K22: a valid retained certificate reaches its real renewal deadline while
//! both installed services run. No clock switch or renewal endpoint is added.
use super::control::{
    HeldControlConnection, controller_health, hub_health, material, ready_system_pod,
};
use super::*;
use crate::installation::tls::tests::{InvalidPeer, invalid_client};
use k8s_openapi::api::{
    apps::v1::StatefulSet,
    core::v1::{PersistentVolume, PersistentVolumeClaim, Secret},
    rbac::v1::{PolicyRule, Role},
};
use kube::api::{Patch, PatchParams};
use spacesuit_core::runtime_control::{
    RuntimeControllerControlRequest, RuntimeControllerControlResponse, hub_control,
    private_tls::ControlTlsRole, read_runtime_controller_frame, write_runtime_controller_frame,
};
use std::io;
use zeroize::Zeroizing;

fn unavailable() -> crate::KubernetesError {
    crate::KubernetesError::new(
        crate::KubernetesReason::AdmissionFailed,
        "automatic control certificate renewal did not complete",
    )
}

fn scale(
    client: &KubernetesClient,
    api: &Api<StatefulSet>,
    uid: &str,
    replicas: i32,
) -> Result<(), crate::KubernetesError> {
    let current = client.call(
        "read renewal fixture Controller",
        false,
        api.get("controller"),
    )?;
    assert_eq!(current.metadata.uid.as_deref(), Some(uid));
    let patch = json!({"metadata":{"uid":uid,"resourceVersion":current.metadata.resource_version},"spec":{"replicas":replicas}});
    client.call(
        "scale renewal fixture Controller",
        true,
        api.patch("controller", &PatchParams::default(), &Patch::Merge(&patch)),
    )?;
    Ok(())
}

fn check_invalid_peers(
    client: &KubernetesClient,
    deployment: &Deployment,
    controller: &PodSelection,
    hub: &PodSelection,
    certificates: &crate::ControlCertificates,
) -> Result<(), crate::KubernetesError> {
    for (role, endpoint) in [
        (ControlTlsRole::Controller, controller),
        (ControlTlsRole::Hub, hub),
    ] {
        for case in std::iter::once(None).chain(InvalidPeer::ALL.into_iter().map(Some)) {
            let config = invalid_client(certificates, role.peer(), case);
            let result = super::control::exchange_with(
                client,
                deployment,
                endpoint,
                |mut socket| {
                    socket.set_read_timeout(Some(Duration::from_secs(5)))?;
                    socket.set_write_timeout(Some(Duration::from_secs(5)))?;
                    let mut connection = rustls::ClientConnection::new(
                        config,
                        certificates.identity().server_name(role)?,
                    )
                    .map_err(io::Error::other)?;
                    while connection.is_handshaking() {
                        connection.complete_io(&mut socket)?;
                    }
                    Ok(rustls::StreamOwned::new(connection, socket))
                },
                |tls| match role {
                    ControlTlsRole::Controller => {
                        write_runtime_controller_frame(
                            &mut *tls,
                            &RuntimeControllerControlRequest::Health,
                        )?;
                        read_runtime_controller_frame::<RuntimeControllerControlResponse>(tls)?;
                        Ok(())
                    }
                    ControlTlsRole::Hub => {
                        hub_control::write_frame(
                            tls,
                            br#"{"action":"status"}"#,
                            hub_control::MAX_HEADER_BYTES,
                        )?;
                        hub_control::write_frame(tls, &[], hub_control::MAX_BODY_BYTES)?;
                        hub_control::read_frame(tls, hub_control::MAX_RESPONSE_BYTES)?;
                        Ok(())
                    }
                },
            );
            assert!(result.is_err(), "{role:?} accepted invalid peer {case:?}");
        }
        // Refusals must occur while this same generation remains healthy.
        controller_health(
            client,
            deployment,
            controller,
            &certificates.hub_material()?,
        )?;
        hub_health(
            client,
            deployment,
            hub,
            &certificates.controller_material()?,
        )?;
    }
    eprintln!(
        "control check: both installed endpoints refused absent, untrusted, wrong-name, wrong-usage and invalid-time peers"
    );
    Ok(())
}

fn set_renewal_rules(
    client: &KubernetesClient,
    roles: &Api<Role>,
    selected: &Role,
    rules: &[PolicyRule],
) -> Result<Role, crate::KubernetesError> {
    let patch = json!({
        "metadata": {
            "uid": selected.metadata.uid,
            "resourceVersion": selected.metadata.resource_version,
        },
        "rules": rules,
    });
    client.call(
        "change exact renewal fixture permission",
        true,
        roles.patch(
            "control-tls-renewal",
            &PatchParams::default(),
            &Patch::Merge(&patch),
        ),
    )
}

pub(super) fn check(
    client: &KubernetesClient,
    deployment: &Deployment,
    initial_controller: &PodSelection,
    hub: &PodSelection,
) -> Result<(), crate::KubernetesError> {
    client.check_pod(deployment, initial_controller)?;
    client.check_pod(deployment, hub)?;
    let system = deployment.system_namespace.name.as_str();
    let pods: Api<Pod> = Api::namespaced(client.api.clone(), system);
    let workloads: Api<StatefulSet> = Api::namespaced(client.api.clone(), system);
    let workload = client.call(
        "select renewal fixture Controller",
        false,
        workloads.get("controller"),
    )?;
    let workload_uid = workload.metadata.uid.as_deref().ok_or_else(unavailable)?;
    let pod = client.call(
        "bind renewal fixture Controller",
        false,
        pods.get(initial_controller.name.as_str()),
    )?;
    assert_eq!(
        pod.metadata.uid.as_deref(),
        Some(initial_controller.uid.as_str())
    );
    assert!(
        pod.metadata
            .owner_references
            .as_ref()
            .unwrap()
            .iter()
            .any(|owner| owner.uid == workload_uid && owner.controller == Some(true))
    );

    let claims: Api<PersistentVolumeClaim> = Api::namespaced(client.api.clone(), system);
    let claim = client.call(
        "read renewal fixture state claim",
        false,
        claims.get("controller-state"),
    )?;
    assert!(
        pod.spec
            .as_ref()
            .unwrap()
            .volumes
            .as_ref()
            .unwrap()
            .iter()
            .any(|volume| volume.name == "state"
                && volume
                    .persistent_volume_claim
                    .as_ref()
                    .is_some_and(|claim| claim.claim_name == "controller-state"))
    );
    let volumes: Api<PersistentVolume> = Api::all(client.api.clone());
    let volume = client.call(
        "bind renewal fixture disk",
        false,
        volumes.get(
            claim
                .spec
                .as_ref()
                .and_then(|spec| spec.volume_name.as_deref())
                .ok_or_else(unavailable)?,
        ),
    )?;
    let volume = volume.spec.ok_or_else(unavailable)?;
    let binding = volume.claim_ref.ok_or_else(unavailable)?;
    assert_eq!(binding.uid, claim.metadata.uid);
    assert_eq!(binding.namespace.as_deref(), Some(system));
    assert_eq!(binding.name.as_deref(), Some("controller-state"));
    let disk = volume.host_path.ok_or_else(unavailable)?.path;
    assert!(disk.starts_with(&format!(
        "/var/lib/spacesuit-shared/{}/",
        &Digest::of_text(deployment.runtime_id.as_str()).as_str()[7..39]
    )));
    assert!(!disk.split('/').any(|part| matches!(part, "." | "..")));
    let state_path = format!("{disk}/runtime-controller/kubernetes/kubernetes-runtime-state.json");
    let context = std::env::var("SPACESUIT_K8S_DOCKER_CONTEXT").unwrap();
    let node = &initial_controller.node_name;
    assert!(node.starts_with("k3d-spacesuit-wp026-impl-"));

    // Prepare a coherent, valid retained generation while no Controller writer
    // exists. Only this fixture preparation stops a service. From the following
    // start onward, the normal owner loop must renew and publish everything.
    scale(client, &workloads, workload_uid, 0)?;
    let deadline = Instant::now() + Duration::from_secs(90);
    loop {
        let current = client.call(
            "confirm quiesced renewal fixture",
            false,
            workloads.get("controller"),
        )?;
        assert_eq!(current.metadata.uid.as_deref(), Some(workload_uid));
        if crate::resources::compute_stopped(&current)
            && client
                .call(
                    "confirm renewal fixture Pod absence",
                    false,
                    pods.get_opt("controller-0"),
                )?
                .is_none()
        {
            break;
        }
        if Instant::now() >= deadline {
            return Err(unavailable());
        }
        thread::sleep(Duration::from_millis(250));
    }
    client.check_installation(deployment)?;
    let raw = private_command(
        "read retained Controller state",
        &["--context", &context, "exec", node, "cat", &state_path],
        Zeroizing::new(Vec::new()),
    );
    let mut state: serde_json::Value = serde_json::from_str(&raw).map_err(|_| unavailable())?;
    assert_eq!(
        state
            .pointer("/controlCertificates/installation")
            .and_then(serde_json::Value::as_str),
        Some(deployment.target_fingerprint()?.as_str())
    );
    assert!(
        state["environments"]
            .as_object()
            .is_some_and(|environments| environments.is_empty())
    );
    let now = SystemTime::now();
    let old = crate::ControlCertificates::issue(
        deployment,
        now - crate::installation::tls::LIFETIME
            + crate::installation::tls::RENEW_BEFORE
            + Duration::from_secs(180),
    )?;
    assert!(!old.renewal_due(now));
    state["controlCertificates"] = serde_json::to_value(&old).map_err(|_| unavailable())?;
    let bytes = Zeroizing::new(serde_json::to_vec(&state).map_err(|_| unavailable())?);
    let output = private_command(
        "prepare near-renewal Controller state",
        &[
            "--context",
            &context,
            "exec",
            "--interactive",
            node,
            "sh",
            "-c",
            "test -f \"$1\" && test ! -L \"$1\" && cat > \"$1\" && sync \"$1\"",
            "renewal-fixture",
            &state_path,
        ],
        bytes,
    );
    assert!(output.is_empty());
    client.check_installation(deployment)?;
    scale(client, &workloads, workload_uid, 1)?;
    let controller = ready_system_pod(client, deployment, "controller")?;
    assert_ne!(controller.uid, initial_controller.uid);
    let old_controller = old.controller_material()?;
    let old_hub = old.hub_material()?;
    let deadline = Instant::now() + Duration::from_secs(90);
    loop {
        if controller_health(client, deployment, &controller, &old_hub).is_ok()
            && hub_health(client, deployment, hub, &old_controller).is_ok()
        {
            break;
        }
        if Instant::now() >= deadline {
            return Err(unavailable());
        }
        thread::sleep(Duration::from_millis(250));
    }
    assert!(
        !old.renewal_due(SystemTime::now()),
        "fixture did not observe the valid generation before it became due"
    );
    eprintln!("control check: valid retained credentials are active before their renewal deadline");
    let roles: Api<Role> = Api::namespaced(client.api.clone(), system);
    let original_role = client.call(
        "bind renewal fixture permission",
        false,
        roles.get("control-tls-renewal"),
    )?;
    assert!(
        original_role
            .metadata
            .owner_references
            .as_ref()
            .is_some_and(|owners| {
                owners.iter().any(|owner| {
                    owner.kind == "Namespace"
                        && owner.name == system
                        && owner.uid == deployment.system_namespace.uid.as_str()
                })
            })
    );
    let original_rules = original_role.rules.as_ref().ok_or_else(unavailable)?;
    let secret_rules: Vec<_> = original_rules
        .iter()
        .enumerate()
        .filter(|(_, rule)| {
            rule.api_groups.as_deref() == Some(&[String::new()][..])
                && rule.resources.as_deref() == Some(&["secrets".into()][..])
        })
        .collect();
    assert_eq!(secret_rules.len(), 1);
    let (secret_index, secret_rule) = secret_rules[0];
    assert_eq!(
        secret_rule.resource_names.as_deref(),
        Some(&["controller-tls".into(), "hub-tls".into()][..])
    );
    let mut denied_rules = original_rules.clone();
    denied_rules[secret_index].resource_names = Some(vec!["controller-tls".into()]);
    // Interrupt only the second Secret publication. All authority belongs to
    // this disposable installation; no Secret bytes or service are edited.
    let denied_role = set_renewal_rules(client, &roles, &original_role, &denied_rules)?;
    assert!(!old.renewal_due(SystemTime::now()));
    check_invalid_peers(client, deployment, &controller, hub, &old)?;
    let secrets: Api<Secret> = Api::namespaced(client.api.clone(), system);
    let initial_ids = ["controller-tls", "hub-tls"].map(|name| {
        client
            .call("bind renewal Secret identity", false, secrets.get(name))
            .unwrap()
            .metadata
            .uid
    });
    let held_controller = HeldControlConnection::open(
        client,
        deployment,
        &controller,
        old.hub_material()?,
        ControlTlsRole::Hub,
    )?;

    let deadline = Instant::now() + Duration::from_secs(240);
    let pending_generation = loop {
        let next = material(client, deployment, "controller-tls")?;
        assert_eq!(
            material(client, deployment, "hub-tls")?.generation(),
            old.generation()
        );
        if next.generation() != old.generation() {
            break next.generation();
        }
        if Instant::now() >= deadline {
            return Err(unavailable());
        }
        thread::sleep(Duration::from_millis(250));
    };
    assert!(old.renewal_due(SystemTime::now()));
    // Read the owner's atomically saved generation to test a valid new peer
    // while publication is incomplete. This witness never writes live state.
    client.check_pod(deployment, &controller)?;
    let raw = private_command(
        "read pending renewal generation",
        &["--context", &context, "exec", node, "cat", &state_path],
        Zeroizing::new(Vec::new()),
    );
    let mut state: serde_json::Value = serde_json::from_str(&raw).map_err(|_| unavailable())?;
    let pending: crate::ControlCertificates =
        serde_json::from_value(state["controlCertificates"].take()).map_err(|_| unavailable())?;
    assert_eq!(pending.installation(), &deployment.target_fingerprint()?);
    assert_eq!(pending.generation(), pending_generation);
    assert!(old.renewal_due(held_controller.require_closed()?));
    assert!(controller_health(client, deployment, &controller, &old_hub).is_err());
    assert!(controller_health(client, deployment, &controller, &pending.hub_material()?).is_err());
    let reply = client.exchange_controller_admin(
        deployment,
        Zeroizing::new(br#"{"kind":"query-installation-quota"}"#.to_vec()),
        CancellationToken::default(),
    )?;
    assert_eq!(reply.exit_code, Some(0));
    let response: serde_json::Value =
        serde_json::from_slice(&reply.stdout).map_err(|_| unavailable())?;
    assert_eq!(
        response,
        json!({"kind":"installation-quota", "quota":deployment.quotas})
    );
    hub_health(client, deployment, hub, &old_controller)?;
    assert!(
        client.check_hub_readiness(deployment).is_err(),
        "installation readiness accepted interrupted mutual authentication"
    );
    let held_hub = HeldControlConnection::open(
        client,
        deployment,
        hub,
        old.controller_material()?,
        ControlTlsRole::Controller,
    )?;
    client.check_pod(deployment, &controller)?;
    client.check_installation(deployment)?;
    let restored_role = set_renewal_rules(client, &roles, &denied_role, original_rules)?;
    assert_eq!(restored_role.metadata.uid, original_role.metadata.uid);
    assert_eq!(restored_role.rules, original_role.rules);
    eprintln!(
        "control check: interrupted renewal closed old and new Controller peers while private administration remained available; original permission restored"
    );

    let deadline = Instant::now() + Duration::from_secs(240);
    let mut readiness_failure = None;
    let (next_controller, next_hub, completed_at) = loop {
        let next_controller = material(client, deployment, "controller-tls")?;
        let next_hub = material(client, deployment, "hub-tls")?;
        if next_controller.generation() != old.generation()
            && next_controller.generation() == next_hub.generation()
            && controller_health(client, deployment, &controller, &next_hub).is_ok()
            && hub_health(client, deployment, hub, &next_controller).is_ok()
        {
            // The Controller accepts its durable in-memory generation before
            // kubelet necessarily replaces its projected client credentials.
            // Completion also needs requests using both Pods' own projections.
            match client.check_hub_readiness(deployment) {
                Ok(()) => break (next_controller, next_hub, SystemTime::now()),
                Err(error) => readiness_failure = Some(error),
            }
        }
        if Instant::now() >= deadline {
            return Err(readiness_failure.unwrap_or_else(unavailable));
        }
        thread::sleep(Duration::from_millis(250));
    };
    assert!(old.renewal_due(completed_at));
    let hub_retired_at = held_hub.require_closed()?;
    assert!(old.renewal_due(hub_retired_at));
    assert!(
        hub_retired_at <= completed_at,
        "old Hub connection retirement was observed after renewal completed"
    );
    assert!(controller_health(client, deployment, &controller, &old_hub).is_err());
    assert!(hub_health(client, deployment, hub, &old_controller).is_err());
    controller_health(client, deployment, &controller, &next_hub)?;
    hub_health(client, deployment, hub, &next_controller)?;
    client.check_hub_readiness(deployment)?;
    assert_eq!(
        ready_system_pod(client, deployment, "controller")?,
        controller
    );
    assert_eq!(ready_system_pod(client, deployment, "hub")?, *hub);
    assert_eq!(
        client
            .call(
                "confirm retained Controller disk",
                false,
                claims.get("controller-state")
            )?
            .metadata
            .uid,
        claim.metadata.uid
    );
    for (name, original) in ["controller-tls", "hub-tls"].into_iter().zip(initial_ids) {
        assert_eq!(
            client
                .call("confirm renewed Secret identity", false, secrets.get(name))?
                .metadata
                .uid,
            original
        );
    }
    eprintln!(
        "control check: automatic renewal reached both running endpoints, closed existing old connections, rejected old peers and retained process/disk/Secret identities"
    );
    Ok(())
}
