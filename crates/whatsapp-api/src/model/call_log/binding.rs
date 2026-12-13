//! Android 2.26.43.72 DlC.A0O call-detail view binding.
use super::{CallDay, CallLogItem};

/// Inputs read from the row, resources and existing selection check view.
#[derive(Debug, Clone, Copy)]
pub struct CallRowStyle {
    /// Configuration.fontScale.
    pub font_scale: f32,
    /// Whether the actual root is a WDSListItem.
    pub wds_list_item: bool,
    /// Current check state, or None for an uninflated check view.
    pub check: Option<bool>,
}

/// Android resource choices before theme resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallRowBackground {
    /// No background resource.
    Clear,
    /// 1av.A01 resolves attribute 0x0101030e.
    Selectable,
    /// WDS theme attribute 0x7f0409a4 with fallback 0x7f060306.
    Selected,
    /// Drawable 0x7f080343 for non-WDS platform-managed items.
    Platform,
}

/// Which duration view to populate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DurationPosition {
    /// Neither view has a duration.
    Hidden,
    /// DlC.A04.
    Inline,
    /// DlC.A06 instead of A04.
    Alternate,
}

/// Binding decisions for the normal, non-animated row bind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CallRowBinding {
    /// Duration view for this font scale.
    pub duration: DurationPosition,
    /// Show the data usage field.
    pub show_data: bool,
    /// Show the notice text and icon together.
    pub show_notice: bool,
    /// Install the ordinary click handler.
    pub clickable: bool,
    /// Install the long-click handler independently of ordinary clicks.
    pub long_clickable: bool,
    /// Target state if the selection view needs an update.
    pub update_check: Option<bool>,
    /// Background choice for this bind.
    pub background: CallRowBackground,
}

