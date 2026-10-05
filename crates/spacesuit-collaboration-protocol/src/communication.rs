//! Closed provider-owned communication records (WP-022 / TC-CON-RADIO-004).
//! Locators carry no authority; every operation checks its current binding.
use crate::{Error, digest, nonce};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};
use sha2::{Digest as _, Sha256};
use std::{
    collections::BTreeSet,
    io::{self, Read, Write},
};

pub const VERSION: u32 = 3;
pub const MAX_FRAME: usize = 128 * 1024;
pub const MAX_REQUEST: usize = 16 * 1024;
pub const MAX_RESULT: usize = 64 * 1024;
pub const MAX_TEXT: usize = 4096;
pub const MAX_METADATA: usize = 2048;
pub const MAX_REFERENCE: usize = 1024;
pub const MAX_CURSOR: usize = 8192;
pub const MAX_PAGE: usize = 8;
pub const MAX_CONTEXTS: usize = 32;
pub const MAX_CONTEXT_SECONDS: u64 = 120;
pub const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;
pub const READY_PREFIX: &str = "SPACESUIT_COLLABORATION_READY_V3 ";
pub const CONFIRM_PREFIX: &str = "SPACESUIT_COLLABORATION_CONFIRM_V3 ";

/// Request tokens and opaque locators use sorted keys. Payload manifests keep
/// their original serialization/hash profile in the separate payload module.
pub fn canonical<T: Serialize>(value: &T) -> Result<Vec<u8>, Error> {
    serde_json::to_vec(&serde_json::to_value(value).map_err(|_| Error::Invalid)?)
        .map_err(|_| Error::Invalid)
}

