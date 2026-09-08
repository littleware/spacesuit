use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
#[cfg(any(unix, test))]
use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{AeadInOut as _, Tag},
};
#[cfg(any(unix, test))]
use zeroize::Zeroizing;

#[cfg(any(unix, test))]
use crate::RadioTimestamp;
use crate::{RadioError, RadioErrorCode, RadioId};

const PREFIX: &str = "mcc.";
const VERSION: u8 = 1;
const TTL_SECONDS: u64 = 10 * 60;
const PAYLOAD_BYTES: usize = 1 + 1 + 1 + 8 + 8 + 24 + 16;

#[cfg(any(unix, test))]
pub(crate) fn mission_control_correlation_refresh_epoch(observed_at: &RadioTimestamp) -> i64 {
    let refresh_seconds =
        i64::try_from(TTL_SECONDS / 2).expect("correlation refresh interval fits in i64");
    observed_at
        .instant()
        .as_second()
        .div_euclid(refresh_seconds)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg(any(unix, test))]
#[cfg_attr(not(unix), allow(dead_code))]
pub(crate) enum MissionControlCorrelationPurpose {
    Environment = 1,
    Agent = 2,
    Navigation = 3,
    NotificationPolicy = 4,
    Settings = 5,
    Creation = 6,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg(any(unix, test))]
#[cfg_attr(not(unix), allow(dead_code))]
pub(crate) enum MissionControlStaticAction {
    SelectEnvironment = 1,
    Status = 2,
    Fork = 3,
    Models = 4,
    Archive = 5,
    StopEnvironment = 6,
    RestartEnvironment = 7,
    Navigate = 8,
    SetNotificationPolicy = 9,
    SetModel = 10,
    SetEffort = 11,
    OpenCreation = 12,
    SelectCreationProject = 13,
    SelectCreationTarget = 14,
    PageCreation = 15,
    RetryCreation = 16,
    CancelCreation = 17,
    DeleteEnvironment = 18,
}

/// Read the original deadline of a token already authenticated by the Hub.
/// This does not verify its MAC and must never grant admission on its own.
pub(crate) fn mission_control_correlation_expiry(token: &RadioId) -> Result<u64, RadioError> {
    if token.as_str().len() != 83 {
        return Err(correlation_error());
    }
    let payload = URL_SAFE_NO_PAD
        .decode(
            token
                .as_str()
                .strip_prefix(PREFIX)
                .ok_or_else(correlation_error)?,
        )
        .map_err(|_| correlation_error())?;
    if payload.len() != PAYLOAD_BYTES || payload[0] != VERSION {
        return Err(correlation_error());
    }
    let issued = u64::from_be_bytes(payload[3..11].try_into().expect("fixed token slice"));
    let expiry = u64::from_be_bytes(payload[11..19].try_into().expect("fixed token slice"));
    if issued.checked_add(TTL_SECONDS) != Some(expiry) {
        return Err(correlation_error());
    }
    Ok(expiry)
}

#[cfg(any(unix, test))]
pub(crate) fn mission_control_correlation_issued_at(
    token: &RadioId,
) -> Result<RadioTimestamp, RadioError> {
    let issued = mission_control_correlation_expiry(token)? - TTL_SECONDS;
    let instant =
        jiff::Timestamp::from_second(i64::try_from(issued).map_err(|_| correlation_error())?)
            .map_err(|_| correlation_error())?;
    RadioTimestamp::new(instant.to_string())
}

#[cfg(any(unix, test))]
pub(crate) struct MissionControlCorrelationKey(Zeroizing<[u8; 32]>);

