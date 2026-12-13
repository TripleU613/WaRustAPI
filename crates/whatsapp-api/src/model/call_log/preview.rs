//! Plain text from Android 2.26.43.72 1bD.A07.
use super::CallHistoryRow;

/// Message and settings snapshot used by Android 2.26.43.72 1bD.A07.
#[derive(Clone, Copy, Default)]
pub struct CallPreviewInputs<'a> {
    /// Message direction, independent of the history key.
    pub message_from_me: bool,
    /// Message key ID before 0Nv.A0A normalization.
    pub message_key_id: Option<&'a str>,
    /// Normalized peer for participant lookup.
    pub peer: Option<&'a str>,
    /// Whether disabled calls count as silenced.
    pub disabled_as_silenced: bool,
    /// Optional EGR.A00 label selector, independent of elapsed time.
    pub outgoing_stage: Option<i32>,
}

impl CallPreviewInputs<'_> {
    /// Apply a supplied Android settings snapshot while preserving message fields.
    /// The outgoing selector chooses wording, independent of network progress.
    #[must_use]
    pub fn with_android_settings(
        mut self,
        integer: impl FnOnce(u32) -> i32,
        boolean: impl FnOnce(u32) -> bool,
    ) -> Self {
        // 2.26.43.72 EKJ.<clinit> and EGR.A00 select 02X.A00/A01/A0C/A0N.
        // 02X.<clinit> boxes 0 through 3 respectively.
        self.outgoing_stage = match integer(0x936b) {
            value @ 1..=4 => Some(value - 1),
            _ => None,
        };
        // 1bD.A01 0038..0048 gates the disabled-app or disabled-calls label.
        self.disabled_as_silenced = boolean(0x18a3);
        self
    }
}

impl std::fmt::Debug for CallPreviewInputs<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CallPreviewInputs").finish_non_exhaustive()
    }
}

impl CallHistoryRow {
    /// Resolve a reminder against a local snapshot. The lookup returns a
    /// 2.26.43.72 CallState ordinal for the normalized message ID, if present.
    pub fn call_preview_en(
        &self,
        input: CallPreviewInputs<'_>,
        lookup: impl FnOnce(&str) -> Option<u8>,
        is_account: impl FnMut(&str) -> bool,
    ) -> Option<String> {
        let group = self.participant_summary().0;
        let voice = !self.video && matches!(self.call_type, 2 | 3);
        // F2B.A04/A08 share the A07 exception for unsilenced voice chats.
        let eligible = self.result == 0 || (voice && self.offer_silence_reason == 0);
        let state = input.message_key_id.filter(|_| eligible).and_then(|id| {
            // 0Nv.A0A removes exactly one leading prefix.
            lookup(id.strip_prefix("call:").unwrap_or(id))
        });
        // Edu.A01 and CallState.<clinit>: CALLING through RECEIVED_CALL.
        let ringing = matches!(state, Some(1..=3));
        // F2B.A06, Edu.A00: NONE (0) and LINK (9) are inactive.
        let active = if group.group_call {
            self.local
                .as_ref()
                .and_then(|local| local.extra.as_ref())
                .is_some()
        } else {
            self.result == 0 && matches!(state, Some(1..=8 | 10..=14))
        };
        if self.group.is_some() || voice || group.group_without_jid_except_types_2_3 {
            return self.group_preview_en(
                input.message_from_me,
                GroupCallActivity { active, ringing },
                input.disabled_as_silenced,
                input.peer,
                is_account,
            );
        }
        // 1bD.A07 03d0..0490 checks A04 before A08 and A06.
        let activity = if state == Some(1) {
            DirectCallActivity::Outgoing(input.outgoing_stage)
        } else if ringing {
            DirectCallActivity::Ringing
        } else if active {
            DirectCallActivity::InCall
        } else {
            DirectCallActivity::Idle
        };
        self.direct_preview_en(input.message_from_me, activity, input.disabled_as_silenced)
    }
}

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
            // 03e4 branches directly to Calling (0466) on incoming messages.
            DirectCallActivity::Outgoing(_) if !message_from_me && self.result == 0 => {
                Some("Calling")
            }
            DirectCallActivity::Outgoing(stage) if self.result == 0 => Some(match stage {
                None | Some(-1) => "Calling",
                Some(0) => "Requesting",
                Some(1) => "Reaching",
                Some(2) => "Connecting",
                Some(3) => "Dialing",
                Some(_) => return None,
            }),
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
        let silenced = self.preview_silenced(disabled_as_silenced)?;
        let prefix = if silenced { "Silenced" } else { "Missed" };
        let kind = if self.video { "video" } else { "voice" };
        Some(format!("{prefix} {kind} call"))
    }
}

/// Resolved F2B.A06 and A08 checks. Android tests them independently.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GroupCallActivity {
    /// A06 returned true for this call.
    pub active: bool,
    /// A08 returned true for this message.
    pub ringing: bool,
}

