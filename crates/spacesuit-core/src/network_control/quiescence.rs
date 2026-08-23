use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{GovernedOrigin, NetworkError, NetworkErrorCode, NetworkId, OriginClass, Timestamp};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum QuiesceReason {
    Unhealthy,
    Unverifiable,
    RealizationMismatch,
    NetworkNamespaceChanged,
    AdmissionBindingStale,
    HostPolicyServiceLost,
    ProductControlPublished,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct QuiesceRequest {
    pub request_id: NetworkId,
    pub policy_id: NetworkId,
    pub reason: QuiesceReason,
    pub origins: Vec<GovernedOrigin>,
    pub requested_at: Timestamp,
}

impl QuiesceRequest {
    pub fn validate(&self) -> Result<(), NetworkError> {
        if self.origins.is_empty() {
            return Err(unproven("quiesce request has no governed origins"));
        }
        let unique: BTreeMap<_, _> = self
            .origins
            .iter()
            .map(|origin| (&origin.origin_id, origin.class))
            .collect();
        if unique.len() != self.origins.len() {
            return Err(unproven("quiesce request repeats an origin identity"));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum QuiesceAction {
    Pause,
    Stop,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ProvenQuiesceState {
    Paused,
    Stopped,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum QuiesceProofKind {
    ProviderInspection,
    ProcessInspection,
    OrchestratorStatus,
    CgroupFreeze,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProvenOriginQuiesceObservation {
    pub origin_id: NetworkId,
    pub origin_class: OriginClass,
    pub requested_action: QuiesceAction,
    pub observed_state: ProvenQuiesceState,
    pub proof_kind: QuiesceProofKind,
    pub evidence_id: NetworkId,
    pub observed_at: Timestamp,
}

impl ProvenOriginQuiesceObservation {
    fn validate(&self) -> Result<(), NetworkError> {
        if self.requested_action == QuiesceAction::Stop
            && self.observed_state != ProvenQuiesceState::Stopped
        {
            Err(unproven("a stop request was not proven stopped"))
        } else {
            Ok(())
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum UnverifiedQuiesceState {
    Unverified,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UnverifiedOriginQuiesceObservation {
    pub origin_id: NetworkId,
    pub origin_class: OriginClass,
    pub requested_action: QuiesceAction,
    pub observed_state: UnverifiedQuiesceState,
    pub observed_at: Timestamp,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(untagged)]
pub enum OriginQuiesceProof {
    Proven(ProvenOriginQuiesceObservation),
    Unverified(UnverifiedOriginQuiesceObservation),
}

impl OriginQuiesceProof {
    fn identity(&self) -> (&NetworkId, OriginClass) {
        match self {
            Self::Proven(value) => (&value.origin_id, value.origin_class),
            Self::Unverified(value) => (&value.origin_id, value.origin_class),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum QuiesceState {
    Quiesced,
    Stopped,
    CriticalUncontained,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct QuiesceProof {
    pub request_id: NetworkId,
    pub state: QuiesceState,
    pub origin_proofs: Vec<OriginQuiesceProof>,
    pub completed_at: Timestamp,
}

impl QuiesceProof {
    pub fn from_observations(
        request: &QuiesceRequest,
        origin_proofs: Vec<OriginQuiesceProof>,
        completed_at: Timestamp,
    ) -> Result<Self, NetworkError> {
        request.validate()?;
        if completed_at.parsed() < request.requested_at.parsed() {
            return Err(unproven(
                "quiesce completion precedes the corresponding request",
            ));
        }
        validate_observations(request, &origin_proofs)?;
        let state = if origin_proofs
            .iter()
            .any(|proof| matches!(proof, OriginQuiesceProof::Unverified(_)))
        {
            QuiesceState::CriticalUncontained
        } else if origin_proofs.iter().all(|proof| {
            matches!(
                proof,
                OriginQuiesceProof::Proven(ProvenOriginQuiesceObservation {
                    observed_state: ProvenQuiesceState::Stopped,
                    ..
                })
            )
        }) {
            QuiesceState::Stopped
        } else {
            QuiesceState::Quiesced
        };
        Ok(Self {
            request_id: request.request_id.clone(),
            state,
            origin_proofs,
            completed_at,
        })
    }

    pub fn validate_for(&self, request: &QuiesceRequest) -> Result<(), NetworkError> {
        validate_observations(request, &self.origin_proofs)?;
        let rebuilt = Self::from_observations(
            request,
            self.origin_proofs.clone(),
            self.completed_at.clone(),
        )?;
        if self.request_id == request.request_id && self.state == rebuilt.state {
            Ok(())
        } else {
            Err(unproven(
                "quiesce aggregate contradicts its request or origin observations",
            ))
        }
    }

    #[must_use]
    pub fn is_contained(&self) -> bool {
        matches!(self.state, QuiesceState::Quiesced | QuiesceState::Stopped)
    }
}

fn validate_observations(
    request: &QuiesceRequest,
    proofs: &[OriginQuiesceProof],
) -> Result<(), NetworkError> {
    let expected: BTreeMap<_, _> = request
        .origins
        .iter()
        .map(|origin| (&origin.origin_id, origin.class))
        .collect();
    let mut observed = BTreeMap::new();
    for proof in proofs {
        let (id, class) = proof.identity();
        if expected.get(id) != Some(&class) || observed.insert(id, class).is_some() {
            return Err(unproven(
                "quiesce proof has an unknown, mismatched, or duplicate origin",
            ));
        }
        if let OriginQuiesceProof::Proven(value) = proof {
            value.validate()?;
        }
    }
    if proofs.is_empty() || observed.len() != expected.len() {
        return Err(unproven("quiesce proof omits a governed origin"));
    }
    Ok(())
}

fn unproven(message: &'static str) -> NetworkError {
    NetworkError::new(
        NetworkErrorCode::QuiesceUnproven,
        "/quiesceProof",
        message,
        true,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network_control::NetworkProvider;

    fn request() -> QuiesceRequest {
        QuiesceRequest {
            request_id: NetworkId::new("quiesce-1").unwrap(),
            policy_id: NetworkId::new("policy-1").unwrap(),
            reason: QuiesceReason::Unhealthy,
            origins: vec![GovernedOrigin {
                origin_id: NetworkId::new("primary").unwrap(),
                class: OriginClass::PrimaryRuntime,
                provider: NetworkProvider::Docker,
                ownership_id: NetworkId::new("owner").unwrap(),
                control_handle: NetworkId::new("container").unwrap(),
            }],
            requested_at: Timestamp::new("2026-08-22T10:00:00Z").unwrap(),
        }
    }

    #[test]
    fn aggregate_state_is_derived_from_external_observations() {
        let proof = QuiesceProof::from_observations(
            &request(),
            vec![OriginQuiesceProof::Proven(ProvenOriginQuiesceObservation {
                origin_id: NetworkId::new("primary").unwrap(),
                origin_class: OriginClass::PrimaryRuntime,
                requested_action: QuiesceAction::Pause,
                observed_state: ProvenQuiesceState::Paused,
                proof_kind: QuiesceProofKind::ProviderInspection,
                evidence_id: NetworkId::new("pause-evidence").unwrap(),
                observed_at: Timestamp::new("2026-08-22T10:00:01Z").unwrap(),
            })],
            Timestamp::new("2026-08-22T10:00:02Z").unwrap(),
        )
        .unwrap();
        assert_eq!(proof.state, QuiesceState::Quiesced);
        assert!(proof.is_contained());
    }

    #[test]
    fn unverified_origin_is_critical_and_cannot_be_hidden() {
        let proof = QuiesceProof::from_observations(
            &request(),
            vec![OriginQuiesceProof::Unverified(
                UnverifiedOriginQuiesceObservation {
                    origin_id: NetworkId::new("primary").unwrap(),
                    origin_class: OriginClass::PrimaryRuntime,
                    requested_action: QuiesceAction::Stop,
                    observed_state: UnverifiedQuiesceState::Unverified,
                    observed_at: Timestamp::new("2026-08-22T10:00:01Z").unwrap(),
                },
            )],
            Timestamp::new("2026-08-22T10:00:02Z").unwrap(),
        )
        .unwrap();
        assert_eq!(proof.state, QuiesceState::CriticalUncontained);
        assert!(!proof.is_contained());
    }
}
