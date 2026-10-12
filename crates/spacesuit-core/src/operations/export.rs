use serde::{Deserialize, Serialize};
use serde_json::json;

mod archive;
pub use archive::WorkspaceArchive;

use crate::{
    configuration::Digest,
    host_control::{
        HostControlError, HostControlErrorCode, Id, Journal, JournalEvent, OwnershipProof,
        ProviderDisposition, TerminalDisposition, require_exact_ownership,
    },
    workspace::{WorkspaceContract, WorkspaceExport},
};

use super::{
    DurabilityDisposition, DurabilityScope, OperationScope, ResourceObservation, current_timestamp,
};

pub const EXPORT_PREVIEW_SCHEMA: &str = "spacesuit.export-preview/v1";
pub const EXPORT_RECEIPT_SCHEMA: &str = "spacesuit.export-receipt/v1";

/// The exact workspace resource and opaque owner-selected destination that an
/// export adapter may read and write. Paths and content are deliberately not
/// part of the host-control boundary.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExportPreview {
    pub schema: String,
    pub scope: OperationScope,
    pub plan_fingerprint: Digest,
    pub destination_handle: Id,
    pub resource_kind: Id,
    pub workspace_ownership: OwnershipProof,
    pub preview_digest: Digest,
}

impl ExportPreview {
    pub fn create(
        scope: OperationScope,
        plan_fingerprint: Digest,
        destination_handle: Id,
        observations: &[ResourceObservation],
    ) -> Result<Self, HostControlError> {
        if !matches!(scope, OperationScope::Environment { .. }) {
            return Err(HostControlError::invalid(
                "workspace export requires one explicit environment scope",
            ));
        }
        let mut workspaces = observations.iter().filter(|resource| {
            resource.durability.scope == DurabilityScope::Workspace
                || resource
                    .contained_scopes
                    .contains(&DurabilityScope::Workspace)
        });
        let workspace = workspaces.next().ok_or_else(|| {
            HostControlError::invalid("workspace export requires one recorded workspace resource")
        })?;
        if workspaces.next().is_some()
            || (workspace.durability.disposition != DurabilityDisposition::Durable
                && !workspace
                    .contained_scopes
                    .contains(&DurabilityScope::Workspace))
            || !workspace.durability.configured
        {
            return Err(HostControlError::invalid(
                "workspace export requires one configured durable workspace resource",
            ));
        }
        workspace.validate()?;
        let observed = workspace.observed_ownership.as_ref().ok_or_else(|| {
            HostControlError::invalid("workspace export requires fresh ownership observation")
        })?;
        require_exact_ownership(&workspace.recorded_ownership, observed)?;
        let preview_digest = Digest::of_json(&json!({
            "schema": EXPORT_PREVIEW_SCHEMA,
            "scope": &scope,
            "planFingerprint": &plan_fingerprint,
            "destinationHandle": &destination_handle,
            "resourceKind": &workspace.resource_kind,
            "workspaceOwnership": &workspace.recorded_ownership,
        }))
        .map_err(|_| HostControlError::invalid("export preview could not be canonicalized"))?;
        Ok(Self {
            schema: EXPORT_PREVIEW_SCHEMA.to_owned(),
            scope,
            plan_fingerprint,
            destination_handle,
            resource_kind: workspace.resource_kind.clone(),
            workspace_ownership: workspace.recorded_ownership.clone(),
            preview_digest,
        })
    }

    pub fn execution<'a>(
        &'a self,
        current_observations: &'a [ResourceObservation],
        journal: &'a mut Journal,
    ) -> ExportExecution<'a> {
        ExportExecution {
            preview: self,
            current_observations,
            journal,
        }
    }
}

pub struct ExportExecution<'a> {
    preview: &'a ExportPreview,
    current_observations: &'a [ResourceObservation],
    journal: &'a mut Journal,
}

