use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    configuration::Digest,
    host_control::{
        HostControlError, Id, Journal, JournalEvent, JournalRecord, ProviderDisposition,
        TerminalDisposition,
    },
};

use super::current_timestamp;

pub const RECOVERY_INSPECTION_SCHEMA: &str = "spacesuit.recovery-inspection/v1";
pub const RECOVERY_RESULT_SCHEMA: &str = "spacesuit.recovery-result/v1";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RecoveryActionKind {
    FinalizeSucceeded,
    FinalizeFailed,
    ManualInspection,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RecoveryReason {
    ProviderSuccessNotFinalized,
    ProviderFailureNotFinalized,
    ProviderOutcomeAbsent,
    ProviderOutcomePartial,
    ProviderOutcomeUnsupported,
    ProviderContractMismatch,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RecoveryAction {
    pub action_id: Id,
    pub operation_id: Id,
    pub kind: RecoveryActionKind,
    pub reason: RecoveryReason,
    pub applicable: bool,
    pub destructive_authorization_id: Option<Id>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RecoveryInspection {
    pub schema: String,
    pub plan_fingerprint: Digest,
    pub journal_head: Option<Digest>,
    pub actions: Vec<RecoveryAction>,
    pub inspection_digest: Digest,
}

impl RecoveryInspection {
    pub fn inspect(journal: &Journal, plan_fingerprint: Digest) -> Result<Self, HostControlError> {
        Self::inspect_records(journal.records(), plan_fingerprint)
    }

    pub fn inspect_records(
        records: &[JournalRecord],
        plan_fingerprint: Digest,
    ) -> Result<Self, HostControlError> {
        let journal_head = records.last().map(|record| record.record_digest.clone());
        let incomplete = incomplete_operations(records);
        let mut actions = Vec::new();
        for (operation_id, records) in incomplete {
            let (kind, reason, applicable) = classify(&records);
            let action_digest = Digest::of_json(&json!({
                "planFingerprint": &plan_fingerprint,
                "journalHead": &journal_head,
                "operationId": &operation_id,
                "kind": kind,
                "reason": reason,
            }))
            .map_err(|_| HostControlError::invalid("recovery action could not be canonicalized"))?;
            let action_id = Id::new(format!("recovery:{}", &action_digest.as_str()[7..39]))?;
            let destructive_authorization_id = applicable
                .then(|| Id::new(format!("recovery-auth:{}", &action_digest.as_str()[7..])))
                .transpose()?;
            actions.push(RecoveryAction {
                action_id,
                operation_id,
                kind,
                reason,
                applicable,
                destructive_authorization_id,
            });
        }
        actions.sort_by(|left, right| left.operation_id.cmp(&right.operation_id));
        let inspection_digest = Digest::of_json(&json!({
            "schema": RECOVERY_INSPECTION_SCHEMA,
            "planFingerprint": &plan_fingerprint,
            "journalHead": &journal_head,
            "actions": &actions,
        }))
        .map_err(|_| HostControlError::invalid("recovery inspection could not be canonicalized"))?;
        Ok(Self {
            schema: RECOVERY_INSPECTION_SCHEMA.to_owned(),
            plan_fingerprint,
            journal_head,
            actions,
            inspection_digest,
        })
    }

    pub fn apply(
        &self,
        current_journal: &mut Journal,
        action_id: &Id,
        authorization_id: &Id,
    ) -> Result<RecoveryApplyResult, HostControlError> {
        let current = Self::inspect(current_journal, self.plan_fingerprint.clone())?;
        if self.schema != RECOVERY_INSPECTION_SCHEMA
            || current.inspection_digest != self.inspection_digest
        {
            return Err(HostControlError::destructive_refused());
        }
        let action = current
            .actions
            .iter()
            .find(|action| &action.action_id == action_id)
            .ok_or_else(HostControlError::destructive_refused)?;
        if !action.applicable
            || action.destructive_authorization_id.as_ref() != Some(authorization_id)
        {
            return Err(HostControlError::destructive_refused());
        }
        let terminal = match action.kind {
            RecoveryActionKind::FinalizeSucceeded => TerminalDisposition::Succeeded,
            RecoveryActionKind::FinalizeFailed => TerminalDisposition::Failed,
            RecoveryActionKind::ManualInspection => {
                return Err(HostControlError::destructive_refused());
            }
        };
        current_journal.append(
            current_timestamp(),
            JournalEvent::Terminal {
                operation_id: action.operation_id.clone(),
                disposition: terminal,
            },
        )?;
        Ok(RecoveryApplyResult {
            schema: RECOVERY_RESULT_SCHEMA.to_owned(),
            action_id: action.action_id.clone(),
            operation_id: action.operation_id.clone(),
            disposition: terminal,
        })
    }
}

fn incomplete_operations(records: &[JournalRecord]) -> BTreeMap<Id, Vec<&JournalRecord>> {
    let mut grouped = BTreeMap::<Id, Vec<&JournalRecord>>::new();
    for record in records {
        let operation_id = match &record.event {
            JournalEvent::Intent { operation_id, .. }
            | JournalEvent::ProviderObserved { operation_id, .. }
            | JournalEvent::AdmissionNonceConsumed { operation_id, .. }
            | JournalEvent::Terminal { operation_id, .. } => operation_id,
        };
        grouped
            .entry(operation_id.clone())
            .or_default()
            .push(record);
    }
    grouped
        .into_iter()
        .filter_map(|(operation_id, records)| {
            let last_intent = records
                .iter()
                .rposition(|record| matches!(record.event, JournalEvent::Intent { .. }))?;
            let current_attempt = records[last_intent..].to_vec();
            (!current_attempt.iter().any(|record| {
                matches!(
                    record.event,
                    JournalEvent::Terminal {
                        disposition: TerminalDisposition::Succeeded | TerminalDisposition::Failed,
                        ..
                    }
                )
            }))
            .then_some((operation_id, current_attempt))
        })
        .collect()
}

fn classify(records: &[&JournalRecord]) -> (RecoveryActionKind, RecoveryReason, bool) {
    if records.iter().any(|record| {
        matches!(
            record.event,
            JournalEvent::Terminal {
                disposition: TerminalDisposition::Partial,
                ..
            }
        )
    }) {
        return (
            RecoveryActionKind::ManualInspection,
            RecoveryReason::ProviderOutcomePartial,
            false,
        );
    }
    let last_provider = records.iter().rev().find_map(|record| match &record.event {
        JournalEvent::ProviderObserved {
            disposition,
            receipt_digest,
            ..
        } => Some((*disposition, receipt_digest.is_some())),
        _ => None,
    });
    match last_provider {
        Some((ProviderDisposition::Succeeded, true)) => (
            RecoveryActionKind::FinalizeSucceeded,
            RecoveryReason::ProviderSuccessNotFinalized,
            true,
        ),
        Some((ProviderDisposition::Failed, false)) => (
            RecoveryActionKind::FinalizeFailed,
            RecoveryReason::ProviderFailureNotFinalized,
            true,
        ),
        Some((ProviderDisposition::Partial, _)) => (
            RecoveryActionKind::ManualInspection,
            RecoveryReason::ProviderOutcomePartial,
            false,
        ),
        Some((ProviderDisposition::Unsupported, false)) => (
            RecoveryActionKind::ManualInspection,
            RecoveryReason::ProviderOutcomeUnsupported,
            false,
        ),
        Some((ProviderDisposition::ContractMismatch, _))
        | Some((ProviderDisposition::Succeeded, false))
        | Some((ProviderDisposition::Failed | ProviderDisposition::Unsupported, true)) => (
            RecoveryActionKind::ManualInspection,
            RecoveryReason::ProviderContractMismatch,
            false,
        ),
        None => (
            RecoveryActionKind::ManualInspection,
            RecoveryReason::ProviderOutcomeAbsent,
            false,
        ),
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RecoveryApplyResult {
    pub schema: String,
    pub action_id: Id,
    pub operation_id: Id,
    pub disposition: TerminalDisposition,
}

#[cfg(test)]
mod tests {
    use crate::{
        configuration::Digest,
        host_control::{
            HostControlErrorCode, Id, Journal, JournalEvent, ProviderDisposition,
            test_support::TestDirectory,
        },
        operations::{RecoveryActionKind, RecoveryInspection},
    };

    fn journal() -> (TestDirectory, Journal) {
        let directory = TestDirectory::new();
        let mut journal = Journal::open(directory.path().join("journal.jsonl")).unwrap();
        let operation_id = Id::new("operation-1").unwrap();
        journal
            .append(
                "2026-08-22T12:00:00Z",
                JournalEvent::Intent {
                    operation_id: operation_id.clone(),
                    idempotency_key: Id::new("idempotency-1").unwrap(),
                    intent_digest: Digest::of_text("intent"),
                },
            )
            .unwrap();
        journal
            .append(
                "2026-08-22T12:00:01Z",
                JournalEvent::ProviderObserved {
                    operation_id,
                    disposition: ProviderDisposition::Succeeded,
                    receipt_digest: Some(Digest::of_text("receipt")),
                },
            )
            .unwrap();
        (directory, journal)
    }

    #[test]
    fn only_unambiguous_provider_outcomes_offer_an_applicable_action() {
        let (_directory, journal) = journal();
        let inspection = RecoveryInspection::inspect(&journal, Digest::of_text("plan")).unwrap();
        assert_eq!(inspection.actions.len(), 1);
        assert_eq!(
            inspection.actions[0].kind,
            RecoveryActionKind::FinalizeSucceeded
        );
        assert!(inspection.actions[0].applicable);
    }

    #[test]
    fn exact_action_and_authorization_finalize_without_provider_replay() {
        let (_directory, mut journal) = journal();
        let inspection = RecoveryInspection::inspect(&journal, Digest::of_text("plan")).unwrap();
        let action = &inspection.actions[0];
        inspection
            .apply(
                &mut journal,
                &action.action_id,
                action.destructive_authorization_id.as_ref().unwrap(),
            )
            .unwrap();
        assert!(
            RecoveryInspection::inspect(&journal, Digest::of_text("plan"))
                .unwrap()
                .actions
                .is_empty()
        );
    }

    #[test]
    fn partial_terminal_is_visible_and_cannot_finalize_an_earlier_success() {
        let (_directory, mut journal) = journal();
        let operation_id = Id::new("operation-1").unwrap();
        journal
            .append(
                "2026-08-22T12:00:02Z",
                JournalEvent::Terminal {
                    operation_id: operation_id.clone(),
                    disposition: super::TerminalDisposition::Partial,
                },
            )
            .unwrap();
        let inspection = RecoveryInspection::inspect(&journal, Digest::of_text("plan")).unwrap();
        assert_eq!(inspection.actions.len(), 1);
        let action = &inspection.actions[0];
        assert_eq!(action.kind, RecoveryActionKind::ManualInspection);
        assert_eq!(action.reason, super::RecoveryReason::ProviderOutcomePartial);
        assert!(!action.applicable);
        assert!(
            inspection
                .apply(
                    &mut journal,
                    &action.action_id,
                    &Id::new("unproven").unwrap()
                )
                .is_err()
        );
        journal
            .append(
                "2026-08-22T12:00:03Z",
                JournalEvent::Terminal {
                    operation_id,
                    disposition: super::TerminalDisposition::Failed,
                },
            )
            .unwrap();
        assert!(
            RecoveryInspection::inspect(&journal, Digest::of_text("plan"))
                .unwrap()
                .actions
                .is_empty()
        );
    }

    #[test]
    fn changed_journal_or_manual_action_is_refused() {
        let (_directory, mut journal) = journal();
        let inspection = RecoveryInspection::inspect(&journal, Digest::of_text("plan")).unwrap();
        let action = inspection.actions[0].clone();
        journal
            .append(
                "2026-08-22T12:00:02Z",
                JournalEvent::AdmissionNonceConsumed {
                    operation_id: Id::new("operation-1").unwrap(),
                    nonce_digest: Digest::of_text("new-fact"),
                },
            )
            .unwrap();
        let error = inspection
            .apply(
                &mut journal,
                &action.action_id,
                action.destructive_authorization_id.as_ref().unwrap(),
            )
            .unwrap_err();
        assert_eq!(error.code, HostControlErrorCode::DestructiveRefused);
    }
}
