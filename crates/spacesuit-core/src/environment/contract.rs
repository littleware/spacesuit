use std::{fmt, str::FromStr};

use serde::{Deserialize, Deserializer, Serialize, de::Error as _};

use super::EnvironmentError;

pub const DEFAULT_ENVIRONMENT_INSTANCE: &str = "default";

/// A user-selected, stable instance within one project. This is deliberately
/// separate from the derived environment ID: the former is convenient input,
/// while the latter is the globally unambiguous resource identity.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(transparent)]
pub struct EnvironmentInstanceId(String);

impl EnvironmentInstanceId {
    pub fn new(value: impl Into<String>) -> Result<Self, EnvironmentError> {
        let value = value.into();
        let mut bytes = value.bytes();
        let valid = value.len() <= 64
            && bytes
                .next()
                .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
            && bytes.all(|byte| {
                byte.is_ascii_lowercase()
                    || byte.is_ascii_digit()
                    || matches!(byte, b'.' | b'_' | b'-')
            });
        if !valid {
            return Err(EnvironmentError::resource(
                "/environment/instance",
                "environment instance must be a lowercase portable identifier of at most 64 bytes",
            ));
        }
        Ok(Self(value))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    #[must_use]
    pub fn is_default(&self) -> bool {
        self.0 == DEFAULT_ENVIRONMENT_INSTANCE
    }
}

impl Default for EnvironmentInstanceId {
    fn default() -> Self {
        Self(DEFAULT_ENVIRONMENT_INSTANCE.to_owned())
    }
}

impl fmt::Display for EnvironmentInstanceId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl FromStr for EnvironmentInstanceId {
    type Err = EnvironmentError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::new(value)
    }
}

impl<'de> Deserialize<'de> for EnvironmentInstanceId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::new(value).map_err(D::Error::custom)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub enum Platform {
    #[serde(rename = "linux/amd64")]
    LinuxAmd64,
    #[serde(rename = "linux/arm64")]
    LinuxArm64,
}

impl Platform {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LinuxAmd64 => "linux/amd64",
            Self::LinuxArm64 => "linux/arm64",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResourceLimits {
    pub cpu_milli: u64,
    pub memory_bytes: u64,
    pub process_limit: u64,
    pub storage_bytes: u64,
}

#[cfg(test)]
mod tests {
    use super::EnvironmentInstanceId;

    #[test]
    fn default_environment_instance_has_the_literal_user_facing_name() {
        assert_eq!(EnvironmentInstanceId::default().as_str(), "default");
    }

    #[test]
    fn environment_instance_deserialization_enforces_the_portable_identifier_contract() {
        assert_eq!(
            serde_json::from_str::<EnvironmentInstanceId>(r#""review-2""#)
                .unwrap()
                .as_str(),
            "review-2"
        );
        assert!(serde_json::from_str::<EnvironmentInstanceId>(r#""../review""#).is_err());
        assert!(serde_json::from_str::<EnvironmentInstanceId>(r#""Review-2""#).is_err());
    }
}