impl ExportExecution<'_> {
    pub fn apply(
        self,
        executor: &mut impl ExportExecutor,
    ) -> Result<ExportReceipt, HostControlError> {
        let current = ExportPreview::create(
            self.preview.scope.clone(),
            self.preview.plan_fingerprint.clone(),
            self.preview.destination_handle.clone(),
            self.current_observations,
        )?;
        if &current != self.preview {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let suffix = &current.preview_digest.as_str()[7..39];
        let operation_id = Id::new(format!("export:{suffix}"))?;
        self.journal.append(
            current_timestamp(),
            JournalEvent::Intent {
                operation_id: operation_id.clone(),
                idempotency_key: Id::new(format!("idempotency:{suffix}"))?,
                intent_digest: current.preview_digest.clone(),
            },
        )?;
        let receipt = match executor.export_if_owned(&current) {
            Ok(receipt) => receipt,
            Err(error) => {
                let partial = error.code == HostControlErrorCode::PartialState;
                self.journal.append(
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
                self.journal.append(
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
        if receipt.validate(&current).is_err() {
            self.journal.append(
                current_timestamp(),
                JournalEvent::ProviderObserved {
                    operation_id: operation_id.clone(),
                    disposition: ProviderDisposition::ContractMismatch,
                    receipt_digest: None,
                },
            )?;
            self.journal.append(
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
                HostControlError::invalid("export receipt could not be serialized")
            })?)
            .map_err(|_| HostControlError::invalid("export receipt could not be canonicalized"))?;
        self.journal.append(
            current_timestamp(),
            JournalEvent::ProviderObserved {
                operation_id: operation_id.clone(),
                disposition: ProviderDisposition::Succeeded,
                receipt_digest: Some(receipt_digest),
            },
        )?;
        self.journal.append(
            current_timestamp(),
            JournalEvent::Terminal {
                operation_id,
                disposition: TerminalDisposition::Succeeded,
            },
        )?;
        Ok(receipt)
    }
}

/// The selected provider/workspace adapter performs one idempotent export to
/// the already resolved opaque destination. If an error may follow mutation,
/// it must return `HostControlError::partial_state()`.
pub trait ExportExecutor {
    fn export_if_owned(
        &mut self,
        preview: &ExportPreview,
    ) -> Result<ExportReceipt, HostControlError>;
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExportReceipt {
    pub schema: String,
    pub preview_digest: Digest,
    pub ownership: OwnershipProof,
    pub export: WorkspaceExport,
}

impl ExportReceipt {
    fn validate(&self, preview: &ExportPreview) -> Result<(), HostControlError> {
        require_exact_ownership(&preview.workspace_ownership, &self.ownership)?;
        let value = serde_json::to_value(&self.export)
            .map_err(|_| HostControlError::invalid("workspace export could not be serialized"))?;
        WorkspaceContract::from_json(value)
            .map_err(|_| HostControlError::provider_contract_mismatch())?;
        if self.schema != EXPORT_RECEIPT_SCHEMA
            || self.preview_digest != preview.preview_digest
            || self.export.workspace_id != preview.workspace_ownership.resource_id.as_str()
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        configuration::Digest,
        host_control::{
            HostControlError, HostControlErrorCode, Id, Journal, JournalEvent, OwnershipProof,
            ProviderDisposition, TerminalDisposition, test_support::TestDirectory,
        },
        operations::{
            DurabilityDecision, DurabilityDisposition, DurabilityScope, ExportExecutor,
            ExportPreview, ExportReceipt, OperationScope, ResourceActivity, ResourceObservation,
        },
        workspace::{ExportDestinationKind, WorkspaceExport},
    };

    fn observation() -> ResourceObservation {
        let ownership = OwnershipProof {
            owner_id: Id::new("project-1").unwrap(),
            resource_id: Id::new("workspace-1").unwrap(),
            provider_id: Id::new("docker-1").unwrap(),
            creation_nonce: Id::new("nonce-1").unwrap(),
            receipt_digest: Digest::of_text("workspace-receipt"),
        };
        ResourceObservation {
            contained_scopes: Vec::new(),
            resource_kind: Id::new("docker-volume").unwrap(),
            recorded_ownership: ownership.clone(),
            observed_ownership: Some(ownership),
            durability: DurabilityDecision::new(
                DurabilityScope::Workspace,
                DurabilityDisposition::Durable,
                true,
            )
            .unwrap(),
            activity: ResourceActivity::Inactive,
            retained_dependency: false,
            estimated_bytes: Some(100),
        }
    }

    fn preview(observations: &[ResourceObservation]) -> ExportPreview {
        ExportPreview::create(
            OperationScope::Environment {
                project_id: Id::new("project-1").unwrap(),
                environment_id: Id::new("environment-1").unwrap(),
            },
            Digest::of_text("plan"),
            Id::new("destination-1").unwrap(),
            observations,
        )
        .unwrap()
    }

    struct Executor {
        forge: bool,
        calls: usize,
    }

    impl ExportExecutor for Executor {
        fn export_if_owned(
            &mut self,
            preview: &ExportPreview,
        ) -> Result<ExportReceipt, HostControlError> {
            self.calls += 1;
            Ok(ExportReceipt {
                schema: super::EXPORT_RECEIPT_SCHEMA.to_owned(),
                preview_digest: preview.preview_digest.clone(),
                ownership: preview.workspace_ownership.clone(),
                export: WorkspaceExport {
                    export_id: "export-1".to_owned(),
                    workspace_id: if self.forge {
                        "workspace-forged".to_owned()
                    } else {
                        preview.workspace_ownership.resource_id.to_string()
                    },
                    head_ref: "main".to_owned(),
                    head_commit: Some("a".repeat(40)),
                    unborn: false,
                    content_digest: Digest::of_text("export-content"),
                    created_at: "2026-08-22T12:00:00Z".to_owned(),
                    destination_kind: ExportDestinationKind::Bundle,
                },
            })
        }
    }

    #[test]
    fn exact_owned_workspace_export_is_journaled() {
        let observations = vec![observation()];
        let preview = preview(&observations);
        let directory = TestDirectory::new();
        let mut journal = Journal::open(directory.path().join("journal.jsonl")).unwrap();
        let mut executor = Executor {
            forge: false,
            calls: 0,
        };
        let receipt = preview
            .execution(&observations, &mut journal)
            .apply(&mut executor)
            .unwrap();
        assert_eq!(receipt.export.workspace_id, "workspace-1");
        assert_eq!(executor.calls, 1);
        assert_eq!(journal.records().len(), 3);
    }

    #[test]
    fn ownership_change_refuses_before_export() {
        let observations = vec![observation()];
        let preview = preview(&observations);
        let mut changed = observations.clone();
        changed[0]
            .observed_ownership
            .as_mut()
            .unwrap()
            .creation_nonce = Id::new("replacement-nonce").unwrap();
        let directory = TestDirectory::new();
        let mut journal = Journal::open(directory.path().join("journal.jsonl")).unwrap();
        let mut executor = Executor {
            forge: false,
            calls: 0,
        };
        assert!(
            preview
                .execution(&changed, &mut journal)
                .apply(&mut executor)
                .is_err()
        );
        assert_eq!(executor.calls, 0);
        assert!(journal.records().is_empty());
    }

    #[test]
    fn malformed_post_export_receipt_is_journaled_as_partial() {
        let observations = vec![observation()];
        let preview = preview(&observations);
        let directory = TestDirectory::new();
        let mut journal = Journal::open(directory.path().join("journal.jsonl")).unwrap();
        let error = preview
            .execution(&observations, &mut journal)
            .apply(&mut Executor {
                forge: true,
                calls: 0,
            })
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
