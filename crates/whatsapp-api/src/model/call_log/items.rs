//! Android 2.26.43.72 CallLogActivityViewModel.A05 and FCa.
use super::{
    CallAppearance, CallClock, CallHistoryRow, CallListSnapshot, CallNotice, CallSelection,
    CallSelectionFlags,
};

/// A single English call detail item. Resource IDs remain unresolved for theming.
/// Optional text and time are absent when unavailable or inapplicable.
pub struct CallLogItem<'a> {
    /// Saved call from the source snapshot.
    pub row: &'a CallHistoryRow,
    /// Call type icon, icon color and label color.
    pub appearance: CallAppearance,
    /// Resolved default English call type label.
    pub heading: Option<&'static str>,
    /// Nullable audio/video icon. A05 supplies null.
    pub av_icon: Option<i32>,
    /// Adjusted or link timestamp in milliseconds.
    pub date_time_ms: Option<i64>,
    /// Regional English duration label.
    pub duration: Option<String>,
    /// Default English data transfer label.
    pub data: Option<String>,
    /// Caller line resolved within this account.
    pub caller: Option<String>,
    /// Optional silence label and icon after feature checks.
    pub notice: Option<CallNotice>,
    /// FCa.A0B, false in A05.
    pub platform_managed_background: bool,
    /// Selection membership and row clickability.
    pub flags: CallSelectionFlags,
}

impl std::fmt::Debug for CallLogItem<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CallLogItem([redacted])")
    }
}

impl<'a> CallListSnapshot<&'a CallHistoryRow> {
    /// Build all FCa rows before date grouping. Use the original section
    /// indexes to access items. Supply EN5.A1A, a duration locale, a clock
    /// sample, property values (including EN5.A06), and a local name lookup.
    /// Unresolved selection membership prevents publishing a partial list.
    pub fn items_en(
        &self,
        selection: &CallSelection<'_>,
        appearance_mode: i32,
        duration_locale: &str,
        clock: Option<CallClock>,
        enabled: impl Fn(&str) -> bool,
        mut name: impl FnMut(&str, i32) -> Option<String>,
    ) -> Option<CallListSnapshot<CallLogItem<'a>>> {
        let property_40cd = enabled("0x40cd");
        let en5_a06 = !selection.active() && enabled("EN5.A06");
        let mut entries = Vec::with_capacity(self.entries.len());
        for &row in &self.entries {
            let flags = selection.flags(row, en5_a06)?;
            let groups = row.participant_summary().0;
            let heading = row.heading_with_groups(groups).map(|h| h.resolve(&enabled));
            let notice = row
                .notice()
                .filter(|n| !n.requires_18a3 || enabled("0x18a3"));
            let caller = row.caller_modes_with_groups(groups).and_then(|modes| {
                let alternate = modes.property_off != modes.property_on && enabled("0x3d76");
                row.caller_line_with_modes(modes, alternate, &mut name)
            });
            // A05 006c clears v30 and 021a clears v37 before FCa.<init> at 0232.
            entries.push(CallLogItem {
                row,
                flags,
                heading,
                notice,
                caller,
                appearance: row.appearance(appearance_mode, property_40cd),
                av_icon: None,
                platform_managed_background: false,
                date_time_ms: row.display_timestamp_ms(clock),
                duration: row
                    .display_duration()
                    .and_then(|d| d.english_label(duration_locale)),
                data: row.data_usage_en(),
            });
        }
        Some(CallListSnapshot {
            entries,
            collapse_extra_call_logs: self.collapse_extra_call_logs,
        })
    }
}

