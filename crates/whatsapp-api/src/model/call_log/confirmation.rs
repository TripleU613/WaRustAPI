//! OneOnOneCallConfirmationSheet from Android 2.26.43.72, local preview only.
use super::CallPrimaryPreview;

/// Inputs to EgU.A01 from a resolved contact and local property reads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CallDisclosureInputs {
    /// 11T.A0J is present with 11w.A01. None means no record.
    pub contact_kind: Option<i32>,
    /// Hj8.A02 from BusinessProfileManager.A06. None means no profile.
    pub profile_kind: Option<i32>,
    /// 0lm.A10 as read by EgU.A02 before the profile lookup.
    pub eligibility_value: i32,
    /// 0lm.A10 as read again by EgU.A01 for a matching profile.
    pub display_value: i32,
    /// 0lm.A0L in EgU.A00.
    pub service_enabled: bool,
}

/// Disclosure shown for a business contact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallDisclosure {
    /// Elm.A00 = 1.
    MetaService,
    /// Elm.A00 = 2.
    MetaAi,
}

impl CallDisclosureInputs {
    /// Evaluate the AI disclosure first, falling back to the service label.
    pub fn disclosure(self) -> Option<CallDisclosure> {
        // EgU.A02 0032..0046 requires a record, not a particular kind.
        if self.eligibility_value > 0
            && self.contact_kind.is_some()
            && self.profile_kind == Some(1)
            && self.display_value > 0
        {
            Some(CallDisclosure::MetaAi)
        } else if self.contact_kind == Some(2) && self.service_enabled {
            // EgU.A00 0014..003e
            Some(CallDisclosure::MetaService)
        } else {
            None
        }
    }
}

impl CallDisclosure {
    /// Default Android resource text before Html.fromHtml.
    pub fn html_en(self) -> &'static str {
        // OneOnOneCallConfirmationSheet.A2j 0092 and 017e, aapt2 defaults.
        match self {
            Self::MetaService => {
                "This business uses a secure service from Meta to manage this call. <b>Learn more</b>"
            }
            Self::MetaAi => {
                "AI from Meta answers calls for this business. Meta receives the calls to improve AI quality and generate responses. <b>Learn more</b>"
            }
        }
    }

    /// A2j 0104..010c retains horizontal alignment and centers vertically.
    pub fn gravity(self, prior: i32) -> i32 {
        (prior & 7) | 0x10
    }
}

/// Preview of the call-history path's one-to-one sheet. The title is private.
pub struct CallConfirmation {
    /// Local display name or the empty string.
    pub title: String,
    /// Default English text from resource 0x7f120b3d.
    pub button: &'static str,
    /// Filled video or voice drawable identifier.
    pub button_icon: &'static str,
    /// Optional focusable disclosure with a Learn more link.
    pub disclosure: Option<CallDisclosure>,
    /// Default minimum height in dp for a visible disclosure.
    pub disclosure_min_height_dp: Option<u16>,
    /// A2j title style identifier.
    pub title_style: &'static str,
    /// EpF.A00 mode passed to PreCallSheet.A2g.
    pub reminder_mode: i32,
    /// False for the null call_log_row_id passed from onCallClick.
    pub reminder_visible: bool,
}

impl std::fmt::Debug for CallConfirmation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CallConfirmation([redacted])")
    }
}

