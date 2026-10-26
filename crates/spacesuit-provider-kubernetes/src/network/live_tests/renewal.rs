//! K22: a valid retained certificate reaches its real renewal deadline while
//! both installed services run. No clock switch or renewal endpoint is added.
use super::control::{
    HeldControlConnection, controller_health, hub_health, material, ready_system_pod,
};
use super::*;
use crate::installation::tls::tests::{InvalidPeer, invalid_client};
use crate::{KubernetesResourceSet, KubernetesRuntimeProvider, KubernetesStream};
use k8s_openapi::api::{
    apps::v1::StatefulSet,
    core::v1::{PersistentVolume, PersistentVolumeClaim, Secret},
    rbac::v1::{PolicyRule, Role},
};
use kube::api::{Patch, PatchParams};
use spacesuit_core::{
    backend::{
        ContainerImage, DevContainerAttachIdentity, RuntimeEffect, RuntimeResources,
        RuntimeWorkspaceRequest, removal_preview,
    },
    configuration::{ConfigurationDocument, ResolvedPlan},
    network_control::{KubernetesProgramDisposition, KubernetesProgramState},
    operations::{DestructiveOperation, DurabilityScope},
    projections::PreparedProjectionSet,
    runtime_control::{
        RuntimeControllerControlRequest, RuntimeControllerControlResponse, hub_control,
        private_tls::ControlTlsRole, read_runtime_controller_frame, write_runtime_controller_frame,
    },
};
use std::io;
use zeroize::Zeroizing;

// Leave finite room for Controller readiness, primary admission and invalid
// peers before the actual renewal deadline. All held transport bounds derive
// from the same lead so they cannot expire first and mimic revocation.
const RENEWAL_LEAD_SECONDS: u64 = 420;
pub(super) const RENEWAL_WAIT: Duration = Duration::from_secs(RENEWAL_LEAD_SECONDS + 60);

fn unavailable() -> crate::KubernetesError {
    crate::KubernetesError::new(
        crate::KubernetesReason::AdmissionFailed,
        "automatic control certificate renewal did not complete",
    )
}

// One admitted Default environment owns a finite, deterministic writer. The
// outer installation test retains this owner even when a renewal assertion fails.
pub(super) struct ProtectedWork {
    provider: KubernetesRuntimeProvider,
    plan: ResolvedPlan,
    resources: KubernetesResourceSet,
    stream: Option<KubernetesStream>,
    progress: u64,
}

