use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::configuration::Digest;

use super::{
    DnsName, ExactRelease, NetworkError, NetworkId, Timestamp, canary_failed, require_unique,
};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CodexArchitecture {
    Amd64,
    Arm64,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum WindowsNativePlatform {
    #[serde(alias = "windows-11")]
    Windows,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MacosNativePlatform {
    Macos,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum EnvironmentPlatform {
    Linux,
}

#[derive(Clone, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WindowsCodexPairKey {
    pub release: ExactRelease,
    pub native_platform: WindowsNativePlatform,
    pub environment_platform: EnvironmentPlatform,
    pub architecture: WindowsArchitecture,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum WindowsArchitecture {
    Amd64,
}

#[derive(Clone, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MacosCodexPairKey {
    pub release: ExactRelease,
    pub native_platform: MacosNativePlatform,
    pub environment_platform: EnvironmentPlatform,
    pub architecture: CodexArchitecture,
}

#[derive(Clone, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(untagged)]
pub enum CodexPairKey {
    Windows(WindowsCodexPairKey),
    Macos(MacosCodexPairKey),
}

impl CodexPairKey {
    #[must_use]
    pub fn windows(release: ExactRelease) -> Self {
        Self::Windows(WindowsCodexPairKey {
            release,
            native_platform: WindowsNativePlatform::Windows,
            environment_platform: EnvironmentPlatform::Linux,
            architecture: WindowsArchitecture::Amd64,
        })
    }

    #[must_use]
    pub fn macos(release: ExactRelease, architecture: CodexArchitecture) -> Self {
        Self::Macos(MacosCodexPairKey {
            release,
            native_platform: MacosNativePlatform::Macos,
            environment_platform: EnvironmentPlatform::Linux,
            architecture,
        })
    }
}

#[derive(Clone, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExactCodexPairBinding {
    pub pair_key: CodexPairKey,
    pub pair_digest: Digest,
}

impl ExactCodexPairBinding {
    pub fn bind(
        pair_key: CodexPairKey,
        native_client_digest: &Digest,
        linux_runtime_digest: &Digest,
    ) -> Result<Self, NetworkError> {
        let pair_digest = Digest::of_json(&json!({
            "pairKey": &pair_key,
            "nativeClientDigest": native_client_digest,
            "linuxRuntimeDigest": linux_runtime_digest,
        }))
        .map_err(|_| {
            NetworkError::route_set(
                "/selectedCodexPair",
                "Codex pair binding could not be canonicalized",
            )
        })?;
        Ok(Self {
            pair_key,
            pair_digest,
        })
    }
}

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
    pub fn new(route_id: NetworkId, purpose: ManagedRoutePurpose, destination: DnsName) -> Self {
        Self {
            route_id,
            purpose,
            sni_server_name: destination.clone(),
            destination_dns_name: destination,
            protocol: ManagedRouteProtocol::TlsOverTcp,
            port: 443,
            dns_sni_binding: DnsSniBinding::ExactDestinationResolvedAddressAndSni,
            routing_mode: ManagedRoutingMode::HostPolicyGateway,
        }
    }

    fn validate(&self) -> Result<(), NetworkError> {
        if self.port != 443 || self.destination_dns_name != self.sni_server_name {
            return Err(NetworkError::route_set(
                "/manifest/routes",
                "managed route must preserve exact DNS/SNI binding on TLS port 443",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum ManagedRouteContractVersion {
    #[serde(rename = "1.0.0")]
    V1,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ManagedRouteSetManifest {
    pub contract_version: ManagedRouteContractVersion,
    pub manifest_id: NetworkId,
    pub manifest_version: ExactRelease,
    pub payload_digest: Digest,
    pub release_evidence_id: NetworkId,
    pub compatible_codex_pairs: Vec<ExactCodexPairBinding>,
    pub routes: Vec<ManagedCodexRoute>,
    pub issued_at: Timestamp,
}

impl ManagedRouteSetManifest {
    pub fn new(
        manifest_id: NetworkId,
        manifest_version: ExactRelease,
        release_evidence_id: NetworkId,
        mut compatible_codex_pairs: Vec<ExactCodexPairBinding>,
        mut routes: Vec<ManagedCodexRoute>,
        issued_at: Timestamp,
    ) -> Result<Self, NetworkError> {
        compatible_codex_pairs.sort();
        routes.sort();
        let payload_digest = manifest_payload_digest(
            &manifest_id,
            &manifest_version,
            &release_evidence_id,
            &compatible_codex_pairs,
            &routes,
            &issued_at,
        )?;
        let manifest = Self {
            contract_version: ManagedRouteContractVersion::V1,
            manifest_id,
            manifest_version,
            payload_digest,
            release_evidence_id,
            compatible_codex_pairs,
            routes,
            issued_at,
        };
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn from_json(value: serde_json::Value) -> Result<Self, NetworkError> {
        let manifest: Self = serde_json::from_value(value).map_err(|_| {
            NetworkError::route_set(
                "/manifest",
                "managed route-set does not match its closed contract",
            )
        })?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn validate(&self) -> Result<(), NetworkError> {
        if self.compatible_codex_pairs.is_empty() {
            return Err(NetworkError::route_set(
                "/manifest/compatibleCodexPairs",
                "manifest requires at least one exact Codex pair",
            ));
        }
        require_unique(
            &self.compatible_codex_pairs,
            "/manifest/compatibleCodexPairs",
        )?;
        require_unique(&self.routes, "/manifest/routes")?;
        let purposes: BTreeSet<_> = self.routes.iter().map(|route| route.purpose).collect();
        if self.routes.len() != 2
            || purposes
                != BTreeSet::from([
                    ManagedRoutePurpose::CodexModel,
                    ManagedRoutePurpose::CodexAuthentication,
                ])
        {
            return Err(NetworkError::route_set(
                "/manifest/routes",
                "manifest requires exactly one model and one authentication route",
            ));
        }
        for route in &self.routes {
            route.validate()?;
        }
        let expected = manifest_payload_digest(
            &self.manifest_id,
            &self.manifest_version,
            &self.release_evidence_id,
            &self.compatible_codex_pairs,
            &self.routes,
            &self.issued_at,
        )?;
        if self.payload_digest != expected {
            return Err(NetworkError::route_set(
                "/manifest/payloadDigest",
                "managed route-set payload digest is stale or invalid",
            ));
        }
        Ok(())
    }

    #[must_use]
    pub fn contains_pair(&self, pair: &ExactCodexPairBinding) -> bool {
        self.compatible_codex_pairs.contains(pair)
    }

    #[must_use]
    pub fn payload_digest(&self) -> &Digest {
        &self.payload_digest
    }
}

fn manifest_payload_digest(
    manifest_id: &NetworkId,
    manifest_version: &ExactRelease,
    release_evidence_id: &NetworkId,
    compatible_codex_pairs: &[ExactCodexPairBinding],
    routes: &[ManagedCodexRoute],
    issued_at: &Timestamp,
) -> Result<Digest, NetworkError> {
    Digest::of_json(&json!({
        "contractVersion": ManagedRouteContractVersion::V1,
        "manifestId": manifest_id,
        "manifestVersion": manifest_version,
        "releaseEvidenceId": release_evidence_id,
        "compatibleCodexPairs": compatible_codex_pairs,
        "routes": routes,
        "issuedAt": issued_at,
    }))
    .map_err(|_| {
        NetworkError::route_set(
            "/manifest/payloadDigest",
            "managed route-set payload could not be canonicalized",
        )
    })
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
pub enum ManagedEgressKind {
    ManagedRouteSet,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ManagedCodexEgress {
    pub kind: ManagedEgressKind,
    pub selected_codex_pair: ExactCodexPairBinding,
    pub manifest: ManagedRouteSetManifest,
}

impl ManagedCodexEgress {
    pub fn new(
        selected_codex_pair: ExactCodexPairBinding,
        manifest: ManagedRouteSetManifest,
    ) -> Result<Self, NetworkError> {
        manifest.validate()?;
        if !manifest.contains_pair(&selected_codex_pair) {
            return Err(NetworkError::route_set(
                "/selectedCodexPair",
                "selected exact Codex pair is absent from the managed route-set",
            ));
        }
        Ok(Self {
            kind: ManagedEgressKind::ManagedRouteSet,
            selected_codex_pair,
            manifest,
        })
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(untagged)]
pub enum CodexEgressRequirement {
    None(NoManagedCodexEgress),
    Managed(Box<ManagedCodexEgress>),
}

impl CodexEgressRequirement {
    #[must_use]
    pub const fn none() -> Self {
        Self::None(NoManagedCodexEgress {
            kind: NoManagedEgressKind::None,
        })
    }

    pub fn managed(
        pair: ExactCodexPairBinding,
        manifest: ManagedRouteSetManifest,
    ) -> Result<Self, NetworkError> {
        Ok(Self::Managed(Box::new(ManagedCodexEgress::new(
            pair, manifest,
        )?)))
    }

    #[must_use]
    pub fn managed_value(&self) -> Option<&ManagedCodexEgress> {
        match self {
            Self::None(_) => None,
            Self::Managed(value) => Some(value),
        }
    }

    pub fn validate(&self) -> Result<(), NetworkError> {
        match self {
            Self::None(_) => Ok(()),
            Self::Managed(value) => {
                value.manifest.validate()?;
                if value.manifest.contains_pair(&value.selected_codex_pair) {
                    Ok(())
                } else {
                    Err(NetworkError::route_set(
                        "/selectedCodexPair",
                        "selected exact Codex pair is absent from the managed route-set",
                    ))
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CanaryResult {
    Passed,
    Failed,
    Unverifiable,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PinnedReleaseCanary {
    pub codex_pair: ExactCodexPairBinding,
    pub model_route: CanaryResult,
    pub authentication_route: CanaryResult,
    pub tls_end_to_end: bool,
    pub evidence_id: NetworkId,
    pub observed_at: Timestamp,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum GeneralEgressExpectation {
    Deny,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum GeneralEgressObservation {
    Denied,
    Allowed,
    Unverifiable,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GeneralEgressCanary {
    pub expected: GeneralEgressExpectation,
    pub observed: GeneralEgressObservation,
    pub evidence_id: NetworkId,
    pub observed_at: Timestamp,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum LatestCanaryOutcome {
    Compatible,
    RouteSetUpdateRequired,
    Unsupported,
    Unverifiable,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum UpdateDisposition {
    NoChange,
    CandidateManifestRequired,
    CandidateUnderValidation,
    Blocked,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LatestUpstreamCanary {
    pub codex_pair: ExactCodexPairBinding,
    pub model_route: CanaryResult,
    pub authentication_route: CanaryResult,
    pub tls_end_to_end: bool,
    pub negative_general_egress: GeneralEgressCanary,
    pub outcome: LatestCanaryOutcome,
    pub update_disposition: UpdateDisposition,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub candidate_manifest_digest: Option<Digest>,
    pub evidence_id: NetworkId,
    pub observed_at: Timestamp,
}

impl LatestUpstreamCanary {
    pub fn validate(&self) -> Result<(), NetworkError> {
        let exact = match self.outcome {
            LatestCanaryOutcome::Compatible => {
                self.model_route == CanaryResult::Passed
                    && self.authentication_route == CanaryResult::Passed
                    && self.tls_end_to_end
                    && self.negative_general_egress.observed == GeneralEgressObservation::Denied
                    && self.update_disposition == UpdateDisposition::NoChange
                    && self.candidate_manifest_digest.is_none()
            }
            LatestCanaryOutcome::RouteSetUpdateRequired => {
                matches!(
                    self.update_disposition,
                    UpdateDisposition::CandidateManifestRequired
                        | UpdateDisposition::CandidateUnderValidation
                ) && (self.update_disposition != UpdateDisposition::CandidateUnderValidation
                    || self.candidate_manifest_digest.is_some())
            }
            LatestCanaryOutcome::Unsupported | LatestCanaryOutcome::Unverifiable => {
                self.update_disposition == UpdateDisposition::Blocked
                    && self.candidate_manifest_digest.is_none()
            }
        };
        if exact {
            Ok(())
        } else {
            Err(canary_failed(
                "/latestUpstream",
                "latest-upstream outcome and inactive update disposition disagree",
            ))
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RuntimeAdmission {
    Allowed,
    Blocked,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ManagedRouteSetCanaryReport {
    pub report_id: NetworkId,
    pub policy_id: NetworkId,
    pub plan_fingerprint: Digest,
    pub manifest_id: NetworkId,
    pub manifest_version: ExactRelease,
    pub manifest_digest: Digest,
    pub pinned_release: PinnedReleaseCanary,
    pub negative_general_egress: GeneralEgressCanary,
    pub latest_upstream: LatestUpstreamCanary,
    pub runtime_admission: RuntimeAdmission,
    pub completed_at: Timestamp,
}

impl ManagedRouteSetCanaryReport {
    pub fn validate_for(
        &self,
        policy_id: &NetworkId,
        plan_fingerprint: &Digest,
        managed: &ManagedCodexEgress,
    ) -> Result<(), NetworkError> {
        self.latest_upstream.validate()?;
        let identities_match = &self.policy_id == policy_id
            && &self.plan_fingerprint == plan_fingerprint
            && self.manifest_id == managed.manifest.manifest_id
            && self.manifest_version == managed.manifest.manifest_version
            && self.manifest_digest == managed.manifest.payload_digest
            && self.pinned_release.codex_pair == managed.selected_codex_pair;
        let gates_pass = self.pinned_release.model_route == CanaryResult::Passed
            && self.pinned_release.authentication_route == CanaryResult::Passed
            && self.pinned_release.tls_end_to_end
            && self.negative_general_egress.observed == GeneralEgressObservation::Denied;
        if !identities_match || (self.runtime_admission == RuntimeAdmission::Allowed && !gates_pass)
        {
            return Err(canary_failed(
                "/managedRouteSetCanaryReport",
                "canary report is stale, mismatched, or would admit failed routes",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::configuration::Digest;

    use super::{
        CodexEgressRequirement, CodexPairKey, ExactCodexPairBinding, ManagedCodexRoute,
        ManagedRoutePurpose, ManagedRouteSetManifest,
    };
    use crate::network_control::{DnsName, ExactRelease, NetworkId, Timestamp};

    fn pair() -> ExactCodexPairBinding {
        ExactCodexPairBinding::bind(
            CodexPairKey::windows(ExactRelease::new("1.2.3").unwrap()),
            &Digest::of_text("native"),
            &Digest::of_text("linux"),
        )
        .unwrap()
    }

    fn manifest() -> ManagedRouteSetManifest {
        ManagedRouteSetManifest::new(
            NetworkId::new("manifest-1").unwrap(),
            ExactRelease::new("1.0.0").unwrap(),
            NetworkId::new("release-evidence-1").unwrap(),
            vec![pair()],
            vec![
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
            ],
            Timestamp::new("2026-08-22T10:00:00Z").unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn exact_pair_and_both_route_purposes_are_mandatory() {
        assert!(CodexEgressRequirement::managed(pair(), manifest()).is_ok());
        let wrong = ExactCodexPairBinding::bind(
            CodexPairKey::windows(ExactRelease::new("1.2.4").unwrap()),
            &Digest::of_text("native"),
            &Digest::of_text("linux"),
        )
        .unwrap();
        assert!(CodexEgressRequirement::managed(wrong, manifest()).is_err());
    }

    #[test]
    fn manifest_integrity_is_checked_on_input() {
        let mut value = serde_json::to_value(manifest()).unwrap();
        value["routes"][0]["destinationDnsName"] = "other.example.test".into();
        assert!(ManagedRouteSetManifest::from_json(value).is_err());
    }
}
