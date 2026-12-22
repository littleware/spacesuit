use std::{
    collections::BTreeSet,
    fmt,
    io::{self, Read, Write},
    str::FromStr,
};

use serde::{
    Deserialize, Deserializer, Serialize,
    de::{DeserializeOwned, MapAccess, SeqAccess, Visitor},
};
use serde_json::{Map, Value};
use sha2::{Digest as _, Sha256};

use crate::error::{SessionError, frame, limit};

pub const CONTRACT_VERSION: &str = "3.0.0";
pub const HEADER_MAX: usize = 65_536;
pub const APP_SERVER_FRAME_MAX: usize = 16 * 1024 * 1024;
pub const REQUEST_BODY_MAX: usize = 100 * 1024 * 1024;
pub const RESPONSE_BODY_MAX: usize = 250 * 1024 * 1024;

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(transparent)]
pub struct Identifier(String);

impl Identifier {
    pub fn new(value: impl Into<String>) -> Result<Self, SessionError> {
        let value = value.into();
        if value.is_empty()
            || value.len() > 128
            || !value.as_bytes()[0].is_ascii_alphanumeric()
            || !value.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b':' | b'-')
            })
        {
            return Err(frame("identifier is outside the protocol grammar"));
        }
        Ok(Self(value))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for Identifier {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::new(value).map_err(serde::de::Error::custom)
    }
}

impl fmt::Display for Identifier {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
pub struct Digest([u8; 32]);

impl Digest {
    #[must_use]
    pub fn of(bytes: &[u8]) -> Self {
        Self(Sha256::digest(bytes).into())
    }

    #[must_use]
    pub fn bytes(self) -> [u8; 32] {
        self.0
    }
}

impl fmt::Debug for Digest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, formatter)
    }
}

impl fmt::Display for Digest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("sha256:")?;
        for byte in self.0 {
            write!(formatter, "{byte:02x}")?;
        }
        Ok(())
    }
}

impl FromStr for Digest {
    type Err = SessionError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let hex = value
            .strip_prefix("sha256:")
            .ok_or_else(|| frame("digest has an unsupported algorithm"))?;
        if hex.len() != 64
            || !hex
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
        {
            return Err(frame("digest is outside the protocol grammar"));
        }
        let mut bytes = [0_u8; 32];
        for (index, pair) in hex.as_bytes().as_chunks::<2>().0.iter().enumerate() {
            let text = std::str::from_utf8(pair).map_err(|_| frame("digest is not ASCII"))?;
            bytes[index] = u8::from_str_radix(text, 16)
                .map_err(|_| frame("digest is outside the protocol grammar"))?;
        }
        Ok(Self(bytes))
    }
}

impl Serialize for Digest {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Digest {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        String::deserialize(deserializer)?
            .parse()
            .map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AgentSessionIdentity {
    pub project_id: Identifier,
    pub environment_id: Identifier,
    pub app_server_id: Identifier,
    pub environment_generation: u64,
}

impl AgentSessionIdentity {
    pub fn new(
        project_id: Identifier,
        environment_id: Identifier,
        app_server_id: Identifier,
        environment_generation: u64,
    ) -> Result<Self, SessionError> {
        if environment_generation == 0 {
            return Err(SessionError::new(
                crate::SessionErrorCode::Identity,
                false,
                "environment generation must be positive",
            ));
        }
        Ok(Self {
            project_id,
            environment_id,
            app_server_id,
            environment_generation,
        })
    }

