//! Local reminder notification decisions from Android 2.26.43.72.
use super::CallHistoryRow;

/// Fields resolved for the message associated with a reminder.
#[derive(Clone, Copy)]
pub struct ReminderMessage<'a> {
    /// Local 18U.A0i message type.
    pub kind: i32,
    /// BUW action names in source order. Supply an empty slice for other types.
    pub actions: &'a [Option<&'a str>],
}

/// Decision before creating or displaying a notification.
#[derive(Debug)]
pub enum ReminderDispatch<'a> {
    /// No matching pending reminder on the supplied row.
    Inactive,
    /// The referenced message is unavailable.
    MissingMessage,
    /// Neither normal reminders nor the payment exception permitted dispatch.
    Disabled,
    /// The local message is a revocation placeholder.
    Revoked,
    /// Ready for a platform dispatcher. No display has occurred yet.
    Ready(ReminderNotice<'a>),
}

/// An eligible notification bound to its original history snapshot.
pub struct ReminderNotice<'a> {
    row: &'a CallHistoryRow,
    id: &'a str,
    /// Android PendingIntent request code, independent of the logging ID.
    pub request_code: i32,
    /// Value of extra_center_initial_message.
    pub center_initial_message: bool,
}

impl std::fmt::Debug for ReminderNotice<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReminderNotice([redacted])")
    }
}

impl CallHistoryRow {
    /// Resolve a locally pending reminder by ID. Only matching pending records
    /// trigger the message lookup. The caller supplies the Android settings.
    pub fn reminder_dispatch<'a, 'm>(
        &'a self,
        id: &str,
        flags: i32,
        payment_enabled: bool,
        lookup: impl FnOnce(i64) -> Option<ReminderMessage<'m>>,
    ) -> ReminderDispatch<'a> {
        let Some(record) = self
            .local
            .as_ref()
            .and_then(|local| local.reminder.as_ref())
            .filter(|record| record.id == id && !record.notified)
        else {
            return ReminderDispatch::Inactive;
        };
        // ReminderNotificationHandler$handleNotification$1.invokeSuspend
        // 0274..02f6. 3Bb.A00 tests 0x3da5 bit 5. CVV.A00 uses only
        // 07Z.A0v's first element. The payment override is setting 0x5fd9.
        let Some(message) = lookup(record.message_row_id) else {
            return ReminderDispatch::MissingMessage;
        };
        if flags & 0x20 == 0
            && !(payment_enabled && message.actions.first() == Some(&Some("payment_reminder")))
        {
            return ReminderDispatch::Disabled;
        }
        // 1dX.A0Q reads 18U.A0i only after the settings gate.
        if matches!(message.kind, 15 | 64) {
            return ReminderDispatch::Revoked;
        }
        // 0318..039c uses Java String.hashCode over UTF-16 as Exo.A01's
        // request code. The full ID remains the repository key.
        let request_code = id
            .encode_utf16()
            .fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(i32::from(c)));
        ReminderDispatch::Ready(ReminderNotice {
            row: self,
            id: &record.id,
            request_code,
            center_initial_message: flags & 0x10 != 0,
        })
    }
}

impl ReminderNotice<'_> {
    /// Default resource 0x7f123de5 loaded at 03ea.
    pub const TITLE_EN: &'static str = "🔔 Reminder";
    /// F3q.A0N at 0494.
    pub const GROUP: &'static str = "group_reminders";
    /// Record explicit dispatch against the original snapshot. Invoke only
    /// after handing the notification to the platform.
    pub fn record_dispatched(self, tx: &mut crate::store::WriteTx<'_>) -> crate::Result<bool> {
        self.row.mark_reminder_notified(tx, self.id)
    }
}

impl std::fmt::Debug for ReminderMessage<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReminderMessage([redacted])")
    }
}

/// Message formatter selected by ReminderNotificationHandler.A00.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReminderContent {
    /// Ordinary message preview through 1xU.A0N.
    Message,
    /// Call preview through 1bD.A07 with an available call log.
    Call,
    /// Call message with no local log. The formatter is skipped.
    MissingCall,
}

/// Inputs for rendering an eligible notification. Identifiers remain private.
#[derive(Clone, Copy)]
pub struct ReminderPreview<'a> {
    /// Result of the chat-specific 0Fy.A0b check.
    pub generic: bool,
    /// Message key's outgoing flag.
    pub from_me: bool,
    /// Optional message sender from 18U.B6q.
    pub sender: Option<&'a str>,
    /// Chat identifier used only when the sender is absent.
    pub chat: Option<&'a str>,
    /// Which type of preview to resolve.
    pub content: ReminderContent,
}

