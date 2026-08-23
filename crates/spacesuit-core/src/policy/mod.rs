//! Truthful policy evaluation and stale-authority transition gates.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::json;

use crate::configuration::{
    BackendCapabilityInput, CapabilityRealization, ConfigurationError, Digest, ErrorCode,
    ObservationConsistency, ObservationSupport, PlanDiff, PolicyReport, RealizedState,
    RequiredEvidence, ResolvedPlan, VerifiedState,
};

/// Build a policy report only after every cited observation is proven current,
/// exact, and bound to the same capability parameters as the immutable plan.
pub fn evaluate_policy(
    plan: &ResolvedPlan,
    generated_at: &str,
    provider_inputs: &[&BackendCapabilityInput],
    realizations: &[CapabilityRealization],
) -> Result<PolicyReport, ConfigurationError> {
    let mut observations = BTreeMap::new();
    for input in provider_inputs {
        input.validate_at(generated_at)?;
        for observation in &input.observations {
            if Digest::try_from(observation.observation_id.clone()).is_err() {
                return Err(ConfigurationError::new(
                    ErrorCode::ObservationInvalid,
                    "/policyReport/observationIds",
                    "policy observations must use digest identifiers",
                    true,
                ));
            }
            if observations
                .insert(observation.observation_id.as_str(), observation)
                .is_some()
            {
                return Err(ConfigurationError::new(
                    ErrorCode::ObservationInvalid,
                    "/policyReport/observationIds",
                    "an observation identifier appears in more than one provider snapshot",
                    true,
                ));
            }
        }
    }

    for realization in realizations {
        let capability = realization.capability();
        let cited = realization
            .observation_ids()
            .iter()
            .map(|id| {
                observations.get(id.as_str()).copied().ok_or_else(|| {
                    ConfigurationError::new(
                        ErrorCode::ObservationInvalid,
                        capability.as_str(),
                        "a realization cites an absent or expired provider observation",
                        true,
                    )
                })
            })
            .collect::<Result<Vec<_>, _>>()?;

        for observation in &cited {
            if observation.capability != capability.as_str()
                || observation.parameter_digest != *plan.capability_parameter_digest(capability)
            {
                return Err(ConfigurationError::new(
                    ErrorCode::ObservationInvalid,
                    capability.as_str(),
                    "realization evidence is bound to another capability or parameter set",
                    true,
                ));
            }
        }

        if realization.verified() == VerifiedState::Verified {
            if cited.iter().any(|observation| {
                observation.support != ObservationSupport::Supported
                    || observation.consistency != ObservationConsistency::Consistent
            }) {
                return Err(ConfigurationError::new(
                    ErrorCode::BackendUnsupported,
                    capability.as_str(),
                    "unsupported or inconsistent provider facts cannot produce verified authority",
                    false,
                ));
            }
            let expected = if plan.effectively_grants(capability) {
                RealizedState::Granted
            } else {
                RealizedState::Denied
            };
            if realization.realized() != expected {
                return Err(ConfigurationError::new(
                    ErrorCode::ObservationInvalid,
                    capability.as_str(),
                    "verified realization does not exactly match effective authority",
                    true,
                ));
            }
        }
        if realization.verified() == VerifiedState::NotApplicable
            && realization.realized() != RealizedState::NotApplicable
        {
            return Err(ConfigurationError::new(
                ErrorCode::ObservationInvalid,
                capability.as_str(),
                "not-applicable verification requires a not-applicable realization",
                true,
            ));
        }
    }

    plan.policy_report(generated_at, realizations)
}

/// Digested proof that one stale grant has been removed from realized state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StaleGrantProof {
    removal_id_digest: Digest,
    inspection_evidence_digest: Option<Digest>,
    negative_probe_evidence_digest: Option<Digest>,
}

impl StaleGrantProof {
    #[must_use]
    pub fn new(
        removal_id_digest: Digest,
        inspection_evidence_digest: Option<Digest>,
        negative_probe_evidence_digest: Option<Digest>,
    ) -> Self {
        Self {
            removal_id_digest,
            inspection_evidence_digest,
            negative_probe_evidence_digest,
        }
    }
}

