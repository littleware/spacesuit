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
        let messages = self.driver.take_conversation_messages();
        let mut output = Vec::new();
        for item in messages.chunk_by(|a, b| {
            a.part_index.checked_add(1) == Some(b.part_index)
                && a.thread_ref == b.thread_ref
                && a.turn_ref == b.turn_ref
                && a.item_ref == b.item_ref
        }) {
            // Only the last part of a native final has final_response set.
            if !self.show_slack_progress
                && item[0].role == ConversationRole::Assistant
                && !item.iter().any(|part| part.final_response)
                && self.checkpoint_hidden_commentary(item)?
            {
                continue;
            }
            for part in item {
                output.extend(self.stage_conversation_message(part, at)?);
            }
        }
        Ok(output)
    }

    // Record the entire skipped item in one write. A partially checkpointed
    // item started publishing before a preference change and must finish.
    fn checkpoint_hidden_commentary(
        &mut self,
        item: &[DriverConversationMessage],
    ) -> Result<bool, RadioError> {
        let unseen = item
            .iter()
            .filter_map(|part| self.new_conversation_part(part).transpose())
            .collect::<Result<Vec<_>, _>>()?;
        if unseen.is_empty() {
            return Ok(true);
        }
        if unseen.len() != item.len() {
            return Ok(false);
        }
        let mut next = self.core.clone();
        for (id, digest) in unseen {
            let sequence = next.next_conversation_sequence()?;
            next.record_conversation_message(id, digest, sequence)?;
        }
        self.state_store.write(&next)?;
        self.core = next;
        Ok(true)
    }

    fn new_conversation_part(
        &self,
        message: &DriverConversationMessage,
    ) -> Result<Option<(RadioId, Digest)>, RadioError> {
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
        Ok(Some((id, digest)))
    }

    pub(super) fn stage_conversation_message(
        &mut self,
        message: &DriverConversationMessage,
        at: &RadioTimestamp,
    ) -> Result<Option<ProviderOutboundEnvelope>, RadioError> {
        let Some((id, digest)) = self.new_conversation_part(message)? else {
            return Ok(None);
        };
        let sequence = self.core.next_conversation_sequence()?;
        let previous = self.core.clone();
        self.core
            .record_conversation_message(id.clone(), digest, sequence)?;
        let echo = message.role == ConversationRole::User
            && message.client_message_id.as_ref().is_some_and(|client_id| {
                RadioId::new(client_id.as_str())
                    .ok()
                    .is_some_and(|command| {
                        self.core.job_by_command_id(&command).is_some_and(|job| {
                            job.action_kind != crate::ActionKind::RequestUserInputResponse
                        })
                    })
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
                    text: message.text.clone(),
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