impl CallPrimaryPreview {
    /// Build only the individual confirmation variant. The callback receives
    /// the Android display name mode for the current contact.
    pub fn confirmation_en(
        self,
        inputs: CallDisclosureInputs,
        resolve_name: impl FnOnce(i32) -> Option<String>,
    ) -> Option<CallConfirmation> {
        let Self::Confirmation {
            is_video,
            call_from_ui,
        } = self
        else {
            return None;
        };
        let disclosure = inputs.disclosure();
        Some(CallConfirmation {
            // FmW.invokeSuspend 0492..04d8 calls DBd.A1H with name mode -1.
            title: resolve_name(-1).unwrap_or_default(),
            button: "Call",
            button_icon: if is_video { "0x7f0804be" } else { "0x7f080f15" },
            disclosure,
            // A2j 00e8 and 0138..0148. 0x7f0712af defaults to 48dp.
            disclosure_min_height_dp: disclosure.map(|_| 48),
            title_style: if disclosure.is_some() {
                "0x7f15066e"
            } else {
                "0x7f15066c"
            },
            // EpF.A00 builds [45, B1w.A14(), 46]. A14 returns 47.
            reminder_mode: if matches!(call_from_ui, 45..=47) {
                4
            } else {
                15
            },
            // ReminderButtonUseCase.A00 009a jumps to 015e for null row IDs.
            reminder_visible: CallReminderButton::for_one_to_one(None, 0, |_| None).is_some(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn call_confirmation_ai_precedes_service_and_falls_back_on_either_read() {
        let base = CallDisclosureInputs {
            contact_kind: Some(2),
            profile_kind: Some(1),
            eligibility_value: 1,
            display_value: 1,
            service_enabled: true,
        };
        assert_eq!(base.disclosure(), Some(CallDisclosure::MetaAi));
        for inputs in [
            CallDisclosureInputs {
                profile_kind: None,
                ..base
            },
            CallDisclosureInputs {
                eligibility_value: 0,
                ..base
            },
            CallDisclosureInputs {
                display_value: -1,
                ..base
            },
            CallDisclosureInputs {
                profile_kind: Some(2),
                ..base
            },
        ] {
            assert_eq!(inputs.disclosure(), Some(CallDisclosure::MetaService));
            assert_eq!(
                CallDisclosureInputs {
                    service_enabled: false,
                    ..inputs
                }
                .disclosure(),
                None
            );
        }
        assert_eq!(
            CallDisclosureInputs {
                contact_kind: None,
                ..base
            }
            .disclosure(),
            None
        );
        assert_eq!(
            CallDisclosureInputs {
                contact_kind: Some(0),
                ..base
            }
            .disclosure(),
            Some(CallDisclosure::MetaAi)
        );
    }

    #[test]
    fn call_confirmation_renders_both_icons_and_redacts_contact() {
        for is_video in [false, true] {
            for (call_from_ui, mode) in [
                (44, 15),
                (45, 4),
                (46, 4),
                (47, 4),
                (48, 15),
                (78, 15),
                (80, 15),
                (86, 15),
            ] {
                let action = CallPrimaryPreview::Confirmation {
                    is_video,
                    call_from_ui,
                };
                let sheet = action
                    .confirmation_en(CallDisclosureInputs::default(), |m| {
                        assert_eq!(m, -1);
                        Some("Private Name".into())
                    })
                    .unwrap();
                assert_eq!(sheet.title, "Private Name");
                assert!(!format!("{sheet:?}").contains("Private Name"));
                assert_eq!(sheet.button, "Call");
                assert_eq!(
                    sheet.button_icon,
                    if is_video { "0x7f0804be" } else { "0x7f080f15" }
                );
                assert_eq!(sheet.title_style, "0x7f15066c");
                assert_eq!(sheet.disclosure_min_height_dp, None);
                assert_eq!(sheet.reminder_mode, mode);
                assert!(!sheet.reminder_visible);
            }
        }
    }

    #[test]
    fn call_confirmation_hidden_for_other_actions_and_missing_name_is_empty() {
        for action in [
            CallPrimaryPreview::Ignored,
            CallPrimaryPreview::UnresolvedUser,
            CallPrimaryPreview::AdHoc {
                is_video: false,
                call_from_ui: 79,
            },
            CallPrimaryPreview::Group {
                is_video: true,
                is_voice_chat: false,
            },
        ] {
            assert!(
                action
                    .confirmation_en(CallDisclosureInputs::default(), |_| panic!())
                    .is_none()
            );
        }
        let sheet = CallPrimaryPreview::Confirmation {
            is_video: false,
            call_from_ui: 78,
        }
        .confirmation_en(
            CallDisclosureInputs {
                contact_kind: Some(2),
                service_enabled: true,
                ..Default::default()
            },
            |_| None,
        )
        .unwrap();
        assert!(sheet.title.is_empty());
        assert_eq!(sheet.title_style, "0x7f15066e");
        assert_eq!(sheet.disclosure_min_height_dp, Some(48));
        let disclosure = sheet.disclosure.unwrap();
        assert_eq!(disclosure.gravity(0x800055), 0x15);
        assert!(disclosure.html_en().ends_with("<b>Learn more</b>"));
        assert!(CallDisclosure::MetaAi.html_en().contains("AI from Meta"));
    }
}

/// Activity and window state at initial binding or a configuration change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallSheetFrame {
    /// The fragment has no activity.
    Detached,
    /// The activity has no window.
    NoWindow,
    /// Current display and visible window metrics.
    Visible {
        /// Display.getSize().y in pixels.
        display_height: i32,
        /// Visible display frame top in pixels.
        frame_top: i32,
        /// Android configuration orientation, with 2 indicating landscape.
        orientation: i32,
    },
}

/// Local equivalent of the confirmation sheet's MaxHeightLinearLayout.
/// Start with the previous maximum in pixels, or zero for an uncapped view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CallSheetLayout {
    /// Pixel limit applied during measurement. Nonpositive values disable it.
    pub max_height: i32,
}

impl CallSheetLayout {
    /// Returns whether Android requests another layout pass.
    pub fn resize(&mut self, frame: CallSheetFrame) -> bool {
        let next = match frame {
            // 2.26.43.72 PreCallSheet.A03 skips detached fragments.
            CallSheetFrame::Detached => return false,
            // F3U.A00 0028..0030 returns zero without a window.
            CallSheetFrame::NoWindow => 0,
            CallSheetFrame::Visible {
                display_height,
                frame_top,
                orientation,
            } => {
                // F3U.A00 003e..004a, PreCallSheet.A2b 0000..0018.
                let height = display_height.wrapping_sub(frame_top) as f32;
                let scale = if orientation == 2 {
                    1.0
                } else {
                    f32::from_bits(0x3f59_999a)
                };
                (height * scale) as i32
            }
        };
        // MaxHeightLinearLayout.setMaxHeight skips unchanged values.
        if self.max_height == next {
            return false;
        }
        self.max_height = next;
        true
    }

    /// Packed Android height MeasureSpec forwarded to LinearLayout.onMeasure.
    pub fn height_spec(self, incoming: u32) -> u32 {
        // MaxHeightLinearLayout.onMeasure 0004..0050. The upper two bits
        // encode UNSPECIFIED, EXACTLY, AT_MOST or an unrecognized mode.
        const EXACT: u32 = 0x4000_0000;
        const AT_MOST: u32 = 0x8000_0000;
        const MODE: u32 = EXACT | AT_MOST;
        if self.max_height <= 0 {
            return incoming;
        }
        let limit = self.max_height as u32;
        match incoming & MODE {
            0 => AT_MOST | (limit & !MODE),
            mode @ (EXACT | AT_MOST) => mode | (incoming & !MODE).min(limit),
            _ => incoming,
        }
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    #[test]
    fn call_sheet_resize_tracks_rotation_and_window_loss() {
        let mut layout = CallSheetLayout::default();
        let frame = |orientation| CallSheetFrame::Visible {
            display_height: 1001,
            frame_top: 50,
            orientation,
        };
        assert!(layout.resize(frame(1)));
        assert_eq!(layout.max_height, 808);
        assert!(!layout.resize(frame(0)));
        assert!(layout.resize(frame(2)));
        assert!(!layout.resize(CallSheetFrame::Detached));
        assert_eq!(layout.max_height, 951);
        assert!(layout.resize(CallSheetFrame::NoWindow));
        assert_eq!(layout.max_height, 0);
        assert!(!layout.resize(CallSheetFrame::NoWindow));
    }

    #[test]
    fn call_sheet_measure_preserves_modes_and_smaller_constraints() {
        let layout = CallSheetLayout { max_height: 300 };
        for mode in [0x4000_0000, 0x8000_0000] {
            for size in [0, 299, 300, 301, 0x3fff_ffff] {
                assert_eq!(layout.height_spec(mode | size), mode | size.min(300));
            }
        }
        assert_eq!(layout.height_spec(7), 0x8000_0000 | 300);
        assert_eq!(layout.height_spec(0xffff_ffff), 0xffff_ffff);
        for max_height in [-1, 0] {
            assert_eq!(CallSheetLayout { max_height }.height_spec(7), 7);
        }
    }
}

/// Local reminder button chosen by the Android call confirmation use case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallReminderButton {
    /// Offer to create a reminder.
    RemindLater,
    /// Offer to cancel an existing reminder.
    Cancel,
}

impl CallReminderButton {
    /// Resolve a row lazily. The callback returns the 5UX.A05 notified flag,
    /// or None for a missing record. The one-to-one sheet passes no source.
    pub fn for_row(
        source: Option<i32>,
        row_id: Option<i64>,
        flags: i32,
        lookup: impl FnOnce(i64) -> Option<bool>,
    ) -> Option<Self> {
        // Android 2.26.43.72 CallConfirmationSheetReminderButtonUseCase.A00
        // 009a..00ae checks EGY.A00 before scheduling any database work.
        let id = row_id?;
        if matches!(source, Some(4 | 71..=72 | 78..=83 | 85..=87)) {
            return None;
        }
        match lookup(id) {
            // 0052..0092 and 3Bb.A00 test flag 0x3da5 bit 5.
            // A failed cancel gate goes directly to 015e.
            Some(false) => (flags & 0x20 != 0).then_some(Self::Cancel),
            // 010a..0152 tests bit 2 of the same value.
            None | Some(true) => (flags & 4 != 0).then_some(Self::RemindLater),
        }
    }

    /// Look up a reminder by call row ID for the individual confirmation sheet.
    /// Supply a complete lookup. Ordinary history may omit the reminder join.
    pub fn for_one_to_one<'a>(
        row_id: Option<i64>,
        flags: i32,
        lookup: impl FnOnce(i64) -> Option<&'a super::CallReminder>,
    ) -> Option<Self> {
        // FmW.invokeSuspend 04e8..0514 passes null for source. 5UX.toString
        // 0014 and 0064..006e name the boolean appended by 1Xl.A12.
        Self::for_row(None, row_id, flags, |id| lookup(id).map(|row| row.notified))
    }

    /// Default English button text from the Android resource table.
    pub fn label_en(self) -> &'static str {
        match self {
            Self::RemindLater => "Remind me later", // 0x7f123dca
            Self::Cancel => "Cancel reminder",      // 0x7f120cc7
        }
    }
}