#[cfg(any(unix, test))]
impl MissionControlCorrelationKey {
    pub(crate) fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(Zeroizing::new(bytes))
    }

    #[cfg(unix)]
    pub(crate) fn generate() -> Result<Self, RadioError> {
        let mut bytes = Zeroizing::new([0_u8; 32]);
        getrandom::getrandom(bytes.as_mut()).map_err(|_| correlation_error())?;
        Ok(Self(bytes))
    }

    #[cfg(unix)]
    pub(crate) fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    pub(crate) fn issue(
        &self,
        purpose: MissionControlCorrelationPurpose,
        action: MissionControlStaticAction,
        claims: &[u8],
        issued_at: &RadioTimestamp,
    ) -> Result<RadioId, RadioError> {
        let issued =
            u64::try_from(issued_at.instant().as_second()).map_err(|_| correlation_error())?;
        let expiry = issued
            .checked_add(TTL_SECONDS)
            .ok_or_else(correlation_error)?;
        let mut nonce = [0_u8; 24];
        getrandom::getrandom(&mut nonce).map_err(|_| correlation_error())?;
        let mut header = Vec::with_capacity(PAYLOAD_BYTES - 16);
        header.extend_from_slice(&[VERSION, purpose as u8, action as u8]);
        header.extend_from_slice(&issued.to_be_bytes());
        header.extend_from_slice(&expiry.to_be_bytes());
        header.extend_from_slice(&nonce);
        let aad = correlation_aad(&header, claims);
        let cipher =
            XChaCha20Poly1305::new_from_slice(self.0.as_ref()).map_err(|_| correlation_error())?;
        let nonce = XNonce::try_from(nonce.as_slice()).map_err(|_| correlation_error())?;
        let mut empty = [];
        let tag = cipher
            .encrypt_inout_detached(&nonce, &aad, (&mut empty[..]).into())
            .map_err(|_| correlation_error())?;
        header.extend_from_slice(tag.as_slice());
        RadioId::new(format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(header)))
            .map_err(|_| correlation_error())
    }

    pub(crate) fn authenticates(
        &self,
        token: &RadioId,
        purpose: MissionControlCorrelationPurpose,
        action: MissionControlStaticAction,
        claims: &[u8],
        observed_at: &RadioTimestamp,
    ) -> Result<bool, RadioError> {
        let encoded = token
            .as_str()
            .strip_prefix(PREFIX)
            .ok_or_else(correlation_error)?;
        let payload = URL_SAFE_NO_PAD
            .decode(encoded)
            .map_err(|_| correlation_error())?;
        if payload.len() != PAYLOAD_BYTES
            || payload[0] != VERSION
            || payload[1] != purpose as u8
            || payload[2] != action as u8
        {
            return Err(correlation_error());
        }
        let issued = u64::from_be_bytes(payload[3..11].try_into().expect("fixed token slice"));
        let expiry = u64::from_be_bytes(payload[11..19].try_into().expect("fixed token slice"));
        let observed =
            u64::try_from(observed_at.instant().as_second()).map_err(|_| correlation_error())?;
        if expiry
            != issued
                .checked_add(TTL_SECONDS)
                .ok_or_else(correlation_error)?
            || observed < issued
            || observed > expiry
        {
            return Err(correlation_error());
        }
        let nonce = XNonce::try_from(&payload[19..43]).map_err(|_| correlation_error())?;
        let tag =
            Tag::<XChaCha20Poly1305>::try_from(&payload[43..]).map_err(|_| correlation_error())?;
        let aad = correlation_aad(&payload[..43], claims);
        let cipher =
            XChaCha20Poly1305::new_from_slice(self.0.as_ref()).map_err(|_| correlation_error())?;
        let mut empty = [];
        Ok(cipher
            .decrypt_inout_detached(&nonce, &aad, (&mut empty[..]).into(), &tag)
            .is_ok())
    }
}

#[cfg(any(unix, test))]
fn correlation_aad(header: &[u8], claims: &[u8]) -> Vec<u8> {
    let mut aad = Vec::with_capacity(32 + header.len() + claims.len());
    aad.extend_from_slice(b"spacesuit.mission-control-correlation/v1");
    aad.extend_from_slice(header);
    aad.extend_from_slice(claims);
    aad
}

