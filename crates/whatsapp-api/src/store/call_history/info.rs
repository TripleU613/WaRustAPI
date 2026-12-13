//! Offline Android 2.26.43.72 call-info joins. See docs/protocol/call-log.md.
use super::{CallHistoryKey, CallHistoryRow, ReadTx, Result};

/// One same-account message joined through message_call_log to call_log.
/// Supply raw database facts before participant and key resolution.
#[derive(Clone, Copy)]
pub struct CallInfoRow<'a> {
    /// Message chat_row_id.
    pub chat_row_id: i64,
    /// Message type.
    pub message_type: i32,
    /// Android message sort_id, independent of the call timestamp.
    pub sort_id: i64,
    /// Linked call_log._id.
    pub call_row_id: i64,
    /// Raw group_jid_row_id. SQL NULL is distinct from zero.
    pub group_row_id: Option<i64>,
    /// Raw call_log.from_me. The received query tests exact zero.
    pub from_me: Option<i32>,
    /// A participant row exists even if its user cannot be resolved.
    pub has_participant_row: bool,
    /// A non-null joinable_call_log.call_log_row_id, including zero.
    pub has_joinable_row: bool,
    /// F1o.A01 result. Unresolved users consume a cursor slot.
    pub key: Option<&'a CallHistoryKey>,
}

impl std::fmt::Debug for CallInfoRow<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CallInfoRow([redacted])")
    }
}

/// Android local history queries, distinct from event-page inspection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallInfoQuery {
    /// 0kd.A09, up to 100 matching rows with participants.
    Group,
    /// 0kd.A0A, both directions. Negative limits are unbounded.
    User(i32),
    /// 0kd.A0B, only incoming rows. Negative limits are unbounded.
    Received(i32),
}

