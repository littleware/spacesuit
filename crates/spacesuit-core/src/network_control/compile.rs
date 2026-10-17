use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::configuration::{
    ComponentKind, ConfigurationDocument, Digest, PolicyReport, ResolvedPlan,
};

use super::{
    AdmissionGatePlan, BindScope, CodexEgressRequirement, ContainmentDisqualifyingGrant,
    ContainmentEligibility, DataPlaneFailureMode, DefaultEgress, Destination, DirectRoutingMode,
    DnsMode, EffectiveNetworkInput, EnforcementAction, EnforcementPlacement, EnforcementRule,
    GatewayPlan, GovernedOrigin, IcmpProtocol, IcmpRoute, IpAddress, LocalSingleContainerTopology,
    NetworkError, NetworkId, NetworkPolicyPlan, NetworkProvider, NetworkRoute,
    OriginIdentityBinding, PrivateControlIngress, PublicationClass, PublicationPlan,
    PublicationProtocol, RemoteAppServerTransport, RequestedPublication, RoutingMode, TlsHandling,
    TransportProtocol, TransportRoute, UnmatchedTrafficDisposition,
};

pub struct NetworkCompilationInputs<'a> {
    pub policy_report: &'a PolicyReport,
    pub governed_origins: Vec<GovernedOrigin>,
    pub interface_inventory_digest: Digest,
    pub installer_image_digest: Digest,
    pub codex_egress: CodexEgressRequirement,
    pub remote_transport: RemoteAppServerTransport,
    pub private_control_ingress: Option<PrivateControlIngress>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompiledNetworkControlPlans {
    pub policy: NetworkPolicyPlan,
    pub gateway: GatewayPlan,
    pub publications: PublicationPlan,
}

impl CompiledNetworkControlPlans {
    /// Keep the immutable admitted policy after current compilation has
    /// independently validated the same intent against fresh observations.
    pub fn retain_admitted_policy(
        &mut self,
        admitted: &NetworkPolicyPlan,
    ) -> Result<(), NetworkError> {
        admitted.validate()?;
        if self.policy.resource_intent_digest()? != admitted.resource_intent_digest()?
            || self.policy.private_control_ingress != admitted.private_control_ingress
        {
            return Err(NetworkError::invalid(
                "/networkPolicyPlan",
                "recovery requires the unchanged admitted policy",
            ));
        }
        self.policy = admitted.clone();
        self.gateway.policy_id = admitted.policy_id.clone();
        self.publications.policy_id = admitted.policy_id.clone();
        Ok(())
    }
}

/// Compile the one effective network program without performing provider I/O.
pub fn compile_network_control(
    configuration: &ConfigurationDocument,
    resolved_plan: &ResolvedPlan,
    inputs: NetworkCompilationInputs<'_>,
) -> Result<CompiledNetworkControlPlans, NetworkError> {
    let input = compile_network_input(
        configuration,
        resolved_plan,
        inputs.policy_report,
        inputs.governed_origins,
        inputs.codex_egress,
    )?;
    if input
        .governed_origins
        .iter()
        .any(|origin| origin.provider != NetworkProvider::Docker)
    {
        return Err(NetworkError::invalid(
            "/governedOrigins/provider",
            "local compilation requires Docker origins",
        ));
    }

    let policy_digest = Digest::of_json(&json!({
        "networkComponentPlan": resolved_plan
            .component_plan(ComponentKind::Network)
            .plan_digest(),
        "input": &input,
        "interfaceInventoryDigest": &inputs.interface_inventory_digest,
    }))
    .map_err(|_| {
        NetworkError::invalid(
            "/networkPolicyPlan",
            "network policy could not be canonicalized",
        )
    })?;
    finish_compilation(
        input,
        policy_digest,
        inputs.interface_inventory_digest,
        inputs.private_control_ingress.into_iter().collect(),
        CompilationPlacement::Docker(inputs.installer_image_digest, inputs.remote_transport),
    )
}

