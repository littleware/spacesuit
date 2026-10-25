//! Per-environment policy objects and exact selector/listener observations.
use super::objects::{ensure, metadata, receipt};
use super::*;
use crate::network::policy::{self, PolicyConfiguration, PolicyObservation, PolicyRequest};
use k8s_openapi::api::{
    core::v1::{ConfigMap, Pod, Service},
    discovery::v1::EndpointSlice,
};
use kube::{Api, api::ListParams};
use serde_json::{Value, json};
use spacesuit_core::{
    backend::{CapturedExecResult, RuntimeWorkspaceRequest},
    network_control::*,
};
use std::{collections::BTreeSet, time::Instant};
use zeroize::Zeroizing;

pub(super) struct PolicyObjects {
    pub configuration: PolicyConfiguration,
    pub config: ConfigMap,
    pub service: Service,
    pub pod: Pod,
}

pub(super) struct PolicyPreparation {
    pub configuration: PolicyConfiguration,
    pub selected: PodSelection,
    pub application: super::boot::NetworkApplication,
}

fn invalid() -> KubernetesError {
    failure(
        KubernetesReason::AdmissionFailed,
        "policy configuration, listeners or current Pod binding differ",
    )
}

fn decode<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, KubernetesError> {
    serde_json::from_value(value).map_err(|_| invalid())
}

fn unavailable() -> KubernetesError {
    failure(
        KubernetesReason::ApiUnavailable,
        "policy control transport is unavailable",
    )
}

fn decode_policy_reply(
    output: &CapturedExecResult,
    inspect: bool,
) -> Result<Option<PolicyObservation>, KubernetesError> {
    let result = (|| {
        if output.exit_code == Some(policy::TRANSPORT_UNAVAILABLE_EXIT_CODE)
            && output.stdout.is_empty()
            && output.stderr.is_empty()
        {
            return if inspect {
                Ok(None)
            } else {
                Err(unavailable())
            };
        }
        if output.exit_code != Some(0) || !output.stderr.is_empty() {
            return Err(failure(
                KubernetesReason::AdmissionFailed,
                "policy control command failed",
            ));
        }
        let mut bytes = output.stdout.as_slice();
        let observed = crate::network::read_engine_frame(&mut bytes).map_err(|_| invalid())?;
        if !bytes.is_empty() {
            return Err(invalid());
        }
        Ok(Some(observed))
    })();
    // A completed exec does not prove whether a failed Activate took effect.
    result.map_err(|error| {
        if inspect {
            error
        } else {
            after_mutation(error)
        }
    })
}

impl PolicyObjects {
    fn new(
        deployment: &Deployment,
        owner: &ResourceOwner,
        intent: &Digest,
        configuration: PolicyConfiguration,
    ) -> Result<Self, KubernetesError> {
        configuration.validate()?;
        let meta = |scope| metadata(deployment, owner, scope, intent);
        let config_meta = meta(ResourceScope::PolicyConfig);
        let pod_meta = meta(ResourceScope::PolicyPod);
        let labels = pod_meta.labels.as_ref().ok_or_else(invalid)?;
        let routes = kubernetes_policy_routes(&configuration.input).map_err(|_| invalid())?;
        let ports: BTreeSet<_> = routes
            .iter()
            .map(|route| (route.service_port, route.protocol))
            .collect();
        let mut ports: Vec<Value> = ports.into_iter().map(|(port, protocol)| json!({
            "name":format!("route-{port}-{}", if protocol == TransportProtocol::Tcp { "tcp" } else { "udp" }),
            "protocol":if protocol == TransportProtocol::Tcp { "TCP" } else { "UDP" },
            "port":port,"targetPort":port,
        })).collect();
        for protocol in ["TCP", "UDP"] {
            ports.push(
                json!({"name":format!("dns-{}",protocol.to_ascii_lowercase()),
            "protocol":protocol,"port":53,"targetPort":1053}),
            );
        }
        let service = decode(
            json!({"apiVersion":"v1","kind":"Service","metadata":meta(ResourceScope::PolicyService),
            "spec":{"type":"ClusterIP","ipFamilies":["IPv4"],"ipFamilyPolicy":"SingleStack",
                "selector":labels,"ports":ports}}),
        )?;
        let config = decode(
            json!({"apiVersion":"v1","kind":"ConfigMap","metadata":config_meta,"immutable":true,
            "data":{"policy.json":serde_json::to_string(&configuration).map_err(|_|invalid())?}}),
        )?;
        let pod = decode(
            json!({"apiVersion":"v1","kind":"Pod","metadata":pod_meta,"spec":{
                "hostUsers":false,"hostNetwork":false,"hostPID":false,"hostIPC":false,
                "nodeSelector":deployment.node_selector(),
                "automountServiceAccountToken":false,"serviceAccountName":deployment.workload_service_account_name,
                "enableServiceLinks":false,"restartPolicy":"Always","terminationGracePeriodSeconds":30,
                "securityContext":{"runAsUser":1000,"runAsGroup":1000,"runAsNonRoot":true,"fsGroup":1000,"seccompProfile":{"type":"RuntimeDefault"}},
                "containers":[{"name":"policy","image":deployment.network_engine.policy_image,"imagePullPolicy":"IfNotPresent",
                    "command":[policy::BINARY,"policy-services","serve"],
                    "securityContext":{"runAsUser":1000,"runAsGroup":1000,"runAsNonRoot":true,
                        "privileged":false,"allowPrivilegeEscalation":false,"readOnlyRootFilesystem":true,"capabilities":{"drop":["ALL"]}},
                    "resources":crate::installation::resources(deployment.network_engine.policy_resources),
                    "env":[{"name":"SPACESUIT_POD_UID","valueFrom":{"fieldRef":{"apiVersion":"v1","fieldPath":"metadata.uid"}}},
                        {"name":"SPACESUIT_NODE_NAME","valueFrom":{"fieldRef":{"apiVersion":"v1","fieldPath":"spec.nodeName"}}}],
                    "volumeMounts":[{"name":"configuration","mountPath":policy::CONFIGURATION,"subPath":"policy.json","readOnly":true},
                        {"name":"scratch","mountPath":"/run/spacesuit"}],
                    "readinessProbe":{"exec":{"command":[policy::BINARY,"policy-services","health"]},
                        "periodSeconds":1,"timeoutSeconds":3,"failureThreshold":1}}],
                "volumes":[{"name":"configuration","configMap":{"name":config_meta.name,"defaultMode":292}},
                    {"name":"scratch","emptyDir":{"medium":"Memory","sizeLimit":"16Mi"}}]
            }}),
        )?;
        Ok(Self {
            configuration,
            config,
            service,
            pod,
        })
    }

