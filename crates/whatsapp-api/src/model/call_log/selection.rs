//! Local selection state for Android 2.26.43.72 CallLogActivityViewModel.
use super::{CallHistoryKey, CallHistoryRow};
use std::collections::HashMap;

/// A single account's selected local snapshots. The row ID indexes candidates
/// only. Different revisions of the same row can compare unequal.
#[derive(Default)]
pub struct CallSelection<'a> {
    rows: HashMap<i64, Vec<&'a CallHistoryRow>>,
    count: usize,
}

impl std::fmt::Debug for CallSelection<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CallSelection")
            .field("count", &self.count)
            .finish_non_exhaustive()
    }
}

/// The two booleans checked by FgL.invoke when refreshing a displayed row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallSelectionFlags {
    /// FCa.A0D, membership in the selected set.
    pub selected: bool,
    /// FCa.A0C from A0z. Its visual meaning remains unverified.
    pub display_flag: bool,
}

impl<'a> CallSelection<'a> {
    /// A0B publishes the size of the selected set.
    pub fn count(&self) -> usize {
        self.count
    }

    /// A0B publishes nonempty selection through A0n.
    pub fn active(&self) -> bool {
        self.count != 0
    }

    // DxN.equals tests reference identity first and Fbk.A05 before all
    // other values. A definitive match wins over any unresolved comparison.
    fn locate(&self, row: &CallHistoryRow) -> Option<(i64, Option<usize>)> {
        let id = row.local.as_ref()?.row_id;
        let Some(bucket) = self.rows.get(&id) else {
            return Some((id, None));
        };
        let mut known = true;
        for (index, &prior) in bucket.iter().enumerate() {
            if std::ptr::eq(row, prior) {
                return Some((id, Some(index)));
            }
            match row.same_android_row(prior) {
                Some(true) => return Some((id, Some(index))),
                Some(false) => {}
                None => known = false,
            }
        }
        known.then_some((id, None))
    }

    /// Include or exclude a local snapshot. Returns whether the set changed.
    /// An unknown comparison or wire candidate leaves the set untouched.
    pub fn set_selected(&mut self, row: &'a CallHistoryRow, selected: bool) -> Option<bool> {
        let (id, index) = self.locate(row)?;
        match (selected, index) {
            (true, None) => {
                self.rows.entry(id).or_default().push(row);
                self.count += 1;
            }
            (false, Some(index)) => {
                let rows = self.rows.get_mut(&id)?;
                rows.swap_remove(index);
                if rows.is_empty() {
                    self.rows.remove(&id);
                }
                self.count -= 1;
            }
            _ => return Some(false),
        }
        Some(true)
    }

    /// A05 builds FCa with membership and the A0z flag. An active selection
    /// short-circuits the EN5.A06 property read.
    pub fn flags(&self, row: &CallHistoryRow, en5_a06: bool) -> Option<CallSelectionFlags> {
        let (_, index) = self.locate(row)?;
        Some(CallSelectionFlags {
            selected: index.is_some(),
            display_flag: self.active() || !en5_a06,
        })
    }

    /// FgL.invoke 00ce..0160 reuses rows when both flags match. Returns
    /// whether replacement is needed. Unknown inputs preserve prior state.
    pub fn refresh(
        &self,
        row: &CallHistoryRow,
        en5_a06: bool,
        prior: &mut CallSelectionFlags,
    ) -> Option<bool> {
        let next = self.flags(row, en5_a06)?;
        if *prior == next {
            return Some(false);
        }
        *prior = next;
        Some(true)
    }
}

/// Borrowed call detail list for one account. Removing a display entry never
/// modifies the underlying saved history.
#[derive(Debug, Default)]
pub struct CallHistoryDisplay<'a> {
    /// Visible rows in display order.
    pub rows: Vec<&'a CallHistoryRow>,
    /// Current F5A key, A00 in CallLogActivityViewModel.
    pub current_key: Option<&'a CallHistoryKey>,
    /// A12, eligible for replacement with the first surviving group or link.
    pub a12: Option<&'a CallHistoryRow>,
    /// A13, cleared on a matching removal.
    pub a13: Option<&'a CallHistoryRow>,
    /// Selected snapshots, including any outside the displayed list.
    pub selection: CallSelection<'a>,
}

