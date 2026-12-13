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