impl CallHistoryRow {
    /// Plain English reminder label for a group, voice chat or multi-person
    /// call. Supply the normalized message peer and account identity check.
    /// None delegates direct calls or unresolved notification modes.
    pub fn group_preview_en(
        &self,
        message_from_me: bool,
        activity: GroupCallActivity,
        disabled_as_silenced: bool,
        peer: Option<&str>,
        is_account: impl FnMut(&str) -> bool,
    ) -> Option<String> {
        // 2.26.43.72 1bD.A07 000e..003a gives F2B.A02/A03 priority
        // over A00. A03 is a non-video call of raw type 2 or 3.
        let voice_chat = !self.video && matches!(self.call_type, 2 | 3);
        let (group, joined, _) = self.participant_summary();
        let adhoc = group.group_without_jid_except_types_2_3;
        if !adhoc && self.group.is_none() && !voice_chat {
            return None;
        }
        if self.key.from_me && self.result == 7 {
            return Some("Call failed".into());
        }
        let ringing = activity.ringing
            && (self.result == 0 || (voice_chat && self.offer_silence_reason == 0));
        let missed = !message_from_me && !voice_chat && (0..=4).contains(&self.result);
        if adhoc {
            // 00c4..0116 and 01de..0262. A04 resolves the message
            // peer separately from the account participant chosen by A0C.
            if activity.active {
                if !message_from_me && ringing {
                    return Some("Group call • Ringing".into());
                }
                match peer.map(|p| self.participant_result(p)) {
                    Some(2) => return Some("Didn't join yet".into()),
                    Some(100) => return Some("Left group call".into()),
                    _ => {}
                }
                let (own, _) = self.selected_participant_result(is_account);
                return Some(
                    match own {
                        100 => "Group call • You left",
                        5 => "Group call • In call",
                        _ if !message_from_me => "Group call • You're invited",
                        _ => "Group call",
                    }
                    .into(),
                );
            }
            // 0614..0658 gates silence on the missed branch.
            if !missed {
                return Some("Group call".into());
            }
            return Some(
                if self.preview_silenced(disabled_as_silenced)? {
                    "Silenced group call"
                } else {
                    "Missed group call"
                }
                .into(),
            );
        }
        let base = if voice_chat {
            "Voice chat"
        } else if self.video {
            "Video call"
        } else {
            "Voice call"
        };
        // 0300..0346 skips ringing for an outgoing voice chat.
        if ringing && !(voice_chat && message_from_me) {
            return Some(format!("{base} • Ringing"));
        }
        if activity.active {
            // 0368..039e and 04ae..04c6. Plural 0x7f10004d uses
            // DxN.A08, which excludes result 100 even when A0h accepts it.
            let own = self.selected_participant_result(is_account).0;
            return Some(if own == 5 {
                let status = if voice_chat {
                    "In voice chat"
                } else {
                    "In call"
                };
                format!("{base} • {status}")
            } else {
                format!("{base} • {joined} joined")
            });
        }
        // 0544..060a checks silence before A05 for named groups.
        let kind = if voice_chat {
            "voice chat"
        } else if self.video {
            "video call"
        } else {
            "voice call"
        };
        if !message_from_me && self.preview_silenced(disabled_as_silenced)? {
            return Some(format!("Silenced {kind}"));
        }
        if missed {
            return Some(format!("Missed {kind}"));
        }
        Some(base.into())
    }

