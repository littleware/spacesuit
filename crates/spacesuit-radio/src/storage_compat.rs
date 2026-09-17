//! Storage-only decoding for installations predating the provider v5 boundary.
//!
//! Convert only named contract fields, never recursively rewrite user content,
//! attachment payloads, Controller receipts, or encrypted spool identities.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use spacesuit_agent_session::decode_strict_json;
use spacesuit_core::configuration::Digest;

use crate::contract::{CONTRACT_VERSION, RETAINED_INGRESS_VERSION};
use crate::{
    ProviderInboundEnvelope, ProviderOutboundEnvelope, RadioError, RadioErrorCode, RadioId,
};

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct LegacyLifecycleProfile {
    pub project_id: RadioId,
    pub runtime_id: RadioId,
    pub profile_id: RadioId,
    pub profile_generation: u64,
    pub environment_id: RadioId,
    pub plan_fingerprint: Digest,
    pub resource_set_fingerprint: Digest,
    pub environment_credential_ref: RadioId,
}

fn invalid() -> RadioError {
    RadioError::new(
        RadioErrorCode::Integrity,
        false,
        "stored provider record is corrupt or unsupported",
    )
}

fn rename(value: &mut Value, old: &str, new: &str) -> Result<(), RadioError> {
    let object = value.as_object_mut().ok_or_else(invalid)?;
    if object.contains_key(new) {
        return Err(invalid());
    }
    if let Some(field) = object.remove(old) {
        object.insert(new.to_owned(), field);
    }
    Ok(())
}

fn identity(value: &mut Value) -> Result<(), RadioError> {
    if value.get("provider").and_then(Value::as_str) != Some("slack") {
        return Err(invalid());
    }
    rename(value, "provider", "providerKind")
}

fn principal_and_conversation(value: &mut Value) -> Result<(), RadioError> {
    identity(
        value
            .pointer_mut("/principal/provider")
            .ok_or_else(invalid)?,
    )?;
    identity(
        value
            .pointer_mut("/conversation/provider")
            .ok_or_else(invalid)?,
    )
}

fn source(value: &mut Value) -> Result<(), RadioError> {
    let source = match value.get("actionSource").and_then(Value::as_str) {
        Some("ordinary-message") => "ordinary-message",
        Some("leading-app-mention") => "text-command",
        Some("controller-authored-interaction") => "hub-authored-interaction",
        _ => return Err(invalid()),
    };
    value["actionSource"] = json!(source);
    Ok(())
}

fn action(value: &mut Value) -> Result<(), RadioError> {
    // These are the only variant fields whose spelling changed from v3.
    for (old, new) in [
        ("model_id", "modelId"),
        ("job_id", "jobId"),
        ("interaction_correlation_ref", "interactionCorrelationRef"),
    ] {
        rename(value, old, new)?;
    }
    Ok(())
}

pub(crate) fn ingress(mut value: Value) -> Result<ProviderInboundEnvelope, RadioError> {
    if value.get("contractVersion").and_then(Value::as_str) == Some("4.0.0") {
        value["contractVersion"] = json!(CONTRACT_VERSION);
    }
    if value.get("contractVersion").and_then(Value::as_str) == Some("3.0.0") {
        if value.get("interactionCorrelationRef").is_some() {
            return Err(invalid());
        }
        principal_and_conversation(&mut value)?;
        source(&mut value)?;
        action(value.get_mut("action").ok_or_else(invalid)?)?;
        let tokenless_hub = value["actionSource"] == "hub-authored-interaction"
            && value["action"].get("interactionCorrelationRef").is_none();
        // Retained admission is not new provider authority. Dispatch separately
        // requires its original Settings stamp or exact lifecycle target.
        value["contractVersion"] = json!(if tokenless_hub {
            RETAINED_INGRESS_VERSION
        } else {
            CONTRACT_VERSION
        });
    }
    ProviderInboundEnvelope::from_stored_json(&value)
}