fn correlation_error() -> RadioError {
    RadioError::new(
        RadioErrorCode::Authority,
        false,
        "Mission Control correlation is invalid stale or unauthorized",
    )
}

#[cfg(test)]
mod tests {
    use super::{
        MissionControlCorrelationKey, MissionControlCorrelationPurpose, MissionControlStaticAction,
        mission_control_correlation_refresh_epoch,
    };
    use crate::{RadioId, RadioTimestamp};

    #[test]
    fn compact_correlations_authenticate_exact_purpose_action_claims_key_and_time() {
        let key = MissionControlCorrelationKey::from_bytes([7_u8; 32]);
        let issued = RadioTimestamp::new("2026-08-30T01:00:00Z").unwrap();
        let claims = b"exact-provider-project-owner-environment-attachment-thread-fences";
        let token = key
            .issue(
                MissionControlCorrelationPurpose::Agent,
                MissionControlStaticAction::Status,
                claims,
                &issued,
            )
            .unwrap();
        assert!(token.as_str().len() < 128 && !token.as_str().contains("attachment"));
        assert!(
            key.authenticates(
                &token,
                MissionControlCorrelationPurpose::Agent,
                MissionControlStaticAction::Status,
                claims,
                &issued,
            )
            .unwrap()
        );
        assert!(
            !key.authenticates(
                &token,
                MissionControlCorrelationPurpose::Agent,
                MissionControlStaticAction::Status,
                b"crossed-provider-project-owner-environment-attachment-thread-fences",
                &issued,
            )
            .unwrap()
        );
        assert!(
            !MissionControlCorrelationKey::from_bytes([8_u8; 32])
                .authenticates(
                    &token,
                    MissionControlCorrelationPurpose::Agent,
                    MissionControlStaticAction::Status,
                    claims,
                    &issued,
                )
                .unwrap()
        );
        for (purpose, action) in [
            (
                MissionControlCorrelationPurpose::Environment,
                MissionControlStaticAction::Status,
            ),
            (
                MissionControlCorrelationPurpose::Agent,
                MissionControlStaticAction::Fork,
            ),
        ] {
            assert!(
                key.authenticates(&token, purpose, action, claims, &issued)
                    .is_err()
            );
        }
        for observed in ["2026-08-30T00:59:59Z", "2026-08-30T01:10:01Z"] {
            assert!(
                key.authenticates(
                    &token,
                    MissionControlCorrelationPurpose::Agent,
                    MissionControlStaticAction::Status,
                    claims,
                    &RadioTimestamp::new(observed).unwrap(),
                )
                .is_err()
            );
        }
    }

