//! Android 2.26.43.72 CallLogActivityViewModel.A05 call history headings.
use super::{CallGroupChecks, CallHistoryRow};

/// Default Android strings with unresolved property choices kept explicit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct CallHeading {
    /// Text with the category's expanded label property disabled.
    pub compact: &'static str,
    /// Text with the category's expanded label property enabled.
    pub expanded: &'static str,
    /// Android property selecting the expanded text, absent for fixed labels.
    pub property: Option<&'static str>,
    /// Property 0x18a3 forces the compact missed label for disabled notifications.
    pub compact_if_18a3: bool,
}

impl CallHeading {
    fn fixed(label: &'static str) -> Self {
        Self {
            compact: label,
            expanded: label,
            property: None,
            compact_if_18a3: false,
        }
    }

    /// Select text with the caller's saved Android property values.
    pub fn resolve(self, enabled: impl Fn(&str) -> bool) -> &'static str {
        if self.compact_if_18a3 && enabled("0x18a3") {
            return self.compact;
        }
        if self.property.is_some_and(enabled) {
            self.expanded
        } else {
            self.compact
        }
    }
}

impl CallHistoryRow {
    /// A05 00ba..00d6 and 03c4..0466. Missing missed-call mode can leave the heading unknown.
    pub fn heading(&self) -> Option<CallHeading> {
        self.heading_with_groups(self.participant_summary().0)
    }

    pub(crate) fn heading_with_groups(&self, groups: CallGroupChecks) -> Option<CallHeading> {
        // A05 checks DxN.A0D before silence, using A0N for video.
        if self.local.as_ref().is_some_and(|d| d.call_link.is_some()) {
            return Some(CallHeading::fixed(if self.video {
                "Video call link" // 0x7f120b81
            } else {
                "Voice call link" // 0x7f120b83
            }));
        }
        let checks = self.notification_checks();
        // A0X avoids reading the notification mode when privacy already applies.
        if checks.missed_privacy || checks.missed_dnd? {
            return Some(CallHeading::fixed("Silenced")); // 0x7f124558
        }
        // A05 0412..045c passes 02X.A00, A01 or A0C to F2J.A00.
        let (compact, voice, video) = match (self.key.from_me, self.result) {
            // F2J.A00 004c..005e, resources 0x7f1231e9/31ed/31eb.
            (true, _) => ("Outgoing", "Outgoing voice call", "Outgoing video call"),
            // F2J.A00 0038..004a, resources 0x7f1223ff/240c/2409.
            (false, 5) => ("Incoming", "Incoming voice call", "Incoming video call"),
            (false, 6 | 9) => return Some(CallHeading::fixed("Accepted on another device")), // A05 0456, 0x7f12009f
            // F2J.A00 0026..0036 and 0070, resources 0x7f122b4a/2b65/2b63.
            _ => ("Missed", "Missed voice call", "Missed video call"),
        };
        // 1vA.A01 tests DxN.A0U before A0V. 1vA.A0I maps categories to properties.
        let property = if groups.group_without_jid_except_types_2_3 {
            "0x7978"
        } else if groups.group_call {
            "0x7976"
        } else {
            "0x7977"
        };
        Some(CallHeading {
            compact,
            expanded: if self.video { video } else { voice },
            property: Some(property),
            compact_if_18a3: checks.missed_app_or_calls_disabled?,
        })
    }
}

/// A05 01d4..01fc and 0242..0298, a separate explanation below the heading.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct CallNotice {
    /// Default resource text.
    pub text: &'static str,
    /// Drawable resource ID in Android 2.26.43.72.
    pub icon: &'static str,
    /// True when this explanation requires property 0x18a3.
    pub requires_18a3: bool,
}