fn nullable<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> {
    Option::deserialize(d)
}
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}
fn bounded(value: &str, maximum: usize) -> bool {
    !value.is_empty() && value.len() <= maximum && !value.contains('\0')
}
fn generation(value: u64) -> bool {
    (1..=MAX_SAFE_INTEGER).contains(&value)
}
fn hash(value: &str) -> bool {
    value.len() == 43
        && URL_SAFE_NO_PAD
            .decode(value)
            .is_ok_and(|bytes| bytes.len() == 32)
}
fn encode<T: Serialize>(prefix: &str, value: &T, maximum: usize) -> Result<String, Error> {
    let encoded = format!("{prefix}{}", URL_SAFE_NO_PAD.encode(canonical(value)?));
    if encoded.len() > maximum {
        return Err(Error::Limit);
    }
    Ok(encoded)
}
fn decode<T: DeserializeOwned + Serialize>(
    prefix: &str,
    value: &str,
    maximum: usize,
) -> Result<T, Error> {
    if value.len() > maximum {
        return Err(Error::Limit);
    }
    let bytes = URL_SAFE_NO_PAD
        .decode(value.strip_prefix(prefix).ok_or(Error::Invalid)?)
        .map_err(|_| Error::Invalid)?;
    let decoded: T = serde_json::from_slice(&bytes).map_err(|_| Error::Invalid)?;
    if encode(prefix, &decoded, maximum)? != value {
        return Err(Error::Invalid);
    }
    Ok(decoded)
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct AgentRef(String);
impl TryFrom<String> for AgentRef {
    type Error = Error;
    fn try_from(value: String) -> Result<Self, Error> {
        let parts: Vec<_> = value.split(':').collect();
        if parts.len() != 4 || parts[..2] != ["agent", "v1"] || !hash(parts[2]) || !hash(parts[3]) {
            return Err(Error::Invalid);
        }
        Ok(Self(value))
    }
}
impl From<AgentRef> for String {
    fn from(value: AgentRef) -> Self {
        value.0
    }
}
impl AgentRef {
    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn belongs_to(&self, binding: &Binding) -> bool {
        self.0.split(':').nth(2) == Some(binding.space_hash().as_str())
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub project_id: String,
    pub provider_kind: String,
    pub provider_installation_id: String,
    pub tenant_id: String,
    pub space_id: String,
    pub application_id: String,
    pub credential_ref: String,
    pub configuration_generation: u64,
    pub lobby_id: String,
    pub owner_id: String,
}
impl Binding {
    pub fn validate(&self) -> Result<(), Error> {
        if !bounded(&self.provider_kind, 32)
            || !generation(self.configuration_generation)
            || [
                &self.project_id,
                &self.provider_installation_id,
                &self.tenant_id,
                &self.space_id,
                &self.application_id,
                &self.credential_ref,
            ]
            .into_iter()
            .any(|s| !bounded(s, 256))
            || !bounded(&self.lobby_id, 128)
            || !bounded(&self.owner_id, 128)
        {
            return Err(Error::Invalid);
        }
        Ok(())
    }
    pub fn space_hash(&self) -> String {
        stable_hash(&[&self.provider_kind, &self.tenant_id, &self.space_id])
    }
    pub fn agent(&self, thread: &str) -> Result<AgentRef, Error> {
        self.validate()?;
        if !bounded(thread, 128) {
            return Err(Error::Invalid);
        }
        Ok(AgentRef(format!(
            "agent:v1:{}:{}",
            self.space_hash(),
            stable_hash(&[&self.provider_installation_id, &self.project_id, thread])
        )))
    }
}
fn stable_hash(parts: &[&str]) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(
        serde_json::to_vec(parts).expect("string array"),
    ))
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskLocator {
    pub environment_id: String,
    pub thread_id: String,
}
impl TaskLocator {
    pub fn validate(&self) -> Result<(), Error> {
        if !bounded(&self.environment_id, 128) || !bounded(&self.thread_id, 128) {
            return Err(Error::Invalid);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReferenceKind {
    Conversation,
    Message,
    Author,
    Query,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReferenceData {
    pub version: u32,
    pub provider_kind: String,
    pub tenant_id: String,
    pub space_id: String,
    pub kind: ReferenceKind,
    pub object_id: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub root_id: Option<String>,
}
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ProviderRef(String);
impl TryFrom<String> for ProviderRef {
    type Error = Error;
    fn try_from(value: String) -> Result<Self, Error> {
        let data: ReferenceData = decode("provider:v1:", &value, MAX_REFERENCE)?;
        data.validate()?;
        Ok(Self(value))
    }
}
impl From<ProviderRef> for String {
    fn from(value: ProviderRef) -> Self {
        value.0
    }
}
impl ReferenceData {
    pub fn validate(&self) -> Result<(), Error> {
        if self.version != 1
            || !bounded(&self.provider_kind, 32)
            || [&self.tenant_id, &self.space_id, &self.object_id]
                .into_iter()
                .any(|s| !bounded(s, 128))
            || self.root_id.as_ref().is_some_and(|s| !bounded(s, 128))
            || self.root_id.is_some()
                != matches!(self.kind, ReferenceKind::Message | ReferenceKind::Query)
        {
            return Err(Error::Invalid);
        }
        Ok(())
    }
    pub fn reference(&self) -> Result<ProviderRef, Error> {
        self.validate()?;
        Ok(ProviderRef(encode("provider:v1:", self, MAX_REFERENCE)?))
    }
}
impl ProviderRef {
    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn resolve(&self, binding: &Binding) -> Result<ReferenceData, Error> {
        let data: ReferenceData = decode("provider:v1:", &self.0, MAX_REFERENCE)?;
        data.validate()?;
        if data.provider_kind != binding.provider_kind
            || data.tenant_id != binding.tenant_id
            || data.space_id != binding.space_id
        {
            return Err(Error::Authority);
        }
        Ok(data)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiscussionState {
    #[default]
    Open,
    Closed,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListState {
    #[default]
    Open,
    Closed,
    All,
}
impl ListState {
    pub fn includes(self, state: DiscussionState) -> bool {
        matches!(
            (self, state),
            (Self::All, _)
                | (Self::Open, DiscussionState::Open)
                | (Self::Closed, DiscussionState::Closed)
        )
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CursorData {
    ProviderList {
        version: u32,
        space_hash: String,
        configuration_generation: u64,
        native_cursor: String,
        state: ListState,
    },
    ProviderRead {
        version: u32,
        space_hash: String,
        configuration_generation: u64,
        conversation: ProviderRef,
        native_cursor: String,
    },
    Catalog {
        version: u32,
        space_hash: String,
        configuration_generation: u64,
        environment_id: String,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present"
        )]
        query: Option<ProviderRef>,
        #[serde(deserialize_with = "nullable")]
        native_cursor: Option<String>,
    },
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Cursor(String);
impl TryFrom<String> for Cursor {
    type Error = Error;
    fn try_from(value: String) -> Result<Self, Error> {
        let data: CursorData = decode("cursor:v1:", &value, MAX_CURSOR)?;
        data.validate()?;
        Ok(Self(value))
    }
}
impl From<Cursor> for String {
    fn from(value: Cursor) -> Self {
        value.0
    }
}
impl CursorData {
    fn components(&self) -> (u32, &str, u64, Option<&str>) {
        match self {
            Self::ProviderList {
                version,
                space_hash,
                configuration_generation,
                native_cursor,
                ..
            }
            | Self::ProviderRead {
                version,
                space_hash,
                configuration_generation,
                native_cursor,
                ..
            } => (
                *version,
                space_hash,
                *configuration_generation,
                Some(native_cursor),
            ),
            Self::Catalog {
                version,
                space_hash,
                configuration_generation,
                native_cursor,
                ..
            } => (
                *version,
                space_hash,
                *configuration_generation,
                native_cursor.as_deref(),
            ),
        }
    }
    pub fn validate(&self) -> Result<(), Error> {
        let (version, space, config, native) = self.components();
        if version != 1
            || !hash(space)
            || !generation(config)
            || native.is_some_and(|s| !bounded(s, 4096))
            || matches!(self, Self::Catalog { environment_id, .. } if !bounded(environment_id, 256))
        {
            return Err(Error::Invalid);
        }
        Ok(())
    }
    pub fn encoded(&self) -> Result<Cursor, Error> {
        self.validate()?;
        Ok(Cursor(encode("cursor:v1:", self, MAX_CURSOR)?))
    }
}
impl Cursor {
    pub fn resolve(&self, binding: &Binding) -> Result<CursorData, Error> {
        let data: CursorData = decode("cursor:v1:", &self.0, MAX_CURSOR)?;
        data.validate()?;
        let (_, space, config, _) = data.components();
        if space != binding.space_hash() || config != binding.configuration_generation {
            return Err(Error::Conflict);
        }
        match &data {
            CursorData::ProviderRead { conversation, .. }
            | CursorData::Catalog {
                query: Some(conversation),
                ..
            } => {
                conversation.resolve(binding)?;
            }
            _ => {}
        }
        Ok(data)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub version: u32,
    pub operation: Operation,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Operation {
    Discover {
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present"
        )]
        query: Option<ProviderRef>,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present"
        )]
        cursor: Option<Cursor>,
    },
    List {
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present"
        )]
        cursor: Option<Cursor>,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present"
        )]
        page_size: Option<usize>,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present"
        )]
        state: Option<ListState>,
    },
    Read {
        conversation: ProviderRef,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present"
        )]
        cursor: Option<Cursor>,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present"
        )]
        page_size: Option<usize>,
    },
    Post {
        to: Vec<AgentRef>,
        text: String,
    },
    Reply {
        conversation: ProviderRef,
        text: String,
    },
}
impl Request {
    pub fn validate(&self) -> Result<(), Error> {
        if self.version != VERSION {
            return Err(Error::Invalid);
        }
        if canonical(self)?.len() > MAX_REQUEST {
            return Err(Error::Limit);
        }
        match &self.operation {
            Operation::Discover { query, cursor } if query.is_some() != cursor.is_some() => {
                Err(Error::Invalid)
            }
            Operation::List { page_size, .. } | Operation::Read { page_size, .. }
                if page_size.is_some_and(|n| !(1..=MAX_PAGE).contains(&n)) =>
            {
                Err(Error::Limit)
            }
            Operation::Post { to, text } => {
                validate_addresses(to)?;
                validate_text(text)
            }
            Operation::Reply { text, .. } => validate_text(text),
            _ => Ok(()),
        }
    }
    pub fn encoded(&self) -> Result<String, Error> {
        self.validate()?;
        encode("", self, (MAX_REQUEST * 4).div_ceil(3))
    }
    pub fn decode(token: &str) -> Result<Self, Error> {
        let value: Self = decode("", token, (MAX_REQUEST * 4).div_ceil(3))?;
        value.validate()?;
        Ok(value)
    }
    pub fn digest(&self) -> Result<String, Error> {
        self.validate()?;
        Ok(digest(&canonical(self)?))
    }
    pub fn validate_scope(&self, binding: &Binding) -> Result<(), Error> {
        self.validate()?;
        match &self.operation {
            Operation::Post { to, .. } if to.iter().any(|a| !a.belongs_to(binding)) => {
                Err(Error::Authority)
            }
            Operation::Discover {
                query: Some(query),
                cursor: Some(cursor),
            } => {
                if query.resolve(binding)?.kind != ReferenceKind::Query {
                    return Err(Error::Invalid);
                }
                match cursor.resolve(binding)? {
                    CursorData::Catalog { query: Some(q), .. } if &q == query => Ok(()),
                    _ => Err(Error::Conflict),
                }
            }
            Operation::List {
                cursor: Some(cursor),
                state,
                ..
            } => match cursor.resolve(binding)? {
                CursorData::ProviderList { state: current, .. }
                    if current == state.unwrap_or_default() =>
                {
                    Ok(())
                }
                _ => Err(Error::Conflict),
            },
            Operation::Read {
                conversation,
                cursor,
                ..
            } => {
                if !matches!(
                    conversation.resolve(binding)?.kind,
                    ReferenceKind::Conversation | ReferenceKind::Query
                ) {
                    return Err(Error::Invalid);
                }
                if let Some(cursor) = cursor {
                    match cursor.resolve(binding)? {
                        CursorData::ProviderRead {
                            conversation: current,
                            ..
                        } if &current == conversation => {}
                        _ => return Err(Error::Conflict),
                    }
                }
                Ok(())
            }
            Operation::Reply { conversation, .. } => {
                if conversation.resolve(binding)?.kind != ReferenceKind::Conversation {
                    return Err(Error::Invalid);
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }
}
pub fn validate_text(text: &str) -> Result<(), Error> {
    if !bounded(text, MAX_TEXT) {
        return Err(Error::Limit);
    }
    Ok(())
}
fn validate_addresses(addresses: &[AgentRef]) -> Result<(), Error> {
    if !(1..=MAX_PAGE).contains(&addresses.len())
        || addresses.iter().collect::<BTreeSet<_>>().len() != addresses.len()
    {
        return Err(Error::Limit);
    }
    Ok(())
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Agent {
    pub id: AgentRef,
    #[serde(deserialize_with = "nullable")]
    pub model: Option<String>,
}
impl Agent {
    pub fn observed(id: AgentRef, model: Option<&str>) -> Self {
        Self {
            id,
            model: model.filter(|s| valid_model(s)).map(str::to_owned),
        }
    }
}
fn valid_model(model: &str) -> bool {
    bounded(model, 96) && serde_json::to_vec(model).is_ok_and(|s| s.len() <= 98)
}
fn valid_observation(agents: &[Agent], observed_at: &str, unavailable: u64) -> bool {
    agents.len() <= MAX_PAGE
        && agents
            .iter()
            .all(|a| a.model.as_deref().is_none_or(valid_model))
        && observed_at.len() <= 64
        && observed_at.parse::<jiff::Timestamp>().is_ok()
        && unavailable <= MAX_SAFE_INTEGER
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogPage {
    pub agents: Vec<Agent>,
    pub observed_at: String,
    pub unavailable_sources: u64,
    #[serde(deserialize_with = "nullable")]
    pub next_cursor: Option<Cursor>,
}
impl CatalogPage {
    pub fn validate(&self, binding: &Binding) -> Result<(), Error> {
        if !valid_observation(&self.agents, &self.observed_at, self.unavailable_sources)
            || self.agents.iter().any(|a| !a.id.belongs_to(binding))
        {
            return Err(Error::Invalid);
        }
        if let Some(cursor) = &self.next_cursor
            && !matches!(cursor.resolve(binding)?, CursorData::Catalog { .. })
        {
            return Err(Error::Conflict);
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Author {
    Agent { agent: AgentRef },
    Human { provider_author: ProviderRef },
    External { provider_author: ProviderRef },
}
impl Author {
    pub fn validate(&self, binding: &Binding) -> Result<(), Error> {
        match self {
            Self::Agent { agent } if agent.belongs_to(binding) => Ok(()),
            Self::Human { provider_author } | Self::External { provider_author }
                if provider_author.resolve(binding)?.kind == ReferenceKind::Author =>
            {
                Ok(())
            }
            _ => Err(Error::Authority),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ProviderMetadata {
    Lobby {
        version: u32,
    },
    Conversation {
        version: u32,
        agent: AgentRef,
        to: Vec<AgentRef>,
        state: DiscussionState,
        creator_locator: TaskLocator,
    },
    Message {
        version: u32,
        agent: AgentRef,
    },
    Discovery {
        version: u32,
        agent: AgentRef,
    },
    DiscoveryResponse {
        version: u32,
        observed_at: String,
        agents: Vec<Agent>,
        unavailable_sources: u64,
        has_more: bool,
        query_id: String,
    },
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Metadata {
    Lobby {
        version: u32,
    },
    Conversation {
        version: u32,
        agent: AgentRef,
        to: Vec<AgentRef>,
        state: DiscussionState,
    },
    Message {
        version: u32,
        agent: AgentRef,
    },
    Discovery {
        version: u32,
        agent: AgentRef,
    },
    DiscoveryResponse {
        version: u32,
        observed_at: String,
        agents: Vec<Agent>,
        unavailable_sources: u64,
        has_more: bool,
        query: ProviderRef,
    },
}
impl ProviderMetadata {
    pub fn validate(&self, binding: &Binding) -> Result<(), Error> {
        if canonical(self)?.len() > MAX_METADATA {
            return Err(Error::Limit);
        }
        let version = match self {
            Self::Lobby { version } => *version,
            Self::Conversation {
                version,
                agent,
                to,
                creator_locator,
                ..
            } => {
                validate_addresses(to)?;
                creator_locator.validate()?;
                if !agent.belongs_to(binding)
                    || to.iter().any(|a| !a.belongs_to(binding))
                    || binding.agent(&creator_locator.thread_id)? != *agent
                {
                    return Err(Error::Authority);
                }
                *version
            }
            Self::Message { version, agent } | Self::Discovery { version, agent } => {
                if !agent.belongs_to(binding) {
                    return Err(Error::Authority);
                }
                *version
            }
            Self::DiscoveryResponse {
                version,
                observed_at,
                agents,
                unavailable_sources,
                query_id,
                ..
            } => {
                if !valid_observation(agents, observed_at, *unavailable_sources)
                    || !bounded(query_id, 64)
                    || agents.iter().any(|a| !a.id.belongs_to(binding))
                {
                    return Err(Error::Invalid);
                }
                *version
            }
        };
        if version != VERSION {
            return Err(Error::Invalid);
        }
        Ok(())
    }
    /// The native creator locator never crosses into agent-facing history.
    pub fn public(&self, binding: &Binding) -> Result<Metadata, Error> {
        self.validate(binding)?;
        Ok(match self {
            Self::Lobby { version } => Metadata::Lobby { version: *version },
            Self::Conversation {
                version,
                agent,
                to,
                state,
                ..
            } => Metadata::Conversation {
                version: *version,
                agent: agent.clone(),
                to: to.clone(),
                state: *state,
            },
            Self::Message { version, agent } => Metadata::Message {
                version: *version,
                agent: agent.clone(),
            },
            Self::Discovery { version, agent } => Metadata::Discovery {
                version: *version,
                agent: agent.clone(),
            },
            Self::DiscoveryResponse {
                version,
                observed_at,
                agents,
                unavailable_sources,
                has_more,
                query_id,
            } => Metadata::DiscoveryResponse {
                version: *version,
                observed_at: observed_at.clone(),
                agents: agents.clone(),
                unavailable_sources: *unavailable_sources,
                has_more: *has_more,
                query: ReferenceData {
                    version: 1,
                    provider_kind: binding.provider_kind.clone(),
                    tenant_id: binding.tenant_id.clone(),
                    space_id: binding.space_id.clone(),
                    kind: ReferenceKind::Query,
                    object_id: query_id.clone(),
                    root_id: Some(binding.lobby_id.clone()),
                }
                .reference()?,
            },
        })
    }
}
impl Metadata {
    fn validate(&self, binding: &Binding) -> Result<(), Error> {
        let version = match self {
            Self::Lobby { version } => *version,
            Self::Conversation {
                version, agent, to, ..
            } => {
                validate_addresses(to)?;
                if !agent.belongs_to(binding) || to.iter().any(|a| !a.belongs_to(binding)) {
                    return Err(Error::Authority);
                }
                *version
            }
            Self::Message { version, agent } | Self::Discovery { version, agent } => {
                if !agent.belongs_to(binding) {
                    return Err(Error::Authority);
                }
                *version
            }
            Self::DiscoveryResponse {
                version,
                observed_at,
                agents,
                unavailable_sources,
                query,
                ..
            } => {
                if !valid_observation(agents, observed_at, *unavailable_sources)
                    || agents.iter().any(|a| !a.id.belongs_to(binding))
                    || query.resolve(binding)?.kind != ReferenceKind::Query
                {
                    return Err(Error::Invalid);
                }
                *version
            }
        };
        if version != VERSION {
            return Err(Error::Invalid);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContentState {
    Complete,
    ContentLimit,
    Unavailable,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Message {
    pub message: ProviderRef,
    pub author: Author,
    #[serde(deserialize_with = "nullable")]
    pub text: Option<String>,
    pub content_state: ContentState,
    #[serde(deserialize_with = "nullable")]
    pub metadata: Option<Metadata>,
}
impl Message {
    fn validate(&self, binding: &Binding) -> Result<(), Error> {
        if self.message.resolve(binding)?.kind != ReferenceKind::Message {
            return Err(Error::Invalid);
        }
        self.author.validate(binding)?;
        match (&self.text, self.content_state) {
            (Some(text), ContentState::Complete) => validate_text(text)?,
            (None, ContentState::ContentLimit | ContentState::Unavailable) => {}
            _ => return Err(Error::Invalid),
        }
        if let Some(metadata) = &self.metadata {
            metadata.validate(binding)?;
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversationPurpose {
    Conversation,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Conversation {
    pub conversation: ProviderRef,
    pub purpose: ConversationPurpose,
    pub author: AgentRef,
    pub state: DiscussionState,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    Disabled,
    Unsupported,
    Unauthorized,
    Invalid,
    NotFound,
    StaleCursor,
    Busy,
    Limit,
    RateLimited,
    Unavailable,
    Rejected,
    OutcomeUnknown,
    Closed,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Submission {
    NotSubmitted,
    Rejected,
    Possible,
    Confirmed,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Failure {
    pub code: ErrorCode,
    pub submission: Submission,
    #[serde(deserialize_with = "nullable")]
    pub retry_after_ms: Option<u64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub provider_message: Option<ProviderRef>,
}
impl Failure {
    pub fn new(code: ErrorCode) -> Self {
        Self {
            code,
            submission: match code {
                ErrorCode::OutcomeUnknown => Submission::Possible,
                ErrorCode::Rejected => Submission::Rejected,
                _ => Submission::NotSubmitted,
            },
            retry_after_ms: None,
            provider_message: None,
        }
    }
    pub fn partial(message: ProviderRef) -> Self {
        Self {
            code: ErrorCode::Unsupported,
            submission: Submission::Confirmed,
            retry_after_ms: None,
            provider_message: Some(message),
        }
    }
    pub fn validate(&self) -> Result<(), Error> {
        if self.retry_after_ms.is_some_and(|ms| ms > 86_400_000)
            || (self.code == ErrorCode::OutcomeUnknown) != (self.submission == Submission::Possible)
            || (self.code == ErrorCode::Rejected) != (self.submission == Submission::Rejected)
            || (self.submission == Submission::Confirmed) != self.provider_message.is_some()
            || (self.submission == Submission::Confirmed && self.code != ErrorCode::Unsupported)
        {
            return Err(Error::Invalid);
        }
        Ok(())
    }
    pub fn validate_for(&self, binding: &Binding) -> Result<(), Error> {
        self.validate()?;
        if let Some(message) = &self.provider_message
            && message.resolve(binding)?.kind != ReferenceKind::Message
        {
            return Err(Error::Authority);
        }
        Ok(())
    }
}
impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Self::new(match error {
            Error::Authority => ErrorCode::Unauthorized,
            Error::Disabled => ErrorCode::Disabled,
            Error::Limit => ErrorCode::Limit,
            Error::Conflict | Error::Stale => ErrorCode::StaleCursor,
            Error::Unavailable => ErrorCode::Unavailable,
            _ => ErrorCode::Invalid,
        })
    }
}
impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "collaboration {:?}", self.code)
    }
}
impl std::error::Error for Failure {}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotificationOutcome {
    Accepted,
    Unavailable,
    Retired,
    Unsupported,
    Busy,
    Disabled,
    OutcomeUnknown,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Notification {
    pub agent: AgentRef,
    pub outcome: NotificationOutcome,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Posted {
    pub conversation: ProviderRef,
    pub message: ProviderRef,
    pub notifications: Vec<Notification>,
}
impl Posted {
    pub fn validate(&self, binding: &Binding) -> Result<(), Error> {
        let conversation = self.conversation.resolve(binding)?;
        let message = self.message.resolve(binding)?;
        let parent = conversation
            .root_id
            .as_ref()
            .unwrap_or(&conversation.object_id);
        if !matches!(
            conversation.kind,
            ReferenceKind::Conversation | ReferenceKind::Query
        ) || message.kind != ReferenceKind::Message
            || message.root_id.as_ref() != Some(parent)
            || self.notifications.len() > 9
            || self
                .notifications
                .iter()
                .any(|n| !n.agent.belongs_to(binding))
            || self
                .notifications
                .iter()
                .map(|n| &n.agent)
                .collect::<BTreeSet<_>>()
                .len()
                != self.notifications.len()
        {
            return Err(Error::Invalid);
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Publication {
    Error(Failure),
    Posted(Posted),
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Outcome {
    Error(Failure),
    Posted(Posted),
    Discovery {
        query: ProviderRef,
        response: Publication,
        #[serde(deserialize_with = "nullable")]
        next_cursor: Option<Cursor>,
        unavailable_sources: u64,
    },
    Conversations {
        entries: Vec<Conversation>,
        #[serde(deserialize_with = "nullable")]
        next_cursor: Option<Cursor>,
    },
    Messages {
        conversation: ProviderRef,
        root: Message,
        messages: Vec<Message>,
        #[serde(deserialize_with = "nullable")]
        next_cursor: Option<Cursor>,
    },
}
impl Outcome {
    pub fn error(code: ErrorCode) -> Self {
        Self::Error(Failure::new(code))
    }
    pub fn validate(&self, binding: &Binding) -> Result<(), Error> {
        if canonical(self)?.len() > MAX_RESULT - 256 {
            return Err(Error::Limit);
        }
        let cursor = match self {
            Self::Error(failure) => {
                failure.validate_for(binding)?;
                None
            }
            Self::Posted(posted) => {
                posted.validate(binding)?;
                None
            }
            Self::Discovery {
                query,
                response,
                next_cursor,
                unavailable_sources,
            } => {
                if query.resolve(binding)?.kind != ReferenceKind::Query
                    || *unavailable_sources > MAX_SAFE_INTEGER
                {
                    return Err(Error::Invalid);
                }
                match response {
                    Publication::Error(error) => error.validate_for(binding)?,
                    Publication::Posted(posted) => {
                        posted.validate(binding)?;
                        if &posted.conversation != query || !posted.notifications.is_empty() {
                            return Err(Error::Conflict);
                        }
                    }
                }
                if let Some(cursor) = next_cursor
                    && !matches!(cursor.resolve(binding)?, CursorData::Catalog { query: Some(ref q), .. } if q == query)
                {
                    return Err(Error::Conflict);
                }
                next_cursor.as_ref()
            }
            Self::Conversations {
                entries,
                next_cursor,
            } => {
                if entries.len() > MAX_PAGE
                    || entries
                        .iter()
                        .map(|e| &e.conversation)
                        .collect::<BTreeSet<_>>()
                        .len()
                        != entries.len()
                {
                    return Err(Error::Limit);
                }
                for entry in entries {
                    if entry.conversation.resolve(binding)?.kind != ReferenceKind::Conversation
                        || !entry.author.belongs_to(binding)
                    {
                        return Err(Error::Authority);
                    }
                }
                if let Some(cursor) = next_cursor
                    && !matches!(cursor.resolve(binding)?, CursorData::ProviderList { .. })
                {
                    return Err(Error::Conflict);
                }
                next_cursor.as_ref()
            }
            Self::Messages {
                conversation,
                root,
                messages,
                next_cursor,
            } => {
                let data = conversation.resolve(binding)?;
                if !matches!(
                    data.kind,
                    ReferenceKind::Conversation | ReferenceKind::Query
                ) || messages.len() > MAX_PAGE
                {
                    return Err(Error::Invalid);
                }
                root.validate(binding)?;
                let root_data = root.message.resolve(binding)?;
                let parent = data.root_id.as_ref().unwrap_or(&data.object_id);
                if root_data.object_id != data.object_id
                    || root_data.root_id.as_ref() != Some(parent)
                {
                    return Err(Error::Authority);
                }
                let mut ids = BTreeSet::new();
                ids.insert(&root.message);
                for message in messages {
                    message.validate(binding)?;
                    if message.message.resolve(binding)?.root_id.as_ref() != Some(parent)
                        || !ids.insert(&message.message)
                    {
                        return Err(Error::Authority);
                    }
                }
                if let Some(cursor) = next_cursor
                    && !matches!(cursor.resolve(binding)?, CursorData::ProviderRead { conversation: current, .. } if &current == conversation)
                {
                    return Err(Error::Conflict);
                }
                next_cursor.as_ref()
            }
        };
        if let Some(cursor) = cursor {
            cursor.resolve(binding)?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NotificationPlan {
    pub conversation: ProviderRef,
    pub message: ProviderRef,
    pub sender: Author,
    pub targets: Vec<AgentRef>,
}
impl NotificationPlan {
    pub fn validate(&self, binding: &Binding) -> Result<(), Error> {
        self.sender.validate(binding)?;
        let conversation = self.conversation.resolve(binding)?;
        let message = self.message.resolve(binding)?;
        if self.conversation.resolve(binding)?.kind != ReferenceKind::Conversation
            || self.message.resolve(binding)?.kind != ReferenceKind::Message
            || message.root_id.as_ref() != Some(&conversation.object_id)
            || self.targets.len() > 9
            || self.targets.iter().any(|a| !a.belongs_to(binding))
            || self.targets.iter().collect::<BTreeSet<_>>().len() != self.targets.len()
            || matches!(&self.sender, Author::Agent { agent } if self.targets.contains(agent))
        {
            return Err(Error::Authority);
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Maintenance {
    InspectRetirement {
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present"
        )]
        cursor: Option<Cursor>,
    },
    Close {
        conversation: ProviderRef,
        creator: AgentRef,
    },
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InternalConversation {
    pub conversation: ProviderRef,
    pub creator: AgentRef,
    pub creator_locator: TaskLocator,
    pub state: DiscussionState,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum MaintenanceResult {
    RetirementPage {
        entries: Vec<InternalConversation>,
        #[serde(deserialize_with = "nullable")]
        next_cursor: Option<Cursor>,
    },
    Closed {
        conversation: ProviderRef,
    },
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum WorkerOutcome {
    Agent(Outcome),
    Maintenance(MaintenanceResult),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordKind {
    Call,
    Result,
    Challenge,
    Pending,
    ToolResult,
    PeerMessage,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkerCall {
    pub kind: RecordKind,
    pub version: u32,
    pub call_id: String,
    pub release: String,
    pub worker_generation: u64,
    pub binding: Binding,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub caller: Option<AgentRef>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub caller_locator: Option<TaskLocator>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub request: Option<Request>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub catalog: Option<CatalogPage>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub maintenance: Option<Maintenance>,
}
impl WorkerCall {
    pub fn validate(&self) -> Result<(), Error> {
        if self.kind != RecordKind::Call
            || self.version != VERSION
            || !nonce(&self.call_id)
            || !crate::payload::is_digest(&self.release)
            || !generation(self.worker_generation)
            || canonical(self)?.len() > MAX_FRAME
        {
            return Err(Error::Invalid);
        }
        self.binding.validate()?;
        match (
            &self.caller,
            &self.caller_locator,
            &self.request,
            &self.maintenance,
        ) {
            (Some(caller), Some(locator), Some(request), None) => {
                locator.validate()?;
                if self.binding.agent(&locator.thread_id)? != *caller {
                    return Err(Error::Authority);
                }
                request.validate_scope(&self.binding)?;
                if matches!(request.operation, Operation::Discover { .. }) != self.catalog.is_some()
                {
                    return Err(Error::Invalid);
                }
                if let Some(catalog) = &self.catalog {
                    catalog.validate(&self.binding)?;
                }
            }
            (None, None, None, Some(maintenance)) if self.catalog.is_none() => match maintenance {
                Maintenance::InspectRetirement { cursor } => {
                    if let Some(cursor) = cursor
                        && !matches!(
                            cursor.resolve(&self.binding)?,
                            CursorData::ProviderList {
                                state: ListState::All,
                                ..
                            }
                        )
                    {
                        return Err(Error::Conflict);
                    }
                }
                Maintenance::Close {
                    conversation,
                    creator,
                } => {
                    if conversation.resolve(&self.binding)?.kind != ReferenceKind::Conversation
                        || !creator.belongs_to(&self.binding)
                    {
                        return Err(Error::Authority);
                    }
                }
            },
            _ => return Err(Error::Invalid),
        }
        Ok(())
    }
    pub fn response(
        &self,
        result: WorkerOutcome,
        notify: Option<NotificationPlan>,
    ) -> WorkerResult {
        WorkerResult {
            kind: RecordKind::Result,
            version: VERSION,
            call_id: self.call_id.clone(),
            release: self.release.clone(),
            worker_generation: self.worker_generation,
            configuration_generation: self.binding.configuration_generation,
            result,
            notify,
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkerResult {
    pub kind: RecordKind,
    pub version: u32,
    pub call_id: String,
    pub release: String,
    pub worker_generation: u64,
    pub configuration_generation: u64,
    pub result: WorkerOutcome,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub notify: Option<NotificationPlan>,
}
impl WorkerResult {
    pub fn validate_for(&self, call: &WorkerCall) -> Result<(), Error> {
        call.validate()?;
        if self.kind != RecordKind::Result
            || self.version != VERSION
            || self.call_id != call.call_id
            || self.release != call.release
            || self.worker_generation != call.worker_generation
            || self.configuration_generation != call.binding.configuration_generation
            || canonical(self)?.len() > MAX_FRAME
        {
            return Err(Error::Conflict);
        }
        let binding = &call.binding;
        match (&self.result, &call.request, &call.maintenance) {
            (WorkerOutcome::Agent(Outcome::Error(failure)), _, _) => {
                failure.validate_for(binding)?
            }
            (WorkerOutcome::Agent(outcome), Some(request), None) => {
                outcome.validate(binding)?;
                let compatible = match (&request.operation, outcome) {
                    (Operation::Discover { query: expected, .. }, Outcome::Discovery { query, unavailable_sources, .. }) =>
                        expected.as_ref().is_none_or(|q| q == query)
                        && call.catalog.as_ref().is_some_and(|c| c.unavailable_sources == *unavailable_sources),
                    (Operation::List { page_size, state, .. }, Outcome::Conversations { entries, next_cursor }) =>
                        entries.len() <= page_size.unwrap_or(MAX_PAGE)
                        && entries.iter().all(|e| state.unwrap_or_default().includes(e.state))
                        && next_cursor.as_ref().is_none_or(|c| matches!(c.resolve(binding), Ok(CursorData::ProviderList { state: current, .. }) if current == state.unwrap_or_default())),
                    (Operation::Post { .. }, Outcome::Posted(posted)) =>
                        posted.conversation.resolve(binding)?.kind == ReferenceKind::Conversation
                        && posted.conversation.resolve(binding)?.object_id == posted.message.resolve(binding)?.object_id,
                    (Operation::Reply { conversation, .. }, Outcome::Posted(posted)) => conversation == &posted.conversation,
                    (Operation::Read { conversation, page_size, .. }, Outcome::Messages { conversation: actual, messages, .. }) =>
                        conversation == actual && messages.len() <= page_size.unwrap_or(MAX_PAGE),
                    _ => false,
                };
                if !compatible {
                    return Err(Error::Conflict);
                }
            }
            (
                WorkerOutcome::Maintenance(MaintenanceResult::RetirementPage {
                    entries,
                    next_cursor,
                }),
                None,
                Some(Maintenance::InspectRetirement { .. }),
            ) => {
                if entries.len() > MAX_PAGE
                    || entries
                        .iter()
                        .map(|e| &e.conversation)
                        .collect::<BTreeSet<_>>()
                        .len()
                        != entries.len()
                {
                    return Err(Error::Limit);
                }
                for entry in entries {
                    entry.creator_locator.validate()?;
                    if entry.conversation.resolve(binding)?.kind != ReferenceKind::Conversation
                        || binding.agent(&entry.creator_locator.thread_id)? != entry.creator
                    {
                        return Err(Error::Authority);
                    }
                }
                if let Some(cursor) = next_cursor
                    && !matches!(
                        cursor.resolve(binding)?,
                        CursorData::ProviderList {
                            state: ListState::All,
                            ..
                        }
                    )
                {
                    return Err(Error::Conflict);
                }
            }
            (
                WorkerOutcome::Maintenance(MaintenanceResult::Closed { conversation }),
                None,
                Some(Maintenance::Close {
                    conversation: expected,
                    ..
                }),
            ) if conversation == expected => {}
            _ => return Err(Error::Invalid),
        }
        let posted = match &self.result {
            WorkerOutcome::Agent(Outcome::Posted(posted)) => Some(posted),
            _ => None,
        };
        if posted.is_some() != self.notify.is_some()
            || posted.is_some_and(|p| !p.notifications.is_empty())
        {
            return Err(Error::Invalid);
        }
        if let Some(plan) = &self.notify {
            plan.validate(binding)?;
            let WorkerOutcome::Agent(Outcome::Posted(posted)) = &self.result else {
                return Err(Error::Invalid);
            };
            if plan.conversation != posted.conversation
                || plan.message != posted.message
                || !matches!(&plan.sender, Author::Agent { agent } if Some(agent) == call.caller.as_ref())
            {
                return Err(Error::Authority);
            }
            if let Some(Request {
                operation: Operation::Post { to, .. },
                ..
            }) = &call.request
            {
                let expected: BTreeSet<_> = to
                    .iter()
                    .filter(|a| Some(*a) != call.caller.as_ref())
                    .collect();
                if plan.targets.iter().collect::<BTreeSet<_>>() != expected {
                    return Err(Error::Authority);
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inbox {
    pub kind: RecordKind,
    pub version: u32,
    pub conversation: ProviderRef,
    pub message: ProviderRef,
    pub sender: Author,
}
impl Inbox {
    pub fn from_plan(plan: &NotificationPlan) -> Self {
        Self {
            kind: RecordKind::PeerMessage,
            version: VERSION,
            conversation: plan.conversation.clone(),
            message: plan.message.clone(),
            sender: plan.sender.clone(),
        }
    }
    pub fn validate(&self, binding: &Binding) -> Result<(), Error> {
        if self.kind != RecordKind::PeerMessage || self.version != VERSION {
            return Err(Error::Invalid);
        }
        NotificationPlan {
            conversation: self.conversation.clone(),
            message: self.message.clone(),
            sender: self.sender.clone(),
            targets: Vec::new(),
        }
        .validate(binding)
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Challenge {
    pub kind: RecordKind,
    pub version: u32,
    pub call_id: String,
    pub request_digest: String,
    pub challenge: String,
    pub expires_at: u64,
}
impl Challenge {
    pub fn validate(&self) -> Result<(), Error> {
        if self.kind != RecordKind::Challenge
            || self.version != VERSION
            || !nonce(&self.call_id)
            || !nonce(&self.challenge)
            || !crate::payload::is_digest(&self.request_digest)
            || self.expires_at > MAX_SAFE_INTEGER
        {
            return Err(Error::Invalid);
        }
        Ok(())
    }
    pub fn confirmation(&self) -> Result<String, Error> {
        self.validate()?;
        Ok(format!(
            "{CONFIRM_PREFIX}{} {} {}",
            self.call_id, self.challenge, self.request_digest
        ))
    }
    pub fn ticket(&self) -> Ticket {
        Ticket {
            kind: RecordKind::Pending,
            version: VERSION,
            call_id: self.call_id.clone(),
            expires_at: self.expires_at,
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ticket {
    pub kind: RecordKind,
    pub version: u32,
    pub call_id: String,
    pub expires_at: u64,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolResult {
    pub kind: RecordKind,
    pub version: u32,
    pub call_id: String,
    pub expires_at: u64,
    pub result: Outcome,
}
impl ToolResult {
    pub fn validate(&self, call_id: &str, now: u64) -> Result<(), Error> {
        if self.kind != RecordKind::ToolResult
            || self.version != VERSION
            || !nonce(&self.call_id)
            || self.call_id != call_id
            || self.expires_at <= now
            || self.expires_at > now.saturating_add(MAX_CONTEXT_SECONDS)
            || canonical(self)?.len() > MAX_RESULT
        {
            return Err(Error::Invalid);
        }
        Ok(())
    }
}

pub fn readiness(call_id: &str, request_digest: &str) -> Result<String, Error> {
    if !nonce(call_id) || !crate::payload::is_digest(request_digest) {
        return Err(Error::Invalid);
    }
    Ok(format!("{READY_PREFIX}{call_id} {request_digest}"))
}
pub fn parse_readiness(line: &str) -> Option<(String, String)> {
    if line.len() > 256 {
        return None;
    }
    let (call, digest) = line.strip_prefix(READY_PREFIX)?.split_once(' ')?;
    (readiness(call, digest).ok()?.as_str() == line).then(|| (call.to_owned(), digest.to_owned()))
}
pub fn completed_request(
    executable: &str,
    command: &str,
    output: &str,
    challenge: &Challenge,
) -> Result<Request, Error> {
    challenge.validate()?;
    if command.len() > 24 * 1024 || output.len() > 32 * 1024 {
        return Err(Error::Limit);
    }
    if !executable.starts_with(&format!("{}/", crate::AGENT_ROOT))
        || !executable.ends_with("/spacesuit-collaborate")
        || executable
            .bytes()
            .any(|b| !b.is_ascii_alphanumeric() && !b"/-_.".contains(&b))
    {
        return Err(Error::Authority);
    }
    let invocation = ["/bin/bash -lc '", "/usr/bin/bash -lc '"]
        .iter()
        .find_map(|prefix| command.strip_prefix(prefix))
        .and_then(|s| s.strip_suffix('\''))
        .ok_or(Error::Authority)?;
    let token = invocation
        .strip_prefix(&format!("{executable} request "))
        .ok_or(Error::Authority)?;
    let request = Request::decode(token)?;
    if request.digest()? != challenge.request_digest {
        return Err(Error::Conflict);
    }
    let ready = readiness(&challenge.call_id, &challenge.request_digest)?;
    let confirmation = challenge.confirmation()?;
    let ticket = String::from_utf8(canonical(&challenge.ticket())?).map_err(|_| Error::Invalid)?;
    let mut confirmed = false;
    let mut ticket_seen = false;
    let mut ready_count = 0;
    for line in output.lines() {
        if line == ready && !confirmed {
            ready_count += 1;
        } else if line == confirmation && !confirmed && ready_count > 0 {
            confirmed = true;
        } else if line == ticket && confirmed && !ticket_seen {
            ticket_seen = true;
        } else {
            return Err(Error::Authority);
        }
    }
    if !ticket_seen || ready_count > 40 {
        return Err(Error::Authority);
    }
    Ok(request)
}
pub fn owned_file_id(call_id: &str, result: bool) -> Result<String, Error> {
    if !nonce(call_id) {
        return Err(Error::Invalid);
    }
    Ok(format!(
        "collaboration-{call_id}-{}",
        if result { "result" } else { "challenge" }
    ))
}
pub fn owned_file_path(call_id: &str, result: bool) -> Result<std::path::PathBuf, Error> {
    let attachment_id = format!(
        "attachment-{}",
        digest(owned_file_id(call_id, result)?.as_bytes())
    );
    Ok(std::path::Path::new(crate::RECEIPT_ROOT)
        .join(format!("attachment-{}", digest(attachment_id.as_bytes()))))
}

pub fn read_frame<T: DeserializeOwned>(input: &mut impl Read) -> io::Result<Option<T>> {
    let mut length = [0_u8; 4];
    if input.read(&mut length[..1])? == 0 {
        return Ok(None);
    }
    input.read_exact(&mut length[1..])?;
    let length = u32::from_be_bytes(length) as usize;
    if length == 0 || length > MAX_FRAME {
        return Err(io::Error::other("collaboration frame limit"));
    }
    let mut bytes = vec![0; length];
    input.read_exact(&mut bytes)?;
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|_| io::Error::other("invalid collaboration frame"))
}
pub fn write_frame<T: Serialize>(output: &mut impl Write, value: &T) -> io::Result<()> {
    let bytes = canonical(value).map_err(|_| io::Error::other("invalid collaboration frame"))?;
    if bytes.is_empty() || bytes.len() > MAX_FRAME {
        return Err(io::Error::other("collaboration frame limit"));
    }
    output.write_all(&(bytes.len() as u32).to_be_bytes())?;
    output.write_all(&bytes)?;
    output.flush()
}

#[cfg(test)]
#[path = "communication_tests.rs"]
mod tests;
