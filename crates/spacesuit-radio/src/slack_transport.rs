use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    fs::{self, OpenOptions},
    io::{Read, Seek, Write},
    net::TcpStream,
    time::Duration,
};

use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use spacesuit_core::configuration::Digest;
use tungstenite::{Message, WebSocket, client::IntoClientRequest, stream::MaybeTlsStream};
#[cfg(any(target_os = "windows", target_os = "macos"))]
use zeroize::Zeroize;
use zeroize::Zeroizing;

use crate::{
    APP_TOKEN_SCOPES, AcquiredAttachment, ActionSource, ApprovalDecision, AttachmentAcquisition,
    AttachmentDestination, BOT_TOKEN_SCOPES, BoundedText, InboundAction, MediaClass,
    NotificationHint, OpaqueRef, OutboundPresentation, ProviderAttachmentIntent,
    ProviderAttachmentMetadata, ProviderConversation, ProviderHistoryItem, ProviderInboundEnvelope,
    ProviderOutboundEnvelope, ProviderReconciliation, ProviderWatermark, RadioBinding, RadioError,
    RadioErrorCode, RadioId, RadioPairingCandidate, RadioTimestamp, RemotePrincipal,
    ResultArtifactSource, SlackEventKind, escape_slack_text, parse_slack_attachment_text,
    parse_slack_message, validate_slack_scopes,
};

const SLACK_API_ROOT: &str = "https://slack.com/api";
const MAX_SLACK_FRAME_BYTES: usize = 1024 * 1024;
const MAX_SLACK_MESSAGE_CHARACTERS: usize = 39_000;
const MAX_SLACK_BLOCK_TEXT_CHARACTERS: usize = 3_000;
const MAX_SLACK_RETRY_AFTER_SECONDS: u64 = 3_600;
const SOCKET_POLL_INTERVAL: Duration = Duration::from_millis(250);
const SLACK_HISTORY_PAGE_LIMIT: usize = 200;
const MAX_SLACK_HISTORY_PAGES: usize = 5;
const APPROVE_ACTION_ID: &str = "spacesuit_radio_approve";
const DENY_ACTION_ID: &str = "spacesuit_radio_deny";
const QUESTION_ACTION_ID: &str = "spacesuit_radio_questions";
const STEER_ACTION_ID: &str = "spacesuit_radio_steer";
const INTERRUPT_ACTION_ID: &str = "spacesuit_radio_interrupt";
const STEER_MODAL_CALLBACK_ID: &str = "spacesuit_radio_steer_modal";
const STEER_INPUT_BLOCK_ID: &str = "spacesuit_radio_steer_input";
const STEER_INPUT_ACTION_ID: &str = "spacesuit_radio_steer_text";
const MAX_STEER_MODAL_CHARACTERS: usize = 3_000;
#[cfg(any(target_os = "windows", target_os = "macos"))]
const APP_TOKEN_SERVICE: &str = "dev.spacesuit.radio-slack-app-token";
#[cfg(any(target_os = "windows", target_os = "macos"))]
const BOT_TOKEN_SERVICE: &str = "dev.spacesuit.radio-slack-bot-token";

pub struct SlackCredentials {
    app_token: Zeroizing<String>,
    bot_token: Zeroizing<String>,
}

impl SlackCredentials {
    pub fn new(app_token: String, bot_token: String) -> Result<Self, RadioError> {
        validate_token(&app_token, "xapp-")?;
        validate_token(&bot_token, "xoxb-")?;
        Ok(Self {
            app_token: Zeroizing::new(app_token),
            bot_token: Zeroizing::new(bot_token),
        })
    }
}

impl fmt::Debug for SlackCredentials {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SlackCredentials")
            .field("app_token", &"[REDACTED]")
            .field("bot_token", &"[REDACTED]")
            .finish()
    }
}

fn validate_token(value: &str, prefix: &str) -> Result<(), RadioError> {
    if !(16..=4096).contains(&value.len())
        || !value.starts_with(prefix)
        || value.chars().any(char::is_whitespace)
    {
        return Err(provider_error(
            RadioErrorCode::ProviderUnauthorized,
            false,
            "Slack credential has an invalid type or shape",
        ));
    }
    Ok(())
}

pub trait SlackCredentialStore {
    fn load(&self) -> Result<Option<SlackCredentials>, RadioError>;
    fn store(&self, credentials: &SlackCredentials) -> Result<(), RadioError>;
    fn delete(&self) -> Result<(), RadioError>;
}

pub struct OsSlackCredentialStore {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    app_entry: keyring_core::Entry,
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    bot_entry: keyring_core::Entry,
}

impl OsSlackCredentialStore {
    pub fn new(app_handle: &RadioId, bot_handle: &RadioId) -> Result<Self, RadioError> {
        if app_handle == bot_handle {
            return Err(provider_error(
                RadioErrorCode::ProviderUnauthorized,
                false,
                "Slack app and bot credential handles must be distinct",
            ));
        }
        #[cfg(target_os = "windows")]
        {
            use keyring_core::api::CredentialStoreApi as _;
            let store = windows_native_keyring_store::Store::new().map_err(|_| {
                provider_error(
                    RadioErrorCode::ProviderUnauthorized,
                    false,
                    "Windows Credential Manager is unavailable",
                )
            })?;
            let app_entry = store
                .build(APP_TOKEN_SERVICE, app_handle.as_str(), None)
                .map_err(|_| credential_store_error())?;
            let bot_entry = store
                .build(BOT_TOKEN_SERVICE, bot_handle.as_str(), None)
                .map_err(|_| credential_store_error())?;
            Ok(Self {
                app_entry,
                bot_entry,
            })
        }
        #[cfg(target_os = "macos")]
        {
            use keyring_core::api::CredentialStoreApi as _;
            let store = apple_native_keyring_store::keychain::Store::new().map_err(|_| {
                provider_error(
                    RadioErrorCode::ProviderUnauthorized,
                    false,
                    "macOS Keychain is unavailable",
                )
            })?;
            let app_entry = store
                .build(APP_TOKEN_SERVICE, app_handle.as_str(), None)
                .map_err(|_| credential_store_error())?;
            let bot_entry = store
                .build(BOT_TOKEN_SERVICE, bot_handle.as_str(), None)
                .map_err(|_| credential_store_error())?;
            Ok(Self {
                app_entry,
                bot_entry,
            })
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            let _ = (app_handle, bot_handle);
            Err(provider_error(
                RadioErrorCode::Unsupported,
                false,
                "native Slack credential storage is unavailable on this host",
            ))
        }
    }
}

impl SlackCredentialStore for OsSlackCredentialStore {
    fn load(&self) -> Result<Option<SlackCredentials>, RadioError> {
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        {
            let mut app = match self.app_entry.get_secret() {
                Ok(value) => value,
                Err(keyring_core::Error::NoEntry) => return Ok(None),
                Err(_) => return Err(credential_store_error()),
            };
            let mut bot = match self.bot_entry.get_secret() {
                Ok(value) => value,
                Err(keyring_core::Error::NoEntry) => {
                    app.zeroize();
                    return Ok(None);
                }
                Err(_) => {
                    app.zeroize();
                    return Err(credential_store_error());
                }
            };
            let app_text = std::str::from_utf8(&app)
                .map(str::to_owned)
                .map_err(|_| credential_store_error());
            let bot_text = std::str::from_utf8(&bot)
                .map(str::to_owned)
                .map_err(|_| credential_store_error());
            app.zeroize();
            bot.zeroize();
            Ok(Some(SlackCredentials::new(app_text?, bot_text?)?))
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            Err(credential_store_error())
        }
    }

    fn store(&self, credentials: &SlackCredentials) -> Result<(), RadioError> {
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        {
            self.app_entry
                .set_secret(credentials.app_token.as_bytes())
                .map_err(|_| credential_store_error())?;
            if self
                .bot_entry
                .set_secret(credentials.bot_token.as_bytes())
                .is_err()
            {
                let _ = self.app_entry.delete_credential();
                return Err(credential_store_error());
            }
            Ok(())
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            let _ = credentials;
            Err(credential_store_error())
        }
    }

    fn delete(&self) -> Result<(), RadioError> {
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        {
            for entry in [&self.app_entry, &self.bot_entry] {
                match entry.delete_credential() {
                    Ok(()) | Err(keyring_core::Error::NoEntry) => {}
                    Err(_) => return Err(credential_store_error()),
                }
            }
            Ok(())
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            Err(credential_store_error())
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SlackAuthIdentity {
    pub team_id: RadioId,
    pub bot_user_id: RadioId,
    pub bot_id: RadioId,
}

pub struct SlackTransport {
    agent: ureq::Agent,
    file_agent: ureq::Agent,
    credentials: SlackCredentials,
}

pub struct SlackConnection {
    transport: SlackTransport,
    socket: SlackSocket,
    identity: SlackAuthIdentity,
    application_id: Option<RadioId>,
}

struct SlackApiResponse {
    value: Value,
    granted_scopes: BTreeSet<String>,
    retry_after_seconds: Option<u64>,
}

pub enum SlackReceive {
    Delivery(Box<ProviderInboundEnvelope>),
    AttachmentIntent(Box<ProviderAttachmentIntent>),
    PermanentlyRejected(RadioId),
    Idle,
    Disconnect,
}

pub enum SlackPairingPoll {
    Candidate(SlackPairingObservation),
    Idle,
    Disconnect,
}

pub struct SlackPairingObservation {
    pub delivery_id: RadioId,
    pub candidate: RadioPairingCandidate,
}

impl SlackTransport {
    #[must_use]
    pub fn new(credentials: SlackCredentials) -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .http_status_as_error(false)
            .build();
        Self {
            agent: config.into(),
            file_agent: ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(120)))
                .max_redirects(0)
                .http_status_as_error(false)
                .build()
                .into(),
            credentials,
        }
    }

    pub fn probe_bot(&self) -> Result<SlackAuthIdentity, RadioError> {
        let response = self.call_bot("auth.test", &json!({}))?;
        ensure_scope_equality(&response.granted_scopes, &BOT_TOKEN_SCOPES)?;
        Ok(SlackAuthIdentity {
            team_id: json_id(&response.value, "/team_id")?,
            bot_user_id: json_id(&response.value, "/user_id")?,
            bot_id: json_id(&response.value, "/bot_id")?,
        })
    }

    pub fn connect_socket(&self) -> Result<SlackSocket, RadioError> {
        let response = self.call_app("apps.connections.open", &json!({}))?;
        ensure_scope_equality(&response.granted_scopes, &APP_TOKEN_SCOPES)?;
        socket_from_open_response(&response.value)
    }

    pub fn connect(self) -> Result<SlackConnection, RadioError> {
        let bot = self.call_bot("auth.test", &json!({}))?;
        let app = self.call_app("apps.connections.open", &json!({}))?;
        validate_slack_scopes(
            app.granted_scopes.iter().map(String::as_str),
            bot.granted_scopes.iter().map(String::as_str),
            std::iter::empty(),
        )?;
        let identity = SlackAuthIdentity {
            team_id: json_id(&bot.value, "/team_id")?,
            bot_user_id: json_id(&bot.value, "/user_id")?,
            bot_id: json_id(&bot.value, "/bot_id")?,
        };
        let socket = socket_from_open_response(&app.value)?;
        Ok(SlackConnection {
            transport: self,
            socket,
            identity,
            application_id: None,
        })
    }

    pub fn post_presentation(
        &self,
        envelope: &ProviderOutboundEnvelope,
        artifacts: &[ResultArtifactSource],
    ) -> Result<RadioId, RadioError> {
        validate_result_artifact_set(envelope, artifacts)?;
        let requests = render_message_requests(envelope)?;
        if !artifacts.is_empty() {
            let request = requests
                .first()
                .filter(|_| requests.len() == 1)
                .ok_or_else(|| malformed_provider("Slack result presentation was not singular"))?;
            let initial_comment = request
                .get("text")
                .and_then(Value::as_str)
                .ok_or_else(|| malformed_provider("Slack result presentation omitted its text"))?;
            let mut files = Vec::with_capacity(artifacts.len());
            for artifact in artifacts {
                let file_id = self.upload_result_artifact(artifact)?;
                files.push(json!({
                    "id": file_id,
                    "title": artifact.descriptor.display_name.as_str(),
                }));
            }
            let provider_message_id = files
                .first()
                .and_then(|file| file.get("id"))
                .and_then(Value::as_str)
                .ok_or_else(|| malformed_provider("Slack result upload has no file identity"))?;
            let provider_message_id = RadioId::new(provider_message_id)?;
            self.call_bot(
                "files.completeUploadExternal",
                &json!({
                    "files": files,
                    "channel_id": envelope.conversation.conversation_id.as_str(),
                    "thread_ts": envelope.conversation.thread_id.as_str(),
                    "initial_comment": initial_comment,
                }),
            )?;
            return Ok(provider_message_id);
        }
        let mut provider_message_id = None;
        for request in requests {
            let response = self.call_bot("chat.postMessage", &request)?;
            let message_id = json_id(&response.value, "/ts")?;
            provider_message_id.get_or_insert(message_id);
        }
        provider_message_id.ok_or_else(|| malformed_provider("Slack posted no presentation"))
    }

    fn open_steer_modal(
        &self,
        trigger_id: &str,
        correlation: &OpaqueRef,
    ) -> Result<(), RadioError> {
        self.call_bot(
            "views.open",
            &render_steer_modal_request(trigger_id, correlation),
        )?;
        Ok(())
    }

    fn upload_result_artifact(
        &self,
        artifact: &ResultArtifactSource,
    ) -> Result<RadioId, RadioError> {
        let file = open_verified_result_artifact(artifact)?;
        let length = artifact.descriptor.byte_length.to_string();
        let upload = self.call_bot_form(
            "files.getUploadURLExternal",
            &[
                ("filename", artifact.descriptor.display_name.as_str()),
                ("length", length.as_str()),
            ],
        )?;
        let upload_url = upload
            .value
            .get("upload_url")
            .and_then(Value::as_str)
            .ok_or_else(|| malformed_provider("Slack omitted its result upload URL"))?;
        validate_slack_file_url(upload_url)?;
        let file_id = json_id(&upload.value, "/file_id")?;
        let response = self
            .file_agent
            .post(upload_url)
            .header("Content-Type", "application/octet-stream")
            .header(
                "Content-Length",
                artifact.descriptor.byte_length.to_string(),
            )
            .send(&file)
            .map_err(map_http_error)?;
        match response.status().as_u16() {
            200 => {}
            429 => {
                return Err(rate_limit_error(
                    "Slack rate-limited result upload",
                    retry_after_seconds(&response)?,
                ));
            }
            _ => {
                return Err(provider_error(
                    RadioErrorCode::ProviderDelivery,
                    true,
                    "Slack result upload failed",
                ));
            }
        }
        Ok(file_id)
    }

    pub fn post_binding_root(&self, channel: &RadioId, text: &str) -> Result<RadioId, RadioError> {
        let response = self.call_bot(
            "chat.postMessage",
            &render_binding_root_request(channel, text)?,
        )?;
        json_id(&response.value, "/ts")
    }

