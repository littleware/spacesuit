use super::{NativeCodexDriver, collaboration};
use crate::{ConversationRole, DriverConversationMessage, OpaqueRef, RadioError};
use serde_json::Value;

impl NativeCodexDriver {
    pub(crate) fn take_conversation_messages(&mut self) -> Vec<DriverConversationMessage> {
        self.conversation_messages.drain(..).collect()
    }

    pub(super) fn observe_conversation_snapshot(
        &mut self,
        response: &Value,
    ) -> Result<(), RadioError> {
        let Some((thread, _)) = self.attached_thread.as_ref() else {
            return Ok(());
        };
        if response.pointer("/thread/id").and_then(Value::as_str) != Some(thread.as_str()) {
            return Ok(());
        }
        let thread = thread.clone();
        let Some(turns) = response.pointer("/thread/turns").and_then(Value::as_array) else {
            return Ok(());
        };
        let mut history = Vec::new();
        for turn in turns {
            if collaboration::peer_only_snapshot(turn) {
                continue;
            }
            let Some(turn_id) = turn.get("id").and_then(Value::as_str) else {
                continue;
            };
            let Some(items) = turn.get("items").and_then(Value::as_array) else {
                continue;
            };
            for (index, item) in items.iter().enumerate() {
                // A read can observe the last message while tokens are still arriving.
                // Only a completed item or a later item/terminal snapshot seals it.
                if turn.get("status").and_then(Value::as_str) == Some("inProgress")
                    && item.get("completedAtMs").is_none_or(Value::is_null)
                    && index + 1 == items.len()
                    && item.get("type").and_then(Value::as_str) == Some("agentMessage")
                {
                    continue;
                }
                history.extend(normalize(&thread, turn_id, item)?);
            }
        }
        // Responses may race live notifications. Replay native order before those
        // notifications; the controller's durable item identities remove repeats.
        history.extend(self.conversation_messages.drain(..));
        self.conversation_messages = history.into();
        Ok(())
    }

    pub(super) fn observe_conversation_item(&mut self, params: &Value) -> Result<(), RadioError> {
        let Some((thread, _)) = self.attached_thread.as_ref() else {
            return Ok(());
        };
        if params.get("threadId").and_then(Value::as_str) != Some(thread.as_str()) {
            return Ok(());
        }
        let Some(turn) = params.get("turnId").and_then(Value::as_str) else {
            return Ok(());
        };
        if self
            .peer_inputs
            .as_ref()
            .is_some_and(|inputs| inputs.is_peer_turn(thread.as_str(), turn))
        {
            return Ok(());
        }
        if let Some(item) = params.get("item") {
            self.conversation_messages
                .extend(normalize(thread, turn, item)?);
        }
        Ok(())
    }
}

fn normalize(
    thread: &OpaqueRef,
    turn: &str,
    item: &Value,
) -> Result<Vec<DriverConversationMessage>, RadioError> {
    let (role, text, final_response) = match item.get("type").and_then(Value::as_str) {
        Some("userMessage") => {
            let text = item
                .get("content")
                .and_then(Value::as_array)
                .map(|parts| {
                    parts
                        .iter()
                        .filter_map(|part| match part.get("type").and_then(Value::as_str) {
                            Some("text") => part.get("text").and_then(Value::as_str),
                            Some("image" | "localImage") => Some("[Image attached in Codex]"),
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                        .join("\n\n")
                })
                .unwrap_or_default();
            (ConversationRole::User, text, false)
        }
        Some("agentMessage") => (
            ConversationRole::Assistant,
            item.get("text")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            item.get("phase").and_then(Value::as_str) != Some("commentary"),
        ),
        _ => return Ok(Vec::new()),
    };
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let native_id = item
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .ok_or_else(|| {
            super::driver_error(
                crate::RadioErrorCode::DriverSession,
                false,
                "native message omitted its identity",
            )
        })?;
    let item_ref =
        OpaqueRef::new(spacesuit_core::configuration::Digest::of_text(native_id).as_str())?;
    let turn_ref = OpaqueRef::new(turn)?;
    let client_message_id = item
        .get("clientId")
        .and_then(Value::as_str)
        .map(crate::BoundedText::new)
        .transpose()?;
    let chars = text.chars().collect::<Vec<_>>();
    chars
        .chunks(crate::contract::MAX_TEXT_CHARACTERS)
        .enumerate()
        .map(|(index, part)| {
            Ok(DriverConversationMessage {
                thread_ref: thread.clone(),
                turn_ref: turn_ref.clone(),
                item_ref: item_ref.clone(),
                part_index: index as u64,
                role,
                final_response: final_response
                    && (index + 1) * crate::contract::MAX_TEXT_CHARACTERS >= chars.len(),
                text: crate::BoundedText::new(part.iter().collect::<String>())?,
                client_message_id: client_message_id.clone(),
            })
        })
        .collect()
}

pub(super) fn internal_only_snapshot(turn: &Value) -> bool {
    turn.get("items")
        .and_then(Value::as_array)
        .is_some_and(|items| {
            items
                .iter()
                .any(|item| item.get("type").and_then(Value::as_str) == Some("contextCompaction"))
                && !items.iter().any(|item| {
                    matches!(
                        item.get("type").and_then(Value::as_str),
                        Some("userMessage" | "agentMessage")
                    )
                })
        })
}