    pub(crate) fn validate(&self) -> Result<(), SessionError> {
        if self.environment_generation == 0 {
            return Err(SessionError::new(
                crate::SessionErrorCode::Identity,
                false,
                "environment generation must be positive",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum HelloKind {
    SessionHello,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionHello {
    pub kind: HelloKind,
    pub contract_version: String,
    pub expected_identity: AgentSessionIdentity,
}

impl SessionHello {
    #[must_use]
    pub fn new(expected_identity: AgentSessionIdentity) -> Self {
        Self {
            kind: HelloKind::SessionHello,
            contract_version: CONTRACT_VERSION.to_owned(),
            expected_identity,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum AcceptedKind {
    SessionAccepted,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionAccepted {
    pub kind: AcceptedKind,
    pub contract_version: String,
    pub identity: AgentSessionIdentity,
    pub connection_generation: u64,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Operation {
    AppServerSend,
    AppServerPoll,
    StageAttachment,
    RemoveAttachment,
    PrepareResultDrop,
    CollectResultFiles,
    RemoveResultDrop,
}

impl Operation {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AppServerSend => "app-server-send",
            Self::AppServerPoll => "app-server-poll",
            Self::StageAttachment => "stage-attachment",
            Self::RemoveAttachment => "remove-attachment",
            Self::PrepareResultDrop => "prepare-result-drop",
            Self::CollectResultFiles => "collect-result-files",
            Self::RemoveResultDrop => "remove-result-drop",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RequestKind {
    SessionRequest,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionRequest {
    pub kind: RequestKind,
    pub request_id: Identifier,
    pub operation: Operation,
    pub content_digest: Digest,
    pub body_length: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Value>,
}

impl SessionRequest {
    pub(crate) fn sequence(&self) -> Result<u64, SessionError> {
        let suffix = self
            .request_id
            .as_str()
            .strip_prefix("request-")
            .filter(|value| {
                !value.is_empty()
                    && !value.starts_with('0')
                    && value.bytes().all(|byte| byte.is_ascii_digit())
            })
            .ok_or_else(|| frame("request identifier is not a canonical sequence"))?;
        suffix
            .parse()
            .map_err(|_| frame("request sequence is outside its bound"))
    }

    pub fn new(
        request_id: Identifier,
        operation: Operation,
        metadata: Option<Value>,
        body: &[u8],
    ) -> Result<Self, SessionError> {
        let body_length =
            u64::try_from(body.len()).map_err(|_| limit("request body is too large"))?;
        let content_digest = request_digest(operation, metadata.as_ref(), body)?;
        Ok(Self {
            kind: RequestKind::SessionRequest,
            request_id,
            operation,
            content_digest,
            body_length,
            metadata,
        })
    }

    pub(crate) fn validate(&self, body: &[u8]) -> Result<(), SessionError> {
        let length = usize::try_from(self.body_length)
            .map_err(|_| limit("request body length cannot be represented"))?;
        if length > REQUEST_BODY_MAX || length != body.len() {
            return Err(limit("request body length is outside its bound"));
        }
        if self.metadata.as_ref().is_some_and(|value| {
            !value.is_object() || value.as_object().is_some_and(|object| object.len() > 16)
        }) {
            return Err(frame("request metadata is not a bounded object"));
        }
        if request_digest(self.operation, self.metadata.as_ref(), body)? != self.content_digest {
            return Err(frame("request content digest does not match"));
        }
        Ok(())
    }
}

/// Digest the complete operation payload, not only its binary body.
pub fn request_digest(
    operation: Operation,
    metadata: Option<&Value>,
    body: &[u8],
) -> Result<Digest, SessionError> {
    let metadata = match metadata {
        Some(value) => {
            serde_json::to_vec(value).map_err(|_| frame("request metadata cannot be encoded"))?
        }
        None => b"null".to_vec(),
    };
    let mut digest = Sha256::new();
    digest.update(b"spacesuit-agent-session-request-v1\0");
    digest.update(operation.as_str().as_bytes());
    digest.update([0]);
    digest.update((metadata.len() as u64).to_be_bytes());
    digest.update(&metadata);
    digest.update((body.len() as u64).to_be_bytes());
    digest.update(body);
    Ok(Digest(digest.finalize().into()))
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ResponseKind {
    SessionResponse,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ResponseOutcome {
    Succeeded,
    Idle,
    Closed,
    Failed,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionResponse {
    pub kind: ResponseKind,
    pub request_id: Identifier,
    pub outcome: ResponseOutcome,
    pub body_length: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_digest: Option<Digest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<crate::SessionErrorCode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retryable: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Value>,
}

impl SessionResponse {
    pub(crate) fn success(
        request_id: Identifier,
        outcome: ResponseOutcome,
        body: &[u8],
        metadata: Option<Value>,
    ) -> Result<Self, SessionError> {
        if body.len() > RESPONSE_BODY_MAX {
            return Err(limit("response aggregate exceeds its bound"));
        }
        Ok(Self {
            kind: ResponseKind::SessionResponse,
            request_id,
            outcome,
            body_length: body.len() as u64,
            content_digest: (!body.is_empty()).then(|| Digest::of(body)),
            error_code: None,
            retryable: None,
            metadata,
        })
    }

    pub(crate) fn failure(request_id: Identifier, error: &SessionError) -> Self {
        Self {
            kind: ResponseKind::SessionResponse,
            request_id,
            outcome: ResponseOutcome::Failed,
            body_length: 0,
            content_digest: None,
            error_code: Some(error.code()),
            retryable: Some(error.retryable()),
            metadata: None,
        }
    }
}

/// Reads the length-delimited strict JSON header and its exact binary body.
pub struct FrameReader<R> {
    inner: R,
}

impl<R: Read> FrameReader<R> {
    #[must_use]
    pub const fn new(inner: R) -> Self {
        Self { inner }
    }

    pub fn read_header<T: DeserializeOwned>(&mut self) -> Result<Option<T>, SessionError> {
        let mut prefix = [0_u8; 4];
        match self.inner.read(&mut prefix[..1]) {
            Ok(0) => return Ok(None),
            Ok(1) => {}
            Ok(_) => unreachable!("one-byte read returned more than one byte"),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {
                return self.read_header();
            }
            Err(_) => return Err(frame("frame header length could not be read")),
        }
        self.inner
            .read_exact(&mut prefix[1..])
            .map_err(|_| frame("frame header length is truncated"))?;
        let length = u32::from_be_bytes(prefix) as usize;
        if length == 0 || length > HEADER_MAX {
            return Err(limit("frame header length is outside its bound"));
        }
        let mut bytes = vec![0_u8; length];
        self.inner
            .read_exact(&mut bytes)
            .map_err(|_| frame("frame JSON header is truncated"))?;
        decode_strict_json(&bytes).map(Some)
    }

    pub fn read_body(&mut self, declared: u64, maximum: usize) -> Result<Vec<u8>, SessionError> {
        let length = usize::try_from(declared)
            .map_err(|_| limit("frame body length cannot be represented"))?;
        if length > maximum {
            return Err(limit("frame body exceeds its operation bound"));
        }
        let mut body = vec![0_u8; length];
        self.inner
            .read_exact(&mut body)
            .map_err(|_| frame("frame body is truncated"))?;
        Ok(body)
    }

    #[must_use]
    pub fn into_inner(self) -> R {
        self.inner
    }
}

/// Decode one strict JSON value, rejecting duplicate object keys, unknown
/// fields on the selected target type, and trailing content.
pub fn decode_strict_json<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, SessionError> {
    let mut deserializer = serde_json::Deserializer::from_slice(bytes);
    let StrictValue(value) = StrictValue::deserialize(&mut deserializer)
        .map_err(|_| frame("frame JSON header is malformed or not strict"))?;
    deserializer
        .end()
        .map_err(|_| frame("frame JSON header has trailing content"))?;
    serde_json::from_value(value).map_err(|_| frame("frame JSON header is malformed or not strict"))
}

struct StrictValue(Value);

impl<'de> Deserialize<'de> for StrictValue {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_any(StrictValueVisitor)
    }
}

struct StrictValueVisitor;

impl<'de> Visitor<'de> for StrictValueVisitor {
    type Value = StrictValue;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("strict JSON without duplicate object keys")
    }

    fn visit_unit<E>(self) -> Result<Self::Value, E> {
        Ok(StrictValue(Value::Null))
    }

    fn visit_bool<E>(self, value: bool) -> Result<Self::Value, E> {
        Ok(StrictValue(Value::Bool(value)))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Self::Value, E> {
        Ok(StrictValue(Value::Number(value.into())))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Self::Value, E> {
        Ok(StrictValue(Value::Number(value.into())))
    }

    fn visit_f64<E>(self, value: f64) -> Result<Self::Value, E>
    where
        E: serde::de::Error,
    {
        serde_json::Number::from_f64(value)
            .map(Value::Number)
            .map(StrictValue)
            .ok_or_else(|| E::custom("non-finite JSON number"))
    }

    fn visit_str<E>(self, value: &str) -> Result<Self::Value, E> {
        Ok(StrictValue(Value::String(value.to_owned())))
    }

    fn visit_string<E>(self, value: String) -> Result<Self::Value, E> {
        Ok(StrictValue(Value::String(value)))
    }

    fn visit_seq<A>(self, mut sequence: A) -> Result<Self::Value, A::Error>
    where
        A: SeqAccess<'de>,
    {
        let mut values = Vec::new();
        while let Some(StrictValue(value)) = sequence.next_element()? {
            values.push(value);
        }
        Ok(StrictValue(Value::Array(values)))
    }

    fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        let mut keys = BTreeSet::new();
        let mut values = Map::new();
        while let Some(key) = map.next_key::<String>()? {
            if !keys.insert(key.clone()) {
                return Err(serde::de::Error::custom("duplicate JSON object key"));
            }
            let StrictValue(value) = map.next_value()?;
            values.insert(key, value);
        }
        Ok(StrictValue(Value::Object(values)))
    }
}

/// Writes a length-delimited strict JSON header and its exact binary body.
pub struct FrameWriter<W> {
    inner: W,
}

impl<W: Write> FrameWriter<W> {
    #[must_use]
    pub const fn new(inner: W) -> Self {
        Self { inner }
    }

    pub fn write<T: Serialize>(
        &mut self,
        header: &T,
        body: &[u8],
        declared_body_length: u64,
        maximum_body_length: usize,
    ) -> Result<(), SessionError> {
        if body.len() > maximum_body_length || body.len() as u64 != declared_body_length {
            return Err(limit("outbound frame body is outside its declared bound"));
        }
        let header = serde_json::to_vec(header)
            .map_err(|_| frame("frame JSON header could not be encoded"))?;
        if header.is_empty() || header.len() > HEADER_MAX {
            return Err(limit("outbound frame header exceeds its bound"));
        }
        let prefix = u32::try_from(header.len())
            .map_err(|_| limit("outbound frame header cannot be represented"))?
            .to_be_bytes();
        self.inner
            .write_all(&prefix)
            .and_then(|()| self.inner.write_all(&header))
            .and_then(|()| self.inner.write_all(body))
            .and_then(|()| self.inner.flush())
            .map_err(|_| frame("outbound frame could not be written"))
    }

    #[must_use]
    pub fn into_inner(self) -> W {
        self.inner
    }
}