    fn download_attachment(
        &self,
        file: &Value,
        destination: &AttachmentDestination,
    ) -> Result<AcquiredAttachment, RadioError> {
        let declared_byte_length = file
            .get("size")
            .and_then(Value::as_u64)
            .ok_or_else(|| malformed_provider("Slack attachment has no byte length"))?;
        let mimetype = file
            .get("mimetype")
            .and_then(Value::as_str)
            .ok_or_else(|| malformed_provider("Slack attachment has no media type"))?;
        if declared_byte_length != destination.maximum_bytes {
            return Err(provider_error(
                RadioErrorCode::ProviderAttachment,
                false,
                "Slack attachment byte limit changed after acknowledgement",
            ));
        }
        if destination.final_path.exists() {
            let (content_digest, byte_length, media_class) = inspect_downloaded_file(
                &destination.final_path,
                destination.maximum_bytes,
                mimetype,
            )?;
            if byte_length != declared_byte_length {
                return Err(provider_error(
                    RadioErrorCode::ProviderAttachment,
                    false,
                    "recovered Slack attachment length changed",
                ));
            }
            return Ok(AcquiredAttachment {
                attachment_id: destination.attachment_id.clone(),
                content_digest,
                byte_length,
                media_class,
                host_path: destination.final_path.clone(),
            });
        }
        remove_partial_file(&destination.partial_path)?;
        let result = (|| {
            let initial_url = file
                .get("url_private_download")
                .and_then(Value::as_str)
                .ok_or_else(|| malformed_provider("Slack attachment has no download reference"))?;
            let mut url = Zeroizing::new(initial_url.to_owned());
            let mut redirects = 0_u8;
            let mut response = loop {
                validate_slack_file_url(url.as_str())?;
                let authorization =
                    Zeroizing::new(format!("Bearer {}", self.credentials.bot_token.as_str()));
                let response = self
                    .file_agent
                    .get(url.as_str())
                    .header("Authorization", authorization.as_str())
                    .call()
                    .map_err(map_http_error)?;
                if response.status().is_redirection() {
                    if redirects == 3 {
                        return Err(provider_error(
                            RadioErrorCode::ProviderAttachment,
                            false,
                            "Slack attachment exceeded its redirect bound",
                        ));
                    }
                    let location = response
                        .headers()
                        .get("location")
                        .and_then(|value| value.to_str().ok())
                        .ok_or_else(|| {
                            provider_error(
                                RadioErrorCode::ProviderAttachment,
                                false,
                                "Slack attachment redirect has no location",
                            )
                        })?;
                    validate_slack_file_url(location)?;
                    url = Zeroizing::new(location.to_owned());
                    redirects += 1;
                    continue;
                }
                break response;
            };
            match response.status().as_u16() {
                200 => {}
                401 | 403 => {
                    return Err(provider_error(
                        RadioErrorCode::ProviderUnauthorized,
                        false,
                        "Slack rejected attachment download authorization",
                    ));
                }
                429 => {
                    return Err(rate_limit_error(
                        "Slack rate-limited attachment acquisition",
                        retry_after_seconds(&response)?,
                    ));
                }
                _ => {
                    return Err(provider_error(
                        RadioErrorCode::ProviderUnavailable,
                        true,
                        "Slack attachment download failed",
                    ));
                }
            }
            if response
                .headers()
                .get("content-length")
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse::<u64>().ok())
                .is_some_and(|length| length != declared_byte_length)
            {
                return Err(provider_error(
                    RadioErrorCode::ProviderAttachment,
                    false,
                    "Slack attachment response length contradicts its intent",
                ));
            }
            let mut output = OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&destination.partial_path)
                .map_err(|_| {
                    provider_error(
                        RadioErrorCode::ProviderAttachment,
                        false,
                        "attachment partial target is not a new owned file",
                    )
                })?;
            let mut input = response.body_mut().as_reader();
            let mut hasher = Sha256::new();
            let mut prefix = Vec::with_capacity(512);
            let mut total = 0_u64;
            let mut buffer = [0_u8; 64 * 1024];
            loop {
                let count = input.read(&mut buffer).map_err(|_| {
                    provider_error(
                        RadioErrorCode::ProviderUnavailable,
                        true,
                        "Slack attachment stream ended unexpectedly",
                    )
                })?;
                if count == 0 {
                    break;
                }
                total = total.checked_add(count as u64).ok_or_else(|| {
                    provider_error(
                        RadioErrorCode::ProviderAttachment,
                        false,
                        "Slack attachment byte count overflowed",
                    )
                })?;
                if total > destination.maximum_bytes {
                    return Err(provider_error(
                        RadioErrorCode::ProviderAttachment,
                        false,
                        "Slack attachment exceeded its durable byte bound",
                    ));
                }
                if prefix.len() < 512 {
                    let remaining = 512 - prefix.len();
                    prefix.extend_from_slice(&buffer[..count.min(remaining)]);
                }
                hasher.update(&buffer[..count]);
                output.write_all(&buffer[..count]).map_err(|_| {
                    provider_error(
                        RadioErrorCode::ProviderAttachment,
                        true,
                        "Slack attachment could not be staged on the host",
                    )
                })?;
            }
            if total != declared_byte_length {
                return Err(provider_error(
                    RadioErrorCode::ProviderAttachment,
                    false,
                    "Slack attachment stream length contradicts its intent",
                ));
            }
            let media_class = classify_media(mimetype, &prefix)?;
            output.sync_all().map_err(|_| {
                provider_error(
                    RadioErrorCode::ProviderAttachment,
                    true,
                    "Slack attachment staging could not be synchronized",
                )
            })?;
            drop(output);
            set_attachment_read_only(&destination.partial_path)?;
            if destination.final_path.exists() {
                return Err(provider_error(
                    RadioErrorCode::ProviderAttachment,
                    false,
                    "Slack attachment final target already exists",
                ));
            }
            fs::rename(&destination.partial_path, &destination.final_path).map_err(|_| {
                provider_error(
                    RadioErrorCode::ProviderAttachment,
                    true,
                    "Slack attachment staging could not be finalized",
                )
            })?;
            Ok(AcquiredAttachment {
                attachment_id: destination.attachment_id.clone(),
                content_digest: digest_from_sha256(hasher.finalize().as_slice())?,
                byte_length: total,
                media_class,
                host_path: destination.final_path.clone(),
            })
        })();
        if result.is_err() {
            let _ = remove_partial_file(&destination.partial_path);
        }
        result
    }

    fn call_app(&self, method: &'static str, body: &Value) -> Result<SlackApiResponse, RadioError> {
        self.call(method, &self.credentials.app_token, body)
    }

    fn call_bot(&self, method: &'static str, body: &Value) -> Result<SlackApiResponse, RadioError> {
        self.call(method, &self.credentials.bot_token, body)
    }

    fn call_bot_form(
        &self,
        method: &'static str,
        fields: &[(&str, &str)],
    ) -> Result<SlackApiResponse, RadioError> {
        let authorization =
            Zeroizing::new(format!("Bearer {}", self.credentials.bot_token.as_str()));
        let url = format!("{SLACK_API_ROOT}/{method}");
        let mut response = self
            .agent
            .post(&url)
            .header("Authorization", authorization.as_str())
            .send_form(fields.iter().copied())
            .map_err(map_http_error)?;
        validate_http_status(&response)?;
        let retry_after_seconds = retry_after_seconds(&response)?;
        let granted_scopes = response
            .headers()
            .get("x-oauth-scopes")
            .and_then(|value| value.to_str().ok())
            .ok_or_else(|| {
                provider_error(
                    RadioErrorCode::ProviderUnauthorized,
                    false,
                    "Slack did not report the token's granted scopes",
                )
            })
            .and_then(parse_scope_header)?;
        let value: Value = response
            .body_mut()
            .with_config()
            .limit(MAX_SLACK_FRAME_BYTES as u64)
            .read_json()
            .map_err(|_| malformed_provider("Slack API response is not bounded JSON"))?;
        Ok(SlackApiResponse {
            value: validate_api_response(method, value, retry_after_seconds)?,
            granted_scopes,
            retry_after_seconds,
        })
    }

    fn call_bot_history(
        &self,
        method: &'static str,
        body: &Value,
    ) -> Result<SlackApiResponse, RadioError> {
        let mut response = self.call_history_raw(method, &self.credentials.bot_token, body)?;
        ensure_scope_equality(&response.granted_scopes, &BOT_TOKEN_SCOPES)?;
        response.value =
            validate_history_api_response(response.value, response.retry_after_seconds)?;
        Ok(response)
    }

    fn call_history_raw(
        &self,
        method: &'static str,
        token: &str,
        body: &Value,
    ) -> Result<SlackApiResponse, RadioError> {
        let object = body
            .as_object()
            .ok_or_else(|| malformed_provider("Slack history request is not an object"))?;
        let required = |name| {
            object
                .get(name)
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
                .ok_or_else(|| malformed_provider("Slack history request is incomplete"))
        };
        let channel = required("channel")?;
        let thread = required("ts")?;
        let oldest = required("oldest")?;
        let inclusive = object
            .get("inclusive")
            .and_then(Value::as_bool)
            .ok_or_else(|| malformed_provider("Slack history request is incomplete"))?;
        let limit = object
            .get("limit")
            .and_then(Value::as_u64)
            .filter(|limit| *limit > 0 && *limit <= SLACK_HISTORY_PAGE_LIMIT as u64)
            .ok_or_else(|| malformed_provider("Slack history request limit is invalid"))?
            .to_string();
        let cursor = object.get("cursor").and_then(Value::as_str);
        let authorization = Zeroizing::new(format!("Bearer {token}"));
        let url = format!("{SLACK_API_ROOT}/{method}");
        let mut request = self
            .agent
            .get(&url)
            .header("Authorization", authorization.as_str())
            .query("channel", channel)
            .query("ts", thread)
            .query("oldest", oldest)
            .query("inclusive", if inclusive { "true" } else { "false" })
            .query("limit", &limit);
        if let Some(cursor) = cursor {
            request = request.query("cursor", cursor);
        }
        let mut response = request.call().map_err(map_http_error)?;
        validate_http_status(&response)?;
        let retry_after_seconds = retry_after_seconds(&response)?;
        let granted_scopes = response
            .headers()
            .get("x-oauth-scopes")
            .and_then(|value| value.to_str().ok())
            .ok_or_else(|| {
                provider_error(
                    RadioErrorCode::ProviderUnauthorized,
                    false,
                    "Slack did not report the token's granted scopes",
                )
            })
            .and_then(parse_scope_header)?;
        let value: Value = response
            .body_mut()
            .with_config()
            .limit(MAX_SLACK_FRAME_BYTES as u64)
            .read_json()
            .map_err(|_| malformed_provider("Slack API response is not bounded JSON"))?;
        Ok(SlackApiResponse {
            value,
            granted_scopes,
            retry_after_seconds,
        })
    }

    fn call(
        &self,
        method: &'static str,
        token: &str,
        body: &Value,
    ) -> Result<SlackApiResponse, RadioError> {
        let mut response = self.call_raw(method, token, body)?;
        response.value =
            validate_api_response(method, response.value, response.retry_after_seconds)?;
        Ok(response)
    }

    fn call_raw(
        &self,
        method: &'static str,
        token: &str,
        body: &Value,
    ) -> Result<SlackApiResponse, RadioError> {
        let authorization = Zeroizing::new(format!("Bearer {token}"));
        let url = format!("{SLACK_API_ROOT}/{method}");
        let mut response = self
            .agent
            .post(&url)
            .header("Authorization", authorization.as_str())
            .header("Content-Type", "application/json; charset=utf-8")
            .send_json(body)
            .map_err(map_http_error)?;
        validate_http_status(&response)?;
        let retry_after_seconds = retry_after_seconds(&response)?;
        let granted_scopes = response
            .headers()
            .get("x-oauth-scopes")
            .and_then(|value| value.to_str().ok())
            .ok_or_else(|| {
                provider_error(
                    RadioErrorCode::ProviderUnauthorized,
                    false,
                    "Slack did not report the token's granted scopes",
                )
            })
            .and_then(parse_scope_header)?;
        let value: Value = response
            .body_mut()
            .with_config()
            .limit(MAX_SLACK_FRAME_BYTES as u64)
            .read_json()
            .map_err(|_| malformed_provider("Slack API response is not bounded JSON"))?;
        Ok(SlackApiResponse {
            value,
            granted_scopes,
            retry_after_seconds,
        })
    }
}

fn validate_slack_attachment_payload(
    intent: &ProviderAttachmentIntent,
    payload: &Value,
) -> Result<(), RadioError> {
    let event = payload
        .get("event")
        .and_then(Value::as_object)
        .ok_or_else(|| malformed_provider("Slack attachment payload has no event"))?;
    let files = event
        .get("files")
        .and_then(Value::as_array)
        .ok_or_else(|| malformed_provider("Slack attachment payload has no files"))?;
    if json_id(payload, "/api_app_id")? != intent.principal.provider.application_id
        || json_id(payload, "/team_id")? != intent.principal.provider.tenant_id
        || event.get("user").and_then(Value::as_str) != Some(intent.principal.user_id.as_str())
        || event.get("channel").and_then(Value::as_str)
            != Some(intent.conversation.conversation_id.as_str())
        || event.get("thread_ts").and_then(Value::as_str)
            != Some(intent.conversation.thread_id.as_str())
        || event.get("ts").and_then(Value::as_str) != Some(intent.message_id.as_str())
        || files.len() != intent.attachments.len()
    {
        return Err(provider_error(
            RadioErrorCode::ProviderAttachment,
            false,
            "Slack attachment payload changed after durable acknowledgement",
        ));
    }
    for (file, metadata) in files.iter().zip(&intent.attachments) {
        if json_id_value(file, "id")? != metadata.attachment_id
            || file.get("size").and_then(Value::as_u64) != Some(metadata.declared_byte_length)
        {
            return Err(provider_error(
                RadioErrorCode::ProviderAttachment,
                false,
                "Slack attachment metadata changed after durable acknowledgement",
            ));
        }
    }
    Ok(())
}