impl CallLogItem<'_> {
    /// DlC.A0O 010c..021c and 027c..0372, including A00 and A01.
    pub fn bind(&self, style: CallRowStyle) -> CallRowBinding {
        let clickable = self.flags.display_flag;
        let selected = self.flags.selected;
        let duration = if self.duration.is_none() {
            DurationPosition::Hidden
        } else if self.row.key.from_me && self.row.result != 5 && style.font_scale > 1.0 {
            DurationPosition::Alternate
        } else {
            DurationPosition::Inline
        };
        let background = self.background(style, clickable, selected);
        CallRowBinding {
            duration,
            show_data: self.data.is_some(),
            show_notice: self.notice.is_some(),
            clickable,
            long_clickable: true,
            background,
            update_check: (style.check.unwrap_or(false) != selected).then_some(selected),
        }
    }

    pub(super) fn background(
        &self,
        style: CallRowStyle,
        clickable: bool,
        selected: bool,
    ) -> CallRowBackground {
        if !clickable && !selected {
            CallRowBackground::Clear
        } else if self.platform_managed_background && !style.wds_list_item {
            CallRowBackground::Platform
        } else if selected {
            CallRowBackground::Selected
        } else {
            CallRowBackground::Selectable
        }
    }

    /// Compose the secondary line. Supply the Android language code, property
    /// 0x40cd, local time formatter, local day predicate, label formatter and
    /// per-component direction wrapper. A missing clock leaves time unknown.
    pub fn secondary_line(
        &self,
        language: &str,
        property_40cd: bool,
        time: impl FnOnce(i64) -> String,
        is_today: impl FnMut(i64) -> bool,
        label: impl FnOnce(CallDay) -> String,
        wrap: impl Fn(&str) -> String,
    ) -> Option<String> {
        // DlC.A0O 021e..027c uses FCa.A02 for DateUtils.formatDateTime flag 1.
        let clock = time(self.date_time_ms?);
        // CGY.A00 and A01 compare the base language and wrap each side.
        let join = |a: &str, b: &str| {
            let sep = match language {
                "ar" | "fa" | "ur" => " — ",
                _ => " • ",
            };
            format!("{}{}{}", wrap(a), sep, wrap(b))
        };
        if let Some(caller) = self.caller.as_deref().filter(|s| !s.is_empty()) {
            return Some(join(&clock, caller));
        }
        // 0372..040e uses the saved DxN.A01 for a link's day.
        if property_40cd && self.row.local.as_ref()?.call_link.is_some() {
            let day = CallDay::resolve(self.row.timestamp_ms?, is_today);
            return Some(join(&label(day), &clock));
        }
        Some(clock)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        CallClock, CallHistoryColumns, CallHistoryKey, CallListSnapshot, CallSelection,
    };
    use super::*;
    #[test]
    fn call_binding_uses_adjusted_time_but_saved_day() {
        let mut row = CallHistoryColumns {
            timestamp: 86_399_999,
            call_result: 5,
            ..Default::default()
        }
        .project(
            CallHistoryKey {
                user: "12345@lid".into(),
                call_id: "x".into(),
                transaction_id: 0,
                from_me: false,
            },
            None,
            &[],
            |_| None,
        );
        let clock = CallClock {
            wall_ms: 2,
            primary_base_ms: 1,
            secondary_base_ms: 0,
            elapsed_ms: 0,
            fallback_wall_ms: 0,
            wall_offset_ms: 0,
        };
        let list = CallListSnapshot {
            entries: vec![&row],
            collapse_extra_call_logs: false,
        };
        let item = list
            .items_en(
                &CallSelection::default(),
                0,
                "en",
                Some(clock),
                |_| false,
                |_, _| None,
            )
            .unwrap()
            .entries
            .pop()
            .unwrap();
        let line = item.secondary_line(
            "en",
            true,
            |t| t.to_string(),
            |_| panic!(),
            |_| panic!(),
            |_| panic!(),
        );
        assert_eq!(line.as_deref(), Some("86400000"));
        list.sections(
            |t| t >= 86_400_000,
            |day| {
                assert_eq!(day, CallDay::Yesterday);
                "Yesterday".into()
            },
        )
        .unwrap();
        row.local
            .as_mut()
            .unwrap()
            .apply_link_columns(Some(1), true, 0, |_| None);
        let list = CallListSnapshot {
            entries: vec![&row],
            collapse_extra_call_logs: false,
        };
        let mut item = list
            .items_en(
                &CallSelection::default(),
                0,
                "en",
                None,
                |_| true,
                |_, _| None,
            )
            .unwrap()
            .entries
            .pop()
            .unwrap();
        for (lang, sep) in [
            ("ar", " — "),
            ("fa", " — "),
            ("ur", " — "),
            ("he", " • "),
            ("en", " • "),
        ] {
            let text = item.secondary_line(
                lang,
                true,
                |t| t.to_string(),
                |t| t >= 86_400_000,
                |d| format!("{d:?}"),
                |s| format!("[{s}]"),
            );
            assert_eq!(text, Some(format!("[Yesterday]{sep}[86399999]")));
        }
        item.caller = Some("Lee called".into());
        assert_eq!(
            item.secondary_line(
                "en",
                true,
                |_| "11:59".into(),
                |_| panic!(),
                |_| panic!(),
                str::to_owned
            )
            .unwrap(),
            "11:59 • Lee called"
        );
        item.caller = Some(String::new());
        assert_eq!(
            item.secondary_line(
                "en",
                false,
                |_| "11:59".into(),
                |_| panic!(),
                |_| panic!(),
                |_| panic!()
            )
            .unwrap(),
            "11:59"
        );
    }

    #[test]
    fn call_binding_duration_and_recycled_selection() {
        for from_me in [false, true] {
            for result in [2, 5, 8, 100] {
                let row = CallHistoryColumns {
                    call_result: result,
                    duration: 65,
                    ..Default::default()
                }
                .project(
                    CallHistoryKey {
                        user: "12345@lid".into(),
                        call_id: "x".into(),
                        transaction_id: 0,
                        from_me,
                    },
                    None,
                    &[],
                    |_| None,
                );
                let list = CallListSnapshot {
                    entries: vec![&row],
                    collapse_extra_call_logs: false,
                };
                let mut item = list
                    .items_en(
                        &CallSelection::default(),
                        0,
                        "en",
                        None,
                        |_| true,
                        |_, _| None,
                    )
                    .unwrap()
                    .entries
                    .pop()
                    .unwrap();
                for scale in [1.0, 1.01, f32::NAN] {
                    let style = CallRowStyle {
                        font_scale: scale,
                        wds_list_item: false,
                        check: None,
                    };
                    item.flags.selected = false;
                    item.platform_managed_background = false;
                    let plain = item.bind(style);
                    assert_eq!(
                        plain.duration,
                        match result {
                            2 => DurationPosition::Hidden,
                            8 | 100 if from_me && scale > 1.0 => DurationPosition::Alternate,
                            _ => DurationPosition::Inline,
                        }
                    );
                    assert_eq!(plain.background, CallRowBackground::Clear);
                    assert!(!plain.clickable && plain.long_clickable);
                    assert_eq!(plain.update_check, None);
                    assert_eq!(
                        item.bind(CallRowStyle {
                            check: Some(true),
                            ..style
                        })
                        .update_check,
                        Some(false)
                    );
                    item.flags.selected = true;
                    assert_eq!(item.bind(style).update_check, Some(true));
                    assert_eq!(item.bind(style).background, CallRowBackground::Selected);
                    item.platform_managed_background = true;
                    assert_eq!(item.bind(style).background, CallRowBackground::Platform);
                    assert_eq!(
                        item.bind(CallRowStyle {
                            wds_list_item: true,
                            ..style
                        })
                        .background,
                        CallRowBackground::Selected
                    );
                }
            }
        }
    }
}
