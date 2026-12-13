//! Plain text from the direct branch of Android 2.26.43.72 1bD.A07.
use super::CallHistoryRow;

/// Resolved live state supplied by the caller, independent of saved history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectCallActivity {
    /// No live call matched.
    Idle,
    /// F2B.A04 matched. Supply EGR.A00's optional stage.
    Outgoing(Option<i32>),
    /// F2B.A08 matched.
    Ringing,
    /// F2B.A06 matched.
    InCall,
}

impl CallHistoryRow {
    /// Default English call text for a reminder's call formatter.
    /// Supply the message direction independently of the call key.
    /// None leaves other surfaces, unknown stages and unresolved modes to the caller.
    pub fn direct_preview_en(
        &self,
        message_from_me: bool,
        activity: DirectCallActivity,
        disabled_as_silenced: bool,
    ) -> Option<String> {
        // 1bD.A07 000e..003a routes F2B.A02, A03 and A00 elsewhere.
        if self.group.is_some()
            || (!self.video && matches!(self.call_type, 2 | 3))
            || self
                .participant_summary()
                .0
                .group_without_jid_except_types_2_3
        {
            return None;
        }
        // DxN.A09 == 4 with outgoing message precedes F2B.A01 at 03bc.
        if self.display_call_type() == 4 && message_from_me {
            return Some("Joined WhatsApp".into());
        }
        if self.key.from_me && self.result == 7 {
            return Some("Call failed".into());
        }
        let base = if self.video {
            "Video call"
        } else {
            "Voice call"
        };
        // 03c8..04ac: F2B.A07 cannot match outside the A03 route,
        // so A04 and A08 both require result zero here.
        let suffix = match activity {
            DirectCallActivity::Outgoing(stage) if message_from_me && self.result == 0 => {
                Some(match stage {
                    None | Some(-1) => "Calling",
                    Some(0) => "Requesting",
                    Some(1) => "Reaching",
                    Some(2) => "Connecting",
                    Some(3) => "Dialing",
                    Some(_) => return None,
                })
            }
            DirectCallActivity::Ringing if self.result == 0 => Some("Ringing"),
            DirectCallActivity::InCall => Some("In call"),
            _ => None,
        };
        if let Some(status) = suffix {
            return Some(format!("{base} • {status}"));
        }
        // 04e8..0540: A05 accepts results 0 through 4 after excluding
        // active calls and voice chats. Outgoing messages keep the base label.
        if message_from_me || !(0..=4).contains(&self.result) {
            return Some(base.into());
        }
        let checks = self.notification_checks();
        // 1bD.A01 tests DND or privacy first, then setting 0x18a3
        // for notification modes DisabledApp and DisabledCalls.
        let silenced = checks.missed_privacy
            || checks.missed_dnd?
            || (disabled_as_silenced && checks.missed_app_or_calls_disabled?);
        let prefix = if silenced { "Silenced" } else { "Missed" };
        let kind = if self.video { "video" } else { "voice" };
        Some(format!("{prefix} {kind} call"))
    }
}

#[cfg(test)]
mod tests {
    use super::{CallHistoryRow, DirectCallActivity::*};
    use crate::model::call_log::{CallHistoryColumns, CallHistoryKey, CallNotificationMode};
    fn direct() -> CallHistoryRow {
        CallHistoryColumns::default().project(
            CallHistoryKey {
                call_id: "a".into(),
                user: "b".into(),
                from_me: false,
                transaction_id: 0,
            },
            None,
            &[],
            |_| None,
        )
    }
    #[test]
    fn direct_preview_stages_and_special_result_priority() {
        let mut row = direct();
        for (stage, label) in [
            (None, "Calling"),
            (Some(-1), "Calling"),
            (Some(0), "Requesting"),
            (Some(1), "Reaching"),
            (Some(2), "Connecting"),
            (Some(3), "Dialing"),
        ] {
            assert_eq!(
                row.direct_preview_en(true, Outgoing(stage), false),
                Some(format!("Voice call • {label}"))
            );
        }
        assert_eq!(row.direct_preview_en(true, Outgoing(Some(4)), false), None);
        row.video = true;
        assert_eq!(
            row.direct_preview_en(false, Ringing, false).as_deref(),
            Some("Video call • Ringing")
        );
        assert_eq!(
            row.direct_preview_en(true, InCall, false).as_deref(),
            Some("Video call • In call")
        );
        row.key.from_me = true;
        row.result = 7;
        assert_eq!(
            row.direct_preview_en(true, Idle, false).as_deref(),
            Some("Call failed")
        );
        row.call_type = 4;
        assert_eq!(
            row.direct_preview_en(true, Idle, false).as_deref(),
            Some("Joined WhatsApp")
        );
        row.group = Some("g".into());
        assert_eq!(row.direct_preview_en(true, Idle, false), None);
    }
    #[test]
    fn direct_preview_silence_and_direction() {
        let mut row = direct();
        row.result = 2;
        row.local.as_mut().unwrap().notification_mode = None;
        assert_eq!(row.direct_preview_en(false, Idle, false), None);
        row.local.as_mut().unwrap().notification_mode = Some(CallNotificationMode::DisabledCalls);
        assert_eq!(
            row.direct_preview_en(false, Idle, false).as_deref(),
            Some("Missed voice call")
        );
        assert_eq!(
            row.direct_preview_en(false, Idle, true).as_deref(),
            Some("Silenced voice call")
        );
        assert_eq!(
            row.direct_preview_en(true, Idle, true).as_deref(),
            Some("Voice call")
        );
        row.local.as_mut().unwrap().notification_mode = Some(CallNotificationMode::DoNotDisturb);
        row.video = true;
        assert_eq!(
            row.direct_preview_en(false, Idle, false).as_deref(),
            Some("Silenced video call")
        );
        row.call_type = 3;
        row.video = false;
        assert_eq!(row.direct_preview_en(false, Idle, false), None);
    }
}