fn normalize_history_messages(
    messages: Vec<Value>,
    binding: &RadioBinding,
    bot_user_id: &RadioId,
    anchor: &RadioId,
    received_at: RadioTimestamp,
) -> Result<ProviderReconciliation, RadioError> {
    let mut unique = BTreeMap::new();
    for message in messages {
        let message_id = json_id_value(&message, "ts")?;
        let timestamp = slack_timestamp(&message_id)?;
        if let Some((_, existing)) = unique.get(&message_id) {
            if existing != &message {
                return Ok(ProviderReconciliation::Gap);
            }
            continue;
        }
        unique.insert(message_id, (timestamp, message));
    }
    let Some((anchor_timestamp, _)) = unique.get(anchor) else {
        return Ok(ProviderReconciliation::Gap);
    };
    let anchor_position = (anchor_timestamp.instant(), anchor);
    let mut ordered: Vec<_> = unique.into_iter().collect();
    ordered.sort_by(
        |(left_id, (left_timestamp, _)), (right_id, (right_timestamp, _))| {
            (left_timestamp.instant(), left_id).cmp(&(right_timestamp.instant(), right_id))
        },
    );
    let watermark = ordered.last().map(|(message_id, (timestamp, _))| {
        ProviderWatermark::new(message_id.clone(), timestamp.clone())
    });
    let mut items = Vec::new();
    for (message_id, (timestamp, message)) in ordered {
        if (timestamp.instant(), &message_id) <= anchor_position {
            continue;
        }
        if message
            .get("thread_ts")
            .and_then(Value::as_str)
            .is_some_and(|thread| thread != binding.provider_thread_id.as_str())
        {
            return Ok(ProviderReconciliation::Gap);
        }
        let has_attachments = message
            .get("files")
            .and_then(Value::as_array)
            .is_some_and(|files| !files.is_empty());
        let supported_subtype = if has_attachments {
            !message
                .as_object()
                .is_some_and(|value| value.contains_key("subtype"))
                || message.get("subtype").and_then(Value::as_str) == Some("file_share")
        } else {
            !message
                .as_object()
                .is_some_and(|value| value.contains_key("subtype"))
        };
        if message.get("type").and_then(Value::as_str) != Some("message")
            || message.get("bot_id").is_some()
            || !supported_subtype
            || message.get("edited").is_some()
            || message.get("hidden").and_then(Value::as_bool) == Some(true)
            || message.get("user").and_then(Value::as_str) != Some(binding.owner_user_id.as_str())
        {
            continue;
        }
        let mut event = message;
        let event_object = event
            .as_object_mut()
            .ok_or_else(|| malformed_provider("Slack history message is malformed"))?;
        event_object.insert(
            "channel".to_owned(),
            Value::String(binding.conversation_id.as_str().to_owned()),
        );
        event_object.insert(
            "thread_ts".to_owned(),
            Value::String(binding.provider_thread_id.as_str().to_owned()),
        );
        let delivery_id = stable_slack_id(
            "history-delivery",
            &[
                binding.provider.installation_id.as_str(),
                binding.conversation_id.as_str(),
                message_id.as_str(),
            ],
        )?;
        let delivery = SlackSocketDelivery {
            delivery_id,
            kind: SlackSocketPayloadKind::EventsApi,
            payload: json!({
                "api_app_id": binding.provider.application_id,
                "team_id": binding.provider.tenant_id,
                "event": event,
            }),
        };
        let normalized = if delivery.has_attachments() {
            delivery
                .normalize_attachment_intent(binding, bot_user_id, received_at.clone())
                .map(|intent| ProviderHistoryItem::AttachmentIntent(Box::new(intent)))
        } else {
            delivery
                .normalize_message(binding, bot_user_id, received_at.clone())
                .map(|envelope| ProviderHistoryItem::Delivery(Box::new(envelope)))
        };
        match normalized {
            Ok(item) => items.push(item),
            Err(error) if error.retryable => return Err(error),
            Err(_) => {}
        }
    }
    Ok(ProviderReconciliation::Complete { items, watermark })
}

fn validate_slack_file_url(url: &str) -> Result<(), RadioError> {
    let request = url.into_client_request().map_err(|_| {
        provider_error(
            RadioErrorCode::ProviderAttachment,
            false,
            "Slack attachment reference is not a valid HTTPS URL",
        )
    })?;
    let uri = request.uri();
    let host = uri.host().unwrap_or_default();
    if uri.scheme_str() != Some("https")
        || !(host == "slack.com" || host.ends_with(".slack.com"))
        || uri.port_u16().is_some_and(|port| port != 443)
    {
        return Err(provider_error(
            RadioErrorCode::ProviderAttachment,
            false,
            "Slack attachment reference escaped the pinned provider origin",
        ));
    }
    Ok(())
}

fn validate_result_artifact_set(
    envelope: &ProviderOutboundEnvelope,
    artifacts: &[ResultArtifactSource],
) -> Result<(), RadioError> {
    let expected = match &envelope.presentation {
        OutboundPresentation::Final {
            attachments: Some(attachments),
            ..
        } => attachments.as_slice(),
        _ => &[],
    };
    if expected.len() != artifacts.len()
        || expected
            .iter()
            .zip(artifacts)
            .any(|(descriptor, source)| descriptor != &source.descriptor)
    {
        return Err(provider_error(
            RadioErrorCode::ProviderAttachment,
            false,
            "controller result sources do not match the outbound presentation",
        ));
    }
    Ok(())
}

fn open_verified_result_artifact(artifact: &ResultArtifactSource) -> Result<fs::File, RadioError> {
    let metadata = fs::symlink_metadata(&artifact.host_path).map_err(|_| {
        provider_error(
            RadioErrorCode::ProviderAttachment,
            false,
            "controller result file is unavailable",
        )
    })?;
    if !artifact.host_path.is_absolute()
        || metadata.file_type().is_symlink()
        || !metadata.is_file()
        || metadata.len() != artifact.descriptor.byte_length
        || metadata.len() > crate::MAX_RESULT_FILE_BYTES
    {
        return Err(provider_error(
            RadioErrorCode::ProviderAttachment,
            false,
            "controller result file changed shape before upload",
        ));
    }
    let mut file = fs::File::open(&artifact.host_path).map_err(|_| {
        provider_error(
            RadioErrorCode::ProviderAttachment,
            false,
            "controller result file could not be opened",
        )
    })?;
    let mut hasher = Sha256::new();
    let mut total = 0_u64;
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer).map_err(|_| {
            provider_error(
                RadioErrorCode::ProviderAttachment,
                false,
                "controller result file could not be verified",
            )
        })?;
        if count == 0 {
            break;
        }
        total = total.checked_add(count as u64).ok_or_else(|| {
            provider_error(
                RadioErrorCode::ProviderAttachment,
                false,
                "controller result file byte count overflowed",
            )
        })?;
        if total > crate::MAX_RESULT_FILE_BYTES {
            return Err(provider_error(
                RadioErrorCode::ProviderAttachment,
                false,
                "controller result file exceeded its byte bound",
            ));
        }
        hasher.update(&buffer[..count]);
    }
    if total != artifact.descriptor.byte_length
        || digest_from_sha256(hasher.finalize().as_slice())? != artifact.descriptor.content_digest
    {
        return Err(provider_error(
            RadioErrorCode::ProviderAttachment,
            false,
            "controller result file failed its integrity check",
        ));
    }
    file.rewind().map_err(|_| {
        provider_error(
            RadioErrorCode::ProviderAttachment,
            false,
            "controller result file could not be rewound",
        )
    })?;
    Ok(file)
}

fn json_id_value(value: &Value, field: &str) -> Result<RadioId, RadioError> {
    RadioId::new(
        value
            .get(field)
            .and_then(Value::as_str)
            .ok_or_else(|| malformed_provider("Slack file identity is missing"))?
            .to_owned(),
    )
}

fn inspect_downloaded_file(
    path: &std::path::Path,
    maximum_bytes: u64,
    mimetype: &str,
) -> Result<(Digest, u64, MediaClass), RadioError> {
    let metadata = fs::symlink_metadata(path).map_err(|_| {
        provider_error(
            RadioErrorCode::ProviderAttachment,
            false,
            "recovered attachment staging is unavailable",
        )
    })?;
    if metadata.file_type().is_symlink() || !metadata.is_file() || metadata.len() > maximum_bytes {
        return Err(provider_error(
            RadioErrorCode::ProviderAttachment,
            false,
            "recovered attachment staging is not a bounded regular file",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if metadata.permissions().mode() & 0o222 != 0 {
            return Err(provider_error(
                RadioErrorCode::ProviderAttachment,
                false,
                "recovered attachment staging is writable",
            ));
        }
    }
    #[cfg(windows)]
    if !metadata.permissions().readonly() {
        return Err(provider_error(
            RadioErrorCode::ProviderAttachment,
            false,
            "recovered attachment staging is writable",
        ));
    }
    let mut input = fs::File::open(path).map_err(|_| {
        provider_error(
            RadioErrorCode::ProviderAttachment,
            false,
            "recovered attachment staging could not be opened",
        )
    })?;
    let mut hasher = Sha256::new();
    let mut prefix = Vec::with_capacity(512);
    let mut total = 0_u64;
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = input.read(&mut buffer).map_err(|_| {
            provider_error(
                RadioErrorCode::ProviderAttachment,
                false,
                "recovered attachment staging could not be read",
            )
        })?;
        if count == 0 {
            break;
        }
        total = total.checked_add(count as u64).ok_or_else(|| {
            provider_error(
                RadioErrorCode::ProviderAttachment,
                false,
                "recovered attachment byte count overflowed",
            )
        })?;
        if total > maximum_bytes {
            return Err(provider_error(
                RadioErrorCode::ProviderAttachment,
                false,
                "recovered attachment exceeded its byte bound",
            ));
        }
        if prefix.len() < 512 {
            let remaining = 512 - prefix.len();
            prefix.extend_from_slice(&buffer[..count.min(remaining)]);
        }
        hasher.update(&buffer[..count]);
    }
    Ok((
        digest_from_sha256(hasher.finalize().as_slice())?,
        total,
        classify_media(mimetype, &prefix)?,
    ))
}

fn classify_media(mimetype: &str, prefix: &[u8]) -> Result<MediaClass, RadioError> {
    if executable_media_type(mimetype) || executable_magic(prefix) {
        return Err(provider_error(
            RadioErrorCode::ProviderAttachment,
            false,
            "executable attachment content is not accepted",
        ));
    }
    if archive_magic(prefix)
        || matches!(
            mimetype,
            "application/zip"
                | "application/gzip"
                | "application/x-gzip"
                | "application/x-7z-compressed"
                | "application/x-rar-compressed"
                | "application/x-tar"
        )
    {
        return Ok(MediaClass::ArchiveOpaque);
    }
    let image = prefix.starts_with(b"\x89PNG\r\n\x1a\n")
        || prefix.starts_with(&[0xff, 0xd8, 0xff])
        || prefix.starts_with(b"GIF87a")
        || prefix.starts_with(b"GIF89a")
        || (prefix.starts_with(b"RIFF") && prefix.get(8..12) == Some(b"WEBP"));
    if mimetype.starts_with("image/") {
        return if image {
            Ok(MediaClass::Image)
        } else {
            Err(provider_error(
                RadioErrorCode::ProviderAttachment,
                false,
                "Slack image media type does not match file content",
            ))
        };
    }
    if image {
        return Ok(MediaClass::Image);
    }
    if prefix.starts_with(b"%PDF-")
        || prefix.starts_with(b"{\\rtf")
        || mimetype.starts_with("application/pdf")
        || mimetype.contains("document")
        || mimetype.contains("spreadsheet")
        || mimetype.contains("presentation")
    {
        return Ok(MediaClass::Document);
    }
    if mimetype.starts_with("text/") && !prefix.contains(&0) {
        return Ok(MediaClass::Text);
    }
    Ok(MediaClass::Other)
}

fn executable_media_type(mimetype: &str) -> bool {
    [
        "executable",
        "x-msdownload",
        "x-sharedlib",
        "x-shellscript",
        "x-bat",
        "x-msdos-program",
        "wasm",
    ]
    .iter()
    .any(|marker| mimetype.contains(marker))
}

fn executable_magic(prefix: &[u8]) -> bool {
    prefix.starts_with(b"MZ")
        || prefix.starts_with(b"\x7fELF")
        || prefix.starts_with(b"#!")
        || prefix.starts_with(b"\0asm")
        || matches!(
            prefix.get(..4),
            Some(
                [0xfe, 0xed, 0xfa, 0xce]
                    | [0xce, 0xfa, 0xed, 0xfe]
                    | [0xfe, 0xed, 0xfa, 0xcf]
                    | [0xcf, 0xfa, 0xed, 0xfe]
                    | [0xca, 0xfe, 0xba, 0xbe]
            )
        )
}

fn archive_magic(prefix: &[u8]) -> bool {
    prefix.starts_with(b"PK\x03\x04")
        || prefix.starts_with(b"\x1f\x8b")
        || prefix.starts_with(b"Rar!\x1a\x07")
        || prefix.starts_with(b"7z\xbc\xaf'\x1c")
        || prefix.starts_with(b"BZh")
        || prefix.starts_with(b"\xfd7zXZ\0")
        || prefix.get(257..262) == Some(b"ustar")
}

fn digest_from_sha256(bytes: &[u8]) -> Result<Digest, RadioError> {
    let mut encoded = String::with_capacity(71);
    encoded.push_str("sha256:");
    for byte in bytes {
        use std::fmt::Write as _;
        write!(&mut encoded, "{byte:02x}").expect("writing to String cannot fail");
    }
    Digest::try_from(encoded)
        .map_err(|_| malformed_provider("attachment digest could not be represented"))
}

fn set_attachment_read_only(path: &std::path::Path) -> Result<(), RadioError> {
    let metadata = fs::symlink_metadata(path)
        .map_err(|_| malformed_provider("attachment staging metadata is unavailable"))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(malformed_provider(
            "attachment staging target is not a regular file",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(path, fs::Permissions::from_mode(0o400)).map_err(|_| {
            provider_error(
                RadioErrorCode::ProviderAttachment,
                true,
                "attachment staging permissions could not be restricted",
            )
        })?;
    }
    #[cfg(windows)]
    {
        let mut permissions = metadata.permissions();
        permissions.set_readonly(true);
        fs::set_permissions(path, permissions).map_err(|_| {
            provider_error(
                RadioErrorCode::ProviderAttachment,
                true,
                "attachment staging permissions could not be restricted",
            )
        })?;
    }
    Ok(())
}

#[allow(clippy::permissions_set_readonly_false)]
fn remove_partial_file(path: &std::path::Path) -> Result<(), RadioError> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => {
            return Err(provider_error(
                RadioErrorCode::ProviderAttachment,
                true,
                "attachment partial staging is unavailable",
            ));
        }
    };
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(provider_error(
            RadioErrorCode::ProviderAttachment,
            false,
            "attachment partial staging is not an owned regular file",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).map_err(|_| {
            provider_error(
                RadioErrorCode::ProviderAttachment,
                true,
                "attachment partial permissions could not be restored",
            )
        })?;
    }
    #[cfg(windows)]
    if metadata.permissions().readonly() {
        let mut permissions = metadata.permissions();
        permissions.set_readonly(false);
        fs::set_permissions(path, permissions).map_err(|_| {
            provider_error(
                RadioErrorCode::ProviderAttachment,
                true,
                "attachment partial permissions could not be restored",
            )
        })?;
    }
    fs::remove_file(path).map_err(|_| {
        provider_error(
            RadioErrorCode::ProviderAttachment,
            true,
            "attachment partial staging could not be removed",
        )
    })
}

fn socket_from_open_response(value: &Value) -> Result<SlackSocket, RadioError> {
    let url = Zeroizing::new(
        value
            .get("url")
            .and_then(Value::as_str)
            .ok_or_else(|| malformed_provider("Slack omitted its Socket Mode URL"))?
            .to_owned(),
    );
    let request = url
        .as_str()
        .into_client_request()
        .map_err(|_| malformed_provider("Slack returned an invalid Socket Mode URL"))?;
    let uri = request.uri();
    let host = uri.host().unwrap_or_default();
    if uri.scheme_str() != Some("wss")
        || !(host == "slack.com" || host.ends_with(".slack.com"))
        || uri.port_u16().is_some_and(|port| port != 443)
    {
        return Err(malformed_provider(
            "Slack returned a Socket Mode URL outside its TLS origin",
        ));
    }
    let (mut socket, _) = tungstenite::connect(request).map_err(|_| {
        provider_error(
            RadioErrorCode::ProviderUnavailable,
            true,
            "Slack Socket Mode connection failed",
        )
    })?;
    set_socket_timeout(&mut socket)?;
    Ok(SlackSocket { socket })
}

