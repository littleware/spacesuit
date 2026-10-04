//! Shared configuration, hashing and payload ownership for optional communication.
//! Implements SPEC-RADIO-004-AGENT-COLLABORATION / TC-CON-RADIO-004.
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use std::fmt;

pub mod communication;
pub mod payload;

pub const MAX_PROJECTS: usize = 64;
pub const AGENT_ROOT: &str = "/opt/spacesuit/collaboration";
pub const RECEIPT_ROOT: &str = "/run/spacesuit/radio/inbox";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Error {
    Unavailable,
    Disabled,
    Authority,
    Stale,
    Invalid,
    Limit,
    Expired,
    Conflict,
    Storage,
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "collaboration {self:?}")
    }
}
impl std::error::Error for Error {}

pub fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_:.".contains(&b))
}
pub fn nonce(value: &str) -> bool {
    value.len() == 32
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
pub fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
/// Payload ownership hashes use the established serde field order.
pub fn canonical<T: Serialize>(value: &T) -> Result<Vec<u8>, Error> {
    serde_json::to_vec(value).map_err(|_| Error::Invalid)
}
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Configuration {
    pub enabled: bool,
    pub instructions: String,
}
impl Configuration {
    pub fn validate(&self) -> Result<(), Error> {
        if self.instructions.len() > communication::MAX_TEXT || self.instructions.contains('\0') {
            Err(Error::Limit)
        } else {
            Ok(())
        }
    }
}
