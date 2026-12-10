//! The saved registration attempt as JSON, with its secrets redacted, shared
//! by `lab-signup status --json`, `registration status --json` and the
//! `GET /v1/signup/status` store route.

use whatsapp_api::Error;
use whatsapp_api::registration::{
    BlockedReason, RegistrationAttempt, RegistrationState, wire::RegistrationResponseReason,
};

/// Surface the saved server disposition without inferring why it was selected.
/// APK 2.26.43.72 VerifyPhoneNumber.A5n labels the corresponding UI branch
/// server-send-blocked. The title and body are presentation, not a retry timer.
#[derive(serde::Serialize)]
pub(crate) struct RegistrationBlock {
    reason: &'static str,
    pub(crate) http_status: Option<u16>,
    pub(crate) not_before_unix_ms: Option<i64>,
}

pub(crate) fn registration_block(reason: &BlockedReason) -> Option<RegistrationBlock> {
    let BlockedReason::ServerRefused {
        http_status,
        reason: Some(RegistrationResponseReason::Blocked),
        not_before,
        ..
    } = reason
    else {
        return None;
    };
    Some(RegistrationBlock {
        reason: "blocked",
        http_status: *http_status,
        not_before_unix_ms: not_before.map(|timestamp| timestamp.as_millis()),
    })
}

/// Fields of a saved attempt that must never be printed: the phone number, and
/// the consent context's intermediate login, opaque pending selector and parent
/// consent URL (`RegistrationConsent`, kept only in encrypted storage). Matched
/// at any depth, so a field nested under a blocked reason is covered too.
const REDACTED_ATTEMPT_KEYS: [&str; 4] = [
    "phone",
    "registration_login",
    "pending",
    "parent_consent_url",
];

/// Replace every present value of [`REDACTED_ATTEMPT_KEYS`] with a marker;
/// `null` stays `null`, so presence remains visible without the value.
pub(crate) fn redact_attempt(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(map) => {
            for (key, field) in map.iter_mut() {
                if REDACTED_ATTEMPT_KEYS.contains(&key.as_str()) {
                    if !field.is_null() {
                        *field = serde_json::Value::String("<redacted>".into());
                    }
                } else {
                    redact_attempt(field);
                }
            }
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(redact_attempt),
        _ => {}
    }
}

/// The attempt serialised with [`redact_attempt`] applied. Its `Debug` already
/// redacts the phone; serialised JSON does not until this runs.
pub(crate) fn redacted(attempt: &RegistrationAttempt) -> Result<serde_json::Value, Error> {
    let mut value = serde_json::to_value(attempt)
        .map_err(|e| Error::invalid("registration_attempt", format!("not serialisable: {e}")))?;
    if let RegistrationState::Blocked { reason } = &attempt.state
        && let Some(block) = registration_block(reason)
    {
        value["registration_block"] = serde_json::json!(block);
    }
    redact_attempt(&mut value);
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registration_block_reports_only_the_recognized_refusal_and_saved_wait() {
        use whatsapp_api::model::time::Timestamp;

        for (http_status, not_before) in [
            (Some(200), None),
            (Some(429), Some(Timestamp(1234))),
            (None, None),
        ] {
            let reason = BlockedReason::ServerRefused {
                code: None,
                http_status,
                reason: Some(RegistrationResponseReason::Blocked),
                not_before,
            };
            let block = serde_json::json!(registration_block(&reason).unwrap());
            assert_eq!(block["reason"], "blocked");
            assert_eq!(block["http_status"], serde_json::json!(http_status));
            assert_eq!(
                block["not_before_unix_ms"],
                serde_json::json!(not_before.map(|t| t.as_millis()))
            );
        }
        assert!(
            registration_block(&BlockedReason::ServerRefused {
                code: Some(403),
                http_status: Some(403),
                reason: None,
                not_before: None,
            })
            .is_none()
        );
    }

    /// A saved attempt's JSON keeps its state and history but never the
    /// phone number; available without experimental features.
    #[tokio::test]
    async fn the_attempt_json_never_carries_the_phone() {
        use std::sync::Arc;
        use whatsapp_api::registration::{ChallengeMethod, RegistrationService, UnsupportedFlow};
        use whatsapp_api::store::{MasterKey, OpenOptions, ProtocolStore, StaticKeySource};
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(
            ProtocolStore::open(OpenOptions {
                path: dir.path().join("r.redb"),
                account_id: whatsapp_api::model::ids::AccountId::new("t").unwrap(),
                key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([4; 32]))),
                create: true,
            })
            .unwrap(),
        );
        let profile = whatsapp_api::ProtocolProfile::android_reference().unwrap();
        let service = RegistrationService::new(
            store,
            &profile,
            Arc::new(UnsupportedFlow::for_profile(&profile)),
        );
        service
            .begin(
                whatsapp_api::model::phone::PhoneNumber::new(1, "5550108765").unwrap(),
                ChallengeMethod::Sms,
            )
            .await
            .unwrap();
        let attempt = service.current().await.unwrap().unwrap();
        let value = redacted(&attempt).unwrap();
        let text = value.to_string();
        assert!(!text.contains("5550108765"), "{text}");
        assert_eq!(value["phone"], "<redacted>");
        assert!(
            value.get("state").is_some() && value.get("history").is_some(),
            "{text}"
        );
    }
}
