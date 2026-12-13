//! Local call detail sections from Android 2.26.43.72 Fil.emit.
use super::{CallHistoryRow, CallListSnapshot};
use std::collections::HashMap;

/// Input to the account's localized date formatter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallDay {
    /// The original timestamp passes the local today predicate.
    Today,
    /// Only the timestamp plus 24 hours passes the predicate.
    Yesterday,
    /// Timestamp in milliseconds for 0Fe.A0K.
    Date(i64),
}

impl CallDay {
    // Fil.emit 0774..07cc and DlC.A0O 0392..03fa use a fixed day and Java long overflow.
    pub(super) fn resolve(t: i64, mut is_today: impl FnMut(i64) -> bool) -> Self {
        if is_today(t) {
            Self::Today
        } else if is_today(t.wrapping_add(86_400_000)) {
            Self::Yesterday
        } else {
            Self::Date(t)
        }
    }
}

/// A rendered heading or a zero-based position in the original snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallListItem {
    /// Date heading before a group of rows.
    Header {
        /// Rendered text used as the grouping key.
        label: String,
        /// Whether the collapsed list offers expansion.
        show_more: bool,
    },
    /// Original position before grouping or collapsing.
    Row(usize),
}

impl CallListSnapshot<&CallHistoryRow> {
    /// Project an ordered list of locally joined calls. Supply Android's local
    /// date test and label formatter. Equal rendered labels form one group.
    /// Returns None if a timestamp or required local projection is missing.
    pub fn sections(
        &self,
        mut is_today: impl FnMut(i64) -> bool,
        mut label: impl FnMut(CallDay) -> String,
    ) -> Option<Vec<CallListItem>> {
        let rows = &self.entries;
        let collapsed = self.collapse_extra_call_logs && rows.len() > 1;
        // Fil.emit 06c0..0742. Strict comparison keeps the first tied maximum.
        let mut newest = 0;
        if collapsed {
            let mut best = rows[0].timestamp_ms?;
            for (index, row) in rows.iter().enumerate().skip(1) {
                let timestamp = row.timestamp_ms?;
                if timestamp > best {
                    best = timestamp;
                    newest = index;
                }
            }
        }
        let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
        let mut positions = HashMap::new();
        for (i, row) in rows.iter().enumerate() {
            if collapsed && i != newest {
                continue;
            }
            let t = row.timestamp_ms?;
            let day = CallDay::resolve(t, &mut is_today);
            let key = label(day);
            let pos = *positions.entry(key.clone()).or_insert_with(|| {
                groups.push((key, Vec::new()));
                groups.len() - 1
            });
            groups[pos].1.push(i);
        }
        let mut output = Vec::new();
        for (label, indices) in groups {
            // Fil.emit 0808..0862 omits FCX only for a singleton with DxN.A0D.
            if indices.len() != 1 || rows[indices[0]].local.as_ref()?.call_link.is_none() {
                output.push(CallListItem::Header {
                    label,
                    show_more: collapsed,
                });
            }
            output.extend(indices.into_iter().map(CallListItem::Row));
        }
        Some(output)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{CallHistoryColumns, CallHistoryKey};
    use super::{CallDay, CallHistoryRow, CallListItem::*, CallListSnapshot};

    fn row(timestamp: i64, link: bool) -> CallHistoryRow {
        let mut r = CallHistoryColumns {
            timestamp,
            ..Default::default()
        }
        .project(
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
        r.local
            .as_mut()
            .unwrap()
            .apply_link_columns(Some(1), link, 0, |_| None);
        r
    }
    fn header(s: &str, show_more: bool) -> super::CallListItem {
        Header {
            label: s.into(),
            show_more,
        }
    }
    #[test]
    fn collapse_first_maximum_and_ignore_hidden_links() {
        let a = row(-7, true);
        let b = row(-1, false);
        let c = row(-1, true);
        let mut list = CallListSnapshot {
            entries: vec![&a, &b, &c],
            collapse_extra_call_logs: true,
        };
        assert_eq!(
            list.sections(|_| true, |_| "now".into()).unwrap(),
            [header("now", true), Row(1)]
        );
        list.entries.swap(1, 2);
        assert_eq!(list.sections(|_| true, |_| "now".into()).unwrap(), [Row(1)]);
        list.entries = vec![&b];
        assert_eq!(
            list.sections(|_| true, |_| "now".into()).unwrap(),
            [header("now", false), Row(0)]
        );
    }
    #[test]
    fn group_by_rendered_label_in_first_seen_order() {
        let a = row(3, true);
        let b = row(1, false);
        let c = row(4, true);
        let d = row(2, true);
        let list = CallListSnapshot {
            entries: vec![&a, &b, &c, &d],
            collapse_extra_call_logs: false,
        };
        assert_eq!(
            list.sections(
                |_| false,
                |day| match day {
                    CallDay::Date(3 | 4) => "A".into(),
                    CallDay::Date(1) => "B".into(),
                    _ => "C".into(),
                }
            )
            .unwrap(),
            [
                header("A", false),
                Row(0),
                Row(2),
                header("B", false),
                Row(1),
                Row(3)
            ]
        );
    }
    #[test]
    fn date_test_uses_fixed_day_and_signed_wrap() {
        let a = row(i64::MAX, false);
        let b = row(0, false);
        let list = CallListSnapshot {
            entries: vec![&a, &b],
            collapse_extra_call_logs: false,
        };
        let mut seen = Vec::new();
        let next = i64::MIN + 86_399_999;
        let out = list
            .sections(
                |t| {
                    seen.push(t);
                    t == next || t == 0
                },
                |d| format!("{d:?}"),
            )
            .unwrap();
        assert_eq!(seen, [i64::MAX, next, 0]);
        assert_eq!(
            out,
            [
                header("Yesterday", false),
                Row(0),
                header("Today", false),
                Row(1)
            ]
        );
    }
    #[test]
    fn incomplete_projection_and_empty_list_are_distinct() {
        let mut a = row(3, false);
        a.local = None;
        let mut b = row(5, false);
        b.timestamp_ms = None;
        let mut list = CallListSnapshot {
            entries: vec![],
            collapse_extra_call_logs: true,
        };
        assert_eq!(list.sections(|_| false, |_| String::new()), Some(vec![]));
        list.entries.push(&a);
        assert_eq!(list.sections(|_| false, |_| String::new()), None);
        list.entries.push(&b);
        assert_eq!(list.sections(|_| false, |_| String::new()), None);
    }
}