#[cfg(test)]
mod reminder_tests {
    use super::CallReminderButton as Button;

    #[test]
    fn reminder_button_individual_uses_call_row_and_notified_state() {
        let mut record = super::super::CallReminder {
            id: String::new(),
            message_row_id: 71,
            timestamp: 0,
            notified: false,
        };
        assert_eq!(Button::for_one_to_one(None, 36, |_| panic!()), None);
        let resolve = |id| {
            assert_eq!(id, 78);
            Some(&record)
        };
        assert_eq!(
            Button::for_one_to_one(Some(78), 36, resolve),
            Some(Button::Cancel)
        );
        record.notified = true;
        assert_eq!(
            Button::for_one_to_one(Some(78), 36, |_| Some(&record)),
            Some(Button::RemindLater)
        );
        assert_eq!(
            Button::for_one_to_one(Some(78), 4, |_| None),
            Some(Button::RemindLater)
        );
    }

    #[test]
    fn reminder_button_skips_lookup_for_absent_row_or_excluded_source() {
        assert_eq!(Button::for_row(None, None, -1, |_| panic!()), None);
        for source in -1..=100 {
            let excluded = [4, 71, 72, 78, 79, 80, 81, 82, 83, 85, 86, 87].contains(&source);
            let button = Button::for_row(Some(source), Some(0), -1, |id| {
                assert!(!excluded);
                assert_eq!(id, 0);
                None
            });
            assert_eq!(button, (!excluded).then_some(Button::RemindLater));
        }
    }

    #[test]
    fn reminder_button_cancel_never_falls_through_to_create() {
        for flags in 0..64 {
            for record in [None, Some(true), Some(false)] {
                let button = Button::for_row(None, Some(9), flags, |id| {
                    assert_eq!(id, 9);
                    record
                });
                let expected = if record == Some(false) {
                    (flags >= 32).then_some("Cancel reminder")
                } else {
                    (flags % 8 >= 4).then_some("Remind me later")
                };
                assert_eq!(button.map(Button::label_en), expected);
            }
        }
    }
}
