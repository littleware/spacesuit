//! Transient, client-neutral Remote setup on one existing official app-server.
//! The caller owns transport correlation and private delivery, never credentials.

use std::{
    fmt,
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use zeroize::Zeroizing;

use super::{CodexError, CodexErrorCode, RemotePairing, RemoteStatus, remote_control_error};

const RPC_TIMEOUT: Duration = Duration::from_secs(30);
const LOGIN_TIMEOUT: Duration = Duration::from_secs(10 * 60);
const DEVICE_URL: &str = "https://auth.openai.com/codex/device";

pub struct RemoteSignIn {
    user_code: Zeroizing<String>,
}

impl RemoteSignIn {
    #[must_use]
    pub const fn verification_url(&self) -> &'static str {
        DEVICE_URL
    }

    #[must_use]
    pub fn user_code(&self) -> &str {
        &self.user_code
    }
}

impl fmt::Debug for RemoteSignIn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RemoteSignIn([REDACTED])")
    }
}

/// Requests remain on the existing private app-server transport. In particular,
/// a cancellation request contains a private login ID and must not be logged.
pub struct RemoteSetupRequest {
    pub method: &'static str,
    pub params: Value,
}

impl fmt::Debug for RemoteSetupRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RemoteSetupRequest")
            .field("method", &self.method)
            .finish_non_exhaustive()
    }
}

#[derive(Debug)]
pub enum RemoteSetupUpdate {
    SignIn(RemoteSignIn),
    Pairing(RemotePairing),
    AlreadyPaired,
}

#[derive(Debug)]
pub enum RemoteSetupStep {
    Request(RemoteSetupRequest),
    Update(RemoteSetupUpdate),
    Waiting,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Stage {
    Account,
    Enable,
    Status,
    Clients,
    Pair,
    Login,
    WaitLogin,
    Done,
}

/// No persisted progress: disconnects require a fresh explicit owner request.
pub struct RemoteSetup {
    stage: Stage,
    deadline: Instant,
    new_device: bool,
    login_attempted: bool,
    login_id: Option<Zeroizing<String>>,
    environment_id: Option<String>,
}

impl RemoteSetup {
    #[must_use]
    pub fn start(new_device: bool, now: Instant) -> (Self, RemoteSetupRequest) {
        (
            Self {
                stage: Stage::Account,
                deadline: now + RPC_TIMEOUT,
                new_device,
                login_attempted: false,
                login_id: None,
                environment_id: None,
            },
            request("account/read", json!({"refreshToken":false})),
        )
    }

    #[must_use]
    pub const fn deadline(&self) -> Instant {
        self.deadline
    }

    #[must_use]
    pub fn pending(&self) -> bool {
        self.stage != Stage::Done
    }

    #[must_use]
    pub fn waiting_for_login(&self) -> bool {
        self.stage == Stage::WaitLogin
    }

    pub fn check_deadline(&self, now: Instant) -> Result<(), CodexError> {
        if self.pending() && now >= self.deadline {
            Err(setup_error(if self.waiting_for_login() {
                "Codex sign-in timed out. Request Remote setup again; your workspace and tasks are preserved"
            } else {
                "Remote setup timed out. Request Remote setup again; your workspace and tasks are preserved"
            }))
        } else {
            Ok(())
        }
    }

    /// Consume only the response to the caller's exact outstanding request.
    pub fn response(&mut self, frame: &Value, now: Instant) -> Result<RemoteSetupStep, CodexError> {
        let result = self.advance_response(frame, now);
        if result.is_err() {
            self.stage = Stage::Done;
        }
        result
    }