    // 1bD.A01, including setting 0x18a3 for app and call restrictions.
    fn preview_silenced(&self, disabled: bool) -> Option<bool> {
        let checks = self.notification_checks();
        Some(
            checks.missed_privacy
                || checks.missed_dnd?
                || (disabled && checks.missed_app_or_calls_disabled?),
        )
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
    fn setting_selects_calling_wording_and_resets_previous_values() {
        let row = direct();
        for (raw, expected) in [
            (i32::MIN, "Calling"),
            (-1, "Calling"),
            (0, "Calling"),
            (1, "Requesting"),
            (2, "Reaching"),
            (3, "Connecting"),
            (4, "Dialing"),
            (5, "Calling"),
            (i32::MAX, "Calling"),
        ] {
            let input = super::CallPreviewInputs {
                message_key_id: Some("call:fixture"),
                peer: Some("peer"),
                message_from_me: true,
                outgoing_stage: Some(99),
                disabled_as_silenced: true,
            }
            .with_android_settings(
                |key| {
                    assert_eq!(key, 0x936b);
                    raw
                },
                |key| {
                    assert_eq!(key, 0x18a3);
                    false
                },
            );
            assert!(!input.disabled_as_silenced);
            assert_eq!(input.peer, Some("peer"));
            assert_eq!(
                row.call_preview_en(
                    input,
                    |key| {
                        assert_eq!(key, "fixture");
                        Some(1)
                    },
                    |_| false
                ),
                Some(format!("Voice call • {expected}"))
            );
        }
    }

    #[test]
    fn snapshot_resolves_direction_and_ordinals() {
        let mut row = direct();
        let input = super::CallPreviewInputs {
            message_key_id: Some("call:call:fixture"),
            message_from_me: true,
            outgoing_stage: Some(2),
            ..Default::default()
        };
        assert!(!format!("{input:?}").contains("fixture"));
        for state in 0..=15 {
            let expected = match state {
                1 => "Voice call • Connecting",
                2 | 3 => "Voice call • Ringing",
                4..=8 | 10..=14 => "Voice call • In call",
                _ => "Voice call",
            };
            assert_eq!(
                row.call_preview_en(
                    input,
                    |id| {
                        assert_eq!(id, "call:fixture");
                        Some(state)
                    },
                    |_| false
                )
                .unwrap(),
                expected
            );
        }
        assert_eq!(
            row.call_preview_en(
                super::CallPreviewInputs {
                    message_from_me: false,
                    ..input
                },
                |_| Some(1),
                |_| false
            )
            .unwrap(),
            "Voice call • Calling"
        );
        assert_eq!(
            row.call_preview_en(input, |_| None, |_| false).unwrap(),
            "Voice call"
        );
        assert_eq!(
            row.call_preview_en(
                super::CallPreviewInputs {
                    message_key_id: None,
                    ..input
                },
                |_| panic!(),
                |_| false
            )
            .unwrap(),
            "Voice call"
        );
        row.result = 3;
        assert_eq!(
            row.call_preview_en(input, |_| panic!(), |_| false).unwrap(),
            "Voice call"
        );
    }

    #[test]
    fn group_snapshot_uses_join_and_voice_exception() {
        let mut row = direct();
        row.group = Some("group".into());
        let input = super::CallPreviewInputs {
            message_key_id: Some("fixture"),
            message_from_me: true,
            ..Default::default()
        };
        assert_eq!(
            row.call_preview_en(input, |_| Some(6), |_| false).unwrap(),
            "Voice call"
        );
        row.local
            .as_mut()
            .unwrap()
            .apply_extra_columns(
                super::super::CallExtraColumns {
                    call_log_row_id: Some(0),
                    call_id: Some("fixture"),
                    ..Default::default()
                },
                |_| Ok(None),
            )
            .unwrap();
        assert_eq!(
            row.call_preview_en(input, |_| None, |_| false).unwrap(),
            "Voice call • 0 joined"
        );
        row.call_type = 2;
        row.result = 3;
        let incoming = super::CallPreviewInputs {
            message_from_me: false,
            ..input
        };
        assert_eq!(
            row.call_preview_en(incoming, |_| Some(3), |_| false)
                .unwrap(),
            "Voice chat • Ringing"
        );
        row.offer_silence_reason = 1;
        assert_eq!(
            row.call_preview_en(incoming, |_| panic!(), |_| false)
                .unwrap(),
            "Voice chat • 0 joined"
        );
    }

    #[test]
    fn group_preview_distinguishes_peer_from_account() {
        let mut row = direct();
        row.participants = vec![("peer".into(), 5), ("me".into(), 100), ("peer".into(), 2)];
        row.local
            .as_mut()
            .unwrap()
            .apply_extra_columns(
                super::super::CallExtraColumns {
                    call_log_row_id: Some(0),
                    call_id: Some("fixture"),
                    ..Default::default()
                },
                |_| Ok(None),
            )
            .unwrap();
        let active = super::GroupCallActivity {
            active: true,
            ringing: false,
        };
        let label = |r: &CallHistoryRow, peer| {
            r.group_preview_en(false, active, false, peer, |id| id == "me")
                .unwrap()
        };
        assert_eq!(label(&row, Some("peer")), "Didn't join yet");
        assert_eq!(label(&row, Some("me")), "Left group call");
        assert_eq!(label(&row, None), "Group call • You left");
        row.group = Some("group".into());
        assert_eq!(label(&row, None), "Voice call • 0 joined");
        row.participants.push(("peer".into(), 5));
        assert_eq!(label(&row, None), "Voice call • 1 joined");
        row.participants.push(("me".into(), 5));
        assert_eq!(label(&row, None), "Voice call • In call");
        row.call_type = 2;
        assert_eq!(label(&row, None), "Voice chat • In voice chat");
    }

    #[test]
    fn group_preview_ringing_and_silence_priority() {
        let mut row = direct();
        let activity = super::GroupCallActivity {
            active: true,
            ringing: true,
        };
        let label =
            |r: &CallHistoryRow, out| r.group_preview_en(out, activity, false, None, |_| false);
        assert_eq!(label(&row, false), None);
        row.call_type = 3;
        assert_eq!(label(&row, false).as_deref(), Some("Voice chat • Ringing"));
        assert_eq!(label(&row, true).as_deref(), Some("Voice chat • 0 joined"));
        row.result = 2;
        row.local.as_mut().unwrap().notification_mode = Some(CallNotificationMode::DoNotDisturb);
        assert_eq!(
            row.group_preview_en(false, Default::default(), false, None, |_| false)
                .as_deref(),
            Some("Silenced voice chat")
        );
        row.call_type = 0;
        row.participants = vec![("a".into(), 5), ("b".into(), 100)];
        assert_eq!(
            row.group_preview_en(false, Default::default(), false, None, |_| false)
                .as_deref(),
            Some("Silenced group call")
        );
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
