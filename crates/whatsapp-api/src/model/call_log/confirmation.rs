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
            reminder_visible: false,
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