    pub(super) fn ensure(
        &self,
        provider: &KubernetesRuntimeProvider,
    ) -> Result<Vec<ResourceHandle>, KubernetesError> {
        let config = ensure(provider, ResourceKind::ConfigMap, &self.config)?;
        let service = ensure(provider, ResourceKind::Service, &self.service)?;
        let pod = ensure(provider, ResourceKind::Pod, &self.pod)?;
        [
            (ResourceKind::ConfigMap, config.metadata),
            (ResourceKind::Service, service.metadata),
            (ResourceKind::Pod, pod.metadata),
        ]
        .into_iter()
        .map(|(kind, metadata)| receipt(&provider.deployment, kind, &metadata))
        .collect()
    }
}

impl KubernetesRuntimeProvider {
    /// Rebind only a same-configuration policy service. Old peer listeners
    /// close normally before a fresh Pod accepts a different environment boot.
    pub(super) fn reconcile_policy_boot(
        &self,
        previous: &KubernetesResourceSet,
        mut resources: KubernetesResourceSet,
        peer: &KubernetesNetworkTarget,
    ) -> Result<KubernetesResourceSet, KubernetesError> {
        let objects = self.policy_objects(&resources)?;
        let (selected, _) = self.policy_pod(&resources, &objects)?;
        let observed = self
            .policy_exchange(&selected, &PolicyRequest::Inspect)?
            .ok_or_else(unavailable)?;
        validate_process(&objects.configuration, &observed)?;
        let old = previous
            .network_targets()
            .iter()
            .find(|retained| retained.target.role == KubernetesNetworkRole::Policy)
            .map(|retained| &retained.target)
            .or_else(|| {
                previous
                    .policy_network()
                    .map(|network| &network.binding.target)
            });
        let changed_boot = old.is_some_and(|target| {
            target.pod_uid != selected.uid.as_str()
                || target.container_id.as_ref() != Some(&selected.container_id)
                || target.admission_nonce_digest.as_ref() != Some(&observed.nonce)
        });
        if changed_boot {
            self.retire_network(
                previous,
                handle(previous, ResourceKind::Pod, ResourceScope::PolicyPod)?,
            )?;
        }
        if observed.peer.as_ref().is_some_and(|bound| bound != peer) {
            let pod = handle(&resources, ResourceKind::Pod, ResourceScope::PolicyPod)?;
            self.client.delete_resource(&self.deployment, pod)?;
            self.wait_resource_absent(pod)?;
            if !changed_boot {
                self.retire_network(previous, pod)?;
            }
            let replacements = objects.ensure(self)?;
            let mut handles = resources.handles().to_vec();
            for handle in &mut handles {
                if let Some(replacement) = replacements
                    .iter()
                    .find(|value| value.scope == handle.scope)
                {
                    *handle = replacement.clone();
                }
            }
            resources = resources.observed(KubernetesProviderResponseExtension {
                kind: ProviderResponseKind::KubernetesResponse,
                runtime_id: self.deployment.runtime_id.clone(),
                namespace: self.deployment.workload_namespace.clone(),
                observation: ObservationState::Present,
                resources: handles,
                application_ready: false,
                physical: None,
                reason: None,
                deletions: Vec::new(),
            })?;
        }
        Ok(resources)
    }

