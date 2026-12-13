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
