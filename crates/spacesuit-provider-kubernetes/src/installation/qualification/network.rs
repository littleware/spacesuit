use super::*;
use crate::network::{
    EngineVersion, NetworkDesiredTarget, NetworkEngineOperation, NetworkEngineRequest,
    NetworkEngineState, NetworkTermination, PrimaryNetworkFacts, QuiescedNetworkTarget,
    RequestKind,
};
use spacesuit_core::network_control::{
    BaselineContainment, BaselineEgress, BaselineIsolationPlan, BaselineObservationFailure,
    GovernedOrigin, IpAddress, KubernetesNetworkRealization, KubernetesNetworkRole,
    KubernetesNetworkTarget, NetworkId, NetworkPlan, NetworkProvider, OriginClass,
};

pub(super) struct Installed {
    engine: PodSelection,
    executable: Digest,
    desired: NetworkDesiredTarget,
    operation: Id,
}

pub(super) fn prepare(
    client: &KubernetesClient,
    deployment: &Deployment,
    selected: &PodSelection,
    engine: &PodSelection,
    executable: &Digest,
    operation: &Id,
) -> Result<Installed, KubernetesError> {
    let raw = client.qualification_exec(
        deployment,
        selected,
        &["/spacesuit/admission-supervisor", "observe-network"],
    )?;
    let facts: PrimaryNetworkFacts = serde_json::from_slice(&raw).map_err(|_| {
        failed(
            KubernetesReason::StateIncompatible,
            "installation check network facts are invalid",
        )
    })?;
    let pods: Api<Pod> = Api::namespaced(
        client.api.clone(),
        deployment.workload_namespace.name.as_str(),
    );
    let pod = client.call(
        "read installation check addresses",
        false,
        pods.get(selected.name.as_str()),
    )?;
    if identity(&pod.metadata)? != selected.uid {
        return Err(failed(
            KubernetesReason::TargetMismatch,
            "installation check Pod changed",
        ));
    }
    let addresses = pod
        .status
        .and_then(|status| status.pod_ips)
        .unwrap_or_default()
        .into_iter()
        .map(|address| {
            IpAddress::parse("ipv4", &address.ip).map_err(|_| {
                failed(
                    KubernetesReason::UnsupportedCapability,
                    "installation check requires ordinary IPv4 Pod addresses",
                )
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let (namespace, interfaces) = facts.bind(&selected.node_name, &addresses)?;
    let network_id = |id: &str| {
        NetworkId::new(id).map_err(|_| {
            failed(
                KubernetesReason::StateIncompatible,
                "installation check identity is invalid",
            )
        })
    };
    let target = KubernetesNetworkTarget {
        runtime_id: network_id(deployment.runtime_id.as_str())?,
        workload_namespace_uid: deployment.workload_namespace.uid.as_str().into(),
        node_name: selected.node_name.clone(),
        pod_uid: selected.uid.as_str().into(),
        container_id: Some(selected.container_id.clone()),
        restart_count: Some(selected.restart_count as u32),
        // This is a credential-free installer check, never project admission.
        admission_nonce_digest: None,
        supervisor_identity_digest: None,
        network_namespace_identity_digest: namespace,
        interface_inventory_digest: interfaces.clone(),
        pod_addresses: addresses,
        role: KubernetesNetworkRole::Environment,
        environment_id: network_id(operation.as_str())?,
    };
    let policy = Digest::of_json(&json!({"network": deployment.network})).map_err(|_| {
        failed(
            KubernetesReason::StateIncompatible,
            "installation network facts are invalid",
        )
    })?;
    let plan = NetworkPlan::BaselineIsolation(Box::new(BaselineIsolationPlan {
        policy_id: network_id(operation.as_str())?,
        provider: NetworkProvider::KubernetesHosting,
        workload_namespace_uid: deployment.workload_namespace.uid.as_str().into(),
        system_namespace_uid: deployment.system_namespace.uid.as_str().into(),
        engine_namespace_uid: deployment.network_engine.namespace.uid.as_str().into(),
        origins: vec![GovernedOrigin {
            origin_id: network_id(operation.as_str())?,
            class: OriginClass::PrimaryRuntime,
            provider: NetworkProvider::KubernetesHosting,
            ownership_id: network_id(operation.as_str())?,
            control_handle: network_id(operation.as_str())?,
        }],
        protected_addresses: deployment
            .network
            .api_endpoint_ips
            .iter()
            .chain(&deployment.network.metadata_ips)
            .cloned()
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect(),
        protected_cidrs: deployment
            .network
            .pod_cidrs
            .iter()
            .chain(&deployment.network.service_cidrs)
            .chain(&deployment.network.node_infrastructure_cidrs)
            .cloned()
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect(),
        selected_dns_addresses: deployment.network.dns_service_ips.clone(),
        private_control_ingress: Vec::new(),
        effective_policy_digest: policy,
        interface_inventory_digest: interfaces,
        default_egress: BaselineEgress::AllowExceptProtectedTargets,
        containment_claim: BaselineContainment::None,
        observation_failure: BaselineObservationFailure::BlockNewAdmissionPreserveHealthyWork,
    }));
    let fingerprint = Digest::of_json(&serde_json::to_value(&plan).expect("typed plan serializes"))
        .map_err(|_| {
            failed(
                KubernetesReason::StateIncompatible,
                "installation network plan is invalid",
            )
        })?;
    Ok(Installed {
        engine: engine.clone(),
        executable: executable.clone(),
        operation: operation.clone(),
        desired: NetworkDesiredTarget {
            target,
            plan_fingerprint: fingerprint.clone(),
            plan,
            bindings: KubernetesNetworkRealization {
                private_control_ingress: Vec::new(),
                policy: None,
                policy_peer: None,
            },
            expected_program_digest: fingerprint,
        },
    })
}

pub(super) fn check(
    client: &KubernetesClient,
    deployment: &Deployment,
    selected: &PodSelection,
    installed: &Installed,
) -> Result<(), KubernetesError> {
    let IpAddress::Ipv4 { address } = deployment.network.api_endpoint_ips[0] else {
        return Err(failed(
            KubernetesReason::UnsupportedCapability,
            "installation check requires IPv4 hosting API",
        ));
    };
    let api = format!("https://{address}:6443/version");
    if !reachable(client, deployment, selected, &api, true)?
        || !reachable(client, deployment, selected, "https://example.com", false)?
    {
        return Err(failed(
            KubernetesReason::AdmissionFailed,
            "installation packet positive control failed",
        ));
    }
    let result = client.network_engine_request(
        deployment,
        &installed.engine,
        &installed.executable,
        |hello| {
            let mut desired = installed.desired.clone();
            let NetworkPlan::BaselineIsolation(plan) = &desired.plan else {
                unreachable!()
            };
            desired.expected_program_digest = desired
                .bindings
                .compile_baseline(plan, &desired.target, &hello.engine)
                .map_err(|_| {
                    failed(
                        KubernetesReason::StateIncompatible,
                        "installation network compilation failed",
                    )
                })?
                .digest()
                .clone();
            Ok(NetworkEngineRequest {
                schema_version: EngineVersion::V1,
                kind: RequestKind::Request,
                request_id: installed.operation.clone(),
                runtime_id: deployment.runtime_id.clone(),
                workload_namespace_uid: deployment.workload_namespace.uid.clone(),
                engine: hello.engine.clone(),
                operation: NetworkEngineOperation::Apply,
                desired: Some(desired),
                quiesced: None,
                target: None,
            })
        },
    )?;
    if result.result.state != NetworkEngineState::Installed {
        return Err(failed(
            KubernetesReason::AdmissionFailed,
            "installation packet program is not installed",
        ));
    }
    if reachable(client, deployment, selected, &api, true)? {
        return Err(failed(
            KubernetesReason::AdmissionFailed,
            "installation hosting API remained reachable",
        ));
    }
    if !reachable(client, deployment, selected, "https://example.com", false)? {
        return Err(failed(
            KubernetesReason::AdmissionFailed,
            "installation allowed HTTPS control failed",
        ));
    }
    Ok(())
}

fn reachable(
    client: &KubernetesClient,
    deployment: &Deployment,
    selected: &PodSelection,
    url: &str,
    hosting_api: bool,
) -> Result<bool, KubernetesError> {
    let mut argv = [
        "/usr/bin/curl",
        "-4",
        "--silent",
        "--max-time",
        "5",
        "--output",
        "/dev/null",
    ]
    .map(String::from)
    .to_vec();
    if hosting_api {
        // This checks reachability of the already bound private API address.
        // No API token or other credential is sent, and no TLS claim is made.
        argv.push("--insecure".into());
    }
    argv.push(url.into());
    let output = client.exec_captured(
        deployment,
        selected,
        &argv,
        Zeroizing::new(Vec::new()),
        OUTPUT_LIMIT,
        Duration::from_secs(15),
        CancellationToken::default(),
    )?;
    match output.exit_code {
        Some(0) => Ok(true),
        Some(7 | 28) => Ok(false),
        _ => Err(failed(
            KubernetesReason::AdmissionFailed,
            "installation packet control was inconclusive",
        )),
    }
}

impl Installed {
    pub(super) fn remove(
        self,
        client: &KubernetesClient,
        deployment: &Deployment,
        termination: Digest,
    ) -> Result<(), KubernetesError> {
        let response =
            client.network_engine_request(deployment, &self.engine, &self.executable, |hello| {
                Ok(NetworkEngineRequest {
                    schema_version: EngineVersion::V1,
                    kind: RequestKind::Request,
                    request_id: self.operation,
                    runtime_id: deployment.runtime_id.clone(),
                    workload_namespace_uid: deployment.workload_namespace.uid.clone(),
                    engine: hello.engine.clone(),
                    operation: NetworkEngineOperation::Remove,
                    desired: None,
                    target: None,
                    quiesced: Some(QuiescedNetworkTarget {
                        target: self.desired.target,
                        termination_evidence_digest: termination,
                        termination: NetworkTermination::Confirmed,
                    }),
                })
            })?;
        if !matches!(
            response.result.state,
            NetworkEngineState::Removed | NetworkEngineState::Absent
        ) {
            return Err(failed(
                KubernetesReason::FencingRequired,
                "installation check network cleanup is incomplete",
            ));
        }
        Ok(())
    }
}