    pub(super) fn prepare_policy(
        &self,
        effect: &RuntimeEffect<'_>,
        resources: &KubernetesResourceSet,
        peer: KubernetesNetworkTarget,
    ) -> Result<PolicyPreparation, KubernetesError> {
        let objects = self.policy_objects(resources)?;
        if objects.configuration.input.plan_fingerprint != *effect.plan.fingerprint() {
            return Err(invalid());
        }
        let (selected, pod) = self.policy_pod(resources, &objects)?;
        let observed = self
            .policy_exchange(&selected, &PolicyRequest::Inspect)?
            .ok_or_else(unavailable)?;
        validate_process(&objects.configuration, &observed)?;
        let addresses = pod_addresses(&pod)?;
        let (namespace, interfaces) = observed
            .network
            .bind(&selected.node_name, &addresses)
            .map_err(|_| invalid())?;
        let target = KubernetesNetworkTarget {
            runtime_id: NetworkId::new(self.deployment.runtime_id.as_str())
                .map_err(|_| invalid())?,
            workload_namespace_uid: self.deployment.workload_namespace.uid.as_str().into(),
            node_name: selected.node_name.clone(),
            pod_uid: selected.uid.as_str().into(),
            container_id: Some(selected.container_id.clone()),
            restart_count: Some(selected.restart_count as u32),
            admission_nonce_digest: Some(observed.nonce.clone()),
            supervisor_identity_digest: Some(observed.executable_digest.clone()),
            network_namespace_identity_digest: namespace,
            interface_inventory_digest: interfaces,
            pod_addresses: addresses.clone(),
            role: KubernetesNetworkRole::Policy,
            environment_id: NetworkId::new(resources.environment_id().as_str())
                .map_err(|_| invalid())?,
        };
        let (service_address, endpoint_inventory_digest, _) =
            self.policy_endpoints(resources, &objects, &selected, &addresses)?;
        let routes =
            kubernetes_policy_routes(&objects.configuration.input).map_err(|_| invalid())?;
        let binding = KubernetesPolicyListenerBinding {
            kind: KubernetesPolicyBindingKind::KubernetesPolicyPod,
            policy_id: kubernetes_policy_id(&objects.configuration.input).map_err(|_| invalid())?,
            service_uid: handle(
                resources,
                ResourceKind::Service,
                ResourceScope::PolicyService,
            )?
            .uid
            .as_str()
            .into(),
            service_address,
            policy_pod_uid: selected.uid.as_str().into(),
            policy_container_id: selected.container_id.clone(),
            policy_boot_nonce_digest: observed.nonce,
            endpoint_inventory_digest,
            resolver_service_port: 53,
            resolver_target_port: 1053,
            translation_digest: KubernetesPolicyListenerBinding::translation_digest_for(&routes)
                .map_err(|_| invalid())?,
            routes,
            baseline_program_digest: Digest::of_bytes(&[]),
        };
        let mut desired = self.baseline_desired(effect, resources, target)?;
        desired.bindings.policy = Some(binding);
        desired.bindings.policy_peer = Some(peer);
        let application = self.prepare_network(effect, desired, None)?;
        if observed
            .binding
            .as_ref()
            .is_some_and(|binding| Some(binding) != application.desired.bindings.policy.as_ref())
            || observed
                .peer
                .as_ref()
                .is_some_and(|peer| Some(peer) != application.desired.bindings.policy_peer.as_ref())
        {
            return Err(failure(
                KubernetesReason::AdmissionFailed,
                "prepared policy binding or peer differs",
            ));
        }
        Ok(PolicyPreparation {
            configuration: objects.configuration,
            selected,
            application,
        })
    }

