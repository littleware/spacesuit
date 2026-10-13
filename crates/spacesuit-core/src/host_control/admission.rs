use std::{
    collections::BTreeSet,
    str::FromStr,
    sync::{Arc, Mutex},
};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::{
    configuration::Digest,
    network_control::{QuiesceProof, QuiesceRequest},
};

use super::{
    ErrorCategory, HostControlError, HostControlErrorCode, Id, Journal, JournalEvent, JournalRecord,
};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum InstallerDisposition {
    HelperExitedAndRemoved,
    ProviderTransactionClosed,
    NamespaceProgramInstalled,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum AdmissionDisposition {
    Open,
    Closed,
    Revoked,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum AdmissionGateState {
    Closed,
    Open,
    Revoked,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkloadNetworkAuthority {
    pub net_admin: bool,
    pub net_raw: bool,
    pub bpf: bool,
    pub sys_admin: bool,
    pub host_namespace: bool,
    pub unmediated_devices: bool,
    pub raw_host_engine_endpoint: bool,
}

impl WorkloadNetworkAuthority {
    #[must_use]
    pub fn is_restricted(&self) -> bool {
        !self.net_admin
            && !self.net_raw
            && !self.bpf
            && !self.sys_admin
            && !self.host_namespace
            && !self.unmediated_devices
            && !self.raw_host_engine_endpoint
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NetworkNamespaceAdmissionBinding {
    pub binding_id: Id,
    pub network_namespace_identity_digest: Digest,
    pub admission_nonce_digest: Digest,
    pub supervisor_identity_digest: Digest,
    pub topology_digest: Digest,
    pub kernel_program_digest: Digest,
    pub gateway_identity_digest: Digest,
    pub resolver_identity_digest: Digest,
    pub installer_receipt_id: Id,
    pub installer_disposition: InstallerDisposition,
    pub workload_authority: WorkloadNetworkAuthority,
    pub gate_state: AdmissionGateState,
    pub bound_at: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NetworkAdmissionDecision {
    pub decision_id: Id,
    pub receipt_id: Id,
    pub binding_id: Id,
    pub network_namespace_identity_digest: Digest,
    pub admission_nonce_digest: Digest,
    pub verification_id: Option<Id>,
    pub disposition: AdmissionDisposition,
    pub namespace_change_disposition: NamespaceChangeDisposition,
    pub decided_at: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum NamespaceChangeDisposition {
    #[serde(rename = "revoke-regate-reinstall-reverify")]
    RevokeRegateReinstallReverify,
}

/// Fresh provider observations that are not carried inside the network
/// binding itself but are required by the host-control admission invariant.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CurrentAdmissionContext {
    pub plan_fingerprint: Digest,
    pub primary_container_identity_digest: Digest,
    pub network_receipt_id: Id,
    pub installer_receipt_id: Id,
    pub verification_id: Id,
    pub network_namespace_identity_digest: Digest,
    pub admission_nonce_digest: Digest,
    pub supervisor_identity_digest: Digest,
    pub topology_digest: Digest,
    pub kernel_program_digest: Digest,
    pub gateway_identity_digest: Digest,
    pub resolver_identity_digest: Digest,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdmissionEvidence {
    pub plan_fingerprint: Digest,
    pub primary_container_identity_digest: Digest,
    pub binding: NetworkNamespaceAdmissionBinding,
    pub decision: NetworkAdmissionDecision,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WorkloadGate {
    ProjectEntrypoint,
    Hook,
    AttachOrExec,
    Credentials,
    Projections,
    Authority,
    Codex,
    Radio,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ObservationLoss {
    ControllerUnavailable,
    ApiUnavailable,
    EngineUnavailable,
    PolicyServicesUnavailable,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(
    tag = "state",
    content = "cause",
    rename_all = "kebab-case",
    deny_unknown_fields
)]
pub enum AdmissionObservation {
    Healthy,
    Degraded(ObservationLoss),
    Stopped,
    Revoked,
}

impl AdmissionObservation {
    #[must_use]
    pub fn allows(self, gate: WorkloadGate) -> bool {
        match self {
            Self::Healthy => true,
            Self::Degraded(_) => matches!(
                gate,
                WorkloadGate::AttachOrExec | WorkloadGate::Codex | WorkloadGate::Radio
            ),
            Self::Stopped | Self::Revoked => false,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AdmissionQuiescence {
    pub request: QuiesceRequest,
    pub proof: QuiesceProof,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cutoff_program_digest: Option<Digest>,
}

/// Facts retained in the owning Controller record, never a grant to open a
/// boot. Recovery must independently re-observe the same admitted binding.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AdmissionSnapshot {
    pub context: CurrentAdmissionContext,
    pub binding: NetworkNamespaceAdmissionBinding,
    pub observation: AdmissionObservation,
    pub verified_at: String,
    pub observed_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quiescence: Option<AdmissionQuiescence>,
}

impl AdmissionSnapshot {
    /// Validate retained evidence without granting or restoring admission.
    pub fn validate(&self) -> Result<(), HostControlError> {
        let bound_at = Timestamp::from_str(&self.binding.bound_at)
            .map_err(|_| unverified("admission binding timestamp is invalid"))?;
        let verified_at = Timestamp::from_str(&self.verified_at)
            .map_err(|_| unverified("admission verification timestamp is invalid"))?;
        let observed_at = Timestamp::from_str(&self.observed_at)
            .map_err(|_| unverified("admission observation timestamp is invalid"))?;
        if self.binding.gate_state != AdmissionGateState::Open
            || !binding_matches_context(&self.binding, &self.context)
            || verified_at < bound_at
            || observed_at < verified_at
        {
            return Err(unverified("retained admission evidence is inconsistent"));
        }
        Ok(())
    }
}

struct AdmissionStatus {
    observation: AdmissionObservation,
    verified_at: String,
    observed_at: String,
    quiescence: Option<AdmissionQuiescence>,
}

/// Opaque, revocable proof that the current admission epoch was opened by the
/// host controller. Callers can inspect and revoke a permit, but cannot create
/// or restore one without the supervisor's admission and recovery checks.
#[derive(Clone)]
pub struct AdmissionPermit {
    status: Arc<Mutex<AdmissionStatus>>,
    context: CurrentAdmissionContext,
    binding: NetworkNamespaceAdmissionBinding,
}

impl AdmissionPermit {
    #[must_use]
    pub fn is_active(&self) -> bool {
        matches!(
            self.observation(),
            AdmissionObservation::Healthy | AdmissionObservation::Degraded(_)
        )
    }

    #[must_use]
    pub fn observation(&self) -> AdmissionObservation {
        self.status
            .lock()
            .map_or(AdmissionObservation::Revoked, |state| state.observation)
    }

    #[must_use]
    pub fn allows(&self, gate: WorkloadGate) -> bool {
        self.observation().allows(gate)
    }

    #[must_use]
    pub fn context(&self) -> &CurrentAdmissionContext {
        &self.context
    }

    /// Historical admission of this boot. Observation loss and recovery never
    /// replace its nonce or turn its original timestamp into fresh proof.
    #[must_use]
    pub fn binding(&self) -> &NetworkNamespaceAdmissionBinding {
        &self.binding
    }

    pub fn observation_lost(&self, cause: ObservationLoss) {
        if let Ok(mut state) = self.status.lock()
            && matches!(
                state.observation,
                AdmissionObservation::Healthy | AdmissionObservation::Degraded(_)
            )
        {
            let observation = AdmissionObservation::Degraded(cause);
            if state.observation != observation {
                state.observation = observation;
                state.observed_at = Timestamp::now().to_string();
            }
        }
    }

    /// The provider calls this only after re-observing the complete current
    /// protection and service binding. It cannot reopen a revoked admission.
    pub fn observation_restored(
        &self,
        current: &CurrentAdmissionContext,
    ) -> Result<(), HostControlError> {
        if current != &self.context {
            return Err(unverified(
                "observation belongs to a different admitted boot",
            ));
        }
        let mut state = self
            .status
            .lock()
            .map_err(|_| unverified("admission observation is unavailable"))?;
        if matches!(
            state.observation,
            AdmissionObservation::Stopped | AdmissionObservation::Revoked
        ) {
            return Err(unverified(
                "revoked admission requires a fresh closed start",
            ));
        }
        state.observation = AdmissionObservation::Healthy;
        state.verified_at = Timestamp::now().to_string();
        state.observed_at = state.verified_at.clone();
        Ok(())
    }

    pub fn revoke(&self) {
        let mut state = self
            .status
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if state.observation != AdmissionObservation::Revoked {
            state.observation = AdmissionObservation::Revoked;
            state.observed_at = Timestamp::now().to_string();
        }
    }

    /// A fresh provider inspection proved the same owned compute and every
    /// subordinate origin stopped, without an observed protection mismatch.
    pub fn boot_stopped(&self) {
        if let Ok(mut state) = self.status.lock()
            && !matches!(
                state.observation,
                AdmissionObservation::Revoked | AdmissionObservation::Stopped
            )
        {
            state.observation = AdmissionObservation::Stopped;
            state.observed_at = Timestamp::now().to_string();
        }
    }

    pub fn record_quiescence(
        &self,
        request: &QuiesceRequest,
        proof: QuiesceProof,
        cutoff_program_digest: Option<Digest>,
    ) -> Result<(), HostControlError> {
        proof
            .validate_for(request)
            .map_err(|_| unverified("quiescence proof does not cover every origin"))?;
        let mut state = self
            .status
            .lock()
            .map_err(|_| unverified("admission observation is unavailable"))?;
        if state.observation != AdmissionObservation::Revoked {
            return Err(unverified("close admission before quiescing governed work"));
        }
        state.observed_at = proof.completed_at.as_str().to_owned();
        state.quiescence = Some(AdmissionQuiescence {
            request: request.clone(),
            proof,
            cutoff_program_digest,
        });
        Ok(())
    }

    #[must_use]
    pub fn quiescence(&self) -> Option<AdmissionQuiescence> {
        self.status
            .lock()
            .ok()
            .and_then(|state| state.quiescence.clone())
    }

    pub fn snapshot(&self) -> Result<AdmissionSnapshot, HostControlError> {
        let state = self
            .status
            .lock()
            .map_err(|_| unverified("admission observation is unavailable"))?;
        Ok(AdmissionSnapshot {
            context: self.context.clone(),
            binding: self.binding.clone(),
            observation: state.observation,
            verified_at: state.verified_at.clone(),
            observed_at: state.observed_at.clone(),
            quiescence: state.quiescence.clone(),
        })
    }
}

/// One admission controls every workload and credential origin. A degraded
/// admission keeps only existing same-boot execution and attachment authority.
pub struct AdmissionSupervisor {
    consumed_nonces: BTreeSet<Digest>,
    active: Option<AdmissionPermit>,
}

impl AdmissionSupervisor {
    #[must_use]
    pub fn from_journal(records: &[JournalRecord]) -> Self {
        let consumed_nonces = records
            .iter()
            .filter_map(|record| match &record.event {
                JournalEvent::AdmissionNonceConsumed { nonce_digest, .. } => {
                    Some(nonce_digest.clone())
                }
                _ => None,
            })
            .collect();
        Self {
            consumed_nonces,
            active: None,
        }
    }

    #[must_use]
    pub fn allows(&self, gate: WorkloadGate) -> bool {
        self.active
            .as_ref()
            .is_some_and(|permit| permit.allows(gate))
    }

    #[must_use]
    pub fn permit(&self) -> Option<AdmissionPermit> {
        self.active.clone()
    }

    pub fn open(
        &mut self,
        operation_id: Id,
        timestamp: impl Into<String>,
        current: &CurrentAdmissionContext,
        evidence: &AdmissionEvidence,
        journal: &mut Journal,
    ) -> Result<AdmissionPermit, HostControlError> {
        if self.active.is_some() {
            return Err(unverified("admission is already open"));
        }
        validate_evidence(current, evidence, &self.consumed_nonces)?;
        let nonce = evidence.binding.admission_nonce_digest.clone();
        journal.append(
            timestamp,
            JournalEvent::AdmissionNonceConsumed {
                operation_id,
                nonce_digest: nonce.clone(),
            },
        )?;
        self.consumed_nonces.insert(nonce);
        let mut binding = evidence.binding.clone();
        binding.gate_state = AdmissionGateState::Open;
        let permit = AdmissionPermit {
            status: Arc::new(Mutex::new(AdmissionStatus {
                observation: AdmissionObservation::Healthy,
                verified_at: evidence.decision.decided_at.clone(),
                observed_at: evidence.decision.decided_at.clone(),
                quiescence: None,
            })),
            context: current.clone(),
            binding,
        };
        self.active = Some(permit.clone());
        Ok(permit)
    }

    /// Resume observation of a journaled admission with new authority closed.
    /// Only a fresh provider read-back can restore healthy observation.
    pub fn resume(
        &mut self,
        snapshot: &AdmissionSnapshot,
    ) -> Result<AdmissionPermit, HostControlError> {
        let current = &snapshot.context;
        if self.active.is_some()
            || matches!(
                snapshot.observation,
                AdmissionObservation::Stopped | AdmissionObservation::Revoked
            )
            || snapshot.quiescence.is_some()
            || snapshot.binding.gate_state != AdmissionGateState::Open
            || !binding_matches_context(&snapshot.binding, current)
            || !self
                .consumed_nonces
                .contains(&current.admission_nonce_digest)
        {
            return Err(unverified(
                "recovery does not identify an admitted, unrevoked boot",
            ));
        }
        let bound_at = Timestamp::from_str(&snapshot.binding.bound_at)
            .map_err(|_| unverified("admission binding timestamp is invalid"))?;
        let verified_at = Timestamp::from_str(&snapshot.verified_at)
            .map_err(|_| unverified("admission verification timestamp is invalid"))?;
        if verified_at < bound_at {
            return Err(unverified("admission verification predates its binding"));
        }
        let permit = AdmissionPermit {
            status: Arc::new(Mutex::new(AdmissionStatus {
                observation: AdmissionObservation::Degraded(ObservationLoss::ControllerUnavailable),
                verified_at: snapshot.verified_at.clone(),
                observed_at: Timestamp::now().to_string(),
                quiescence: None,
            })),
            context: current.clone(),
            binding: snapshot.binding.clone(),
        };
        self.active = Some(permit.clone());
        Ok(permit)
    }

    /// Close every gate before any provider, namespace, attachment, restore,
    /// restart, or topology transition begins.
    pub fn invalidate(&mut self) {
        if let Some(active) = self.active.take() {
            active.revoke();
        }
    }
}

fn validate_evidence(
    current: &CurrentAdmissionContext,
    evidence: &AdmissionEvidence,
    consumed_nonces: &BTreeSet<Digest>,
) -> Result<(), HostControlError> {
    let binding = &evidence.binding;
    let decision = &evidence.decision;
    let bound_at = Timestamp::from_str(&binding.bound_at)
        .map_err(|_| unverified("admission binding timestamp is invalid"))?;
    let decided_at = Timestamp::from_str(&decision.decided_at)
        .map_err(|_| unverified("admission decision timestamp is invalid"))?;
    let exact = evidence.plan_fingerprint == current.plan_fingerprint
        && evidence.primary_container_identity_digest == current.primary_container_identity_digest
        && binding_matches_context(binding, current)
        && binding.gate_state == AdmissionGateState::Closed
        && decision.disposition == AdmissionDisposition::Open
        && decision.receipt_id == current.network_receipt_id
        && decision.verification_id.as_ref() == Some(&current.verification_id)
        && decision.binding_id == binding.binding_id
        && decision.network_namespace_identity_digest == binding.network_namespace_identity_digest
        && decision.admission_nonce_digest == binding.admission_nonce_digest
        && decided_at >= bound_at
        && !consumed_nonces.contains(&binding.admission_nonce_digest);
    if exact {
        Ok(())
    } else {
        Err(unverified(
            "admission evidence is stale, mismatched, replayed, or grants workload authority",
        ))
    }
}

fn binding_matches_context(
    binding: &NetworkNamespaceAdmissionBinding,
    current: &CurrentAdmissionContext,
) -> bool {
    binding.network_namespace_identity_digest == current.network_namespace_identity_digest
        && binding.admission_nonce_digest == current.admission_nonce_digest
        && binding.installer_receipt_id == current.installer_receipt_id
        && binding.supervisor_identity_digest == current.supervisor_identity_digest
        && binding.topology_digest == current.topology_digest
        && binding.kernel_program_digest == current.kernel_program_digest
        && binding.gateway_identity_digest == current.gateway_identity_digest
        && binding.resolver_identity_digest == current.resolver_identity_digest
        && binding.workload_authority.is_restricted()
}

fn unverified(message: &'static str) -> HostControlError {
    HostControlError::new(
        HostControlErrorCode::EnforcementUnverified,
        ErrorCategory::Policy,
        message,
        false,
    )
}

#[cfg(test)]
mod tests {
    use crate::{
        configuration::Digest,
        host_control::{Id, Journal, test_support::TestDirectory},
    };

    use super::{
        AdmissionDisposition, AdmissionEvidence, AdmissionGateState, AdmissionObservation,
        AdmissionSupervisor, CurrentAdmissionContext, InstallerDisposition,
        NamespaceChangeDisposition, NetworkAdmissionDecision, NetworkNamespaceAdmissionBinding,
        ObservationLoss, WorkloadGate, WorkloadNetworkAuthority,
    };

    fn digest(value: &str) -> Digest {
        Digest::of_text(value)
    }

    fn fixture() -> (CurrentAdmissionContext, AdmissionEvidence) {
        let context = CurrentAdmissionContext {
            plan_fingerprint: digest("plan"),
            primary_container_identity_digest: digest("container"),
            network_receipt_id: Id::new("network-receipt-1").unwrap(),
            installer_receipt_id: Id::new("installer-receipt-1").unwrap(),
            verification_id: Id::new("verification-1").unwrap(),
            network_namespace_identity_digest: digest("namespace"),
            admission_nonce_digest: digest("nonce"),
            supervisor_identity_digest: digest("supervisor"),
            topology_digest: digest("topology"),
            kernel_program_digest: digest("kernel"),
            gateway_identity_digest: digest("gateway"),
            resolver_identity_digest: digest("resolver"),
        };
        let binding = NetworkNamespaceAdmissionBinding {
            binding_id: Id::new("binding-1").unwrap(),
            network_namespace_identity_digest: context.network_namespace_identity_digest.clone(),
            admission_nonce_digest: digest("nonce"),
            supervisor_identity_digest: context.supervisor_identity_digest.clone(),
            topology_digest: context.topology_digest.clone(),
            kernel_program_digest: context.kernel_program_digest.clone(),
            gateway_identity_digest: context.gateway_identity_digest.clone(),
            resolver_identity_digest: context.resolver_identity_digest.clone(),
            installer_receipt_id: context.installer_receipt_id.clone(),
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
            bound_at: "2026-08-22T10:00:00Z".to_owned(),
        };
        let decision = NetworkAdmissionDecision {
            decision_id: Id::new("decision-1").unwrap(),
            receipt_id: context.network_receipt_id.clone(),
            binding_id: binding.binding_id.clone(),
            network_namespace_identity_digest: binding.network_namespace_identity_digest.clone(),
            admission_nonce_digest: binding.admission_nonce_digest.clone(),
            verification_id: Some(context.verification_id.clone()),
            disposition: AdmissionDisposition::Open,
            namespace_change_disposition: NamespaceChangeDisposition::RevokeRegateReinstallReverify,
            decided_at: "2026-08-22T10:00:01Z".to_owned(),
        };
        let evidence = AdmissionEvidence {
            plan_fingerprint: context.plan_fingerprint.clone(),
            primary_container_identity_digest: context.primary_container_identity_digest.clone(),
            binding,
            decision,
        };
        (context, evidence)
    }

    #[test]
    fn every_gate_stays_closed_until_exact_evidence_is_durably_consumed() {
        let directory = TestDirectory::new();
        let mut journal = Journal::open(directory.path().join("journal.jsonl")).unwrap();
        let mut supervisor = AdmissionSupervisor::from_journal(journal.records());
        let (context, evidence) = fixture();
        let gates = [
            WorkloadGate::ProjectEntrypoint,
            WorkloadGate::Hook,
            WorkloadGate::AttachOrExec,
            WorkloadGate::Credentials,
            WorkloadGate::Projections,
            WorkloadGate::Authority,
            WorkloadGate::Codex,
            WorkloadGate::Radio,
        ];
        assert!(gates.iter().all(|gate| !supervisor.allows(*gate)));
        supervisor
            .open(
                Id::new("operation-1").unwrap(),
                "2026-08-22T10:00:02Z",
                &context,
                &evidence,
                &mut journal,
            )
            .unwrap();
        assert!(gates.iter().all(|gate| supervisor.allows(*gate)));
        supervisor.invalidate();
        assert!(gates.iter().all(|gate| !supervisor.allows(*gate)));
        assert!(
            supervisor
                .open(
                    Id::new("operation-2").unwrap(),
                    "2026-08-22T10:00:03Z",
                    &context,
                    &evidence,
                    &mut journal,
                )
                .is_err()
        );
    }

    // FR-NETWORK-CONTROL-004-HEALTH AC-1/2/5: observation loss preserves only the
    // admitted boot, and matching recovery cannot freshen historical proof.
    #[test]
    fn observation_loss_preserves_work_but_closes_new_authority() {
        let directory = TestDirectory::new();
        let mut journal = Journal::open(directory.path().join("journal.jsonl")).unwrap();
        let mut supervisor = AdmissionSupervisor::from_journal(journal.records());
        let (context, evidence) = fixture();
        let permit = supervisor
            .open(
                Id::new("operation-1").unwrap(),
                "2026-08-22T10:00:02Z",
                &context,
                &evidence,
                &mut journal,
            )
            .unwrap();
        let admitted_binding = permit.binding().clone();
        let reconnect = permit.clone();
        for cause in [
            ObservationLoss::ControllerUnavailable,
            ObservationLoss::ApiUnavailable,
            ObservationLoss::EngineUnavailable,
            ObservationLoss::PolicyServicesUnavailable,
        ] {
            permit.observation_lost(cause);
            assert!(permit.is_active());
            assert_eq!(
                reconnect.observation(),
                AdmissionObservation::Degraded(cause)
            );
            for gate in [
                WorkloadGate::AttachOrExec,
                WorkloadGate::Codex,
                WorkloadGate::Radio,
            ] {
                assert!(reconnect.allows(gate));
                assert!(supervisor.allows(gate));
            }
            for gate in [
                WorkloadGate::ProjectEntrypoint,
                WorkloadGate::Hook,
                WorkloadGate::Credentials,
                WorkloadGate::Projections,
                WorkloadGate::Authority,
            ] {
                assert!(!permit.allows(gate));
                assert!(!supervisor.allows(gate));
            }
            for change in [
                |value: &mut CurrentAdmissionContext| {
                    value.plan_fingerprint = digest("changed-plan")
                },
                |value: &mut CurrentAdmissionContext| {
                    value.primary_container_identity_digest = digest("replacement-container")
                },
                |value: &mut CurrentAdmissionContext| {
                    value.network_namespace_identity_digest = digest("replacement-namespace")
                },
                |value: &mut CurrentAdmissionContext| {
                    value.admission_nonce_digest = digest("replacement-boot")
                },
            ] {
                let mut changed = context.clone();
                change(&mut changed);
                assert!(reconnect.observation_restored(&changed).is_err());
                assert_eq!(permit.observation(), AdmissionObservation::Degraded(cause));
            }
            reconnect.observation_restored(&context).unwrap();
            assert!(supervisor.allows(WorkloadGate::Credentials));
            assert_eq!(permit.binding(), &admitted_binding);
            assert_eq!(permit.binding().bound_at, evidence.binding.bound_at);
        }
        // An observation returning after drift must not revive a revoked gate.
        permit.revoke();
        reconnect.observation_lost(ObservationLoss::ControllerUnavailable);
        assert!(!permit.is_active());
        assert!(!supervisor.allows(WorkloadGate::AttachOrExec));
        assert!(reconnect.observation_restored(&context).is_err());
        assert_eq!(journal.records().len(), 1);
    }

    // FR-NETWORK-CONTROL-004-HEALTH AC-2/5: a Controller restart reuses only the
    // exact consumed admission, while fresh opening still refuses its nonce.
    #[test]
    fn controller_recovery_requires_matching_current_binding_and_consumed_nonce() {
        let directory = TestDirectory::new();
        let mut journal = Journal::open(directory.path().join("journal.jsonl")).unwrap();
        let mut original = AdmissionSupervisor::from_journal(journal.records());
        let (current, evidence) = fixture();
        let permit = original
            .open(
                Id::new("admit-1").unwrap(),
                "2026-08-22T10:00:02Z",
                &current,
                &evidence,
                &mut journal,
            )
            .unwrap();
        permit.observation_lost(ObservationLoss::ControllerUnavailable);
        let snapshot = permit.snapshot().unwrap();
        let serialized = serde_json::to_vec(&snapshot).unwrap();
        let snapshot = serde_json::from_slice(&serialized).unwrap();
        assert!(
            AdmissionSupervisor::from_journal(&[])
                .resume(&snapshot)
                .is_err()
        );
        let mut recovered = AdmissionSupervisor::from_journal(journal.records());
        let mut changed = snapshot.clone();
        changed.context.admission_nonce_digest = digest("replacement-boot");
        assert!(recovered.resume(&changed).is_err());
        let mut revoked = snapshot.clone();
        revoked.observation = AdmissionObservation::Revoked;
        assert!(recovered.resume(&revoked).is_err());
        let mut crossed = snapshot.clone();
        crossed.binding.kernel_program_digest = digest("different-program");
        assert!(recovered.resume(&crossed).is_err());
        let restored = recovered.resume(&snapshot).unwrap();
        assert_eq!(restored.binding(), &snapshot.binding);
        assert_eq!(
            restored.snapshot().unwrap().verified_at,
            snapshot.verified_at
        );
        assert!(restored.allows(WorkloadGate::AttachOrExec));
        assert!(!restored.allows(WorkloadGate::Credentials));
        assert!(!restored.allows(WorkloadGate::Projections));
        restored.observation_restored(&current).unwrap();
        assert!(restored.allows(WorkloadGate::Credentials));
        assert!(recovered.resume(&snapshot).is_err());
        restored.boot_stopped();
        restored.observation_lost(ObservationLoss::EngineUnavailable);
        assert_eq!(restored.observation(), AdmissionObservation::Stopped);
        assert!(!restored.is_active());
        assert!(!restored.allows(WorkloadGate::AttachOrExec));
        assert!(restored.observation_restored(&current).is_err());
        assert!(
            AdmissionSupervisor::from_journal(journal.records())
                .resume(&restored.snapshot().unwrap())
                .is_err()
        );
        assert_eq!(journal.records().len(), 1);
        assert!(
            AdmissionSupervisor::from_journal(journal.records())
                .open(
                    Id::new("new-admission").unwrap(),
                    "2026-08-22T10:00:03Z",
                    &current,
                    &evidence,
                    &mut journal,
                )
                .is_err()
        );
    }

    fn enforcement_validator() -> jsonschema::Validator {
        use serde_json::json;
        let canonical = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../spec/system/interfaces/host-control/schema.json");
        let mut schema: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&canonical).unwrap()).unwrap();
        schema.as_object_mut().unwrap().remove("oneOf");
        schema["$ref"] = json!("#/$defs/EnforcementState");
        let interfaces = canonical.parent().unwrap().parent().unwrap();
        let dependencies: Vec<serde_json::Value> = [
            "host-control/runtime-controller.schema.json",
            "backend-kubernetes/schema.json",
            "network-control/schema.json",
        ]
        .into_iter()
        .map(|path| {
            serde_json::from_str(&std::fs::read_to_string(interfaces.join(path)).unwrap()).unwrap()
        })
        .collect();
        let mut registry = jsonschema::Registry::new()
            .add(schema["$id"].as_str().unwrap(), &schema)
            .unwrap();
        for dependency in &dependencies {
            registry = registry
                .add(dependency["$id"].as_str().unwrap(), dependency)
                .unwrap();
        }
        let registry = registry.prepare().unwrap();
        jsonschema::options()
            .with_registry(&registry)
            .build(&schema)
            .unwrap()
    }

    // TC-CON-HOST-CONTROL-001: an unverified cutoff remains critical even
    // with independently stopped origins; halt uncertainty needs an origin.
    #[test]
    fn critical_cutoff_schema_preserves_complete_halt_evidence() {
        use serde_json::json;
        let validator = enforcement_validator();
        let stopped = json!({"originId":"primary","state":"stopped","proof":{
            "kind":"provider-inspection","evidenceId":"halt-1","factsDigest":digest("stopped"),"observedAt":"2026-10-09T20:00:00Z"
        }});
        let unverified = json!({"originId":"primary","state":"unverified"});
        for (reason, origin, accepted) in [
            (Some("traffic-cutoff-unverified"), &stopped, true),
            (Some("traffic-cutoff-unverified"), &unverified, true),
            (Some("origin-halt-unverified"), &unverified, true),
            (Some("origin-halt-unverified"), &stopped, false),
            (Some("unknown"), &unverified, false),
            (None, &unverified, false),
        ] {
            let mut state = json!({"state":"critical-uncontained","planFingerprint":digest("plan"),"observedAt":"2026-10-09T20:00:01Z",
                "gates":{"starts":"closed","attachments":"closed","credentials":"closed"},"origins":[origin]});
            if let Some(reason) = reason {
                state["criticalReason"] = json!(reason);
            }
            assert_eq!(
                validator.is_valid(&state),
                accepted,
                "reason={reason:?}, origin={origin}"
            );
            state["gates"]["attachments"] = json!("open");
            assert!(!validator.is_valid(&state));
        }
    }

    // TC-CON-HOST-CONTROL-001 / ADR-013: status preserves independent halt
    // facts and the cutoff warning, including after every origin stops.
    #[test]
    fn enforcement_status_follows_observed_admission_and_independent_halt_facts() {
        use crate::{
            configuration::ProviderKind, host_control::EnforcementState, network_control::*,
        };
        let directory = TestDirectory::new();
        let mut journal = Journal::open(directory.path().join("journal.jsonl")).unwrap();
        let mut supervisor = AdmissionSupervisor::from_journal(journal.records());
        let (context, evidence) = fixture();
        let permit = supervisor
            .open(
                Id::new("operation-status").unwrap(),
                "2026-08-22T10:00:02Z",
                &context,
                &evidence,
                &mut journal,
            )
            .unwrap();
        let origins: Vec<_> = [
            ("primary", OriginClass::PrimaryRuntime),
            ("engine", OriginClass::PrivateEngineWorkload),
        ]
        .into_iter()
        .map(|(name, class)| GovernedOrigin {
            origin_id: NetworkId::new(name).unwrap(),
            class,
            provider: NetworkProvider::Docker,
            ownership_id: NetworkId::new(format!("owner-{name}")).unwrap(),
            control_handle: NetworkId::new(format!("handle-{name}")).unwrap(),
        })
        .collect();
        let environment = Id::new("environment-1").unwrap();
        let validator = enforcement_validator();
        let report = || {
            let state = EnforcementState::from_admission(
                &permit.snapshot().unwrap(),
                ProviderKind::Docker,
                &environment,
                &origins,
            )
            .unwrap()
            .unwrap();
            let encoded = serde_json::to_value(&state).unwrap();
            let errors: Vec<_> = validator
                .iter_errors(&encoded)
                .map(|error| error.to_string())
                .collect();
            assert!(errors.is_empty(), "{errors:?}");
            (state, encoded)
        };
        let (_, healthy) = report();
        assert_eq!(healthy["state"], "healthy");
        assert_eq!(healthy["gates"]["credentials"], "open");
        let admitted = permit.snapshot().unwrap();
        permit.observation_lost(ObservationLoss::ApiUnavailable);
        let lost_at = permit.snapshot().unwrap().observed_at;
        permit.observation_lost(ObservationLoss::ApiUnavailable);
        assert_eq!(permit.snapshot().unwrap().observed_at, lost_at);
        let (_, degraded) = report();
        assert_eq!(degraded["state"], "degraded");
        assert_eq!(degraded["gates"]["attachments"], "same-admitted-boot");
        assert_eq!(degraded["gates"]["starts"], "closed");
        assert_eq!(degraded["gates"]["credentials"], "closed");
        assert_eq!(
            degraded["lastVerifiedAdmission"],
            serde_json::to_value(&admitted.binding).unwrap()
        );
        assert!(degraded.get("currentDenialProof").is_none());
        permit.observation_restored(&context).unwrap();
        let (_, restored) = report();
        assert_eq!(restored["state"], "healthy");
        assert_ne!(
            restored["currentDenialProof"],
            healthy["currentDenialProof"]
        );
        assert_eq!(permit.snapshot().unwrap().binding, admitted.binding);
        permit.revoke();
        assert_eq!(report().1["state"], "quiescing");
        let request = QuiesceRequest {
            request_id: NetworkId::new("quiesce-status").unwrap(),
            policy_id: NetworkId::new("policy-1").unwrap(),
            reason: QuiesceReason::RealizationMismatch,
            origins: origins.clone(),
            requested_at: Timestamp::new("2026-10-09T20:00:00Z").unwrap(),
        };
        for (cutoff_verified, all_halted, phase, reason) in [
            (
                false,
                false,
                "critical-uncontained",
                Some("traffic-cutoff-unverified"),
            ),
            (
                false,
                true,
                "critical-uncontained",
                Some("traffic-cutoff-unverified"),
            ),
            (
                true,
                false,
                "critical-uncontained",
                Some("origin-halt-unverified"),
            ),
            (true, true, "quiesced", None),
        ] {
            let proofs = origins
                .iter()
                .enumerate()
                .map(|(index, origin)| {
                    if index == 0 || all_halted {
                        OriginQuiesceProof::Proven(ProvenOriginQuiesceObservation {
                            origin_id: origin.origin_id.clone(),
                            origin_class: origin.class,
                            requested_action: QuiesceAction::Stop,
                            observed_state: ProvenQuiesceState::Stopped,
                            proof_kind: QuiesceProofKind::ProviderInspection,
                            evidence_id: NetworkId::new(format!("halt-{index}")).unwrap(),
                            observed_at: Timestamp::new("2026-10-09T20:00:01Z").unwrap(),
                        })
                    } else {
                        OriginQuiesceProof::Unverified(UnverifiedOriginQuiesceObservation {
                            origin_id: origin.origin_id.clone(),
                            origin_class: origin.class,
                            requested_action: QuiesceAction::Stop,
                            observed_state: UnverifiedQuiesceState::Unverified,
                            observed_at: Timestamp::new("2026-10-09T20:00:01Z").unwrap(),
                        })
                    }
                })
                .collect();
            permit
                .record_quiescence(
                    &request,
                    QuiesceProof::from_observations(
                        &request,
                        proofs,
                        Timestamp::new("2026-10-09T20:00:02Z").unwrap(),
                    )
                    .unwrap(),
                    cutoff_verified.then(|| digest("drop-all")),
                )
                .unwrap();
            let (state, encoded) = report();
            assert_eq!(encoded["state"], phase);
            assert_eq!(
                encoded
                    .get("criticalReason")
                    .and_then(serde_json::Value::as_str),
                reason
            );
            assert_eq!(encoded["origins"][0]["state"], "stopped");
            assert_eq!(
                encoded["gates"],
                serde_json::json!({"starts":"closed","attachments":"closed","credentials":"closed"})
            );
            if !cutoff_verified && all_halted {
                assert_eq!(
                    state.summary(),
                    "network shutdown verification incomplete: compute is halted; traffic cutoff is unverified"
                );
            }
            let recovery = state
                .clone()
                .begin_recovery(&context.plan_fingerprint, "2026-10-09T20:00:03Z");
            assert_eq!(recovery.is_ok(), cutoff_verified && all_halted);
            if let Ok(recovery) = recovery {
                let recovery = serde_json::to_value(recovery).unwrap();
                assert!(validator.is_valid(&recovery));
                assert_eq!(recovery["state"], "recovery-verification");
                assert_eq!(recovery["gates"], encoded["gates"]);
                assert_eq!(recovery["origins"], encoded["origins"]);
                assert_eq!(recovery["recoveryVerification"]["verdict"], "in-progress");
                assert_eq!(
                    recovery["recoveryVerification"]["stabilizedHealth"],
                    serde_json::json!({"kind":"stabilized-health", "status":"pending"})
                );
                assert_eq!(
                    recovery["recoveryVerification"]["realizedStateInspection"],
                    serde_json::json!({"kind":"realized-state-inspection", "status":"pending"})
                );
                assert!(
                    recovery["recoveryVerification"]
                        .get("completedAt")
                        .is_none()
                );
                assert!(
                    state
                        .begin_recovery(&digest("changed-plan"), "2026-10-09T20:00:03Z")
                        .is_err()
                );
            }
        }
    }

    #[test]
    fn mismatched_namespace_or_workload_authority_fails_closed() {
        let directory = TestDirectory::new();
        let mut journal = Journal::open(directory.path().join("journal.jsonl")).unwrap();
        let mut supervisor = AdmissionSupervisor::from_journal(journal.records());
        let (context, mut evidence) = fixture();
        evidence.binding.workload_authority.net_admin = true;
        assert!(
            supervisor
                .open(
                    Id::new("operation-1").unwrap(),
                    "2026-08-22T10:00:02Z",
                    &context,
                    &evidence,
                    &mut journal,
                )
                .is_err()
        );
        assert!(!supervisor.allows(WorkloadGate::Codex));
        assert!(journal.records().is_empty());
    }
}