impl CallInfoQuery {
    fn selected<'a>(self, chat: i64, rows: &[CallInfoRow<'a>]) -> Vec<CallInfoRow<'a>> {
        // 0kd.A09 0032, A0A 002e and A0B 0034 share the type and
        // join exclusions. Only A09 omits the participant anti-join.
        let mut selected: Vec<_> = rows
            .iter()
            .copied()
            .filter(|r| {
                r.message_type == 90
                    && r.chat_row_id == chat
                    && !r.has_joinable_row
                    && (self == Self::Group
                        || (r.group_row_id == Some(0)
                            && !r.has_participant_row
                            && (!matches!(self, Self::Received(_)) || r.from_me == Some(0))))
            })
            .collect();
        selected.sort_by_key(|r| std::cmp::Reverse(r.sort_id));
        let limit = match self {
            Self::Group => 100,
            Self::User(n) | Self::Received(n) => usize::try_from(n).unwrap_or(usize::MAX),
        };
        selected.truncate(limit);
        selected
    }

    /// Read trusted saved calls in one account snapshot. Supply same-generation
    /// Android join rows. The SQL limit precedes key resolution, so an
    /// unresolved or stale link does not pull another call into the result.
    /// Rows with equal sort IDs retain input order.
    pub fn read(
        self,
        tx: &ReadTx<'_>,
        chat_row_id: i64,
        rows: &[CallInfoRow<'_>],
    ) -> Result<Vec<CallHistoryRow>> {
        let mut calls = Vec::new();
        for link in self.selected(chat_row_id, rows) {
            // 0kd.A01 skips a null F1o.A04 result after cursor selection.
            let Some(key) = link.key else { continue };
            if key.from_me != link.from_me.is_some_and(|n| n > 0) {
                continue;
            }
            let Some(call) = key.read_local(tx)? else {
                continue;
            };
            let Some(details) = call.local.as_ref() else {
                continue;
            };
            // A saved key can have been replaced since the supplied snapshot.
            if details.row_id != link.call_row_id || details.extra.is_some() {
                continue;
            }
            if self != Self::Group && (call.group.is_some() || !call.participants.is_empty()) {
                continue;
            }
            calls.push(call);
        }
        Ok(calls)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::call_log::CallHistoryColumns;
    use crate::store::{MasterKey, tests::temp_store};
    fn link() -> CallInfoRow<'static> {
        CallInfoRow {
            chat_row_id: 8,
            message_type: 90,
            sort_id: 0,
            call_row_id: 1,
            group_row_id: Some(0),
            from_me: Some(0),
            has_participant_row: false,
            has_joinable_row: false,
            key: None,
        }
    }

    #[test]
    fn call_info_filters_raw_joins_before_signed_order_and_limit() {
        let base = link();
        let rows = [
            CallInfoRow {
                message_type: 89,
                ..base
            },
            CallInfoRow {
                chat_row_id: 9,
                ..base
            },
            CallInfoRow {
                has_joinable_row: true,
                ..base
            },
            CallInfoRow {
                group_row_id: None,
                ..base
            },
            CallInfoRow {
                group_row_id: Some(1),
                ..base
            },
            CallInfoRow {
                has_participant_row: true,
                ..base
            },
            CallInfoRow {
                from_me: None,
                ..base
            },
            CallInfoRow {
                from_me: Some(-1),
                ..base
            },
            CallInfoRow {
                sort_id: i64::MAX,
                from_me: Some(1),
                ..base
            },
            CallInfoRow {
                sort_id: i64::MIN,
                ..base
            },
            base,
        ];
        let ids = |q: CallInfoQuery| {
            q.selected(8, &rows)
                .into_iter()
                .map(|r| r.sort_id)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(CallInfoQuery::Received(-1)), [0, i64::MIN]);
        assert_eq!(ids(CallInfoQuery::User(-1)), [i64::MAX, 0, 0, 0, i64::MIN]);
        assert_eq!(ids(CallInfoQuery::User(1)), [i64::MAX]);
        assert!(ids(CallInfoQuery::Received(0)).is_empty());
        assert_eq!(ids(CallInfoQuery::Group).len(), 8);
        let many: Vec<_> = (0..105)
            .map(|i| CallInfoRow {
                call_row_id: i,
                ..base
            })
            .collect();
        let limited = CallInfoQuery::Group.selected(8, &many);
        assert_eq!(limited.len(), 100);
        assert_eq!(limited[99].call_row_id, 99);
    }

    #[test]
    fn saved_call_info_works_without_journal_and_skips_stale_links_after_limit() {
        let (_dir, db) = temp_store(MasterKey::from_bytes([19; 32]));
        let key = CallHistoryKey {
            call_id: "private".into(),
            user: "12345@lid".into(),
            from_me: false,
            transaction_id: -1,
        };
        let mut call = CallHistoryColumns {
            row_id: 1,
            ..Default::default()
        }
        .project(key.clone(), None, &[], |_| None);
        db.write(|tx| call.save_local(tx)).unwrap();
        let head = db.journal_head().unwrap();
        let valid = CallInfoRow {
            key: Some(&key),
            ..link()
        };
        let rows = [
            valid,
            CallInfoRow {
                sort_id: 3,
                key: None,
                ..valid
            },
            CallInfoRow {
                sort_id: 2,
                call_row_id: 22,
                ..valid
            },
            CallInfoRow {
                sort_id: 1,
                from_me: Some(1),
                ..valid
            },
            valid,
        ];
        let read = |q: CallInfoQuery| db.read(|tx| q.read(tx, 8, &rows)).unwrap();
        assert!(read(CallInfoQuery::User(3)).is_empty());
        assert_eq!(read(CallInfoQuery::Received(3)), [call.clone()]);
        assert_eq!(read(CallInfoQuery::User(-1)), [call.clone(), call.clone()]);
        call.participants.push(("private".into(), 5));
        db.write(|tx| call.save_local(tx)).unwrap();
        assert!(read(CallInfoQuery::User(-1)).is_empty());
        assert_eq!(read(CallInfoQuery::Group), [call.clone(), call]);
        db.write(|tx| key.delete_local(tx)).unwrap();
        assert!(read(CallInfoQuery::Group).is_empty());
        assert_eq!(db.journal_head().unwrap(), head);
        assert!(!format!("{valid:?}").contains("private"));
    }
}