    fn advance_response(
        &mut self,
        frame: &Value,
        now: Instant,
    ) -> Result<RemoteSetupStep, CodexError> {
        self.check_deadline(now)?;
        if matches!(self.stage, Stage::WaitLogin | Stage::Done) {
            return Err(setup_error("Remote setup received an unexpected response"));
        }
        if frame.get("method").is_some()
            || frame.get("params").is_some()
            || frame
                .get("jsonrpc")
                .is_some_and(|value| value.as_str() != Some("2.0"))
            || frame.get("result").is_some() == frame.get("error").is_some()
        {
            return Err(setup_error(
                "Codex returned an invalid Remote setup response",
            ));
        }
        if let Some(error) = frame.get("error") {
            if error.get("code").and_then(Value::as_i64).is_none()
                || error.get("message").and_then(Value::as_str).is_none()
            {
                return Err(setup_error("Codex returned an invalid Remote setup error"));
            }
            if self.stage != Stage::Login && authentication_required(error) && !self.login_attempted
            {
                return Ok(self.login(now));
            }
            return Err(if self.stage == Stage::Login {
                setup_error(
                    "Codex device sign-in could not start. Check device-code login in your ChatGPT security or workspace settings, the Codex version, and permitted outbound access; then request Remote setup again",
                )
            } else {
                remote_control_error(error)
            });
        }
        let result = frame
            .get("result")
            .filter(|value| value.is_object())
            .ok_or_else(|| setup_error("Codex returned an invalid Remote setup response"))?;
        match self.stage {
            Stage::Account => match result.get("account") {
                Some(Value::Null) => Ok(self.login(now)),
                Some(account) => match account.get("type").and_then(Value::as_str) {
                    Some("chatgpt") => {
                        Ok(self.next(Stage::Enable, now, "remoteControl/enable", json!({})))
                    }
                    Some("apiKey") => Ok(self.login(now)),
                    _ => Err(setup_error(
                        "Codex returned an unsupported account type for Remote setup",
                    )),
                },
                None => Err(setup_error("Codex returned an invalid account response")),
            },
            Stage::Enable => {
                Ok(self.next(Stage::Status, now, "remoteControl/status/read", json!({})))
            }
            Stage::Status => {
                let status = RemoteStatus::from_response(result)?;
                let environment_id = status.environment_id().filter(|_| matches!(status.state(), "connected" | "connecting"))
                    .ok_or_else(|| setup_error("Codex Remote enrollment is not ready. Check Remote status and outbound access, then request setup again"))?;
                self.environment_id = Some(environment_id.to_owned());
                if self.new_device {
                    Ok(self.pair(now))
                } else {
                    Ok(self.next(
                        Stage::Clients,
                        now,
                        "remoteControl/client/list",
                        json!({"environmentId":environment_id,"limit":1}),
                    ))
                }
            }
            Stage::Clients => {
                let clients = result
                    .get("data")
                    .and_then(Value::as_array)
                    .filter(|data| {
                        data.len() <= 1
                            && data.iter().all(|client| {
                                client
                                    .get("clientId")
                                    .and_then(Value::as_str)
                                    .is_some_and(|id| {
                                        !id.is_empty()
                                            && id.len() <= 4096
                                            && !id.chars().any(char::is_control)
                                    })
                            })
                    })
                    .ok_or_else(|| setup_error("Codex returned an invalid paired-device list"))?;
                if clients.is_empty() {
                    Ok(self.pair(now))
                } else {
                    self.stage = Stage::Done;
                    Ok(RemoteSetupStep::Update(RemoteSetupUpdate::AlreadyPaired))
                }
            }
            Stage::Pair => {
                let pairing = RemotePairing::from_response(result)?;
                if self.environment_id.as_deref() != Some(pairing.environment_id()) {
                    return Err(setup_error(
                        "Codex returned a pairing code for a different Remote environment",
                    ));
                }
                self.stage = Stage::Done;
                Ok(RemoteSetupStep::Update(RemoteSetupUpdate::Pairing(pairing)))
            }
            Stage::Login => {
                if result.get("type").and_then(Value::as_str) != Some("chatgptDeviceCode") {
                    return Err(setup_error(
                        "Codex did not return the requested device sign-in flow",
                    ));
                }
                let login_id = safe_code(result.get("loginId"), 128).ok_or_else(|| {
                    setup_error("Codex returned an invalid device sign-in identity")
                })?;
                // Retain this validated ID even if the following display fields
                // are invalid, so the caller can cancel this particular login.
                self.login_id = Some(Zeroizing::new(login_id.to_owned()));
                let user_code = safe_code(result.get("userCode"), 64)
                    .filter(|_| {
                        result.get("verificationUrl").and_then(Value::as_str) == Some(DEVICE_URL)
                    })
                    .ok_or_else(|| {
                        setup_error("Codex returned an invalid device sign-in URL or code")
                    })?;
                self.stage = Stage::WaitLogin;
                self.deadline = now + LOGIN_TIMEOUT;
                Ok(RemoteSetupStep::Update(RemoteSetupUpdate::SignIn(
                    RemoteSignIn {
                        user_code: Zeroizing::new(user_code.to_owned()),
                    },
                )))
            }
            Stage::WaitLogin | Stage::Done => unreachable!(),
        }
    }