pub(crate) fn outbound(mut value: Value) -> Result<ProviderOutboundEnvelope, RadioError> {
    if value.get("contractVersion").and_then(Value::as_str) == Some("4.0.0") {
        // Version is outside the content digest. Current decoding verifies the
        // unchanged original presentation, coordinates and digest together.
        value["contractVersion"] = json!(CONTRACT_VERSION);
    }
    if value.get("contractVersion").and_then(Value::as_str) != Some("3.0.0") {
        return ProviderOutboundEnvelope::from_json(&value);
    }
    // Authenticate original serialized presentation/conversation bytes before
    // changing their field spelling. The original spool record remains intact.
    let original = Digest::of_json(&json!({
        "presentationId": value["presentationId"], "jobId": value["jobId"],
        "commandId": value.get("commandId"), "correlationId": value["correlationId"],
        "conversation": value["conversation"], "presentation": value["presentation"],
        "notificationHint": value["notificationHint"],
    }))
    .map_err(|_| invalid())?;
    if value.get("contentDigest") != Some(&json!(original)) {
        return Err(invalid());
    }
    identity(
        value
            .pointer_mut("/conversation/provider")
            .ok_or_else(invalid)?,
    )?;
    let presentation = value.get_mut("presentation").ok_or_else(invalid)?;
    for (old, new) in [
        ("selected_model_id", "selectedModelId"),
        ("interaction_correlation_ref", "interactionCorrelationRef"),
        (
            "steer_interaction_correlation_ref",
            "steerInteractionCorrelationRef",
        ),
        (
            "interrupt_interaction_correlation_ref",
            "interruptInteractionCorrelationRef",
        ),
    ] {
        rename(presentation, old, new)?;
    }
    value["contractVersion"] = json!(CONTRACT_VERSION);
    value["contentDigest"] = json!(
        Digest::of_json(&json!({
            "presentationId": value["presentationId"], "jobId": value["jobId"],
            "commandId": value.get("commandId"), "correlationId": value["correlationId"],
            "conversation": value["conversation"], "presentation": value["presentation"],
            "notificationHint": value["notificationHint"],
        }))
        .map_err(|_| invalid())?
    );
    ProviderOutboundEnvelope::from_json(&value)
}

#[derive(Clone, Copy)]
pub(crate) enum MetadataKind {
    Radio,
    Hub,
    PendingAttachment,
}

pub(crate) fn metadata(bytes: &[u8], kind: MetadataKind) -> Result<Value, RadioError> {
    let mut value: Value = decode_strict_json(bytes).map_err(|_| invalid())?;
    let (old, current) = match kind {
        MetadataKind::Radio => ("spacesuit.radio-state/v1", "spacesuit.radio-state/v2"),
        MetadataKind::Hub => ("1.0.0", "3.0.0"),
        MetadataKind::PendingAttachment => (
            "spacesuit.radio-pending-attachment/v1",
            "spacesuit.radio-pending-attachment/v2",
        ),
    };
    match value.get("version").and_then(Value::as_str) {
        Some("4.0.0") if matches!(kind, MetadataKind::Hub) => return Ok(value),
        Some(version) if version == current => return migrate_hub_inventory(value, kind),
        Some("2.0.0") if matches!(kind, MetadataKind::Hub) => {
            value["version"] = json!(current);
            return migrate_hub_inventory(value, kind);
        }
        Some(version) if version == old => {}
        _ => return Err(invalid()),
    }
    match kind {
        MetadataKind::Radio => {
            identity(value.pointer_mut("/binding/provider").ok_or_else(invalid)?)?
        }
        MetadataKind::Hub => {
            if let Some(jobs) = value.get_mut("creationJobs") {
                for job in jobs.as_array_mut().ok_or_else(invalid)? {
                    identity(job.get_mut("provider").ok_or_else(invalid)?)?;
                }
            }
        }
        MetadataKind::PendingAttachment => {
            let intent = value.get_mut("intent").ok_or_else(invalid)?;
            if intent.get("version").and_then(Value::as_str)
                != Some("spacesuit.radio-attachment-intent/v1")
            {
                return Err(invalid());
            }
            principal_and_conversation(intent)?;
            source(intent)?;
            intent["version"] = json!("spacesuit.radio-attachment-intent/v2");
        }
    }
    value["version"] = json!(current);
    migrate_hub_inventory(value, kind)
}

/// Preserve the original ordered serde encoding of an admitted Settings stamp.
/// This is deliberately limited to the two historical selection actions and
/// the sole supported historical provider profile.
pub(crate) fn settings_v4_digest(
    binding: &crate::RadioBinding,
    route: &crate::DriverRouteBinding,
    thread_generation: u64,
    capabilities: &crate::AcceptedProviderCapabilities,
    revision: u64,
    action: &crate::InboundAction,
) -> Result<Digest, RadioError> {
    let bytes = serde_json::to_string(&(
        "spacesuit.native-settings/v2",
        binding,
        route,
        thread_generation,
        capabilities,
        revision,
        action,
    ))
    .map_err(|_| invalid())?;
    // Only the capability record carries contractVersion in this closed tuple.
    let bytes = bytes.replacen(
        "\"contractVersion\":\"5.0.0\"",
        "\"contractVersion\":\"4.0.0\"",
        1,
    );
    Ok(Digest::of_bytes(bytes.as_bytes()))
}