/// Local effects requested by Android 2.26.43.72 CallLogActivityViewModel.A0G.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CallRemovalEffects {
    /// Number of visible rows removed, counting separate revisions.
    pub removed_rows: usize,
    /// A0B is requested only when the selected set lost a member.
    pub refresh_selection: bool,
    /// The view model posts A0X when the last visible row leaves and notification is enabled.
    pub notify_empty: bool,
    /// The view model takes its A0k/A0A branch.
    pub refresh_details: bool,
}

impl CallHistoryDisplay<'_> {
    /// Apply an A0G removal event using normalized account-local keys.
    /// Caller supplies the final boolean from the Android invocation.
    pub fn apply_removals(
        &mut self,
        removed: &[CallHistoryKey],
        notify_when_empty: bool,
    ) -> CallRemovalEffects {
        // 0000..0094 extracts F5A into a set and 6oj.A1O preserves nonmembers.
        let keys: std::collections::HashSet<_> = removed.iter().collect();
        let before = self.rows.len();
        self.rows.retain(|row| !keys.contains(&row.key));
        let removed_rows = before - self.rows.len();
        // 07Z.A0v returns element zero or null. Each reference is conditional
        // on its own previous key, independent of displayed membership.
        let first = self.rows.first().copied();
        if self.current_key.is_some_and(|key| keys.contains(key)) {
            self.current_key = first.map(|row| &row.key);
        }
        let clear_a13 = self.a13.is_some_and(|row| keys.contains(&row.key));
        if clear_a13 {
            self.a13 = None;
        }
        let replace_a12 = self.a12.is_some_and(|row| keys.contains(&row.key));
        if replace_a12 {
            // 0102..0120 tests only the first survivor, never later rows.
            self.a12 = first.filter(|row| {
                row.local.as_ref().is_some_and(|d| d.call_link.is_some())
                    || row
                        .participant_summary()
                        .0
                        .group_without_jid_except_types_2_3
            });
        }
        // Fgi.invoke case 29 (093c..0966) compares keys, not DxN.equals.
        let old_count = self.selection.count;
        self.selection.rows.retain(|_, bucket| {
            bucket.retain(|row| !keys.contains(&row.key));
            !bucket.is_empty()
        });
        self.selection.count = self.selection.rows.values().map(Vec::len).sum();
        // 0142..019e exits on nonempty-to-empty even when A0X is disabled.
        let became_empty = before != 0 && self.rows.is_empty();
        CallRemovalEffects {
            removed_rows,
            refresh_selection: self.selection.count != old_count,
            notify_empty: became_empty && notify_when_empty,
            refresh_details: !became_empty && (removed_rows != 0 || clear_a13 || replace_a12),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{CallHistoryColumns, CallHistoryKey};
    use super::*;
    fn fixture(id: i64) -> CallHistoryRow {
        let mut r = CallHistoryColumns {
            row_id: id,
            ..Default::default()
        }
        .project(
            CallHistoryKey {
                call_id: "hidden".into(),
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
    fn selection_refresh_updates_other_rows_only_when_the_flag_changes() {
        let a = fixture(1);
        let b = fixture(2);
        let duplicate = a.clone();
        let mut set = CallSelection::default();
        let mut first = set.flags(&a, true).unwrap();
        let mut second = set.flags(&b, true).unwrap();
        let mut other_setting = set.flags(&b, false).unwrap();
        assert!(!first.selected && !first.display_flag && other_setting.display_flag);
        assert_eq!(set.set_selected(&a, true), Some(true));
        assert_eq!(set.set_selected(&duplicate, true), Some(false));
        assert_eq!(set.count(), 1);
        assert_eq!(set.refresh(&a, true, &mut first), Some(true));
        assert!(first.selected && first.display_flag);
        assert_eq!(set.refresh(&b, true, &mut second), Some(true));
        assert!(!second.selected && second.display_flag);
        assert_eq!(set.refresh(&b, false, &mut other_setting), Some(false));
        assert_eq!(set.refresh(&a, true, &mut first), Some(false));
        assert_eq!(set.set_selected(&duplicate, false), Some(true));
        assert!(!set.active());
        assert_eq!(set.refresh(&b, true, &mut second), Some(true));
        assert!(!second.display_flag);
    }

    #[test]
    fn selection_handles_revisions_identity_and_unknown_membership() {
        let mut a = fixture(1);
        a.local.as_mut().unwrap().identifiers = None;
        let copy = a.clone();
        let mut changed = a.clone();
        changed.result = 5;
        let mut candidate = fixture(2);
        candidate.local = None;
        let mut set = CallSelection::default();
        let mut flags = set.flags(&a, true).unwrap();
        let original = flags;
        assert_eq!(set.set_selected(&candidate, true), None);
        assert_eq!(set.set_selected(&a, true), Some(true));
        assert_eq!(set.set_selected(&copy, false), None);
        assert_eq!(set.refresh(&copy, true, &mut flags), None);
        assert_eq!(flags, original);
        assert_eq!(set.set_selected(&changed, true), Some(true));
        assert_eq!(set.count(), 2);
        assert!(!format!("{set:?}").contains("hidden"));
        assert_eq!(set.set_selected(&a, false), Some(true));
        assert!(set.flags(&changed, true).unwrap().selected);
        assert_eq!(set.set_selected(&changed, false), Some(true));
        assert_eq!(set.count(), 0);
    }

    #[test]
    fn selection_refresh_matrix_covers_all_prior_flags() {
        let rows: Vec<_> = (0..6).map(fixture).collect();
        for mask in 0u32..64 {
            let mut selected = CallSelection::default();
            for (i, r) in rows.iter().enumerate() {
                selected.set_selected(r, mask & (1 << i) != 0).unwrap();
            }
            assert_eq!(selected.count(), mask.count_ones() as usize);
            for (i, r) in rows.iter().enumerate() {
                for property in [true, false] {
                    let expected = CallSelectionFlags {
                        selected: mask & (1 << i) != 0,
                        display_flag: mask != 0 || !property,
                    };
                    for old in 0..4 {
                        let mut actual = CallSelectionFlags {
                            selected: old & 1 != 0,
                            display_flag: old & 2 != 0,
                        };
                        let changed = actual != expected;
                        assert_eq!(selected.refresh(r, property, &mut actual), Some(changed));
                        assert_eq!(actual, expected);
                    }
                }
            }
        }
    }
    #[test]
    fn removal_matches_keys_across_revisions_and_preserves_survivor_order() {
        let a = fixture(1);
        let mut revision = fixture(2);
        revision.result = 7;
        let mut b = fixture(3);
        b.key.transaction_id = 42;
        let mut group = fixture(4);
        group.key.from_me = true;
        group.participants = vec![("a".into(), 2), ("b".into(), 5)];
        let mut display = CallHistoryDisplay {
            rows: vec![&a, &b, &revision, &group],
            current_key: Some(&a.key),
            a12: Some(&a),
            a13: Some(&revision),
            ..Default::default()
        };
        for r in [&a, &revision, &b] {
            assert_eq!(display.selection.set_selected(r, true), Some(true));
        }
        let keys = [a.key.clone(), a.key.clone()];
        assert_eq!(
            display.apply_removals(&keys, true),
            CallRemovalEffects {
                removed_rows: 2,
                refresh_selection: true,
                notify_empty: false,
                refresh_details: true
            }
        );
        assert_eq!(display.rows, [&b, &group]);
        assert_eq!(display.current_key, Some(&b.key));
        assert!(display.a12.is_none() && display.a13.is_none());
        assert_eq!(display.selection.count(), 1);
        assert_eq!(
            display.apply_removals(&keys, true),
            CallRemovalEffects::default()
        );
        display.a12 = Some(&b);
        display.apply_removals(std::slice::from_ref(&b.key), false);
        assert_eq!(display.a12, Some(&group));
    }

    #[test]
    fn removal_empty_transition_and_hidden_selection_are_independent() {
        let a = fixture(1);
        for notify in [true, false] {
            let mut display = CallHistoryDisplay {
                rows: vec![&a],
                current_key: Some(&a.key),
                a12: Some(&a),
                a13: Some(&a),
                ..Default::default()
            };
            let keys = std::slice::from_ref(&a.key);
            let effects = display.apply_removals(keys, notify);
            assert_eq!(
                effects,
                CallRemovalEffects {
                    removed_rows: 1,
                    refresh_selection: false,
                    notify_empty: notify,
                    refresh_details: false
                }
            );
            assert!(
                display.current_key.is_none() && display.a12.is_none() && display.a13.is_none()
            );
            display.selection.set_selected(&a, true).unwrap();
            assert_eq!(
                display.apply_removals(keys, true),
                CallRemovalEffects {
                    refresh_selection: true,
                    ..Default::default()
                }
            );
            display.a13 = Some(&a);
            assert_eq!(
                display.apply_removals(keys, true),
                CallRemovalEffects {
                    refresh_details: true,
                    ..Default::default()
                }
            );
        }
    }
}
