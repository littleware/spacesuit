use std::{
    collections::BTreeSet,
    str::FromStr,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::configuration::Digest;

use super::{
    ErrorCategory, HostControlError, HostControlErrorCode, Id, Journal, JournalEvent, JournalRecord,
};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum InstallerDisposition {
    HelperExitedAndRemoved,
    ProviderTransactionClosed,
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
    pub uncontrolled_devices: bool,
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
            && !self.uncontrolled_devices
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
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CurrentAdmissionContext {
    pub plan_fingerprint: Digest,
    pub primary_container_identity_digest: Digest,
    pub network_receipt_id: Id,
    pub installer_receipt_id: Id,
    pub verification_id: Id,
    pub network_namespace_identity_digest: Digest,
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
    Codex,
    Radio,
}

/// Opaque, revocable proof that the current admission epoch was opened by the
/// host controller. Callers can inspect and revoke a permit, but cannot create
/// or reactivate one without passing [`AdmissionSupervisor::open`].
#[derive(Clone)]
pub struct AdmissionPermit {
    active: Arc<AtomicBool>,
    context: CurrentAdmissionContext,
}

impl AdmissionPermit {
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.active.load(Ordering::Acquire)
    }

    #[must_use]
    pub fn context(&self) -> &CurrentAdmissionContext {
        &self.context
    }

    pub fn revoke(&self) {
        self.active.store(false, Ordering::Release);
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SupervisorState {
    Closed,
    Open,
}

/// One fail-closed gate controls every workload and credential origin.
pub struct AdmissionSupervisor {
    state: SupervisorState,
    consumed_nonces: BTreeSet<Digest>,
    active: Option<Arc<AtomicBool>>,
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
            state: SupervisorState::Closed,
            consumed_nonces,
            active: None,
        }
    }

    #[must_use]
    pub fn allows(&self, _gate: WorkloadGate) -> bool {
        self.state == SupervisorState::Open
            && self
                .active
                .as_ref()
                .is_some_and(|active| active.load(Ordering::Acquire))
    }

    pub fn open(
        &mut self,
        operation_id: Id,
        timestamp: impl Into<String>,
        current: &CurrentAdmissionContext,
        evidence: &AdmissionEvidence,
        journal: &mut Journal,
    ) -> Result<AdmissionPermit, HostControlError> {
        if self.state != SupervisorState::Closed {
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
        let active = Arc::new(AtomicBool::new(true));
        self.active = Some(Arc::clone(&active));
        self.state = SupervisorState::Open;
        Ok(AdmissionPermit {
            active,
            context: current.clone(),
        })
    }

    /// Close every gate before any provider, namespace, attachment, restore,
    /// restart, or topology transition begins.
    pub fn invalidate(&mut self) {
        if let Some(active) = self.active.take() {
            active.store(false, Ordering::Release);
        }
        self.state = SupervisorState::Closed;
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
        && binding.network_namespace_identity_digest == current.network_namespace_identity_digest
        && binding.installer_receipt_id == current.installer_receipt_id
        && binding.supervisor_identity_digest == current.supervisor_identity_digest
        && binding.topology_digest == current.topology_digest
        && binding.kernel_program_digest == current.kernel_program_digest
        && binding.gateway_identity_digest == current.gateway_identity_digest
        && binding.resolver_identity_digest == current.resolver_identity_digest
        && binding.gate_state == AdmissionGateState::Closed
        && binding.workload_authority.is_restricted()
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
        AdmissionDisposition, AdmissionEvidence, AdmissionGateState, AdmissionSupervisor,
        CurrentAdmissionContext, InstallerDisposition, NamespaceChangeDisposition,
        NetworkAdmissionDecision, NetworkNamespaceAdmissionBinding, WorkloadGate,
        WorkloadNetworkAuthority,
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
                uncontrolled_devices: false,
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