impl CallHistoryRow {
    /// Return a candidate explanation. Missing mode is distinguishable via notification_checks.
    pub fn notice(&self) -> Option<CallNotice> {
        let checks = self.notification_checks();
        // A05 01e6 is also the target of the backward jumps at 0264 and 0292.
        let common = "0x7f080df7";
        let (text, icon, requires_18a3) = if checks.missed_privacy {
            ("Unknown caller", common, false) // 0x7f120c5d
        } else if checks.missed_app_or_calls_disabled? {
            ("Notifications off", common, true) // 0x7f120c59
        } else if checks.missed_dnd? {
            (r#"While in "Do Not Disturb""#, "0x7f080d86", false) // 0x7f120c5b
        } else if checks.missed_group_disabled? {
            ("Muted by group setting", common, false) // 0x7f120bdc
        } else {
            return None;
        };
        Some(CallNotice {
            text,
            icon,
            requires_18a3,
        })
    }
}

/// Android name lookup arguments for the incoming group caller line.
/// The contact and resolved name stay outside the matched call JSON.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct CallerNameModes {
    /// F2L.A00 argument with property 0x3d76 disabled.
    pub property_off: i32,
    /// F2L.A00 argument with property 0x3d76 enabled.
    pub property_on: i32,
}

impl CallHistoryRow {
    /// CallLogActivityViewModel.A05 016c..01ba. No lookup for links,
    /// outgoing calls or a direct call with only one distinct participant.
    pub fn caller_name_modes(&self) -> Option<CallerNameModes> {
        self.caller_modes_with_groups(self.participant_summary().0)
    }

    pub(crate) fn caller_modes_with_groups(
        &self,
        groups: CallGroupChecks,
    ) -> Option<CallerNameModes> {
        if self.key.from_me
            || !groups.group_call
            || self.local.as_ref().is_some_and(|d| d.call_link.is_some())
        {
            return None;
        }
        // F2L.A00 0000..0020 returns 1 before reading the property when A0U is false.
        Some(if groups.group_without_jid_except_types_2_3 {
            CallerNameModes {
                property_off: 7,
                property_on: -1,
            }
        } else {
            CallerNameModes {
                property_off: 1,
                property_on: 1,
            }
        })
    }

    /// Render the default English 0x7f1226d0 resource with an account-local
    /// name resolver. A missing name omits the line. The resolver receives
    /// the lookup user and the opaque Android name mode, in that order.
    pub fn caller_line_en(
        &self,
        property_3d76: bool,
        resolve: impl FnOnce(&str, i32) -> Option<String>,
    ) -> Option<String> {
        self.caller_line_with_modes(self.caller_name_modes()?, property_3d76, resolve)
    }

    pub(super) fn caller_line_with_modes(
        &self,
        modes: CallerNameModes,
        property_3d76: bool,
        resolve: impl FnOnce(&str, i32) -> Option<String>,
    ) -> Option<String> {
        let mode = if property_3d76 {
            modes.property_on
        } else {
            modes.property_off
        };
        let name = resolve(&self.key.user, mode)?;
        Some(format!("{name} called"))
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        CallHistoryColumns, CallHistoryKey, CallNotificationMode as Mode, LocalCallLink,
    };
    use super::*;

    fn row() -> CallHistoryRow {
        CallHistoryColumns::default().project(
            CallHistoryKey {
                call_id: "fixture".into(),
                user: "12345@lid".into(),
                from_me: false,
                transaction_id: 0,
            },
            None,
            &[],
            |_| None,
        )
    }

    #[test]
    fn heading_preserves_link_privacy_and_notification_priority() {
        let mut r = row();
        r.result = 2;
        assert_eq!(r.heading(), None);
        r.offer_silence_reason = 2;
        assert_eq!(r.heading(), Some(CallHeading::fixed("Silenced")));
        r.local.as_mut().unwrap().call_link = Some(LocalCallLink {
            row_id: 1,
            creator: None,
        });
        assert_eq!(r.heading().unwrap().compact, "Voice call link");
        r.video = true;
        assert_eq!(r.heading().unwrap().compact, "Video call link");
        r.local.as_mut().unwrap().call_link = None;
        r.offer_silence_reason = 0;
        r.local.as_mut().unwrap().notification_mode = Some(Mode::DoNotDisturb);
        assert_eq!(r.heading(), Some(CallHeading::fixed("Silenced")));
        for mode in [Mode::DisabledCalls, Mode::DisabledApp] {
            r.local.as_mut().unwrap().notification_mode = Some(mode);
            let h = r.heading().unwrap();
            assert_eq!(h.resolve(|key| key == "0x7977"), "Missed video call");
            assert_eq!(h.resolve(|_| true), "Missed");
        }
    }