impl ProtectedWork {
    fn create(
        client: &KubernetesClient,
        deployment: &Deployment,
    ) -> Result<Self, crate::KubernetesError> {
        let document = json!({"schema_version":"1","project":{"name":"renewal-work"},"runtime":"qualification","workspace":{"mode":"local-only"},"container":{"engine":{"host":"deny","private":{"enabled":false}}},"network":{"mode":"default-allow"}});
        let configuration =
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&document).unwrap())
                .unwrap()
                .with_kubernetes_backend(&deployment.backend_configuration()?)
                .unwrap();
        let sources = client.prepare_source_bindings(deployment, &[])?;
        let discovery = client.discover_runtime(deployment)?;
        let binding = discovery.plan_binding(deployment, &sources)?;
        let plan = compile_environment_plan(&configuration, &discovery, &binding);
        let request = RuntimeWorkspaceRequest {
            image_root_layout: (!configuration.network_control_enabled()).then(|| {
                fixture_image_layout(&std::env::var("SPACESUIT_K8S_NETWORK_TEST_IMAGE").unwrap())
            }),
            workspace: spacesuit_core::workspace::prepare_workspace(&configuration, &plan).unwrap(),
            configuration,
            codex_egress: None,
            environment_instance: Default::default(),
            image: ContainerImage::new(std::env::var("SPACESUIT_K8S_NETWORK_TEST_IMAGE").unwrap())
                .unwrap(),
            dev_container_attach: DevContainerAttachIdentity::for_project_root(
                &std::env::current_dir().unwrap(),
            )
            .unwrap(),
            projections: PreparedProjectionSet {
                mounts: Vec::new(),
                environment: Vec::new(),
                files: Vec::new(),
                context_injection: Vec::new(),
                forwarded_secrets: Vec::new(),
                authentication: None,
                managed_codex_requirements: None,
            },
            prior: None,
            rebuild: false,
            cleanup: None,
        };
        let provider = KubernetesRuntimeProvider::new(client.clone(), deployment.clone())?;
        let operation = Id::new("create-renewal-work").unwrap();
        let response = provider
            .realize_environment(
                &RuntimeEffect::new(&operation, "realize", &plan).unwrap(),
                &request,
            )
            .map_err(|error| crate::KubernetesError {
                reason: crate::KubernetesReason::StateIncompatible,
                detail: "renewal protected-work admission failed",
                may_have_mutated: error.may_have_mutated,
            })?;
        response
            .envelope
            .validate_integrity(&response.extension)
            .unwrap();
        let resources = response.payload.ok_or_else(unavailable)?;
        // This witness runs an API-exec shell, not a managed Codex child.
        assert!(
            resources
                .physical()
                .is_some_and(|physical| physical.supports_boot_admission()),
            "renewal work was not admitted"
        );
        assert!(resources.admission_snapshot().is_some_and(|snapshot| {
            snapshot.observation == spacesuit_core::host_control::AdmissionObservation::Healthy
        }));
        assert!(resources.mode() == crate::PrivilegeMode::Default);
        Ok(Self {
            provider,
            plan,
            resources,
            stream: None,
            progress: 0,
        })
    }

    fn start(
        &mut self,
        client: &KubernetesClient,
        deployment: &Deployment,
    ) -> Result<(), crate::KubernetesError> {
        let handle = self
            .resources
            .handles()
            .iter()
            .find(|handle| {
                handle.kind == crate::ResourceKind::Pod
                    && handle.scope == crate::ResourceScope::Compute
            })
            .ok_or_else(unavailable)?;
        let selected = client.select_pod(
            deployment,
            &deployment.workload_namespace,
            &handle.name,
            &ObjectName::new("environment")?,
        )?;
        assert!(selected.uid == handle.uid, "renewal work Pod was replaced");
        let mut stream = client.exec_stream(
            deployment,
            &selected,
            &[
                "/usr/bin/timeout",
                "--kill-after=2s",
                "900s",
                "/bin/sh",
                "-c",
                r#"set -eu
work=/workspace/.spacesuit-renewal-work
test ! -e "$work" && test ! -L "$work"
mkdir -m 700 "$work"
printf '%s\n' "$$" > "$work/pid"
i=0
sum=0
while test ! -e "$work/stop"; do
  i=$((i+1))
  sum=$((sum+i))
  printf '%s %s\n' "$i" "$sum" > "$work/progress.tmp"
  mv -f "$work/progress.tmp" "$work/progress"
  sleep 1
done
test "$i" -gt 0
"#,
            ]
            .map(String::from),
            false,
            false,
        )?;
        stream
            .set_deadline(Instant::now() + Duration::from_secs(905))
            .map_err(|_| unavailable())?;
        self.stream = Some(stream);
        Ok(())
    }

    fn check(
        &mut self,
        client: &KubernetesClient,
        deployment: &Deployment,
        stage: &'static str,
    ) -> Result<(), crate::KubernetesError> {
        assert!(
            self.stream
                .as_mut()
                .unwrap()
                .try_wait()
                .map_err(|_| unavailable())?
                .is_none(),
            "renewal work ended before its stop request"
        );
        let observed = self.provider.observe_environment(&self.resources)?;
        assert!(observed.admission_snapshot().is_some_and(|snapshot| {
            snapshot.observation == spacesuit_core::host_control::AdmissionObservation::Healthy
        }));
        let original = self.resources.physical().ok_or_else(unavailable)?;
        let current = observed.physical().ok_or_else(unavailable)?;
        assert!(
            current.supports_boot_admission(),
            "renewal work lost admission"
        );
        assert!(
            current.pod_uid == original.pod_uid
                && current.container_id == original.container_id
                && current.restart_count == original.restart_count
                && current.primary.admission_nonce_digest
                    == original.primary.admission_nonce_digest
                && current.primary.supervisor_identity_digest
                    == original.primary.supervisor_identity_digest,
            "renewal changed the protected work boot"
        );
        assert!(
            current.storage == original.storage,
            "renewal changed work storage"
        );
        assert!(
            current.security == original.security,
            "renewal changed work protection"
        );
        assert!(
            current.network.program_state == KubernetesProgramState::Matched
                && current.network.program_disposition == KubernetesProgramDisposition::Installed
                && current.network.program_digest == original.network.program_digest
                && current.network.binding == original.network.binding,
            "renewal changed installed work network protection"
        );
        let output = super::workspace::execute(
            client,
            deployment,
            &self.resources,
            &[
                "/bin/sh",
                "-c",
                r#"set -eu
work=/workspace/.spacesuit-renewal-work
for attempt in 1 2 3 4 5; do
  if test -f "$work/progress"; then
    kill -0 "$(cat "$work/pid")"
    cat "$work/progress"
    exit 0
  fi
  sleep 1
done
exit 1
"#,
            ],
            Zeroizing::default(),
        )?;
        let text = std::str::from_utf8(&output).map_err(|_| unavailable())?;
        let fields = text
            .split_whitespace()
            .map(str::parse::<u64>)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| unavailable())?;
        assert!(
            fields.len() == 2
                && fields[0] > self.progress
                && fields[0] <= 900
                && fields[1] == fields[0] * (fields[0] + 1) / 2,
            "protected deterministic work did not advance correctly"
        );
        self.progress = fields[0];
        eprintln!(
            "control check: {stage}: Default work advanced; boot/storage and installed protection unchanged"
        );
        Ok(())
    }

    pub(super) fn finish(
        &mut self,
        client: &KubernetesClient,
        deployment: &Deployment,
    ) -> Result<(), crate::KubernetesError> {
        // Preserve a work-exit failure independently from resource removal.
        let work_result = (|| {
            if let Some(stream) = self.stream.as_mut() {
                super::workspace::execute(
                    client,
                    deployment,
                    &self.resources,
                    &[
                        "/bin/sh",
                        "-c",
                        "test -d /workspace/.spacesuit-renewal-work && : > /workspace/.spacesuit-renewal-work/stop",
                    ],
                    Zeroizing::default(),
                )?;
                let deadline = Instant::now() + Duration::from_secs(10);
                loop {
                    if let Some(exit) = stream.try_wait().map_err(|_| unavailable())? {
                        if exit.exit_code != Some(0) {
                            return Err(unavailable());
                        }
                        break;
                    }
                    if Instant::now() >= deadline {
                        return Err(unavailable());
                    }
                    thread::sleep(Duration::from_millis(100));
                }
            }
            Ok(())
        })();
        if let Some(mut stream) = self.stream.take() {
            stream.terminate();
        }
        work_result
    }

    pub(super) fn remove(&self) -> Result<(), crate::KubernetesError> {
        let stop = Id::new("stop-renewal-work").unwrap();
        let stopped = self.provider.stop_environment(
            &RuntimeEffect::new(&stop, "stop", &self.plan).unwrap(),
            &self.resources,
        )?;
        let preview = removal_preview(
            DestructiveOperation::Remove,
            &stopped,
            self.plan.fingerprint(),
            vec![
                DurabilityScope::Compute,
                DurabilityScope::Workspace,
                DurabilityScope::CodexSession,
                DurabilityScope::Engine,
            ],
        )
        .map_err(|_| unavailable())?;
        let operation = Id::new("remove-renewal-work").unwrap();
        self.provider.remove_environment_resources(
            &RuntimeEffect::new(&operation, "remove", &self.plan).unwrap(),
            &stopped,
            &preview,
            operation.clone(),
        )?;
        if !self.provider.remaining_resources(&stopped)?.is_empty() {
            return Err(unavailable());
        }
        eprintln!("control check: protected work and exact environment resources removed");
        Ok(())
    }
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

