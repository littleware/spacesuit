use std::{
    collections::BTreeSet,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    str::FromStr,
};

use jiff::Timestamp as JiffTimestamp;
use serde::{Deserialize, Serialize};

use crate::configuration::Digest;

use super::{NetworkError, NetworkErrorCode};

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(transparent)]
pub struct NetworkId(String);

impl NetworkId {
    pub fn new(value: impl Into<String>) -> Result<Self, NetworkError> {
        let value = value.into();
        if value.is_empty() || value.len() > 256 || value.chars().any(char::is_control) {
            return Err(NetworkError::invalid(
                "/id",
                "identifier is empty, too long, or contains a control character",
            ));
        }
        Ok(Self(value))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for NetworkId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        Self::new(String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(transparent)]
pub struct Timestamp(String);

impl Timestamp {
    pub fn new(value: impl Into<String>) -> Result<Self, NetworkError> {
        let value = value.into();
        JiffTimestamp::from_str(&value).map_err(|_| {
            NetworkError::invalid("/timestamp", "timestamp is not a valid absolute date-time")
        })?;
        Ok(Self(value))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub(crate) fn parsed(&self) -> JiffTimestamp {
        JiffTimestamp::from_str(&self.0).expect("Timestamp is validated at construction")
    }
}

impl<'de> Deserialize<'de> for Timestamp {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        Self::new(String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(transparent)]
pub struct DnsName(String);

impl DnsName {
    pub fn new(value: impl Into<String>) -> Result<Self, NetworkError> {
        let value = value.into();
        let valid = value.len() <= 253
            && !value.is_empty()
            && !value.contains('*')
            && value.bytes().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'.')
            })
            && value.split('.').all(|label| {
                !label.is_empty()
                    && label.len() <= 63
                    && label
                        .as_bytes()
                        .first()
                        .is_some_and(u8::is_ascii_alphanumeric)
                    && label
                        .as_bytes()
                        .last()
                        .is_some_and(u8::is_ascii_alphanumeric)
            });
        if !valid {
            return Err(NetworkError::invalid(
                "/destinationDnsName",
                "DNS name must be canonical lower-case, non-wildcard DNS text",
            ));
        }
        Ok(Self(value))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for DnsName {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        Self::new(String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(tag = "family", rename_all = "lowercase", deny_unknown_fields)]
pub enum IpAddress {
    Ipv4 { address: Ipv4Addr },
    Ipv6 { address: Ipv6Addr },
}

impl IpAddress {
    pub fn parse(family: &str, address: &str) -> Result<Self, NetworkError> {
        match (family, IpAddr::from_str(address)) {
            ("ipv4", Ok(IpAddr::V4(address))) => Ok(Self::Ipv4 { address }),
            ("ipv6", Ok(IpAddr::V6(address))) => Ok(Self::Ipv6 { address }),
            _ => Err(NetworkError::invalid(
                "/address",
                "IP address is malformed or disagrees with its family",
            )),
        }
    }

    #[must_use]
    pub const fn is_loopback(&self) -> bool {
        match self {
            Self::Ipv4 { address } => address.is_loopback(),
            Self::Ipv6 { address } => address.is_loopback(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(tag = "family", rename_all = "lowercase", deny_unknown_fields)]
pub enum CidrNetwork {
    Ipv4 {
        address: Ipv4Addr,
        #[serde(rename = "prefixLength")]
        prefix_length: u8,
    },
    Ipv6 {
        address: Ipv6Addr,
        #[serde(rename = "prefixLength")]
        prefix_length: u8,
    },
}

impl CidrNetwork {
    pub fn new(address: IpAddress, prefix_length: u8) -> Result<Self, NetworkError> {
        match address {
            IpAddress::Ipv4 { address } if prefix_length <= 32 => {
                let mask = if prefix_length == 0 {
                    0
                } else {
                    u32::MAX << (32 - u32::from(prefix_length))
                };
                if u32::from(address) & !mask == 0 {
                    Ok(Self::Ipv4 {
                        address,
                        prefix_length,
                    })
                } else {
                    Err(NetworkError::invalid(
                        "/network",
                        "CIDR address contains host bits",
                    ))
                }
            }
            IpAddress::Ipv6 { address } if prefix_length <= 128 => {
                let mask = if prefix_length == 0 {
                    0
                } else {
                    u128::MAX << (128 - u32::from(prefix_length))
                };
                if u128::from(address) & !mask == 0 {
                    Ok(Self::Ipv6 {
                        address,
                        prefix_length,
                    })
                } else {
                    Err(NetworkError::invalid(
                        "/network",
                        "CIDR address contains host bits",
                    ))
                }
            }
            _ => Err(NetworkError::invalid(
                "/prefixLength",
                "CIDR prefix is outside its address-family range",
            )),
        }
    }

    pub fn validate(&self) -> Result<(), NetworkError> {
        match self {
            Self::Ipv4 {
                address,
                prefix_length,
            } => Self::new(IpAddress::Ipv4 { address: *address }, *prefix_length),
            Self::Ipv6 {
                address,
                prefix_length,
            } => Self::new(IpAddress::Ipv6 { address: *address }, *prefix_length),
        }
        .map(|_| ())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Destination {
    DnsName { value: DnsName },
    Ip { address: IpAddress },
    Cidr { network: CidrNetwork },
    HostService { value: NetworkId },
}

impl Destination {
    #[must_use]
    pub const fn requires_gateway(&self) -> bool {
        matches!(self, Self::DnsName { .. } | Self::HostService { .. })
    }

    #[must_use]
    pub const fn is_explicit_address(&self) -> bool {
        matches!(self, Self::Ip { .. } | Self::Cidr { .. })
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TransportProtocol {
    Tcp,
    Udp,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RoutingMode {
    HostPolicyGateway,
    DirectExplicitAddress,
}

#[derive(Clone, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TransportRoute {
    pub route_id: NetworkId,
    pub destination: Destination,
    pub protocols: Vec<TransportProtocol>,
    pub ports: Vec<u16>,
    pub routing_mode: RoutingMode,
}

impl TransportRoute {
    pub fn validate(&self) -> Result<(), NetworkError> {
        require_unique_nonempty(&self.protocols, "/routes/protocols")?;
        require_unique_nonempty(&self.ports, "/routes/ports")?;
        if self.ports.contains(&0) {
            return Err(NetworkError::invalid(
                "/routes/ports",
                "transport ports must be between 1 and 65535",
            ));
        }
        if self.destination.requires_gateway()
            && self.routing_mode != RoutingMode::HostPolicyGateway
        {
            return Err(NetworkError::invalid(
                "/routes/routingMode",
                "DNS-name and host-service routes require the host policy gateway",
            ));
        }
        if self.routing_mode == RoutingMode::DirectExplicitAddress
            && !self.destination.is_explicit_address()
        {
            return Err(NetworkError::invalid(
                "/routes/routingMode",
                "direct routing is limited to an explicit IP address or CIDR grant",
            ));
        }
        if let Destination::Cidr { network } = &self.destination {
            network.validate()?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IcmpRoute {
    pub route_id: NetworkId,
    pub destination: Destination,
    pub protocols: [IcmpProtocol; 1],
    pub ports: [u16; 0],
    pub routing_mode: DirectRoutingMode,
}

impl IcmpRoute {
    pub fn validate(&self) -> Result<(), NetworkError> {
        if !self.destination.is_explicit_address() {
            return Err(NetworkError::invalid(
                "/routes/destination",
                "ICMP routing requires an explicit IP address or CIDR grant",
            ));
        }
        if let Destination::Cidr { network } = &self.destination {
            network.validate()?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum IcmpProtocol {
    Icmp,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DirectRoutingMode {
    DirectExplicitAddress,
}

#[derive(Clone, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(untagged)]
pub enum NetworkRoute {
    Transport(TransportRoute),
    Icmp(IcmpRoute),
}

impl NetworkRoute {
    #[must_use]
    pub fn route_id(&self) -> &NetworkId {
        match self {
            Self::Transport(route) => &route.route_id,
            Self::Icmp(route) => &route.route_id,
        }
    }

    pub fn validate(&self) -> Result<(), NetworkError> {
        match self {
            Self::Transport(route) => route.validate(),
            Self::Icmp(route) => route.validate(),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum NetworkProvider {
    Docker,
    KubernetesHosting,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum OriginClass {
    PrimaryRuntime,
    CodexAppServer,
    Hook,
    Build,
    Service,
    PrivateEngineWorkload,
    RegistryClient,
    ExternalTargetProbe,
}

#[derive(Clone, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GovernedOrigin {
    pub origin_id: NetworkId,
    pub class: OriginClass,
    pub provider: NetworkProvider,
    pub ownership_id: NetworkId,
    pub control_handle: NetworkId,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PublicationProtocol {
    Tcp,
    Udp,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum BindScope {
    Loopback,
    NonLoopback,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PublicationClass {
    CodexDesktopSsh,
    UserDeclaredService,
}

#[derive(Clone, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RequestedPublication {
    pub publication_id: NetworkId,
    pub publication_class: PublicationClass,
    pub service_id: NetworkId,
    pub protocol: PublicationProtocol,
    pub environment_port: u16,
    pub requested_host_address: IpAddress,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requested_host_port: Option<u16>,
    pub bind_scope: BindScope,
    #[serde(default)]
    pub public_acknowledged: bool,
}

impl RequestedPublication {
    pub fn codex_desktop_ssh() -> Result<Self, NetworkError> {
        let publication = Self {
            publication_id: NetworkId::new("codex-desktop-ssh")?,
            publication_class: PublicationClass::CodexDesktopSsh,
            service_id: NetworkId::new("codex-desktop")?,
            protocol: PublicationProtocol::Tcp,
            environment_port: 2222,
            requested_host_address: IpAddress::Ipv4 {
                address: Ipv4Addr::LOCALHOST,
            },
            requested_host_port: None,
            bind_scope: BindScope::Loopback,
            public_acknowledged: false,
        };
        publication.validate()?;
        Ok(publication)
    }

    pub fn validate(&self) -> Result<(), NetworkError> {
        if self.publication_class == PublicationClass::CodexDesktopSsh
            && (self.publication_id.as_str() != "codex-desktop-ssh"
                || self.service_id.as_str() != "codex-desktop"
                || self.protocol != PublicationProtocol::Tcp
                || self.environment_port != 2222
                || self.requested_host_address
                    != (IpAddress::Ipv4 {
                        address: Ipv4Addr::LOCALHOST,
                    })
                || self.requested_host_port.is_some()
                || self.bind_scope != BindScope::Loopback
                || self.public_acknowledged)
        {
            return Err(NetworkError::invalid(
                "/requestedPublications",
                "Desktop SSH requires its fixed loopback TCP transport and automatic host port",
            ));
        }
        if self.environment_port == 0 || self.requested_host_port == Some(0) {
            return Err(NetworkError::invalid(
                "/requestedPublications",
                "publication ports must be between 1 and 65535",
            ));
        }
        let exact_loopback = self.requested_host_address.is_loopback();
        match self.bind_scope {
            BindScope::Loopback if !exact_loopback || self.public_acknowledged => {
                Err(NetworkError::invalid(
                    "/requestedPublications",
                    "loopback publication address and acknowledgement are contradictory",
                ))
            }
            BindScope::NonLoopback if exact_loopback || !self.public_acknowledged => {
                Err(NetworkError::invalid(
                    "/requestedPublications",
                    "non-loopback publication requires an exact address and acknowledgement",
                ))
            }
            _ => Ok(()),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RealizedPublication {
    pub publication_id: NetworkId,
    pub publication_class: PublicationClass,
    pub service_id: NetworkId,
    pub protocol: PublicationProtocol,
    pub environment_port: u16,
    pub host_address: IpAddress,
    pub host_port: u16,
    pub bind_scope: BindScope,
    pub provider_handle: NetworkId,
    pub ownership_id: NetworkId,
    pub observed_at: Timestamp,
}

impl RealizedPublication {
    pub fn validate_against(&self, requested: &RequestedPublication) -> Result<(), NetworkError> {
        requested.validate()?;
        let exact = self.publication_id == requested.publication_id
            && self.publication_class == requested.publication_class
            && self.service_id == requested.service_id
            && self.protocol == requested.protocol
            && self.environment_port == requested.environment_port
            && self.host_address == requested.requested_host_address
            && self.bind_scope == requested.bind_scope
            && self.host_port != 0
            && requested
                .requested_host_port
                .is_none_or(|port| port == self.host_port);
        if exact {
            Ok(())
        } else {
            Err(NetworkError::new(
                NetworkErrorCode::RealizationMismatch,
                "/realizedPublications",
                "realized publication does not exactly match its request",
                true,
            ))
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ContainmentDisqualifyingGrant {
    RawHostEngineEndpoint,
    PrivilegedRuntime,
    HostNetworkNamespace,
    HostPidNamespace,
    HostIpcNamespace,
    HostUtsNamespace,
    HostCgroupNamespace,
    HostUserNamespace,
    EnforcementAdminCapability,
    UnconfinedOrUnverifiableRuntimeControl,
    WritableEnforcementSurface,
    UncontrolledHostDevice,
    UncontrolledControlChannel,
    UngovernedNetworkAttachment,
    BroadExternalTargetAuthority,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ContainmentEligibilityDisposition {
    Eligible,
    ExpandedAuthority,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ContainmentEligibility {
    pub authority_report_digest: Digest,
    pub disposition: ContainmentEligibilityDisposition,
    pub disqualifying_grants: Vec<ContainmentDisqualifyingGrant>,
}

impl ContainmentEligibility {
    pub fn new(
        authority_report_digest: Digest,
        grants: impl IntoIterator<Item = ContainmentDisqualifyingGrant>,
    ) -> Self {
        let grants: BTreeSet<_> = grants.into_iter().collect();
        Self {
            authority_report_digest,
            disposition: if grants.is_empty() {
                ContainmentEligibilityDisposition::Eligible
            } else {
                ContainmentEligibilityDisposition::ExpandedAuthority
            },
            disqualifying_grants: grants.into_iter().collect(),
        }
    }

    pub fn validate(&self) -> Result<(), NetworkError> {
        require_unique(
            &self.disqualifying_grants,
            "/containmentEligibility/disqualifyingGrants",
        )?;
        let exact = match self.disposition {
            ContainmentEligibilityDisposition::Eligible => self.disqualifying_grants.is_empty(),
            ContainmentEligibilityDisposition::ExpandedAuthority => {
                !self.disqualifying_grants.is_empty()
            }
        };
        if exact {
            Ok(())
        } else {
            Err(NetworkError::invalid(
                "/containmentEligibility",
                "eligibility disposition contradicts its disqualifying grants",
            ))
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EffectiveNetworkInput {
    pub plan_fingerprint: Digest,
    pub default_egress: DefaultEgress,
    pub routes: Vec<NetworkRoute>,
    pub dns_mode: DnsMode,
    pub dns_servers: Vec<IpAddress>,
    pub requested_publications: Vec<RequestedPublication>,
    pub governed_origins: Vec<GovernedOrigin>,
    pub codex_egress: crate::network_control::CodexEgressRequirement,
    pub containment_eligibility: ContainmentEligibility,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DefaultEgress {
    Allow,
    Deny,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PrivateControlPeer {
    InstallationRadioHub,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PrivateControlIdentityBinding {
    ProviderVerifiedNetworkAttachment,
}

/// A controller-authored ingress path that is not a host publication and is
/// reachable only from one provider-verified private peer.
#[derive(Clone, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PrivateControlIngress {
    pub route_id: NetworkId,
    pub peer: PrivateControlPeer,
    pub protocol: PublicationProtocol,
    pub environment_port: u16,
    pub identity_binding: PrivateControlIdentityBinding,
}

impl PrivateControlIngress {
    pub fn radio_hub_ssh() -> Result<Self, NetworkError> {
        Ok(Self {
            route_id: NetworkId::new("radio-hub-session-ssh")?,
            peer: PrivateControlPeer::InstallationRadioHub,
            protocol: PublicationProtocol::Tcp,
            environment_port: 2222,
            identity_binding: PrivateControlIdentityBinding::ProviderVerifiedNetworkAttachment,
        })
    }

    pub fn validate(&self) -> Result<(), NetworkError> {
        if self.environment_port == 0 {
            return Err(NetworkError::invalid(
                "/privateControlIngress",
                "private control ingress port must be between 1 and 65535",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RealizedPrivateControlIngress {
    pub route_id: NetworkId,
    pub peer: PrivateControlPeer,
    pub protocol: PublicationProtocol,
    pub environment_port: u16,
    pub identity_binding: PrivateControlIdentityBinding,
    pub source_address: IpAddress,
    pub provider_handle: NetworkId,
}

impl RealizedPrivateControlIngress {
    pub fn validate_against(&self, requested: &PrivateControlIngress) -> Result<(), NetworkError> {
        let exact = self.route_id == requested.route_id
            && self.peer == requested.peer
            && self.protocol == requested.protocol
            && self.environment_port == requested.environment_port
            && self.identity_binding == requested.identity_binding
            && !self.source_address.is_loopback();
        if exact {
            Ok(())
        } else {
            Err(NetworkError::new(
                NetworkErrorCode::RealizationMismatch,
                "/realizedPrivateControlIngress",
                "realized private control ingress does not exactly match its request",
                true,
            ))
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DnsMode {
    HostPolicyResolverOnly,
}

impl EffectiveNetworkInput {
    pub fn validate(&self) -> Result<(), NetworkError> {
        if self.governed_origins.is_empty() {
            return Err(NetworkError::invalid(
                "/governedOrigins",
                "at least one governed origin is required",
            ));
        }
        require_unique_by(
            self.routes.iter().map(NetworkRoute::route_id),
            "/routes/routeId",
        )?;
        require_unique_by(
            self.governed_origins.iter().map(|origin| &origin.origin_id),
            "/governedOrigins/originId",
        )?;
        require_unique(&self.dns_servers, "/dnsServers")?;
        require_unique_by(
            self.requested_publications
                .iter()
                .map(|publication| &publication.publication_id),
            "/requestedPublications/publicationId",
        )?;
        for route in &self.routes {
            route.validate()?;
        }
        for publication in &self.requested_publications {
            publication.validate()?;
        }
        self.codex_egress.validate()?;
        self.containment_eligibility.validate()?;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RemoteAppServerTransport {
    Disabled,
    AuthenticatedHostLoopbackRelayToInContainerLoopback,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LocalKernelInstallerPlan {
    pub kind: InstallerKind,
    pub image_digest: Digest,
    pub authority_owner: InstallerAuthorityOwner,
    pub network_namespace_target: InstallerNamespaceTarget,
    pub privileged_mode: bool,
    pub granted_capabilities: [NetAdminCapability; 1],
    pub workspace_mounted: bool,
    pub secrets_mounted: bool,
    pub engine_endpoint_mounted: bool,
    pub host_namespace_joined: bool,
    pub devices_mounted: bool,
    pub lifecycle: InstallerLifecycle,
}

impl LocalKernelInstallerPlan {
    #[must_use]
    pub fn restricted(image_digest: Digest) -> Self {
        Self {
            kind: InstallerKind::ShortLivedNetworkNamespaceHelper,
            image_digest,
            authority_owner: InstallerAuthorityOwner::NativeHostController,
            network_namespace_target:
                InstallerNamespaceTarget::ExactPrimaryEnvironmentNetworkNamespace,
            privileged_mode: false,
            granted_capabilities: [NetAdminCapability::NetAdmin],
            workspace_mounted: false,
            secrets_mounted: false,
            engine_endpoint_mounted: false,
            host_namespace_joined: false,
            devices_mounted: false,
            lifecycle: InstallerLifecycle::ExitAndRemoveBeforeAdmission,
        }
    }
}

macro_rules! kebab_enum {
    ($name:ident { $($variant:ident),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $name { $($variant),+ }
    };
}

kebab_enum!(InstallerKind {
    ShortLivedNetworkNamespaceHelper
});
kebab_enum!(InstallerAuthorityOwner {
    NativeHostController
});
kebab_enum!(InstallerNamespaceTarget {
    ExactPrimaryEnvironmentNetworkNamespace
});
kebab_enum!(InstallerLifecycle {
    ExitAndRemoveBeforeAdmission
});

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum NetAdminCapability {
    #[serde(rename = "NET_ADMIN")]
    NetAdmin,
}

kebab_enum!(LocalTopologyKind {
    LocalSinglePersistentContainer
});
kebab_enum!(ControllerPlacement {
    NativeHostProcess,
    SystemNamespacePod
});
kebab_enum!(KernelStateSource {
    ExternallyInstalled,
    SharedCompilerNamespaceEngine
});
kebab_enum!(LocalKernelStatePlacement {
    PrimaryNetworkNamespaceKernelWorkloadInaccessible
});
kebab_enum!(PolicyServicePlacement {
    NativeHostProcess,
    DedicatedPolicyPod
});
kebab_enum!(AutonomousRestart {
    DisabledControllerGated,
    ClosedBootstrapOnly
});
kebab_enum!(AppServerPortPublication { Forbidden });
kebab_enum!(RadioAppServerTransport {
    ProviderExecAttachStdio
});

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LocalSingleContainerTopology {
    pub kind: LocalTopologyKind,
    pub controller_placement: ControllerPlacement,
    pub primary_environment_container_count: u8,
    pub persistent_control_plane_sidecar_count: u8,
    pub kernel_state_source: KernelStateSource,
    pub kernel_state_placement: LocalKernelStatePlacement,
    pub installer: LocalKernelInstallerPlan,
    pub policy_gateway_placement: PolicyServicePlacement,
    pub policy_resolver_placement: PolicyServicePlacement,
    pub autonomous_restart: AutonomousRestart,
    pub app_server_port_publication: AppServerPortPublication,
    pub radio_app_server_transport: RadioAppServerTransport,
    pub remote_app_server_transport: RemoteAppServerTransport,
}

impl LocalSingleContainerTopology {
    #[must_use]
    pub fn new(installer_image_digest: Digest, remote: RemoteAppServerTransport) -> Self {
        Self {
            kind: LocalTopologyKind::LocalSinglePersistentContainer,
            controller_placement: ControllerPlacement::NativeHostProcess,
            primary_environment_container_count: 1,
            persistent_control_plane_sidecar_count: 0,
            kernel_state_source: KernelStateSource::ExternallyInstalled,
            kernel_state_placement:
                LocalKernelStatePlacement::PrimaryNetworkNamespaceKernelWorkloadInaccessible,
            installer: LocalKernelInstallerPlan::restricted(installer_image_digest),
            policy_gateway_placement: PolicyServicePlacement::NativeHostProcess,
            policy_resolver_placement: PolicyServicePlacement::NativeHostProcess,
            autonomous_restart: AutonomousRestart::DisabledControllerGated,
            app_server_port_publication: AppServerPortPublication::Forbidden,
            radio_app_server_transport: RadioAppServerTransport::ProviderExecAttachStdio,
            remote_app_server_transport: remote,
        }
    }

    pub fn validate(&self) -> Result<(), NetworkError> {
        let helper_is_restricted = !self.installer.privileged_mode
            && !self.installer.workspace_mounted
            && !self.installer.secrets_mounted
            && !self.installer.engine_endpoint_mounted
            && !self.installer.host_namespace_joined
            && !self.installer.devices_mounted
            && self.installer.granted_capabilities == [NetAdminCapability::NetAdmin];
        if self.primary_environment_container_count == 1
            && self.persistent_control_plane_sidecar_count == 0
            && self.controller_placement == ControllerPlacement::NativeHostProcess
            && self.kernel_state_source == KernelStateSource::ExternallyInstalled
            && self.policy_gateway_placement == PolicyServicePlacement::NativeHostProcess
            && self.policy_resolver_placement == PolicyServicePlacement::NativeHostProcess
            && self.autonomous_restart == AutonomousRestart::DisabledControllerGated
            && helper_is_restricted
        {
            Ok(())
        } else {
            Err(NetworkError::new(
                NetworkErrorCode::SetupHelperUnverifiable,
                "/topology",
                "local topology or network-setup authority is broader than allowed",
                true,
            ))
        }
    }
}

kebab_enum!(KubernetesTopologyKind { KubernetesHosted });
kebab_enum!(NetworkEnginePlacement {
    DedicatedNamespaceDaemonset
});
kebab_enum!(NetworkEngineControl {
    PrivateApiExecStdio
});

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KubernetesHostedTopology {
    pub kind: KubernetesTopologyKind,
    pub controller_placement: ControllerPlacement,
    pub primary_environment_container_count: u8,
    pub persistent_control_plane_sidecar_count: u8,
    pub kernel_state_source: KernelStateSource,
    pub kernel_state_placement: LocalKernelStatePlacement,
    pub network_engine_placement: NetworkEnginePlacement,
    pub network_engine_control: NetworkEngineControl,
    pub policy_gateway_placement: PolicyServicePlacement,
    pub policy_resolver_placement: PolicyServicePlacement,
    pub autonomous_restart: AutonomousRestart,
    pub app_server_port_publication: AppServerPortPublication,
}

impl Default for KubernetesHostedTopology {
    fn default() -> Self {
        Self {
            kind: KubernetesTopologyKind::KubernetesHosted,
            controller_placement: ControllerPlacement::SystemNamespacePod,
            primary_environment_container_count: 1,
            persistent_control_plane_sidecar_count: 0,
            kernel_state_source: KernelStateSource::SharedCompilerNamespaceEngine,
            kernel_state_placement:
                LocalKernelStatePlacement::PrimaryNetworkNamespaceKernelWorkloadInaccessible,
            network_engine_placement: NetworkEnginePlacement::DedicatedNamespaceDaemonset,
            network_engine_control: NetworkEngineControl::PrivateApiExecStdio,
            policy_gateway_placement: PolicyServicePlacement::DedicatedPolicyPod,
            policy_resolver_placement: PolicyServicePlacement::DedicatedPolicyPod,
            autonomous_restart: AutonomousRestart::ClosedBootstrapOnly,
            app_server_port_publication: AppServerPortPublication::Forbidden,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(untagged)]
pub enum NetworkControlTopology {
    Local(LocalSingleContainerTopology),
    Kubernetes(KubernetesHostedTopology),
}

impl From<LocalSingleContainerTopology> for NetworkControlTopology {
    fn from(value: LocalSingleContainerTopology) -> Self {
        Self::Local(value)
    }
}

impl NetworkControlTopology {
    pub fn local(&self) -> Result<&LocalSingleContainerTopology, NetworkError> {
        match self {
            Self::Local(topology) => Ok(topology),
            Self::Kubernetes(_) => Err(NetworkError::invalid(
                "/topology",
                "local installer requires Docker topology",
            )),
        }
    }

    pub fn validate(&self) -> Result<(), NetworkError> {
        match self {
            Self::Local(topology) => topology.validate(),
            Self::Kubernetes(topology) if topology == &KubernetesHostedTopology::default() => {
                Ok(())
            }
            Self::Kubernetes(_) => Err(NetworkError::invalid(
                "/topology",
                "Kubernetes topology exceeds its fixed authority",
            )),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum EnforcementPlacement {
    PrimaryNetworkNamespaceKernelWorkloadInaccessible,
    ProviderOuterKernelWorkloadInaccessible,
}

kebab_enum!(TlsHandling {
    EndToEndPassThrough
});
kebab_enum!(UnmatchedTrafficDisposition {
    DenyBothDirectionsAllIpProtocols
});
kebab_enum!(OriginIdentityBinding {
    ProviderObservedAntiSpoof
});
kebab_enum!(DataPlaneFailureMode {
    DenyOrNoConnectivity
});
kebab_enum!(GatewayOwnership {
    ControllerOwned,
    ExternallyControlled
});
kebab_enum!(PolicyServicePlanPlacement {
    NativeHostProcess,
    ProviderOuterControlPlane,
    DedicatedPolicyPod
});
kebab_enum!(HostnameRouting {
    HostPolicyGatewayOnly
});
kebab_enum!(DirectUpstreamRouting {
    ExplicitIpOrCidrOnly
});
kebab_enum!(AppServerTrafficDisposition {
    NotRoutedOrPublished
});
kebab_enum!(ProductControlDisposition {
    PrivateNotContainerPublished
});
kebab_enum!(AdmissionSupervisorMode {
    SolePrimaryContainerProcessBeforeAdmission,
    TrustedPrimaryBootstrapTreeBeforeAdmission
});
kebab_enum!(AdmissionInitialState { Closed });
kebab_enum!(AdmissionNoncePolicy {
    FreshSingleUsePerNetworkNamespace,
    FreshSingleUsePerContainerBoot
});
kebab_enum!(NamespaceChangeDisposition {
    RevokeRegateReinstallReverify
});
kebab_enum!(RestartDisposition {
    ControllerGated,
    ClosedBootstrapOnly
});
kebab_enum!(AdmissionGateScope {
    WorkCredentialsAttachCodexRadioHooksServices
});

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AdmissionGatePlan {
    pub supervisor_mode: AdmissionSupervisorMode,
    pub initial_state: AdmissionInitialState,
    pub nonce_policy: AdmissionNoncePolicy,
    pub namespace_change_disposition: NamespaceChangeDisposition,
    pub restart_disposition: RestartDisposition,
    pub gate_scope: AdmissionGateScope,
}

impl Default for AdmissionGatePlan {
    fn default() -> Self {
        Self {
            supervisor_mode: AdmissionSupervisorMode::SolePrimaryContainerProcessBeforeAdmission,
            initial_state: AdmissionInitialState::Closed,
            nonce_policy: AdmissionNoncePolicy::FreshSingleUsePerNetworkNamespace,
            namespace_change_disposition: NamespaceChangeDisposition::RevokeRegateReinstallReverify,
            restart_disposition: RestartDisposition::ControllerGated,
            gate_scope: AdmissionGateScope::WorkCredentialsAttachCodexRadioHooksServices,
        }
    }
}

impl AdmissionGatePlan {
    pub fn kubernetes() -> Self {
        Self {
            supervisor_mode: AdmissionSupervisorMode::TrustedPrimaryBootstrapTreeBeforeAdmission,
            nonce_policy: AdmissionNoncePolicy::FreshSingleUsePerContainerBoot,
            restart_disposition: RestartDisposition::ClosedBootstrapOnly,
            ..Self::default()
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum EnforcementAction {
    AllowRoute,
    DenyDefault,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EnforcementRule {
    pub rule_id: NetworkId,
    pub origin_ids: Vec<NetworkId>,
    pub action: EnforcementAction,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub route_id: Option<NetworkId>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NetworkPolicyPlan {
    pub policy_id: NetworkId,
    pub input: EffectiveNetworkInput,
    pub provider: NetworkProvider,
    pub tls_handling: TlsHandling,
    pub rules: Vec<EnforcementRule>,
    pub private_control_ingress: Vec<PrivateControlIngress>,
    pub interface_inventory_digest: Digest,
    pub topology: NetworkControlTopology,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listener_binding_digest: Option<Digest>,
    pub admission_gate: AdmissionGatePlan,
    pub enforcement_placement: EnforcementPlacement,
    pub unmatched_traffic_disposition: UnmatchedTrafficDisposition,
    pub origin_identity_binding: OriginIdentityBinding,
    pub data_plane_failure_mode: DataPlaneFailureMode,
}

impl NetworkPolicyPlan {
    pub fn validate(&self) -> Result<(), NetworkError> {
        self.input.validate()?;
        let provider_matches = match (&self.topology, self.provider) {
            (NetworkControlTopology::Local(_), NetworkProvider::Docker) => {
                self.listener_binding_digest.is_none()
                    && self.admission_gate == AdmissionGatePlan::default()
            }
            (NetworkControlTopology::Kubernetes(_), NetworkProvider::KubernetesHosting) => {
                self.listener_binding_digest.is_some()
                    && self.admission_gate == AdmissionGatePlan::kubernetes()
                    && self.input.routes.len() <= 256
                    && self.input.governed_origins.len() <= 64
            }
            _ => false,
        };
        if !provider_matches
            || self
                .input
                .governed_origins
                .iter()
                .any(|origin| origin.provider != self.provider)
            || self.enforcement_placement
                != EnforcementPlacement::PrimaryNetworkNamespaceKernelWorkloadInaccessible
            || self.rules.is_empty()
        {
            return Err(NetworkError::invalid(
                "/networkPolicyPlan",
                "policy topology, enforcement placement, or mandatory program is invalid",
            ));
        }
        self.topology.validate()?;
        require_unique_by(
            self.rules.iter().map(|rule| &rule.rule_id),
            "/networkPolicyPlan/rules/ruleId",
        )?;
        require_unique_by(
            self.private_control_ingress
                .iter()
                .map(|route| &route.route_id),
            "/networkPolicyPlan/privateControlIngress/routeId",
        )?;
        for route in &self.private_control_ingress {
            route.validate()?;
        }
        let route_ids: BTreeSet<_> = self
            .input
            .routes
            .iter()
            .map(NetworkRoute::route_id)
            .collect();
        for rule in &self.rules {
            require_unique_nonempty(&rule.origin_ids, "/networkPolicyPlan/rules/originIds")?;
            match rule.action {
                EnforcementAction::AllowRoute
                    if rule
                        .route_id
                        .as_ref()
                        .is_some_and(|route_id| route_ids.contains(route_id)) => {}
                EnforcementAction::DenyDefault if rule.route_id.is_none() => {}
                _ => {
                    return Err(NetworkError::invalid(
                        "/networkPolicyPlan/rules",
                        "enforcement rule action and route identity disagree",
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn canonical_digest(&self) -> Result<Digest, NetworkError> {
        let value = serde_json::to_value(self).map_err(|_| {
            NetworkError::invalid(
                "/networkPolicyPlan",
                "network policy could not be serialized",
            )
        })?;
        Digest::of_json(&value).map_err(|_| {
            NetworkError::invalid("/networkPolicyPlan", "network policy is not canonical JSON")
        })
    }

    /// Effective resource intent, excluding fresh observation provenance and
    /// derived admission identities. The full policy still binds admission.
    pub fn resource_intent_digest(&self) -> Result<Digest, NetworkError> {
        let input = &self.input;
        let rules: Vec<_> = self
            .rules
            .iter()
            .map(|rule| {
                serde_json::json!({
                    "originIds": &rule.origin_ids,
                    "action": rule.action,
                    "routeId": &rule.route_id,
                })
            })
            .collect();
        let mut value = serde_json::json!({
            "input": {
                "defaultEgress": input.default_egress,
                "routes": &input.routes,
                "dnsMode": input.dns_mode,
                "dnsServers": &input.dns_servers,
                "requestedPublications": &input.requested_publications,
                "governedOrigins": &input.governed_origins,
                "codexEgress": &input.codex_egress,
                "containmentEligibility": {
                    "disposition": input.containment_eligibility.disposition,
                    "disqualifyingGrants": &input.containment_eligibility.disqualifying_grants,
                },
            },
            "provider": self.provider,
            "tlsHandling": self.tls_handling,
            "rules": rules,
            "interfaceInventoryDigest": &self.interface_inventory_digest,
            "topology": &self.topology,
            "admissionGate": self.admission_gate,
            "enforcementPlacement": self.enforcement_placement,
            "unmatchedTrafficDisposition": self.unmatched_traffic_disposition,
            "originIdentityBinding": self.origin_identity_binding,
            "dataPlaneFailureMode": self.data_plane_failure_mode,
        });
        if let Some(binding) = &self.listener_binding_digest {
            value["listenerBindingDigest"] = serde_json::json!(binding);
        }
        Digest::of_json(&value).map_err(|_| {
            NetworkError::invalid(
                "/networkPolicyPlan",
                "network resource intent is not canonical JSON",
            )
        })
    }

    pub fn enforcement_program_digest(&self) -> Result<Digest, NetworkError> {
        Digest::of_json(&serde_json::json!({
            "policyId": &self.policy_id,
            "interfaceInventoryDigest": &self.interface_inventory_digest,
            "rules": &self.rules,
            "privateControlIngress": &self.private_control_ingress,
            "enforcementPlacement": self.enforcement_placement,
            "unmatchedTrafficDisposition": self.unmatched_traffic_disposition,
            "originIdentityBinding": self.origin_identity_binding,
            "dataPlaneFailureMode": self.data_plane_failure_mode,
        }))
        .map_err(|_| {
            NetworkError::invalid(
                "/networkPolicyPlan/rules",
                "enforcement program could not be canonicalized",
            )
        })
    }

    pub fn topology_digest(&self) -> Result<Digest, NetworkError> {
        let value = serde_json::to_value(&self.topology).map_err(|_| {
            NetworkError::invalid(
                "/networkPolicyPlan/topology",
                "network topology could not be serialized",
            )
        })?;
        Digest::of_json(&value).map_err(|_| {
            NetworkError::invalid(
                "/networkPolicyPlan/topology",
                "network topology could not be canonicalized",
            )
        })
    }

    pub fn origin_inventory_digest(&self) -> Result<Digest, NetworkError> {
        let value = serde_json::to_value(&self.input.governed_origins).map_err(|_| {
            NetworkError::invalid(
                "/networkPolicyPlan/input/governedOrigins",
                "origin inventory could not be serialized",
            )
        })?;
        Digest::of_json(&value).map_err(|_| {
            NetworkError::invalid(
                "/networkPolicyPlan/input/governedOrigins",
                "origin inventory could not be canonicalized",
            )
        })
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GatewayPlan {
    pub gateway_id: NetworkId,
    pub resolver_id: NetworkId,
    pub provider: NetworkProvider,
    pub ownership: GatewayOwnership,
    pub health_endpoint_ref: NetworkId,
    pub resolver_health_endpoint_ref: NetworkId,
    pub policy_id: NetworkId,
    pub gateway_placement: PolicyServicePlanPlacement,
    pub resolver_placement: PolicyServicePlanPlacement,
    pub hostname_routing: HostnameRouting,
    pub direct_upstream_routing: DirectUpstreamRouting,
    pub generic_forward_proxy: bool,
    pub app_server_traffic_disposition: AppServerTrafficDisposition,
    pub tls_handling: TlsHandling,
    pub injects_trust_anchor: bool,
    pub inspects_tls_plaintext: bool,
    pub enforcement_placement: EnforcementPlacement,
    pub data_plane_failure_mode: DataPlaneFailureMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listener_binding: Option<super::KubernetesPolicyListenerBinding>,
}

impl GatewayPlan {
    pub fn local(
        policy_id: NetworkId,
        gateway_id: NetworkId,
        resolver_id: NetworkId,
        health_endpoint_ref: NetworkId,
        resolver_health_endpoint_ref: NetworkId,
    ) -> Self {
        Self {
            gateway_id,
            resolver_id,
            provider: NetworkProvider::Docker,
            ownership: GatewayOwnership::ControllerOwned,
            health_endpoint_ref,
            resolver_health_endpoint_ref,
            policy_id,
            gateway_placement: PolicyServicePlanPlacement::NativeHostProcess,
            resolver_placement: PolicyServicePlanPlacement::NativeHostProcess,
            hostname_routing: HostnameRouting::HostPolicyGatewayOnly,
            direct_upstream_routing: DirectUpstreamRouting::ExplicitIpOrCidrOnly,
            generic_forward_proxy: false,
            app_server_traffic_disposition: AppServerTrafficDisposition::NotRoutedOrPublished,
            tls_handling: TlsHandling::EndToEndPassThrough,
            injects_trust_anchor: false,
            inspects_tls_plaintext: false,
            enforcement_placement:
                EnforcementPlacement::PrimaryNetworkNamespaceKernelWorkloadInaccessible,
            data_plane_failure_mode: DataPlaneFailureMode::DenyOrNoConnectivity,
            listener_binding: None,
        }
    }

    pub fn validate(&self) -> Result<(), NetworkError> {
        let placement = match (self.provider, &self.listener_binding) {
            (NetworkProvider::Docker, None) => PolicyServicePlanPlacement::NativeHostProcess,
            (NetworkProvider::KubernetesHosting, Some(binding))
                if binding.policy_id == self.policy_id =>
            {
                binding.validate()?;
                PolicyServicePlanPlacement::DedicatedPolicyPod
            }
            _ => {
                return Err(NetworkError::invalid(
                    "/gatewayPlan",
                    "gateway provider and listener binding disagree",
                ));
            }
        };
        let exact = self.ownership == GatewayOwnership::ControllerOwned
            && self.gateway_placement == placement
            && self.resolver_placement == placement
            && !self.generic_forward_proxy
            && !self.injects_trust_anchor
            && !self.inspects_tls_plaintext
            && self.enforcement_placement
                == EnforcementPlacement::PrimaryNetworkNamespaceKernelWorkloadInaccessible;
        if exact {
            Ok(())
        } else {
            Err(NetworkError::new(
                NetworkErrorCode::TlsInterceptionUnsupported,
                "/gatewayPlan",
                "local gateway must be controller-owned pass-through infrastructure outside workload authority",
                true,
            ))
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PublicationPlan {
    pub policy_id: NetworkId,
    pub product_control_disposition: ProductControlDisposition,
    pub requests: Vec<RequestedPublication>,
}

impl PublicationPlan {
    pub fn new(
        policy_id: NetworkId,
        requests: Vec<RequestedPublication>,
    ) -> Result<Self, NetworkError> {
        let plan = Self {
            policy_id,
            product_control_disposition: ProductControlDisposition::PrivateNotContainerPublished,
            requests,
        };
        require_unique(&plan.requests, "/publicationPlan/requests")?;
        for request in &plan.requests {
            request.validate()?;
        }
        Ok(plan)
    }
}

pub(crate) fn require_unique<T: Ord + Clone>(
    values: &[T],
    field: &'static str,
) -> Result<(), NetworkError> {
    let unique: BTreeSet<_> = values.iter().cloned().collect();
    if unique.len() == values.len() {
        Ok(())
    } else {
        Err(NetworkError::invalid(field, "values must be unique"))
    }
}

fn require_unique_nonempty<T: Ord + Clone>(
    values: &[T],
    field: &'static str,
) -> Result<(), NetworkError> {
    if values.is_empty() {
        return Err(NetworkError::invalid(
            field,
            "at least one value is required",
        ));
    }
    require_unique(values, field)
}

fn require_unique_by<'a, T: Ord + ?Sized + 'a>(
    values: impl IntoIterator<Item = &'a T>,
    field: &'static str,
) -> Result<(), NetworkError> {
    let mut unique = BTreeSet::new();
    for value in values {
        if !unique.insert(value) {
            return Err(NetworkError::invalid(field, "identifiers must be unique"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        CidrNetwork, DnsName, IpAddress, NetworkId, RealizedPublication, RequestedPublication,
        Timestamp,
    };
    use serde_json::{Value, json};

    // TC-CON-NETWORK-CONTROL-001: schema and runtime must enforce the same
    // closed Desktop transport boundary before any publication is realized.
    #[test]
    fn desktop_ssh_publications_require_the_fixed_loopback_transport() {
        let schema = |definition: &str| {
            let canonical = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../spec/system/interfaces/network-control/schema.json");
            let mut schema: Value =
                serde_json::from_str(&std::fs::read_to_string(canonical).unwrap()).unwrap();
            schema.as_object_mut().unwrap().remove("oneOf");
            schema["$ref"] = json!(format!("#/$defs/{definition}"));
            jsonschema::validator_for(&schema).unwrap()
        };
        let request_schema = schema("RequestedPublication");
        let realized_schema = schema("RealizedPublication");
        let requested = RequestedPublication::codex_desktop_ssh().unwrap();
        let realized = RealizedPublication {
            publication_id: requested.publication_id.clone(),
            publication_class: requested.publication_class,
            service_id: requested.service_id.clone(),
            protocol: requested.protocol,
            environment_port: requested.environment_port,
            host_address: requested.requested_host_address.clone(),
            host_port: 49152,
            bind_scope: requested.bind_scope,
            provider_handle: NetworkId::new("owned-listener").unwrap(),
            ownership_id: NetworkId::new("owned-environment").unwrap(),
            observed_at: Timestamp::new("2026-10-09T12:00:00Z").unwrap(),
        };
        let request_value = serde_json::to_value(&requested).unwrap();
        let realized_value = serde_json::to_value(&realized).unwrap();
        assert!(request_schema.is_valid(&request_value));
        assert!(realized_schema.is_valid(&realized_value));
        realized.validate_against(&requested).unwrap();

        for (field, value) in [
            ("publicationId", json!("another-publication")),
            ("serviceId", json!("another-service")),
            ("protocol", json!("udp")),
            ("environmentPort", json!(2223)),
            (
                "requestedHostAddress",
                json!({"family":"ipv4", "address":"127.0.0.2"}),
            ),
            (
                "requestedHostAddress",
                json!({"family":"ipv6", "address":"::1"}),
            ),
            (
                "requestedHostAddress",
                json!({"family":"ipv4", "address":"0.0.0.0"}),
            ),
            ("requestedHostPort", json!(49152)),
            ("bindScope", json!("non-loopback")),
            ("publicAcknowledged", json!(true)),
        ] {
            let mut candidate = request_value.clone();
            candidate[field] = value.clone();
            assert!(!request_schema.is_valid(&candidate), "request {field}");
            let candidate: RequestedPublication = serde_json::from_value(candidate).unwrap();
            assert!(candidate.validate().is_err(), "request {field}");
            assert!(
                realized.validate_against(&candidate).is_err(),
                "request {field}"
            );
            if matches!(field, "requestedHostPort" | "publicAcknowledged") {
                continue;
            }
            let mut observation = realized_value.clone();
            let observed_field = if field == "requestedHostAddress" {
                "hostAddress"
            } else {
                field
            };
            observation[observed_field] = value;
            assert!(
                !realized_schema.is_valid(&observation),
                "realization {field}"
            );
            let observation: RealizedPublication = serde_json::from_value(observation).unwrap();
            assert!(
                observation.validate_against(&candidate).is_err(),
                "crossed {field}"
            );
        }

        // The dedicated Desktop boundary does not restrict declared services.
        let mut service = request_value;
        service["publicationId"] = json!("public-service");
        service["publicationClass"] = json!("user-declared-service");
        service["serviceId"] = json!("web-service");
        service["protocol"] = json!("udp");
        service["environmentPort"] = json!(8443);
        service["requestedHostPort"] = json!(8443);
        service["requestedHostAddress"] = json!({"family":"ipv4", "address":"192.0.2.1"});
        service["bindScope"] = json!("non-loopback");
        service["publicAcknowledged"] = json!(true);
        assert!(request_schema.is_valid(&service));
        serde_json::from_value::<RequestedPublication>(service)
            .unwrap()
            .validate()
            .unwrap();
    }

    #[test]
    fn address_and_cidr_validation_is_semantic() {
        let address = IpAddress::parse("ipv4", "192.0.2.0").unwrap();
        assert!(CidrNetwork::new(address, 24).is_ok());
        let host = IpAddress::parse("ipv4", "192.0.2.1").unwrap();
        assert!(CidrNetwork::new(host, 24).is_err());
        assert!(IpAddress::parse("ipv4", "2001:db8::1").is_err());
    }

    #[test]
    fn external_names_are_closed() {
        assert!(DnsName::new("api.openai.com").is_ok());
        assert!(DnsName::new("*.openai.com").is_err());
        assert!(DnsName::new("API.openai.com").is_err());
        assert!(NetworkId::new("route model").is_ok());
        assert!(NetworkId::new("bad\nroute").is_err());
    }
}
