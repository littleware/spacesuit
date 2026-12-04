use super::{NativeCodexDriver, collaboration};
use crate::{ConversationRole, DriverConversationMessage, OpaqueRef, RadioError};
use serde_json::Value;

pub(super) struct PendingConversationMessage {
    turn: String,
    item: String,
    completed: Option<Vec<DriverConversationMessage>>,
}

impl NativeCodexDriver {
    pub(crate) fn take_conversation_messages(&mut self) -> Vec<DriverConversationMessage> {
        self.conversation_messages.drain(..).collect()
    }

    pub(crate) fn take_closed_turns(
        &mut self,
    ) -> std::collections::BTreeMap<OpaqueRef, Option<Vec<(crate::RadioId, super::Digest)>>> {
        std::mem::take(&mut self.closed_conversation_turns)
    }

    pub(crate) fn closed_turn_parts(
        &mut self,
        thread: &OpaqueRef,
        turn: &OpaqueRef,
    ) -> Result<Vec<(crate::RadioId, super::Digest)>, RadioError> {
        let items = if self.paged_history {
            self.read_turn_items(thread, turn.as_str())?
        } else {
            let response = self.request_with_timeout(
                "thread/read",
                serde_json::json!({"threadId":thread, "includeTurns":true}),
                super::RESPONSE_TIMEOUT,
            )?;
            self.validate_thread_identity(&response, thread, "thread/read")?;
            response["thread"]["turns"]
                .as_array()
                .and_then(|ts| {
                    ts.iter()
                        .find(|t| t["id"] == turn.as_str() && t["status"] != "inProgress")
                })
                .and_then(|t| t["items"].as_array())
                .cloned()
                .ok_or_else(|| {
                    super::driver_error(
                        crate::RadioErrorCode::DriverConflict,
                        false,
                        "closed native turn cannot be verified",
                    )
                })?
        };
        let mut parts = Vec::new();
        for item in items {
            for message in normalize(thread, turn.as_str(), &item)? {
                parts.push(crate::controller::conversation::part_proof(&message)?);
            }
        }
        Ok(parts)
    }

    pub(super) fn observe_full_conversation_snapshot(
        &mut self,
        response: &Value,
    ) -> Result<(), RadioError> {
        self.observe_snapshot(response, true)
    }

    pub(super) fn observe_conversation_snapshot(
        &mut self,
        response: &Value,
    ) -> Result<(), RadioError> {
        self.observe_snapshot(response, false)
    }

    fn observe_snapshot(&mut self, response: &Value, full: bool) -> Result<(), RadioError> {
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
        for (turn_index, turn) in turns.iter().enumerate() {
            if collaboration::peer_only_snapshot(turn) {
                continue;
            }
            let Some(turn_id) = turn.get("id").and_then(Value::as_str) else {
                continue;
            };
            let Some(items) = turn.get("items").and_then(Value::as_array) else {
                continue;
            };
            let in_progress = turn_index + 1 == turns.len()
                && turn.get("status").and_then(Value::as_str) == Some("inProgress");
            if !in_progress {
                self.pending_conversation_messages
                    .retain(|pending| pending.turn != turn_id);
            }
            let start = history.len();
            let mut blocked = false;
            for (index, item) in items.iter().enumerate() {
                // A read can observe the last message while tokens are still arriving.
                // Only a completed item or a later item/terminal snapshot seals it.
                let incomplete = in_progress
                    && item.get("type").and_then(Value::as_str) == Some("agentMessage")
                    && match item.get("completedAtMs") {
                        Some(value) => value.is_null(),
                        None => index + 1 == items.len(),
                    };
                blocked |= incomplete;
                if blocked {
                    self.queue_conversation_item(&thread, turn_id, item, !incomplete)?;
                } else {
                    history.extend(normalize(&thread, turn_id, item)?);
                }
            }
            if full
                && matches!(
                    turn["status"].as_str(),
                    Some("completed" | "failed" | "interrupted")
                )
            {
                let identities = history[start..]
                    .iter()
                    .map(crate::controller::conversation::part_proof)
                    .collect::<Result<Vec<_>, _>>()?;
                self.closed_conversation_turns
                    .insert(OpaqueRef::new(turn_id)?, Some(identities));
            }
        }
        // Responses may race live notifications. Replay native order before those
        // notifications; the controller's durable item identities remove repeats.
        history.extend(self.conversation_messages.drain(..));
        self.conversation_messages = history.into();
        Ok(())
    }

    pub(super) fn observe_conversation_item(
        &mut self,
        params: &Value,
        completed: bool,
    ) -> Result<(), RadioError> {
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
        let thread = thread.clone();
        if let Some(item) = params.get("item") {
            self.queue_conversation_item(&thread, turn, item, completed)?;
        }
        Ok(())
    }
    fn queue_conversation_item(
        &mut self,
        thread: &OpaqueRef,
        turn: &str,
        item: &Value,
        completed: bool,
    ) -> Result<(), RadioError> {
        if !matches!(
            item.get("type").and_then(Value::as_str),
            Some("userMessage" | "agentMessage")
        ) {
            return Ok(());
        }
        let id = item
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
        let normalized = completed
            .then(|| normalize(thread, turn, item))
            .transpose()?;
        if let Some(pending) = self
            .pending_conversation_messages
            .iter_mut()
            .find(|pending| pending.turn == turn && pending.item == id)
        {
            if normalized.is_some() {
                pending.completed = normalized;
            }
        } else {
            self.pending_conversation_messages
                .push_back(PendingConversationMessage {
                    turn: turn.to_owned(),
                    item: id.to_owned(),
                    completed: normalized,
                });
        }
        while self
            .pending_conversation_messages
            .front()
            .is_some_and(|pending| pending.completed.is_some())
        {
            let pending = self
                .pending_conversation_messages
                .pop_front()
                .expect("checked pending message");
            self.conversation_messages
                .extend(pending.completed.expect("checked completed message"));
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