/// Immutable authorization to proceed from one exact plan to another after
/// all stale authority has been proven absent.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransitionAuthorization {
    from_fingerprint: Digest,
    to_fingerprint: Digest,
    proof_set_digest: Digest,
}

impl TransitionAuthorization {
    #[must_use]
    pub fn from_fingerprint(&self) -> &Digest {
        &self.from_fingerprint
    }

    #[must_use]
    pub fn to_fingerprint(&self) -> &Digest {
        &self.to_fingerprint
    }

    #[must_use]
    pub fn proof_set_digest(&self) -> &Digest {
        &self.proof_set_digest
    }
}

/// Refuse a plan transition until every required stale-grant removal has the
/// exact inspection/probe evidence declared by the immutable plan diff.
pub fn authorize_transition(
    diff: &PlanDiff,
    proofs: &[StaleGrantProof],
) -> Result<TransitionAuthorization, ConfigurationError> {
    let required: BTreeMap<_, _> = diff
        .stale_grant_removals()
        .iter()
        .map(|removal| (removal.removal_id_digest(), removal))
        .collect();
    let mut supplied = BTreeMap::new();
    for proof in proofs {
        if supplied.insert(&proof.removal_id_digest, proof).is_some() {
            return Err(stale_grant_error(
                "a stale-grant proof was supplied more than once",
            ));
        }
        if !required.contains_key(&proof.removal_id_digest) {
            return Err(stale_grant_error(
                "a stale-grant proof does not belong to this exact plan transition",
            ));
        }
    }

    for (removal_id, removal) in &required {
        let Some(proof) = supplied.get(removal_id) else {
            return Err(stale_grant_error(
                "required stale authority has no removal proof",
            ));
        };
        let has_inspection = proof.inspection_evidence_digest.is_some();
        let has_probe = proof.negative_probe_evidence_digest.is_some();
        let complete = match removal.required_evidence() {
            RequiredEvidence::NotApplicable => true,
            RequiredEvidence::Inspection => has_inspection,
            RequiredEvidence::NegativeProbe => has_probe,
            RequiredEvidence::InspectionAndProbe => has_inspection && has_probe,
        };
        if !complete {
            return Err(stale_grant_error(
                "stale authority removal lacks its required inspection or negative probe",
            ));
        }
    }

    let mut proof_records = proofs
        .iter()
        .map(|proof| {
            json!({
                "removalIdDigest": &proof.removal_id_digest,
                "inspectionEvidenceDigest": &proof.inspection_evidence_digest,
                "negativeProbeEvidenceDigest": &proof.negative_probe_evidence_digest,
            })
        })
        .collect::<Vec<_>>();
    proof_records.sort_by_key(|record| record["removalIdDigest"].to_string());
    Ok(TransitionAuthorization {
        from_fingerprint: diff.from_fingerprint().clone(),
        to_fingerprint: diff.to_fingerprint().clone(),
        proof_set_digest: Digest::of_json(&json!(proof_records))?,
    })
}