/// Normalize project intent once, before provider-specific listener realization.
pub fn compile_network_input(
    configuration: &ConfigurationDocument,
    resolved_plan: &ResolvedPlan,
    policy_report: &PolicyReport,
    governed_origins: Vec<GovernedOrigin>,
    codex_egress: CodexEgressRequirement,
) -> Result<EffectiveNetworkInput, NetworkError> {
    if !resolved_plan.binds_configuration(configuration)
        || policy_report.plan_fingerprint() != resolved_plan.fingerprint()
    {
        return Err(NetworkError::invalid(
            "/resolvedPlan",
            "configuration, policy report, and resolved plan are not exactly bound",
        ));
    }
    if codex_egress.routes().is_empty() {
        return Err(NetworkError::active_endpoint(
            "/codexEgress",
            "Codex model traffic requires an exact active endpoint route",
        ));
    }
    if !configuration.network_control_enabled() {
        return Err(NetworkError::invalid(
            "/capabilities/network/mode",
            "strong network compilation requires default-deny mode",
        ));
    }

    let raw = decode_network(configuration.resolved_value())?;
    let enabled = configuration
        .resolved_value()
        .pointer("/capabilities/enabled")
        .and_then(Value::as_bool)
        == Some(true)
        && raw.as_ref().is_some_and(|network| network.enabled);
    let routes = if enabled {
        if raw
            .as_ref()
            .and_then(|network| network.egress.as_ref())
            .is_some_and(|egress| egress.default != DefaultEgress::Deny)
        {
            return Err(NetworkError::invalid(
                "/capabilities/network/egress/default",
                "strong network compilation requires default-deny egress",
            ));
        }
        compile_routes(raw.as_ref().and_then(|network| network.egress.as_ref()))?
    } else {
        Vec::new()
    };
    let dns_servers = if enabled
        && raw
            .as_ref()
            .and_then(|network| network.dns.as_ref())
            .is_some_and(|dns| dns.enabled)
    {
        raw.as_ref()
            .and_then(|network| network.dns.as_ref())
            .map_or_else(Vec::new, |dns| dns.servers.clone())
    } else {
        Vec::new()
    };
    let requested_publications = if enabled {
        compile_publications(raw.as_ref().and_then(|network| network.ingress.as_ref()))?
    } else {
        Vec::new()
    };

    let authority_report_digest = policy_report.canonical_digest().map_err(|_| {
        NetworkError::unverifiable(
            "/containmentEligibility/authorityReportDigest",
            "authority report could not be canonicalized",
        )
    })?;
    let containment_eligibility =
        derive_containment_eligibility(configuration.resolved_value(), authority_report_digest);
    let input = EffectiveNetworkInput {
        plan_fingerprint: resolved_plan.fingerprint().clone(),
        default_egress: DefaultEgress::Deny,
        routes,
        dns_mode: DnsMode::HostPolicyResolverOnly,
        dns_servers,
        requested_publications,
        governed_origins,
        codex_egress,
        containment_eligibility,
    };
    input.validate()?;
    Ok(input)
}

pub fn kubernetes_policy_id(input: &EffectiveNetworkInput) -> Result<NetworkId, NetworkError> {
    derived_id("network-policy", &kubernetes_policy_digest(input)?)
}

fn kubernetes_policy_digest(input: &EffectiveNetworkInput) -> Result<Digest, NetworkError> {
    Digest::of_json(&json!(input))
        .map_err(|_| NetworkError::invalid("/input", "network input could not be canonicalized"))
}

pub fn compile_kubernetes_network_control(
    input: EffectiveNetworkInput,
    interface_inventory_digest: Digest,
    private_control_ingress: Vec<PrivateControlIngress>,
    binding: super::KubernetesPolicyListenerBinding,
) -> Result<CompiledNetworkControlPlans, NetworkError> {
    input.validate()?;
    binding.validate()?;
    if binding.policy_id != kubernetes_policy_id(&input)? {
        return Err(NetworkError::invalid(
            "/listenerBinding",
            "policy listener belongs to different network intent",
        ));
    }
    finish_compilation(
        input.clone(),
        kubernetes_policy_digest(&input)?,
        interface_inventory_digest,
        private_control_ingress,
        CompilationPlacement::Kubernetes(Box::new(binding)),
    )
}

enum CompilationPlacement {
    Docker(Digest, RemoteAppServerTransport),
    Kubernetes(Box<super::KubernetesPolicyListenerBinding>),
}

