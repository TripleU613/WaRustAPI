//! Android 2.26.43.72 DxN.equals for local cursor projections.
use super::CallHistoryRow;

impl CallHistoryRow {
    /// Compare two independently projected local rows from one account.
    /// None means missing inputs or an invalid Android assertion prerequisite.
    /// This does not replace Rust structural equality or the history lookup key.
    pub fn same_android_row(&self, other: &Self) -> Option<bool> {
        let a = self.local.as_ref()?;
        let b = other.local.as_ref()?;
        // DxN.equals 0024..0094 compares Fbk.A05, F5A and scalar columns.
        if a.row_id != b.row_id
            || self.key != other.key
            || self.video != other.video
            || a.duration != b.duration
            || a.bytes_transferred != b.bytes_transferred
            || self.result != other.result
        {
            return Some(false);
        }
        let mut complete = true;
        match (self.timestamp_ms, other.timestamp_ms) {
            (Some(x), Some(y)) if x != y => return Some(false),
            (Some(_), Some(_)) => {}
            _ => complete = false,
        }
        // A0F checks the notification invariant before comparing modes.
        for row in [self, other] {
            match row.notification_checks().mode_invariant_holds {
                Some(false) => return None,
                None => complete = false,
                Some(true) => {}
            }
        }
        if let (Some(x), Some(y)) = (a.notification_mode, b.notification_mode)
            && x != y
        {
            return Some(false);
        }
        // F1o.A00 supplies false for A06 on local rows. DxN.equals
        // 00b4..00ec then checks the group, joinable flag and offer reason.
        if self.group != other.group || a.joinable != b.joinable {
            return Some(false);
        }
        if !self.silence_invariant_holds(false) || !other.silence_invariant_holds(false) {
            return None;
        }
        if self.offer_silence_reason != other.offer_silence_reason {
            return Some(false);
        }
        match self.same_participant_map(other) {
            Some(false) => return Some(false),
            None => complete = false,
            Some(true) => {}
        }
        // 0100..0184 compares creator, random ID, link, A09, reminder,
        // telecom UUID and switch termination. The joined DxL is absent.
        match (&a.identifiers, &b.identifiers) {
            (Some(x), Some(y)) if x != y => return Some(false),
            (Some(_), Some(_)) => {}
            _ => complete = false,
        }
        if a.call_link != b.call_link
            || self.display_call_type() != other.display_call_type()
            || a.reminder != b.reminder
            || a.terminated_by_device_switch != b.terminated_by_device_switch
        {
            return Some(false);
        }
        // Ejw.equals also checks its private invitation string. Matching
        // creator and row ID alone cannot establish equal links.
        (complete && a.call_link.is_none()).then_some(true)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{CallHistoryColumns, CallHistoryKey, CallNotificationMode, LocalCallLink};
    use super::*;

    fn row() -> CallHistoryRow {
        let mut r = CallHistoryColumns::default().project(
            CallHistoryKey {
                call_id: "fixture".into(),
                user: "12345@lid".into(),
                from_me: false,
                transaction_id: 0,
            },
            None,
            &[],
            |_| None,
        );
        let d = r.local.as_mut().unwrap();
        d.apply_notification_columns(0, None, 0, 0, 0);
        d.apply_identifier_columns(0, None, None, |_| Ok(None))
            .unwrap();
        r
    }

    #[test]
    fn local_equality_uses_display_type_and_ignores_the_extra_join() {
        let mut a = row();
        a.video = true;
        let mut b = a.clone();
        b.call_type = 3;
        b.local
            .as_mut()
            .unwrap()
            .apply_extra_columns(
                super::super::CallExtraColumns {
                    call_log_row_id: Some(2),
                    call_id: Some("extra"),
                    ..Default::default()
                },
                |_| Ok(None),
            )
            .unwrap();
        assert_ne!(a, b);
        assert_eq!(a.same_android_row(&b), Some(true));
        assert_eq!(b.same_android_row(&a), Some(true));
        b.call_type = 1;
        assert_eq!(a.same_android_row(&b), Some(false));
        b.call_type = 0;
        b.local
            .as_mut()
            .unwrap()
            .apply_notification_columns(0, Some("reminder"), 0, 0, 0);
        assert_eq!(a.same_android_row(&b), Some(false));
    }

    #[test]
    fn local_equality_preserves_unknown_inputs_and_known_differences() {
        let a = row();
        let mut b = a.clone();
        b.local.as_mut().unwrap().identifiers = None;
        assert_eq!(a.same_android_row(&b), None);
        b.timestamp_ms = Some(1);
        assert_eq!(a.same_android_row(&b), Some(false));
        b.local = None;
        assert_eq!(a.same_android_row(&b), None);
        let mut b = a.clone();
        b.local.as_mut().unwrap().notification_mode = Some(CallNotificationMode::DisabledGroup);
        assert_eq!(a.same_android_row(&b), None);
        b.local.as_mut().unwrap().row_id = 42;
        assert_eq!(a.same_android_row(&b), Some(false));
        let mut b = a.clone();
        b.local.as_mut().unwrap().call_link = Some(LocalCallLink {
            row_id: 1,
            creator: None,
        });
        assert_eq!(a.same_android_row(&b), Some(false));
        assert_eq!(b.same_android_row(&b.clone()), None);
        let mut c = b.clone();
        c.local.as_mut().unwrap().call_link.as_mut().unwrap().row_id = 2;
        assert_eq!(c.same_android_row(&b), Some(false));
    }
}