    pub(super) fn activate_policy(
        &self,
        resources: &KubernetesResourceSet,
        selected: &PodSelection,
        plans: &CompiledNetworkControlPlans,
        baseline: &KubernetesNetworkObservation,
    ) -> Result<(), KubernetesError> {
        let binding = baseline
            .binding
            .bindings
            .policy
            .as_ref()
            .ok_or_else(invalid)?;
        let observed = self
            .policy_exchange(
                selected,
                &PolicyRequest::Activate(Box::new(policy::PolicyActivation {
                    nonce: binding.policy_boot_nonce_digest.clone(),
                    policy: plans.policy.clone(),
                    baseline: baseline.clone(),
                })),
            )?
            .ok_or_else(unavailable)?;
        (|| {
            if !observed.healthy
                || observed.binding.as_ref() != Some(binding)
                || observed.peer != baseline.binding.bindings.policy_peer
            {
                return Err(failure(
                    KubernetesReason::AdmissionFailed,
                    "policy activation readiness or binding differs",
                ));
            }
            let objects = self.policy_objects(resources)?;
            validate_process(&objects.configuration, &observed)?;
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                let (address, endpoints, ready) = self.policy_endpoints(
                    resources,
                    &objects,
                    selected,
                    &baseline.binding.target.pod_addresses,
                )?;
                if address != binding.service_address
                    || endpoints != binding.endpoint_inventory_digest
                {
                    return Err(failure(
                        KubernetesReason::AdmissionFailed,
                        "policy endpoint binding changed during activation",
                    ));
                }
                if ready {
                    return Ok(());
                }
                if Instant::now() >= deadline {
                    return Err(failure(
                        KubernetesReason::AdmissionFailed,
                        "policy endpoint readiness deadline expired",
                    ));
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        })()
        .map_err(after_mutation)
    }

    pub(super) fn observe_policy(
        &self,
        resources: &KubernetesResourceSet,
        network: &mut KubernetesNetworkObservation,
    ) -> Result<(), KubernetesError> {
        let observation = crate::transport::ReadObservation::new(&self.client, &self.deployment)?;
        self.observe_policy_in(resources, network, &observation, None)?;
        observation.finish()
    }

    pub(super) fn observe_policy_in(
        &self,
        resources: &KubernetesResourceSet,
        network: &mut KubernetesNetworkObservation,
        observation: &crate::transport::ReadObservation<'_>,
        baseline: Option<&KubernetesNetworkObservation>,
    ) -> Result<(), KubernetesError> {
        let binding = network
            .binding
            .bindings
            .policy
            .as_ref()
            .ok_or_else(invalid)?;
        let previous = resources.policy_network().ok_or_else(invalid)?;
        let read_services = || {
            let objects = self.policy_objects(resources)?;
            let (selected, pod) = self.policy_pod(resources, &objects)?;
            if selected.uid.as_str() != binding.policy_pod_uid
                || selected.container_id != binding.policy_container_id
            {
                return Err(invalid());
            }
            let (address, endpoints, ready) =
                self.policy_endpoints(resources, &objects, &selected, &pod_addresses(&pod)?)?;
            if address != binding.service_address || endpoints != binding.endpoint_inventory_digest
            {
                return Err(invalid());
            }
            let Some(observed) = decode_policy_reply(&observation.policy(&selected)?, true)? else {
                return Ok(None);
            };
            validate_process(&objects.configuration, &observed)?;
            if observed.binding.as_ref() != Some(binding)
                || observed.peer.as_ref() != Some(&network.binding.target)
                || observed.nonce != binding.policy_boot_nonce_digest
            {
                return Err(invalid());
            }
            // Loss of a policy route does not erase direct grants or kernel denial.
            let services = if observed.healthy && ready {
                KubernetesPolicyServices::Healthy
            } else {
                KubernetesPolicyServices::Unavailable
            };
            Ok(Some(services))
        };
        let (baseline, services) = match baseline {
            Some(baseline) => (
                super::boot::require_matched_network(previous, baseline.clone())?,
                read_services()?,
            ),
            None => std::thread::scope(|scope| {
                // Program and service inspection are independent reads of the
                // same bound policy boot. Join both before publishing any result.
                let baseline = scope.spawn(|| self.inspect_network_in(previous, observation));
                let services = read_services();
                let baseline = baseline.join().map_err(|_| invalid())??;
                Ok((baseline, services?))
            })?,
        };
        if baseline.binding.bindings.policy.as_ref() != Some(binding)
            || baseline.binding.bindings.policy_peer.as_ref() != Some(&network.binding.target)
            || baseline.program_digest.as_ref() != Some(&binding.baseline_program_digest)
        {
            return Err(invalid());
        }
        let Some(services) = services else {
            network.policy_services = KubernetesPolicyServices::Unverifiable;
            return Ok(());
        };
        network.policy_services = services;
        network.listener_binding_digest = Some(binding.canonical_digest().map_err(|_| invalid())?);
        Ok(())
    }

    fn policy_endpoints(
        &self,
        resources: &KubernetesResourceSet,
        objects: &PolicyObjects,
        selected: &PodSelection,
        addresses: &[IpAddress],
    ) -> Result<(IpAddress, Digest, bool), KubernetesError> {
        let recorded = handle(
            resources,
            ResourceKind::Service,
            ResourceScope::PolicyService,
        )?;
        let namespace = self.deployment.workload_namespace.name.as_str();
        let services: Api<Service> = Api::namespaced(self.client.api.clone(), namespace);
        let service = self.client.call(
            "observe exact policy Service",
            false,
            services.get(recorded.name.as_str()),
        )?;
        recorded.observe(&self.deployment, &service.metadata)?;
        let spec = service.spec.as_ref().ok_or_else(invalid)?;
        let desired = objects.service.spec.as_ref().ok_or_else(invalid)?;
        if spec.type_.as_deref() != Some("ClusterIP")
            || spec.selector != desired.selector
            || spec
                .external_ips
                .as_ref()
                .is_some_and(|ips| !ips.is_empty())
            || spec.external_name.is_some()
            || spec.cluster_ips.as_ref().is_none_or(|ips| ips.len() != 1)
            || !objects::contains(&json!(spec.ports), &json!(desired.ports))
        {
            return Err(failure(
                KubernetesReason::AdmissionFailed,
                "policy Service selector, addresses or ports differ",
            ));
        }
        let address = IpAddress::parse("ipv4", spec.cluster_ip.as_deref().ok_or_else(invalid)?)
            .map_err(|_| invalid())?;
        let expected_ports: BTreeSet<_> = desired
            .ports
            .as_ref()
            .ok_or_else(invalid)?
            .iter()
            .map(|port| {
                let target = match port.target_port {
                    Some(k8s_openapi::apimachinery::pkg::util::intstr::IntOrString::Int(port)) => {
                        port
                    }
                    _ => return Err(invalid()),
                };
                Ok((
                    port.name.clone().ok_or_else(invalid)?,
                    port.protocol.clone().ok_or_else(invalid)?,
                    target,
                ))
            })
            .collect::<Result<_, KubernetesError>>()?;
        let slices: Api<EndpointSlice> = Api::namespaced(self.client.api.clone(), namespace);
        let inventory = self.client.call(
            "observe policy Service endpoints",
            false,
            slices.list(&ListParams::default().labels(&format!(
                "kubernetes.io/service-name={}",
                recorded.name.as_str()
            ))),
        )?;
        if inventory.items.is_empty() || inventory.items.len() > 4 {
            return Err(failure(
                KubernetesReason::AdmissionFailed,
                if inventory.items.is_empty() {
                    "policy EndpointSlice publication is absent"
                } else {
                    "policy EndpointSlice inventory exceeds its bound"
                },
            ));
        }
        let expected_addresses: BTreeSet<_> = addresses.iter().cloned().collect();
        let mut entries = Vec::new();
        let mut all_ready = true;
        for slice in inventory.items {
            if slice.address_type != "IPv4"
                || slice.metadata.deletion_timestamp.is_some()
                || !slice
                    .metadata
                    .owner_references
                    .as_ref()
                    .is_some_and(|owners| {
                        owners.iter().any(|owner| {
                            owner.kind == "Service"
                                && owner.uid == recorded.uid.as_str()
                                && owner.controller == Some(true)
                        })
                    })
            {
                return Err(failure(
                    KubernetesReason::AdmissionFailed,
                    "policy EndpointSlice owner, address type or deletion state differs",
                ));
            }
            if slice
                .endpoints
                .as_ref()
                .is_none_or(|endpoints| endpoints.len() != 1)
            {
                return Err(failure(
                    KubernetesReason::AdmissionFailed,
                    "policy EndpointSlice has no unique published endpoint",
                ));
            }
            let uid = ObjectUid::new(slice.metadata.uid.ok_or_else(invalid)?)?;
            let ports: BTreeSet<_> = slice
                .ports
                .unwrap_or_default()
                .into_iter()
                .map(|port| {
                    Ok((
                        port.name.ok_or_else(invalid)?,
                        port.protocol.ok_or_else(invalid)?,
                        port.port.ok_or_else(invalid)?,
                    ))
                })
                .collect::<Result<_, KubernetesError>>()?;
            if ports != expected_ports {
                return Err(failure(
                    KubernetesReason::AdmissionFailed,
                    "policy endpoint ports differ",
                ));
            }
            let endpoint = &slice.endpoints.as_ref().ok_or_else(invalid)?[0];
            let target = endpoint.target_ref.as_ref().ok_or_else(invalid)?;
            let actual_addresses: BTreeSet<_> = endpoint
                .addresses
                .iter()
                .map(|address| IpAddress::parse("ipv4", address).map_err(|_| invalid()))
                .collect::<Result<_, _>>()?;
            if target.kind.as_deref() != Some("Pod")
                || target.uid.as_deref() != Some(selected.uid.as_str())
                || target.name.as_deref() != Some(selected.name.as_str())
                || target.namespace.as_deref() != Some(namespace)
                || actual_addresses != expected_addresses
                || endpoint
                    .conditions
                    .as_ref()
                    .is_some_and(|conditions| conditions.terminating == Some(true))
            {
                return Err(failure(
                    KubernetesReason::AdmissionFailed,
                    "policy endpoint selected Pod, addresses or termination state differs",
                ));
            }
            all_ready &= endpoint
                .conditions
                .as_ref()
                .is_some_and(|conditions| conditions.ready == Some(true));
            entries.push((uid.as_str().to_owned(), actual_addresses, ports));
        }
        entries.sort();
        if entries.len() != 1 {
            return Err(invalid());
        }
        let digest = Digest::of_json(
            &json!({"serviceUid":recorded.uid,"selector":spec.selector,"endpoints":entries}),
        )
        .map_err(|_| invalid())?;
        Ok((address, digest, all_ready))
    }

    pub(super) fn prepare_policy_objects(
        &self,
        effect: &RuntimeEffect<'_>,
        request: &RuntimeWorkspaceRequest<KubernetesResourceSet>,
        owner: &ResourceOwner,
        intent: &Digest,
    ) -> Result<Option<PolicyObjects>, KubernetesError> {
        if !request.configuration.network_control_enabled() {
            return Ok(None);
        }
        let report = effect
            .plan
            .policy_report(timestamp()?.as_str(), &[])
            .map_err(|_| invalid())?;
        let origin = NetworkId::new(owner.environment_id.as_str()).map_err(|_| invalid())?;
        let input = compile_network_input(
            &request.configuration,
            effect.plan,
            &report,
            vec![GovernedOrigin {
                origin_id: origin.clone(),
                class: OriginClass::PrimaryRuntime,
                provider: NetworkProvider::KubernetesHosting,
                ownership_id: origin.clone(),
                control_handle: origin,
            }],
            request.codex_egress.clone().ok_or_else(|| {
                failure(
                    KubernetesReason::UnsupportedCapability,
                    "strong environment requires the registered active Codex endpoint",
                )
            })?,
        )
        .map_err(|_| invalid())?;
        let mut configuration = PolicyConfiguration {
            runtime_id: self.deployment.runtime_id.clone(),
            namespace_uid: self.deployment.workload_namespace.uid.clone(),
            environment_id: owner.environment_id.clone(),
            input,
            network: self.deployment.network.clone(),
        };
        let name = resource_name(
            &self.deployment.runtime_id,
            owner,
            ResourceScope::PolicyConfig,
        );
        let maps: Api<ConfigMap> = Api::namespaced(
            self.client.api.clone(),
            self.deployment.workload_namespace.name.as_str(),
        );
        self.client.check_installation(&self.deployment)?;
        if let Some(current) = self.client.call(
            "read retained policy intent",
            false,
            maps.get_opt(name.as_str()),
        )? {
            let saved = receipt(&self.deployment, ResourceKind::ConfigMap, &current.metadata)?;
            if current.immutable != Some(true) {
                return Err(invalid());
            }
            if saved.owner == *owner && saved.intent_digest == *intent {
                let previous = configuration_from(&current)?;
                // The report's capture time is provenance, not a different grant.
                // Recompute every effective input before retaining that provenance.
                configuration
                    .input
                    .containment_eligibility
                    .authority_report_digest = previous
                    .input
                    .containment_eligibility
                    .authority_report_digest
                    .clone();
                if configuration != previous {
                    return Err(failure(
                        KubernetesReason::AdmissionFailed,
                        "retained policy configuration differs from effective input",
                    ));
                }
            } else {
                let prior = request.prior.as_ref().ok_or_else(invalid)?;
                handle(prior, ResourceKind::ConfigMap, ResourceScope::PolicyConfig)?
                    .observe(&self.deployment, &current.metadata)?;
            }
        }
        Ok(Some(PolicyObjects::new(
            &self.deployment,
            owner,
            intent,
            configuration,
        )?))
    }

    pub(super) fn policy_objects(
        &self,
        resources: &KubernetesResourceSet,
    ) -> Result<PolicyObjects, KubernetesError> {
        let selected = handle(
            resources,
            ResourceKind::ConfigMap,
            ResourceScope::PolicyConfig,
        )?;
        let maps: Api<ConfigMap> = Api::namespaced(
            self.client.api.clone(),
            self.deployment.workload_namespace.name.as_str(),
        );
        let current = self.client.call(
            "read exact policy configuration",
            false,
            maps.get(selected.name.as_str()),
        )?;
        selected.observe(&self.deployment, &current.metadata)?;
        if current.immutable != Some(true) {
            return Err(invalid());
        }
        let configuration = configuration_from(&current)?;
        if configuration.runtime_id != self.deployment.runtime_id
            || configuration.namespace_uid != self.deployment.workload_namespace.uid
            || configuration.environment_id != *resources.environment_id()
            || configuration.network != self.deployment.network
        {
            return Err(invalid());
        }
        PolicyObjects::new(
            &self.deployment,
            &selected.owner,
            &selected.intent_digest,
            configuration,
        )
    }

    pub(super) fn policy_exchange(
        &self,
        selected: &PodSelection,
        request: &PolicyRequest,
    ) -> Result<Option<PolicyObservation>, KubernetesError> {
        let mut input = Vec::new();
        crate::network::write_engine_frame(&mut input, request).map_err(|_| invalid())?;
        if input.len() > crate::network::MAX_ENGINE_FRAME_BYTES + 4 {
            return Err(invalid());
        }
        let output = self.captured(
            selected,
            &[
                policy::BINARY.into(),
                "policy-services".into(),
                "request".into(),
            ],
            Zeroizing::new(input),
            crate::network::MAX_ENGINE_FRAME_BYTES + 4,
            Duration::from_secs(8),
        )?;
        let inspect = matches!(request, PolicyRequest::Inspect);
        let observed = decode_policy_reply(&output, inspect)?;
        self.client
            .check_pod(&self.deployment, selected)
            .map_err(|error| {
                if inspect {
                    error
                } else {
                    after_mutation(error)
                }
            })?;
        Ok(observed)
    }

    pub(super) fn policy_pod(
        &self,
        resources: &KubernetesResourceSet,
        objects: &PolicyObjects,
    ) -> Result<(PodSelection, Pod), KubernetesError> {
        let recorded = handle(resources, ResourceKind::Pod, ResourceScope::PolicyPod)?;
        let api: Api<Pod> = Api::namespaced(
            self.client.api.clone(),
            self.deployment.workload_namespace.name.as_str(),
        );
        let deadline = Instant::now() + Duration::from_secs(180);
        loop {
            let pod = self
                .client
                .call(
                    "observe closed policy Pod",
                    false,
                    api.get_opt(recorded.name.as_str()),
                )?
                .ok_or_else(|| {
                    failure(
                        KubernetesReason::SchedulingBlocked,
                        "owned policy Pod is absent and requires reconciliation",
                    )
                })?;
            recorded.observe(&self.deployment, &pod.metadata)?;
            if !objects::contains(
                &serde_json::to_value(&pod).map_err(|_| invalid())?,
                &serde_json::to_value(&objects.pod).map_err(|_| invalid())?,
            ) {
                return Err(failure(
                    KubernetesReason::AdmissionFailed,
                    "policy Pod specification differs",
                ));
            }
            if let Ok(selected) = crate::transport::select(
                &self.deployment,
                &self.deployment.workload_namespace,
                pod.clone(),
                &ObjectName::new("policy")?,
            ) {
                return Ok((selected, pod));
            }
            if pod
                .status
                .as_ref()
                .is_some_and(|status| status.phase.as_deref() == Some("Failed"))
                || Instant::now() >= deadline
            {
                return Err(
                    objects::pod_startup_error(&pod, "policy").unwrap_or_else(|| {
                        failure(
                            KubernetesReason::SchedulingBlocked,
                            "policy Pod did not become available",
                        )
                    }),
                );
            }
            crate::client::wait_change(
                &self.client,
                &api,
                recorded.name.as_str(),
                pod.metadata.resource_version.as_deref(),
                deadline,
            )?;
        }
    }
}

fn pod_addresses(pod: &Pod) -> Result<Vec<IpAddress>, KubernetesError> {
    pod.status
        .as_ref()
        .and_then(|status| status.pod_ips.as_ref())
        .filter(|ips| ips.len() == 1)
        .ok_or_else(invalid)?
        .iter()
        .map(|ip| IpAddress::parse("ipv4", &ip.ip).map_err(|_| invalid()))
        .collect()
}

fn validate_process(
    configuration: &PolicyConfiguration,
    observed: &PolicyObservation,
) -> Result<(), KubernetesError> {
    let facts = &observed.security;
    if observed.configuration_digest != configuration.digest()?
        || facts.uid != 1000
        || facts.gid != 1000
        || !facts.root_is_mapped
        || !facts.no_new_privileges
        || facts.seccomp_mode != 2
        || facts.effective_capabilities != 0
        || facts.permitted_capabilities != 0
        || facts.bounding_capabilities != 0
    {
        return Err(failure(
            KubernetesReason::AdmissionFailed,
            "policy process configuration or security facts differ",
        ));
    }
    Ok(())
}

fn configuration_from(config: &ConfigMap) -> Result<PolicyConfiguration, KubernetesError> {
    let data = config.data.as_ref().ok_or_else(invalid)?;
    if data.len() != 1 {
        return Err(invalid());
    }
    let bytes = data.get("policy.json").ok_or_else(invalid)?;
    if bytes.len() > crate::network::MAX_ENGINE_FRAME_BYTES {
        return Err(invalid());
    }
    let configuration: PolicyConfiguration = serde_json::from_str(bytes).map_err(|_| invalid())?;
    configuration.validate()?;
    Ok(configuration)
}

#[cfg(test)]
mod tests {
    use super::*;