pub(crate) fn settings_digest(
    binding: &crate::RadioBinding,
    route: &crate::DriverRouteBinding,
    thread_generation: u64,
    capabilities: &crate::AcceptedProviderCapabilities,
    revision: u64,
    action: &crate::InboundAction,
) -> Result<Digest, RadioError> {
    if binding.provider.provider_kind.as_str() != "slack"
        || capabilities.provider != binding.provider
        || capabilities.ingress_transport != crate::IngressTransport::OutboundSession
        || !matches!(
            action,
            crate::InboundAction::SetModel { .. } | crate::InboundAction::SetEffort { .. }
        )
    {
        return Err(invalid());
    }
    let provider = serde_json::to_string(&binding.provider)
        .map_err(|_| invalid())?
        .replacen("\"providerKind\":", "\"provider\":", 1);
    let binding = serde_json::to_string(binding)
        .map_err(|_| invalid())?
        .replacen("\"providerKind\":", "\"provider\":", 1);
    let limits = serde_json::to_string(&capabilities.limits)
        .map_err(|_| invalid())?
        .replacen(
            "\"maxSpoolBytesPerAttachment\":",
            "\"maxSpoolBytesPerBinding\":",
            1,
        );
    let route = serde_json::to_string(route).map_err(|_| invalid())?;
    let action = serde_json::to_string(action)
        .map_err(|_| invalid())?
        .replacen("\"modelId\":", "\"model_id\":", 1);
    let actions = r#"["message","new-thread","fork-thread","status","archive-thread","delete-thread","list-models","set-model","set-effort","steer","interrupt","cancel","inner-approval-response","request-user-input-response"]"#;
    let capabilities = format!(
        "{{\"contractVersion\":\"3.0.0\",\"provider\":{provider},\"transport\":\"provider-outbound-session\",\"actions\":{actions},\"interactiveComponents\":\"controller-authored-signed-correlation\",\"historyReconciliation\":true,\"attachments\":true,\"notifications\":\"provider-best-effort\",\"limits\":{limits}}}"
    );
    Ok(Digest::of_bytes(format!(
        "[\"spacesuit.native-settings/v1\",{binding},{route},{thread_generation},{capabilities},{revision},{action}]"
    ).as_bytes()))
}

/// Existing creation identities and signed progress controls retain their
/// original domain bytes across a metadata upgrade.
#[cfg(unix)]
pub(crate) fn creation_provider_identity(
    provider: &crate::ProviderIdentity,
) -> Result<Value, RadioError> {
    let mut value = serde_json::to_value(provider).map_err(|_| invalid())?;
    if provider.provider_kind.as_str() == "slack" {
        let object = value.as_object_mut().ok_or_else(invalid)?;
        let kind = object.remove("providerKind").ok_or_else(invalid)?;
        object.insert("provider".into(), kind);
    }
    Ok(value)
}

