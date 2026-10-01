//! Provider-neutral owner requests and transient views. Native response handles
//! stay in the adapter; these records never confer local execution authority.
#[cfg(unix)]
use crate::InboundAction;
use crate::{OpaqueRef, RadioError, RadioErrorCode, RadioId, RemotePrincipal};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const OWNER_REQUEST_CONTRACT_VERSION: &str = "6.0.0";

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInteractionRequest {
    contract_version: String,
    pub request_id: RadioId,
    pub principal: RemotePrincipal,
    pub intent: ProviderInteractionIntent,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum ProviderInteractionIntent {
    Home,
    Navigation {
        interaction_correlation_ref: OpaqueRef,
    },
    NotificationPolicy {
        interaction_correlation_ref: OpaqueRef,
    },
    Settings {
        interaction_correlation_ref: OpaqueRef,
        operation: ProviderSettingsOperation,
    },
    NewTask {
        interaction_correlation_ref: OpaqueRef,
        operation: ProviderCreationOperation,
    },
    ResumeThread {
        requested_thread_id: RadioId,
    },
    StopEnvironment {
        interaction_correlation_ref: OpaqueRef,
    },
    RestartEnvironment {
        interaction_correlation_ref: OpaqueRef,
    },
    DeleteEnvironment {
        interaction_correlation_ref: OpaqueRef,
    },
    RemotePair,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderSetting {
    Model,
    Effort,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum ProviderSettingsOperation {
    Open,
    Select {
        setting: ProviderSetting,
        choice: OpaqueRef,
    },
    Page {
        page: u8,
    },
    Refresh,
    Close,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderCreationContext {
    Global,
    Project,
    Environment,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum ProviderCreationOperation {
    Open {
        context: ProviderCreationContext,
    },
    Change {
        selection: ProviderCreationSelection,
    },
    Refresh {
        selection: ProviderCreationSelection,
    },
    Page {
        selection: ProviderCreationSelection,
        page_correlation: OpaqueRef,
    },
    Submit {
        selection: ProviderCreationSelection,
    },
    Close,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderCreationMode {
    #[default]
    Fresh,
    Reuse,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
#[serde(
    tag = "kind",
    content = "value",
    rename_all = "kebab-case",
    deny_unknown_fields
)]
pub enum ProviderCreationSource {
    #[default]
    Configured,
    Branch(String),
    PullRequest(String),
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderCreationSelection {
    pub project: Option<RadioId>,
    pub mode: ProviderCreationMode,
    pub target: Option<RadioId>,
    pub source: ProviderCreationSource,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub session_name: String,
}

impl ProviderInteractionRequest {
    pub fn new(
        request_id: RadioId,
        principal: RemotePrincipal,
        intent: ProviderInteractionIntent,
    ) -> Result<Self, RadioError> {
        let request = Self {
            contract_version: OWNER_REQUEST_CONTRACT_VERSION.into(),
            request_id,
            principal,
            intent,
        };
        request.validate()?;
        Ok(request)
    }

    pub fn from_json(value: Value) -> Result<Self, RadioError> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct Wire {
            contract_version: String,
            request_id: RadioId,
            principal: RemotePrincipal,
            intent: ProviderInteractionIntent,
        }
        let wire: Wire = serde_json::from_value(value.clone()).map_err(|_| malformed())?;
        if wire.contract_version != OWNER_REQUEST_CONTRACT_VERSION {
            return Err(malformed());
        }
        let request = Self::new(wire.request_id, wire.principal, wire.intent)?;
        // Serde's internally tagged unit variants otherwise ignore extra fields.
        if serde_json::to_value(&request).map_err(|_| malformed())? != value {
            return Err(malformed());
        }
        Ok(request)
    }

    pub(crate) fn validate(&self) -> Result<(), RadioError> {
        if self.contract_version != OWNER_REQUEST_CONTRACT_VERSION {
            return Err(malformed());
        }
        if let ProviderInteractionIntent::NewTask { operation, .. } = &self.intent {
            let selection = match operation {
                ProviderCreationOperation::Change { selection }
                | ProviderCreationOperation::Refresh { selection }
                | ProviderCreationOperation::Page { selection, .. }
                | ProviderCreationOperation::Submit { selection } => Some(selection),
                _ => None,
            };
            if let Some(selection) = selection {
                if selection.session_name.len() > 64
                    || !selection
                        .session_name
                        .bytes()
                        .all(|byte| (b' '..=b'~').contains(&byte))
                    || (selection.mode == ProviderCreationMode::Reuse
                        && !selection.session_name.is_empty())
                {
                    return Err(malformed());
                }
                for token in [&selection.project, &selection.target]
                    .into_iter()
                    .flatten()
                {
                    OpaqueRef::new(token.as_str())?;
                }
                if let ProviderCreationSource::Branch(text)
                | ProviderCreationSource::PullRequest(text) = &selection.source
                    && text.chars().count() > crate::contract::MAX_TEXT_CHARACTERS
                {
                    return Err(malformed());
                }
            }
        }
        Ok(())
    }
}

fn malformed() -> RadioError {
    RadioError::new(
        RadioErrorCode::ProviderInteraction,
        false,
        "Provider owner request has an invalid shape",
    )
}

use crate::HubLifecycleAction;
use spacesuit_core::configuration::Digest;
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProviderLifecycleControl {
    pub delivery_id: RadioId,
    pub job_id: RadioId,
    pub provider: crate::ProviderIdentity,
    pub owner_user_id: RadioId,
    pub route_correlation: RadioId,
    pub action: HubLifecycleAction,
    pub content_digest: Digest,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProviderNavigationRequest {
    pub delivery_id: RadioId,
    pub request_id: RadioId,
    pub provider: crate::ProviderIdentity,
    pub owner_user_id: RadioId,
    pub route_correlation: RadioId,
    pub content_digest: Digest,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProviderNotificationRequest {
    pub delivery_id: RadioId,
    pub provider: crate::ProviderIdentity,
    pub owner_user_id: RadioId,
    pub route_correlation: RadioId,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProviderHomeOpened {
    pub delivery_id: RadioId,
    pub provider: crate::ProviderIdentity,
    pub owner_user_id: RadioId,
}

pub(crate) struct SettingsChoice {
    pub label: String,
    pub value: RadioId,
    pub selected: bool,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum SettingsViewState {
    Loading,
    Ready,
    Pending,
    Unavailable,
}

pub(crate) struct SettingsView<'a> {
    pub current_model: Option<&'a str>,
    pub current_effort: Option<&'a str>,
    pub model_choices: &'a [SettingsChoice],
    pub effort_choices: &'a [SettingsChoice],
    pub page_count: u8,
    pub state: SettingsViewState,
    pub notice: Option<&'a str>,
}

/// Complete transient owner-view boundary. The provider renders these existing
/// bounded records in process; it receives no native response handles or local
/// execution capabilities. Work result envelopes have their own durable wire form.
pub(crate) enum ProviderViewPresentation<'a> {
    MissionControl {
        snapshot: &'a crate::mission_control::MissionControlSnapshot,
        view: &'a crate::mission_control::MissionControlView<'a>,
    },
    Settings {
        correlation: &'a RadioId,
        page: u8,
        view: &'a SettingsView<'a>,
    },
    NewTask {
        correlation: &'a RadioId,
        view: &'a crate::mission_control::MissionControlCreationView<'a>,
    },
    CreationProgress {
        text: &'a str,
    },
}

#[cfg(unix)]
#[derive(Clone)]
pub(crate) struct ProviderAgentControl {
    pub provider: crate::ProviderIdentity,
    pub owner_user_id: RadioId,
    pub route_correlation: Option<RadioId>,
    pub action: ProviderAgentAction,
}

#[cfg(unix)]
pub(crate) trait ProviderAgentControlSource {
    fn provider_control(&self) -> ProviderAgentControl;
}

#[cfg(unix)]
#[derive(Clone)]
pub(crate) enum ProviderAgentAction {
    Dispatch(crate::InboundAction),
    OpenSteer {
        interaction_correlation_ref: OpaqueRef,
    },
    OpenQuestion {
        interaction_correlation_ref: OpaqueRef,
    },
    OpenApproval {
        interaction_correlation_ref: OpaqueRef,
    },
}

#[cfg(unix)]
impl ProviderAgentAction {
    #[cfg(unix)]
    pub(crate) fn steer_interaction_correlation_ref(&self) -> Option<&OpaqueRef> {
        match self {
            Self::OpenSteer {
                interaction_correlation_ref,
                ..
            }
            | Self::Dispatch(InboundAction::Steer {
                interaction_correlation_ref: Some(interaction_correlation_ref),
                ..
            }) => Some(interaction_correlation_ref),
            _ => None,
        }
    }

    #[cfg(unix)]
    pub(crate) fn interrupt_interaction_correlation_ref(&self) -> Option<&OpaqueRef> {
        match self {
            Self::Dispatch(InboundAction::Interrupt {
                interaction_correlation_ref: Some(interaction_correlation_ref),
            }) => Some(interaction_correlation_ref),
            _ => None,
        }
    }

    #[cfg(unix)]
    pub(crate) fn is_active_turn_control(&self) -> bool {
        matches!(
            self,
            Self::OpenSteer { .. }
                | Self::OpenQuestion { .. }
                | Self::OpenApproval { .. }
                | Self::Dispatch(
                    InboundAction::Steer { .. }
                        | InboundAction::Interrupt { .. }
                        | InboundAction::RequestUserInputResponse { .. }
                        | InboundAction::InnerApprovalResponse { .. }
                )
        )
    }
    pub(crate) fn pending_owner_interaction(
        &self,
    ) -> Option<(&OpaqueRef, crate::state::PendingOwnerRequestKind)> {
        use crate::state::PendingOwnerRequestKind;
        match self {
            Self::OpenQuestion {
                interaction_correlation_ref,
            }
            | Self::Dispatch(crate::InboundAction::RequestUserInputResponse {
                interaction_correlation_ref,
                ..
            }) => Some((
                interaction_correlation_ref,
                PendingOwnerRequestKind::Question,
            )),
            Self::OpenApproval {
                interaction_correlation_ref,
            }
            | Self::Dispatch(crate::InboundAction::InnerApprovalResponse {
                interaction_correlation_ref,
                ..
            }) => Some((
                interaction_correlation_ref,
                PendingOwnerRequestKind::Approval,
            )),
            _ => None,
        }
    }
}

#[cfg(unix)]
impl ProviderAgentControlSource for ProviderAgentControl {
    fn provider_control(&self) -> ProviderAgentControl {
        self.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn session_selection_round_trips_and_enforces_provider_bounds() {
        for name in ["", "review", &"a".repeat(64)] {
            let request = ProviderInteractionRequest::new(
                RadioId::new("request").unwrap(),
                RemotePrincipal::owner(
                    crate::ProviderIdentity::new(
                        RadioId::new("provider").unwrap(),
                        RadioId::new("installation").unwrap(),
                        RadioId::new("tenant").unwrap(),
                        RadioId::new("application").unwrap(),
                    ),
                    RadioId::new("owner").unwrap(),
                ),
                ProviderInteractionIntent::NewTask {
                    interaction_correlation_ref: OpaqueRef::new("synthetic-signed-correlation")
                        .unwrap(),
                    operation: ProviderCreationOperation::Submit {
                        selection: ProviderCreationSelection {
                            session_name: name.to_owned(),
                            ..Default::default()
                        },
                    },
                },
            )
            .unwrap();
            let value = serde_json::to_value(&request).unwrap();
            assert!(crate::contract::schema_accepts(
                "ProviderInteractionRequest",
                &value
            ));
            assert_eq!(
                value["intent"]["operation"]["selection"]
                    .get("sessionName")
                    .is_some(),
                !name.is_empty()
            );
            assert_eq!(
                ProviderInteractionRequest::from_json(value.clone()).unwrap(),
                request
            );
            for invalid in [
                "a".repeat(65),
                "line\nbreak".to_owned(),
                "nonascii-é".to_owned(),
            ] {
                let mut changed = value.clone();
                changed["intent"]["operation"]["selection"]["sessionName"] = json!(invalid);
                assert!(!crate::contract::schema_accepts(
                    "ProviderInteractionRequest",
                    &changed
                ));
                assert!(ProviderInteractionRequest::from_json(changed).is_err());
            }
        }
    }

    #[test]
    fn every_owner_workflow_uses_a_bounded_shared_record() {
        let token = OpaqueRef::new("synthetic-signed-correlation").unwrap();
        let selection = ProviderCreationSelection {
            project: Some(RadioId::new(token.as_str()).unwrap()),
            mode: ProviderCreationMode::Reuse,
            target: None,
            source: ProviderCreationSource::Branch(String::new()),
            session_name: String::new(),
        };
        let mut intents = vec![
            ProviderInteractionIntent::Home,
            ProviderInteractionIntent::RemotePair,
            ProviderInteractionIntent::ResumeThread {
                requested_thread_id: RadioId::new("requested-thread").unwrap(),
            },
            ProviderInteractionIntent::Navigation {
                interaction_correlation_ref: token.clone(),
            },
            ProviderInteractionIntent::NotificationPolicy {
                interaction_correlation_ref: token.clone(),
            },
            ProviderInteractionIntent::StopEnvironment {
                interaction_correlation_ref: token.clone(),
            },
            ProviderInteractionIntent::RestartEnvironment {
                interaction_correlation_ref: token.clone(),
            },
            ProviderInteractionIntent::DeleteEnvironment {
                interaction_correlation_ref: token.clone(),
            },
        ];
        for operation in [
            ProviderSettingsOperation::Open,
            ProviderSettingsOperation::Select {
                setting: ProviderSetting::Model,
                choice: token.clone(),
            },
            ProviderSettingsOperation::Select {
                setting: ProviderSetting::Effort,
                choice: token.clone(),
            },
            ProviderSettingsOperation::Page { page: 255 },
            ProviderSettingsOperation::Refresh,
            ProviderSettingsOperation::Close,
        ] {
            intents.push(ProviderInteractionIntent::Settings {
                interaction_correlation_ref: token.clone(),
                operation,
            });
        }
        for operation in [
            ProviderCreationOperation::Open {
                context: ProviderCreationContext::Global,
            },
            ProviderCreationOperation::Change {
                selection: selection.clone(),
            },
            ProviderCreationOperation::Refresh {
                selection: selection.clone(),
            },
            ProviderCreationOperation::Page {
                selection: selection.clone(),
                page_correlation: token.clone(),
            },
            ProviderCreationOperation::Submit { selection },
            ProviderCreationOperation::Close,
        ] {
            intents.push(ProviderInteractionIntent::NewTask {
                interaction_correlation_ref: token.clone(),
                operation,
            });
        }
        let provider = crate::ProviderIdentity::new(
            RadioId::new("synthetic-provider").unwrap(),
            RadioId::new("installation").unwrap(),
            RadioId::new("tenant").unwrap(),
            RadioId::new("application").unwrap(),
        );
        for intent in intents {
            let request = ProviderInteractionRequest::new(
                RadioId::new("request").unwrap(),
                RemotePrincipal::owner(provider.clone(), RadioId::new("owner").unwrap()),
                intent,
            )
            .unwrap();
            let value = serde_json::to_value(&request).unwrap();
            assert!(
                crate::contract::schema_accepts("ProviderInteractionRequest", &value),
                "{value}"
            );
            assert_eq!(
                ProviderInteractionRequest::from_json(value.clone()).unwrap(),
                request
            );
            for pointer in ["/intent", ""] {
                let mut bad = value.clone();
                bad.pointer_mut(pointer).unwrap()["environmentId"] = json!("untrusted-target");
                assert!(ProviderInteractionRequest::from_json(bad.clone()).is_err());
                assert!(!crate::contract::schema_accepts(
                    "ProviderInteractionRequest",
                    &bad
                ));
            }
            if value["intent"]
                .get("operation")
                .is_some_and(Value::is_object)
            {
                let mut bad = value;
                bad["intent"]["operation"]["triggerId"] = json!("native-response-handle");
                assert!(ProviderInteractionRequest::from_json(bad.clone()).is_err());
                assert!(!crate::contract::schema_accepts(
                    "ProviderInteractionRequest",
                    &bad
                ));
            }
        }
    }
}
