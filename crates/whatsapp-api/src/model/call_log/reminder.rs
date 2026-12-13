//! Android 2.26.43.72 local call reminder dispatch.
use super::CallReminderButton;

/// Effect of a click before dismissing the original confirmation.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CallReminderAction {
    /// Open the duration picker with the signed call row ID.
    Choose(i64),
    /// Request asynchronous cancellation by call row ID.
    Cancel(i64),
}

impl std::fmt::Debug for CallReminderAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Choose(_) => "Choose([redacted])",
            Self::Cancel(_) => "Cancel([redacted])",
        })
    }
}

impl CallReminderButton {
    /// Resolve a click locally. Does not mutate reminders or schedule alarms.
    pub fn click(self, row_id: Option<i64>) -> crate::Result<CallReminderAction> {
        // OneOnOneCallConfirmationSheet.A2h rejects null on both paths.
        let id = row_id
            .ok_or_else(|| crate::Error::invalid("call_log_row_id", "missing reminder call row"))?;
        // CVv.onClick 0250..025a passes true for CZt.
        Ok(match self {
            Self::RemindLater => CallReminderAction::Choose(id),
            Self::Cancel => CallReminderAction::Cancel(id),
        })
    }
}

impl CallReminderAction {
    /// JuZ.A00 duration picker surface argument.
    pub const SURFACE: &'static str = "CALL_CONFIRMATION_SHEET";
    /// Picker title from 0x7f123dc9.
    pub const TITLE_EN: &'static str = "Remind me";
    /// 0x7f123dd6 for non-null JyE.A01.
    pub const NOTICE_EN: &'static str =
        "Only you'll receive a reminder notification about this call.";
    /// ReminderDurationBottomSheet.A2A 017a..023a in display order.
    pub fn presets(self) -> &'static [CallReminderPreset] {
        use CallReminderPreset::*;
        match self {
            Self::Choose(_) => &[TwoHours, EightHours, Day],
            Self::Cancel(_) => &[],
        }
    }
}

/// Fixed elapsed time choices in the duration picker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallReminderPreset {
    /// Two hours.
    TwoHours,
    /// Eight hours.
    EightHours,
    /// Twenty-four hours, including across a daylight-saving change.
    Day,
}
impl CallReminderPreset {
    fn hours(self) -> i64 {
        // KWr.invoke 0268, 0240 and 0380 pass these to JyE.A02.
        match self {
            Self::TwoHours => 2,
            Self::EightHours => 8,
            Self::Day => 24,
        }
    }
    /// Default plural resource 0x7f100276.
    pub fn label_en(self) -> String {
        format!("In {} hours", self.hours())
    }
    /// Calculate Unix milliseconds using the clock at selection.
    pub fn target_ms(self, now_ms: i64) -> i64 {
        // JyE.A02 0022..0046 adds Calendar.MILLISECOND (14) after
        // multiplying by 0x36ee80. Every preset product fits a Java int.
        now_ms.wrapping_add(self.hours() * 3_600_000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reminder_click_checks_presence_and_redacts_ids() {
        for button in [CallReminderButton::RemindLater, CallReminderButton::Cancel] {
            assert!(button.click(None).is_err());
        }
        for id in [0, -1, 9876543210] {
            let pick = CallReminderButton::RemindLater.click(Some(id)).unwrap();
            let cancel = CallReminderButton::Cancel.click(Some(id)).unwrap();
            assert_eq!(pick, CallReminderAction::Choose(id));
            assert_eq!(cancel, CallReminderAction::Cancel(id));
            assert!(cancel.presets().is_empty());
            assert!(!format!("{pick:?}{cancel:?}").contains(&id.to_string()));
        }
    }
    #[test]
    fn reminder_presets_preserve_milliseconds_and_order() {
        let presets = CallReminderAction::Choose(78).presets();
        assert_eq!(
            presets.iter().map(|p| p.label_en()).collect::<Vec<_>>(),
            ["In 2 hours", "In 8 hours", "In 24 hours"]
        );
        assert_eq!(
            presets
                .iter()
                .map(|p| p.target_ms(1_710_050_123_456))
                .collect::<Vec<_>>(),
            [1_710_057_323_456, 1_710_078_923_456, 1_710_136_523_456]
        );
    }
}

/// Android custom date picker. Bounds constrain the date widget only.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CallReminderPicker {
    row_id: i64,
    /// Minute-aligned lower bound in Unix milliseconds.
    pub min_ms: i64,
    /// Upper bound in Unix milliseconds.
    pub max_ms: i64,
}

/// Local arguments for the call reminder repository before asynchronous work.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CallReminderRequest {
    /// Local call log row, independent of the message row.
    pub call_log_row_id: i64,
    /// Elapsed milliseconds from validation until the requested time.
    pub delay_ms: i64,
    /// True for a date and time selection, false for fixed presets.
    pub custom: bool,
}

impl std::fmt::Debug for CallReminderPicker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CallReminderPicker([redacted])")
    }
}
impl std::fmt::Debug for CallReminderRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CallReminderRequest([redacted])")
    }
}