// Remove only the obsolete projection. Admitted jobs keep their original
// request versions, target revisions, receipts and delivery identities.
fn migrate_hub_inventory(mut value: Value, kind: MetadataKind) -> Result<Value, RadioError> {
    if !matches!(kind, MetadataKind::Hub) {
        return Ok(value);
    }
    let profiles = value
        .as_object_mut()
        .ok_or_else(invalid)?
        .remove("lifecycleProfiles")
        .ok_or_else(invalid)?;
    let profiles: std::collections::BTreeMap<RadioId, LegacyLifecycleProfile> =
        serde_json::from_value(profiles).map_err(|_| invalid())?;
    let mut credentials = std::collections::BTreeSet::new();
    if profiles.len() > 256
        || profiles.iter().any(|(id, p)| {
            id != &p.environment_id
                || p.profile_generation == 0
                || value
                    .get("projects")
                    .and_then(|projects| projects.get(p.project_id.as_str()))
                    .is_none()
                || value
                    .get("environments")
                    .and_then(|environments| environments.get(id.as_str()))
                    .is_some_and(|environment| {
                        environment.get("projectId") != Some(&json!(p.project_id))
                    })
                || !credentials.insert(&p.environment_credential_ref)
        })
    {
        return Err(invalid());
    }
    value["version"] = json!(crate::HUB_STATE_VERSION);
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actual_v4_records_recover_privately_and_reject_tampering() {
        let original: Value =
            serde_json::from_str(include_str!("fixtures/provider-v4.json")).unwrap();
        assert!(ProviderInboundEnvelope::from_json(&original["inbound"]).is_err());
        assert!(ProviderOutboundEnvelope::from_json(&original["outbound"]).is_err());
        let inbound = serde_json::to_value(ingress(original["inbound"].clone()).unwrap()).unwrap();
        let outbound =
            serde_json::to_value(super::outbound(original["outbound"].clone()).unwrap()).unwrap();
        let mut expected = original.clone();
        expected["inbound"]["contractVersion"] = json!(CONTRACT_VERSION);
        expected["outbound"]["contractVersion"] = json!(CONTRACT_VERSION);
        assert_eq!(inbound, expected["inbound"]);
        assert_eq!(outbound, expected["outbound"]);
        let mut tampered = original["outbound"].clone();
        tampered["presentation"]["text"] = json!("changed after admission");
        assert!(super::outbound(tampered).is_err());
    }

    fn historical() -> Value {
        // Captured with the unmodified PR 86 baseline serializer, not generated
        // from the current implementation or its conversion code.
        serde_json::from_str(include_str!("fixtures/provider-v3.json")).unwrap()
    }

    // TC-CON-RADIO-001: storage compatibility does not admit old live input.
    #[test]
    fn retained_v3_work_preserves_logical_identity_and_current_wire_is_strict() {
        let original = historical()["inbound"].clone();
        assert!(ProviderInboundEnvelope::from_json(&original).is_err());
        let recovered = ingress(original.clone()).unwrap();
        let current = serde_json::to_value(&recovered).unwrap();
        for key in [
            "jobId",
            "deliveryId",
            "messageId",
            "correlationId",
            "receivedAt",
            "providerTimestamp",
            "contentDigest",
        ] {
            assert_eq!(current[key], original[key]);
        }
        assert_eq!(
            current["action"],
            json!({"kind":"set-model","modelId":"model-1"})
        );
        assert!(crate::contract::schema_accepts(
            "ProviderInboundEnvelope",
            &current
        ));
        assert_eq!(ingress(current).unwrap(), recovered);
        let mut crossed = original.clone();
        crossed["principal"]["provider"]["providerKind"] = json!("slack");
        assert!(ingress(crossed).is_err());
        let mut crossed = original;
        crossed["action"]["modelId"] = json!("model-1");
        assert!(ingress(crossed).is_err());
    }

    // TC-CON-RADIO-001: authenticate the historical digest before translation.
    #[test]
    fn retained_v3_outbound_preserves_controls_and_verifies_original_digest() {
        let original = historical()["outbound"].clone();
        assert!(ProviderOutboundEnvelope::from_json(&original).is_err());
        let recovered = outbound(original.clone()).unwrap();
        let current = serde_json::to_value(&recovered).unwrap();
        for key in [
            "presentationId",
            "jobId",
            "commandId",
            "correlationId",
            "notificationHint",
        ] {
            assert_eq!(current[key], original[key]);
        }
        assert_eq!(
            current["presentation"]["text"],
            original["presentation"]["text"]
        );
        assert_eq!(
            current["presentation"]["interruptInteractionCorrelationRef"],
            original["presentation"]["interrupt_interaction_correlation_ref"]
        );
        assert_ne!(current["contentDigest"], original["contentDigest"]);
        assert!(crate::contract::schema_accepts(
            "ProviderOutboundEnvelope",
            &current
        ));
        assert_eq!(outbound(current).unwrap(), recovered);
        let mut corrupted = original;
        corrupted["presentation"]["text"] = json!("changed after persistence");
        assert!(outbound(corrupted).is_err());
    }

    #[test]
    fn retained_tokenless_hub_control_remains_private_admitted_work() {
        let mut original = historical()["inbound"].clone();
        original["actionSource"] = json!("controller-authored-interaction");
        let recovered = ingress(original).unwrap();
        assert!(recovered.is_retained_hub_action());
        let stored = serde_json::to_value(&recovered).unwrap();
        assert!(ProviderInboundEnvelope::from_json(&stored).is_err());
        assert_eq!(ingress(stored).unwrap(), recovered);
    }
    #[test]
    fn historical_attachment_keeps_owned_targets_and_private_payload_bytes() {
        let original: Value =
            serde_json::from_str(include_str!("fixtures/attachment-v1.json")).unwrap();
        let record = crate::attachment::PendingAttachmentRecord::from_bytes(
            &serde_json::to_vec(&original).unwrap(),
        )
        .unwrap();
        let current: Value = serde_json::from_slice(&record.to_bytes().unwrap()).unwrap();
        for field in [
            "jobId",
            "deliveryId",
            "messageId",
            "correlationId",
            "receivedAt",
            "providerTimestamp",
            "text",
            "attachments",
            "contentDigest",
            "providerPayload",
        ] {
            assert_eq!(
                current["intent"][field], original["intent"][field],
                "{field}"
            );
        }
        assert_eq!(current["targets"], original["targets"]);
        assert_eq!(current["version"], "spacesuit.radio-pending-attachment/v2");
        assert_eq!(
            crate::attachment::PendingAttachmentRecord::from_bytes(&record.to_bytes().unwrap())
                .unwrap()
                .to_bytes()
                .unwrap(),
            record.to_bytes().unwrap()
        );
        let mut mixed = original;
        mixed["intent"]["version"] = json!("spacesuit.radio-attachment-intent/v2");
        assert!(
            crate::attachment::PendingAttachmentRecord::from_bytes(
                &serde_json::to_vec(&mixed).unwrap()
            )
            .is_err()
        );
    }
}