impl SlackConnection {
    #[must_use]
    pub const fn identity(&self) -> &SlackAuthIdentity {
        &self.identity
    }

    /// Replace a stale Socket Mode URL while preserving and revalidating the
    /// exact installed Slack identity. Socket URLs are intentionally
    /// short-lived and never become durable controller state.
    pub fn reconnect(&mut self) -> Result<(), RadioError> {
        let identity = self.transport.probe_bot()?;
        if identity != self.identity {
            return Err(provider_error(
                RadioErrorCode::Identity,
                false,
                "Slack credentials changed identity during reconnect",
            ));
        }
        self.socket = self.transport.connect_socket()?;
        self.application_id = None;
        Ok(())
    }

    /// Reconcile one bounded, complete Slack thread walk. Cursors are kept
    /// only in this call; only the final message watermark can become durable.
    pub fn reconcile(
        &mut self,
        binding: &RadioBinding,
        watermark: Option<&ProviderWatermark>,
        received_at: RadioTimestamp,
    ) -> Result<ProviderReconciliation, RadioError> {
        let oldest = watermark
            .map(|value| value.message_id.as_str())
            .unwrap_or_else(|| binding.provider_thread_id.as_str());
        let anchor = watermark
            .map(|value| &value.message_id)
            .unwrap_or(&binding.provider_thread_id);
        let mut cursor: Option<String> = None;
        let mut messages = Vec::new();
        for page_index in 0..MAX_SLACK_HISTORY_PAGES {
            let mut request = json!({
                "channel": binding.conversation_id,
                "ts": binding.provider_thread_id,
                "oldest": oldest,
                "inclusive": true,
                "limit": SLACK_HISTORY_PAGE_LIMIT,
            });
            if let Some(value) = &cursor {
                request
                    .as_object_mut()
                    .expect("history request is an object")
                    .insert("cursor".to_owned(), Value::String(value.clone()));
            }
            let response = match self
                .transport
                .call_bot_history("conversations.replies", &request)
            {
                Ok(response) => response,
                Err(error) if error.code == RadioErrorCode::ProviderGap => {
                    return Ok(ProviderReconciliation::Gap);
                }
                Err(error) => return Err(error),
            };
            let page = response
                .value
                .get("messages")
                .and_then(Value::as_array)
                .ok_or_else(|| malformed_provider("Slack history response has no messages"))?;
            if page.len() > SLACK_HISTORY_PAGE_LIMIT {
                return Err(malformed_provider(
                    "Slack history page exceeded its requested bound",
                ));
            }
            messages.extend(page.iter().cloned());
            let next = response
                .value
                .pointer("/response_metadata/next_cursor")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let has_more = response
                .value
                .get("has_more")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if next.is_empty() {
                if has_more {
                    return Ok(ProviderReconciliation::Gap);
                }
                break;
            }
            if next.len() > 4096 || next.chars().any(char::is_control) {
                return Err(malformed_provider("Slack history cursor is malformed"));
            }
            if page_index + 1 == MAX_SLACK_HISTORY_PAGES {
                return Ok(ProviderReconciliation::Gap);
            }
            cursor = Some(next.to_owned());
        }
        normalize_history_messages(
            messages,
            binding,
            &self.identity.bot_user_id,
            anchor,
            received_at,
        )
    }

    pub fn receive(
        &mut self,
        binding: &RadioBinding,
        received_at: RadioTimestamp,
    ) -> Result<SlackReceive, RadioError> {
        loop {
            match self.socket.read()? {
                SlackSocketFrame::Idle => return Ok(SlackReceive::Idle),
                SlackSocketFrame::Hello { application_id } => {
                    if application_id != binding.provider.application_id {
                        return Err(provider_error(
                            RadioErrorCode::Identity,
                            false,
                            "Slack Socket Mode app does not match the Radio binding",
                        ));
                    }
                    self.application_id = Some(application_id);
                }
                SlackSocketFrame::Disconnect => return Ok(SlackReceive::Disconnect),
                SlackSocketFrame::Delivery(delivery) => {
                    if delivery.is_outside_binding(binding)? {
                        self.socket.acknowledge(&delivery.delivery_id)?;
                        continue;
                    }
                    let normalized = match delivery.kind {
                        SlackSocketPayloadKind::EventsApi if delivery.has_attachments() => {
                            return match delivery.normalize_attachment_intent(
                                binding,
                                &self.identity.bot_user_id,
                                received_at,
                            ) {
                                Ok(intent) => Ok(SlackReceive::AttachmentIntent(Box::new(intent))),
                                Err(error) if !error.retryable => Ok(
                                    SlackReceive::PermanentlyRejected(delivery.delivery_id.clone()),
                                ),
                                Err(error) => Err(error),
                            };
                        }
                        SlackSocketPayloadKind::EventsApi => delivery.normalize_message(
                            binding,
                            &self.identity.bot_user_id,
                            received_at,
                        ),
                        SlackSocketPayloadKind::Interactive => match delivery.interactive_kind() {
                            Ok(SlackInteractiveKind::SteerLauncher) => {
                                let (trigger_id, correlation) =
                                    match delivery.steer_modal_request(binding) {
                                        Ok(request) => request,
                                        Err(error) if !error.retryable => {
                                            return Ok(SlackReceive::PermanentlyRejected(
                                                delivery.delivery_id.clone(),
                                            ));
                                        }
                                        Err(error) => return Err(error),
                                    };
                                self.socket.acknowledge(&delivery.delivery_id)?;
                                self.transport
                                    .open_steer_modal(trigger_id.as_str(), &correlation)?;
                                continue;
                            }
                            Ok(_) => delivery.normalize_interaction(binding, received_at.clone()),
                            Err(error) => Err(error),
                        },
                    };
                    let envelope = match normalized {
                        Ok(envelope) => envelope,
                        Err(error) if !error.retryable => {
                            return Ok(SlackReceive::PermanentlyRejected(
                                delivery.delivery_id.clone(),
                            ));
                        }
                        Err(error) => return Err(error),
                    };
                    return Ok(SlackReceive::Delivery(Box::new(envelope)));
                }
            }
        }
    }

    pub fn poll_pairing(&mut self, challenge: &str) -> Result<SlackPairingPoll, RadioError> {
        loop {
            match self.socket.read()? {
                SlackSocketFrame::Idle => return Ok(SlackPairingPoll::Idle),
                SlackSocketFrame::Disconnect => return Ok(SlackPairingPoll::Disconnect),
                SlackSocketFrame::Hello { application_id } => {
                    self.application_id = Some(application_id);
                }
                SlackSocketFrame::Delivery(delivery) => {
                    if delivery.kind != SlackSocketPayloadKind::EventsApi
                        || delivery
                            .payload
                            .pointer("/event/text")
                            .and_then(Value::as_str)
                            != Some(challenge)
                    {
                        self.socket.acknowledge(&delivery.delivery_id)?;
                        continue;
                    }
                    let application_id = self.application_id.as_ref().ok_or_else(|| {
                        provider_error(
                            RadioErrorCode::ProviderUnavailable,
                            true,
                            "Slack pairing delivery arrived before Socket Mode hello",
                        )
                    })?;
                    let candidate = delivery.normalize_pairing_candidate(
                        &self.identity.team_id,
                        application_id,
                        challenge,
                    )?;
                    return Ok(SlackPairingPoll::Candidate(SlackPairingObservation {
                        delivery_id: delivery.delivery_id,
                        candidate,
                    }));
                }
            }
        }
    }

    /// Acknowledge only after the controller reports durable ingress.
    pub fn acknowledge(&mut self, delivery_id: &RadioId) -> Result<(), RadioError> {
        self.socket.acknowledge(delivery_id)
    }

    pub fn present(
        &self,
        envelope: &ProviderOutboundEnvelope,
        artifacts: &[ResultArtifactSource],
        observed_at: RadioTimestamp,
    ) -> Result<crate::ProviderDeliveryReceipt, RadioError> {
        let provider_message_id = self.transport.post_presentation(envelope, artifacts)?;
        crate::ProviderDeliveryReceipt::new(
            envelope.presentation_id.clone(),
            envelope.job_id.clone(),
            envelope.command_id.clone(),
            crate::DeliveryState::Delivered,
            Some(provider_message_id),
            observed_at,
            None,
        )
    }

    pub fn post_binding_root(&self, channel: &RadioId, text: &str) -> Result<RadioId, RadioError> {
        self.transport.post_binding_root(channel, text)
    }

    pub fn acquire_attachments(
        &self,
        acquisition: &AttachmentAcquisition,
    ) -> Result<Vec<AcquiredAttachment>, RadioError> {
        let intent = acquisition.intent();
        let payload: Value = serde_json::from_slice(intent.provider_payload())
            .map_err(|_| malformed_provider("Slack attachment intent payload is not JSON"))?;
        validate_slack_attachment_payload(intent, &payload)?;
        let files = payload
            .pointer("/event/files")
            .and_then(Value::as_array)
            .ok_or_else(|| malformed_provider("Slack attachment intent has no files"))?;
        if files.len() != acquisition.destinations.len() {
            return Err(provider_error(
                RadioErrorCode::ProviderAttachment,
                false,
                "Slack attachment count changed after acknowledgement",
            ));
        }
        files
            .iter()
            .zip(&acquisition.destinations)
            .map(|(file, destination)| {
                if json_id_value(file, "id")? != destination.attachment_id {
                    return Err(provider_error(
                        RadioErrorCode::ProviderAttachment,
                        false,
                        "Slack attachment identity changed after acknowledgement",
                    ));
                }
                self.transport.download_attachment(file, destination)
            })
            .collect()
    }
}

pub struct SlackSocket {
    socket: WebSocket<MaybeTlsStream<TcpStream>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SlackSocketPayloadKind {
    EventsApi,
    Interactive,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SlackInteractiveKind {
    Approval,
    SteerLauncher,
    SteerSubmission,
    Interrupt,
}

pub enum SlackSocketFrame {
    Idle,
    Hello { application_id: RadioId },
    Delivery(SlackSocketDelivery),
    Disconnect,
}

pub struct SlackSocketDelivery {
    pub delivery_id: RadioId,
    pub kind: SlackSocketPayloadKind,
    payload: Value,
}

impl SlackSocket {
    pub fn read(&mut self) -> Result<SlackSocketFrame, RadioError> {
        loop {
            let message = match self.socket.read() {
                Ok(message) => message,
                Err(tungstenite::Error::Io(error))
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    return Ok(SlackSocketFrame::Idle);
                }
                Err(_) => {
                    return Err(provider_error(
                        RadioErrorCode::ProviderUnavailable,
                        true,
                        "Slack Socket Mode read failed",
                    ));
                }
            };
            match message {
                Message::Text(text) => return parse_socket_frame(text.as_str()),
                Message::Ping(payload) => {
                    self.socket.send(Message::Pong(payload)).map_err(|_| {
                        provider_error(
                            RadioErrorCode::ProviderUnavailable,
                            true,
                            "Slack Socket Mode heartbeat failed",
                        )
                    })?;
                }
                Message::Close(_) => return Ok(SlackSocketFrame::Disconnect),
                Message::Pong(_) | Message::Frame(_) => {}
                Message::Binary(_) => {
                    return Err(malformed_provider(
                        "Slack Socket Mode sent an unsupported binary payload",
                    ));
                }
            }
        }
    }

    /// Acknowledge only after the corresponding immutable ingress is durable.
    pub fn acknowledge(&mut self, delivery_id: &RadioId) -> Result<(), RadioError> {
        self.socket
            .send(Message::Text(
                serde_json::to_string(&json!({"envelope_id": delivery_id}))
                    .map_err(|_| malformed_provider("Slack acknowledgement could not be encoded"))?
                    .into(),
            ))
            .map_err(|_| {
                provider_error(
                    RadioErrorCode::ProviderUnavailable,
                    true,
                    "Slack Socket Mode acknowledgement failed",
                )
            })
    }
}

fn set_socket_timeout(socket: &mut WebSocket<MaybeTlsStream<TcpStream>>) -> Result<(), RadioError> {
    let result = match socket.get_mut() {
        MaybeTlsStream::Plain(stream) => stream.set_read_timeout(Some(SOCKET_POLL_INTERVAL)),
        MaybeTlsStream::Rustls(stream) => stream
            .get_ref()
            .set_read_timeout(Some(SOCKET_POLL_INTERVAL)),
        _ => {
            return Err(provider_error(
                RadioErrorCode::Unsupported,
                false,
                "Slack Socket Mode TLS backend is unsupported",
            ));
        }
    };
    result.map_err(|_| {
        provider_error(
            RadioErrorCode::ProviderUnavailable,
            true,
            "Slack Socket Mode polling could not be configured",
        )
    })
}

impl SlackSocketDelivery {
    fn is_outside_binding(&self, binding: &RadioBinding) -> Result<bool, RadioError> {
        let (api_app_id, team_id, channel_id, thread_id, bot_echo) = match self.kind {
            SlackSocketPayloadKind::EventsApi => {
                let event = self
                    .payload
                    .get("event")
                    .and_then(Value::as_object)
                    .ok_or_else(|| malformed_provider("Slack event payload is malformed"))?;
                (
                    json_id(&self.payload, "/api_app_id")?,
                    json_id(&self.payload, "/team_id")?,
                    event.get("channel").and_then(Value::as_str),
                    event.get("thread_ts").and_then(Value::as_str),
                    event.contains_key("bot_id"),
                )
            }
            SlackSocketPayloadKind::Interactive
                if self.payload.get("type").and_then(Value::as_str) == Some("view_submission") =>
            {
                let api_app_id = json_id(&self.payload, "/api_app_id")?;
                let team_id = json_id(&self.payload, "/team/id")?;
                if api_app_id != binding.provider.application_id
                    || team_id != binding.provider.tenant_id
                {
                    return Err(provider_error(
                        RadioErrorCode::Identity,
                        false,
                        "Slack delivery does not match the authenticated installation",
                    ));
                }
                return Ok(self.payload.pointer("/user/id").and_then(Value::as_str)
                    != Some(binding.owner_user_id.as_str()));
            }
            SlackSocketPayloadKind::Interactive => (
                json_id(&self.payload, "/api_app_id")?,
                json_id(&self.payload, "/team/id")?,
                self.payload
                    .pointer("/container/channel_id")
                    .and_then(Value::as_str),
                self.payload
                    .pointer("/message/thread_ts")
                    .and_then(Value::as_str),
                false,
            ),
        };
        if api_app_id != binding.provider.application_id || team_id != binding.provider.tenant_id {
            return Err(provider_error(
                RadioErrorCode::Identity,
                false,
                "Slack delivery does not match the authenticated installation",
            ));
        }
        Ok(bot_echo
            || channel_id != Some(binding.conversation_id.as_str())
            || thread_id != Some(binding.provider_thread_id.as_str()))
    }