fn stale_grant_error(message: &'static str) -> ConfigurationError {
    ConfigurationError::new(
        ErrorCode::StaleGrantUnresolved,
        "/planDiff/staleGrantRemovals",
        message,
        false,
    )
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use crate::{
        authority::{
            HostEngineAccess, ReferenceCapabilityFact, ReferenceMechanism,
            ReferenceProviderSnapshot,
        },
        configuration::{
            ConfigurationDocument, ObservationConsistency, ObservationSupport, ProviderKind,
            compile_test_plan,
        },
    };

    use super::*;

    fn fixture_source() -> String {
        fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/configuration/valid/minimal.yaml"),
        )
        .unwrap()
    }

    fn fixture() -> ConfigurationDocument {
        ConfigurationDocument::from_yaml_bytes(fixture_source().as_bytes()).unwrap()
    }

    #[test]
    fn policy_evaluation_rejects_cited_evidence_for_another_capability() {
        let configuration = fixture();
        let plan = compile_test_plan(&configuration);
        let fact = ReferenceCapabilityFact::new(
            &configuration,
            "capabilities.engines.host",
            ObservationSupport::Supported,
            ObservationConsistency::Consistent,
            ReferenceMechanism::DockerHostEngine(HostEngineAccess::Raw),
            Digest::of_text("inspection"),
        )
        .unwrap();
        let input = ReferenceProviderSnapshot::new(
            ProviderKind::Docker,
            "2026-08-22T00:00:00Z",
            "2026-08-22T01:00:00Z",
            vec![fact],
        )
        .unwrap()
        .into_backend_input()
        .unwrap();
        let realization = CapabilityRealization::new(
            plan.fingerprint().clone(),
            "capabilities.network.dns",
            RealizedState::Granted,
            VerifiedState::Verified,
            "2026-08-22T00:10:00Z",
            "2026-08-22T00:50:00Z",
            vec![input.observations[0].observation_id.clone()],
        )
        .unwrap();
        let error =
            evaluate_policy(&plan, "2026-08-22T00:30:00Z", &[&input], &[realization]).unwrap_err();
        assert_eq!(error.code, ErrorCode::ObservationInvalid);
    }

    #[test]
    fn verified_policy_requires_exact_current_provider_observation() {
        let configuration = fixture();
        let plan = compile_test_plan(&configuration);
        let fact = ReferenceCapabilityFact::new(
            &configuration,
            "capabilities.engines.host",
            ObservationSupport::Supported,
            ObservationConsistency::Consistent,
            ReferenceMechanism::DockerHostEngine(HostEngineAccess::Raw),
            Digest::of_text("inspection"),
        )
        .unwrap();
        let input = ReferenceProviderSnapshot::new(
            ProviderKind::Docker,
            "2026-08-22T00:00:00Z",
            "2026-08-22T01:00:00Z",
            vec![fact],
        )
        .unwrap()
        .into_backend_input()
        .unwrap();
        let realization = CapabilityRealization::new(
            plan.fingerprint().clone(),
            "capabilities.engines.host",
            RealizedState::Granted,
            VerifiedState::Verified,
            "2026-08-22T00:10:00Z",
            "2026-08-22T00:50:00Z",
            vec![input.observations[0].observation_id.clone()],
        )
        .unwrap();
        let report =
            evaluate_policy(&plan, "2026-08-22T00:30:00Z", &[&input], &[realization]).unwrap();
        assert!(!report.canonical_bytes().unwrap().is_empty());
    }

    #[test]
    fn transition_blocks_until_every_stale_grant_has_exact_removal_evidence() {
        let current = compile_test_plan(&fixture());
        let strict_source = fixture_source().replace("\r\n", "\n").replace(
            "      access: raw\n      endpoint:\n        kind: selected-backend",
            "      access: deny",
        );
        let strict = ConfigurationDocument::from_yaml_bytes(strict_source.as_bytes()).unwrap();
        let candidate = compile_test_plan(&strict);
        let diff = current.diff(&candidate).unwrap();
        let removal = diff
            .stale_grant_removals()
            .first()
            .expect("raw host authority must be removed");

        let missing = authorize_transition(&diff, &[]).unwrap_err();
        assert_eq!(missing.code, ErrorCode::StaleGrantUnresolved);

        let inspection_only = StaleGrantProof::new(
            removal.removal_id_digest().clone(),
            Some(Digest::of_text("inspection")),
            None,
        );
        assert!(authorize_transition(&diff, &[inspection_only]).is_err());

        let complete = diff
            .stale_grant_removals()
            .iter()
            .map(|removal| {
                let inspection = matches!(
                    removal.required_evidence(),
                    RequiredEvidence::Inspection | RequiredEvidence::InspectionAndProbe
                )
                .then(|| Digest::of_text("inspection"));
                let probe = matches!(
                    removal.required_evidence(),
                    RequiredEvidence::NegativeProbe | RequiredEvidence::InspectionAndProbe
                )
                .then(|| Digest::of_text("negative-probe"));
                StaleGrantProof::new(removal.removal_id_digest().clone(), inspection, probe)
            })
            .collect::<Vec<_>>();
        let authorization = authorize_transition(&diff, &complete).unwrap();
        assert_eq!(authorization.from_fingerprint(), current.fingerprint());
        assert_eq!(authorization.to_fingerprint(), candidate.fingerprint());
    }
}
