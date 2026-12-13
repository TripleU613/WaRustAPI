//! Android 2.26.43.72 call-log primary tap decisions. No call is placed.
use super::{CallGestureEffect, CallHistoryRow, CallLogItem};

/// Local A0l contact classification. This never carries an identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallTapContact {
    /// A0l has no current value.
    Missing,
    /// The single contact resolves to a UserJid.
    User,
    /// The single contact resolves to a GroupJid.
    Group,
    /// Neither GroupJid nor UserJid conversion succeeded.
    Other,
}

/// Read-only UI decision. No contact, call key or other private ID is exposed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallPrimaryPreview {
    /// FnB exits without a primary action.
    Ignored,
    /// The single non-group contact could not supply a user for the sheet.
    UnresolvedUser,
    /// EGW.A00 constructs OneOnOneCallConfirmationSheet.
    Confirmation {
        /// The tapped row's video flag.
        is_video: bool,
        /// The Android call_from_ui integer.
        call_from_ui: i32,
    },
    /// The group branch receives one resolved contact.
    Group {
        /// The tapped row's video flag.
        is_video: bool,
        /// DxN.A0d checks raw call types 2 and 3.
        is_voice_chat: bool,
    },
    /// The ad hoc branch takes the tapped key and an empty contact list.
    AdHoc {
        /// The tapped row's video flag.
        is_video: bool,
        /// Source code chosen from the latest local key lookup.
        call_from_ui: i32,
    },
}

impl CallGestureEffect {
    /// Preview only a Primary result for the item that generated it. For the
    /// ad hoc path, pass the current same-account key lookup, including None
    /// for a confirmed miss. A mismatched key or incomplete row is unresolved.
    /// Other paths ignore the lookup. No call or confirmation is dispatched.
    pub fn primary_preview(
        self,
        item: &CallLogItem<'_>,
        en5_a06: bool,
        property_234a: bool,
        contact: CallTapContact,
        call_size_type: Option<i32>,
        latest: Option<&CallHistoryRow>,
    ) -> Option<CallPrimaryPreview> {
        if self != Self::Primary {
            return None;
        }
        if en5_a06 || !property_234a {
            return Some(CallPrimaryPreview::Ignored);
        }
        let row = item.row;
        let is_video = row.video;
        // FnB.invoke 0e96..0ece chooses the key-only branch after A0U
        // and a separate null link check. A0x passes fromCallLog=true.
        if row.local.as_ref()?.call_link.is_none()
            && row
                .participant_summary()
                .0
                .group_without_jid_except_types_2_3
        {
            let link = match latest {
                Some(saved) if saved.key == row.key => saved.local.as_ref()?.call_link.is_some(),
                Some(_) => return None,
                None => false,
            };
            // onCallClick$1 01dc jumps to 01ec on a miss. Only a null
            // key at 01d8 takes the call_size_type branch at 01f2.
            let call_from_ui = if link { 0x55 } else { 0x4f };
            return Some(CallPrimaryPreview::AdHoc {
                is_video,
                call_from_ui,
            });
        }
        Some(match contact {
            CallTapContact::Missing => CallPrimaryPreview::Ignored,
            CallTapContact::Other => CallPrimaryPreview::UnresolvedUser,
            CallTapContact::User => CallPrimaryPreview::Confirmation {
                is_video,
                call_from_ui: source(call_size_type),
            },
            CallTapContact::Group => CallPrimaryPreview::Group {
                is_video,
                is_voice_chat: matches!(row.call_type, 2 | 3),
            },
        })
    }
}

// onCallClick$1 01f2..021a uses the nullable call_size_type argument.
fn source(size: Option<i32>) -> i32 {
    match size {
        Some(2) => 0x50,
        Some(4) => 0x56,
        _ => 0x4e,
    }
}

#[cfg(test)]
mod tests {
    use super::super::{CallHistoryColumns, CallHistoryKey, CallListSnapshot, CallSelection};
    use super::*;

    fn row() -> CallHistoryRow {
        CallHistoryColumns {
            video_call: 1,
            ..Default::default()
        }
        .project(
            CallHistoryKey {
                user: "12345@lid".into(),
                call_id: "private".into(),
                from_me: false,
                transaction_id: 0,
            },
            None,
            &[],
            |_| None,
        )
    }

    fn item(row: &CallHistoryRow) -> CallLogItem<'_> {
        CallListSnapshot {
            entries: vec![row],
            collapse_extra_call_logs: false,
        }
        .items_en(
            &CallSelection::default(),
            0,
            "en",
            None,
            |_| false,
            |_, _| None,
        )
        .unwrap()
        .entries
        .pop()
        .unwrap()
    }

    #[test]
    fn call_primary_sheet_requires_a_user_and_both_property_checks() {
        let r = row();
        let item = item(&r);
        for (size, code) in [(None, 78), (Some(2), 80), (Some(4), 86), (Some(-1), 78)] {
            let preview = |effect: CallGestureEffect, gate, enabled, contact| {
                effect.primary_preview(&item, gate, enabled, contact, size, None)
            };
            use CallGestureEffect::{Disabled, Primary};
            use CallPrimaryPreview::*;
            use CallTapContact::*;
            assert_eq!(preview(Disabled, false, true, User), None);
            assert_eq!(preview(Primary, true, true, User), Some(Ignored));
            assert_eq!(preview(Primary, false, false, User), Some(Ignored));
            assert_eq!(preview(Primary, false, true, Missing), Some(Ignored));
            assert_eq!(preview(Primary, false, true, Other), Some(UnresolvedUser));
            assert_eq!(
                preview(Primary, false, true, User),
                Some(Confirmation {
                    is_video: true,
                    call_from_ui: code
                })
            );
        }
    }

    #[test]
    fn call_primary_rechecks_adhoc_keys_and_uses_raw_voice_type() {
        let mut r = row();
        r.participants = vec![("one".into(), 0), ("two".into(), 5)];
        let mut latest = r.clone();
        let preview = |row: &CallHistoryRow, current: Option<&CallHistoryRow>| {
            CallGestureEffect::Primary.primary_preview(
                &item(row),
                false,
                true,
                CallTapContact::Group,
                Some(4),
                current,
            )
        };
        let adhoc = |call_from_ui| {
            Some(CallPrimaryPreview::AdHoc {
                is_video: true,
                call_from_ui,
            })
        };
        assert_eq!(preview(&r, None), adhoc(79));
        assert_eq!(preview(&r, Some(&latest)), adhoc(79));
        latest
            .local
            .as_mut()
            .unwrap()
            .apply_link_columns(Some(8), true, 0, |_| None);
        assert_eq!(preview(&r, Some(&latest)), adhoc(85));
        latest.key.transaction_id = 1;
        assert_eq!(preview(&r, Some(&latest)), None);
        for kind in [2, 3] {
            r.call_type = kind;
            assert_eq!(
                preview(&r, None),
                Some(CallPrimaryPreview::Group {
                    is_video: true,
                    is_voice_chat: true
                })
            );
        }
        r.call_type = 0;
        r.local
            .as_mut()
            .unwrap()
            .apply_link_columns(Some(2), true, 0, |_| None);
        assert_eq!(
            preview(&r, None),
            Some(CallPrimaryPreview::Group {
                is_video: true,
                is_voice_chat: false
            })
        );
    }
}