    // TC-SEC-RADIO-004 / FR-RADIO-011-NOTIFICATIONS.
    #[test]
    fn notification_policy_correlations_bind_closed_selection_revision_purpose_and_expiry() {
        let key = MissionControlCorrelationKey::from_bytes([12_u8; 32]);
        let issued = RadioTimestamp::new("2026-09-06T01:00:00Z").unwrap();
        let claims = |policy, revision: u64| {
            serde_json::to_vec(&serde_json::json!({
                "provider": "provider-1",
                "owner": "owner-1",
                "project": "project-1",
                "channelRegistration": "channel-route-1",
                "revision": revision,
                "policy": policy,
            }))
            .unwrap()
        };
        for selected in crate::ProjectNotificationPolicy::ALL {
            let exact_claims = claims(selected, 7);
            let token = key
                .issue(
                    MissionControlCorrelationPurpose::NotificationPolicy,
                    MissionControlStaticAction::SetNotificationPolicy,
                    &exact_claims,
                    &issued,
                )
                .unwrap();
            assert!(token.as_str().len() < 128);
            for policy in crate::ProjectNotificationPolicy::ALL {
                for revision in [7, 8, 9] {
                    assert_eq!(
                        key.authenticates(
                            &token,
                            MissionControlCorrelationPurpose::NotificationPolicy,
                            MissionControlStaticAction::SetNotificationPolicy,
                            &claims(policy, revision),
                            &issued,
                        )
                        .unwrap(),
                        policy == selected && revision == 7
                    );
                }
            }
            for (purpose, action) in [
                (
                    MissionControlCorrelationPurpose::Navigation,
                    MissionControlStaticAction::SetNotificationPolicy,
                ),
                (
                    MissionControlCorrelationPurpose::NotificationPolicy,
                    MissionControlStaticAction::Navigate,
                ),
            ] {
                assert!(
                    key.authenticates(&token, purpose, action, &exact_claims, &issued)
                        .is_err()
                );
            }
            for observed in ["2026-09-06T00:59:59Z", "2026-09-06T01:10:01Z"] {
                assert!(
                    key.authenticates(
                        &token,
                        MissionControlCorrelationPurpose::NotificationPolicy,
                        MissionControlStaticAction::SetNotificationPolicy,
                        &exact_claims,
                        &RadioTimestamp::new(observed).unwrap(),
                    )
                    .is_err()
                );
            }
            assert!(
                key.authenticates(
                    &token,
                    MissionControlCorrelationPurpose::NotificationPolicy,
                    MissionControlStaticAction::SetNotificationPolicy,
                    &exact_claims,
                    &RadioTimestamp::new("2026-09-06T01:10:00Z").unwrap(),
                )
                .unwrap()
            );
        }
    }

    #[test]
    fn refresh_epoch_rotates_before_existing_correlations_expire() {
        let key = MissionControlCorrelationKey::from_bytes([11_u8; 32]);
        let issued = RadioTimestamp::new("2026-08-30T01:00:00Z").unwrap();
        let before_refresh = RadioTimestamp::new("2026-08-30T01:04:59Z").unwrap();
        let refresh_due = RadioTimestamp::new("2026-08-30T01:05:00Z").unwrap();
        let expiry = RadioTimestamp::new("2026-08-30T01:10:00Z").unwrap();
        let claims = b"route";
        let token = key
            .issue(
                MissionControlCorrelationPurpose::Environment,
                MissionControlStaticAction::SelectEnvironment,
                claims,
                &issued,
            )
            .unwrap();

        assert_eq!(
            mission_control_correlation_refresh_epoch(&issued),
            mission_control_correlation_refresh_epoch(&before_refresh)
        );
        assert_ne!(
            mission_control_correlation_refresh_epoch(&issued),
            mission_control_correlation_refresh_epoch(&refresh_due)
        );
        assert!(
            key.authenticates(
                &token,
                MissionControlCorrelationPurpose::Environment,
                MissionControlStaticAction::SelectEnvironment,
                claims,
                &refresh_due,
            )
            .unwrap()
        );
        assert!(
            key.authenticates(
                &token,
                MissionControlCorrelationPurpose::Environment,
                MissionControlStaticAction::SelectEnvironment,
                claims,
                &expiry,
            )
            .unwrap()
        );
    }

