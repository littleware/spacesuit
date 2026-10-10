use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

use super::{ConfigurationError, Digest};
use crate::configuration::error::ErrorCode;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum TargetKind {
    Path,
    Port,
    Socket,
    Namespace,
    ResourceName,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum TargetAccess {
    ReadOnly,
    ReadWrite,
    Create,
    Exclusive,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum CaseMode {
    Sensitive,
    Insensitive,
    ProviderDefined,
}

/// A component-owned target claim before global collision validation.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetClaim {
    pub claim_id: String,
    pub owner_module: String,
    pub target_kind: TargetKind,
    pub normalized_target: String,
    pub access: TargetAccess,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub case_mode: Option<CaseMode>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RedactedTargetClaim {
    pub claim_id_digest: Digest,
    pub owner_module: String,
    pub target_kind: TargetKind,
    pub target_class: TargetClass,
    pub normalized_target_digest: Digest,
    pub access: TargetAccess,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub case_mode: Option<CaseMode>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum TargetClass {
    EnvironmentOrPublic,
    HostPrivate,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum TargetCollisionClass {
    Exact,
    CaseEquivalent,
    Ancestor,
    Descendant,
    Reserved,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetCollision {
    pub first_claim_id_digest: Digest,
    pub first_owner: String,
    pub second_claim_id_digest: Digest,
    pub second_owner: String,
    pub first_target_digest: Digest,
    pub second_target_digest: Digest,
    pub class: TargetCollisionClass,
}

struct ComparableClaim<'a> {
    claim: &'a TargetClaim,
    target: String,
    comparison_target: String,
    reserved: bool,
}

/// Normalize all claims together, reject every collision, then emit only digests.
pub fn compile_target_claims(
    claims: &[TargetClaim],
    reserved: &[TargetClaim],
) -> Result<Vec<RedactedTargetClaim>, ConfigurationError> {
    let mut comparable = Vec::with_capacity(claims.len() + reserved.len());
    for (claim, is_reserved) in claims
        .iter()
        .map(|claim| (claim, false))
        .chain(reserved.iter().map(|claim| (claim, true)))
    {
        validate_claim(claim)?;
        let target = normalize_target(claim);
        let comparison_target = comparison_target(claim, &target);
        comparable.push(ComparableClaim {
            claim,
            target,
            comparison_target,
            reserved: is_reserved,
        });
    }
    comparable.sort_by(|left, right| {
        (
            left.claim.target_kind,
            &left.comparison_target,
            &left.claim.claim_id,
        )
            .cmp(&(
                right.claim.target_kind,
                &right.comparison_target,
                &right.claim.claim_id,
            ))
    });

    let mut collisions = Vec::new();
    for (index, first) in comparable.iter().enumerate() {
        for second in &comparable[index + 1..] {
            if first.claim.target_kind != second.claim.target_kind {
                break;
            }
            if let Some(class) = collision_class(first, second) {
                collisions.push(TargetCollision {
                    first_claim_id_digest: Digest::of_text(&first.claim.claim_id),
                    first_owner: first.claim.owner_module.clone(),
                    second_claim_id_digest: Digest::of_text(&second.claim.claim_id),
                    second_owner: second.claim.owner_module.clone(),
                    first_target_digest: Digest::of_text(&first.target),
                    second_target_digest: Digest::of_text(&second.target),
                    class,
                });
            }
        }
    }
    if !collisions.is_empty() {
        collisions.sort_by(|left, right| {
            (
                left.class,
                &left.first_claim_id_digest,
                &left.second_claim_id_digest,
            )
                .cmp(&(
                    right.class,
                    &right.first_claim_id_digest,
                    &right.second_claim_id_digest,
                ))
        });
        let report = serde_json::to_string(&collisions).map_err(|_| {
            ConfigurationError::schema(
                "/targetClaims",
                "target collision report could not be serialized",
            )
        })?;
        return Err(ConfigurationError::new(
            ErrorCode::TargetCollision,
            "/targetClaims",
            format!("global target collisions: {report}"),
            false,
        ));
    }

    let mut emitted: Vec<_> = comparable
        .into_iter()
        .filter(|claim| !claim.reserved)
        .map(|claim| RedactedTargetClaim {
            claim_id_digest: Digest::of_text(&claim.claim.claim_id),
            owner_module: claim.claim.owner_module.clone(),
            target_kind: claim.claim.target_kind,
            target_class: match claim.claim.target_kind {
                TargetKind::Path | TargetKind::Socket => TargetClass::HostPrivate,
                TargetKind::Port | TargetKind::Namespace | TargetKind::ResourceName => {
                    TargetClass::EnvironmentOrPublic
                }
            },
            normalized_target_digest: Digest::of_text(&claim.target),
            access: claim.claim.access,
            case_mode: claim.claim.case_mode,
        })
        .collect();
    emitted.sort_by(|left, right| {
        (
            left.target_kind,
            &left.normalized_target_digest,
            &left.claim_id_digest,
        )
            .cmp(&(
                right.target_kind,
                &right.normalized_target_digest,
                &right.claim_id_digest,
            ))
    });
    Ok(emitted)
}

fn validate_claim(claim: &TargetClaim) -> Result<(), ConfigurationError> {
    if claim.claim_id.trim().is_empty()
        || claim.owner_module.trim().is_empty()
        || claim.normalized_target.trim().is_empty()
    {
        return Err(ConfigurationError::schema(
            "/targetClaims",
            "target claim identity, owner, and normalized target must be non-empty",
        ));
    }
    if claim.normalized_target.chars().any(char::is_control) {
        return Err(ConfigurationError::schema(
            "/targetClaims",
            "normalized target contains a control character",
        ));
    }
    if matches!(claim.target_kind, TargetKind::Path | TargetKind::Socket) {
        let segments: BTreeSet<_> = claim
            .normalized_target
            .split(['/', '\\'])
            .filter(|segment| !segment.is_empty())
            .collect();
        if segments.contains(".") || segments.contains("..") {
            return Err(ConfigurationError::schema(
                "/targetClaims",
                "normalized path target contains traversal",
            ));
        }
    }
    Ok(())
}

fn normalize_target(claim: &TargetClaim) -> String {
    let normalized: String = claim.normalized_target.nfc().collect();
    if !matches!(claim.target_kind, TargetKind::Path | TargetKind::Socket) {
        return normalized;
    }
    let mut result = String::with_capacity(normalized.len());
    let mut previous_separator = false;
    for character in normalized.chars() {
        let separator = matches!(character, '/' | '\\');
        if separator {
            if !previous_separator || result.len() < 2 {
                result.push('/');
            }
        } else {
            result.push(character);
        }
        previous_separator = separator;
    }
    while result.len() > 1 && result.ends_with('/') {
        result.pop();
    }
    result
}

fn comparison_target(claim: &TargetClaim, target: &str) -> String {
    match claim.case_mode.unwrap_or(CaseMode::ProviderDefined) {
        CaseMode::Sensitive => target.to_owned(),
        CaseMode::Insensitive | CaseMode::ProviderDefined => target.to_lowercase(),
    }
}

fn collision_class(
    first: &ComparableClaim<'_>,
    second: &ComparableClaim<'_>,
) -> Option<TargetCollisionClass> {
    if first.comparison_target == second.comparison_target {
        if first.reserved || second.reserved {
            return Some(TargetCollisionClass::Reserved);
        }
        if first.target == second.target {
            return Some(TargetCollisionClass::Exact);
        }
        return Some(TargetCollisionClass::CaseEquivalent);
    }
    if !matches!(
        first.claim.target_kind,
        TargetKind::Path | TargetKind::Socket
    ) {
        return None;
    }
    let first_prefix = format!("{}/", first.comparison_target);
    let second_prefix = format!("{}/", second.comparison_target);
    if second.comparison_target.starts_with(&first_prefix) {
        return Some(if first.reserved || second.reserved {
            TargetCollisionClass::Reserved
        } else {
            TargetCollisionClass::Ancestor
        });
    }
    if first.comparison_target.starts_with(&second_prefix) {
        return Some(if first.reserved || second.reserved {
            TargetCollisionClass::Reserved
        } else {
            TargetCollisionClass::Descendant
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{CaseMode, TargetAccess, TargetClaim, TargetKind, compile_target_claims};

    fn path(id: &str, target: &str, case_mode: CaseMode) -> TargetClaim {
        TargetClaim {
            claim_id: id.to_owned(),
            owner_module: "fixture".to_owned(),
            target_kind: TargetKind::Path,
            normalized_target: target.to_owned(),
            access: TargetAccess::ReadWrite,
            case_mode: Some(case_mode),
        }
    }

    #[test]
    fn claims_are_order_independent() {
        let a = path("a", "/workspace/a", CaseMode::Sensitive);
        let b = path("b", "/workspace/b", CaseMode::Sensitive);
        assert_eq!(
            compile_target_claims(&[a.clone(), b.clone()], &[]),
            compile_target_claims(&[b, a], &[])
        );
    }

    #[test]
    fn ancestor_and_case_collisions_fail() {
        let mut ancestor = path("a", "C:\\Work", CaseMode::Insensitive);
        ancestor.owner_module = "workspace".to_owned();
        let mut descendant = path("b", "c:/work/project", CaseMode::Insensitive);
        descendant.owner_module = "projections".to_owned();
        let error = compile_target_claims(&[ancestor, descendant], &[])
            .expect_err("ancestor target must collide");
        assert_eq!(error.code.as_str(), "CFG_TARGET_COLLISION");
        assert!(error.message.contains("workspace"));
        assert!(error.message.contains("projections"));
        assert!(error.message.contains("ancestor"));
        assert!(!error.message.contains("C:\\Work"));
    }

    #[test]
    fn windows_unc_and_unicode_equivalents_collide() {
        let unc_root = path(
            "unc-root",
            "\\\\Server\\Share\\Owner Files",
            CaseMode::Insensitive,
        );
        let unc_child = path(
            "unc-child",
            "//server/share/owner files/project",
            CaseMode::Insensitive,
        );
        assert!(compile_target_claims(&[unc_root, unc_child], &[]).is_err());

        let composed = path("composed", "C:\\Work\\Caf\u{e9}", CaseMode::Sensitive);
        let decomposed = path("decomposed", "C:\\Work\\Cafe\u{301}", CaseMode::Sensitive);
        assert!(compile_target_claims(&[composed, decomposed], &[]).is_err());
    }
}
