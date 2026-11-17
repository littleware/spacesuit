use super::*;
use crate::{ConversationRole, DriverConversationMessage};

fn message_digest(
    role: ConversationRole,
    final_response: bool,
    text: &BoundedText,
) -> Result<Digest, RadioError> {
    Digest::of_json(&serde_json::json!([role, final_response, text]))
        .map_err(|_| integrity("native message digest failed"))
}

impl<D: CodexDriverPort> RadioController<D> {
    pub(super) fn stage_conversation_messages(
        &mut self,
        at: &RadioTimestamp,
    ) -> Result<Vec<ProviderOutboundEnvelope>, RadioError> {
        let mut output = Vec::new();
        for message in self.driver.take_conversation_messages() {
            output.extend(self.stage_conversation_message(message, at)?);
        }
        Ok(output)
    }

    pub(super) fn stage_conversation_message(
        &mut self,
        message: DriverConversationMessage,
        at: &RadioTimestamp,
    ) -> Result<Option<ProviderOutboundEnvelope>, RadioError> {
        validate_controller_route(&self.core, self.driver.route_binding())?;
        if self.core.binding().codex_thread_ref.as_ref() != Some(&message.thread_ref) {
            return Err(integrity(
                "native conversation message crossed its bound thread",
            ));
        }
        let id = stable_id(
            "observation",
            &[
                message.thread_ref.as_str(),
                message.turn_ref.as_str(),
                message.item_ref.as_str(),
                &message.part_index.to_string(),
            ],
        )?;
        let digest = message_digest(message.role, message.final_response, &message.text)?;
        if let Some((prior, _)) = self.core.conversation_message(&id) {
            return if prior == &digest {
                Ok(None)
            } else {
                Err(integrity("completed native message changed content"))
            };
        }
        let sequence = self.core.next_conversation_sequence()?;
        let previous = self.core.clone();
        self.core
            .record_conversation_message(id.clone(), digest, sequence)?;
        let echo = message.role == ConversationRole::User
            && message.client_message_id.as_ref().is_some_and(|client_id| {
                RadioId::new(client_id.as_str())
                    .ok()
                    .is_some_and(|command| self.core.job_by_command_id(&command).is_some())
            });
        let result = if echo {
            self.state_store.write(&self.core).map(|()| None)
        } else {
            let notification = if message.final_response {
                NotificationHint::Normal
            } else {
                NotificationHint::None
            };
            self.stage_observed_presentation(
                &id,
                OutboundPresentation::ConversationMessage {
                    message_id: id.clone(),
                    sequence,
                    role: message.role,
                    final_response: message.final_response,
                    text: message.text,
                },
                notification,
                at,
                "native-conversation-message",
            )
            .map(Some)
        };
        if result.is_err() {
            self.core = previous;
        }
        result
    }

    pub(super) fn register_conversation_checkpoint(
        &mut self,
        presentation: &OutboundPresentation,
    ) -> Result<(), RadioError> {
        if let OutboundPresentation::ConversationMessage {
            message_id,
            sequence,
            role,
            final_response,
            text,
        } = presentation
        {
            self.core.record_conversation_message(
                message_id.clone(),
                message_digest(*role, *final_response, text)?,
                *sequence,
            )?;
        }
        Ok(())
    }
}