    #[test]
    fn heading_selects_result_direction_and_distinct_group_category() {
        let mut r = row();
        for result in [6, 9] {
            r.result = result;
            assert_eq!(r.heading().unwrap().compact, "Accepted on another device");
        }
        r.key.from_me = true;
        assert_eq!(
            r.heading().unwrap().resolve(|_| true),
            "Outgoing voice call"
        );
        r.key.from_me = false;
        r.result = 5;
        r.participants = vec![("a".into(), 5), ("a".into(), 7)];
        assert_eq!(
            r.heading().unwrap().resolve(|k| k == "0x7977"),
            "Incoming voice call"
        );
        r.participants.push(("b".into(), 5));
        assert_eq!(
            r.heading().unwrap().resolve(|k| k == "0x7978"),
            "Incoming voice call"
        );
        r.video = true;
        for raw in [2, 3] {
            r.call_type = raw;
            assert_eq!(
                r.heading().unwrap().resolve(|k| k == "0x7976"),
                "Incoming video call"
            );
        }
        r.call_type = 0;
        r.group = Some("group".into());
        assert_eq!(r.heading().unwrap().resolve(|k| k == "0x7978"), "Incoming");
        for result in [4, 8, 100] {
            r.result = result;
            assert_eq!(r.heading().unwrap().compact, "Missed");
        }
    }
    #[test]
    fn notice_is_independent_of_link_heading_and_tracks_property() {
        let mut r = row();
        r.result = 2;
        assert!(r.notice().is_none());
        r.local.as_mut().unwrap().call_link = Some(LocalCallLink {
            row_id: 1,
            creator: None,
        });
        r.group = Some("group".into());
        for (mode, text, icon, requires_18a3) in [
            (
                Mode::DisabledGroup,
                "Muted by group setting",
                "0x7f080df7",
                false,
            ),
            (Mode::DisabledCalls, "Notifications off", "0x7f080df7", true),
            (Mode::DisabledApp, "Notifications off", "0x7f080df7", true),
            (
                Mode::DoNotDisturb,
                r#"While in "Do Not Disturb""#,
                "0x7f080d86",
                false,
            ),
        ] {
            r.local.as_mut().unwrap().notification_mode = Some(mode);
            r.offer_silence_reason = 0;
            assert_eq!(
                r.notice(),
                Some(CallNotice {
                    text,
                    icon,
                    requires_18a3
                })
            );
            r.offer_silence_reason = 2;
            assert_eq!(r.notice().unwrap().text, "Unknown caller");
        }
        r.key.from_me = true;
        assert_eq!(r.notice(), None);
        r.key.from_me = false;
        r.result = 5;
        assert_eq!(r.notice(), None);
    }

    #[test]
    fn caller_line_skips_unneeded_lookups_and_preserves_nullable_names() {
        let mut r = row();
        r.participants = vec![("a".into(), 2), ("a".into(), 4)];
        assert_eq!(
            r.caller_line_en(false, |_, _| panic!("direct lookup")),
            None
        );
        r.participants.push(("b".into(), 5));
        for (enabled, mode) in [(false, 7), (true, -1)] {
            let line = r.caller_line_en(enabled, |user, value| {
                assert_eq!(user, r.key.user);
                assert_eq!(value, mode);
                Some("A% B".into())
            });
            assert_eq!(line.as_deref(), Some("A% B called"));
        }
        assert_eq!(r.caller_line_en(false, |_, _| None), None);
        for raw in [2, 3] {
            r.call_type = raw;
            assert_eq!(
                r.caller_name_modes(),
                Some(CallerNameModes {
                    property_off: 1,
                    property_on: 1
                })
            );
        }
        r.call_type = 0;
        r.participants.clear();
        r.group = Some("group".into());
        assert_eq!(
            r.caller_name_modes(),
            Some(CallerNameModes {
                property_off: 1,
                property_on: 1
            })
        );
        r.key.from_me = true;
        assert_eq!(
            r.caller_line_en(true, |_, _| panic!("outgoing lookup")),
            None
        );
        r.key.from_me = false;
        r.local.as_mut().unwrap().call_link = Some(LocalCallLink {
            row_id: 1,
            creator: None,
        });
        assert_eq!(r.caller_line_en(true, |_, _| panic!("link lookup")), None);
    }
}
