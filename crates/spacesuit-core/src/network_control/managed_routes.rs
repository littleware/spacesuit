use serde::{Deserialize, Serialize};

use super::{DnsName, NetworkError, NetworkId, require_unique};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ManagedRoutePurpose {
    CodexModel,
    CodexAuthentication,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ManagedRouteProtocol {
    TlsOverTcp,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DnsSniBinding {
    ExactDestinationResolvedAddressAndSni,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ManagedRoutingMode {
    HostPolicyGateway,
}

/// One exact endpoint used by the active Codex provider/authentication
/// configuration. The gateway preserves provider TLS end to end.
#[derive(Clone, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ManagedCodexRoute {
    pub route_id: NetworkId,
    pub purpose: ManagedRoutePurpose,
    pub destination_dns_name: DnsName,
    pub protocol: ManagedRouteProtocol,
    pub port: u16,
    pub sni_server_name: DnsName,
    pub dns_sni_binding: DnsSniBinding,
    pub routing_mode: ManagedRoutingMode,
}

impl ManagedCodexRoute {
    #[must_use]
    pub fn new(route_id: NetworkId, purpose: ManagedRoutePurpose, destination: DnsName) -> Self {
        Self::tls(route_id, purpose, destination, 443)
    }

    #[must_use]
    pub fn tls(
        route_id: NetworkId,
        purpose: ManagedRoutePurpose,
        destination: DnsName,
        port: u16,
    ) -> Self {
        Self {
            route_id,
            purpose,
            sni_server_name: destination.clone(),
            destination_dns_name: destination,
            protocol: ManagedRouteProtocol::TlsOverTcp,
            port,
            dns_sni_binding: DnsSniBinding::ExactDestinationResolvedAddressAndSni,
            routing_mode: ManagedRoutingMode::HostPolicyGateway,
        }
    }

    fn validate(&self) -> Result<(), NetworkError> {
        if self.port == 0 || self.destination_dns_name != self.sni_server_name {
            return Err(NetworkError::active_endpoint(
                "/codexEgress/routes",
                "active Codex routes require a valid TLS port and exact DNS/SNI binding",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum NoManagedEgressKind {
    None,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NoManagedCodexEgress {
    pub kind: NoManagedEgressKind,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ActiveEgressKind {
    ActiveEndpoints,
}

/// The exact model/authentication endpoints selected by the current Codex
/// configuration and opaque authentication discriminator.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ActiveCodexEgress {
    pub kind: ActiveEgressKind,
    pub routes: Vec<ManagedCodexRoute>,
}

impl ActiveCodexEgress {
    pub fn new(mut routes: Vec<ManagedCodexRoute>) -> Result<Self, NetworkError> {
        routes.sort();
        require_unique(&routes, "/codexEgress/routes")?;
        let model_count = routes
            .iter()
            .filter(|route| route.purpose == ManagedRoutePurpose::CodexModel)
            .count();
        let authentication_count = routes
            .iter()
            .filter(|route| route.purpose == ManagedRoutePurpose::CodexAuthentication)
            .count();
        if model_count != 1 || authentication_count > 1 {
            return Err(NetworkError::active_endpoint(
                "/codexEgress/routes",
                "active Codex egress requires one model route and at most one authentication route",
            ));
        }
        for route in &routes {
            route.validate()?;
        }
        Ok(Self {
            kind: ActiveEgressKind::ActiveEndpoints,
            routes,
        })
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(untagged)]
pub enum CodexEgressRequirement {
    None(NoManagedCodexEgress),
    Active(Box<ActiveCodexEgress>),
}

impl CodexEgressRequirement {
    #[must_use]
    pub const fn none() -> Self {
        Self::None(NoManagedCodexEgress {
            kind: NoManagedEgressKind::None,
        })
    }

    pub fn active(routes: Vec<ManagedCodexRoute>) -> Result<Self, NetworkError> {
        Ok(Self::Active(Box::new(ActiveCodexEgress::new(routes)?)))
    }

    #[must_use]
    pub fn routes(&self) -> &[ManagedCodexRoute] {
        match self {
            Self::None(_) => &[],
            Self::Active(value) => &value.routes,
        }
    }

    pub fn validate(&self) -> Result<(), NetworkError> {
        match self {
            Self::None(_) => Ok(()),
            Self::Active(value) => ActiveCodexEgress::new(value.routes.clone()).map(|_| ()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CodexEgressRequirement, ManagedCodexRoute, ManagedRoutePurpose};
    use crate::network_control::{DnsName, NetworkErrorCode, NetworkId};

    fn route(id: &str, purpose: ManagedRoutePurpose, host: &str) -> ManagedCodexRoute {
        ManagedCodexRoute::new(
            NetworkId::new(id).unwrap(),
            purpose,
            DnsName::new(host).unwrap(),
        )
    }

    #[test]
    fn active_routes_require_one_model_and_at_most_one_authentication_origin() {
        let routes = CodexEgressRequirement::active(vec![
            route("model", ManagedRoutePurpose::CodexModel, "chatgpt.com"),
            route(
                "authentication",
                ManagedRoutePurpose::CodexAuthentication,
                "auth.openai.com",
            ),
        ])
        .unwrap();
        assert_eq!(routes.routes().len(), 2);

        let error = CodexEgressRequirement::active(Vec::new()).unwrap_err();
        assert_eq!(error.code, NetworkErrorCode::ActiveEndpointInvalid);
    }

    #[test]
    fn active_routes_reject_duplicate_or_invalid_bindings() {
        let model = route("model", ManagedRoutePurpose::CodexModel, "api.openai.com");
        assert!(CodexEgressRequirement::active(vec![model.clone(), model]).is_err());

        let invalid = ManagedCodexRoute::tls(
            NetworkId::new("model").unwrap(),
            ManagedRoutePurpose::CodexModel,
            DnsName::new("api.openai.com").unwrap(),
            0,
        );
        assert!(CodexEgressRequirement::active(vec![invalid]).is_err());
    }
}
