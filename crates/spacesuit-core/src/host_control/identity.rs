use std::fmt;

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use super::HostControlError;

/// A closed host-control identifier matching the public `Id` contract.
#[derive(Clone, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(transparent)]
pub struct Id(String);

impl Id {
    pub fn new(value: impl Into<String>) -> Result<Self, HostControlError> {
        let value = value.into();
        let mut bytes = value.bytes();
        let first = bytes.next();
        let valid_first = first.is_some_and(|byte| byte.is_ascii_alphanumeric());
        let valid_rest = bytes
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b':' | b'-'));
        if value.len() > 128 || !valid_first || !valid_rest {
            return Err(HostControlError::invalid(
                "identifier does not match the host-control Id contract",
            ));
        }
        Ok(Self(value))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Id {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

pub(crate) fn derived_project_id(kind: &str, identity: &str) -> Id {
    let mut hasher = Sha256::new();
    hasher.update(kind.as_bytes());
    hasher.update([0]);
    hasher.update(identity.as_bytes());
    let digest = hasher.finalize();
    let mut value = String::from("p-");
    for byte in digest.iter().take(12) {
        use fmt::Write as _;
        write!(&mut value, "{byte:02x}").expect("writing to String cannot fail");
    }
    Id(value)
}

#[cfg(test)]
mod tests {
    use super::{Id, derived_project_id};

    #[test]
    fn id_rejects_sentinels_and_untyped_text() {
        assert!(Id::new("").is_err());
        assert!(Id::new("-sentinel").is_err());
        assert!(Id::new("contains space").is_err());
        assert!(Id::new("valid.id:1").is_ok());
    }

    #[test]
    fn project_ids_are_stable_and_kind_separated() {
        let remote = derived_project_id("git", "https://example.test/owner/repo.git");
        let local = derived_project_id("local", "https://example.test/owner/repo.git");
        assert_eq!(remote.as_str(), "p-7cc0f94c1a1cf02bbc98c372");
        assert_ne!(remote, local);
    }
}
