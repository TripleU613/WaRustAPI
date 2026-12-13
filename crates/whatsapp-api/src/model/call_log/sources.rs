//! Display inputs for local call history from Android 2.26.43.72.
use super::{CallHistoryKey, CallHistoryRow, CallListSnapshot};

/// The two resolved cursor paths that construct Evb.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallListSource {
    /// FmN.invokeSuspend receives a history query result.
    History,
    /// FmR.invokeSuspend skips keys for which no row was found.
    SelectedKeys,
}

/// Current call and optional replacement for the displayed call list.
#[derive(Debug)]
pub struct CallListLoad<'a> {
    /// First resolved key before display filtering.
    pub current_key: Option<&'a CallHistoryKey>,
    /// None leaves the previous list intact. Some can hold an empty list.
    pub replacement: Option<CallListSnapshot<&'a CallHistoryRow>>,
}

impl CallListSource {
    /// Project one account's resolved local calls in cursor order. Supply the
    /// nullable full_history_mode argument, the observed 0x7976 feature value,
    /// and the optional key returned by FvZ. Requires completed link joins.
    /// Returns None if a required local projection is unavailable.
    pub fn load<'a>(
        self,
        rows: &'a [CallHistoryRow],
        full_history_mode: Option<bool>,
        feature_7976: bool,
        excluded: Option<&CallHistoryKey>,
    ) -> Option<CallListLoad<'a>> {
        // B20.A1V treats null as false. Both sites use 1vA.A0J(02X.A01).
        let collapse = !full_history_mode.unwrap_or(false) && feature_7976;
        let first = rows.first();
        let current_key = first.map(|r| &r.key);
        let publish = match self {
            Self::History => true,
            Self::SelectedKeys => match first {
                // FmR 0d18..0da8 branches to the key update on ineligible input.
                Some(row) if collapse => {
                    let checks = row.participant_summary().0;
                    checks.group_call
                        && !checks.group_without_jid_except_types_2_3
                        && row.local.as_ref()?.call_link.is_none()
                }
                _ => false,
            },
        };
        let replacement = if publish {
            let mut entries = Vec::new();
            for row in rows {
                row.local.as_ref()?;
                // CallLogActivityViewModel.A08 uses raw A08 even for video.
                // DxN.A0W is an incoming missed call, A0A is offer silence.
                let hidden = row.call_type == 3
                    || (row.call_type == 2
                        && !row.key.from_me
                        && row.result == 2
                        && row.offer_silence_reason == 3);
                if !hidden && Some(&row.key) != excluded {
                    entries.push(row);
                }
            }
            Some(CallListSnapshot {
                entries,
                collapse_extra_call_logs: collapse,
            })
        } else {
            None
        };
        Some(CallListLoad {
            current_key,
            replacement,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::CallHistoryColumns;
    use super::*;
    use CallListSource::{History, SelectedKeys};

    fn row(id: &str, kind: i32) -> CallHistoryRow {
        CallHistoryColumns {
            call_type: Some(kind),
            video_call: 1,
            call_result: 2,
            offer_silence_reason: Some(3),
            ..Default::default()
        }
        .project(
            CallHistoryKey {
                call_id: id.into(),
                user: "12345@lid".into(),
                transaction_id: 0,
                from_me: false,
            },
            None,
            &[],
            |_| None,
        )
    }

    #[test]
    fn history_preserves_first_key_while_filtering_raw_video_types() {
        let mut rows = [
            row("a", 3),
            row("b", 2),
            row("c", 2),
            row("d", 2),
            row("e", 0),
            row("f", 2),
        ];
        rows[2].key.from_me = true;
        rows[3].offer_silence_reason = 2;
        rows[5].result = 5;
        let load = History.load(&rows, None, true, Some(&rows[4].key)).unwrap();
        assert_eq!(load.current_key, Some(&rows[0].key));
        let snapshot = load.replacement.unwrap();
        assert!(snapshot.collapse_extra_call_logs);
        assert_eq!(snapshot.entries, [&rows[2], &rows[3], &rows[5]]);
        assert_eq!(
            snapshot.sections(|_| true, |_| "now".into()).unwrap().len(),
            2
        );
    }

    #[test]
    fn selected_key_skip_is_distinct_from_publishing_empty_history() {
        let mut rows = [row("a", 0)];
        assert!(
            SelectedKeys
                .load(&[], None, true, None)
                .unwrap()
                .replacement
                .is_none()
        );
        assert!(
            History
                .load(&[], None, true, None)
                .unwrap()
                .replacement
                .unwrap()
                .entries
                .is_empty()
        );
        for full in [None, Some(false), Some(true)] {
            for enabled in [false, true] {
                let collapse = enabled && full != Some(true);
                rows[0].group = None;
                assert!(
                    SelectedKeys
                        .load(&rows, full, enabled, None)
                        .unwrap()
                        .replacement
                        .is_none()
                );
                rows[0].group = Some("group".into());
                let load = SelectedKeys
                    .load(&rows, full, enabled, Some(&rows[0].key))
                    .unwrap();
                assert_eq!(load.current_key, Some(&rows[0].key));
                assert_eq!(load.replacement.is_some(), collapse);
                if let Some(list) = load.replacement {
                    assert!(list.entries.is_empty());
                }
                assert_eq!(
                    History
                        .load(&rows, full, enabled, None)
                        .unwrap()
                        .replacement
                        .unwrap()
                        .collapse_extra_call_logs,
                    collapse
                );
            }
        }
    }

    #[test]
    fn selected_group_uses_first_row_link_and_participant_map() {
        let mut rows = [row("a", 0), row("b", 0)];
        rows[1].group = Some("other".into());
        rows[0].participants = vec![("x".into(), 0), ("y".into(), 0)];
        let publishes = |r: &[CallHistoryRow]| {
            SelectedKeys
                .load(r, None, true, None)
                .unwrap()
                .replacement
                .is_some()
        };
        assert!(!publishes(&rows));
        rows[0].call_type = 2;
        assert!(publishes(&rows));
        rows[0].participants[1].0 = "x".into();
        assert!(!publishes(&rows));
        rows[0].group = Some("group".into());
        assert!(publishes(&rows));
        rows[0]
            .local
            .as_mut()
            .unwrap()
            .apply_link_columns(Some(5), true, 0, |_| None);
        assert!(!publishes(&rows));
        rows[0].local = None;
        assert!(SelectedKeys.load(&rows, None, true, None).is_none());
    }
}