    pub fn normalize_pairing_candidate(
        &self,
        expected_team_id: &RadioId,
        expected_application_id: &RadioId,
        challenge: &str,
    ) -> Result<RadioPairingCandidate, RadioError> {
        if self.kind != SlackSocketPayloadKind::EventsApi
            || self.payload.get("team_id").and_then(Value::as_str)
                != Some(expected_team_id.as_str())
            || self.payload.get("api_app_id").and_then(Value::as_str)
                != Some(expected_application_id.as_str())
            || self
                .payload
                .get("is_ext_shared_channel")
                .and_then(Value::as_bool)
                == Some(true)
        {
            return Err(provider_error(
                RadioErrorCode::Identity,
                false,
                "Slack pairing event does not match the authenticated installation",
            ));
        }
        let event = self
            .payload
            .get("event")
            .and_then(Value::as_object)
            .ok_or_else(|| malformed_provider("Slack pairing event is malformed"))?;
        if event.get("type").and_then(Value::as_str) != Some("message")
            || event.get("channel_type").and_then(Value::as_str) != Some("group")
            || event.get("text").and_then(Value::as_str) != Some(challenge)
            || event.contains_key("thread_ts")
            || event.contains_key("parent_user_id")
            || event.contains_key("bot_id")
            || event.contains_key("subtype")
            || event
                .get("files")
                .and_then(Value::as_array)
                .is_some_and(|files| !files.is_empty())
        {
            return Err(provider_error(
                RadioErrorCode::Identity,
                false,
                "Slack pairing challenge is not one original private-channel owner message",
            ));
        }
        let tenant_id = json_id(&self.payload, "/team_id")?;
        let application_id = json_id(&self.payload, "/api_app_id")?;
        let installation_id = stable_slack_id(
            "installation",
            &[tenant_id.as_str(), application_id.as_str()],
        )?;
        Ok(RadioPairingCandidate {
            provider: crate::ProviderIdentity::slack(installation_id, tenant_id, application_id),
            owner_user_id: RadioId::new(
                event
                    .get("user")
                    .and_then(Value::as_str)
                    .ok_or_else(|| malformed_provider("Slack pairing event has no user"))?
                    .to_owned(),
            )?,
            conversation_id: RadioId::new(
                event
                    .get("channel")
                    .and_then(Value::as_str)
                    .ok_or_else(|| malformed_provider("Slack pairing event has no channel"))?
                    .to_owned(),
            )?,
        })
    }

    #[must_use]
    pub fn has_attachments(&self) -> bool {
        self.kind == SlackSocketPayloadKind::EventsApi
            && self
                .payload
                .pointer("/event/files")
                .and_then(Value::as_array)
                .is_some_and(|files| !files.is_empty())
    }

    pub fn normalize_attachment_intent(
        &self,
        binding: &RadioBinding,
        bot_user_id: &RadioId,
        received_at: RadioTimestamp,
    ) -> Result<ProviderAttachmentIntent, RadioError> {
        if self.kind != SlackSocketPayloadKind::EventsApi {
            return Err(malformed_provider(
                "Slack attachment payload is not an Events API message",
            ));
        }
        let api_app_id = json_id(&self.payload, "/api_app_id")?;
        let team_id = json_id(&self.payload, "/team_id")?;
        let event = self
            .payload
            .get("event")
            .and_then(Value::as_object)
            .ok_or_else(|| malformed_provider("Slack attachment event is malformed"))?;
        let supported_subtype = !event.contains_key("subtype")
            || event.get("subtype").and_then(Value::as_str) == Some("file_share");
        if api_app_id != binding.provider.application_id
            || team_id != binding.provider.tenant_id
            || event.get("channel").and_then(Value::as_str)
                != Some(binding.conversation_id.as_str())
            || event.get("thread_ts").and_then(Value::as_str)
                != Some(binding.provider_thread_id.as_str())
            || event.contains_key("bot_id")
            || !supported_subtype
        {
            return Err(provider_error(
                RadioErrorCode::Identity,
                false,
                "Slack attachment event does not match the local Radio binding",
            ));
        }
        let user_id = RadioId::new(
            event
                .get("user")
                .and_then(Value::as_str)
                .ok_or_else(|| malformed_provider("Slack attachment event has no user"))?
                .to_owned(),
        )?;
        if user_id != binding.owner_user_id {
            return Err(provider_error(
                RadioErrorCode::Identity,
                false,
                "Slack attachment event is not from the paired owner",
            ));
        }
        let message_id = RadioId::new(
            event
                .get("ts")
                .and_then(Value::as_str)
                .ok_or_else(|| malformed_provider("Slack attachment event has no timestamp"))?
                .to_owned(),
        )?;
        let provider_timestamp = slack_timestamp(&message_id)?;
        let raw_text = event
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let event_kind = match event.get("type").and_then(Value::as_str) {
            Some("message") => SlackEventKind::Message,
            Some("app_mention") => SlackEventKind::AppMention,
            _ => {
                return Err(malformed_provider(
                    "Slack attachment event kind is unsupported",
                ));
            }
        };
        let (action_source, text) = parse_slack_attachment_text(event_kind, raw_text, bot_user_id)?;
        let files = event
            .get("files")
            .and_then(Value::as_array)
            .filter(|files| !files.is_empty())
            .ok_or_else(|| malformed_provider("Slack attachment event has no files"))?;
        let mut metadata = Vec::with_capacity(files.len());
        let mut digest_files = Vec::with_capacity(files.len());
        for (index, file) in files.iter().enumerate() {
            let attachment_id = json_id_value(file, "id")?;
            let declared_byte_length = file
                .get("size")
                .and_then(Value::as_u64)
                .ok_or_else(|| malformed_provider("Slack attachment has no byte length"))?;
            let mimetype = file
                .get("mimetype")
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty() && value.len() <= 255)
                .ok_or_else(|| malformed_provider("Slack attachment has no bounded media type"))?;
            if executable_media_type(mimetype)
                || file.get("mode").and_then(Value::as_str) != Some("hosted")
                || file.get("is_external").and_then(Value::as_bool) == Some(true)
            {
                return Err(provider_error(
                    RadioErrorCode::ProviderAttachment,
                    false,
                    "Slack attachment is not an allowed hosted inert file",
                ));
            }
            let url = file
                .get("url_private_download")
                .and_then(Value::as_str)
                .ok_or_else(|| malformed_provider("Slack attachment has no download reference"))?;
            validate_slack_file_url(url)?;
            metadata.push(ProviderAttachmentMetadata::new(
                attachment_id.clone(),
                declared_byte_length,
                format!("attachment-{}", index + 1),
            )?);
            digest_files.push(json!({
                "attachmentId": attachment_id,
                "byteLength": declared_byte_length,
                "mediaType": mimetype,
            }));
        }
        let content_digest = Digest::of_json(&json!({
            "messageId": &message_id,
            "text": text.as_ref().map(BoundedText::as_str),
            "attachments": digest_files,
        }))
        .map_err(|_| malformed_provider("Slack attachment intent cannot be canonicalized"))?;
        let job_id = stable_slack_id(
            "job",
            &[
                binding.provider.installation_id.as_str(),
                binding.conversation_id.as_str(),
                message_id.as_str(),
            ],
        )?;
        let correlation_id = stable_slack_id("correlation", &[job_id.as_str()])?;
        ProviderAttachmentIntent::new(
            job_id,
            self.delivery_id.clone(),
            message_id,
            correlation_id,
            received_at,
            provider_timestamp,
            RemotePrincipal::owner(binding.provider.clone(), user_id),
            ProviderConversation::private(
                binding.provider.clone(),
                binding.conversation_id.clone(),
                binding.provider_thread_id.clone(),
            ),
            action_source,
            text,
            metadata,
            content_digest,
            serde_json::to_vec(&self.payload)
                .map_err(|_| malformed_provider("Slack attachment intent could not be encoded"))?,
        )
    }

    pub fn normalize_message(
        &self,
        binding: &RadioBinding,
        bot_user_id: &RadioId,
        received_at: RadioTimestamp,
    ) -> Result<ProviderInboundEnvelope, RadioError> {
        if self.kind != SlackSocketPayloadKind::EventsApi {
            return Err(malformed_provider(
                "Slack payload is not an Events API message",
            ));
        }
        let api_app_id = json_id(&self.payload, "/api_app_id")?;
        let team_id = json_id(&self.payload, "/team_id")?;
        let event = self
            .payload
            .get("event")
            .and_then(Value::as_object)
            .ok_or_else(|| malformed_provider("Slack event payload is malformed"))?;
        if api_app_id != binding.provider.application_id
            || team_id != binding.provider.tenant_id
            || event.get("channel").and_then(Value::as_str)
                != Some(binding.conversation_id.as_str())
            || event.get("thread_ts").and_then(Value::as_str)
                != Some(binding.provider_thread_id.as_str())
            || event.contains_key("bot_id")
            || event.contains_key("subtype")
        {
            return Err(provider_error(
                RadioErrorCode::Identity,
                false,
                "Slack event does not match the local Radio binding",
            ));
        }
        if event
            .get("files")
            .and_then(Value::as_array)
            .is_some_and(|files| !files.is_empty())
        {
            return Err(provider_error(
                RadioErrorCode::ProviderAttachment,
                false,
                "Slack attachments require controller-owned staging before normalization",
            ));
        }
        let user_id = RadioId::new(
            event
                .get("user")
                .and_then(Value::as_str)
                .ok_or_else(|| malformed_provider("Slack message has no user identity"))?
                .to_owned(),
        )?;
        if user_id != binding.owner_user_id {
            return Err(provider_error(
                RadioErrorCode::Identity,
                false,
                "Slack message is not from the paired owner",
            ));
        }
        let message_id = RadioId::new(
            event
                .get("ts")
                .and_then(Value::as_str)
                .ok_or_else(|| malformed_provider("Slack message has no timestamp identity"))?
                .to_owned(),
        )?;
        let provider_timestamp = slack_timestamp(&message_id)?;
        let text = event
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let event_kind = match event.get("type").and_then(Value::as_str) {
            Some("message") => SlackEventKind::Message,
            Some("app_mention") => SlackEventKind::AppMention,
            _ => return Err(malformed_provider("Slack event kind is unsupported")),
        };
        let (action_source, action) =
            parse_slack_message(event_kind, text, bot_user_id, Vec::new())?;
        let content_digest = Digest::of_json(&json!({
            "messageId": &message_id,
            "text": text,
            "attachments": [],
        }))
        .map_err(|_| malformed_provider("Slack message intent cannot be canonicalized"))?;
        let job_id = stable_slack_id(
            "job",
            &[
                binding.provider.installation_id.as_str(),
                binding.conversation_id.as_str(),
                message_id.as_str(),
            ],
        )?;
        let correlation_id = stable_slack_id("correlation", &[job_id.as_str()])?;
        let conversation = ProviderConversation::private(
            binding.provider.clone(),
            binding.conversation_id.clone(),
            binding.provider_thread_id.clone(),
        );
        ProviderInboundEnvelope::new(
            job_id,
            self.delivery_id.clone(),
            message_id,
            correlation_id,
            received_at,
            provider_timestamp,
            RemotePrincipal::owner(binding.provider.clone(), user_id),
            conversation,
            action_source,
            action,
            content_digest,
        )
    }

    fn interactive_kind(&self) -> Result<SlackInteractiveKind, RadioError> {
        if self.kind != SlackSocketPayloadKind::Interactive {
            return Err(interaction_error("Slack payload is not interactive"));
        }
        match self.payload.get("type").and_then(Value::as_str) {
            Some("view_submission")
                if self
                    .payload
                    .pointer("/view/callback_id")
                    .and_then(Value::as_str)
                    == Some(STEER_MODAL_CALLBACK_ID) =>
            {
                Ok(SlackInteractiveKind::SteerSubmission)
            }
            Some("block_actions") => {
                let action_id = self
                    .payload
                    .get("actions")
                    .and_then(Value::as_array)
                    .filter(|actions| actions.len() == 1)
                    .and_then(|actions| actions[0].get("action_id"))
                    .and_then(Value::as_str)
                    .ok_or_else(|| interaction_error("Slack interaction has no action identity"))?;
                match action_id {
                    APPROVE_ACTION_ID | DENY_ACTION_ID => Ok(SlackInteractiveKind::Approval),
                    STEER_ACTION_ID => Ok(SlackInteractiveKind::SteerLauncher),
                    INTERRUPT_ACTION_ID => Ok(SlackInteractiveKind::Interrupt),
                    _ => Err(interaction_error(
                        "Slack interaction is not a controller-authored action",
                    )),
                }
            }
            _ => Err(interaction_error(
                "Slack interactive payload shape is unsupported",
            )),
        }
    }

    fn steer_modal_request(
        &self,
        binding: &RadioBinding,
    ) -> Result<(Zeroizing<String>, OpaqueRef), RadioError> {
        if self.interactive_kind()? != SlackInteractiveKind::SteerLauncher {
            return Err(interaction_error("Slack action is not the steer launcher"));
        }
        self.validate_block_action_binding(binding)?;
        let trigger_id = self
            .payload
            .get("trigger_id")
            .and_then(Value::as_str)
            .filter(|value| {
                (1..=512).contains(&value.len()) && !value.chars().any(char::is_control)
            })
            .ok_or_else(|| interaction_error("Slack steer action has no valid trigger"))?;
        let correlation = self.block_action_correlation()?;
        Ok((Zeroizing::new(trigger_id.to_owned()), correlation))
    }

    fn validate_block_action_binding(&self, binding: &RadioBinding) -> Result<RadioId, RadioError> {
        let api_app_id = json_id(&self.payload, "/api_app_id")?;
        let team_id = json_id(&self.payload, "/team/id")?;
        let user_id = json_id(&self.payload, "/user/id")?;
        let channel_id = json_id(&self.payload, "/container/channel_id")?;
        let thread_id = json_id(&self.payload, "/message/thread_ts")?;
        if api_app_id != binding.provider.application_id
            || team_id != binding.provider.tenant_id
            || user_id != binding.owner_user_id
            || channel_id != binding.conversation_id
            || thread_id != binding.provider_thread_id
        {
            return Err(interaction_error(
                "Slack interaction does not match the local Radio binding",
            ));
        }
        Ok(user_id)
    }

    fn block_action_correlation(&self) -> Result<OpaqueRef, RadioError> {
        OpaqueRef::new(
            self.payload
                .get("actions")
                .and_then(Value::as_array)
                .filter(|actions| actions.len() == 1)
                .and_then(|actions| actions[0].get("value"))
                .and_then(Value::as_str)
                .ok_or_else(|| interaction_error("Slack action has no correlation"))?
                .to_owned(),
        )
    }