    // TC-CON-BACKEND-KUBERNETES-001 / TC-SEC-BACKEND-KUBERNETES-001:
    // independent final reads overlap, but neither an API failure nor a
    // mismatched baseline may publish a successful policy observation.
    #[test]
    fn policy_readback_joins_independent_reads_and_preserves_failures() {
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };
        let mut record =
            serde_json::to_value(super::super::boot::admission_tests::admitted_resources())
                .unwrap();
        let mut physical = crate::test_support::strong_physical_response()["physical"].clone();
        physical["network"]["binding"]["target"]["environmentId"] =
            record["physical"]["network"]["binding"]["target"]["environmentId"].clone();
        record["physical"] = physical;
        record["mode"] = json!("strong");
        record.as_object_mut().unwrap().remove("admission");
        for (kind, scope, name, uid) in [
            ("Pod", "policy-pod", "policy", 9),
            ("Service", "policy-service", "policy-service", 8),
            ("ConfigMap", "policy-config", "policy-config", 10),
        ] {
            let mut handle = record["resources"][0].clone();
            handle["kind"] = json!(kind);
            handle["scope"] = json!(scope);
            handle["name"] = json!(name);
            handle["uid"] = json!(format!("00000000-0000-0000-0000-{uid:012}"));
            record["resources"].as_array_mut().unwrap().push(handle);
        }
        let mut network: KubernetesNetworkObservation =
            serde_json::from_value(record["physical"]["network"].clone()).unwrap();
        network.listener_binding_digest = Some(
            network
                .binding
                .bindings
                .policy
                .as_ref()
                .unwrap()
                .canonical_digest()
                .unwrap(),
        );
        record["physical"]["network"] = json!(network);
        let mut baseline = network.clone();
        baseline.binding.target.role = KubernetesNetworkRole::Policy;
        baseline.binding.target.pod_uid = "00000000-0000-0000-0000-000000000009".into();
        baseline.binding.target.container_id = Some("containerd://policy".into());
        baseline.binding.target.admission_nonce_digest = Some(
            network
                .binding
                .bindings
                .policy
                .as_ref()
                .unwrap()
                .policy_boot_nonce_digest
                .clone(),
        );
        baseline.binding.bindings.policy_peer = Some(network.binding.target.clone());
        baseline.policy_services = KubernetesPolicyServices::NotRequired;
        baseline.listener_binding_digest = None;
        record["policyNetwork"] = json!(baseline);
        let resources: KubernetesResourceSet = serde_json::from_value(record).unwrap();
        for supplied in ["live", "matched", "mismatched"] {
            let deployment: Deployment =
                serde_json::from_value(crate::test_support::deployment()).unwrap();
            let namespaces = [
                deployment.system_namespace.clone(),
                deployment.workload_namespace.clone(),
                deployment.network_engine.namespace.clone(),
            ];
            let engine_path = format!(
                "/api/v1/namespaces/{}/pods",
                deployment.network_engine.namespace.name.as_str()
            );
            let config_path = format!(
                "/api/v1/namespaces/{}/configmaps/policy-config",
                deployment.workload_namespace.name.as_str()
            );
            let engine_entered = Arc::new(AtomicBool::new(false));
            let services_entered = Arc::new(AtomicBool::new(false));
            let rendezvous = Arc::new(tokio::sync::Notify::new());
            let (engine_read, services_read, ready) = (
                engine_entered.clone(),
                services_entered.clone(),
                rendezvous.clone(),
            );
            let service = tower::service_fn(move |request: http::Request<kube::client::Body>| {
                assert_eq!(request.method(), http::Method::GET);
                let path = request.uri().path();
                let (status, body, peer) = if let Some(namespace) =
                    namespaces.iter().find(|namespace| {
                        path == format!("/api/v1/namespaces/{}", namespace.name.as_str())
                    }) {
                    (
                        200,
                        json!({"apiVersion":"v1","kind":"Namespace",
                        "metadata":{"name":namespace.name,"uid":namespace.uid}}),
                        None,
                    )
                } else {
                    let (status, reason, peer) = if path == engine_path {
                        engine_read.store(true, Ordering::Release);
                        (503, "ServiceUnavailable", services_read.clone())
                    } else {
                        assert_eq!(path, config_path);
                        services_read.store(true, Ordering::Release);
                        (403, "Forbidden", engine_read.clone())
                    };
                    ready.notify_one();
                    (
                        status,
                        json!({"apiVersion":"v1","kind":"Status","status":"Failure",
                        "reason":reason,"code":status}),
                        (supplied == "live").then_some(peer),
                    )
                };
                let ready = ready.clone();
                async move {
                    if let Some(peer) = peer {
                        tokio::time::timeout(Duration::from_secs(3), async {
                            while !peer.load(Ordering::Acquire) {
                                ready.notified().await;
                            }
                        })
                        .await
                        .expect("independent policy reads did not overlap");
                    }
                    Ok::<_, std::convert::Infallible>(
                        http::Response::builder()
                            .status(status)
                            .body(kube::client::Body::from(serde_json::to_vec(&body).unwrap()))
                            .unwrap(),
                    )
                }
            });
            let client = {
                let _entered = crate::client::executor().unwrap().enter();
                KubernetesClient::with_test_api(
                    deployment.runtime_id.clone(),
                    kube::Client::new(service, "unused"),
                )
            };
            let provider = KubernetesRuntimeProvider::new(client, deployment).unwrap();
            let observation =
                crate::transport::ReadObservation::new(&provider.client, &provider.deployment)
                    .unwrap();
            let mut current = network.clone();
            let mut supplied_baseline = baseline.clone();
            if supplied == "mismatched" {
                supplied_baseline.program_state = KubernetesProgramState::Mismatched;
            }
            let error = provider
                .observe_policy_in(
                    &resources,
                    &mut current,
                    &observation,
                    (supplied != "live").then_some(&supplied_baseline),
                )
                .unwrap_err();
            assert_eq!(
                current, network,
                "failed readback changed the accepted observation"
            );
            assert_eq!(engine_entered.load(Ordering::Acquire), supplied == "live");
            assert_eq!(
                services_entered.load(Ordering::Acquire),
                supplied != "mismatched"
            );
            assert_eq!(
                error.reason,
                match supplied {
                    "live" => KubernetesReason::ApiUnavailable,
                    "matched" => KubernetesReason::PermissionDenied,
                    _ => KubernetesReason::AdmissionFailed,
                }
            );
            observation.finish().unwrap();
        }
    }