    #[test]
    fn native_settings_refresh_preserves_original_deadline_and_exact_consumption() {
        let key = MissionControlCorrelationKey::from_bytes([21; 32]);
        let issued = RadioTimestamp::new("2026-09-06T01:00:00Z").unwrap();
        let launcher = key
            .issue(
                MissionControlCorrelationPurpose::Agent,
                MissionControlStaticAction::Models,
                b"current-route",
                &issued,
            )
            .unwrap();
        let original = super::mission_control_correlation_issued_at(&launcher).unwrap();
        assert_eq!(original, issued);
        for action in [
            MissionControlStaticAction::SetModel,
            MissionControlStaticAction::SetEffort,
        ] {
            let choice = key
                .issue(
                    MissionControlCorrelationPurpose::Settings,
                    action,
                    b"exact-route-revision-7-choice",
                    &original,
                )
                .unwrap();
            assert_eq!(
                super::mission_control_correlation_expiry(&choice).unwrap(),
                super::mission_control_correlation_expiry(&launcher).unwrap()
            );
            assert!(
                key.authenticates(
                    &choice,
                    MissionControlCorrelationPurpose::Settings,
                    action,
                    b"exact-route-revision-7-choice",
                    &RadioTimestamp::new("2026-09-06T01:09:59Z").unwrap()
                )
                .unwrap()
            );
            assert!(
                !key.authenticates(
                    &choice,
                    MissionControlCorrelationPurpose::Settings,
                    action,
                    b"exact-route-revision-8-choice",
                    &issued
                )
                .unwrap()
            );
            assert!(
                key.authenticates(
                    &choice,
                    MissionControlCorrelationPurpose::Settings,
                    action,
                    b"exact-route-revision-7-choice",
                    &RadioTimestamp::new("2026-09-06T01:10:01Z").unwrap()
                )
                .is_err()
            );
        }
        assert!(
            super::mission_control_correlation_expiry(&RadioId::new("mcc.invalid").unwrap())
                .is_err()
        );
    }

    #[test]
    fn environment_lifecycle_correlations_separate_stop_restart_and_route_claims() {
        let key = MissionControlCorrelationKey::from_bytes([10_u8; 32]);
        let observed = RadioTimestamp::new("2026-08-30T01:00:00Z").unwrap();
        let exact_claims = b"exact-provider-project-owner-environment-profile-capability";
        let crossed_claims = b"crossed-provider-project-owner-environment-profile-capability";
        let authenticates = |token: &RadioId, action: MissionControlStaticAction, claims: &[u8]| {
            key.authenticates(
                token,
                MissionControlCorrelationPurpose::Environment,
                action,
                claims,
                &observed,
            )
        };

        for (action, crossed_action) in [
            (
                MissionControlStaticAction::StopEnvironment,
                MissionControlStaticAction::RestartEnvironment,
            ),
            (
                MissionControlStaticAction::RestartEnvironment,
                MissionControlStaticAction::StopEnvironment,
            ),
        ] {
            let token = key
                .issue(
                    MissionControlCorrelationPurpose::Environment,
                    action,
                    exact_claims,
                    &observed,
                )
                .unwrap();
            assert!(authenticates(&token, action, exact_claims).unwrap());
            assert!(authenticates(&token, crossed_action, exact_claims).is_err());
            assert!(!authenticates(&token, action, crossed_claims).unwrap());
        }
    }

    #[test]
    fn compact_correlations_reject_bit_flip_truncation_and_wrong_prefix() {
        let key = MissionControlCorrelationKey::from_bytes([9_u8; 32]);
        let observed = RadioTimestamp::new("2026-08-30T01:00:00Z").unwrap();
        let token = key
            .issue(
                MissionControlCorrelationPurpose::Environment,
                MissionControlStaticAction::SelectEnvironment,
                b"route",
                &observed,
            )
            .unwrap();
        let mut flipped = token.as_str().to_owned().into_bytes();
        let last = flipped.last_mut().unwrap();
        *last = if *last == b'A' { b'B' } else { b'A' };
        for malformed in [
            RadioId::new(String::from_utf8(flipped).unwrap()).unwrap(),
            RadioId::new(token.as_str()[..token.as_str().len() - 1].to_owned()).unwrap(),
            RadioId::new(token.as_str().replacen("mcc.", "wrong.", 1)).unwrap(),
        ] {
            assert!(
                !key.authenticates(
                    &malformed,
                    MissionControlCorrelationPurpose::Environment,
                    MissionControlStaticAction::SelectEnvironment,
                    b"route",
                    &observed,
                )
                .unwrap_or(false)
            );
        }
    }
}