    /// Normalize one fixed controller-authored action. Raw Slack Block Kit
    /// objects remain private to this adapter.
    pub fn normalize_interaction(
        &self,
        binding: &RadioBinding,
        received_at: RadioTimestamp,
    ) -> Result<ProviderInboundEnvelope, RadioError> {
        if self.interactive_kind()? == SlackInteractiveKind::SteerSubmission {
            return self.normalize_steer_submission(binding, received_at);
        }
        if self.kind != SlackSocketPayloadKind::Interactive
            || self.payload.get("type").and_then(Value::as_str) != Some("block_actions")
        {
            return Err(interaction_error(
                "Slack payload is not an approval interaction",
            ));
        }
        let user_id = self.validate_block_action_binding(binding)?;
        let actions = self
            .payload
            .get("actions")
            .and_then(Value::as_array)
            .filter(|actions| actions.len() == 1)
            .ok_or_else(|| interaction_error("Slack approval must contain one action"))?;
        let action = &actions[0];
        let action_id = action
            .get("action_id")
            .and_then(Value::as_str)
            .ok_or_else(|| interaction_error("Slack approval action has no identity"))?;
        let interaction_correlation_ref = self.block_action_correlation()?;
        let normalized_action = match action_id {
            APPROVE_ACTION_ID => InboundAction::InnerApprovalResponse {
                interaction_correlation_ref: interaction_correlation_ref.clone(),
                decision: ApprovalDecision::ApproveWithinFrozenPlan,
            },
            DENY_ACTION_ID => InboundAction::InnerApprovalResponse {
                interaction_correlation_ref: interaction_correlation_ref.clone(),
                decision: ApprovalDecision::Deny,
            },
            INTERRUPT_ACTION_ID => {
                InboundAction::interactive_interrupt(interaction_correlation_ref.clone())
            }
            _ => {
                return Err(interaction_error(
                    "Slack interaction is not a direct controller action",
                ));
            }
        };
        let controller_message_id = json_id(&self.payload, "/container/message_ts")?;
        let action_timestamp = RadioId::new(
            action
                .get("action_ts")
                .and_then(Value::as_str)
                .ok_or_else(|| interaction_error("Slack approval has no timestamp"))?
                .to_owned(),
        )?;
        let provider_timestamp = slack_timestamp(&action_timestamp)?;
        let content_digest = Digest::of_json(&json!({
            "controllerMessageId": &controller_message_id,
            "actionTimestamp": &action_timestamp,
            "actionId": action_id,
            "correlation": interaction_correlation_ref.as_str(),
        }))
        .map_err(|_| interaction_error("Slack approval cannot be canonicalized"))?;
        let job_id = stable_slack_id(
            "interaction",
            &[
                binding.provider.installation_id.as_str(),
                binding.conversation_id.as_str(),
                action_timestamp.as_str(),
            ],
        )?;
        let correlation_id = stable_slack_id("correlation", &[job_id.as_str()])?;
        ProviderInboundEnvelope::new(
            job_id,
            self.delivery_id.clone(),
            action_timestamp,
            correlation_id,
            received_at,
            provider_timestamp,
            RemotePrincipal::owner(binding.provider.clone(), user_id),
            ProviderConversation::private(
                binding.provider.clone(),
                binding.conversation_id.clone(),
                binding.provider_thread_id.clone(),
            ),
            ActionSource::ControllerAuthoredInteraction,
            normalized_action,
            content_digest,
        )
    }

    fn normalize_steer_submission(
        &self,
        binding: &RadioBinding,
        received_at: RadioTimestamp,
    ) -> Result<ProviderInboundEnvelope, RadioError> {
        if self.interactive_kind()? != SlackInteractiveKind::SteerSubmission {
            return Err(interaction_error("Slack payload is not a steer submission"));
        }
        let api_app_id = json_id(&self.payload, "/api_app_id")?;
        let team_id = json_id(&self.payload, "/team/id")?;
        let user_id = json_id(&self.payload, "/user/id")?;
        if api_app_id != binding.provider.application_id
            || team_id != binding.provider.tenant_id
            || user_id != binding.owner_user_id
        {
            return Err(interaction_error(
                "Slack steer submission does not match the local Radio binding",
            ));
        }
        let interaction_correlation_ref = OpaqueRef::new(
            self.payload
                .pointer("/view/private_metadata")
                .and_then(Value::as_str)
                .ok_or_else(|| interaction_error("Slack steer submission has no correlation"))?
                .to_owned(),
        )?;
        let text = BoundedText::new(
            self.payload
                .pointer("/view/state/values/spacesuit_radio_steer_input/spacesuit_radio_steer_text/value")
                .and_then(Value::as_str)
                .filter(|value| value.chars().count() <= MAX_STEER_MODAL_CHARACTERS)
                .ok_or_else(|| interaction_error("Slack steer text is outside its bound"))?
                .to_owned(),
        )?;
        let message_id = json_id(&self.payload, "/view/id")?;
        let content_digest = Digest::of_json(&json!({
            "messageId": &message_id,
            "correlation": interaction_correlation_ref.as_str(),
            "text": text.as_str(),
        }))
        .map_err(|_| interaction_error("Slack steer submission cannot be canonicalized"))?;
        let job_id = stable_slack_id(
            "interaction",
            &[
                binding.provider.installation_id.as_str(),
                binding.conversation_id.as_str(),
                message_id.as_str(),
            ],
        )?;
        let correlation_id = stable_slack_id("correlation", &[job_id.as_str()])?;
        ProviderInboundEnvelope::new(
            job_id,
            self.delivery_id.clone(),
            message_id,
            correlation_id,
            received_at.clone(),
            received_at,
            RemotePrincipal::owner(binding.provider.clone(), user_id),
            ProviderConversation::private(
                binding.provider.clone(),
                binding.conversation_id.clone(),
                binding.provider_thread_id.clone(),
            ),
            ActionSource::ControllerAuthoredInteraction,
            InboundAction::interactive_steer(text, interaction_correlation_ref),
            content_digest,
        )
    }
}

fn parse_socket_frame(text: &str) -> Result<SlackSocketFrame, RadioError> {
    if text.len() > MAX_SLACK_FRAME_BYTES {
        return Err(malformed_provider(
            "Slack Socket Mode frame exceeds its bound",
        ));
    }
    let value: Value = serde_json::from_str(text)
        .map_err(|_| malformed_provider("Slack Socket Mode frame is not JSON"))?;
    match value.get("type").and_then(Value::as_str) {
        Some("hello") => Ok(SlackSocketFrame::Hello {
            application_id: json_id(&value, "/connection_info/app_id")?,
        }),
        Some("disconnect") => Ok(SlackSocketFrame::Disconnect),
        Some(kind @ ("events_api" | "interactive")) => {
            let delivery_id = json_id(&value, "/envelope_id")?;
            let payload = value
                .get("payload")
                .cloned()
                .ok_or_else(|| malformed_provider("Slack Socket Mode delivery has no payload"))?;
            Ok(SlackSocketFrame::Delivery(SlackSocketDelivery {
                delivery_id,
                kind: if kind == "events_api" {
                    SlackSocketPayloadKind::EventsApi
                } else {
                    SlackSocketPayloadKind::Interactive
                },
                payload,
            }))
        }
        _ => Err(malformed_provider(
            "Slack Socket Mode frame kind is unsupported",
        )),
    }
}

enum ControllerBlocks<'a> {
    Approval(&'a OpaqueRef),
    Questions(&'a OpaqueRef),
    ActiveTurn {
        steer: &'a OpaqueRef,
        interrupt: &'a OpaqueRef,
    },
}

fn render_message_requests(envelope: &ProviderOutboundEnvelope) -> Result<Vec<Value>, RadioError> {
    let (text, notification_hint, interaction) = match &envelope.presentation {
        OutboundPresentation::Receipt { text }
        | OutboundPresentation::Progress { text }
        | OutboundPresentation::Final { text, .. }
        | OutboundPresentation::Failure { text }
        | OutboundPresentation::Rejection { text }
        | OutboundPresentation::Status { text } => {
            (text.as_str(), envelope.notification_hint, None)
        }
        OutboundPresentation::InnerApproval {
            interaction_correlation_ref,
            text,
        } => (
            text.as_str(),
            NotificationHint::Attention,
            Some(ControllerBlocks::Approval(interaction_correlation_ref)),
        ),
        OutboundPresentation::RequestUserInput {
            interaction_correlation_ref,
            ..
        } => (
            "Codex needs your input. Use the controller-authored interaction below.",
            NotificationHint::Attention,
            Some(ControllerBlocks::Questions(interaction_correlation_ref)),
        ),
        OutboundPresentation::ActiveTurn {
            text,
            steer_interaction_correlation_ref,
            interrupt_interaction_correlation_ref,
        } => (
            text.as_str(),
            NotificationHint::None,
            Some(ControllerBlocks::ActiveTurn {
                steer: steer_interaction_correlation_ref,
                interrupt: interrupt_interaction_correlation_ref,
            }),
        ),
    };
    let chunks = split_chars(text, MAX_SLACK_MESSAGE_CHARACTERS);
    let mut requests = Vec::with_capacity(chunks.len().max(1));
    let last_index = chunks.len().saturating_sub(1);
    for (index, chunk) in chunks.into_iter().enumerate() {
        let mut request = json!({
            "channel": envelope.conversation.conversation_id.as_str(),
            "thread_ts": envelope.conversation.thread_id.as_str(),
            "text": escape_slack_text(chunk),
            "mrkdwn": false,
            "unfurl_links": false,
            "unfurl_media": false,
            "link_names": false,
            "metadata": {
                "event_type": "spacesuit_radio_v1",
                "event_payload": {
                    "presentation_id": envelope.presentation_id.as_str(),
                    "attention": notification_hint == NotificationHint::Attention,
                }
            }
        });
        if index == last_index
            && let Some(interaction) = &interaction
        {
            request["blocks"] = match interaction {
                ControllerBlocks::Approval(correlation) => approval_blocks(text, correlation),
                ControllerBlocks::Questions(correlation) => question_launcher_blocks(correlation),
                ControllerBlocks::ActiveTurn { steer, interrupt } => {
                    active_turn_blocks(text, steer, interrupt)
                }
            };
        }
        requests.push(request);
    }
    Ok(requests)
}

fn render_binding_root_request(channel: &RadioId, text: &str) -> Result<Value, RadioError> {
    if text.is_empty() || text.chars().count() > MAX_SLACK_BLOCK_TEXT_CHARACTERS {
        return Err(malformed_provider(
            "Slack binding-root text is outside its fixed bound",
        ));
    }
    Ok(json!({
        "channel": channel.as_str(),
        "text": escape_slack_text(text),
        "mrkdwn": false,
        "unfurl_links": false,
        "unfurl_media": false,
        "link_names": false,
        "metadata": {
            "event_type": "spacesuit_radio_binding_v1",
            "event_payload": {"binding": "local-controller-owned"}
        }
    }))
}

fn approval_blocks(text: &str, correlation: &OpaqueRef) -> Value {
    json!([
        {
            "type": "section",
            "block_id": "spacesuit_radio_approval_text",
            "text": {
                "type": "plain_text",
                "text": prefix_chars(text, MAX_SLACK_BLOCK_TEXT_CHARACTERS),
                "emoji": false
            }
        },
        {
            "type": "actions",
            "block_id": "spacesuit_radio_approval_actions",
            "elements": [
                {
                    "type": "button",
                    "action_id": APPROVE_ACTION_ID,
                    "text": {"type": "plain_text", "text": "Approve", "emoji": false},
                    "style": "primary",
                    "value": correlation.as_str()
                },
                {
                    "type": "button",
                    "action_id": DENY_ACTION_ID,
                    "text": {"type": "plain_text", "text": "Deny", "emoji": false},
                    "style": "danger",
                    "value": correlation.as_str()
                }
            ]
        }
    ])
}

fn question_launcher_blocks(correlation: &OpaqueRef) -> Value {
    json!([
        {
            "type": "section",
            "block_id": "spacesuit_radio_question_text",
            "text": {
                "type": "plain_text",
                "text": "Codex needs structured input.",
                "emoji": false
            }
        },
        {
            "type": "actions",
            "block_id": "spacesuit_radio_question_actions",
            "elements": [{
                "type": "button",
                "action_id": QUESTION_ACTION_ID,
                "text": {"type": "plain_text", "text": "Answer questions", "emoji": false},
                "value": correlation.as_str()
            }]
        }
    ])
}

fn active_turn_blocks(
    text: &str,
    steer_correlation: &OpaqueRef,
    interrupt_correlation: &OpaqueRef,
) -> Value {
    json!([
        {
            "type": "section",
            "block_id": "spacesuit_radio_active_turn_text",
            "text": {
                "type": "plain_text",
                "text": prefix_chars(text, MAX_SLACK_BLOCK_TEXT_CHARACTERS),
                "emoji": false
            }
        },
        {
            "type": "actions",
            "block_id": "spacesuit_radio_active_turn_actions",
            "elements": [
                {
                    "type": "button",
                    "action_id": STEER_ACTION_ID,
                    "text": {"type": "plain_text", "text": "Steer", "emoji": false},
                    "value": steer_correlation.as_str()
                },
                {
                    "type": "button",
                    "action_id": INTERRUPT_ACTION_ID,
                    "text": {"type": "plain_text", "text": "Interrupt", "emoji": false},
                    "style": "danger",
                    "value": interrupt_correlation.as_str()
                }
            ]
        }
    ])
}

fn render_steer_modal_request(trigger_id: &str, correlation: &OpaqueRef) -> Value {
    json!({
        "trigger_id": trigger_id,
        "view": {
            "type": "modal",
            "callback_id": STEER_MODAL_CALLBACK_ID,
            "private_metadata": correlation.as_str(),
            "title": {"type": "plain_text", "text": "Steer Codex", "emoji": false},
            "submit": {"type": "plain_text", "text": "Steer", "emoji": false},
            "close": {"type": "plain_text", "text": "Cancel", "emoji": false},
            "blocks": [{
                "type": "input",
                "block_id": STEER_INPUT_BLOCK_ID,
                "label": {"type": "plain_text", "text": "Additional guidance", "emoji": false},
                "element": {
                    "type": "plain_text_input",
                    "action_id": STEER_INPUT_ACTION_ID,
                    "multiline": true,
                    "max_length": MAX_STEER_MODAL_CHARACTERS
                }
            }]
        }
    })
}

fn prefix_chars(value: &str, limit: usize) -> &str {
    value
        .char_indices()
        .nth(limit)
        .map_or(value, |(index, _)| &value[..index])
}

fn split_chars(value: &str, limit: usize) -> Vec<&str> {
    if value.is_empty() {
        return vec![""];
    }
    let mut values = Vec::new();
    let mut start = 0;
    let mut count = 0;
    for (index, _) in value.char_indices() {
        if count == limit {
            values.push(&value[start..index]);
            start = index;
            count = 0;
        }
        count += 1;
    }
    values.push(&value[start..]);
    values
}

fn slack_timestamp(value: &RadioId) -> Result<RadioTimestamp, RadioError> {
    let (seconds, fraction) = value
        .as_str()
        .split_once('.')
        .ok_or_else(|| malformed_provider("Slack message timestamp is malformed"))?;
    let seconds = seconds
        .parse::<i64>()
        .map_err(|_| malformed_provider("Slack message timestamp is malformed"))?;
    if fraction.is_empty()
        || fraction.len() > 9
        || !fraction.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(malformed_provider("Slack message timestamp is malformed"));
    }
    let nanoseconds = format!("{fraction:0<9}")
        .parse::<i32>()
        .map_err(|_| malformed_provider("Slack message timestamp is malformed"))?;
    let timestamp = jiff::Timestamp::new(seconds, nanoseconds)
        .map_err(|_| malformed_provider("Slack message timestamp is outside its bound"))?;
    RadioTimestamp::new(timestamp.to_string())
}

fn stable_slack_id(namespace: &str, components: &[&str]) -> Result<RadioId, RadioError> {
    let mut value = namespace.as_bytes().to_vec();
    for component in components {
        value.push(0);
        value.extend_from_slice(component.as_bytes());
    }
    let digest = Digest::of_bytes(&value);
    RadioId::new(format!("{namespace}:{}", &digest.as_str()[7..]))
}