struct RenewalPermission<'a> {
    client: &'a KubernetesClient,
    roles: &'a Api<Role>,
    original: &'a Role,
    changed: Option<Role>,
}

impl RenewalPermission<'_> {
    fn restore(&mut self) -> Result<(), crate::KubernetesError> {
        if let Some(changed) = &self.changed {
            let restored = set_renewal_rules(
                self.client,
                self.roles,
                changed,
                self.original.rules.as_ref().ok_or_else(unavailable)?,
            )?;
            if restored.metadata.uid != self.original.metadata.uid
                || restored.rules != self.original.rules
            {
                return Err(unavailable());
            }
            self.changed = None;
        }
        Ok(())
    }
}

impl Drop for RenewalPermission<'_> {
    fn drop(&mut self) {
        if self.restore().is_err() {
            eprintln!("control check: exact renewal permission restoration failed");
        }
    }
}

pub(super) fn check(
    client: &KubernetesClient,
    deployment: &Deployment,
    initial_controller: &PodSelection,
    hub: &PodSelection,
    protected_work: &mut Option<ProtectedWork>,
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
    assert!(node.starts_with(&format!(
        "k3d-{}-",
        std::env::var("SPACESUIT_K8S_TEST_CLUSTER").unwrap()
    )));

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
            + Duration::from_secs(RENEWAL_LEAD_SECONDS),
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
    *protected_work = Some(ProtectedWork::create(client, deployment)?);
    let work = protected_work.as_mut().unwrap();
    work.start(client, deployment)?;
    work.check(client, deployment, "before renewal")?;
    assert!(
        !old.renewal_due(SystemTime::now()),
        "protected work must be established before certificate renewal is due"
    );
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
    let mut permission = RenewalPermission {
        client,
        roles: &roles,
        original: &original_role,
        changed: Some(denied_role),
    };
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
    eprintln!("control check: old Controller connection held until the actual renewal boundary");

    let deadline = Instant::now() + RENEWAL_WAIT;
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
    eprintln!(
        "control check: first renewal Secret changed while the Hub Secret retained its original generation"
    );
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
    eprintln!("control check: old Controller connection retired after renewal became due");
    assert!(controller_health(client, deployment, &controller, &old_hub).is_err());
    assert!(controller_health(client, deployment, &controller, &pending.hub_material()?).is_err());
    let reply = client.exchange_controller_admin(
        deployment,
        Zeroizing::new(br#"{"kind":"query-installation-quota"}"#.to_vec()),
        false,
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
    work.check(client, deployment, "interrupted renewal publication")?;
    let held_hub = HeldControlConnection::open(
        client,
        deployment,
        hub,
        old.controller_material()?,
        ControlTlsRole::Controller,
    )?;
    client.check_pod(deployment, &controller)?;
    client.check_installation(deployment)?;
    permission.restore()?;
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
    work.check(client, deployment, "completed automatic renewal")?;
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
