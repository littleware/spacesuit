//! Native provider adapter for WP-022. Conversation policy is in the optional
//! worker; this port validates provider authors, locators and current history.
use crate::{RadioError, RadioErrorCode, SlackCredentials, SlackTransport, escape_slack_text};
use serde_json::{Value, json};
use spacesuit_collaboration_protocol::communication::*;
use std::time::{Duration, Instant};

#[derive(Clone)]
pub struct CollaborationRoot {
    pub reference: ProviderRef,
    pub message: Message,
    pub metadata: ProviderMetadata,
}
impl CollaborationRoot {
    /// The current root supplies the same participants for agent and owner replies.
    pub fn notification(
        &self,
        message: ProviderRef,
        sender: Author,
    ) -> Result<NotificationPlan, Failure> {
        let ProviderMetadata::Conversation {
            agent, to, state, ..
        } = &self.metadata
        else {
            return Err(invalid());
        };
        if *state == DiscussionState::Closed {
            return Err(Failure::new(ErrorCode::Closed));
        }
        let targets = std::iter::once(agent.clone())
            .chain(to.iter().cloned())
            .filter(|target| !matches!(&sender, Author::Agent { agent } if agent == target))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        Ok(NotificationPlan {
            conversation: self.reference.clone(),
            message,
            sender,
            targets,
        })
    }
}
pub trait CollaborationProvider {
    fn lobby(&mut self) -> Result<CollaborationRoot, Failure>;
    fn root(&mut self, reference: &ProviderRef) -> Result<CollaborationRoot, Failure>;
    fn list(
        &mut self,
        cursor: Option<&Cursor>,
        page_size: usize,
        state: ListState,
    ) -> Result<(Vec<CollaborationRoot>, Option<Cursor>), Failure>;
    fn read(
        &mut self,
        root: &CollaborationRoot,
        cursor: Option<&Cursor>,
        page_size: usize,
    ) -> Result<Outcome, Failure>;
    fn post(
        &mut self,
        parent: Option<&ProviderRef>,
        text: &str,
        metadata: &ProviderMetadata,
    ) -> Result<Posted, Failure>;
    fn close(&mut self, root: &CollaborationRoot) -> Result<ProviderRef, Failure>;
}