    fn reply(exit: i32, stdout: &[u8], stderr: &[u8]) -> CapturedExecResult {
        CapturedExecResult {
            exit_code: Some(exit),
            stdout: stdout.into(),
            stderr: stderr.into(),
            stdout_digest: Digest::of_bytes(stdout),
            stderr_digest: Digest::of_bytes(stderr),
        }
    }

    #[test]
    fn only_an_empty_transport_marker_can_make_inspection_unverifiable() {
        let output = reply(policy::TRANSPORT_UNAVAILABLE_EXIT_CODE, &[], &[]);
        assert!(decode_policy_reply(&output, true).unwrap().is_none());
        let failed_activation = decode_policy_reply(&output, false).unwrap_err();
        assert_eq!(failed_activation.reason, KubernetesReason::ApiUnavailable);
        assert!(failed_activation.may_have_mutated);
        for output in [
            reply(policy::TRANSPORT_UNAVAILABLE_EXIT_CODE, b"x", &[]),
            reply(policy::TRANSPORT_UNAVAILABLE_EXIT_CODE, &[], b"x"),
            reply(1, &[], &[]),
            reply(0, &[], &[]),
        ] {
            for inspect in [true, false] {
                let error = decode_policy_reply(&output, inspect).unwrap_err();
                assert_eq!(error.reason, KubernetesReason::AdmissionFailed);
                assert_eq!(error.may_have_mutated, !inspect);
            }
        }
    }