impl std::fmt::Debug for ReminderPreview<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReminderPreview([redacted])")
    }
}

impl ReminderNotice<'_> {
    /// Compose the default English notification body lazily. The callbacks
    /// provide the contact display name and the selected formatter's text.
    /// The returned text may contain private content.
    pub fn body_en(
        &self,
        preview: ReminderPreview<'_>,
        resolve_name: impl FnOnce(&str) -> Option<String>,
        render: impl FnOnce(ReminderContent) -> Option<String>,
    ) -> Option<String> {
        compose_body(preview, resolve_name, render)
    }
}

fn compose_body(
    preview: ReminderPreview<'_>,
    resolve_name: impl FnOnce(&str) -> Option<String>,
    render: impl FnOnce(ReminderContent) -> Option<String>,
) -> Option<String> {
    // Android 2.26.43.72 ReminderNotificationHandler.A00 00a0..00be
    // returns resource 0x7f12280e before either private lookup.
    if preview.generic {
        return Some("Message".into());
    }
    // 00cc..0122 selects 0x7f12564b or falls back to the chat key.
    let name = if preview.from_me {
        Some("You".into())
    } else {
        preview.sender.or(preview.chat).and_then(resolve_name)
    };
    // 014c..019c skips FmQ for a missing 1eM.A02.
    let body = match preview.content {
        ReminderContent::MissingCall => None,
        kind => render(kind),
    };
    // 005c..0098 tests length, not trimmed length. 2L7.A1V orders
    // arguments for resource 0x7f123de4 as name followed by body.
    match (name.filter(|n| !n.is_empty()), body) {
        (None, body) => body,
        (Some(name), Some(body)) if !body.is_empty() => Some(format!("{name}: {body}")),
        (Some(name), _) => Some(name),
    }
}

#[cfg(test)]
mod preview_tests {
    use super::*;
    fn preview() -> ReminderPreview<'static> {
        ReminderPreview {
            generic: false,
            from_me: false,
            sender: Some("private-sender"),
            chat: Some("private-chat"),
            content: ReminderContent::Call,
        }
    }
    #[test]
    fn reminder_generic_never_resolves_private_fields() {
        let p = ReminderPreview {
            generic: true,
            ..preview()
        };
        assert_eq!(
            compose_body(p, |_| panic!(), |_| panic!()).as_deref(),
            Some("Message")
        );
        assert!(!format!("{p:?}").contains("private"));
    }
    #[test]
    fn reminder_missing_call_preserves_name_and_skips_formatter() {
        let p = ReminderPreview {
            content: ReminderContent::MissingCall,
            ..preview()
        };
        assert_eq!(
            compose_body(
                p,
                |s| {
                    assert_eq!(s, "private-sender");
                    Some("Ada".into())
                },
                |_| panic!()
            )
            .as_deref(),
            Some("Ada")
        );
        assert_eq!(compose_body(p, |_| None, |_| panic!()), None);
        assert_eq!(
            compose_body(
                ReminderPreview { from_me: true, ..p },
                |_| panic!(),
                |_| panic!()
            )
            .as_deref(),
            Some("You")
        );
    }
    #[test]
    fn reminder_body_fallbacks_and_empty_values() {
        let p = ReminderPreview {
            sender: None,
            content: ReminderContent::Message,
            ..preview()
        };
        let result = compose_body(
            p,
            |s| {
                assert_eq!(s, "private-chat");
                Some("Team".into())
            },
            |kind| {
                assert_eq!(kind, ReminderContent::Message);
                Some("hello".into())
            },
        );
        assert_eq!(result.as_deref(), Some("Team: hello"));
        assert_eq!(
            compose_body(preview(), |_| Some(" ".into()), |_| Some("call".into())).as_deref(),
            Some(" : call")
        );
        assert_eq!(
            compose_body(preview(), |_| Some("".into()), |_| Some("".into())).as_deref(),
            Some("")
        );
        assert_eq!(
            compose_body(
                ReminderPreview { chat: None, ..p },
                |_| panic!(),
                |_| Some("text".into())
            )
            .as_deref(),
            Some("text")
        );
    }
}