fn json_id(value: &Value, pointer: &str) -> Result<RadioId, RadioError> {
    RadioId::new(
        value
            .pointer(pointer)
            .and_then(Value::as_str)
            .ok_or_else(|| malformed_provider("Slack response omitted an identity"))?
            .to_owned(),
    )
}

fn parse_scope_header(value: &str) -> Result<BTreeSet<String>, RadioError> {
    let values: Vec<_> = value.split(',').map(str::trim).collect();
    let scopes: BTreeSet<_> = values
        .iter()
        .filter(|scope| !scope.is_empty())
        .map(|scope| (*scope).to_owned())
        .collect();
    if scopes.is_empty()
        || scopes.len() != values.len()
        || scopes.iter().any(|scope| {
            scope.len() > 128
                || !scope.bytes().all(|byte| {
                    byte.is_ascii_lowercase()
                        || byte.is_ascii_digit()
                        || matches!(byte, b':' | b'.' | b'_' | b'-')
                })
        })
    {
        return Err(provider_error(
            RadioErrorCode::ProviderUnauthorized,
            false,
            "Slack reported malformed token scope metadata",
        ));
    }
    Ok(scopes)
}

fn ensure_scope_equality<const N: usize>(
    actual: &BTreeSet<String>,
    expected: &[&str; N],
) -> Result<(), RadioError> {
    let expected: BTreeSet<_> = expected.iter().map(|scope| (*scope).to_owned()).collect();
    if actual == &expected {
        Ok(())
    } else {
        Err(provider_error(
            RadioErrorCode::ProviderUnauthorized,
            false,
            "Slack token grants do not equal the frozen Radio scope set",
        ))
    }
}

fn validate_api_response(
    method: &'static str,
    value: Value,
    retry_after_seconds: Option<u64>,
) -> Result<Value, RadioError> {
    if value.get("ok").and_then(Value::as_bool) == Some(true) {
        return Ok(value);
    }
    let (code, retryable, message) = match value.get("error").and_then(Value::as_str) {
        Some("ratelimited" | "rate_limited") => (
            RadioErrorCode::ProviderRateLimit,
            true,
            "Slack rate-limited the Radio operation",
        ),
        Some(
            "invalid_auth"
            | "not_authed"
            | "account_inactive"
            | "token_revoked"
            | "token_expired"
            | "missing_scope"
            | "not_allowed_token_type",
        ) => (
            RadioErrorCode::ProviderUnauthorized,
            false,
            "Slack rejected the Radio credential or required scope",
        ),
        Some("access_denied" | "no_permission" | "posting_to_channel_denied") => (
            RadioErrorCode::ProviderUnauthorized,
            false,
            "Slack denied the Radio operation",
        ),
        Some("channel_not_found" | "invalid_channel" | "not_in_channel") => (
            RadioErrorCode::ProviderUnauthorized,
            false,
            "Slack denied the bound Radio conversation",
        ),
        Some("file_type_not_allowed") => (
            RadioErrorCode::ProviderAttachment,
            false,
            "Slack rejected the result file type",
        ),
        Some("file_upload_size_restricted" | "snippet_too_large") => (
            RadioErrorCode::ProviderAttachment,
            false,
            "Slack rejected the result file size",
        ),
        Some("file_uploads_disabled" | "file_uploads_except_images_disabled") => (
            RadioErrorCode::ProviderAttachment,
            false,
            "Slack workspace policy rejected the result file",
        ),
        Some("storage_limit_reached") => (
            RadioErrorCode::ProviderAttachment,
            false,
            "Slack file storage is full",
        ),
        Some("invalid_arguments") => (
            RadioErrorCode::Malformed,
            false,
            "Slack rejected invalid Radio API arguments",
        ),
        Some("missing_argument") => (
            RadioErrorCode::Malformed,
            false,
            "Slack reported a missing Radio API argument",
        ),
        Some("invalid_arg_name") => (
            RadioErrorCode::Malformed,
            false,
            "Slack rejected a Radio API argument name",
        ),
        Some("invalid_post_type" | "missing_post_type") => (
            RadioErrorCode::Malformed,
            false,
            "Slack rejected the Radio API content type",
        ),
        Some("invalid_charset") => (
            RadioErrorCode::Malformed,
            false,
            "Slack rejected the Radio API charset",
        ),
        Some("invalid_array_arg" | "invalid_form_data") => match method {
            "files.getUploadURLExternal" => (
                RadioErrorCode::Malformed,
                false,
                "Slack rejected result-upload request arguments",
            ),
            "files.completeUploadExternal" => (
                RadioErrorCode::Malformed,
                false,
                "Slack rejected result-completion request arguments",
            ),
            _ => (
                RadioErrorCode::Malformed,
                false,
                "Slack rejected malformed Radio API arguments",
            ),
        },
        Some("request_timeout" | "service_unavailable" | "internal_error" | "fatal_error") => (
            RadioErrorCode::ProviderUnavailable,
            true,
            "Slack could not complete the Radio operation",
        ),
        _ => (
            RadioErrorCode::ProviderUnavailable,
            true,
            "Slack API rejected the Radio operation",
        ),
    };
    if code == RadioErrorCode::ProviderRateLimit {
        Err(rate_limit_error(message, retry_after_seconds))
    } else {
        Err(provider_error(code, retryable, message))
    }
}

fn validate_history_api_response(
    value: Value,
    retry_after_seconds: Option<u64>,
) -> Result<Value, RadioError> {
    if value.get("ok").and_then(Value::as_bool) == Some(true) {
        return Ok(value);
    }
    if matches!(
        value.get("error").and_then(Value::as_str),
        Some(
            "access_denied"
                | "channel_not_found"
                | "ekm_access_denied"
                | "missing_scope"
                | "not_in_channel"
                | "restricted_action"
                | "thread_not_found"
        )
    ) {
        return Err(provider_error(
            RadioErrorCode::ProviderGap,
            false,
            "Slack history cannot prove continuity from the durable watermark",
        ));
    }
    validate_api_response("conversations.replies", value, retry_after_seconds)
}

fn validate_http_status(response: &ureq::http::Response<ureq::Body>) -> Result<(), RadioError> {
    let status = response.status().as_u16();
    let retry_after_seconds = if status == 429 {
        retry_after_seconds(response)?
    } else {
        None
    };
    validate_http_status_code(status, retry_after_seconds)
}

fn validate_http_status_code(
    status: u16,
    retry_after_seconds: Option<u64>,
) -> Result<(), RadioError> {
    match status {
        200..=299 => Ok(()),
        401 | 403 => Err(provider_error(
            RadioErrorCode::ProviderUnauthorized,
            false,
            "Slack rejected the HTTP authorization",
        )),
        429 => Err(rate_limit_error(
            "Slack rate-limited the HTTP operation",
            retry_after_seconds,
        )),
        _ => Err(provider_error(
            RadioErrorCode::ProviderUnavailable,
            true,
            "Slack HTTP operation failed",
        )),
    }
}

fn retry_after_seconds(
    response: &ureq::http::Response<ureq::Body>,
) -> Result<Option<u64>, RadioError> {
    let Some(value) = response.headers().get("retry-after") else {
        return Ok(None);
    };
    parse_retry_after_seconds(value.to_str().ok())
}

fn parse_retry_after_seconds(value: Option<&str>) -> Result<Option<u64>, RadioError> {
    let Some(value) = value else {
        return Ok(None);
    };
    let seconds = value
        .parse::<u64>()
        .ok()
        .filter(|seconds| (1..=MAX_SLACK_RETRY_AFTER_SECONDS).contains(seconds))
        .ok_or_else(|| {
            provider_error(
                RadioErrorCode::ProviderRateLimit,
                false,
                "Slack Retry-After is invalid or exceeds the local bound",
            )
        })?;
    Ok(Some(seconds))
}

fn map_http_error(error: ureq::Error) -> RadioError {
    let code = match error {
        ureq::Error::StatusCode(401 | 403) => RadioErrorCode::ProviderUnauthorized,
        ureq::Error::StatusCode(429) => RadioErrorCode::ProviderRateLimit,
        _ => RadioErrorCode::ProviderUnavailable,
    };
    provider_error(
        code,
        matches!(
            code,
            RadioErrorCode::ProviderRateLimit | RadioErrorCode::ProviderUnavailable
        ),
        "Slack HTTP operation failed",
    )
}

fn credential_store_error() -> RadioError {
    provider_error(
        RadioErrorCode::ProviderUnauthorized,
        false,
        "Slack credential store operation failed",
    )
}

fn malformed_provider(message: &'static str) -> RadioError {
    provider_error(RadioErrorCode::Malformed, false, message)
}

fn interaction_error(message: &'static str) -> RadioError {
    provider_error(RadioErrorCode::ProviderInteraction, false, message)
}

fn rate_limit_error(message: &'static str, retry_after_seconds: Option<u64>) -> RadioError {
    let error = provider_error(RadioErrorCode::ProviderRateLimit, true, message);
    match retry_after_seconds {
        Some(seconds) => error.with_retry_after_seconds(seconds),
        None => error,
    }
}

