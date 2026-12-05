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

pub(crate) fn part_proof(
    message: &DriverConversationMessage,
) -> Result<(RadioId, Digest), RadioError> {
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
    Ok((id, digest))
}

fn turn_digest(parts: &[(RadioId, Digest)]) -> Result<Digest, RadioError> {
    Digest::of_json(&serde_json::json!(parts)).map_err(|_| integrity("native turn digest failed"))
}

impl<D: CodexDriverPort> RadioController<D> {
    pub(super) fn stage_conversation_messages(
        &mut self,
        at: &RadioTimestamp,
    ) -> Result<Vec<ProviderOutboundEnvelope>, RadioError> {
        let mut messages = self.driver.take_conversation_messages();
        self.closed_conversation_turns
            .extend(self.driver.take_closed_conversation_turns());
        if self.core.confirmed_sequence > 0 {
            self.filter_confirmed_turns(&mut messages)?;
        }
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

    pub(super) fn filter_confirmed_turns(
        &mut self,
        messages: &mut Vec<DriverConversationMessage>,
    ) -> Result<(), RadioError> {
        use std::collections::{BTreeMap, BTreeSet};
        let turns: BTreeSet<_> = messages
            .iter()
            .map(|m| (m.thread_ref.clone(), m.turn_ref.clone()))
            .collect();
        let mut confirmed = BTreeMap::new();
        for (thread, turn) in turns {
            if self.core.binding().codex_thread_ref.as_ref() != Some(&thread) {
                return Err(integrity("native history crossed the bound thread"));
            }
            let Some(saved) = self.state_store.native_turn(&thread, &turn)? else {
                continue;
            };
            let parts = match self.closed_conversation_turns.remove(&turn).flatten() {
                Some(parts) => parts,
                None => self.driver.read_closed_conversation_parts(&thread, &turn)?,
            };
            if saved.first == 0
                || saved.last > self.core.confirmed_sequence
                || saved
                    .last
                    .checked_sub(saved.first)
                    .and_then(|v| v.checked_add(1))
                    != Some(parts.len() as u64)
                || saved.digest != turn_digest(&parts)?
            {
                return Err(integrity("confirmed native turn changed order or content"));
            }
            confirmed.insert(turn, parts.into_iter().collect::<BTreeMap<_, _>>());
        }
        let mut remaining = Vec::new();
        for message in messages.drain(..) {
            if let Some(parts) = confirmed.get(&message.turn_ref) {
                let (id, digest) = part_proof(&message)?;
                if parts.get(&id) != Some(&digest) {
                    return Err(integrity("late native item contradicts its sealed turn"));
                }
            } else {
                remaining.push(message);
            }
        }
        *messages = remaining;
        Ok(())
    }

    pub(crate) fn compact_conversation(&mut self) -> Result<(), RadioError> {
        let Some(thread) = self.core.binding().codex_thread_ref.clone() else {
            return Ok(());
        };
        let closed = std::mem::take(&mut self.closed_conversation_turns);
        if closed.is_empty() {
            return Ok(());
        }
        let mut ranges = Vec::new();
        for (turn, known) in closed {
            if self.core.confirmed_sequence > 0
                && self.state_store.native_turn(&thread, &turn)?.is_some()
            {
                continue;
            }
            let parts = match known {
                Some(parts) => parts,
                None => self.driver.read_closed_conversation_parts(&thread, &turn)?,
            };
            let Some((id, _)) = parts.first() else {
                continue;
            };
            let Some((_, first)) = self.core.conversation_message(id) else {
                continue;
            };
            let first = *first;
            let mut ready = true;
            let mut pending = false;
            for (i, (id, digest)) in parts.iter().enumerate() {
                let Some((saved, seq)) = self.core.conversation_message(id) else {
                    ready = false;
                    break;
                };
                if saved != digest {
                    return Err(integrity("sealed native item changed content"));
                }
                pending |= self.core.pending_outbound().any(|p| p.job_id == *id);
                if first.checked_add(i as u64) != Some(*seq) {
                    ready = false;
                    break;
                }
            }
            if ready && pending {
                self.closed_conversation_turns.insert(turn, Some(parts));
            } else if ready {
                ranges.push((first, turn, parts));
            }
        }
        ranges.sort_by_key(|(first, _, _)| *first);
        let mut next = self.core.clone();
        let mut checkpoints = Vec::new();
        for (first, turn, parts) in ranges {
            let last = next
                .conversation_message(&parts.last().expect("nonempty sealed range").0)
                .expect("verified native part")
                .1;
            next.confirm_range(&parts)?;
            checkpoints.push(crate::store::NativeTurnCheckpoint {
                thread: thread.clone(),
                turn,
                first,
                last,
                digest: turn_digest(&parts)?,
            });
        }
        if !checkpoints.is_empty() {
            self.state_store.confirm_native_turns(&next, &checkpoints)?;
            self.core = next;
        }
        Ok(())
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
        let (id, digest) = part_proof(message)?;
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
        let echo = if message.role == ConversationRole::User
            && let Some(command) = message
                .client_message_id
                .as_ref()
                .and_then(|id| RadioId::new(id.as_str()).ok())
        {
            self.command_action(&command)?.is_some_and(|kind| {
                !matches!(
                    kind,
                    crate::ActionKind::RequestUserInputResponse | crate::ActionKind::QueueMessage
                )
            })
        } else {
            false
        };
        let previous = self.core.clone();
        self.core
            .record_conversation_message(id.clone(), digest, sequence)?;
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