    /// An account update or another client's login cannot complete our ceremony.
    pub fn notification(
        &mut self,
        frame: &Value,
        now: Instant,
    ) -> Result<RemoteSetupStep, CodexError> {
        self.check_deadline(now)?;
        if !self.waiting_for_login()
            || frame.get("id").is_some()
            || frame.get("method").and_then(Value::as_str) != Some("account/login/completed")
            || frame.pointer("/params/loginId").and_then(Value::as_str)
                != self.login_id.as_deref().map(String::as_str)
        {
            return Ok(RemoteSetupStep::Waiting);
        }
        if frame.get("result").is_some()
            || frame.get("error").is_some()
            || frame
                .get("jsonrpc")
                .is_some_and(|value| value.as_str() != Some("2.0"))
        {
            self.stage = Stage::Done;
            return Err(setup_error("Codex returned an invalid sign-in completion"));
        }
        self.login_id = None;
        if frame.pointer("/params/success").and_then(Value::as_bool) != Some(true) {
            self.stage = Stage::Done;
            return Err(setup_error(
                "Codex sign-in failed or expired. Request Remote setup again; your workspace and tasks are preserved",
            ));
        }
        Ok(self.next(Stage::Enable, now, "remoteControl/enable", json!({})))
    }

    /// Best effort only, over a still-usable wire; never cancel an unknown login.
    pub fn cancel(&mut self) -> Option<RemoteSetupRequest> {
        self.stage = Stage::Done;
        self.login_id
            .take()
            .map(|id| request("account/login/cancel", json!({"loginId":id.as_str()})))
    }

    fn next(
        &mut self,
        stage: Stage,
        now: Instant,
        method: &'static str,
        params: Value,
    ) -> RemoteSetupStep {
        self.stage = stage;
        self.deadline = now + RPC_TIMEOUT;
        RemoteSetupStep::Request(request(method, params))
    }

    fn login(&mut self, now: Instant) -> RemoteSetupStep {
        self.login_attempted = true;
        self.next(
            Stage::Login,
            now,
            "account/login/start",
            json!({"type":"chatgptDeviceCode"}),
        )
    }