fn provider_error(code: RadioErrorCode, retryable: bool, message: &'static str) -> RadioError {
    RadioError::new(code, retryable, message)
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use spacesuit_core::configuration::Digest;

    use super::{
        SlackCredentials, SlackSocketFrame, ensure_scope_equality, normalize_history_messages,
        parse_retry_after_seconds, parse_scope_header, parse_socket_frame,
        render_binding_root_request, render_message_requests, render_steer_modal_request,
        validate_api_response, validate_history_api_response, validate_http_status_code,
    };
    use crate::{
        ApprovalDecision, BoundedText, ControllerLease, ControllerRole, InboundAction,
        LocalBindingTarget, NotificationHint, OpaqueRef, OutboundPresentation,
        ProviderConversation, ProviderHistoryItem, ProviderIdentity, ProviderOutboundEnvelope,
        ProviderReconciliation, RadioBinding, RadioErrorCode, RadioId, RadioTimestamp,
    };

    fn id(value: &str) -> RadioId {
        RadioId::new(value).unwrap()
    }

    #[test]
    fn binding_root_is_plain_top_level_controller_output() {
        let request = render_binding_root_request(&id("C123"), "Project <ready> & online").unwrap();
        assert_eq!(request["channel"], "C123");
        assert_eq!(request["text"], "Project &lt;ready&gt; &amp; online");
        assert!(request.get("thread_ts").is_none());
        assert_eq!(request["mrkdwn"], false);
    }

    fn binding() -> RadioBinding {
        RadioBinding::new(
            id("binding-1"),
            ProviderIdentity::slack(id("installation-1"), id("T123"), id("A123")),
            id("U123"),
            id("C123"),
            id("1700000000.000001"),
            LocalBindingTarget {
                project_id: id("project-1"),
                environment_id: id("environment-1"),
                primary_container_id: id("container-1"),
                stable_app_server_id: id("app-server-1"),
                app_server_process_generation: 1,
                plan_fingerprint: Digest::of_text("plan"),
                driver_compatibility_key: Digest::of_text("compatibility"),
            },
            None,
            ControllerLease::new(ControllerRole::Radio, 1).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn socket_event_normalizes_only_the_exact_bound_owner_thread() {
        let text = json!({
            "type": "events_api",
            "envelope_id": "delivery-1",
            "payload": {
                "api_app_id": "A123",
                "team_id": "T123",
                "event": {
                    "type": "message",
                    "user": "U123",
                    "channel": "C123",
                    "thread_ts": "1700000000.000001",
                    "ts": "1700000001.000002",
                    "text": "inspect the failure"
                }
            }
        })
        .to_string();
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&text).unwrap() else {
            panic!("expected a delivery");
        };
        let envelope = delivery
            .normalize_message(
                &binding(),
                &id("B123"),
                RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
            )
            .unwrap();
        assert_eq!(envelope.message_id, id("1700000001.000002"));

        let crossed = text.replace("\"U123\"", "\"U999\"");
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&crossed).unwrap() else {
            panic!("expected a delivery");
        };
        assert_eq!(
            delivery
                .normalize_message(
                    &binding(),
                    &id("B123"),
                    RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
                )
                .unwrap_err()
                .code,
            RadioErrorCode::Identity
        );
    }

    #[test]
    fn attachment_event_becomes_a_durable_intent_without_downloading() {
        let text = json!({
            "type": "events_api",
            "envelope_id": "delivery-file-1",
            "payload": {
                "api_app_id": "A123",
                "team_id": "T123",
                "event": {
                    "type": "message",
                    "subtype": "file_share",
                    "user": "U123",
                    "channel": "C123",
                    "thread_ts": "1700000000.000001",
                    "ts": "1700000002.000003",
                    "text": "inspect this",
                    "files": [{
                        "id": "F123",
                        "size": 12,
                        "mimetype": "text/plain",
                        "mode": "hosted",
                        "is_external": false,
                        "url_private_download": "https://files.slack.com/files-pri/T123-F123/content"
                    }]
                }
            }
        })
        .to_string();
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&text).unwrap() else {
            panic!("expected a delivery");
        };
        assert!(delivery.has_attachments());
        let intent = delivery
            .normalize_attachment_intent(
                &binding(),
                &id("B123"),
                RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
            )
            .unwrap();
        assert_eq!(intent.attachments.len(), 1);
        assert_eq!(intent.attachments[0].display_label, "attachment-1");
        assert_eq!(intent.attachments[0].declared_byte_length, 12);
        assert!(
            std::str::from_utf8(intent.provider_payload())
                .unwrap()
                .contains("url_private_download")
        );

        let control = text
            .replace("\"type\":\"message\"", "\"type\":\"app_mention\"")
            .replace("inspect this", "<@B123> status");
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&control).unwrap() else {
            panic!("expected a delivery");
        };
        let error = match delivery.normalize_attachment_intent(
            &binding(),
            &id("B123"),
            RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
        ) {
            Ok(_) => panic!("attachment-bearing control was accepted"),
            Err(error) => error,
        };
        assert_eq!(error.code, RadioErrorCode::Malformed);
    }

    #[test]
    fn pairing_accepts_only_one_original_private_channel_challenge() {
        let text = json!({
            "type": "events_api",
            "envelope_id": "delivery-pairing",
            "payload": {
                "api_app_id": "A123",
                "team_id": "T123",
                "is_ext_shared_channel": false,
                "event": {
                    "type": "message",
                    "channel_type": "group",
                    "user": "U123",
                    "channel": "C123",
                    "ts": "1700000001.000002",
                    "text": "ABCDEFGH2345"
                }
            }
        })
        .to_string();
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&text).unwrap() else {
            panic!("expected a delivery");
        };
        let candidate = delivery
            .normalize_pairing_candidate(&id("T123"), &id("A123"), "ABCDEFGH2345")
            .unwrap();
        assert_eq!(candidate.owner_user_id, id("U123"));
        assert_eq!(candidate.conversation_id, id("C123"));

        let shared = text.replace(
            "\"is_ext_shared_channel\":false",
            "\"is_ext_shared_channel\":true",
        );
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&shared).unwrap() else {
            panic!("expected a delivery");
        };
        assert!(
            delivery
                .normalize_pairing_candidate(&id("T123"), &id("A123"), "ABCDEFGH2345")
                .is_err()
        );
    }

    #[test]
    fn outbound_text_is_inert_bounded_and_thread_bound() {
        let binding = binding();
        let envelope = ProviderOutboundEnvelope::new(
            id("presentation-1"),
            id("job-1"),
            None,
            id("correlation-1"),
            ProviderConversation::private(
                binding.provider,
                binding.conversation_id,
                binding.provider_thread_id,
            ),
            OutboundPresentation::Status {
                text: BoundedText::new(format!("<@U999> @here {}", "x".repeat(40_000))).unwrap(),
            },
            NotificationHint::Attention,
        )
        .unwrap();
        let requests = render_message_requests(&envelope).unwrap();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0]["channel"], "C123");
        assert_eq!(requests[0]["thread_ts"], "1700000000.000001");
        assert!(
            requests[0]["text"]
                .as_str()
                .unwrap()
                .contains("&lt;@U999&gt;")
        );
        assert!(
            requests[0]["text"]
                .as_str()
                .unwrap()
                .contains("@\u{200b}here")
        );
        assert_eq!(requests[0]["unfurl_links"], false);
    }

    #[test]
    fn approval_blocks_are_fixed_and_only_the_bound_owner_response_normalizes() {
        let binding = binding();
        let correlation = OpaqueRef::new("signed-correlation-1234567890").unwrap();
        let envelope = ProviderOutboundEnvelope::new(
            id("presentation-approval"),
            id("job-approval"),
            Some(id("command-approval")),
            id("correlation-approval"),
            ProviderConversation::private(
                binding.provider.clone(),
                binding.conversation_id.clone(),
                binding.provider_thread_id.clone(),
            ),
            OutboundPresentation::InnerApproval {
                interaction_correlation_ref: correlation.clone(),
                text: BoundedText::new("Codex requests a bounded action.").unwrap(),
            },
            NotificationHint::Attention,
        )
        .unwrap();
        let requests = render_message_requests(&envelope).unwrap();
        assert_eq!(requests.len(), 1);
        assert!(
            requests[0]["metadata"]["event_payload"]
                .get("job_id")
                .is_none()
        );
        assert_eq!(
            requests[0]["blocks"][1]["elements"][0]["action_id"],
            "spacesuit_radio_approve"
        );
        assert_eq!(
            requests[0]["blocks"][1]["elements"][0]["value"],
            correlation.as_str()
        );

        let text = json!({
            "type": "interactive",
            "envelope_id": "delivery-approval",
            "payload": {
                "type": "block_actions",
                "api_app_id": "A123",
                "team": {"id": "T123"},
                "user": {"id": "U123"},
                "container": {
                    "channel_id": "C123",
                    "message_ts": "1700000002.000003"
                },
                "message": {"thread_ts": "1700000000.000001"},
                "actions": [{
                    "action_id": "spacesuit_radio_approve",
                    "action_ts": "1700000003.000004",
                    "value": correlation.as_str()
                }]
            }
        })
        .to_string();
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&text).unwrap() else {
            panic!("expected a delivery");
        };
        let normalized = delivery
            .normalize_interaction(
                &binding,
                RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
            )
            .unwrap();
        assert_eq!(normalized.message_id.as_str(), "1700000003.000004");
        assert!(matches!(
            normalized.action,
            InboundAction::InnerApprovalResponse {
                decision: ApprovalDecision::ApproveWithinFrozenPlan,
                ..
            }
        ));

        let crossed = text.replace("\"U123\"", "\"U999\"");
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&crossed).unwrap() else {
            panic!("expected a delivery");
        };
        assert_eq!(
            delivery
                .normalize_interaction(
                    &binding,
                    RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
                )
                .unwrap_err()
                .code,
            RadioErrorCode::ProviderInteraction
        );
    }

    #[test]
    fn active_turn_controls_are_fixed_and_normalize_only_their_signed_correlations() {
        let binding = binding();
        let steer_correlation = OpaqueRef::new("signed-steer-correlation-1234567890").unwrap();
        let interrupt_correlation =
            OpaqueRef::new("signed-interrupt-correlation-1234567890").unwrap();
        let envelope = ProviderOutboundEnvelope::new(
            id("presentation-active"),
            id("job-active"),
            Some(id("command-active")),
            id("correlation-active"),
            ProviderConversation::private(
                binding.provider.clone(),
                binding.conversation_id.clone(),
                binding.provider_thread_id.clone(),
            ),
            OutboundPresentation::ActiveTurn {
                text: BoundedText::new("Working...").unwrap(),
                steer_interaction_correlation_ref: steer_correlation.clone(),
                interrupt_interaction_correlation_ref: interrupt_correlation.clone(),
            },
            NotificationHint::None,
        )
        .unwrap();
        let requests = render_message_requests(&envelope).unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(
            requests[0]["blocks"][1]["elements"][0]["action_id"],
            "spacesuit_radio_steer"
        );
        assert_eq!(
            requests[0]["blocks"][1]["elements"][0]["value"],
            steer_correlation.as_str()
        );
        assert_eq!(
            requests[0]["blocks"][1]["elements"][1]["action_id"],
            "spacesuit_radio_interrupt"
        );
        assert_eq!(
            requests[0]["blocks"][1]["elements"][1]["value"],
            interrupt_correlation.as_str()
        );

        let interrupt = json!({
            "type": "interactive",
            "envelope_id": "delivery-interrupt",
            "payload": {
                "type": "block_actions",
                "api_app_id": "A123",
                "team": {"id": "T123"},
                "user": {"id": "U123"},
                "container": {
                    "channel_id": "C123",
                    "message_ts": "1700000002.000003"
                },
                "message": {"thread_ts": "1700000000.000001"},
                "actions": [{
                    "action_id": "spacesuit_radio_interrupt",
                    "action_ts": "1700000003.000004",
                    "value": interrupt_correlation.as_str()
                }]
            }
        })
        .to_string();
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&interrupt).unwrap() else {
            panic!("expected an interrupt delivery");
        };
        let normalized = delivery
            .normalize_interaction(
                &binding,
                RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
            )
            .unwrap();
        assert_eq!(normalized.message_id.as_str(), "1700000003.000004");
        let replay = interrupt
            .replace("delivery-interrupt", "delivery-interrupt-replay")
            .replace("1700000003.000004", "1700000004.000005");
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&replay).unwrap() else {
            panic!("expected an interrupt replay delivery");
        };
        let replay_normalized = delivery
            .normalize_interaction(
                &binding,
                RadioTimestamp::new("2026-08-23T18:00:01Z").unwrap(),
            )
            .unwrap();
        assert_eq!(replay_normalized.message_id.as_str(), "1700000004.000005");
        assert_ne!(replay_normalized.message_id, normalized.message_id);
        assert_ne!(replay_normalized.job_id, normalized.job_id);
        assert!(matches!(
            normalized.action,
            InboundAction::Interrupt {
                interaction_correlation_ref: Some(correlation)
            } if correlation == interrupt_correlation
        ));

        let launcher = json!({
            "type": "interactive",
            "envelope_id": "delivery-steer-launcher",
            "payload": {
                "type": "block_actions",
                "api_app_id": "A123",
                "team": {"id": "T123"},
                "user": {"id": "U123"},
                "trigger_id": "12345.67890.steer",
                "container": {
                    "channel_id": "C123",
                    "message_ts": "1700000002.000003"
                },
                "message": {"thread_ts": "1700000000.000001"},
                "actions": [{
                    "action_id": "spacesuit_radio_steer",
                    "action_ts": "1700000003.000005",
                    "value": steer_correlation.as_str()
                }]
            }
        })
        .to_string();
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&launcher).unwrap() else {
            panic!("expected a steer launcher delivery");
        };
        let (trigger, correlation) = delivery.steer_modal_request(&binding).unwrap();
        assert_eq!(trigger.as_str(), "12345.67890.steer");
        assert_eq!(correlation, steer_correlation);
        let modal = render_steer_modal_request(trigger.as_str(), &correlation);
        assert_eq!(modal["view"]["callback_id"], "spacesuit_radio_steer_modal");
        assert_eq!(modal["view"]["private_metadata"], correlation.as_str());
        assert_eq!(
            modal["view"]["blocks"][0]["element"]["action_id"],
            "spacesuit_radio_steer_text"
        );

        let submission = json!({
            "type": "interactive",
            "envelope_id": "delivery-steer-submission",
            "payload": {
                "type": "view_submission",
                "api_app_id": "A123",
                "team": {"id": "T123"},
                "user": {"id": "U123"},
                "view": {
                    "id": "V123",
                    "callback_id": "spacesuit_radio_steer_modal",
                    "private_metadata": steer_correlation.as_str(),
                    "state": {"values": {
                        "spacesuit_radio_steer_input": {
                            "spacesuit_radio_steer_text": {
                                "type": "plain_text_input",
                                "value": "Focus on the failing test."
                            }
                        }
                    }}
                }
            }
        })
        .to_string();
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&submission).unwrap() else {
            panic!("expected a steer submission delivery");
        };
        let normalized = delivery
            .normalize_interaction(
                &binding,
                RadioTimestamp::new("2026-08-23T18:00:01Z").unwrap(),
            )
            .unwrap();
        assert!(matches!(
            normalized.action,
            InboundAction::Steer {
                text,
                interaction_correlation_ref: Some(correlation)
            } if text.as_str() == "Focus on the failing test." && correlation == steer_correlation
        ));
    }

    #[test]
    fn credentials_never_render_their_secret_values() {
        let credentials = SlackCredentials::new(
            ["xapp", "test-placeholder"].join("-"),
            ["xoxb", "test-placeholder"].join("-"),
        )
        .unwrap();
        let rendered = format!("{credentials:?}");
        assert!(rendered.contains("[REDACTED]"));
        assert!(!rendered.contains("1234567890123456"));
    }

    #[test]
    fn provider_scope_metadata_requires_exact_well_formed_set_equality() {
        let scopes = parse_scope_header(
            "groups:history,app_mentions:read,chat:write,files:read,files:write",
        )
        .unwrap();
        ensure_scope_equality(&scopes, &crate::BOT_TOKEN_SCOPES).unwrap();
        assert!(parse_scope_header("").is_err());
        assert!(parse_scope_header("chat:write,chat:write").is_err());
        assert!(parse_scope_header("chat:write,admin").is_ok());
        assert!(ensure_scope_equality(&scopes, &["chat:write"]).is_err());
    }

    #[test]
    fn bounded_history_normalization_requires_anchor_and_preserves_provider_order() {
        let messages = vec![
            json!({
                "type": "message",
                "user": "B123",
                "bot_id": "BOT123",
                "text": "binding root",
                "ts": "1700000000.000001"
            }),
            json!({
                "type": "message",
                "user": "U123",
                "text": "first owner prompt",
                "thread_ts": "1700000000.000001",
                "ts": "1700000001.000002"
            }),
            json!({
                "type": "message",
                "user": "U999",
                "text": "not the owner",
                "thread_ts": "1700000000.000001",
                "ts": "1700000002.000003"
            }),
            json!({
                "type": "message",
                "user": "U123",
                "text": "second owner prompt",
                "thread_ts": "1700000000.000001",
                "ts": "1700000003.000004"
            }),
            json!({
                "type": "message",
                "subtype": "file_share",
                "user": "U123",
                "text": "owner attachment",
                "thread_ts": "1700000000.000001",
                "ts": "1700000004.000005",
                "files": [{
                    "id": "F123",
                    "size": 12,
                    "mimetype": "text/plain",
                    "mode": "hosted",
                    "is_external": false,
                    "url_private_download": "https://files.slack.com/files-pri/T123-F123/content"
                }]
            }),
        ];
        let ProviderReconciliation::Complete { items, watermark } = normalize_history_messages(
            messages,
            &binding(),
            &id("B123"),
            &id("1700000000.000001"),
            RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
        )
        .unwrap() else {
            panic!("contiguous history was reported as a gap");
        };
        assert_eq!(items.len(), 3);
        let ProviderHistoryItem::Delivery(first) = &items[0] else {
            panic!("first history item was not a message");
        };
        let ProviderHistoryItem::Delivery(second) = &items[1] else {
            panic!("second history item was not a message");
        };
        let ProviderHistoryItem::AttachmentIntent(attachment) = &items[2] else {
            panic!("third history item was not an attachment");
        };
        assert_eq!(first.message_id, id("1700000001.000002"));
        assert_eq!(second.message_id, id("1700000003.000004"));
        assert_eq!(attachment.message_id, id("1700000004.000005"));
        assert_eq!(watermark.unwrap().message_id, id("1700000004.000005"));
    }

    #[test]
    fn missing_or_conflicting_history_anchor_is_a_closed_gap() {
        let missing = normalize_history_messages(
            vec![json!({
                "type": "message",
                "user": "U123",
                "text": "later",
                "thread_ts": "1700000000.000001",
                "ts": "1700000001.000002"
            })],
            &binding(),
            &id("B123"),
            &id("1700000000.000001"),
            RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
        )
        .unwrap();
        assert!(matches!(missing, ProviderReconciliation::Gap));

        let conflicting = normalize_history_messages(
            vec![
                json!({"type":"message","user":"B123","bot_id":"BOT123","text":"a","ts":"1700000000.000001"}),
                json!({"type":"message","user":"B123","bot_id":"BOT123","text":"b","ts":"1700000000.000001"}),
            ],
            &binding(),
            &id("B123"),
            &id("1700000000.000001"),
            RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
        )
        .unwrap();
        assert!(matches!(conflicting, ProviderReconciliation::Gap));
    }

    #[test]
    fn history_permission_and_retention_failures_have_a_non_retryable_gap_code() {
        for code in ["missing_scope", "not_in_channel", "thread_not_found"] {
            let error = validate_history_api_response(json!({"ok": false, "error": code}), None)
                .unwrap_err();
            assert_eq!(error.code, RadioErrorCode::ProviderGap);
            assert!(!error.retryable);
        }
    }

    #[test]
    fn retry_after_is_bounded_and_preserved_on_rate_limits() {
        assert_eq!(parse_retry_after_seconds(None).unwrap(), None);
        assert_eq!(parse_retry_after_seconds(Some("1")).unwrap(), Some(1));
        assert_eq!(parse_retry_after_seconds(Some("3600")).unwrap(), Some(3600));
        for invalid in ["0", "3601", "later", " 5"] {
            let error = parse_retry_after_seconds(Some(invalid)).unwrap_err();
            assert_eq!(error.code, RadioErrorCode::ProviderRateLimit);
            assert!(!error.retryable);
        }

        let error = validate_http_status_code(429, Some(17)).unwrap_err();
        assert_eq!(error.code, RadioErrorCode::ProviderRateLimit);
        assert!(error.retryable);
        assert_eq!(error.retry_after_seconds(), Some(17));

        let error = validate_api_response(
            "chat.postMessage",
            json!({"ok": false, "error": "ratelimited"}),
            Some(23),
        )
        .unwrap_err();
        assert_eq!(error.code, RadioErrorCode::ProviderRateLimit);
        assert_eq!(error.retry_after_seconds(), Some(23));
    }

    #[test]
    fn http_statuses_keep_retryability_typed() {
        validate_http_status_code(200, None).unwrap();
        let unauthorized = validate_http_status_code(401, None).unwrap_err();
        assert_eq!(unauthorized.code, RadioErrorCode::ProviderUnauthorized);
        assert!(!unauthorized.retryable);
        let unavailable = validate_http_status_code(503, None).unwrap_err();
        assert_eq!(unavailable.code, RadioErrorCode::ProviderUnavailable);
        assert!(unavailable.retryable);
    }
}