    #[test]
    fn valid_unhealthy_observation_is_distinct_from_absent_or_malformed_reply() {
        let digest = Digest::of_text("policy-reply-fixture");
        let observed: PolicyObservation = serde_json::from_value(json!({
            "configurationDigest":digest,"nonce":digest,"executableDigest":digest,
            "network":{"namespaceDevice":1,"namespaceInode":2,"interfaces":[]},
            "security":{"uid":1000,"gid":1000,"rootIsMapped":true,"noNewPrivileges":true,
                "seccompMode":2,"effectiveCapabilities":0,"permittedCapabilities":0,"boundingCapabilities":0},
            "healthy":false,"binding":null,"peer":null
        })).unwrap();
        let mut bytes = Vec::new();
        crate::network::write_engine_frame(&mut bytes, &observed).unwrap();
        for inspect in [true, false] {
            assert_eq!(
                decode_policy_reply(&reply(0, &bytes, &[]), inspect).unwrap(),
                Some(observed.clone())
            );
            for output in [
                reply(0, &bytes[..bytes.len() - 1], &[]),
                reply(0, &[0; 4], &[]),
                reply(0, &[bytes.as_slice(), b"x"].concat(), &[]),
                reply(0, &bytes, b"x"),
            ] {
                let error = decode_policy_reply(&output, inspect).unwrap_err();
                assert_eq!(error.reason, KubernetesReason::AdmissionFailed);
                assert_eq!(error.may_have_mutated, !inspect);
            }
        }
    }
}