fn finish_compilation(
    input: EffectiveNetworkInput,
    policy_digest: Digest,
    interface_inventory_digest: Digest,
    private_control_ingress: Vec<PrivateControlIngress>,
    placement: CompilationPlacement,
) -> Result<CompiledNetworkControlPlans, NetworkError> {
    let (provider, topology, admission_gate, listener_binding) = match placement {
        CompilationPlacement::Docker(image, remote) => (
            NetworkProvider::Docker,
            LocalSingleContainerTopology::new(image, remote).into(),
            AdmissionGatePlan::default(),
            None,
        ),
        CompilationPlacement::Kubernetes(binding) => (
            NetworkProvider::KubernetesHosting,
            super::NetworkControlTopology::Kubernetes(super::KubernetesHostedTopology::default()),
            AdmissionGatePlan::kubernetes(),
            Some(*binding),
        ),
    };
    let listener_binding_digest = listener_binding
        .as_ref()
        .map(|binding| binding.canonical_digest())
        .transpose()?;
    let policy_id = derived_id("network-policy", &policy_digest)?;
    let origin_ids: Vec<_> = input
        .governed_origins
        .iter()
        .map(|origin| origin.origin_id.clone())
        .collect();
    let mut rules = Vec::with_capacity(input.routes.len() + 1);
    for route in &input.routes {
        rules.push(EnforcementRule {
            rule_id: derived_id("allow", &Digest::of_text(route.route_id().as_str()))?,
            origin_ids: origin_ids.clone(),
            action: EnforcementAction::AllowRoute,
            route_id: Some(route.route_id().clone()),
        });
    }
    rules.push(EnforcementRule {
        rule_id: derived_id("default-deny", &policy_digest)?,
        origin_ids: origin_ids.clone(),
        action: EnforcementAction::DenyDefault,
        route_id: None,
    });

    let plan = NetworkPolicyPlan {
        policy_id,
        input,
        provider,
        tls_handling: TlsHandling::EndToEndPassThrough,
        rules,
        private_control_ingress,
        interface_inventory_digest,
        topology,
        admission_gate,
        listener_binding_digest,
        enforcement_placement:
            EnforcementPlacement::PrimaryNetworkNamespaceKernelWorkloadInaccessible,
        unmatched_traffic_disposition:
            UnmatchedTrafficDisposition::DenyBothDirectionsAllIpProtocols,
        origin_identity_binding: OriginIdentityBinding::ProviderObservedAntiSpoof,
        data_plane_failure_mode: DataPlaneFailureMode::DenyOrNoConnectivity,
    };
    plan.validate()?;
    let mut gateway = GatewayPlan::local(
        plan.policy_id.clone(),
        derived_id("gateway", &policy_digest)?,
        derived_id("resolver", &policy_digest)?,
        derived_id("gateway-health", &policy_digest)?,
        derived_id("resolver-health", &policy_digest)?,
    );
    if let Some(binding) = listener_binding {
        gateway.provider = NetworkProvider::KubernetesHosting;
        gateway.gateway_placement = super::PolicyServicePlanPlacement::DedicatedPolicyPod;
        gateway.resolver_placement = super::PolicyServicePlanPlacement::DedicatedPolicyPod;
        gateway.listener_binding = Some(binding);
    }
    gateway.validate()?;
    let publications = PublicationPlan::new(
        plan.policy_id.clone(),
        plan.input.requested_publications.clone(),
    )?;
    Ok(CompiledNetworkControlPlans {
        policy: plan,
        gateway,
        publications,
    })
}

pub fn compile_network_policy(
    configuration: &ConfigurationDocument,
    resolved_plan: &ResolvedPlan,
    inputs: NetworkCompilationInputs<'_>,
) -> Result<NetworkPolicyPlan, NetworkError> {
    Ok(compile_network_control(configuration, resolved_plan, inputs)?.policy)
}

fn derived_id(prefix: &str, digest: &Digest) -> Result<NetworkId, NetworkError> {
    NetworkId::new(format!("{prefix}-{}", &digest.as_str()[7..31]))
}

fn decode_network(value: &Value) -> Result<Option<RawNetworkCapability>, NetworkError> {
    let Some(network) = value.pointer("/capabilities/network") else {
        return Ok(None);
    };
    serde_json::from_value(network.clone())
        .map(Some)
        .map_err(|_| {
            NetworkError::invalid(
                "/capabilities/network",
                "network configuration contains an unsupported route or publication",
            )
        })
}

