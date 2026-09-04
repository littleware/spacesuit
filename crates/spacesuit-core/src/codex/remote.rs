use std::{
    fmt,
    time::{SystemTime, UNIX_EPOCH},
};

use serde_json::Value;
use zeroize::Zeroize;

use super::{CodexError, CodexErrorCode};

/// A short-lived credential. Explicit access is required to display it to its owner.
pub struct RemotePairing {
    manual_code: String,
    environment_id: String,
    expires_at: i64,
}

#[derive(Debug, Eq, PartialEq)]
pub struct RemoteStatus {
    state: &'static str,
    environment_id: Option<String>,
}

impl RemoteStatus {
    pub fn from_response(response: &Value) -> Result<Self, CodexError> {
        let invalid = || {
            CodexError::new(
                CodexErrorCode::Incompatible,
                false,
                "Codex returned an invalid Remote status",
            )
        };
        let state = match response.get("status").and_then(Value::as_str) {
            Some("disabled") => "disabled",
            Some("connecting") => "connecting",
            Some("connected") => "connected",
            Some("errored") => "errored",
            _ => return Err(invalid()),
        };
        let environment_id = match response.get("environmentId") {
            Some(Value::Null) => None,
            Some(Value::String(value))
                if !value.is_empty()
                    && value.len() <= 256
                    && value
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.')) =>
            {
                Some(value.clone())
            }
            _ => return Err(invalid()),
        };
        Ok(Self {
            state,
            environment_id,
        })
    }

    #[must_use]
    pub const fn state(&self) -> &'static str {
        self.state
    }

    #[must_use]
    pub fn environment_id(&self) -> Option<&str> {
        self.environment_id.as_deref()
    }
}

impl RemotePairing {
    pub fn from_response(response: &Value) -> Result<Self, CodexError> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| invalid_pairing())?
            .as_secs();
        Self::parse(response, i64::try_from(now).map_err(|_| invalid_pairing())?)
    }

    fn parse(response: &Value, now: i64) -> Result<Self, CodexError> {
        let code = response
            .get("manualPairingCode")
            .and_then(Value::as_str)
            .filter(|value| {
                !value.is_empty()
                    && value.len() <= 256
                    && value
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
            })
            .ok_or_else(invalid_pairing)?;
        let environment_id = response
            .get("environmentId")
            .and_then(Value::as_str)
            .filter(|value| {
                !value.is_empty()
                    && value.len() <= 256
                    && value.bytes().all(|byte| {
                        byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.')
                    })
            })
            .ok_or_else(invalid_pairing)?;
        let expires_at = response
            .get("expiresAt")
            .and_then(Value::as_i64)
            .filter(|expiry| *expiry > now)
            .ok_or_else(invalid_pairing)?;
        Ok(Self {
            manual_code: code.to_owned(),
            environment_id: environment_id.to_owned(),
            expires_at,
        })
    }

    #[must_use]
    pub fn manual_code(&self) -> &str {
        &self.manual_code
    }

    #[must_use]
    pub fn environment_id(&self) -> &str {
        &self.environment_id
    }

    #[must_use]
    pub const fn expires_at(&self) -> i64 {
        self.expires_at
    }
}

impl fmt::Debug for RemotePairing {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RemotePairing")
            .field("manual_code", &"[REDACTED]")
            .field("environment_id", &self.environment_id)
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

impl Drop for RemotePairing {
    fn drop(&mut self) {
        self.manual_code.zeroize();
    }
}

fn invalid_pairing() -> CodexError {
    CodexError::new(
        CodexErrorCode::Incompatible,
        false,
        "Codex returned an invalid or expired Remote pairing credential",
    )
}

/// Preserve actionable failure categories without exposing upstream response bodies.
#[must_use]
pub fn remote_control_error(error: &Value) -> CodexError {
    let message = error
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let description = if message.contains("Multi-factor authentication required") {
        "OpenAI requires multi-factor authentication for Remote; complete an MFA-backed ChatGPT sign-in for the container, even if MFA is already enabled on the account"
    } else if message.contains("requires ChatGPT authentication") || message.contains("HTTP 401") {
        "Codex Remote requires a valid ChatGPT sign-in in the container"
    } else if message.contains("HTTP 403") {
        "OpenAI denied Remote enrollment or pairing (HTTP 403); check account access and authentication"
    } else if error.get("code").and_then(Value::as_i64) == Some(-32601) {
        "the running Codex app-server does not support this Remote operation"
    } else {
        "Codex rejected Remote Control; check the app-server version, ChatGPT sign-in, and permitted outbound access"
    };
    CodexError::new(CodexErrorCode::Incompatible, false, description)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn pairing_is_validated_and_not_exposed_in_diagnostics() {
        let response =
            json!({"manualPairingCode":"AB12-CD34", "environmentId":"env_test", "expiresAt":120});
        let pairing = RemotePairing::parse(&response, 100).unwrap();
        assert_eq!(pairing.manual_code(), "AB12-CD34");
        assert!(!format!("{pairing:?}").contains(pairing.manual_code()));
        for code in ["", "AB\nCD", "<credential>"] {
            let mut invalid = response.clone();
            invalid["manualPairingCode"] = code.into();
            let error = RemotePairing::parse(&invalid, 100).unwrap_err();
            assert_eq!(error.code, CodexErrorCode::Incompatible);
            assert!(!error.to_string().contains("AB12-CD34"));
        }
        assert!(RemotePairing::parse(&response, 120).is_err());
        assert!(RemotePairing::parse(&json!({}), 100).is_err());
    }

    #[test]
    fn remote_rejections_keep_actionable_reasons_without_raw_bodies() {
        let error = remote_control_error(
            &json!({"code":-32600,"message":"HTTP 403 body: Multi-factor authentication required token=private-value"}),
        );
        assert!(error.message().contains("multi-factor authentication"));
        assert!(!error.to_string().contains("private-value"));
        let unknown = remote_control_error(&json!({"message":"private-value"}));
        assert!(!unknown.to_string().contains("private-value"));
    }

    #[test]
    fn remote_status_requires_a_known_state_and_safe_environment_id() {
        let disabled =
            RemoteStatus::from_response(&json!({"status":"disabled", "environmentId":null}))
                .unwrap();
        assert_eq!(disabled.state(), "disabled");
        assert_eq!(disabled.environment_id(), None);
        let connected =
            RemoteStatus::from_response(&json!({"status":"connected", "environmentId":"env_test"}))
                .unwrap();
        assert_eq!(connected.environment_id(), Some("env_test"));
        assert!(
            RemoteStatus::from_response(
                &json!({"status":"connected", "environmentId":"bad\nvalue"})
            )
            .is_err()
        );
        assert!(
            RemoteStatus::from_response(&json!({"status":"unknown", "environmentId":null}))
                .is_err()
        );
    }
}
