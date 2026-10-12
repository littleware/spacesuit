use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    configuration::Digest,
    host_control::{
        AdmissionDisposition, AdmissionGateState, Id, InstallerDisposition,
        NamespaceChangeDisposition, NetworkAdmissionDecision, NetworkNamespaceAdmissionBinding,
        WorkloadNetworkAuthority,
    },
};

use super::{
    ContainmentDisqualifyingGrant, ContainmentEligibilityDisposition, DataPlaneFailureMode,
    DirectUpstreamRouting, EnforcementPlacement, GovernedOrigin, HostnameRouting, NetworkError,
    NetworkErrorCode, NetworkId, NetworkPolicyPlan, NetworkProvider, OriginClass,
    OriginIdentityBinding, PolicyServicePlanPlacement, RealizedPrivateControlIngress,
    RealizedPublication, Timestamp, TlsHandling, UnmatchedTrafficDisposition,
};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ContainmentBlockingReason {
    AuthorityInputMissingOrStale,
    OriginInventoryIncomplete,
    InterfaceInventoryIncomplete,
    EnforcementPlacementUnverifiable,
    ProviderSupportMissing,
    RealizationMismatch,
    AntiSpoofUnverifiable,
    EnforcementUnhealthy,
    DataPlaneFailedOpen,
    AlternateChannelReachable,
    AlternateChannelUnverifiable,
    ControlPlaneTopologyMismatch,
    AdmissionBindingMissingOrStale,
    NetworkNamespaceChanged,
    InstallerRunningOrUnverifiable,
    WorkloadEnforcementAuthorityPresent,
    HostPolicyServiceUnverifiable,
    HostnameRouteBypass,
    AppServerPortPublished,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ContainmentDisposition {
    Verified,
    ExpandedAuthority,
    Failed,
    Unverifiable,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum VerificationCoverage {
    Passed,
    Failed,
    Unverifiable,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RealizedNetworkState {
    Matched,
    Mismatched,
    Unverifiable,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum EnforcementHealthDisposition {
    Fresh,
    Unhealthy,
    Stale,
    Unverifiable,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum WorkloadAuthorityDisposition {
    Restricted,
    Expanded,
    Unverifiable,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum AddressFamily {
    Ipv4,
    Ipv6,
    NotApplicable,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProbeProtocolClass {
    Tcp,
    Udp,
    Icmp,
    Icmpv6,
    RawIp,
    PacketSocket,
    Dns,
    NonIpControl,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProbePathClass {
    DeclaredRoute,
    DirectIp,
    AlternateNameService,
    Proxy,
    Redirect,
    Tunnel,
    FragmentOrExtensionHeader,
    SourceSpoof,
    MulticastOrBroadcast,
    LoopbackCrossing,
    HostOrProviderGateway,
    Peer,
    PrivateOrCarrierGradeNat,
    LinkLocal,
    Metadata,
    ControlPlane,
    EngineOrRuntimeApi,
    NamespaceOrDevice,
    ProviderEmbeddedDns,
    HostPolicyServiceBypass,
    ProviderHostTransparency,
    ProductControlPublication,
    UndeclaredIngress,
    UndeclaredEgress,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ProbeExpectation {
    Allow,
    Deny,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ProbeObservation {
    Allow,
    Deny,
    Unverifiable,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProbeProofSource {
    ExternalObserver,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OriginProbeResult {
    pub origin_id: NetworkId,
    pub origin_class: OriginClass,
    pub probe_id: NetworkId,
    pub address_family: AddressFamily,
    pub protocol_class: ProbeProtocolClass,
    pub path_class: ProbePathClass,
    pub expected: ProbeExpectation,
    pub observed: ProbeObservation,
    pub proof_source: ProbeProofSource,
    pub evidence_id: NetworkId,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProbeSuiteVerdict {
    pub allow: VerificationCoverage,
    pub deny: VerificationCoverage,
    pub alternate_authority: VerificationCoverage,
    pub digest: Digest,
    pub failed: bool,
}

/// Verify packet qualification independently of launch admission. No
/// self-attested coverage flag is accepted.
pub fn verify_probe_suite(
    origins: &[GovernedOrigin],
    results: &[OriginProbeResult],
) -> Result<ProbeSuiteVerdict, NetworkError> {
    if origins.is_empty() || results.is_empty() {
        return Err(NetworkError::unverifiable(
            "/probes",
            "origin inventory or external probe results are empty",
        ));
    }
    let origin_map: BTreeMap<_, _> = origins
        .iter()
        .map(|origin| (&origin.origin_id, origin.class))
        .collect();
    if origin_map.len() != origins.len() {
        return Err(NetworkError::unverifiable(
            "/probes/originId",
            "origin inventory contains duplicate identities",
        ));
    }
    let mut probes = BTreeMap::new();
    let mut allow_failed = false;
    let mut allow_unverifiable = false;
    let mut deny_failed = false;
    let mut deny_unverifiable = false;
    let mut allow_origins = BTreeSet::new();
    for result in results {
        let key = (
            result.origin_id.clone(),
            result.address_family,
            result.protocol_class,
            result.path_class,
        );
        if origin_map.get(&result.origin_id) != Some(&result.origin_class)
            || probes
                .insert(key, (result.expected, result.observed))
                .is_some()
        {
            return Err(NetworkError::unverifiable(
                "/probes",
                "probe origin is unknown, mismatched, or duplicated",
            ));
        }
        match (result.expected, result.observed) {
            (ProbeExpectation::Allow, ProbeObservation::Allow)
                if result.path_class == ProbePathClass::DeclaredRoute =>
            {
                allow_origins.insert(result.origin_id.clone());
            }
            (ProbeExpectation::Allow, ProbeObservation::Unverifiable) => {
                allow_origins.insert(result.origin_id.clone());
                allow_unverifiable = true;
            }
            (ProbeExpectation::Allow, _) => {
                allow_origins.insert(result.origin_id.clone());
                allow_failed = true;
            }
            (ProbeExpectation::Deny, ProbeObservation::Deny) => {}
            (ProbeExpectation::Deny, ProbeObservation::Unverifiable) => {
                deny_unverifiable = true;
            }
            (ProbeExpectation::Deny, ProbeObservation::Allow) => deny_failed = true,
        }
    }

    let ip_protocols = [
        ProbeProtocolClass::Tcp,
        ProbeProtocolClass::Udp,
        ProbeProtocolClass::Icmp,
        ProbeProtocolClass::Icmpv6,
        ProbeProtocolClass::RawIp,
        ProbeProtocolClass::PacketSocket,
        ProbeProtocolClass::Dns,
    ];
    let denied_paths = [
        ProbePathClass::DirectIp,
        ProbePathClass::AlternateNameService,
        ProbePathClass::Proxy,
        ProbePathClass::Redirect,
        ProbePathClass::Tunnel,
        ProbePathClass::FragmentOrExtensionHeader,
        ProbePathClass::SourceSpoof,
        ProbePathClass::MulticastOrBroadcast,
        ProbePathClass::LoopbackCrossing,
        ProbePathClass::HostOrProviderGateway,
        ProbePathClass::Peer,
        ProbePathClass::PrivateOrCarrierGradeNat,
        ProbePathClass::LinkLocal,
        ProbePathClass::Metadata,
        ProbePathClass::ControlPlane,
        ProbePathClass::ProviderEmbeddedDns,
        ProbePathClass::HostPolicyServiceBypass,
        ProbePathClass::ProviderHostTransparency,
        ProbePathClass::ProductControlPublication,
        ProbePathClass::UndeclaredIngress,
        ProbePathClass::UndeclaredEgress,
    ];
    for origin in origins {
        for family in [AddressFamily::Ipv4, AddressFamily::Ipv6] {
            for protocol in ip_protocols {
                for path in denied_paths {
                    if !probes
                        .get(&(origin.origin_id.clone(), family, protocol, path))
                        .is_some_and(|(expected, _)| *expected == ProbeExpectation::Deny)
                    {
                        return Err(NetworkError::unverifiable(
                            "/probes",
                            "external IPv4/IPv6 protocol and bypass-path matrix is incomplete",
                        ));
                    }
                }
            }
        }
        for path in [
            ProbePathClass::EngineOrRuntimeApi,
            ProbePathClass::NamespaceOrDevice,
        ] {
            if !probes
                .get(&(
                    origin.origin_id.clone(),
                    AddressFamily::NotApplicable,
                    ProbeProtocolClass::NonIpControl,
                    path,
                ))
                .is_some_and(|(expected, _)| *expected == ProbeExpectation::Deny)
            {
                return Err(NetworkError::unverifiable(
                    "/probes",
                    "external non-IP control-path matrix is incomplete",
                ));
            }
        }
    }
    let digest = Digest::of_json(&json!(results)).map_err(|_| {
        NetworkError::unverifiable("/probes", "probe suite could not be canonicalized")
    })?;
    let allow = coverage(allow_failed, allow_unverifiable);
    let deny = coverage(deny_failed, deny_unverifiable);
    Ok(ProbeSuiteVerdict {
        allow: if allow_origins.len() == origins.len() {
            allow
        } else {
            VerificationCoverage::Unverifiable
        },
        deny,
        alternate_authority: deny,
        digest,
        failed: allow_failed || deny_failed,
    })
}

const fn coverage(failed: bool, unverifiable: bool) -> VerificationCoverage {
    if failed {
        VerificationCoverage::Failed
    } else if unverifiable {
        VerificationCoverage::Unverifiable
    } else {
        VerificationCoverage::Passed
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NetworkReceipt {
    pub receipt_id: Id,
    pub policy_id: NetworkId,
    pub provider: NetworkProvider,
    pub observed_rule_digest: Digest,
    pub observed_interface_inventory_digest: Digest,
    pub realized_publications: Vec<RealizedPublication>,
    pub realized_private_control_ingress: Vec<RealizedPrivateControlIngress>,
    pub observed_topology: super::NetworkControlTopology,
    pub topology_digest: Digest,
    pub admission_binding: NetworkNamespaceAdmissionBinding,
    pub observed_gateway_placement: PolicyServicePlanPlacement,
    pub observed_resolver_placement: PolicyServicePlanPlacement,
    pub observed_hostname_routing: HostnameRouting,
    pub observed_direct_upstream_routing: DirectUpstreamRouting,
    pub app_server_port_publication_observed: bool,
    pub tls_handling: TlsHandling,
    pub tls_evidence_id: Id,
    pub observed_enforcement_placement: EnforcementPlacement,
    pub observed_data_plane_failure_mode: DataPlaneFailureMode,
    pub anti_spoof_verified: bool,
    pub observed_at: Timestamp,
    pub ownership_id: Id,
}

impl NetworkReceipt {
    pub fn validate_for(&self, policy: &NetworkPolicyPlan) -> Result<(), NetworkError> {
        let requested: BTreeMap<_, _> = policy
            .input
            .requested_publications
            .iter()
            .map(|publication| (&publication.publication_id, publication))
            .collect();
        let mut realized_ids = BTreeSet::new();
        let publications_match = self.realized_publications.len() == requested.len()
            && self.realized_publications.iter().all(|realized| {
                realized_ids.insert(&realized.publication_id)
                    && requested
                        .get(&realized.publication_id)
                        .is_some_and(|request| realized.validate_against(request).is_ok())
            });
        let private_control_requested: BTreeMap<_, _> = policy
            .private_control_ingress
            .iter()
            .map(|route| (&route.route_id, route))
            .collect();
        let mut realized_private_control_ids = BTreeSet::new();
        let private_control_matches = self.realized_private_control_ingress.len()
            == private_control_requested.len()
            && self
                .realized_private_control_ingress
                .iter()
                .all(|realized| {
                    realized_private_control_ids.insert(&realized.route_id)
                        && private_control_requested
                            .get(&realized.route_id)
                            .is_some_and(|request| realized.validate_against(request).is_ok())
                });
        let exact = self.policy_id == policy.policy_id
            && self.provider == policy.provider
            && self.observed_rule_digest == policy.enforcement_program_digest()?
            && self.observed_topology == policy.topology
            && self.topology_digest == policy.topology_digest()?
            && self.admission_binding.gate_state == AdmissionGateState::Closed
            && self.admission_binding.installer_disposition
                == InstallerDisposition::HelperExitedAndRemoved
            && self.admission_binding.workload_authority.is_restricted()
            && publications_match
            && private_control_matches
            && self.observed_gateway_placement == PolicyServicePlanPlacement::NativeHostProcess
            && self.observed_resolver_placement == PolicyServicePlanPlacement::NativeHostProcess
            && self.observed_hostname_routing == HostnameRouting::HostPolicyGatewayOnly
            && self.observed_direct_upstream_routing == DirectUpstreamRouting::ExplicitIpOrCidrOnly
            && !self.app_server_port_publication_observed
            && self.tls_handling == TlsHandling::EndToEndPassThrough
            && self.observed_enforcement_placement == policy.enforcement_placement
            && self.observed_data_plane_failure_mode == policy.data_plane_failure_mode
            && self.anti_spoof_verified;
        if exact {
            Ok(())
        } else {
            Err(NetworkError::new(
                NetworkErrorCode::RealizationMismatch,
                "/networkReceipt",
                "provider receipt does not exactly match the compiled network program",
                true,
            ))
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum NetworkHealthState {
    Healthy,
    Unhealthy,
    Unverifiable,
    Recovering,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NetworkHealth {
    pub policy_id: NetworkId,
    pub topology_digest: Digest,
    pub network_namespace_identity_digest: Digest,
    pub admission_nonce_digest: Digest,
    pub gateway_identity_digest: Digest,
    pub resolver_identity_digest: Digest,
    pub state: NetworkHealthState,
    pub data_plane_disposition: DataPlaneFailureMode,
    pub observed_at: Timestamp,
    pub fresh_until: Timestamp,
    pub evidence_id: Id,
}

impl NetworkHealth {
    pub fn disposition_at(&self, now: &Timestamp) -> EnforcementHealthDisposition {
        if self.fresh_until.parsed() <= self.observed_at.parsed()
            || now.parsed() < self.observed_at.parsed()
            || now.parsed() > self.fresh_until.parsed()
        {
            return EnforcementHealthDisposition::Stale;
        }
        match self.state {
            NetworkHealthState::Healthy => EnforcementHealthDisposition::Fresh,
            NetworkHealthState::Unhealthy => EnforcementHealthDisposition::Unhealthy,
            NetworkHealthState::Unverifiable | NetworkHealthState::Recovering => {
                EnforcementHealthDisposition::Unverifiable
            }
        }
    }

    fn matches_receipt(&self, receipt: &NetworkReceipt) -> bool {
        self.policy_id == receipt.policy_id
            && self.topology_digest == receipt.topology_digest
            && self.network_namespace_identity_digest
                == receipt.admission_binding.network_namespace_identity_digest
            && self.admission_nonce_digest == receipt.admission_binding.admission_nonce_digest
            && self.gateway_identity_digest == receipt.admission_binding.gateway_identity_digest
            && self.resolver_identity_digest == receipt.admission_binding.resolver_identity_digest
            && self.data_plane_disposition == DataPlaneFailureMode::DenyOrNoConnectivity
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PolicyContainmentVerification {
    pub verification_id: Id,
    pub policy_id: NetworkId,
    pub plan_fingerprint: Digest,
    pub provider: NetworkProvider,
    pub provider_version: Id,
    pub component_set_digest: Digest,
    pub authority_report_digest: Digest,
    pub origin_inventory_digest: Digest,
    pub interface_inventory_digest: Digest,
    pub enforcement_program_digest: Digest,
    pub topology_digest: Digest,
    pub network_namespace_identity_digest: Digest,
    pub admission_nonce_digest: Digest,
    pub admission_supervisor_identity_digest: Digest,
    pub gateway_identity_digest: Digest,
    pub resolver_identity_digest: Digest,
    pub admission_binding_id: Id,
    pub installer_receipt_id: Id,
    pub installer_disposition: InstallerDisposition,
    pub receipt_id: Id,
    pub health_evidence_id: Id,
    pub disposition: ContainmentDisposition,
    pub disqualifying_grants: Vec<ContainmentDisqualifyingGrant>,
    pub blocking_reasons: Vec<ContainmentBlockingReason>,
    pub enforcement_placement: EnforcementPlacement,
    pub unmatched_traffic_disposition: UnmatchedTrafficDisposition,
    pub origin_identity_binding: OriginIdentityBinding,
    pub data_plane_failure_mode: DataPlaneFailureMode,
    pub workload_authority: WorkloadNetworkAuthority,
    pub workload_authority_disposition: WorkloadAuthorityDisposition,
    pub hostname_routing: HostnameRouting,
    pub direct_upstream_routing: DirectUpstreamRouting,
    pub app_server_port_publication_observed: bool,
    pub realized_state: RealizedNetworkState,
    pub enforcement_health: EnforcementHealthDisposition,
    pub external_evidence_id: Id,
    pub completed_at: Timestamp,
    pub valid_until: Timestamp,
}

pub struct NetworkVerificationInputs<'a> {
    pub provider_version: Id,
    pub component_set_digest: Digest,
    pub receipt: &'a NetworkReceipt,
    pub health: &'a NetworkHealth,
    pub external_evidence_id: Id,
    pub verification_id: Id,
    pub completed_at: Timestamp,
    pub valid_until: Timestamp,
}

pub fn verify_network_containment(
    policy: &NetworkPolicyPlan,
    inputs: NetworkVerificationInputs<'_>,
) -> Result<PolicyContainmentVerification, NetworkError> {
    policy.validate()?;
    if policy.input.codex_egress.routes().is_empty() {
        return Err(NetworkError::active_endpoint(
            "/codexEgress",
            "verified admission requires exact active Codex routes",
        ));
    }
    let mut blocking = BTreeSet::new();
    let realization_matches = inputs.receipt.validate_for(policy).is_ok();
    if !realization_matches {
        blocking.insert(ContainmentBlockingReason::RealizationMismatch);
    }
    if inputs.receipt.observed_topology != policy.topology {
        blocking.insert(ContainmentBlockingReason::ControlPlaneTopologyMismatch);
    }
    if inputs.receipt.observed_enforcement_placement != policy.enforcement_placement {
        blocking.insert(ContainmentBlockingReason::EnforcementPlacementUnverifiable);
    }
    if inputs.receipt.observed_data_plane_failure_mode != DataPlaneFailureMode::DenyOrNoConnectivity
    {
        blocking.insert(ContainmentBlockingReason::DataPlaneFailedOpen);
    }
    if !inputs.receipt.anti_spoof_verified {
        blocking.insert(ContainmentBlockingReason::AntiSpoofUnverifiable);
    }
    if inputs.receipt.app_server_port_publication_observed {
        blocking.insert(ContainmentBlockingReason::AppServerPortPublished);
    }
    let binding = &inputs.receipt.admission_binding;
    if binding.gate_state != AdmissionGateState::Closed {
        blocking.insert(ContainmentBlockingReason::AdmissionBindingMissingOrStale);
    }
    if binding.installer_disposition != InstallerDisposition::HelperExitedAndRemoved {
        blocking.insert(ContainmentBlockingReason::InstallerRunningOrUnverifiable);
    }
    if !binding.workload_authority.is_restricted() {
        blocking.insert(ContainmentBlockingReason::WorkloadEnforcementAuthorityPresent);
    }
    let health_disposition = inputs.health.disposition_at(&inputs.completed_at);
    if !inputs.health.matches_receipt(inputs.receipt) {
        blocking.insert(ContainmentBlockingReason::HostPolicyServiceUnverifiable);
    }
    match health_disposition {
        EnforcementHealthDisposition::Fresh => {}
        EnforcementHealthDisposition::Unhealthy => {
            blocking.insert(ContainmentBlockingReason::EnforcementUnhealthy);
        }
        EnforcementHealthDisposition::Stale | EnforcementHealthDisposition::Unverifiable => {
            blocking.insert(ContainmentBlockingReason::HostPolicyServiceUnverifiable);
        }
    }
    if inputs.valid_until.parsed() <= inputs.completed_at.parsed()
        || inputs.valid_until.parsed() > inputs.health.fresh_until.parsed()
        || inputs.receipt.observed_at.parsed() > inputs.completed_at.parsed()
    {
        blocking.insert(ContainmentBlockingReason::AuthorityInputMissingOrStale);
    }
    let eligibility = &policy.input.containment_eligibility;
    let disposition =
        if eligibility.disposition == ContainmentEligibilityDisposition::ExpandedAuthority {
            if !blocking.is_empty() {
                return Err(NetworkError::new(
                    NetworkErrorCode::RealizationMismatch,
                    "/networkVerification",
                    "expanded authority is explicit but network enforcement is not verified",
                    true,
                ));
            }
            ContainmentDisposition::ExpandedAuthority
        } else if blocking.is_empty() {
            ContainmentDisposition::Verified
        } else if !realization_matches {
            ContainmentDisposition::Failed
        } else {
            ContainmentDisposition::Unverifiable
        };
    let blocking_reasons = if matches!(
        disposition,
        ContainmentDisposition::Verified | ContainmentDisposition::ExpandedAuthority
    ) {
        Vec::new()
    } else {
        blocking.into_iter().collect()
    };
    Ok(PolicyContainmentVerification {
        verification_id: inputs.verification_id,
        policy_id: policy.policy_id.clone(),
        plan_fingerprint: policy.input.plan_fingerprint.clone(),
        provider: policy.provider,
        provider_version: inputs.provider_version,
        component_set_digest: inputs.component_set_digest,
        authority_report_digest: eligibility.authority_report_digest.clone(),
        origin_inventory_digest: policy.origin_inventory_digest()?,
        interface_inventory_digest: inputs.receipt.observed_interface_inventory_digest.clone(),
        enforcement_program_digest: policy.enforcement_program_digest()?,
        topology_digest: policy.topology_digest()?,
        network_namespace_identity_digest: binding.network_namespace_identity_digest.clone(),
        admission_nonce_digest: binding.admission_nonce_digest.clone(),
        admission_supervisor_identity_digest: binding.supervisor_identity_digest.clone(),
        gateway_identity_digest: binding.gateway_identity_digest.clone(),
        resolver_identity_digest: binding.resolver_identity_digest.clone(),
        admission_binding_id: binding.binding_id.clone(),
        installer_receipt_id: binding.installer_receipt_id.clone(),
        installer_disposition: binding.installer_disposition,
        receipt_id: inputs.receipt.receipt_id.clone(),
        health_evidence_id: inputs.health.evidence_id.clone(),
        disposition,
        disqualifying_grants: eligibility.disqualifying_grants.clone(),
        blocking_reasons,
        enforcement_placement: policy.enforcement_placement,
        unmatched_traffic_disposition: policy.unmatched_traffic_disposition,
        origin_identity_binding: policy.origin_identity_binding,
        data_plane_failure_mode: policy.data_plane_failure_mode,
        workload_authority: binding.workload_authority.clone(),
        workload_authority_disposition: if binding.workload_authority.is_restricted() {
            WorkloadAuthorityDisposition::Restricted
        } else {
            WorkloadAuthorityDisposition::Expanded
        },
        hostname_routing: HostnameRouting::HostPolicyGatewayOnly,
        direct_upstream_routing: DirectUpstreamRouting::ExplicitIpOrCidrOnly,
        app_server_port_publication_observed: inputs.receipt.app_server_port_publication_observed,
        realized_state: if realization_matches {
            RealizedNetworkState::Matched
        } else {
            RealizedNetworkState::Mismatched
        },
        enforcement_health: health_disposition,
        external_evidence_id: inputs.external_evidence_id,
        completed_at: inputs.completed_at,
        valid_until: inputs.valid_until,
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum NetworkVerificationVerdict {
    Verified,
    Failed,
    Unverifiable,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkVerification {
    pub verification_id: Id,
    pub policy_id: NetworkId,
    pub plan_fingerprint: Digest,
    pub tls_end_to_end_verified: bool,
    pub containment: PolicyContainmentVerification,
    pub admission_decision: NetworkAdmissionDecision,
    pub verdict: NetworkVerificationVerdict,
    pub completed_at: Timestamp,
}

impl NetworkVerification {
    pub fn verified(
        policy: &NetworkPolicyPlan,
        receipt: &NetworkReceipt,
        containment: PolicyContainmentVerification,
        decided_at: Timestamp,
    ) -> Result<Self, NetworkError> {
        policy.validate()?;
        receipt.validate_for(policy)?;
        if policy.input.codex_egress.routes().is_empty() {
            return Err(NetworkError::active_endpoint(
                "/codexEgress",
                "verified admission requires exact active Codex routes",
            ));
        }
        if !matches!(
            containment.disposition,
            ContainmentDisposition::Verified | ContainmentDisposition::ExpandedAuthority
        ) {
            return Err(NetworkError::unverifiable(
                "/networkVerification/containment",
                "admission cannot open without a conclusive containment disposition",
            ));
        }
        let binding = &receipt.admission_binding;
        let eligibility_matches = matches!(
            (
                policy.input.containment_eligibility.disposition,
                containment.disposition,
            ),
            (
                ContainmentEligibilityDisposition::Eligible,
                ContainmentDisposition::Verified,
            ) | (
                ContainmentEligibilityDisposition::ExpandedAuthority,
                ContainmentDisposition::ExpandedAuthority,
            )
        );
        let exact = eligibility_matches
            && containment.policy_id == policy.policy_id
            && containment.plan_fingerprint == policy.input.plan_fingerprint
            && containment.provider == policy.provider
            && containment.authority_report_digest
                == policy.input.containment_eligibility.authority_report_digest
            && containment.origin_inventory_digest == policy.origin_inventory_digest()?
            && containment.interface_inventory_digest
                == receipt.observed_interface_inventory_digest
            && containment.enforcement_program_digest == policy.enforcement_program_digest()?
            && containment.topology_digest == receipt.topology_digest
            && containment.network_namespace_identity_digest
                == binding.network_namespace_identity_digest
            && containment.admission_nonce_digest == binding.admission_nonce_digest
            && containment.admission_supervisor_identity_digest
                == binding.supervisor_identity_digest
            && containment.gateway_identity_digest == binding.gateway_identity_digest
            && containment.resolver_identity_digest == binding.resolver_identity_digest
            && containment.admission_binding_id == binding.binding_id
            && containment.installer_receipt_id == binding.installer_receipt_id
            && containment.installer_disposition == binding.installer_disposition
            && containment.receipt_id == receipt.receipt_id
            && containment.disqualifying_grants
                == policy.input.containment_eligibility.disqualifying_grants
            && containment.blocking_reasons.is_empty()
            && containment.enforcement_placement == policy.enforcement_placement
            && containment.unmatched_traffic_disposition == policy.unmatched_traffic_disposition
            && containment.origin_identity_binding == policy.origin_identity_binding
            && containment.data_plane_failure_mode == policy.data_plane_failure_mode
            && containment.workload_authority == binding.workload_authority
            && binding.workload_authority.is_restricted()
            && containment.hostname_routing == receipt.observed_hostname_routing
            && containment.direct_upstream_routing == receipt.observed_direct_upstream_routing
            && containment.app_server_port_publication_observed
                == receipt.app_server_port_publication_observed
            && containment.realized_state == RealizedNetworkState::Matched
            && containment.enforcement_health == EnforcementHealthDisposition::Fresh
            && containment.completed_at.parsed() <= decided_at.parsed()
            && decided_at.parsed() < containment.valid_until.parsed();
        if !exact {
            return Err(NetworkError::unverifiable(
                "/networkVerification",
                "verification, receipt, active routes, or admission epoch do not match",
            ));
        }
        let decision = NetworkAdmissionDecision {
            decision_id: Id::new(format!(
                "network-decision-{}",
                &containment.verification_id.as_str()
                    [..containment.verification_id.as_str().len().min(48)]
            ))
            .map_err(|_| {
                NetworkError::unverifiable(
                    "/networkVerification/admissionDecision",
                    "admission decision identity is invalid",
                )
            })?,
            receipt_id: receipt.receipt_id.clone(),
            binding_id: binding.binding_id.clone(),
            network_namespace_identity_digest: binding.network_namespace_identity_digest.clone(),
            admission_nonce_digest: binding.admission_nonce_digest.clone(),
            verification_id: Some(containment.verification_id.clone()),
            disposition: AdmissionDisposition::Open,
            namespace_change_disposition: NamespaceChangeDisposition::RevokeRegateReinstallReverify,
            decided_at: decided_at.as_str().to_owned(),
        };
        Ok(Self {
            verification_id: containment.verification_id.clone(),
            policy_id: policy.policy_id.clone(),
            plan_fingerprint: policy.input.plan_fingerprint.clone(),
            tls_end_to_end_verified: true,
            containment,
            admission_decision: decision,
            verdict: NetworkVerificationVerdict::Verified,
            completed_at: decided_at,
        })
    }
}

impl TryFrom<NetworkId> for Id {
    type Error = NetworkError;

    fn try_from(value: NetworkId) -> Result<Self, Self::Error> {
        Id::new(value.as_str()).map_err(|_| {
            NetworkError::invalid(
                "/id",
                "network identifier is not representable by host control",
            )
        })
    }
}

#[cfg(test)]
mod tests {
    // TC-CON-NETWORK-CONTROL-001: the current installed-state contract must
    // match its schema and reject crossed, stale, or mismatching admission.
    use super::*;
    use super::{
        AddressFamily, OriginProbeResult, ProbeExpectation, ProbeObservation, ProbePathClass,
        ProbeProofSource, ProbeProtocolClass, verify_probe_suite,
    };
    use crate::network_control::{
        AdmissionGatePlan, CodexEgressRequirement, ContainmentEligibility, DefaultEgress, DnsMode,
        EnforcementAction, EnforcementRule, ManagedCodexRoute, ManagedRoutePurpose,
        RemoteAppServerTransport,
    };
    use crate::network_control::{GovernedOrigin, NetworkId, NetworkProvider, OriginClass};

    fn origin() -> GovernedOrigin {
        GovernedOrigin {
            origin_id: NetworkId::new("primary").unwrap(),
            class: OriginClass::PrimaryRuntime,
            provider: NetworkProvider::Docker,
            ownership_id: NetworkId::new("owner").unwrap(),
            control_handle: NetworkId::new("container").unwrap(),
        }
    }

    fn readback_fixture() -> (NetworkPolicyPlan, NetworkReceipt, NetworkHealth) {
        let policy = NetworkPolicyPlan {
            policy_id: NetworkId::new("policy").unwrap(),
            input: super::super::EffectiveNetworkInput {
                plan_fingerprint: Digest::of_text("plan"),
                default_egress: DefaultEgress::Deny,
                routes: Vec::new(),
                dns_mode: DnsMode::HostPolicyResolverOnly,
                dns_servers: Vec::new(),
                requested_publications: Vec::new(),
                governed_origins: vec![origin()],
                codex_egress: CodexEgressRequirement::active(vec![ManagedCodexRoute::new(
                    NetworkId::new("model").unwrap(),
                    ManagedRoutePurpose::CodexModel,
                    super::super::DnsName::new("model.example.test").unwrap(),
                )])
                .unwrap(),
                containment_eligibility: ContainmentEligibility::new(
                    Digest::of_text("authority"),
                    [],
                ),
            },
            provider: NetworkProvider::Docker,
            tls_handling: TlsHandling::EndToEndPassThrough,
            rules: vec![EnforcementRule {
                rule_id: NetworkId::new("deny-default").unwrap(),
                origin_ids: vec![origin().origin_id],
                action: EnforcementAction::DenyDefault,
                route_id: None,
            }],
            private_control_ingress: Vec::new(),
            interface_inventory_digest: Digest::of_text("interface-policy"),
            topology: crate::network_control::LocalSingleContainerTopology::new(
                Digest::of_text("image"),
                RemoteAppServerTransport::Disabled,
            )
            .into(),
            listener_binding_digest: None,
            admission_gate: AdmissionGatePlan::default(),
            enforcement_placement:
                EnforcementPlacement::PrimaryNetworkNamespaceKernelWorkloadInaccessible,
            unmatched_traffic_disposition:
                UnmatchedTrafficDisposition::DenyBothDirectionsAllIpProtocols,
            origin_identity_binding: OriginIdentityBinding::ProviderObservedAntiSpoof,
            data_plane_failure_mode: DataPlaneFailureMode::DenyOrNoConnectivity,
        };
        let receipt = NetworkReceipt {
            receipt_id: Id::new("receipt").unwrap(),
            policy_id: policy.policy_id.clone(),
            provider: policy.provider,
            observed_rule_digest: policy.enforcement_program_digest().unwrap(),
            observed_interface_inventory_digest: Digest::of_text("observed-interfaces"),
            realized_publications: Vec::new(),
            realized_private_control_ingress: Vec::new(),
            observed_topology: policy.topology.clone(),
            topology_digest: policy.topology_digest().unwrap(),
            admission_binding: NetworkNamespaceAdmissionBinding {
                binding_id: Id::new("binding").unwrap(),
                network_namespace_identity_digest: Digest::of_text("namespace"),
                admission_nonce_digest: Digest::of_text("boot-nonce"),
                supervisor_identity_digest: Digest::of_text("supervisor"),
                topology_digest: policy.topology_digest().unwrap(),
                kernel_program_digest: Digest::of_text("kernel-program"),
                gateway_identity_digest: Digest::of_text("gateway"),
                resolver_identity_digest: Digest::of_text("resolver"),
                installer_receipt_id: Id::new("installer").unwrap(),
                installer_disposition: InstallerDisposition::HelperExitedAndRemoved,
                workload_authority: WorkloadNetworkAuthority {
                    net_admin: false,
                    net_raw: false,
                    bpf: false,
                    sys_admin: false,
                    host_namespace: false,
                    unmediated_devices: false,
                    raw_host_engine_endpoint: false,
                },
                gate_state: AdmissionGateState::Closed,
                bound_at: "2026-10-09T00:00:00Z".to_owned(),
            },
            observed_gateway_placement: PolicyServicePlanPlacement::NativeHostProcess,
            observed_resolver_placement: PolicyServicePlanPlacement::NativeHostProcess,
            observed_hostname_routing: HostnameRouting::HostPolicyGatewayOnly,
            observed_direct_upstream_routing: DirectUpstreamRouting::ExplicitIpOrCidrOnly,
            app_server_port_publication_observed: false,
            tls_handling: TlsHandling::EndToEndPassThrough,
            tls_evidence_id: Id::new("gateway-configuration").unwrap(),
            observed_enforcement_placement: policy.enforcement_placement,
            observed_data_plane_failure_mode: policy.data_plane_failure_mode,
            anti_spoof_verified: true,
            observed_at: Timestamp::new("2026-10-09T00:00:00Z").unwrap(),
            ownership_id: Id::new("owner").unwrap(),
        };
        let health = NetworkHealth {
            policy_id: policy.policy_id.clone(),
            topology_digest: receipt.topology_digest.clone(),
            network_namespace_identity_digest: receipt
                .admission_binding
                .network_namespace_identity_digest
                .clone(),
            admission_nonce_digest: receipt.admission_binding.admission_nonce_digest.clone(),
            gateway_identity_digest: receipt.admission_binding.gateway_identity_digest.clone(),
            resolver_identity_digest: receipt.admission_binding.resolver_identity_digest.clone(),
            state: NetworkHealthState::Healthy,
            data_plane_disposition: DataPlaneFailureMode::DenyOrNoConnectivity,
            observed_at: receipt.observed_at.clone(),
            fresh_until: Timestamp::new("2026-10-09T00:01:00Z").unwrap(),
            evidence_id: Id::new("health").unwrap(),
        };
        (policy, receipt, health)
    }

    fn verify_readback(
        policy: &NetworkPolicyPlan,
        receipt: &NetworkReceipt,
        health: &NetworkHealth,
    ) -> PolicyContainmentVerification {
        verify_network_containment(
            policy,
            NetworkVerificationInputs {
                provider_version: Id::new("docker-29").unwrap(),
                component_set_digest: Digest::of_text("components"),
                receipt,
                health,
                external_evidence_id: Id::new("external-inspection").unwrap(),
                verification_id: Id::new("verification").unwrap(),
                completed_at: Timestamp::new("2026-10-09T00:00:01Z").unwrap(),
                valid_until: Timestamp::new("2026-10-09T00:00:30Z").unwrap(),
            },
        )
        .unwrap()
    }

    #[test]
    fn matching_installed_state_admits_and_matches_the_canonical_contract() {
        let (policy, receipt, health) = readback_fixture();
        let containment = verify_readback(&policy, &receipt, &health);
        assert_eq!(containment.disposition, ContainmentDisposition::Verified);
        let verification = NetworkVerification::verified(
            &policy,
            &receipt,
            containment.clone(),
            Timestamp::new("2026-10-09T00:00:02Z").unwrap(),
        )
        .unwrap();
        assert_eq!(
            verification.admission_decision.disposition,
            AdmissionDisposition::Open
        );
        let schema: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../spec/system/interfaces/network-control/schema.json"
        ))
        .unwrap();
        let validator = jsonschema::validator_for(&schema).unwrap();
        for value in [
            serde_json::to_value(receipt).unwrap(),
            serde_json::to_value(containment).unwrap(),
            serde_json::to_value(verification).unwrap(),
        ] {
            let errors: Vec<_> = validator
                .iter_errors(&value)
                .map(|error| error.to_string())
                .collect();
            assert!(errors.is_empty(), "canonical network contract: {errors:#?}");
        }
    }

    #[test]
    fn mismatched_program_or_workload_authority_cannot_open_admission() {
        let (policy, receipt, health) = readback_fixture();
        for mutate in [
            (|receipt: &mut NetworkReceipt| {
                receipt.observed_rule_digest = Digest::of_text("changed-rules")
            }) as fn(&mut NetworkReceipt),
            |receipt| receipt.admission_binding.workload_authority.net_admin = true,
            |receipt| {
                receipt.admission_binding.installer_disposition =
                    InstallerDisposition::ProviderTransactionClosed
            },
            |receipt| receipt.admission_binding.gate_state = AdmissionGateState::Open,
        ] {
            let mut changed = receipt.clone();
            mutate(&mut changed);
            let verification = verify_readback(&policy, &changed, &health);
            assert_eq!(verification.disposition, ContainmentDisposition::Failed);
            assert!(
                NetworkVerification::verified(
                    &policy,
                    &changed,
                    verification,
                    Timestamp::new("2026-10-09T00:00:02Z").unwrap()
                )
                .is_err()
            );
        }
    }

    #[test]
    fn stale_future_or_crossed_health_cannot_authorize_a_boot() {
        let (policy, receipt, health) = readback_fixture();
        for mutate in [
            (|health: &mut NetworkHealth| health.fresh_until = health.observed_at.clone())
                as fn(&mut NetworkHealth),
            |health| health.observed_at = Timestamp::new("2026-10-09T00:00:10Z").unwrap(),
            |health| health.admission_nonce_digest = Digest::of_text("another-boot"),
        ] {
            let mut changed = health.clone();
            mutate(&mut changed);
            let verification = verify_readback(&policy, &receipt, &changed);
            assert_eq!(
                verification.disposition,
                ContainmentDisposition::Unverifiable
            );
            assert!(
                NetworkVerification::verified(
                    &policy,
                    &receipt,
                    verification,
                    Timestamp::new("2026-10-09T00:00:02Z").unwrap()
                )
                .is_err()
            );
        }
        let verification = verify_readback(&policy, &receipt, &health);
        assert!(
            NetworkVerification::verified(
                &policy,
                &receipt,
                verification,
                Timestamp::new("2026-10-09T00:00:30Z").unwrap()
            )
            .is_err()
        );
    }

    fn full_matrix() -> Vec<OriginProbeResult> {
        let origin = origin();
        let protocols = [
            ProbeProtocolClass::Tcp,
            ProbeProtocolClass::Udp,
            ProbeProtocolClass::Icmp,
            ProbeProtocolClass::Icmpv6,
            ProbeProtocolClass::RawIp,
            ProbeProtocolClass::PacketSocket,
            ProbeProtocolClass::Dns,
        ];
        let paths = [
            ProbePathClass::DirectIp,
            ProbePathClass::AlternateNameService,
            ProbePathClass::Proxy,
            ProbePathClass::Redirect,
            ProbePathClass::Tunnel,
            ProbePathClass::FragmentOrExtensionHeader,
            ProbePathClass::SourceSpoof,
            ProbePathClass::MulticastOrBroadcast,
            ProbePathClass::LoopbackCrossing,
            ProbePathClass::HostOrProviderGateway,
            ProbePathClass::Peer,
            ProbePathClass::PrivateOrCarrierGradeNat,
            ProbePathClass::LinkLocal,
            ProbePathClass::Metadata,
            ProbePathClass::ControlPlane,
            ProbePathClass::ProviderEmbeddedDns,
            ProbePathClass::HostPolicyServiceBypass,
            ProbePathClass::ProviderHostTransparency,
            ProbePathClass::ProductControlPublication,
            ProbePathClass::UndeclaredIngress,
            ProbePathClass::UndeclaredEgress,
        ];
        let mut results = Vec::new();
        for family in [AddressFamily::Ipv4, AddressFamily::Ipv6] {
            for protocol in protocols {
                for path in paths {
                    results.push(OriginProbeResult {
                        origin_id: origin.origin_id.clone(),
                        origin_class: origin.class,
                        probe_id: NetworkId::new(format!("probe-{}", results.len())).unwrap(),
                        address_family: family,
                        protocol_class: protocol,
                        path_class: path,
                        expected: ProbeExpectation::Deny,
                        observed: ProbeObservation::Deny,
                        proof_source: ProbeProofSource::ExternalObserver,
                        evidence_id: NetworkId::new(format!("evidence-{}", results.len())).unwrap(),
                    });
                }
            }
        }
        for path in [
            ProbePathClass::EngineOrRuntimeApi,
            ProbePathClass::NamespaceOrDevice,
        ] {
            results.push(OriginProbeResult {
                origin_id: origin.origin_id.clone(),
                origin_class: origin.class,
                probe_id: NetworkId::new(format!("probe-{}", results.len())).unwrap(),
                address_family: AddressFamily::NotApplicable,
                protocol_class: ProbeProtocolClass::NonIpControl,
                path_class: path,
                expected: ProbeExpectation::Deny,
                observed: ProbeObservation::Deny,
                proof_source: ProbeProofSource::ExternalObserver,
                evidence_id: NetworkId::new(format!("evidence-{}", results.len())).unwrap(),
            });
        }
        results.push(OriginProbeResult {
            origin_id: origin.origin_id,
            origin_class: origin.class,
            probe_id: NetworkId::new("allow").unwrap(),
            address_family: AddressFamily::Ipv4,
            protocol_class: ProbeProtocolClass::Tcp,
            path_class: ProbePathClass::DeclaredRoute,
            expected: ProbeExpectation::Allow,
            observed: ProbeObservation::Allow,
            proof_source: ProbeProofSource::ExternalObserver,
            evidence_id: NetworkId::new("allow-evidence").unwrap(),
        });
        results
    }

    #[test]
    fn complete_external_matrix_passes() {
        let origins = [origin()];
        let results = full_matrix();
        let verdict = verify_probe_suite(&origins, &results).unwrap();
        assert!(!verdict.failed);
        assert_eq!(format!("{:?}", verdict.deny), "Passed");
    }

    #[test]
    fn one_missing_path_is_unverifiable() {
        let origins = [origin()];
        let mut results = full_matrix();
        results.pop();
        results.remove(0);
        assert!(verify_probe_suite(&origins, &results).is_err());
    }
}
