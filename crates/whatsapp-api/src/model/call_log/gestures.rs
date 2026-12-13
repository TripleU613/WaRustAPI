//! Local Android 2.26.43.72 call-row gestures, without dispatching call actions.
use super::{CallLogItem, CallRowBackground, CallRowStyle, CallSelection};

/// Gesture delivered to a bound DlC row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallGesture {
    /// F5S.onClick case 11.
    Tap,
    /// F5Z.onLongClick case 2.
    LongPress,
}

/// Immediate visual changes when the bound check differs from the new state.
/// Cancel any previous pending restore for this holder before applying this.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CallCheckTransition {
    /// Immediate background before any delayed callback.
    pub background: CallRowBackground,
    /// True starts SelectionCheckView.A02, false starts its A03 animation set.
    pub checked: bool,
    /// Delay before restoring the selectable theme, if requested.
    pub restore_selectable_after_ms: Option<u64>,
}

/// Result of a local call-row gesture. The caller refreshes the list separately.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallGestureEffect {
    /// No ordinary tap handler is installed.
    Disabled,
    /// Tap outside selection mode. The primary action is left to the caller.
    Primary,
    /// Membership changed. A long press is consumed even without a visual update.
    Selection {
        /// Membership after toggling.
        selected: bool,
        /// Number of selected calls, including offscreen rows.
        count: usize,
        /// Present only when the actual check differs from the new membership.
        transition: Option<CallCheckTransition>,
    },
}

impl<'a> CallSelection<'a> {
    /// Apply a gesture to a bound row. Supply the holder's current check state,
    /// which can differ from the last bound item during a refresh. An unknown
    /// membership comparison returns None and leaves selection untouched.
    pub fn gesture(
        &mut self,
        item: &CallLogItem<'a>,
        gesture: CallGesture,
        style: CallRowStyle,
        en5_a06: bool,
    ) -> Option<CallGestureEffect> {
        // DlC.A0O gates taps only. FnB.invoke 0dd6 tests active selection,
        // whereas Fn2.invoke 0676 goes directly to the membership test.
        if gesture == CallGesture::Tap {
            if !item.flags.display_flag {
                return Some(CallGestureEffect::Disabled);
            }
            if !self.active() {
                return Some(CallGestureEffect::Primary);
            }
        }
        let selected = !self.flags(item.row, en5_a06)?.selected;
        self.set_selected(item.row, selected)?;
        let transition = (style.check.unwrap_or(false) != selected).then(|| {
            // Fmt.invoke reads A0z after A0B has updated the selection count.
            let clickable = self.active() || !en5_a06;
            let background = item.background(style, clickable, selected);
            // DlC.A00 0060..0074 posts FeY case 26 only for an animated
            // transition back to the selectable theme.
            let restore = background == CallRowBackground::Selectable;
            CallCheckTransition {
                checked: selected,
                background: if restore {
                    CallRowBackground::Clear
                } else {
                    background
                },
                restore_selectable_after_ms: restore.then_some(1),
            }
        });
        Some(CallGestureEffect::Selection {
            selected,
            count: self.count(),
            transition,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::{CallHistoryColumns, CallHistoryKey, CallHistoryRow, CallListSnapshot};
    use super::*;
    fn row(id: i64) -> CallHistoryRow {
        CallHistoryColumns {
            row_id: id,
            ..Default::default()
        }
        .project(
            CallHistoryKey {
                user: "12345@lid".into(),
                call_id: id.to_string(),
                from_me: false,
                transaction_id: 0,
            },
            None,
            &[],
            |_| None,
        )
    }
    fn style(check: Option<bool>) -> CallRowStyle {
        CallRowStyle {
            font_scale: 1.0,
            wds_list_item: false,
            check,
        }
    }

    #[test]
    fn call_gesture_long_press_enters_selection_and_tap_leaves() {
        let row = row(1);
        let list = CallListSnapshot {
            entries: vec![&row],
            collapse_extra_call_logs: false,
        };
        let mut selection = CallSelection::default();
        let mut items = list
            .items_en(&selection, 0, "en", None, |_| true, |_, _| None)
            .unwrap();
        assert_eq!(
            selection.gesture(&items.entries[0], CallGesture::Tap, style(None), true),
            Some(CallGestureEffect::Disabled)
        );
        assert_eq!(
            selection.gesture(&items.entries[0], CallGesture::LongPress, style(None), true),
            Some(CallGestureEffect::Selection {
                selected: true,
                count: 1,
                transition: Some(CallCheckTransition {
                    checked: true,
                    background: CallRowBackground::Selected,
                    restore_selectable_after_ms: None
                })
            })
        );
        assert_eq!(items.refresh_selection(&selection, true), Some(1));
        assert_eq!(
            selection.gesture(&items.entries[0], CallGesture::Tap, style(Some(true)), true),
            Some(CallGestureEffect::Selection {
                selected: false,
                count: 0,
                transition: Some(CallCheckTransition {
                    checked: false,
                    background: CallRowBackground::Clear,
                    restore_selectable_after_ms: None
                })
            })
        );
        assert_eq!(items.refresh_selection(&selection, true), Some(1));
        assert!(!items.entries[0].flags.display_flag);
    }

    #[test]
    fn call_gesture_check_and_membership_are_independent() {
        let a = row(1);
        let b = row(2);
        let list = CallListSnapshot {
            entries: vec![&a, &b],
            collapse_extra_call_logs: false,
        };
        let mut selection = CallSelection::default();
        let items = list
            .items_en(&selection, 0, "en", None, |_| false, |_, _| None)
            .unwrap();
        let tap = CallGesture::Tap;
        assert_eq!(
            selection.gesture(&items.entries[0], tap, style(None), false),
            Some(CallGestureEffect::Primary)
        );
        assert_eq!(
            selection.gesture(
                &items.entries[0],
                CallGesture::LongPress,
                style(Some(true)),
                false
            ),
            Some(CallGestureEffect::Selection {
                selected: true,
                count: 1,
                transition: None
            })
        );
        assert_eq!(
            selection.gesture(&items.entries[1], tap, style(Some(true)), true),
            Some(CallGestureEffect::Selection {
                selected: true,
                count: 2,
                transition: None
            })
        );
        for (index, property) in [(0, true), (1, false)] {
            assert_eq!(
                selection.gesture(&items.entries[index], tap, style(Some(true)), property),
                Some(CallGestureEffect::Selection {
                    selected: false,
                    count: 1 - index,
                    transition: Some(CallCheckTransition {
                        checked: false,
                        background: CallRowBackground::Clear,
                        restore_selectable_after_ms: Some(1)
                    })
                })
            );
        }
    }
}
