use serde::Serialize;
use serde_json::json;

use crate::{
    configuration::{Digest, ProviderKind},
    network_control::{GovernedOrigin, OriginQuiesceProof, ProvenQuiesceState, QuiesceProofKind},
};

use super::{
    AdmissionObservation, AdmissionSnapshot, HostControlError, Id,
    NetworkNamespaceAdmissionBinding, ObservationLoss,
};

/// Public metadata derived from the owning admission record. Only the
/// constructor can assemble a phase, its gates, and the corresponding proofs.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnforcementState {
    state: Phase,
    plan_fingerprint: Digest,
    observed_at: String,
    gates: AdmissionGates,
    origins: Vec<OriginObservation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    current_denial_proof: Option<CurrentDenialProof>,
    #[serde(skip_serializing_if = "Option::is_none")]
    recovery_verification: Option<RecoveryVerification>,
    #[serde(skip_serializing_if = "Option::is_none")]
    critical_reason: Option<CriticalReason>,
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    continuation: Option<Continuation>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Phase {
    Healthy,
    Degraded,
    Quiescing,
    CriticalUncontained,
    Quiesced,
    RecoveryVerification,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
struct AdmissionGates {
    starts: Gate,
    attachments: Gate,
    credentials: Gate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Gate {
    Open,
    Closed,
    SameAdmittedBoot,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum CriticalReason {
    TrafficCutoffUnverified,
    OriginHaltUnverified,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Continuation {
    provider: ProviderKind,
    environment_id: Id,
    cause: ObservationLoss,
    continuation_basis: &'static str,
    last_verified_admission: NetworkNamespaceAdmissionBinding,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(
    tag = "state",
    rename_all = "lowercase",
    rename_all_fields = "camelCase"
)]
enum OriginObservation {
    Running {
        origin_id: Id,
        proof: EnforcementProof,
    },
    Paused {
        origin_id: Id,
        proof: EnforcementProof,
    },
    Stopped {
        origin_id: Id,
        proof: EnforcementProof,
    },
    Unverified {
        origin_id: Id,
    },
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct EnforcementProof {
    kind: &'static str,
    evidence_id: Id,
    facts_digest: Digest,
    observed_at: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct CurrentDenialProof {
    plan_binding: &'static str,
    proof: EnforcementProof,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct VerificationCheck {
    kind: &'static str,
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    evidence_id: Option<Id>,
    #[serde(skip_serializing_if = "Option::is_none")]
    facts_digest: Option<Digest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    observed_at: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct RecoveryVerification {
    verification_id: Id,
    plan_binding: &'static str,
    unchanged_plan: bool,
    stabilized_health: VerificationCheck,
    realized_state_inspection: VerificationCheck,
    verdict: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    completed_at: Option<String>,
}

impl EnforcementState {
    // IFC-HOST-CONTROL-OPERATIONS-001 INV-7: a historical admission never
    // becomes current denial proof merely because a status reader is alive.
    pub fn from_admission(
        snapshot: &AdmissionSnapshot,
        provider: ProviderKind,
        environment_id: &Id,
        governed_origins: &[GovernedOrigin],
    ) -> Result<Option<Self>, HostControlError> {
        if snapshot.observation == AdmissionObservation::Stopped {
            return Ok(None);
        }
        if governed_origins.is_empty() {
            return Err(HostControlError::invalid(
                "enforcement has no governed origins",
            ));
        }
        let mut value = Self {
            state: Phase::Quiescing,
            plan_fingerprint: snapshot.context.plan_fingerprint.clone(),
            observed_at: snapshot.observed_at.clone(),
            gates: AdmissionGates {
                starts: Gate::Closed,
                attachments: Gate::Closed,
                credentials: Gate::Closed,
            },
            origins: governed_origins
                .iter()
                .map(|origin| {
                    Ok(OriginObservation::Unverified {
                        origin_id: Id::new(origin.origin_id.as_str())?,
                    })
                })
                .collect::<Result<_, HostControlError>>()?,
            current_denial_proof: None,
            recovery_verification: None,
            critical_reason: None,
            continuation: None,
        };
        match snapshot.observation {
            AdmissionObservation::Healthy => {
                value.state = Phase::Healthy;
                value.observed_at.clone_from(&snapshot.verified_at);
                value.gates = AdmissionGates {
                    starts: Gate::Open,
                    attachments: Gate::Open,
                    credentials: Gate::Open,
                };
                value.origins = governed_origins
                    .iter()
                    .map(|origin| {
                        Ok(OriginObservation::Running {
                            origin_id: Id::new(origin.origin_id.as_str())?,
                            proof: evidence(
                                "provider-inspection",
                                &json!({"origin": origin, "admission": snapshot.context}),
                                &snapshot.verified_at,
                            )?,
                        })
                    })
                    .collect::<Result<_, HostControlError>>()?;
                let proof = evidence(
                    "provider-inspection",
                    &snapshot.context,
                    &snapshot.verified_at,
                )?;
                value.current_denial_proof = Some(CurrentDenialProof {
                    plan_binding: "enforcement-state.planFingerprint",
                    proof: proof.clone(),
                });
                let check = |kind| VerificationCheck {
                    kind,
                    status: "passed",
                    evidence_id: Some(proof.evidence_id.clone()),
                    facts_digest: Some(proof.facts_digest.clone()),
                    observed_at: Some(proof.observed_at.clone()),
                };
                value.recovery_verification = Some(RecoveryVerification {
                    verification_id: proof.evidence_id.clone(),
                    plan_binding: "enforcement-state.planFingerprint",
                    unchanged_plan: true,
                    stabilized_health: check("stabilized-health"),
                    realized_state_inspection: check("realized-state-inspection"),
                    verdict: "passed",
                    completed_at: Some(snapshot.verified_at.clone()),
                });
            }
            AdmissionObservation::Degraded(cause) => {
                value.state = Phase::Degraded;
                value.gates.attachments = Gate::SameAdmittedBoot;
                value.continuation = Some(Continuation {
                    provider,
                    environment_id: environment_id.clone(),
                    cause,
                    continuation_basis: "previously-admitted-kernel-policy",
                    last_verified_admission: snapshot.binding.clone(),
                });
            }
            AdmissionObservation::Revoked => {
                if let Some(quiescence) = &snapshot.quiescence {
                    quiescence
                        .proof
                        .validate_for(&quiescence.request)
                        .map_err(|_| {
                            HostControlError::invalid("enforcement halt proof is invalid")
                        })?;
                    let mut expected = governed_origins.to_vec();
                    let mut actual = quiescence.request.origins.clone();
                    expected.sort();
                    actual.sort();
                    if actual != expected {
                        return Err(HostControlError::invalid(
                            "enforcement halt proof covers different origins",
                        ));
                    }
                    value.origins = quiescence
                        .proof
                        .origin_proofs
                        .iter()
                        .map(|origin| {
                            Ok(match origin {
                                OriginQuiesceProof::Proven(observed) => {
                                    let proof = evidence(
                                        match observed.proof_kind {
                                            QuiesceProofKind::ProviderInspection => {
                                                "provider-inspection"
                                            }
                                            QuiesceProofKind::ProcessInspection
                                            | QuiesceProofKind::CgroupFreeze => match observed
                                                .observed_state
                                            {
                                                ProvenQuiesceState::Paused => "process-suspension",
                                                ProvenQuiesceState::Stopped => "compute-stop",
                                            },
                                        },
                                        observed,
                                        observed.observed_at.as_str(),
                                    )?;
                                    let origin_id = Id::new(observed.origin_id.as_str())?;
                                    match observed.observed_state {
                                        ProvenQuiesceState::Paused => {
                                            OriginObservation::Paused { origin_id, proof }
                                        }
                                        ProvenQuiesceState::Stopped => {
                                            OriginObservation::Stopped { origin_id, proof }
                                        }
                                    }
                                }
                                OriginQuiesceProof::Unverified(observed) => {
                                    OriginObservation::Unverified {
                                        origin_id: Id::new(observed.origin_id.as_str())?,
                                    }
                                }
                            })
                        })
                        .collect::<Result<_, HostControlError>>()?;
                    value.observed_at = quiescence.proof.completed_at.as_str().to_owned();
                    value.critical_reason = if quiescence.cutoff_program_digest.is_none() {
                        Some(CriticalReason::TrafficCutoffUnverified)
                    } else if !quiescence.proof.is_contained() {
                        Some(CriticalReason::OriginHaltUnverified)
                    } else {
                        None
                    };
                    value.state = if value.critical_reason.is_some() {
                        Phase::CriticalUncontained
                    } else {
                        Phase::Quiesced
                    };
                }
            }
            AdmissionObservation::Stopped => unreachable!("stopped admission was handled above"),
        }
        Ok(Some(value))
    }

    /// Start verification from a proven halt under the unchanged plan. The
    /// checks remain pending until the normal admission path supplies proof.
    pub fn begin_recovery(
        mut self,
        plan: &Digest,
        observed_at: &str,
    ) -> Result<Self, HostControlError> {
        if self.state != Phase::Quiesced || &self.plan_fingerprint != plan {
            return Err(HostControlError::invalid(
                "recovery requires verified cutoff, complete halt and an unchanged plan",
            ));
        }
        let verification_id = evidence("provider-inspection", &self, observed_at)?.evidence_id;
        let pending = |kind| VerificationCheck {
            kind,
            status: "pending",
            evidence_id: None,
            facts_digest: None,
            observed_at: None,
        };
        self.state = Phase::RecoveryVerification;
        self.observed_at = observed_at.to_owned();
        self.recovery_verification = Some(RecoveryVerification {
            verification_id,
            plan_binding: "enforcement-state.planFingerprint",
            unchanged_plan: true,
            stabilized_health: pending("stabilized-health"),
            realized_state_inspection: pending("realized-state-inspection"),
            verdict: "in-progress",
            completed_at: None,
        });
        Ok(self)
    }

    #[must_use]
    pub fn summary(&self) -> &'static str {
        match self.state {
            Phase::Healthy => "network enforcement healthy",
            Phase::Degraded => {
                "network observation degraded: admitted work may continue; new starts and credentials are blocked"
            }
            Phase::Quiescing => {
                "network protection drift: traffic cutoff and compute shutdown are in progress"
            }
            Phase::Quiesced => {
                "network protection drift contained: traffic cutoff and compute halt verified"
            }
            Phase::RecoveryVerification => {
                "network recovery verification: admission remains closed while health and installed rules are checked"
            }
            Phase::CriticalUncontained => match self.critical_reason {
                Some(CriticalReason::TrafficCutoffUnverified)
                    if self.origins.iter().all(|origin| {
                        matches!(
                            origin,
                            OriginObservation::Paused { .. } | OriginObservation::Stopped { .. }
                        )
                    }) =>
                {
                    "network shutdown verification incomplete: compute is halted; traffic cutoff is unverified"
                }
                Some(CriticalReason::TrafficCutoffUnverified) => {
                    "network shutdown verification incomplete: traffic cutoff and complete compute halt are unverified"
                }
                _ => {
                    "network shutdown verification incomplete: traffic cutoff is verified; complete compute halt is unverified"
                }
            },
        }
    }
}

fn evidence(
    kind: &'static str,
    facts: &impl Serialize,
    observed_at: &str,
) -> Result<EnforcementProof, HostControlError> {
    let facts_digest = Digest::of_json(&json!({"facts": facts, "observedAt": observed_at}))
        .map_err(|_| HostControlError::invalid("enforcement observation could not be encoded"))?;
    Ok(EnforcementProof {
        kind,
        evidence_id: Id::new(format!("enforcement:{}", &facts_digest.as_str()[7..]))?,
        facts_digest,
        observed_at: observed_at.to_owned(),
    })
}