impl CallReminderAction {
    /// Open the custom date picker using the clock at the time of the tap.
    pub fn custom_picker(self, now_ms: i64) -> Option<CallReminderPicker> {
        let Self::Choose(row_id) = self else {
            return None;
        };
        // KWr.invoke 017e..021c clears SECOND and MILLISECOND before
        // adding 0x90321000 ms to construct KRl. Modern minute offsets.
        let min_ms = minute_start(now_ms);
        Some(CallReminderPicker {
            row_id,
            min_ms,
            max_ms: min_ms.wrapping_add(2_419_200_000),
        })
    }

    /// Use distinct selection and validation clock reads, as in JyE.A02.
    pub fn preset_request(
        self,
        preset: CallReminderPreset,
        selected_ms: i64,
        now_ms: i64,
    ) -> crate::Result<Option<CallReminderRequest>> {
        let Self::Choose(id) = self else {
            return Ok(None);
        };
        CallReminderRequest::validated(id, preset.target_ms(selected_ms), now_ms, false).map(Some)
    }
}

fn minute_start(ms: i64) -> i64 {
    ms.wrapping_sub(ms.rem_euclid(60_000))
}

impl CallReminderPicker {
    /// Supply the selected local date with the calendar's retained hour
    /// and minute. The caller provides Android DateUtils.isToday semantics.
    pub fn suggested_ms(self, date_ms: i64, mut is_today: impl FnMut(i64) -> bool) -> i64 {
        // K4W.onDateSet 0072..00b0 tests both instants before adding minutes.
        let date = minute_start(date_ms);
        let later = date.wrapping_add(600_000);
        if is_today(date) && is_today(later) {
            later
        } else {
            date
        }
    }

    /// Set the selected wall time using the caller's local calendar resolver.
    /// The resolver handles daylight-saving gaps and repeated hours.
    pub fn submit(
        self,
        hour: u8,
        minute: u8,
        resolve: impl FnOnce(u8, u8) -> i64,
        now_ms: i64,
    ) -> crate::Result<CallReminderRequest> {
        if hour >= 24 || minute >= 60 {
            return Err(crate::Error::invalid("time", "invalid hour or minute"));
        }
        // K4Y.onTimeSet 0044..0058 sets HOUR_OF_DAY and MINUTE.
        CallReminderRequest::validated(
            self.row_id,
            minute_start(resolve(hour, minute)),
            now_ms,
            true,
        )
    }
}

impl CallReminderRequest {
    fn validated(call_log_row_id: i64, target: i64, now: i64, custom: bool) -> crate::Result<Self> {
        // JyE.A00 0024..002e branches on signed delay >= 0. K4Y uses
        // Android resource 0x7f124ae6 on failure.
        let delay_ms = target.wrapping_sub(now);
        if delay_ms < 0 {
            return Err(crate::Error::invalid(
                "reminder_time",
                "Reminder time can't be in the past",
            ));
        }
        Ok(Self {
            call_log_row_id,
            delay_ms,
            custom,
        })
    }
}

#[cfg(test)]
mod custom_tests {
    use super::*;
    #[test]
    fn custom_picker_bounds_and_midnight() {
        assert!(CallReminderAction::Cancel(2).custom_picker(0).is_none());
        let picker = CallReminderAction::Choose(7)
            .custom_picker(119_999)
            .unwrap();
        assert_eq!((picker.min_ms, picker.max_ms), (60_000, 2_419_260_000));
        let today = |t| (0..86_400_000).contains(&t);
        assert_eq!(picker.suggested_ms(85_799_999, today), 86_340_000);
        assert_eq!(picker.suggested_ms(85_800_000, today), 85_800_000);
        assert_eq!(picker.suggested_ms(86_400_000, today), 86_400_000);
        assert_eq!(picker.suggested_ms(-1, today), -60_000);
    }
    #[test]
    fn custom_submission_checks_the_second_clock_read() {
        let action = CallReminderAction::Choose(987654321);
        let picker = action.custom_picker(1).unwrap();
        let resolve = |h: u8, m: u8| (i64::from(h) * 60 + i64::from(m)) * 60_000;
        let request = picker.submit(1, 1, resolve, 3_660_000).unwrap();
        assert_eq!(
            request,
            CallReminderRequest {
                call_log_row_id: 987654321,
                delay_ms: 0,
                custom: true
            }
        );
        assert!(picker.submit(1, 1, resolve, 3_660_001).is_err());
        assert!(picker.submit(24, 0, |_, _| panic!(), 0).is_err());
        assert!(picker.submit(0, 60, |_, _| panic!(), 0).is_err());
        assert!(!format!("{picker:?}{request:?}").contains("987654321"));
        let preset = action
            .preset_request(CallReminderPreset::TwoHours, 123, 125)
            .unwrap()
            .unwrap();
        assert_eq!(preset.delay_ms, 7_199_998);
        assert!(!preset.custom);
        assert!(
            action
                .preset_request(CallReminderPreset::Day, 0, 86_400_001)
                .is_err()
        );
        assert_eq!(
            CallReminderAction::Cancel(1)
                .preset_request(CallReminderPreset::Day, 0, 0)
                .unwrap(),
            None
        );
    }
}