    fn pair(&mut self, now: Instant) -> RemoteSetupStep {
        self.next(
            Stage::Pair,
            now,
            "remoteControl/pairing/start",
            json!({"manualCode":true}),
        )
    }
}

fn request(method: &'static str, params: Value) -> RemoteSetupRequest {
    RemoteSetupRequest { method, params }
}

fn setup_error(message: &'static str) -> CodexError {
    CodexError::new(CodexErrorCode::Incompatible, false, message)
}

fn safe_code(value: Option<&Value>, limit: usize) -> Option<&str> {
    value.and_then(Value::as_str).filter(|value| {
        !value.is_empty()
            && value.len() <= limit
            && value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    })
}

fn authentication_required(error: &Value) -> bool {
    let message = error
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default();
    message.contains("Multi-factor authentication required")
        || message.contains("requires ChatGPT authentication")
        || message.contains("HTTP 401")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response(setup: &mut RemoteSetup, value: Value) -> RemoteSetupStep {
        setup
            .response(&json!({"result":value}), Instant::now())
            .unwrap()
    }

    fn expect_request(step: RemoteSetupStep, method: &str) -> Value {
        let RemoteSetupStep::Request(request) = step else {
            panic!("expected request")
        };
        assert_eq!(request.method, method);
        request.params
    }

    fn enroll(setup: &mut RemoteSetup) -> RemoteSetupStep {
        expect_request(
            response(setup, json!({"account":{"type":"chatgpt"}})),
            "remoteControl/enable",
        );
        expect_request(response(setup, json!({})), "remoteControl/status/read");
        response(
            setup,
            json!({"status":"connected","environmentId":"remote_env"}),
        )
    }

    fn device_response() -> Value {
        json!({"type":"chatgptDeviceCode","loginId":"private-login","verificationUrl":DEVICE_URL,"userCode":"PRIVATE-CODE"})
    }

    fn login_completion(id: &str, success: bool) -> Value {
        json!({"method":"account/login/completed","params":{"loginId":id,"success":success,"error":"private-upstream-text"}})
    }

    #[test]
    fn setup_reuses_paired_environment_and_requires_explicit_additional_device() {
        // TC-CON-RADIO-001: connection status alone is not a paired-device grant.
        let (mut setup, first) = RemoteSetup::start(false, Instant::now());
        assert_eq!(first.method, "account/read");
        assert_eq!(
            expect_request(enroll(&mut setup), "remoteControl/client/list"),
            json!({"environmentId":"remote_env","limit":1})
        );
        assert!(matches!(
            response(&mut setup, json!({"data":[{"clientId":"device"}]})),
            RemoteSetupStep::Update(RemoteSetupUpdate::AlreadyPaired)
        ));
        assert!(!setup.pending());

        let (mut setup, _) = RemoteSetup::start(true, Instant::now());
        expect_request(enroll(&mut setup), "remoteControl/pairing/start");
        let expiry = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs()
            + 60;
        let RemoteSetupStep::Update(RemoteSetupUpdate::Pairing(pairing)) = response(
            &mut setup,
            json!({"manualPairingCode":"PAIR-CODE","environmentId":"remote_env","expiresAt":expiry}),
        ) else {
            panic!("expected code")
        };
        assert_eq!(pairing.manual_code(), "PAIR-CODE");
        assert!(!setup.pending());
    }

    #[test]
    fn missing_auth_waits_for_exact_login_completion_before_pairing() {
        let (mut setup, _) = RemoteSetup::start(false, Instant::now());
        assert_eq!(
            expect_request(
                response(&mut setup, json!({"account":null})),
                "account/login/start"
            ),
            json!({"type":"chatgptDeviceCode"})
        );
        let RemoteSetupStep::Update(RemoteSetupUpdate::SignIn(login)) =
            response(&mut setup, device_response())
        else {
            panic!("expected login")
        };
        assert_eq!(login.user_code(), "PRIVATE-CODE");
        assert!(!format!("{login:?}").contains(login.user_code()));
        for frame in [
            login_completion("other-login", true),
            json!({"method":"account/updated","params":{"authMode":"chatgpt"}}),
        ] {
            assert!(matches!(
                setup.notification(&frame, Instant::now()).unwrap(),
                RemoteSetupStep::Waiting
            ));
            assert!(setup.waiting_for_login());
        }
        expect_request(
            setup
                .notification(&login_completion("private-login", true), Instant::now())
                .unwrap(),
            "remoteControl/enable",
        );
        expect_request(response(&mut setup, json!({})), "remoteControl/status/read");
        expect_request(
            response(
                &mut setup,
                json!({"status":"connected","environmentId":"remote_env"}),
            ),
            "remoteControl/client/list",
        );
        expect_request(
            response(&mut setup, json!({"data":[]})),
            "remoteControl/pairing/start",
        );
        assert!(setup.cancel().is_none());
    }

    #[test]
    fn mfa_recovery_starts_one_login_and_never_loops_or_exposes_raw_errors() {
        let (mut setup, _) = RemoteSetup::start(false, Instant::now());
        response(&mut setup, json!({"account":{"type":"chatgpt"}}));
        let error = json!({"error":{"code":-32000,"message":"HTTP 403: Multi-factor authentication required private-value"}});
        expect_request(
            setup.response(&error, Instant::now()).unwrap(),
            "account/login/start",
        );
        response(&mut setup, device_response());
        setup
            .notification(&login_completion("private-login", true), Instant::now())
            .unwrap();
        let failure = setup.response(&error, Instant::now()).unwrap_err();
        assert!(failure.message().contains("multi-factor"));
        assert!(!failure.to_string().contains("private-value"));
        assert!(!setup.pending());
    }

    #[test]
    fn unsafe_sign_in_fields_fail_closed_and_cancel_only_known_login() {
        for (field, bad) in [
            (
                "verificationUrl",
                "https://auth.openai.com.evil/codex/device",
            ),
            ("verificationUrl", "http://auth.openai.com/codex/device"),
            ("userCode", "code\nsecret"),
            ("loginId", ""),
        ] {
            let (mut setup, _) = RemoteSetup::start(false, Instant::now());
            response(&mut setup, json!({"account":null}));
            let mut result = device_response();
            result[field] = bad.into();
            assert!(
                setup
                    .response(&json!({"result":result}), Instant::now())
                    .is_err()
            );
            let cancel = setup.cancel();
            assert_eq!(cancel.is_some(), field != "loginId");
            if let Some(cancel) = cancel {
                assert_eq!(cancel.method, "account/login/cancel");
                assert!(!format!("{cancel:?}").contains("private-login"));
                assert_eq!(cancel.params, json!({"loginId":"private-login"}));
            }
            assert!(setup.cancel().is_none());
        }
    }

    #[test]
    fn login_failure_and_deadlines_preserve_sanitized_recovery() {
        let start = Instant::now();
        let (mut setup, _) = RemoteSetup::start(false, start);
        assert!(setup.check_deadline(start + RPC_TIMEOUT).is_err());
        assert!(setup.cancel().is_none());
        let (mut setup, _) = RemoteSetup::start(false, start);
        response(&mut setup, json!({"account":null}));
        response(&mut setup, device_response());
        assert!(setup.check_deadline(start + RPC_TIMEOUT).is_ok());
        assert!(setup.check_deadline(setup.deadline()).is_err());
        let failure = setup
            .notification(&login_completion("private-login", false), Instant::now())
            .unwrap_err();
        assert!(!failure.to_string().contains("private-upstream-text"));
        assert!(setup.cancel().is_none());
    }

    #[test]
    fn unsupported_login_and_unknown_rejections_never_trigger_fallbacks() {
        for (account, message) in [
            (None, "unsupported -32601 private"),
            (Some("chatgpt"), "HTTP 403 denied private"),
        ] {
            let (mut setup, _) = RemoteSetup::start(false, Instant::now());
            response(
                &mut setup,
                json!({"account":account.map(|kind| json!({"type":kind}))}),
            );
            let error = setup
                .response(
                    &json!({"error":{"code":-32601,"message":message}}),
                    Instant::now(),
                )
                .unwrap_err();
            assert!(!error.to_string().contains("private"));
            assert!(!setup.pending());
        }
    }

    #[test]
    fn ambiguous_responses_cannot_start_a_login() {
        for frame in [
            json!({"result":{"account":null},"error":{"code":-32000,"message":"HTTP 401"}}),
            json!({"result":{"account":null},"method":"account/read"}),
            json!({"result":{"account":null},"jsonrpc":"invalid"}),
            json!({"error":{"message":"HTTP 401"}}),
            json!({"error":null}),
        ] {
            let (mut setup, _) = RemoteSetup::start(false, Instant::now());
            assert!(setup.response(&frame, Instant::now()).is_err());
            assert!(!setup.login_attempted);
            assert!(setup.cancel().is_none());
        }
    }

    #[test]
    fn malformed_status_clients_and_crossed_pairing_do_not_succeed() {
        for clients in [
            json!({}),
            json!({"data":[{}]}),
            json!({"data":[{},{}]}),
            json!({"data":["private"]}),
        ] {
            let (mut setup, _) = RemoteSetup::start(false, Instant::now());
            enroll(&mut setup);
            assert!(
                setup
                    .response(&json!({"result":clients}), Instant::now())
                    .is_err()
            );
        }
        let (mut setup, _) = RemoteSetup::start(true, Instant::now());
        enroll(&mut setup);
        assert!(setup.response(&json!({"result":{"manualPairingCode":"CODE","environmentId":"other","expiresAt":i64::MAX}}), Instant::now()).is_err());
    }
}