impl CallListSnapshot<CallLogItem<'_>> {
    /// FgL.invoke changes only selection and clickability. Returns the number
    /// of changed items. Unknown membership leaves the entire list unchanged.
    pub fn refresh_selection(
        &mut self,
        selection: &CallSelection<'_>,
        en5_a06: bool,
    ) -> Option<usize> {
        let mut changes = Vec::new();
        for (index, item) in self.entries.iter().enumerate() {
            let flags = selection.flags(item.row, en5_a06)?;
            if flags != item.flags {
                changes.push((index, flags));
            }
        }
        for &(index, flags) in &changes {
            self.entries[index].flags = flags;
        }
        Some(changes.len())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{CallHistoryColumns, CallHistoryKey};
    use super::*;

    fn row(id: i64) -> CallHistoryRow {
        let mut r = CallHistoryColumns {
            row_id: id,
            call_result: 5,
            duration: 65,
            bytes_transferred: 12,
            timestamp: 55,
            ..Default::default()
        }
        .project(
            CallHistoryKey {
                user: "12345@lid".into(),
                call_id: format!("private{id}"),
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
    fn call_items_change_only_clickability_and_selection() {
        let (a, b) = (row(1), row(2));
        let list = CallListSnapshot {
            entries: vec![&a, &b],
            collapse_extra_call_logs: true,
        };
        let mut selected = CallSelection::default();
        let mut items = list
            .items_en(
                &selected,
                1,
                "en-CA",
                None,
                |p| p == "EN5.A06",
                |_, _| panic!(),
            )
            .unwrap();
        let item = &items.entries[0];
        assert_eq!(item.appearance, a.appearance(1, false));
        assert_eq!(
            item.duration,
            a.display_duration().unwrap().english_label("en-CA")
        );
        assert!(item.duration.is_some() && item.data.is_some());
        assert!(
            item.av_icon.is_none() && !item.platform_managed_background && !item.flags.display_flag
        );
        assert_eq!(format!("{item:?}"), "CallLogItem([redacted])");
        let duration = item.duration.as_ref().unwrap().as_ptr();
        assert_eq!(selected.set_selected(&a, true), Some(true));
        assert_eq!(items.refresh_selection(&selected, true), Some(2));
        assert!(items.entries[0].flags.selected);
        assert!(!items.entries[1].flags.selected);
        assert!(items.entries.iter().all(|i| i.flags.display_flag));
        assert_eq!(items.refresh_selection(&selected, true), Some(0));
        assert_eq!(
            items.entries[0].duration.as_ref().unwrap().as_ptr(),
            duration
        );
        assert!(items.collapse_extra_call_logs);
    }

    #[test]
    fn call_items_abort_flag_refresh_on_unresolved_link_comparison() {
        let a = row(1);
        let mut b = row(2);
        b.local
            .as_mut()
            .unwrap()
            .apply_link_columns(Some(4), true, 0, |_| None);
        let other = b.clone();
        let mut selected = CallSelection::default();
        let list = CallListSnapshot {
            entries: vec![&a, &b],
            collapse_extra_call_logs: false,
        };
        let mut items = list
            .items_en(&selected, 0, "en", None, |_| true, |_, _| None)
            .unwrap();
        assert_eq!(items.entries[1].date_time_ms, Some(55));
        assert_eq!(selected.set_selected(&other, true), Some(true));
        assert_eq!(items.refresh_selection(&selected, true), None);
        assert!(items.entries.iter().all(|i| !i.flags.display_flag));
    }

    #[test]
    fn call_items_resolve_an_incoming_group_name_only_on_initial_build() {
        let mut a = row(1);
        a.participants = vec![("one".into(), 5), ("two".into(), 5)];
        let list = CallListSnapshot {
            entries: vec![&a],
            collapse_extra_call_logs: false,
        };
        let mut selection = CallSelection::default();
        let mut lookups = 0;
        let mut items = list
            .items_en(
                &selection,
                0,
                "en",
                None,
                |p| p == "0x3d76",
                |user, mode| {
                    assert_eq!(user, a.key.user);
                    assert_eq!(mode, -1);
                    lookups += 1;
                    Some("Private Name".to_owned())
                },
            )
            .unwrap();
        assert_eq!(
            items.entries[0].caller.as_deref(),
            Some("Private Name called")
        );
        assert!(!format!("{items:?}").contains("Private Name"));
        selection.set_selected(&a, true).unwrap();
        assert_eq!(items.refresh_selection(&selection, false), Some(1));
        assert_eq!(lookups, 1);
    }
}