fn compile_routes(egress: Option<&RawEgressCapability>) -> Result<Vec<NetworkRoute>, NetworkError> {
    let Some(egress) = egress.filter(|value| value.enabled) else {
        return Ok(Vec::new());
    };
    let mut routes = Vec::with_capacity(egress.routes.len());
    for route in &egress.routes {
        let compiled = match route {
            RawNetworkRoute::Transport(route) => NetworkRoute::Transport(TransportRoute {
                route_id: route.id.clone(),
                routing_mode: if route.destination.requires_gateway() {
                    RoutingMode::HostPolicyGateway
                } else {
                    RoutingMode::DirectExplicitAddress
                },
                destination: route.destination.clone(),
                protocols: route.protocols.clone(),
                ports: route.ports.clone(),
            }),
            RawNetworkRoute::Icmp(route) => NetworkRoute::Icmp(IcmpRoute {
                route_id: route.id.clone(),
                destination: route.destination.clone(),
                protocols: route.protocols,
                ports: route.ports,
                routing_mode: DirectRoutingMode::DirectExplicitAddress,
            }),
        };
        compiled.validate()?;
        routes.push(compiled);
    }
    routes.sort();
    Ok(routes)
}

fn compile_publications(
    ingress: Option<&RawIngressCapability>,
) -> Result<Vec<RequestedPublication>, NetworkError> {
    let mut publications = vec![RequestedPublication::codex_desktop_ssh()?];
    if let Some(ingress) = ingress.filter(|value| value.enabled) {
        publications.reserve(ingress.publications.len());
        for raw in &ingress.publications {
            let publication = RequestedPublication {
                publication_id: raw.id.clone(),
                publication_class: PublicationClass::UserDeclaredService,
                service_id: raw.service.clone(),
                protocol: raw.protocol,
                environment_port: raw.environment_port,
                requested_host_address: raw.host_address.clone(),
                requested_host_port: raw.host_port,
                bind_scope: raw.bind_scope,
                public_acknowledged: raw.public_acknowledged,
            };
            publication.validate()?;
            publications.push(publication);
        }
    }
    publications.sort();
    Ok(publications)
}

