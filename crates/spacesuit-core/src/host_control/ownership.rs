use serde::{Deserialize, Serialize};

use crate::configuration::Digest;

use super::{ErrorCategory, HostControlError, HostControlErrorCode, Id};

/// The immutable ownership tuple recorded by the controller and freshly
/// observed through a provider adapter.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OwnershipProof {
    pub owner_id: Id,
    pub resource_id: Id,
    pub provider_id: Id,
    pub creation_nonce: Id,
    pub receipt_digest: Digest,
}

/// Prove that every immutable field agrees before a caller may mutate a
/// resource. Names, labels, and mutable handles are deliberately absent.
pub fn require_exact_ownership(
    recorded: &OwnershipProof,
    observed: &OwnershipProof,
) -> Result<(), HostControlError> {
    if recorded == observed {
        Ok(())
    } else {
        Err(HostControlError::new(
            HostControlErrorCode::OwnershipUnproven,
            ErrorCategory::Policy,
            "recorded and observed immutable ownership do not agree",
            false,
        ))
    }
}

/// Prove that two provider observations belong to successive compute objects
/// in the same locally-created environment lineage. Generation fencing and
/// retained-resource checks remain the caller's responsibility.
pub fn require_same_ownership_lineage(
    recorded: &OwnershipProof,
    replacement: &OwnershipProof,
) -> Result<(), HostControlError> {
    if recorded.owner_id == replacement.owner_id
        && recorded.provider_id == replacement.provider_id
        && recorded.creation_nonce == replacement.creation_nonce
    {
        Ok(())
    } else {
        Err(HostControlError::new(
            HostControlErrorCode::OwnershipUnproven,
            ErrorCategory::Policy,
            "recorded and replacement ownership do not share one environment lineage",
            false,
        ))
    }
}

#[cfg(test)]
mod tests {
    use crate::configuration::Digest;

    use super::{Id, OwnershipProof, require_exact_ownership, require_same_ownership_lineage};

    fn proof() -> OwnershipProof {
        OwnershipProof {
            owner_id: Id::new("project-1").unwrap(),
            resource_id: Id::new("resource-1").unwrap(),
            provider_id: Id::new("provider-1").unwrap(),
            creation_nonce: Id::new("nonce-1").unwrap(),
            receipt_digest: Digest::of_text("receipt"),
        }
    }

    #[test]
    fn every_immutable_field_must_match() {
        let recorded = proof();
        assert!(require_exact_ownership(&recorded, &recorded).is_ok());

        let mut forged = proof();
        forged.creation_nonce = Id::new("nonce-2").unwrap();
        let error = require_exact_ownership(&recorded, &forged).unwrap_err();
        assert_eq!(error.code.as_str(), "OPS_OWNERSHIP_UNPROVEN");
    }

    #[test]
    fn replacement_lineage_preserves_owner_provider_and_creation_nonce() {
        let recorded = proof();
        let mut replacement = proof();
        replacement.resource_id = Id::new("resource-2").unwrap();
        replacement.receipt_digest = Digest::of_text("replacement-receipt");
        assert!(require_same_ownership_lineage(&recorded, &replacement).is_ok());

        replacement.creation_nonce = Id::new("nonce-2").unwrap();
        assert!(require_same_ownership_lineage(&recorded, &replacement).is_err());
    }

    #[test]
    fn ownership_contract_is_closed_and_camel_case() {
        let value = serde_json::to_value(proof()).unwrap();
        assert!(value.get("ownerId").is_some());
        assert!(value.get("owner_id").is_none());
        let mut forged = value;
        forged["label"] = serde_json::json!("matching-name");
        assert!(serde_json::from_value::<OwnershipProof>(forged).is_err());
    }
}
