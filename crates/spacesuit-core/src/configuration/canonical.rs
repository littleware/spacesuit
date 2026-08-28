use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest as _, Sha256};

use super::ConfigurationError;

/// A lower-case SHA-256 identifier safe for public plans and diagnostics.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(transparent)]
pub struct Digest(String);

impl Digest {
    #[must_use]
    pub fn of_bytes(bytes: &[u8]) -> Self {
        Self::from_sha256(Sha256::digest(bytes))
    }

    fn from_sha256(bytes: impl IntoIterator<Item = u8>) -> Self {
        let mut encoded = String::with_capacity(71);
        encoded.push_str("sha256:");
        for byte in bytes {
            use fmt::Write as _;
            write!(&mut encoded, "{byte:02x}").expect("writing to String cannot fail");
        }
        Self(encoded)
    }

    #[must_use]
    pub fn of_text(value: &str) -> Self {
        Self::of_bytes(value.as_bytes())
    }

    pub fn of_json(value: &Value) -> Result<Self, ConfigurationError> {
        Ok(Self::of_bytes(&canonical_json_bytes(value)?))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Digest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl TryFrom<String> for Digest {
    type Error = String;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        let valid = value.len() == 71
            && value.starts_with("sha256:")
            && value[7..]
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
        if valid {
            Ok(Self(value))
        } else {
            Err("digest must be sha256 followed by 64 lower-case hex digits".to_owned())
        }
    }
}

impl<'de> Deserialize<'de> for Digest {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::try_from(value).map_err(serde::de::Error::custom)
    }
}

/// Serialize JSON with recursively sorted object keys and no insignificant whitespace.
pub fn canonical_json_bytes(value: &Value) -> Result<Vec<u8>, ConfigurationError> {
    serde_json::to_vec(&canonicalize(value))
        .map_err(|_| ConfigurationError::schema("/", "canonical JSON serialization failed"))
}

fn canonicalize(value: &Value) -> Value {
    match value {
        Value::Array(values) => Value::Array(values.iter().map(canonicalize).collect()),
        Value::Object(values) => {
            let mut names: Vec<_> = values.keys().collect();
            names.sort_unstable();
            let mut result = Map::new();
            for name in names {
                result.insert(name.clone(), canonicalize(&values[name]));
            }
            Value::Object(result)
        }
        _ => value.clone(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Digest, canonical_json_bytes};

    #[test]
    fn canonicalization_is_order_independent() {
        let left = json!({"z": 1, "a": {"y": 2, "b": 3}});
        let right = json!({"a": {"b": 3, "y": 2}, "z": 1});
        assert_eq!(canonical_json_bytes(&left), canonical_json_bytes(&right));
        assert_eq!(Digest::of_json(&left), Digest::of_json(&right));
    }
}
