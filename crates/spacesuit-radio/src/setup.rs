use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use spacesuit_core::configuration::Digest;

use crate::{
    ProviderHealthState, ProviderIdentity, RadioError, RadioErrorCode, RadioId, RadioTimestamp,
};

pub const SLACK_DISCLOSURE_VERSION: &str = "slack-radio-plaintext-v1";
const SETUP_VERSION: &str = "spacesuit.radio-setup/v1";
const SETUP_FILE: &str = "setup.json";
const MAX_SETUP_BYTES: u64 = 64 * 1024;
const PAIRING_TTL_SECONDS: i64 = 5 * 60;
const SERVICE_HEARTBEAT_GRACE_SECONDS: i64 = 6;
const SETUP_LOCK_WAIT: Duration = Duration::from_secs(1);
const SETUP_LOCK_RETRY: Duration = Duration::from_millis(5);
const CHALLENGE_ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RadioPairingCandidate {
    pub provider: ProviderIdentity,
    pub owner_user_id: RadioId,
    pub conversation_id: RadioId,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RadioPairingIntent {
    pub intent_id: RadioId,
    pub challenge: String,
    pub expires_at: RadioTimestamp,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub candidate: Option<RadioPairingCandidate>,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RadioPairing {
    pub pairing_id: RadioId,
    pub provider: ProviderIdentity,
    pub owner_user_id: RadioId,
    pub conversation_id: RadioId,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RadioHostConfiguration {
    version: String,
    pub enabled: bool,
    pub disclosure_version: String,
    pub app_credential_handle_id: RadioId,
    pub bot_credential_handle_id: RadioId,
    #[serde(default)]
    pub start_at_login: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pairing_intent: Option<RadioPairingIntent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pairing: Option<RadioPairing>,
    #[serde(default)]
    pub service: RadioServiceState,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RadioServiceState {
    pub generation: u64,
    pub desired_running: bool,
    pub panic_locked: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub process_id: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heartbeat_at: Option<RadioTimestamp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_error_code: Option<String>,
    #[serde(default)]
    pub provider_state: ProviderHealthState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_state_at: Option<RadioTimestamp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_retry_after_seconds: Option<u64>,
}

impl RadioHostConfiguration {
    pub fn enabled(
        app_credential_handle_id: RadioId,
        bot_credential_handle_id: RadioId,
        disclosure_version: impl Into<String>,
    ) -> Result<Self, RadioError> {
        let value = Self {
            version: SETUP_VERSION.to_owned(),
            enabled: true,
            disclosure_version: disclosure_version.into(),
            app_credential_handle_id,
            bot_credential_handle_id,
            start_at_login: false,
            pairing_intent: None,
            pairing: None,
            service: RadioServiceState {
                provider_state: ProviderHealthState::Offline,
                ..RadioServiceState::default()
            },
        };
        value.validate()?;
        Ok(value)
    }

    pub fn validate(&self) -> Result<(), RadioError> {
        if self.version != SETUP_VERSION
            || self.disclosure_version != SLACK_DISCLOSURE_VERSION
            || self.app_credential_handle_id == self.bot_credential_handle_id
            || (self.start_at_login && !self.enabled)
            || (self.service.desired_running && !self.enabled)
            || (self.service.panic_locked && self.enabled)
            || (self.service.process_id.is_some() && !self.service.desired_running)
            || self.service.process_id == Some(0)
            || self
                .service
                .last_error_code
                .as_ref()
                .is_some_and(|value| !valid_error_code(value))
            || (!self.enabled && self.service.provider_state != ProviderHealthState::Disabled)
            || self
                .service
                .provider_retry_after_seconds
                .is_some_and(|seconds| {
                    self.service.provider_state != ProviderHealthState::RateLimited
                        || !(1..=3_600).contains(&seconds)
                })
            || self.pairing_intent.as_ref().is_some_and(|intent| {
                intent.challenge.len() != 12
                    || !intent
                        .challenge
                        .bytes()
                        .all(|byte| CHALLENGE_ALPHABET.contains(&byte))
            })
        {
            return Err(setup_error(
                RadioErrorCode::InvalidState,
                "Radio setup is contradictory or unsupported",
            ));
        }
        Ok(())
    }

    pub fn begin_pairing(
        &mut self,
        observed_at: &RadioTimestamp,
    ) -> Result<&RadioPairingIntent, RadioError> {
        let mut random = [0_u8; 20];
        getrandom::getrandom(&mut random)
            .map_err(|_| storage("Radio pairing randomness is unavailable"))?;
        let challenge: String = random[..12]
            .iter()
            .map(|byte| CHALLENGE_ALPHABET[usize::from(*byte) % CHALLENGE_ALPHABET.len()] as char)
            .collect();
        let intent_id = RadioId::new(format!(
            "pair-intent-{}",
            random[12..]
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        ))?;
        let expires_at = RadioTimestamp::new(
            (observed_at.instant() + jiff::SignedDuration::from_secs(PAIRING_TTL_SECONDS))
                .to_string(),
        )?;
        self.pairing_intent = Some(RadioPairingIntent {
            intent_id,
            challenge,
            expires_at,
            candidate: None,
        });
        Ok(self
            .pairing_intent
            .as_ref()
            .expect("new pairing intent remains present"))
    }

    pub fn record_pairing_candidate(
        &mut self,
        intent_id: &RadioId,
        candidate: RadioPairingCandidate,
        observed_at: &RadioTimestamp,
    ) -> Result<(), RadioError> {
        let intent = self.pairing_intent.as_mut().ok_or_else(|| {
            setup_error(RadioErrorCode::InvalidState, "no Radio pairing is pending")
        })?;
        if &intent.intent_id != intent_id || observed_at > &intent.expires_at {
            return Err(setup_error(
                RadioErrorCode::Expired,
                "Radio pairing intent is stale or expired",
            ));
        }
        match &intent.candidate {
            Some(existing) if existing == &candidate => Ok(()),
            Some(_) => Err(setup_error(
                RadioErrorCode::Conflict,
                "Radio pairing observed more than one candidate",
            )),
            None => {
                intent.candidate = Some(candidate);
                Ok(())
            }
        }
    }

    pub fn confirm_pairing(
        &mut self,
        intent_id: &RadioId,
        observed_at: &RadioTimestamp,
    ) -> Result<RadioPairing, RadioError> {
        let intent = self.pairing_intent.as_ref().ok_or_else(|| {
            setup_error(RadioErrorCode::InvalidState, "no Radio pairing is pending")
        })?;
        if &intent.intent_id != intent_id || observed_at > &intent.expires_at {
            return Err(setup_error(
                RadioErrorCode::Expired,
                "Radio pairing intent is stale or expired",
            ));
        }
        let candidate = intent.candidate.clone().ok_or_else(|| {
            setup_error(
                RadioErrorCode::InvalidState,
                "Radio pairing has no observed candidate",
            )
        })?;
        let digest = Digest::of_json(&serde_json::json!({
            "provider": &candidate.provider,
            "owner": &candidate.owner_user_id,
            "conversation": &candidate.conversation_id,
        }))
        .map_err(|_| integrity("Radio pairing identity could not be canonicalized"))?;
        let pairing = RadioPairing {
            pairing_id: RadioId::new(format!("pairing-{}", &digest.as_str()[7..31]))?,
            provider: candidate.provider,
            owner_user_id: candidate.owner_user_id,
            conversation_id: candidate.conversation_id,
        };
        self.pairing_intent = None;
        self.pairing = Some(pairing.clone());
        Ok(pairing)
    }

    #[must_use]
    pub const fn pairing(&self) -> Option<&RadioPairing> {
        self.pairing.as_ref()
    }

    pub fn request_start(&mut self) -> Result<u64, RadioError> {
        if !self.enabled || self.service.panic_locked {
            return Err(setup_error(
                RadioErrorCode::Disabled,
                "Radio must be locally enabled before it can start",
            ));
        }
        self.service.generation = self.service.generation.checked_add(1).ok_or_else(|| {
            setup_error(
                RadioErrorCode::Conflict,
                "Radio service generation overflowed",
            )
        })?;
        self.service.desired_running = true;
        self.service.process_id = None;
        self.service.heartbeat_at = None;
        self.service.last_error_code = None;
        self.service.provider_state = ProviderHealthState::Connecting;
        self.service.provider_state_at = None;
        self.service.provider_retry_after_seconds = None;
        Ok(self.service.generation)
    }

    pub fn record_service_process(
        &mut self,
        generation: u64,
        process_id: u32,
        observed_at: RadioTimestamp,
    ) -> Result<(), RadioError> {
        if generation != self.service.generation
            || !self.service.desired_running
            || !self.enabled
            || self.service.panic_locked
            || process_id == 0
        {
            return Err(setup_error(
                RadioErrorCode::Lease,
                "Radio service process does not hold the current local generation",
            ));
        }
        self.service.process_id = Some(process_id);
        self.service.heartbeat_at = Some(observed_at.clone());
        self.service.provider_state = ProviderHealthState::Connecting;
        self.service.provider_state_at = Some(observed_at);
        self.service.provider_retry_after_seconds = None;
        Ok(())
    }

    pub fn record_service_heartbeat(
        &mut self,
        generation: u64,
        process_id: u32,
        observed_at: RadioTimestamp,
    ) -> Result<(), RadioError> {
        if generation != self.service.generation
            || self.service.process_id != Some(process_id)
            || !self.service.desired_running
            || !self.enabled
            || self.service.panic_locked
        {
            return Err(setup_error(
                RadioErrorCode::Lease,
                "Radio service heartbeat is stale",
            ));
        }
        self.service.heartbeat_at = Some(observed_at);
        Ok(())
    }

    pub fn record_provider_health(
        &mut self,
        generation: u64,
        process_id: u32,
        state: ProviderHealthState,
        observed_at: RadioTimestamp,
        error_code: Option<&str>,
        retry_after_seconds: Option<u64>,
    ) -> Result<(), RadioError> {
        if generation != self.service.generation
            || self.service.process_id != Some(process_id)
            || !self.service.desired_running
            || !self.enabled
            || self.service.panic_locked
            || state == ProviderHealthState::Disabled
            || error_code.is_some_and(|value| !valid_error_code(value))
            || retry_after_seconds.is_some_and(|seconds| {
                state != ProviderHealthState::RateLimited || !(1..=3_600).contains(&seconds)
            })
        {
            return Err(setup_error(
                RadioErrorCode::Lease,
                "Radio provider health does not hold the current local generation",
            ));
        }
        self.service.provider_state = state;
        self.service.provider_state_at = Some(observed_at);
        self.service.provider_retry_after_seconds = retry_after_seconds;
        self.service.last_error_code = error_code.map(str::to_owned);
        self.validate()
    }

    pub fn request_stop(&mut self) -> Result<u64, RadioError> {
        self.stop_with_state(false, self.enabled)
    }

    pub fn disable(&mut self) -> Result<u64, RadioError> {
        self.start_at_login = false;
        self.stop_with_state(false, false)
    }

    pub fn panic_lock(&mut self) -> Result<u64, RadioError> {
        self.start_at_login = false;
        self.stop_with_state(true, false)
    }

    pub fn reenable(&mut self, start_at_login: bool) {
        self.enabled = true;
        self.start_at_login = start_at_login;
        self.service.panic_locked = false;
        self.service.desired_running = false;
        self.service.process_id = None;
        self.service.heartbeat_at = None;
        self.service.last_error_code = None;
        self.service.provider_state = ProviderHealthState::Offline;
        self.service.provider_state_at = None;
        self.service.provider_retry_after_seconds = None;
    }

    pub fn configure_start_at_login(&mut self, enabled: bool) -> Result<(), RadioError> {
        if enabled && !self.enabled {
            return Err(setup_error(
                RadioErrorCode::Disabled,
                "login autostart requires locally enabled Radio",
            ));
        }
        self.start_at_login = enabled;
        self.validate()
    }

    pub fn record_service_exit(
        &mut self,
        generation: u64,
        error_code: Option<&str>,
    ) -> Result<(), RadioError> {
        if generation != self.service.generation {
            return Ok(());
        }
        self.service.desired_running = false;
        self.service.process_id = None;
        self.service.heartbeat_at = None;
        self.service.last_error_code = error_code.map(str::to_owned);
        self.service.provider_state = if !self.enabled {
            ProviderHealthState::Disabled
        } else if error_code == Some(RadioErrorCode::ProviderUnauthorized.as_str()) {
            ProviderHealthState::Unauthorized
        } else {
            ProviderHealthState::Offline
        };
        self.service.provider_retry_after_seconds = None;
        self.validate()
    }

    #[must_use]
    pub fn service_healthy(&self, observed_at: &RadioTimestamp) -> bool {
        self.enabled
            && !self.service.panic_locked
            && self.service.desired_running
            && self.service.process_id.is_some()
            && self.service.heartbeat_at.as_ref().is_some_and(|heartbeat| {
                observed_at >= heartbeat
                    && observed_at.instant()
                        <= heartbeat.instant()
                            + jiff::SignedDuration::from_secs(SERVICE_HEARTBEAT_GRACE_SECONDS)
            })
    }

    fn stop_with_state(&mut self, panic_locked: bool, enabled: bool) -> Result<u64, RadioError> {
        self.service.generation = self.service.generation.checked_add(1).ok_or_else(|| {
            setup_error(
                RadioErrorCode::Conflict,
                "Radio service generation overflowed",
            )
        })?;
        self.enabled = enabled;
        self.service.desired_running = false;
        self.service.panic_locked = panic_locked;
        self.service.process_id = None;
        self.service.heartbeat_at = None;
        self.service.last_error_code = None;
        self.service.provider_state = if enabled {
            ProviderHealthState::Offline
        } else {
            ProviderHealthState::Disabled
        };
        self.service.provider_state_at = None;
        self.service.provider_retry_after_seconds = None;
        Ok(self.service.generation)
    }
}

fn valid_error_code(value: &str) -> bool {
    value.starts_with("RAD_")
        && value.len() <= 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
}

pub struct RadioSetupStore {
    root: PathBuf,
}

impl RadioSetupStore {
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, RadioError> {
        let root = root.into();
        if !root.is_absolute() {
            return Err(storage("Radio setup root must be absolute"));
        }
        inspect_directory(&root)?;
        Ok(Self { root })
    }

    pub fn read(&self) -> Result<Option<RadioHostConfiguration>, RadioError> {
        inspect_directory(&self.root)?;
        if !self.root.exists() {
            return Ok(None);
        }
        let lock = setup_lock(&self.root)?;
        let result = self.read_unlocked();
        lock.unlock()
            .map_err(|_| storage("Radio setup lock could not be released"))?;
        result
    }

    pub fn write(&self, value: &RadioHostConfiguration) -> Result<(), RadioError> {
        value.validate()?;
        ensure_directory(&self.root)?;
        let lock = setup_lock(&self.root)?;
        let result = self.write_unlocked(value);
        lock.unlock()
            .map_err(|_| storage("Radio setup lock could not be released"))?;
        result
    }

    pub fn update<R>(
        &self,
        update: impl FnOnce(&mut RadioHostConfiguration) -> Result<R, RadioError>,
    ) -> Result<R, RadioError> {
        ensure_directory(&self.root)?;
        let lock = setup_lock(&self.root)?;
        let result = (|| {
            let mut value = self.read_unlocked()?.ok_or_else(|| {
                setup_error(RadioErrorCode::InvalidState, "Radio is not configured")
            })?;
            let result = update(&mut value)?;
            self.write_unlocked(&value)?;
            Ok(result)
        })();
        lock.unlock()
            .map_err(|_| storage("Radio setup lock could not be released"))?;
        result
    }

    fn read_unlocked(&self) -> Result<Option<RadioHostConfiguration>, RadioError> {
        let path = self.root.join(SETUP_FILE);
        let mut file = match File::open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(storage("Radio setup could not be opened")),
        };
        let metadata = file
            .metadata()
            .map_err(|_| storage("Radio setup metadata is unavailable"))?;
        if !metadata.is_file() || metadata.len() > MAX_SETUP_BYTES {
            return Err(integrity("Radio setup file is invalid"));
        }
        let mut bytes = Vec::with_capacity(metadata.len() as usize);
        file.read_to_end(&mut bytes)
            .map_err(|_| storage("Radio setup could not be read"))?;
        let value: RadioHostConfiguration = serde_json::from_slice(&bytes)
            .map_err(|_| integrity("Radio setup is corrupt or unsupported"))?;
        value.validate()?;
        Ok(Some(value))
    }

    fn write_unlocked(&self, value: &RadioHostConfiguration) -> Result<(), RadioError> {
        value.validate()?;
        let bytes = serde_json::to_vec(value)
            .map_err(|_| storage("Radio setup could not be serialized"))?;
        if bytes.len() as u64 > MAX_SETUP_BYTES {
            return Err(storage("Radio setup exceeds its fixed byte bound"));
        }
        let path = self.root.join(SETUP_FILE);
        let stage = self.root.join("setup.json.new");
        reject_link_or_non_file(&path)?;
        reject_link_or_non_file(&stage)?;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&stage)
            .map_err(|_| storage("Radio setup staging file could not be created"))?;
        file.write_all(&bytes)
            .and_then(|()| file.sync_all())
            .map_err(|_| storage("Radio setup staging file could not be written"))?;
        if path.exists() {
            fs::remove_file(&path)
                .map_err(|_| storage("previous Radio setup could not be replaced"))?;
        }
        fs::rename(&stage, &path).map_err(|_| storage("Radio setup could not be published"))?;
        Ok(())
    }
}

fn setup_lock(root: &Path) -> Result<File, RadioError> {
    let path = root.join("setup.lock");
    reject_link_or_non_file(&path)?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)
        .map_err(|_| storage("Radio setup lock could not be opened"))?;
    let started = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(std::fs::TryLockError::WouldBlock) if started.elapsed() < SETUP_LOCK_WAIT => {
                thread::sleep(SETUP_LOCK_RETRY);
            }
            Err(std::fs::TryLockError::WouldBlock) => {
                return Err(RadioError::new(
                    RadioErrorCode::Lease,
                    true,
                    "another Radio setup operation is active",
                ));
            }
            Err(std::fs::TryLockError::Error(_)) => {
                return Err(storage("Radio setup lock could not be acquired"));
            }
        }
    }
}

