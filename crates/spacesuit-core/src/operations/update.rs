use std::str::FromStr;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    configuration::Digest,
    host_control::{
        HostControlError, HostControlErrorCode, Id, Journal, JournalEvent, ProviderDisposition,
        TerminalDisposition,
    },
};

use super::{
    CodexCompatibility, CompatibilityVerdict, ProductBuild, ResolvedSchemaVersions, SchemaSupport,
    current_timestamp,
};

pub const UPDATE_PREVIEW_SCHEMA: &str = "spacesuit.update-preview/v1";
pub const UPDATE_RECEIPT_SCHEMA: &str = "spacesuit.update-receipt/v1";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateAction {
    Apply,
    Rollback,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateCandidate {
    pub product: ProductBuild,
    pub artifact_digest: Digest,
    pub signature_verified: bool,
    pub provenance_verified: bool,
    pub sbom_verified: bool,
    pub compatibility_manifest_verified: bool,
    pub readable_schemas: SchemaSupport,
    pub authority_fingerprint: Digest,
    pub supported_native_codex_versions: Vec<String>,
    pub supported_runtime_codex_versions: Vec<String>,
    pub rollback_supported: bool,
}

impl UpdateCandidate {
    pub fn validate(&self) -> Result<(), HostControlError> {
        self.product.validate()?;
        self.readable_schemas.validate()?;
        if !valid_semver_set(&self.supported_native_codex_versions)
            || !valid_semver_set(&self.supported_runtime_codex_versions)
        {
            return Err(HostControlError::invalid(
                "update Codex compatibility set is invalid or duplicated",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CurrentUpdateState {
    pub product: ProductBuild,
    pub resolved_schemas: ResolvedSchemaVersions,
    pub authority_fingerprint: Digest,
    pub active_codex: Option<CodexCompatibility>,
}

impl CurrentUpdateState {
    fn validate(&self) -> Result<(), HostControlError> {
        self.product.validate()?;
        if let Some(codex) = &self.active_codex
            && codex.verdict != CompatibilityVerdict::Compatible
        {
            return Err(HostControlError::invalid(
                "active Codex update state is not a verified compatible pair",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum UpdateIssue {
    TargetMismatch,
    SchemaIncompatible,
    AuthorityChanged,
    CodexPairIncompatible,
    ArtifactUnverified,
    RollbackUnavailable,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateVerdict {
    Compatible,
    Incompatible,
    Unverified,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdatePreview {
    pub schema: String,
    pub action: UpdateAction,
    pub current_product: ProductBuild,
    pub candidate_product: ProductBuild,
    pub artifact_digest: Digest,
    pub issues: Vec<UpdateIssue>,
    pub verdict: UpdateVerdict,
    pub preview_digest: Digest,
    pub destructive_authorization_id: Option<Id>,
}

impl UpdatePreview {
    pub fn create(
        action: UpdateAction,
        current: &CurrentUpdateState,
        candidate: &UpdateCandidate,
    ) -> Result<Self, HostControlError> {
        current.validate()?;
        candidate.validate()?;
        let mut issues = Vec::new();
        if current.product.target_os != candidate.product.target_os
            || current.product.target_architecture != candidate.product.target_architecture
        {
            issues.push(UpdateIssue::TargetMismatch);
        }
        if !candidate
            .readable_schemas
            .supports(&current.resolved_schemas)
        {
            issues.push(UpdateIssue::SchemaIncompatible);
        }
        if candidate.authority_fingerprint != current.authority_fingerprint {
            issues.push(UpdateIssue::AuthorityChanged);
        }
        if let Some(codex) = &current.active_codex
            && (!candidate
                .supported_native_codex_versions
                .contains(&codex.native_client_version)
                || !candidate
                    .supported_runtime_codex_versions
                    .contains(&codex.environment_runtime_version))
        {
            issues.push(UpdateIssue::CodexPairIncompatible);
        }
        if action == UpdateAction::Rollback && !candidate.rollback_supported {
            issues.push(UpdateIssue::RollbackUnavailable);
        }
        let artifact_verified = candidate.signature_verified
            && candidate.provenance_verified
            && candidate.sbom_verified
            && candidate.compatibility_manifest_verified;
        if !artifact_verified {
            issues.push(UpdateIssue::ArtifactUnverified);
        }
        let verdict = if issues
            .iter()
            .any(|issue| !matches!(issue, UpdateIssue::ArtifactUnverified))
        {
            UpdateVerdict::Incompatible
        } else if !artifact_verified {
            UpdateVerdict::Unverified
        } else {
            UpdateVerdict::Compatible
        };
        let preview_digest = Digest::of_json(&json!({
            "schema": UPDATE_PREVIEW_SCHEMA,
            "action": action,
            "currentProduct": &current.product,
            "candidateProduct": &candidate.product,
            "artifactDigest": &candidate.artifact_digest,
            "issues": &issues,
            "verdict": verdict,
        }))
        .map_err(|_| HostControlError::invalid("update preview could not be canonicalized"))?;
        let destructive_authorization_id = (verdict == UpdateVerdict::Compatible)
            .then(|| Id::new(format!("update-auth:{}", &preview_digest.as_str()[7..])))
            .transpose()?;
        Ok(Self {
            schema: UPDATE_PREVIEW_SCHEMA.to_owned(),
            action,
            current_product: current.product.clone(),
            candidate_product: candidate.product.clone(),
            artifact_digest: candidate.artifact_digest.clone(),
            issues,
            verdict,
            preview_digest,
            destructive_authorization_id,
        })
    }

    pub fn apply(
        &self,
        current: &CurrentUpdateState,
        candidate: &UpdateCandidate,
        authorization_id: &Id,
        journal: &mut Journal,
        executor: &mut impl UpdateExecutor,
    ) -> Result<UpdateReceipt, HostControlError> {
        let current_preview = Self::create(self.action, current, candidate)?;
        if self != &current_preview
            || self.verdict != UpdateVerdict::Compatible
            || self.destructive_authorization_id.as_ref() != Some(authorization_id)
        {
            return Err(HostControlError::destructive_refused());
        }
        let suffix = &self.preview_digest.as_str()[7..39];
        let operation_id = Id::new(format!("update:{suffix}"))?;
        journal.append(
            current_timestamp(),
            JournalEvent::Intent {
                operation_id: operation_id.clone(),
                idempotency_key: Id::new(format!("idempotency:{suffix}"))?,
                intent_digest: self.preview_digest.clone(),
            },
        )?;
        let receipt = match executor.activate(self.action, current, candidate) {
            Ok(receipt) => receipt,
            Err(error) => {
                let partial = error.code == HostControlErrorCode::PartialState;
                journal.append(
                    current_timestamp(),
                    JournalEvent::ProviderObserved {
                        operation_id: operation_id.clone(),
                        disposition: if partial {
                            ProviderDisposition::Partial
                        } else {
                            ProviderDisposition::Failed
                        },
                        receipt_digest: None,
                    },
                )?;
                journal.append(
                    current_timestamp(),
                    JournalEvent::Terminal {
                        operation_id,
                        disposition: if partial {
                            TerminalDisposition::Partial
                        } else {
                            TerminalDisposition::Failed
                        },
                    },
                )?;
                return Err(error);
            }
        };
        if receipt.validate(self, current, candidate).is_err() {
            journal.append(
                current_timestamp(),
                JournalEvent::ProviderObserved {
                    operation_id: operation_id.clone(),
                    disposition: ProviderDisposition::ContractMismatch,
                    receipt_digest: None,
                },
            )?;
            journal.append(
                current_timestamp(),
                JournalEvent::Terminal {
                    operation_id,
                    disposition: TerminalDisposition::Partial,
                },
            )?;
            return Err(HostControlError::partial_state());
        }
        let receipt_digest =
            Digest::of_json(&serde_json::to_value(&receipt).map_err(|_| {
                HostControlError::invalid("update receipt could not be serialized")
            })?)
            .map_err(|_| HostControlError::invalid("update receipt could not be canonicalized"))?;
        journal.append(
            current_timestamp(),
            JournalEvent::ProviderObserved {
                operation_id: operation_id.clone(),
                disposition: ProviderDisposition::Succeeded,
                receipt_digest: Some(receipt_digest),
            },
        )?;
        journal.append(
            current_timestamp(),
            JournalEvent::Terminal {
                operation_id,
                disposition: TerminalDisposition::Succeeded,
            },
        )?;
        Ok(receipt)
    }
}

/// Platform packaging supplies the small atomic artifact activation. It must
/// return `OPS_PARTIAL_STATE` whenever an error may have changed installation
/// state.
pub trait UpdateExecutor {
    fn activate(
        &mut self,
        action: UpdateAction,
        current: &CurrentUpdateState,
        candidate: &UpdateCandidate,
    ) -> Result<UpdateReceipt, HostControlError>;
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateReceipt {
    pub schema: String,
    pub action: UpdateAction,
    pub prior_build_id: Id,
    pub activated_build_id: Id,
    pub artifact_digest: Digest,
    pub completed_at: String,
}

impl UpdateReceipt {
    fn validate(
        &self,
        preview: &UpdatePreview,
        current: &CurrentUpdateState,
        candidate: &UpdateCandidate,
    ) -> Result<(), HostControlError> {
        if self.schema != UPDATE_RECEIPT_SCHEMA
            || self.action != preview.action
            || self.prior_build_id != current.product.build_id
            || self.activated_build_id != candidate.product.build_id
            || self.artifact_digest != candidate.artifact_digest
            || Timestamp::from_str(&self.completed_at).is_err()
        {
            return Err(HostControlError::invalid(
                "update receipt does not match the authorized preview",
            ));
        }
        Ok(())
    }
}

fn valid_semver_set(values: &[String]) -> bool {
    values.iter().all(|value| {
        let parts: Vec<_> = value.split('.').collect();
        parts.len() == 3
            && parts
                .iter()
                .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
    }) && values
        .iter()
        .enumerate()
        .all(|(index, value)| !values[..index].contains(value))
}

#[cfg(test)]
mod tests {
    use crate::{
        configuration::Digest,
        host_control::{
            HostControlError, HostControlErrorCode, Id, Journal, JournalEvent, ProviderDisposition,
            TerminalDisposition, test_support::TestDirectory,
        },
        operations::{
            CurrentUpdateState, ProductBuild, ResolvedSchemaVersions, SchemaSupport,
            TargetArchitecture, TargetOs, UpdateAction, UpdateCandidate, UpdateExecutor,
            UpdateIssue, UpdatePreview, UpdateReceipt, UpdateVerdict,
        },
    };

    fn product(version: &str, build: &str) -> ProductBuild {
        ProductBuild::new(
            version,
            build,
            "a".repeat(40),
            TargetOs::Windows,
            TargetArchitecture::Amd64,
        )
        .unwrap()
    }

    fn current() -> CurrentUpdateState {
        CurrentUpdateState {
            product: product("1.0.0", "build-1"),
            resolved_schemas: ResolvedSchemaVersions::current(),
            authority_fingerprint: Digest::of_text("authority"),
            active_codex: None,
        }
    }

    fn candidate() -> UpdateCandidate {
        UpdateCandidate {
            product: product("1.1.0", "build-2"),
            artifact_digest: Digest::of_text("artifact"),
            signature_verified: true,
            provenance_verified: true,
            sbom_verified: true,
            compatibility_manifest_verified: true,
            readable_schemas: SchemaSupport::current(),
            authority_fingerprint: Digest::of_text("authority"),
            supported_native_codex_versions: vec!["1.2.3".to_owned()],
            supported_runtime_codex_versions: vec!["1.2.3".to_owned()],
            rollback_supported: true,
        }
    }

    struct Executor {
        calls: usize,
    }

    impl UpdateExecutor for Executor {
        fn activate(
            &mut self,
            action: UpdateAction,
            current: &CurrentUpdateState,
            candidate: &UpdateCandidate,
        ) -> Result<UpdateReceipt, HostControlError> {
            self.calls += 1;
            Ok(UpdateReceipt {
                schema: super::UPDATE_RECEIPT_SCHEMA.to_owned(),
                action,
                prior_build_id: current.product.build_id.clone(),
                activated_build_id: candidate.product.build_id.clone(),
                artifact_digest: candidate.artifact_digest.clone(),
                completed_at: "2026-08-22T12:00:00Z".to_owned(),
            })
        }
    }

    struct ForgedReceiptExecutor;

    impl UpdateExecutor for ForgedReceiptExecutor {
        fn activate(
            &mut self,
            action: UpdateAction,
            current: &CurrentUpdateState,
            candidate: &UpdateCandidate,
        ) -> Result<UpdateReceipt, HostControlError> {
            Ok(UpdateReceipt {
                schema: super::UPDATE_RECEIPT_SCHEMA.to_owned(),
                action,
                prior_build_id: current.product.build_id.clone(),
                activated_build_id: Id::new("forged-build").unwrap(),
                artifact_digest: candidate.artifact_digest.clone(),
                completed_at: "2026-08-22T12:00:00Z".to_owned(),
            })
        }
    }

    #[test]
    fn unverified_or_authority_changing_candidates_never_become_applicable() {
        let mut candidate = candidate();
        candidate.signature_verified = false;
        let preview = UpdatePreview::create(UpdateAction::Apply, &current(), &candidate).unwrap();
        assert_eq!(preview.verdict, UpdateVerdict::Unverified);
        assert!(preview.destructive_authorization_id.is_none());

        candidate.signature_verified = true;
        candidate.authority_fingerprint = Digest::of_text("broader-authority");
        let preview = UpdatePreview::create(UpdateAction::Apply, &current(), &candidate).unwrap();
        assert_eq!(preview.verdict, UpdateVerdict::Incompatible);
        assert!(preview.issues.contains(&UpdateIssue::AuthorityChanged));
    }

    #[test]
    fn compatible_exact_preview_is_journaled_and_activated_once() {
        let current = current();
        let candidate = candidate();
        let preview = UpdatePreview::create(UpdateAction::Apply, &current, &candidate).unwrap();
        let directory = TestDirectory::new();
        let mut journal = Journal::open(directory.path().join("journal.jsonl")).unwrap();
        let mut executor = Executor { calls: 0 };
        preview
            .apply(
                &current,
                &candidate,
                preview.destructive_authorization_id.as_ref().unwrap(),
                &mut journal,
                &mut executor,
            )
            .unwrap();
        assert_eq!(executor.calls, 1);
        assert_eq!(journal.records().len(), 3);
    }

    #[test]
    fn changed_candidate_refuses_before_activation() {
        let current = current();
        let candidate = candidate();
        let preview = UpdatePreview::create(UpdateAction::Apply, &current, &candidate).unwrap();
        let mut changed = candidate.clone();
        changed.product.build_id = Id::new("different-build").unwrap();
        let directory = TestDirectory::new();
        let mut journal = Journal::open(directory.path().join("journal.jsonl")).unwrap();
        let mut executor = Executor { calls: 0 };
        let error = preview
            .apply(
                &current,
                &changed,
                preview.destructive_authorization_id.as_ref().unwrap(),
                &mut journal,
                &mut executor,
            )
            .unwrap_err();
        assert_eq!(error.code.as_str(), "OPS_DESTRUCTIVE_REFUSED");
        assert_eq!(executor.calls, 0);
        assert!(journal.records().is_empty());
    }

    #[test]
    fn malformed_post_activation_receipt_is_journaled_as_partial() {
        let current = current();
        let candidate = candidate();
        let preview = UpdatePreview::create(UpdateAction::Apply, &current, &candidate).unwrap();
        let directory = TestDirectory::new();
        let mut journal = Journal::open(directory.path().join("journal.jsonl")).unwrap();
        let error = preview
            .apply(
                &current,
                &candidate,
                preview.destructive_authorization_id.as_ref().unwrap(),
                &mut journal,
                &mut ForgedReceiptExecutor,
            )
            .unwrap_err();
        assert_eq!(error.code, HostControlErrorCode::PartialState);
        assert!(matches!(
            &journal.records()[1].event,
            JournalEvent::ProviderObserved {
                disposition: ProviderDisposition::ContractMismatch,
                ..
            }
        ));
        assert!(matches!(
            &journal.records()[2].event,
            JournalEvent::Terminal {
                disposition: TerminalDisposition::Partial,
                ..
            }
        ));
    }
}