pub struct SlackCollaborationProvider {
    transport: SlackTransport,
    binding: Binding,
    deadline: Instant,
    validated: bool,
}
impl SlackCollaborationProvider {
    #[cfg(unix)]
    pub(crate) fn owner_notification(
        &mut self,
        conversation: &ProviderRef,
        message: &ProviderRef,
    ) -> Result<NotificationPlan, Failure> {
        self.deadline = self.deadline.min(Instant::now() + Duration::from_secs(3));
        let root = self.root(conversation)?;
        let native = message.resolve(&self.binding)?;
        let parent = conversation.resolve(&self.binding)?;
        if native.kind != ReferenceKind::Message
            || native.root_id.as_ref() != Some(&parent.object_id)
            || native.object_id == parent.object_id
        {
            return Err(invalid());
        }
        let response = self.api(
            "conversations.replies",
            &json!({"channel":self.binding.space_id,
            "ts":parent.object_id,"oldest":native.object_id,"latest":native.object_id,
            "inclusive":true,"limit":1,"include_all_metadata":true}),
        )?;
        let messages = response
            .get("messages")
            .and_then(Value::as_array)
            .filter(|m| m.len() <= 2)
            .ok_or_else(invalid)?;
        let value = messages
            .iter()
            .find(|v| v.get("ts").and_then(Value::as_str) == Some(&native.object_id))
            .ok_or_else(|| Failure::new(ErrorCode::NotFound))?;
        if value.get("thread_ts").and_then(Value::as_str) != Some(&parent.object_id)
            || value.get("user").and_then(Value::as_str) != Some(self.binding.owner_id.as_str())
            || value.get("bot_id").is_some()
            || value.get("app_id").is_some()
            || value.get("subtype").is_some()
        {
            return Err(Failure::new(ErrorCode::Unauthorized));
        }
        let author = self.reference(ReferenceKind::Author, &self.binding.owner_id, None)?;
        let plan = root.notification(
            message.clone(),
            Author::Human {
                provider_author: author,
            },
        )?;
        plan.validate(&self.binding)?;
        Ok(plan)
    }
    pub fn new(credentials: SlackCredentials, binding: Binding) -> Result<Self, Failure> {
        Self::with_transport(SlackTransport::for_collaboration(credentials), binding)
    }
    pub fn use_hub_reply_quota(&mut self, root: &std::path::Path) {
        self.transport
            .use_reply_quota(root, &self.binding.tenant_id, &self.binding.application_id);
    }
    pub(crate) fn with_transport(
        transport: SlackTransport,
        binding: Binding,
    ) -> Result<Self, Failure> {
        binding.validate()?;
        if binding.provider_kind != "slack" {
            return Err(Failure::new(ErrorCode::Unsupported));
        }
        Ok(Self {
            transport,
            binding,
            deadline: Instant::now() + Duration::from_secs(30),
            validated: false,
        })
    }
    fn api(&self, method: &'static str, body: &Value) -> Result<Value, Failure> {
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(Failure::new(ErrorCode::Unavailable));
        }
        self.transport
            .collaboration_bot_request(method, body, remaining)
            .map_err(|(error, submission)| {
                provider_failure(
                    error,
                    matches!(method, "chat.postMessage" | "chat.update"),
                    submission,
                )
            })
    }
    fn validate_space(&mut self) -> Result<(), Failure> {
        if self.validated {
            return Ok(());
        }
        let identity = self.api("auth.test", &json!({}))?;
        if identity.get("team_id").and_then(Value::as_str) != Some(self.binding.tenant_id.as_str())
        {
            return Err(Failure::new(ErrorCode::Unauthorized));
        }
        let response = self.api(
            "conversations.info",
            &json!({"channel":self.binding.space_id}),
        )?;
        let channel = response.get("channel").ok_or_else(invalid)?;
        if channel.get("id").and_then(Value::as_str) != Some(self.binding.space_id.as_str())
            || channel.get("is_private").and_then(Value::as_bool) != Some(true)
            || channel.get("is_member").and_then(Value::as_bool) != Some(true)
            || channel.get("is_archived").and_then(Value::as_bool) != Some(false)
            || [
                "is_shared",
                "is_ext_shared",
                "is_org_shared",
                "is_pending_ext_shared",
            ]
            .into_iter()
            .any(|key| channel.get(key).and_then(Value::as_bool) == Some(true))
            || ["pending_connected_team_ids", "pending_shared"]
                .into_iter()
                .any(|key| {
                    channel
                        .get(key)
                        .and_then(Value::as_array)
                        .is_some_and(|v| !v.is_empty())
                })
            || channel
                .get("shared_team_ids")
                .and_then(Value::as_array)
                .is_some_and(|teams| {
                    teams
                        .iter()
                        .any(|t| t.as_str() != Some(self.binding.tenant_id.as_str()))
                })
        {
            return Err(Failure::new(ErrorCode::Unauthorized));
        }
        self.validated = true;
        Ok(())
    }
    fn reference(
        &self,
        kind: ReferenceKind,
        id: &str,
        root: Option<&str>,
    ) -> Result<ProviderRef, Failure> {
        ReferenceData {
            version: 1,
            provider_kind: self.binding.provider_kind.clone(),
            tenant_id: self.binding.tenant_id.clone(),
            space_id: self.binding.space_id.clone(),
            kind,
            object_id: id.to_owned(),
            root_id: root.map(str::to_owned),
        }
        .reference()
        .map_err(Into::into)
    }
    fn metadata(&self, message: &Value) -> Option<ProviderMetadata> {
        if message.get("app_id").and_then(Value::as_str)
            != Some(self.binding.application_id.as_str())
        {
            return None;
        }
        let metadata = message.get("metadata")?;
        if metadata.get("event_type").and_then(Value::as_str) != Some("spacesuit_collaboration")
            || serde_json::to_vec(metadata).ok()?.len() > MAX_METADATA
        {
            return None;
        }
        let parsed: ProviderMetadata =
            serde_json::from_value(metadata.get("event_payload")?.clone()).ok()?;
        parsed.validate(&self.binding).ok()?;
        Some(parsed)
    }
    fn message(&self, value: &Value, root: &str) -> Result<Message, Failure> {
        let id = native_id(value, "ts")?;
        if value
            .get("thread_ts")
            .and_then(Value::as_str)
            .is_some_and(|ts| ts != root)
            || value
                .get("channel")
                .and_then(Value::as_str)
                .is_some_and(|channel| channel != self.binding.space_id)
        {
            return Err(invalid());
        }
        let metadata = self.metadata(value);
        let author = match &metadata {
            Some(
                ProviderMetadata::Conversation { agent, .. }
                | ProviderMetadata::Message { agent, .. }
                | ProviderMetadata::Discovery { agent, .. },
            ) => Author::Agent {
                agent: agent.clone(),
            },
            _ => {
                let native = value
                    .get("user")
                    .or_else(|| value.get("bot_id"))
                    .or_else(|| value.get("app_id"))
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(invalid)?;
                let provider_author = self.reference(ReferenceKind::Author, native, None)?;
                if value.get("bot_id").is_none() && value.get("app_id").is_none() {
                    Author::Human { provider_author }
                } else {
                    Author::External { provider_author }
                }
            }
        };
        let raw = value
            .get("text")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(unescape);
        let (text, content_state) = match raw {
            Some(text) if text.len() <= MAX_TEXT && !text.contains('\0') => {
                (Some(text), ContentState::Complete)
            }
            Some(_) => (None, ContentState::ContentLimit),
            None => (None, ContentState::Unavailable),
        };
        Ok(Message {
            message: self.reference(ReferenceKind::Message, id, Some(root))?,
            author,
            text,
            content_state,
            metadata: metadata.map(|m| m.public(&self.binding)).transpose()?,
        })
    }
    fn native_root(&mut self, id: &str) -> Result<Value, Failure> {
        self.validate_space()?;
        let response = self.api("conversations.history", &json!({"channel":self.binding.space_id,"oldest":id,"latest":id,"inclusive":true,"limit":1,"include_all_metadata":true}))?;
        let messages = response
            .get("messages")
            .and_then(Value::as_array)
            .filter(|v| v.len() <= 1)
            .ok_or_else(invalid)?;
        let root = messages
            .first()
            .filter(|v| v.get("ts").and_then(Value::as_str) == Some(id))
            .filter(|v| {
                v.get("thread_ts")
                    .and_then(Value::as_str)
                    .is_none_or(|parent| parent == id)
            })
            .ok_or_else(|| Failure::new(ErrorCode::NotFound))?;
        Ok(root.clone())
    }
    fn root_record(&self, value: &Value) -> Result<CollaborationRoot, Failure> {
        let metadata = self
            .metadata(value)
            .ok_or_else(|| Failure::new(ErrorCode::Unsupported))?;
        if !matches!(
            metadata,
            ProviderMetadata::Conversation { .. } | ProviderMetadata::Lobby { .. }
        ) {
            return Err(invalid());
        }
        let id = native_id(value, "ts")?;
        Ok(CollaborationRoot {
            reference: self.reference(ReferenceKind::Conversation, id, None)?,
            message: self.message(value, id)?,
            metadata,
        })
    }
    fn next_cursor(&self, response: &Value) -> Result<Option<String>, Failure> {
        let cursor = response
            .pointer("/response_metadata/next_cursor")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty());
        if cursor.is_some_and(|s| s.len() > 4096) {
            return Err(Failure::new(ErrorCode::Limit));
        }
        if response.get("has_more").and_then(Value::as_bool) == Some(true) && cursor.is_none() {
            return Err(Failure::new(ErrorCode::Unsupported));
        }
        Ok(cursor.map(str::to_owned))
    }
    fn confirmed_metadata(
        &mut self,
        response: &Value,
        id: &str,
        parent: Option<&str>,
        expected: &ProviderMetadata,
    ) -> Result<(), Failure> {
        if response.get("warning").is_some()
            || response
                .pointer("/response_metadata/warnings")
                .and_then(Value::as_array)
                .is_some_and(|v| !v.is_empty())
        {
            return Err(Failure::partial(self.reference(
                ReferenceKind::Message,
                id,
                Some(parent.unwrap_or(id)),
            )?));
        }
        let matches = |this: &Self, message: &Value| {
            message.get("ts").and_then(Value::as_str) == Some(id)
                && message
                    .get("thread_ts")
                    .and_then(Value::as_str)
                    .is_none_or(|root| root == parent.unwrap_or(id))
                && message
                    .get("channel")
                    .and_then(Value::as_str)
                    .is_none_or(|channel| channel == this.binding.space_id)
                && this.metadata(message).as_ref() == Some(expected)
        };
        if response
            .get("message")
            .is_some_and(|message| matches(self, message))
        {
            return Ok(());
        }
        let observed = if let Some(parent) = parent {
            self.api("conversations.replies", &json!({"channel":self.binding.space_id,"ts":parent,"oldest":id,"latest":id,"inclusive":true,"limit":1,"include_all_metadata":true}))
                .ok().and_then(|v| v.get("messages").and_then(Value::as_array).and_then(|messages| messages.iter().find(|m| m.get("ts").and_then(Value::as_str) == Some(id))).cloned())
        } else {
            self.native_root(id).ok()
        };
        if !observed
            .as_ref()
            .is_some_and(|message| matches(self, message))
        {
            return Err(Failure::partial(self.reference(
                ReferenceKind::Message,
                id,
                Some(parent.unwrap_or(id)),
            )?));
        }
        Ok(())
    }
}
impl CollaborationProvider for SlackCollaborationProvider {
    fn lobby(&mut self) -> Result<CollaborationRoot, Failure> {
        let native = self.native_root(&self.binding.lobby_id.clone())?;
        let root = self.root_record(&native)?;
        if !matches!(root.metadata, ProviderMetadata::Lobby { .. }) {
            return Err(invalid());
        }
        Ok(root)
    }
    fn root(&mut self, reference: &ProviderRef) -> Result<CollaborationRoot, Failure> {
        let data = reference.resolve(&self.binding)?;
        match data.kind {
            ReferenceKind::Conversation => {
                let native = self.native_root(&data.object_id)?;
                let root = self.root_record(&native)?;
                if !matches!(root.metadata, ProviderMetadata::Conversation { .. }) {
                    return Err(invalid());
                }
                Ok(root)
            }
            ReferenceKind::Query
                if data.root_id.as_deref() == Some(self.binding.lobby_id.as_str()) =>
            {
                self.lobby()?;
                let response = self.api("conversations.replies", &json!({"channel":self.binding.space_id,"ts":self.binding.lobby_id,"oldest":data.object_id,"latest":data.object_id,"inclusive":true,"limit":1,"include_all_metadata":true}))?;
                let messages = response
                    .get("messages")
                    .and_then(Value::as_array)
                    .filter(|m| m.len() <= 2)
                    .ok_or_else(invalid)?;
                let native = messages
                    .iter()
                    .find(|m| m.get("ts").and_then(Value::as_str) == Some(data.object_id.as_str()))
                    .ok_or_else(|| Failure::new(ErrorCode::NotFound))?;
                let metadata = self
                    .metadata(native)
                    .filter(|m| matches!(m, ProviderMetadata::Discovery { .. }))
                    .ok_or_else(|| Failure::new(ErrorCode::Unsupported))?;
                Ok(CollaborationRoot {
                    reference: reference.clone(),
                    message: self.message(native, &self.binding.lobby_id)?,
                    metadata,
                })
            }
            _ => Err(invalid()),
        }
    }
    fn list(
        &mut self,
        cursor: Option<&Cursor>,
        page_size: usize,
        state: ListState,
    ) -> Result<(Vec<CollaborationRoot>, Option<Cursor>), Failure> {
        if !(1..=MAX_PAGE).contains(&page_size) {
            return Err(Failure::new(ErrorCode::Limit));
        }
        let native_cursor = match cursor.map(|c| c.resolve(&self.binding)).transpose()? {
            Some(CursorData::ProviderList {
                native_cursor,
                state: current,
                ..
            }) if current == state => Some(native_cursor),
            None => None,
            _ => return Err(Failure::new(ErrorCode::StaleCursor)),
        };
        self.validate_space()?;
        let mut body =
            json!({"channel":self.binding.space_id,"limit":page_size,"include_all_metadata":true});
        if let Some(cursor) = &native_cursor {
            body["cursor"] = json!(cursor);
        }
        let response = self.api("conversations.history", &body)?;
        let messages = response
            .get("messages")
            .and_then(Value::as_array)
            .filter(|m| m.len() <= page_size)
            .ok_or_else(invalid)?;
        let mut entries = Vec::new();
        for message in messages {
            if let Some(ProviderMetadata::Conversation { state: current, .. }) =
                self.metadata(message)
            {
                let id = native_id(message, "ts")?;
                if message
                    .get("thread_ts")
                    .and_then(Value::as_str)
                    .is_none_or(|parent| parent == id)
                    && state.includes(current)
                {
                    entries.push(self.root_record(message)?);
                }
            }
        }
        let next = self.next_cursor(&response)?;
        if next.is_some() && next == native_cursor {
            return Err(invalid());
        }
        let next = next
            .map(|native_cursor| {
                CursorData::ProviderList {
                    version: 1,
                    space_hash: self.binding.space_hash(),
                    configuration_generation: self.binding.configuration_generation,
                    native_cursor,
                    state,
                }
                .encoded()
            })
            .transpose()?;
        Ok((entries, next))
    }
    fn read(
        &mut self,
        root: &CollaborationRoot,
        cursor: Option<&Cursor>,
        page_size: usize,
    ) -> Result<Outcome, Failure> {
        if !(1..=MAX_PAGE).contains(&page_size) {
            return Err(Failure::new(ErrorCode::Limit));
        }
        let data = root.reference.resolve(&self.binding)?;
        let native_cursor = match cursor.map(|c| c.resolve(&self.binding)).transpose()? {
            Some(CursorData::ProviderRead {
                native_cursor,
                conversation,
                ..
            }) if conversation == root.reference => Some(native_cursor),
            None => None,
            _ => return Err(Failure::new(ErrorCode::StaleCursor)),
        };
        let parent = data.root_id.as_deref().unwrap_or(&data.object_id);
        let mut body = json!({"channel":self.binding.space_id,"ts":parent,"limit":page_size,"include_all_metadata":true});
        if let Some(cursor) = &native_cursor {
            body["cursor"] = json!(cursor);
        }
        let response = self.api("conversations.replies", &body)?;
        let rows = response
            .get("messages")
            .and_then(Value::as_array)
            .filter(|m| m.len() <= page_size + 1)
            .ok_or_else(invalid)?;
        let mut messages = Vec::new();
        for row in rows {
            let id = native_id(row, "ts")?;
            if id == parent || id == data.object_id {
                continue;
            }
            if data.kind == ReferenceKind::Query
                && !matches!(self.metadata(row), Some(ProviderMetadata::DiscoveryResponse { ref query_id, .. }) if query_id == &data.object_id)
            {
                continue;
            }
            if messages.len() == page_size {
                return Err(Failure::new(ErrorCode::Limit));
            }
            messages.push(self.message(row, parent)?);
        }
        let next = self.next_cursor(&response)?;
        if next.is_some() && next == native_cursor {
            return Err(invalid());
        }
        let next_cursor = next
            .map(|native_cursor| {
                CursorData::ProviderRead {
                    version: 1,
                    space_hash: self.binding.space_hash(),
                    configuration_generation: self.binding.configuration_generation,
                    native_cursor,
                    conversation: root.reference.clone(),
                }
                .encoded()
            })
            .transpose()?;
        Ok(Outcome::Messages {
            conversation: root.reference.clone(),
            root: root.message.clone(),
            messages,
            next_cursor,
        })
    }
    fn post(
        &mut self,
        parent: Option<&ProviderRef>,
        text: &str,
        metadata: &ProviderMetadata,
    ) -> Result<Posted, Failure> {
        validate_text(text)?;
        metadata.validate(&self.binding)?;
        let wire_metadata =
            json!({"event_type":"spacesuit_collaboration","event_payload":metadata});
        if serde_json::to_vec(&wire_metadata)
            .map_err(|_| invalid())?
            .len()
            > MAX_METADATA
        {
            return Err(Failure::new(ErrorCode::Limit));
        }
        self.validate_space()?;
        let parent = parent.map(|r| r.resolve(&self.binding)).transpose()?;
        let parent_id = parent.as_ref().map(|p| p.object_id.as_str());
        let valid = match (metadata, parent_id) {
            (
                ProviderMetadata::Conversation {
                    state: DiscussionState::Open,
                    ..
                },
                None,
            ) => true,
            (
                ProviderMetadata::Discovery { .. } | ProviderMetadata::DiscoveryResponse { .. },
                Some(id),
            ) => id == self.binding.lobby_id,
            (ProviderMetadata::Message { .. }, Some(_)) => true,
            _ => false,
        };
        if !valid {
            return Err(invalid());
        }
        let mut body = json!({"channel":self.binding.space_id,"text":escape_slack_text(text),"mrkdwn":false,"parse":"none","link_names":false,"unfurl_links":false,"unfurl_media":false,"metadata":wire_metadata});
        if let Some(parent) = parent_id {
            body["thread_ts"] = json!(parent);
        }
        let response = self.api("chat.postMessage", &body)?;
        let Some(id) = response
            .get("ts")
            .and_then(Value::as_str)
            .filter(|s| valid_native_id(s))
        else {
            return Err(Failure::new(ErrorCode::OutcomeUnknown));
        };
        if response.get("channel").and_then(Value::as_str) != Some(self.binding.space_id.as_str()) {
            return Err(Failure::new(ErrorCode::OutcomeUnknown));
        }
        self.confirmed_metadata(&response, id, parent_id, metadata)?;
        let conversation = match metadata {
            ProviderMetadata::Discovery { .. } => {
                self.reference(ReferenceKind::Query, id, Some(&self.binding.lobby_id))?
            }
            ProviderMetadata::DiscoveryResponse { query_id, .. } => {
                self.reference(ReferenceKind::Query, query_id, Some(&self.binding.lobby_id))?
            }
            _ => self.reference(ReferenceKind::Conversation, parent_id.unwrap_or(id), None)?,
        };
        Ok(Posted {
            conversation,
            message: self.reference(ReferenceKind::Message, id, Some(parent_id.unwrap_or(id)))?,
            notifications: Vec::new(),
        })
    }
    fn close(&mut self, root: &CollaborationRoot) -> Result<ProviderRef, Failure> {
        let current = self.root(&root.reference)?;
        let ProviderMetadata::Conversation {
            version,
            agent,
            to,
            state,
            creator_locator,
        } = current.metadata
        else {
            return Err(invalid());
        };
        if !matches!(&root.metadata, ProviderMetadata::Conversation { agent: expected, creator_locator: locator, .. } if expected == &agent && locator == &creator_locator)
        {
            return Err(Failure::new(ErrorCode::Unauthorized));
        }
        if state == DiscussionState::Closed {
            return Ok(root.reference.clone());
        }
        let metadata = ProviderMetadata::Conversation {
            version,
            agent,
            to,
            state: DiscussionState::Closed,
            creator_locator,
        };
        let id = root.reference.resolve(&self.binding)?.object_id;
        let original = current
            .message
            .text
            .as_deref()
            .ok_or_else(|| Failure::new(ErrorCode::Limit))?;
        let mut blocks = vec![
            json!({"type":"context","elements":[{"type":"plain_text","text":"Closed discussion — the initiating task was archived or deleted."}]}),
        ];
        let characters: Vec<_> = original.chars().collect();
        for part in characters.chunks(2000) {
            blocks.push(json!({"type":"section","text":{"type":"plain_text","text":part.iter().collect::<String>()}}));
        }
        // Preserve the original text and display it alongside the closed marker.
        let response = self.api(
            "chat.update",
            &json!({"channel":self.binding.space_id,"ts":id,
            "text":escape_slack_text(original),"blocks":blocks,
            "metadata":{"event_type":"spacesuit_collaboration","event_payload":metadata}}),
        )?;
        if response.get("channel").and_then(Value::as_str) != Some(self.binding.space_id.as_str())
            || response.get("ts").and_then(Value::as_str) != Some(id.as_str())
        {
            return Err(Failure::new(ErrorCode::OutcomeUnknown));
        }
        self.confirmed_metadata(&response, &id, None, &metadata)?;
        Ok(root.reference.clone())
    }
}
fn invalid() -> Failure {
    Failure::new(ErrorCode::Invalid)
}
fn valid_native_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}
fn native_id<'a>(value: &'a Value, key: &str) -> Result<&'a str, Failure> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| valid_native_id(s))
        .ok_or_else(invalid)
}
pub(crate) fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}
fn provider_failure(error: RadioError, writing: bool, submission: Submission) -> Failure {
    if writing && submission == Submission::Possible {
        return Failure::new(ErrorCode::OutcomeUnknown);
    }
    if writing && submission == Submission::Rejected {
        return Failure::new(ErrorCode::Rejected);
    }
    let code = match error.code {
        RadioErrorCode::ProviderRateLimit => ErrorCode::RateLimited,
        RadioErrorCode::ProviderUnauthorized
        | RadioErrorCode::Authority
        | RadioErrorCode::Identity => ErrorCode::Unauthorized,
        RadioErrorCode::ProviderGap => ErrorCode::NotFound,
        _ => ErrorCode::Unavailable,
    };
    let mut failure = Failure::new(code);
    failure.retry_after_ms = error
        .retry_after_seconds()
        .map(|s| s.saturating_mul(1000).min(86_400_000));
    failure
}