fn inspect_directory(path: &Path) -> Result<(), RadioError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
            Err(integrity("Radio setup root is not a regular directory"))
        }
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(storage("Radio setup root could not be inspected")),
    }
}

fn ensure_directory(path: &Path) -> Result<(), RadioError> {
    inspect_directory(path)?;
    if !path.exists() {
        fs::create_dir_all(path).map_err(|_| storage("Radio setup root could not be created"))?;
        inspect_directory(path)?;
    }
    Ok(())
}

fn reject_link_or_non_file(path: &Path) -> Result<(), RadioError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
            Err(integrity("Radio setup path is not a regular file"))
        }
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(storage("Radio setup path could not be inspected")),
    }
}

fn setup_error(code: RadioErrorCode, message: &'static str) -> RadioError {
    RadioError::new(code, false, message)
}

fn storage(message: &'static str) -> RadioError {
    RadioError::new(RadioErrorCode::Storage, true, message)
}

fn integrity(message: &'static str) -> RadioError {
    RadioError::new(RadioErrorCode::Integrity, false, message)
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf, sync::mpsc, thread, time::Duration};

    use super::{
        RadioHostConfiguration, RadioPairingCandidate, RadioSetupStore, SLACK_DISCLOSURE_VERSION,
        setup_lock,
    };
    use crate::{ProviderHealthState, ProviderIdentity, RadioErrorCode, RadioId, RadioTimestamp};

    struct TestRoot(PathBuf);

    impl TestRoot {
        fn new() -> Self {
            let mut random = [0_u8; 8];
            getrandom::getrandom(&mut random).unwrap();
            let suffix: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
            let path = std::env::temp_dir().join(format!("spacesuit-radio-setup-{suffix}"));
            Self(path)
        }
    }

    impl Drop for TestRoot {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn id(value: &str) -> RadioId {
        RadioId::new(value).unwrap()
    }

    #[test]
    fn setup_persists_only_handles_and_the_exact_disclosure() {
        let root = TestRoot::new();
        let store = RadioSetupStore::open(&root.0).unwrap();
        let setup = RadioHostConfiguration::enabled(
            id("app-handle"),
            id("bot-handle"),
            SLACK_DISCLOSURE_VERSION,
        )
        .unwrap();
        store.write(&setup).unwrap();
        assert_eq!(store.read().unwrap(), Some(setup));
        let bytes = fs::read(root.0.join("setup.json")).unwrap();
        assert!(!String::from_utf8(bytes).unwrap().contains("xox"));
    }

    #[test]
    fn pairing_is_one_use_bounded_and_requires_one_observed_candidate() {
        let mut setup = RadioHostConfiguration::enabled(
            id("app-handle"),
            id("bot-handle"),
            SLACK_DISCLOSURE_VERSION,
        )
        .unwrap();
        let now = RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap();
        let intent = setup.begin_pairing(&now).unwrap().clone();
        assert_eq!(intent.challenge.len(), 12);
        assert!(setup.confirm_pairing(&intent.intent_id, &now).is_err());
        setup
            .record_pairing_candidate(
                &intent.intent_id,
                RadioPairingCandidate {
                    provider: ProviderIdentity::slack(
                        id("installation-1"),
                        id("team-1"),
                        id("app-1"),
                    ),
                    owner_user_id: id("owner-1"),
                    conversation_id: id("channel-1"),
                },
                &now,
            )
            .unwrap();
        let pairing = setup.confirm_pairing(&intent.intent_id, &now).unwrap();
        assert_eq!(setup.pairing(), Some(&pairing));
        assert!(setup.confirm_pairing(&intent.intent_id, &now).is_err());
    }

    #[test]
    fn service_generation_fences_stop_panic_and_reenable() {
        let mut setup = RadioHostConfiguration::enabled(
            id("app-handle"),
            id("bot-handle"),
            SLACK_DISCLOSURE_VERSION,
        )
        .unwrap();
        let now = RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap();
        let first = setup.request_start().unwrap();
        setup
            .record_service_process(first, 42, now.clone())
            .unwrap();
        let stopped = setup.request_stop().unwrap();
        assert!(stopped > first);
        assert!(
            setup
                .record_service_heartbeat(first, 42, now.clone())
                .is_err()
        );
        let panic_generation = setup.panic_lock().unwrap();
        assert!(panic_generation > stopped);
        assert!(!setup.enabled);
        assert!(setup.service.panic_locked);
        assert!(setup.request_start().is_err());
        setup.reenable(false);
        assert!(setup.request_start().unwrap() > panic_generation);
    }

    #[test]
    fn provider_health_is_generation_fenced_bounded_and_reset_by_lifecycle() {
        let mut setup = RadioHostConfiguration::enabled(
            id("app-handle"),
            id("bot-handle"),
            SLACK_DISCLOSURE_VERSION,
        )
        .unwrap();
        assert_eq!(setup.service.provider_state, ProviderHealthState::Offline);

        let now = RadioTimestamp::new("2026-08-24T18:00:00Z").unwrap();
        let generation = setup.request_start().unwrap();
        setup
            .record_service_process(generation, 42, now.clone())
            .unwrap();
        setup
            .record_provider_health(
                generation,
                42,
                ProviderHealthState::RateLimited,
                now.clone(),
                Some(RadioErrorCode::ProviderRateLimit.as_str()),
                Some(17),
            )
            .unwrap();
        assert_eq!(
            setup.service.provider_state,
            ProviderHealthState::RateLimited
        );
        assert_eq!(setup.service.provider_retry_after_seconds, Some(17));
        assert!(
            setup
                .record_provider_health(
                    generation,
                    42,
                    ProviderHealthState::Online,
                    now.clone(),
                    None,
                    Some(1),
                )
                .is_err()
        );
        setup
            .record_provider_health(generation, 42, ProviderHealthState::Online, now, None, None)
            .unwrap();
        assert_eq!(setup.service.provider_state, ProviderHealthState::Online);
        assert_eq!(setup.service.provider_retry_after_seconds, None);

        setup.request_stop().unwrap();
        assert_eq!(setup.service.provider_state, ProviderHealthState::Offline);
        setup.disable().unwrap();
        assert_eq!(setup.service.provider_state, ProviderHealthState::Disabled);
    }

    #[test]
    fn setup_lock_waits_for_a_short_heartbeat_write() {
        let root = TestRoot::new();
        fs::create_dir_all(&root.0).unwrap();
        let held = setup_lock(&root.0).unwrap();
        let contender_root = root.0.clone();
        let (started_tx, started_rx) = mpsc::channel();
        let contender = thread::spawn(move || {
            started_tx.send(()).unwrap();
            let acquired = setup_lock(&contender_root).unwrap();
            acquired.unlock().unwrap();
        });
        started_rx.recv().unwrap();
        thread::sleep(Duration::from_millis(25));
        held.unlock().unwrap();
        contender.join().unwrap();
    }
}