fn derive_containment_eligibility(
    value: &Value,
    authority_report_digest: Digest,
) -> ContainmentEligibility {
    let mut grants = BTreeSet::new();
    if value
        .pointer("/capabilities/enabled")
        .and_then(Value::as_bool)
        != Some(true)
    {
        return ContainmentEligibility::new(authority_report_digest, grants);
    }
    if value
        .pointer("/capabilities/engines/enabled")
        .and_then(Value::as_bool)
        == Some(true)
        && value
            .pointer("/capabilities/engines/host/access")
            .and_then(Value::as_str)
            == Some("raw")
    {
        grants.insert(ContainmentDisqualifyingGrant::RawHostEngineEndpoint);
    }
    let privilege_enabled = value
        .pointer("/capabilities/privilege/enabled")
        .and_then(Value::as_bool)
        == Some(true);
    if privilege_enabled {
        let runtime = value.pointer("/capabilities/privilege/runtime");
        if runtime
            .and_then(|value| value.get("privileged"))
            .and_then(Value::as_bool)
            == Some(true)
        {
            grants.insert(ContainmentDisqualifyingGrant::PrivilegedRuntime);
        }
        if runtime
            .and_then(|value| value.pointer("/seccomp/mode"))
            .and_then(Value::as_str)
            == Some("unconfined")
            || runtime
                .and_then(|value| value.get("noNewPrivileges"))
                .and_then(Value::as_bool)
                == Some(false)
        {
            grants.insert(ContainmentDisqualifyingGrant::UnconfinedOrUnverifiableRuntimeControl);
        }
        if runtime
            .and_then(|value| value.get("userNamespace"))
            .and_then(Value::as_str)
            == Some("host")
        {
            grants.insert(ContainmentDisqualifyingGrant::HostUserNamespace);
        }
        for namespace in runtime
            .and_then(|value| value.get("hostNamespaces"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            grants.insert(match namespace {
                "network" => ContainmentDisqualifyingGrant::HostNetworkNamespace,
                "pid" => ContainmentDisqualifyingGrant::HostPidNamespace,
                "ipc" => ContainmentDisqualifyingGrant::HostIpcNamespace,
                "uts" => ContainmentDisqualifyingGrant::HostUtsNamespace,
                "cgroup" => ContainmentDisqualifyingGrant::HostCgroupNamespace,
                _ => continue,
            });
        }
        if runtime
            .and_then(|value| value.pointer("/linuxCapabilities/add"))
            .and_then(Value::as_array)
            .is_some_and(|values| {
                values
                    .iter()
                    .filter_map(Value::as_str)
                    .any(|name| matches!(name, "NET_ADMIN" | "BPF" | "SYS_ADMIN"))
            })
        {
            grants.insert(ContainmentDisqualifyingGrant::EnforcementAdminCapability);
        }
    }
    if value
        .pointer("/capabilities/devices/enabled")
        .and_then(Value::as_bool)
        == Some(true)
        && (value
            .pointer("/capabilities/devices/items")
            .and_then(Value::as_array)
            .is_some_and(|items| !items.is_empty())
            || value
                .pointer("/capabilities/devices/gpus/enabled")
                .and_then(Value::as_bool)
                == Some(true))
    {
        grants.insert(ContainmentDisqualifyingGrant::UncontrolledHostDevice);
    }
    ContainmentEligibility::new(authority_report_digest, grants)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawNetworkCapability {
    enabled: bool,
    #[serde(default)]
    _mode: Option<RawNetworkMode>,
    dns: Option<RawDnsCapability>,
    egress: Option<RawEgressCapability>,
    ingress: Option<RawIngressCapability>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawDnsCapability {
    enabled: bool,
    servers: Vec<IpAddress>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEgressCapability {
    enabled: bool,
    #[serde(rename = "default")]
    default: DefaultEgress,
    routes: Vec<RawNetworkRoute>,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
enum RawNetworkMode {
    DefaultAllow,
    DefaultDeny,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawNetworkRoute {
    Transport(RawTransportRoute),
    Icmp(RawIcmpRoute),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTransportRoute {
    id: NetworkId,
    destination: Destination,
    protocols: Vec<TransportProtocol>,
    ports: Vec<u16>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawIcmpRoute {
    id: NetworkId,
    destination: Destination,
    protocols: [IcmpProtocol; 1],
    ports: [u16; 0],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawIngressCapability {
    enabled: bool,
    publications: Vec<RawPublication>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawPublication {
    id: NetworkId,
    service: NetworkId,
    protocol: PublicationProtocol,
    environment_port: u16,
    host_address: IpAddress,
    host_port: Option<u16>,
    bind_scope: BindScope,
    #[serde(default)]
    public_acknowledged: bool,
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use crate::configuration::{ConfigurationDocument, compile_test_plan};

    use super::{NetworkCompilationInputs, compile_network_control, compile_network_policy};
    use crate::configuration::Digest;
    use crate::network_control::{
        CodexEgressRequirement, DnsName, GovernedOrigin, ManagedCodexRoute, ManagedRoutePurpose,
        NetworkId, NetworkProvider, OriginClass, PrivateControlIngress, RemoteAppServerTransport,
    };

    fn configuration() -> ConfigurationDocument {
        let source = include_str!("../../../../tests/fixtures/configuration/valid/minimal.yaml")
            .replace("\r\n", "\n")
            .replace(
                "lifecycle:\n",
                "  network:\n    enabled: true\n    dns:\n      enabled: true\n      servers:\n        - {family: ipv4, address: 1.1.1.1}\n    egress:\n      enabled: true\n      default: deny\n      routes:\n        - id: docs\n          destination: {kind: dns-name, value: docs.example.test}\n          protocols: [tcp]\n          ports: [443]\n    ingress:\n      enabled: false\n      publications: []\nlifecycle:\n",
            );
        ConfigurationDocument::from_yaml_bytes(source.as_bytes()).unwrap()
    }

    fn active_egress() -> CodexEgressRequirement {
        CodexEgressRequirement::active(vec![
            ManagedCodexRoute::new(
                NetworkId::new("model").unwrap(),
                ManagedRoutePurpose::CodexModel,
                DnsName::new("api.openai.com").unwrap(),
            ),
            ManagedCodexRoute::new(
                NetworkId::new("auth").unwrap(),
                ManagedRoutePurpose::CodexAuthentication,
                DnsName::new("auth.openai.com").unwrap(),
            ),
        ])
        .unwrap()
    }

    #[test]
    fn compilation_is_deterministic_gateway_only_and_truthful_about_raw_engine() {
        let configuration = configuration();
        let plan = compile_test_plan(&configuration);
        let report = plan.policy_report("2026-08-22T10:00:00Z", &[]).unwrap();
        let compile = || {
            compile_network_control(
                &configuration,
                &plan,
                NetworkCompilationInputs {
                    policy_report: &report,
                    governed_origins: vec![GovernedOrigin {
                        origin_id: NetworkId::new("primary").unwrap(),
                        class: OriginClass::PrimaryRuntime,
                        provider: NetworkProvider::Docker,
                        ownership_id: NetworkId::new("owner").unwrap(),
                        control_handle: NetworkId::new("container").unwrap(),
                    }],
                    interface_inventory_digest: Digest::of_text("interfaces"),
                    installer_image_digest: Digest::of_text("selected-project-image"),
                    codex_egress: active_egress(),
                    remote_transport: RemoteAppServerTransport::Disabled,
                    private_control_ingress: Some(PrivateControlIngress::radio_hub_ssh().unwrap()),
                },
            )
            .unwrap()
        };
        let left = compile();
        let right = compile();
        assert_eq!(left, right);
        let value: Value = serde_json::to_value(&left.policy).unwrap();
        assert_eq!(
            value
                .pointer("/input/routes/0/routingMode")
                .and_then(Value::as_str),
            Some("host-policy-gateway")
        );
        assert_eq!(
            value
                .pointer("/input/containmentEligibility/disposition")
                .and_then(Value::as_str),
            Some("expanded-authority")
        );
        assert_eq!(left.policy.rules.len(), 2);
        assert_eq!(left.policy.private_control_ingress.len(), 1);
        assert_eq!(left.gateway.policy_id, left.policy.policy_id);
        assert_eq!(left.publications.policy_id, left.policy.policy_id);
        validate_against_canonical_schema(&left.policy, "NetworkPolicyPlan");
        validate_against_canonical_schema(&left.gateway, "GatewayPlan");
        validate_against_canonical_schema(&left.publications, "PublicationPlan");

        // FR-NETWORK-CONTROL-004-HEALTH: fresh observation provenance may
        // differ while recovery retains the exact admitted policy and plan.
        let mut reobserved = compile();
        reobserved.policy.input.plan_fingerprint = Digest::of_text("fresh-observations");
        reobserved
            .policy
            .input
            .containment_eligibility
            .authority_report_digest = Digest::of_text("fresh-authority-report");
        reobserved.policy.policy_id = NetworkId::new("fresh-policy").unwrap();
        reobserved.policy.rules.last_mut().unwrap().rule_id =
            NetworkId::new("fresh-default-denial").unwrap();
        reobserved.retain_admitted_policy(&left.policy).unwrap();
        assert_eq!(reobserved.policy, left.policy);
        assert_eq!(reobserved.gateway.policy_id, left.policy.policy_id);
        assert_eq!(reobserved.publications.policy_id, left.policy.policy_id);

        let mut changed = compile();
        changed.policy.input.dns_servers.clear();
        assert!(changed.retain_admitted_policy(&left.policy).is_err());
        let mut changed = compile();
        changed.policy.private_control_ingress.clear();
        assert!(changed.retain_admitted_policy(&left.policy).is_err());
    }

    #[test]
    fn generic_provider_endpoint_cannot_replace_the_derived_active_route() {
        let source = include_str!("../../../../tests/fixtures/configuration/valid/minimal.yaml")
            .replace("\r\n", "\n")
            .replace(
                "lifecycle:\n",
                "  network:\n    enabled: true\n    egress:\n      enabled: true\n      default: deny\n      routes:\n        - id: generic\n          destination: {kind: provider-endpoint, value: model}\n          protocols: [tcp]\n          ports: [443]\nlifecycle:\n",
            );
        let configuration = ConfigurationDocument::from_yaml_bytes(source.as_bytes()).unwrap();
        let plan = compile_test_plan(&configuration);
        let report = plan.policy_report("2026-08-22T10:00:00Z", &[]).unwrap();
        let error = compile_network_policy(
            &configuration,
            &plan,
            NetworkCompilationInputs {
                policy_report: &report,
                governed_origins: vec![GovernedOrigin {
                    origin_id: NetworkId::new("primary").unwrap(),
                    class: OriginClass::PrimaryRuntime,
                    provider: NetworkProvider::Docker,
                    ownership_id: NetworkId::new("owner").unwrap(),
                    control_handle: NetworkId::new("container").unwrap(),
                }],
                interface_inventory_digest: Digest::of_text("interfaces"),
                installer_image_digest: Digest::of_text("selected-project-image"),
                codex_egress: active_egress(),
                remote_transport: RemoteAppServerTransport::Disabled,
                private_control_ingress: None,
            },
        )
        .unwrap_err();
        assert_eq!(error.code.as_str(), "NET_RULE_UNSUPPORTED");
    }

    #[test]
    fn remote_relay_with_custom_model_keeps_explicit_egress_and_default_denial() {
        use crate::network_control::{DefaultEgress, Destination, EnforcementAction, NetworkRoute};
        use crate::projections::CodexAuthenticationMode;
        use serde_json::json;

        let mut value = configuration().resolved_value().clone();
        value["capabilities"]["engines"]["enabled"] = json!(false);
        value["codex"]["configuration"] = json!({
            "model_provider": "custom",
            "model_providers": {"custom": {"base_url": "https://model.example.test/v1"}}
        });
        value["capabilities"]["network"]["egress"]["routes"] = json!([{
            "id": "phone-remote", "destination": {"kind": "dns-name", "value": "chatgpt.com"},
            "protocols": ["tcp"], "ports": [443]
        }]);
        let configuration = ConfigurationDocument::from_yaml_bytes(
            serde_yaml_ng::to_string(&value).unwrap().as_bytes(),
        )
        .unwrap();
        let plan = compile_test_plan(&configuration);
        let report = plan.policy_report("2026-09-04T00:00:00Z", &[]).unwrap();
        let compiled = compile_network_control(
            &configuration,
            &plan,
            NetworkCompilationInputs {
                policy_report: &report,
                governed_origins: vec![GovernedOrigin {
                    origin_id: NetworkId::new("primary").unwrap(),
                    class: OriginClass::PrimaryRuntime,
                    provider: NetworkProvider::Docker,
                    ownership_id: NetworkId::new("owner").unwrap(),
                    control_handle: NetworkId::new("container").unwrap(),
                }],
                interface_inventory_digest: Digest::of_text("interfaces"),
                installer_image_digest: Digest::of_text("project-image"),
                codex_egress: crate::network_control::resolve_active_codex_egress(
                    &configuration,
                    CodexAuthenticationMode::Chatgpt,
                )
                .unwrap(),
                remote_transport: RemoteAppServerTransport::Disabled,
                private_control_ingress: None,
            },
        )
        .unwrap();
        assert_eq!(compiled.policy.input.default_egress, DefaultEgress::Deny);
        assert_eq!(
            compiled.policy.rules.last().unwrap().action,
            EnforcementAction::DenyDefault
        );
        assert_eq!(
            compiled.publications.requests,
            vec![super::RequestedPublication::codex_desktop_ssh().unwrap()]
        );
        let managed = compiled.policy.input.codex_egress.routes();
        assert_eq!(managed.len(), 2);
        assert!(
            managed
                .iter()
                .any(|route| route.destination_dns_name.as_str() == "model.example.test")
        );
        assert!(
            managed
                .iter()
                .any(|route| route.destination_dns_name.as_str() == "auth.openai.com")
        );
        let [NetworkRoute::Transport(relay)] = compiled.policy.input.routes.as_slice() else {
            panic!()
        };
        assert_eq!(
            relay.destination,
            Destination::DnsName {
                value: DnsName::new("chatgpt.com").unwrap()
            }
        );
        assert_eq!(relay.ports, vec![443]);
        assert_eq!(relay.protocols, vec![super::TransportProtocol::Tcp]);
    }

    fn validate_against_canonical_schema(value: &impl serde::Serialize, definition: &str) {
        let canonical = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../spec/system/interfaces/network-control/schema.json");
        let mut schema: Value =
            serde_json::from_str(&std::fs::read_to_string(canonical).unwrap()).unwrap();
        schema.as_object_mut().unwrap().remove("oneOf");
        schema["$ref"] = Value::String(format!("#/$defs/{definition}"));
        let validator = jsonschema::validator_for(&schema).unwrap();
        let value = serde_json::to_value(value).unwrap();
        let errors: Vec<_> = validator
            .iter_errors(&value)
            .map(|error| error.to_string())
            .collect();
        assert!(errors.is_empty(), "schema errors: {errors:#?}");
    }
}