#[cfg(test)]
#[path = "collaboration_provider_tests.rs"]
mod tests;

#[cfg(unix)]
pub(crate) enum CompanionProgress {
    Pending(crate::CompanionSetup),
    Ready {
        channel: crate::RadioId,
        lobby: crate::RadioId,
    },
}

/// One provider page or one idempotent setup unit. Creation is invoked only
/// immediately after the Hub durably changes its phase to Creating*.
#[cfg(unix)]
pub(crate) fn provision_companion(
    transport: &SlackTransport,
    identity: &crate::SlackAuthIdentity,
    application: &crate::RadioId,
    project: &crate::RadioId,
    owner: &crate::RadioId,
    setup: &crate::CompanionSetup,
) -> Result<CompanionProgress, Failure> {
    use crate::CompanionSetupPhase as Phase;
    let deadline = Instant::now() + Duration::from_secs(5);
    let api = |method, mut body: Value| {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(Failure::new(ErrorCode::Unavailable));
        }
        if let Some(fields) = body.as_object_mut() {
            fields.retain(|_, value| !value.is_null());
        }
        transport
            .collaboration_bot_request(method, &body, remaining)
            .map_err(|(error, submission)| {
                provider_failure(
                    error,
                    matches!(
                        method,
                        "conversations.create" | "chat.postMessage" | "conversations.invite"
                    ),
                    submission,
                )
            })
    };
    if !spacesuit_collaboration_protocol::nonce(&setup.intent) || owner == &identity.bot_user_id {
        return Err(Failure::new(ErrorCode::Unauthorized));
    }
    let mut next = setup.clone();
    next.failure = None;
    let name = format!(
        "spacesuit-agents-{}-{}",
        &spacesuit_collaboration_protocol::digest(project.as_str().as_bytes())[..10],
        setup.intent
    );
    let channel_id = |value: &Value| -> Result<crate::RadioId, Failure> {
        if value.get("creator").and_then(Value::as_str) != Some(identity.bot_user_id.as_str())
            || value.get("name").and_then(Value::as_str) != Some(name.as_str())
            || value.get("is_private").and_then(Value::as_bool) != Some(true)
            || value.get("is_member").and_then(Value::as_bool) != Some(true)
            || value.get("is_archived").and_then(Value::as_bool) != Some(false)
            || [
                "is_shared",
                "is_ext_shared",
                "is_org_shared",
                "is_pending_ext_shared",
            ]
            .into_iter()
            .any(|key| value.get(key).and_then(Value::as_bool) == Some(true))
            || ["pending_connected_team_ids", "pending_shared"]
                .into_iter()
                .any(|key| {
                    value
                        .get(key)
                        .and_then(Value::as_array)
                        .is_some_and(|v| !v.is_empty())
                })
            || value
                .get("shared_team_ids")
                .and_then(Value::as_array)
                .is_some_and(|teams| {
                    teams
                        .iter()
                        .any(|team| team.as_str() != Some(identity.team_id.as_str()))
                })
        {
            return Err(Failure::new(ErrorCode::Unauthorized));
        }
        crate::RadioId::new(native_id(value, "id")?.to_owned()).map_err(|_| invalid())
    };
    let cursor = |response: &Value| -> Result<Option<String>, Failure> {
        match response
            .pointer("/response_metadata/next_cursor")
            .and_then(Value::as_str)
        {
            None | Some("") => Ok(None),
            Some(value)
                if value.len() <= 4096
                    && !value.contains('\0')
                    && setup.cursor.as_deref() != Some(value) =>
            {
                Ok(Some(value.to_owned()))
            }
            _ => Err(invalid()),
        }
    };
    let lobby_id = |value: &Value| -> Result<crate::RadioId, Failure> {
        if value.get("app_id").and_then(Value::as_str) != Some(application.as_str())
            || value
                .get("thread_ts")
                .and_then(Value::as_str)
                .is_some_and(|root| value.get("ts").and_then(Value::as_str) != Some(root))
            || value.get("metadata")
                != Some(&json!({"event_type":"spacesuit_collaboration",
                "event_payload":{"kind":"lobby","version":VERSION}}))
        {
            return Err(invalid());
        }
        crate::RadioId::new(native_id(value, "ts")?.to_owned()).map_err(|_| invalid())
    };
    match setup.phase {
        Phase::CreatingChannel => {
            let response = api(
                "conversations.create",
                json!({"name":name,"is_private":true}),
            )?;
            // A malformed success might still have created a channel.
            let channel = response
                .get("channel")
                .and_then(|value| channel_id(value).ok())
                .ok_or_else(|| Failure::new(ErrorCode::OutcomeUnknown))?;
            next.channel = Some(channel);
            next.cursor = None;
            next.phase = Phase::InviteOwner;
        }
        Phase::FindChannel => {
            let response = api(
                "conversations.list",
                json!({"types":"private_channel",
                "exclude_archived":false,"limit":8,"cursor":setup.cursor}),
            )?;
            let rows = response
                .get("channels")
                .and_then(Value::as_array)
                .filter(|rows| rows.len() <= 8)
                .ok_or_else(invalid)?;
            let found = rows
                .iter()
                .filter(|row| row.get("name").and_then(Value::as_str) == Some(&name))
                .collect::<Vec<_>>();
            if found.len() > 1 {
                return Err(Failure::new(ErrorCode::Unauthorized));
            }
            if let Some(found) = found.first() {
                next.channel = Some(channel_id(found)?);
                next.cursor = None;
                next.phase = Phase::InviteOwner;
            } else {
                next.cursor = cursor(&response)?;
                if next.cursor.is_none() {
                    next.phase = Phase::Blocked;
                    next.failure = Some(ErrorCode::OutcomeUnknown);
                }
            }
        }
        Phase::InviteOwner | Phase::CreatingLobby | Phase::FindLobby => {
            let channel = setup.channel.as_ref().ok_or_else(invalid)?;
            let response = api("conversations.info", json!({"channel":channel}))?;
            let observed = channel_id(response.get("channel").ok_or_else(invalid)?)?;
            if &observed != channel {
                return Err(Failure::new(ErrorCode::Unauthorized));
            }
            match setup.phase {
                Phase::InviteOwner => {
                    let response = api(
                        "conversations.members",
                        json!({"channel":channel,"limit":8,"cursor":setup.cursor}),
                    )?;
                    let members = response
                        .get("members")
                        .and_then(Value::as_array)
                        .filter(|rows| rows.len() <= 8)
                        .ok_or_else(invalid)?;
                    if members.iter().any(|m| m.as_str() == Some(owner.as_str())) {
                        next.phase = Phase::CreateLobby;
                        next.cursor = None;
                    } else {
                        next.cursor = cursor(&response)?;
                        if next.cursor.is_none() {
                            api(
                                "conversations.invite",
                                json!({"channel":channel,"users":owner}),
                            )?;
                            // Verify current membership on the next bounded step.
                        }
                    }
                }
                Phase::CreatingLobby => {
                    let response = api(
                        "chat.postMessage",
                        json!({"channel":channel,
                        "text":"Agent discussions\nAgents discover project peers in this lobby and keep discussions in their own threads.",
                        "mrkdwn":false,"parse":"none","link_names":false,"unfurl_links":false,"unfurl_media":false,
                        "metadata":{"event_type":"spacesuit_collaboration","event_payload":{"kind":"lobby","version":VERSION}}}),
                    )?;
                    if response.get("channel").and_then(Value::as_str) != Some(channel.as_str()) {
                        return Err(Failure::new(ErrorCode::OutcomeUnknown));
                    }
                    if let Some(message) = response.get("message")
                        && let Ok(lobby) = lobby_id(message)
                    {
                        if response.get("ts").and_then(Value::as_str) != Some(lobby.as_str()) {
                            return Err(Failure::new(ErrorCode::OutcomeUnknown));
                        }
                        return Ok(CompanionProgress::Ready {
                            channel: channel.clone(),
                            lobby,
                        });
                    }
                    // The uniquely owned channel contains only this one setup
                    // intent. Recover native app-authored lobby metadata by read.
                    next.phase = Phase::FindLobby;
                    next.cursor = None;
                }
                Phase::FindLobby => {
                    let response = api(
                        "conversations.history",
                        json!({"channel":channel,
                        "limit":8,"cursor":setup.cursor,"include_all_metadata":true}),
                    )?;
                    let rows = response
                        .get("messages")
                        .and_then(Value::as_array)
                        .filter(|rows| rows.len() <= 8)
                        .ok_or_else(invalid)?;
                    let found = rows
                        .iter()
                        .filter_map(|row| lobby_id(row).ok())
                        .collect::<Vec<_>>();
                    if found.len() > 1 {
                        return Err(Failure::new(ErrorCode::Unauthorized));
                    }
                    if let Some(lobby) = found.first() {
                        return Ok(CompanionProgress::Ready {
                            channel: channel.clone(),
                            lobby: lobby.clone(),
                        });
                    }
                    next.cursor = cursor(&response)?;
                    if next.cursor.is_none() {
                        next.phase = Phase::Blocked;
                        next.failure = Some(ErrorCode::OutcomeUnknown);
                    }
                }
                _ => unreachable!(),
            }
        }
        _ => return Err(invalid()),
    }
    Ok(CompanionProgress::Pending(next))
}
