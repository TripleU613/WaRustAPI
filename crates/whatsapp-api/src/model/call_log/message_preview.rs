//! Android 2.26.43.72 ordinary reminder text from supplied local formatters.
use super::{
    OrdinaryReminderStyles, ReminderContent, ReminderContext, ReminderMentions, ReminderNotice,
    ReminderPreview, ReminderRemoval, SpecialReminderStyles, message_mask,
};
use crate::model::notification_text::limit;

/// One DBZ.CTo result or the message type formatter's result.
#[derive(Clone)]
pub enum ReminderCandidate {
    /// 6Ek lets the search continue.
    Skip,
    /// A selected result other than 6Ej yields an empty preview.
    Other,
    /// 6Ej text, including an explicitly empty result.
    Text(String),
}

impl std::fmt::Debug for ReminderCandidate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Skip => "Skip",
            Self::Other => "Other",
            Self::Text(_) => "Text([redacted])",
        })
    }
}

/// Supplied results of the APK's local identity checks.
#[derive(Clone, Copy, Debug)]
pub struct ReminderTextSettings {
    /// Android Build.VERSION.SDK_INT.
    pub sdk: i32,
    /// 0x9.A03 for the message key's chat.
    pub special_chat: bool,
    /// 0x9.A03 for 18U.B6v.
    pub special_sender: bool,
}

/// Ordered formatting hooks receiving Java UTF-16 units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReminderTextStep {
    /// Ici.A0A.
    Ordinary,
    /// Ici.A09 for an incoming message with a matching chat or sender.
    Special,
    /// 0Vz.A00 and 1aZ.A03, including any available mention list.
    Mentions,
    /// Remaining 1xU.A0N context decorations before the final cut.
    Context,
}

/// A single settings snapshot for the Android reminder text stages.
#[derive(Clone, Copy)]
pub struct ReminderNotificationText<'a> {
    /// SDK, chat and B6v sender checks used by C9s.A00.
    pub settings: ReminderTextSettings,
    /// Independent B6q author check for 1eC.A0A.
    pub special_author: bool,
    /// Message 18U.A0A flags.
    pub flags: u64,
    /// Ici.A0C ordinary parser switch.
    pub feature_5d63: bool,
    /// Ordinary marker removal strategy from Icg.A01.
    pub removal: ReminderRemoval,
    /// Shared 1mz.A00 input and incoming formatting switches.
    pub styles: SpecialReminderStyles,
    /// Optional local mention data.
    pub mentions: Option<ReminderMentions<'a>>,
    /// Local quote and link context.
    pub context: ReminderContext<'a>,
}

impl std::fmt::Debug for ReminderNotificationText<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReminderNotificationText([redacted])")
    }
}

impl<'a> ReminderNotificationText<'a> {
    /// Compose the traced Android stages for offline comparison with message_body_en.
    /// The final mask only sees surviving delimiters. Use notification_body_en
    /// for display so the original text is checked before truncation and styling.
    pub fn android_formatter(
        self,
        preview: ReminderPreview<'a>,
    ) -> impl FnMut(ReminderTextStep, Vec<u16>) -> Option<Vec<u16>> + 'a {
        let styles = self.styles;
        let mut context = preview.android_formatter(
            self.context,
            self.settings.special_chat,
            self.special_author,
            self.flags,
            move |id| match id {
                0x30fb => styles.feature_30fb,
                0x2aea => styles.feature_2aea,
                0x34da => styles.feature_34da,
                0x56cd => styles.feature_56cd,
                _ => false,
            },
        );
        let mentions = move |step, text| {
            if step == ReminderTextStep::Mentions
                && let Some(entries) = self.mentions
            {
                return Some(entries.apply_en(text));
            }
            context(step, text)
        };
        let ordinary = OrdinaryReminderStyles {
            limit_input: styles.limit_input,
            removal: self.removal,
        };
        styles.formatter(ordinary.android_formatter(self.feature_5d63, mentions))
    }

    fn display_units(
        self,
        preview: ReminderPreview<'a>,
        candidates: Vec<ReminderCandidate>,
        fallback: impl FnOnce() -> ReminderCandidate,
    ) -> Vec<u16> {
        let picked = select(candidates, fallback);
        // Rust display safeguard. 1xU.A0N 00e4–0118 only masks late.
        // Check the selected source while both delimiters still exist.
        let mask = message_mask::enabled(self.flags, self.styles.feature_56cd);
        selected_units(
            preview.from_me,
            self.settings,
            picked,
            mask,
            self.android_formatter(preview),
        )
    }
}

impl ReminderNotice<'_> {
    /// Render an English message reminder with original-text spoiler masking
    /// as well as Android's final mask. Generic previews skip private lookups.
    pub fn notification_body_en(
        &self,
        preview: ReminderPreview<'_>,
        pipeline: ReminderNotificationText<'_>,
        resolve_name: impl FnOnce(&str) -> Option<String>,
        candidates: impl FnOnce() -> Vec<ReminderCandidate>,
        fallback: impl FnOnce() -> ReminderCandidate,
    ) -> Option<String> {
        if preview.content != ReminderContent::Message {
            return None;
        }
        self.body_en(preview, resolve_name, |_| {
            Some(String::from_utf16_lossy(&pipeline.display_units(
                preview,
                candidates(),
                fallback,
            )))
        })
    }
}

impl ReminderNotice<'_> {
    /// Compose an ordinary reminder. Generic previews skip every callback.
    /// Supply DBZ results in iteration order and B0g as the fallback.
    /// A pass-through transform preserves plain text. Unpaired surrogates
    /// become replacement characters only when producing the Rust string.
    pub fn message_body_en(
        &self,
        preview: ReminderPreview<'_>,
        settings: ReminderTextSettings,
        resolve_name: impl FnOnce(&str) -> Option<String>,
        candidates: impl FnOnce() -> Vec<ReminderCandidate>,
        fallback: impl FnOnce() -> ReminderCandidate,
        transform: impl FnMut(ReminderTextStep, Vec<u16>) -> Option<Vec<u16>>,
    ) -> Option<String> {
        if preview.content != ReminderContent::Message {
            return None;
        }
        self.body_en(preview, resolve_name, |_| {
            let units = message_units(preview.from_me, settings, candidates(), fallback, transform);
            Some(String::from_utf16_lossy(&units))
        })
    }
}

fn message_units(
    from_me: bool,
    settings: ReminderTextSettings,
    candidates: Vec<ReminderCandidate>,
    fallback: impl FnOnce() -> ReminderCandidate,
    transform: impl FnMut(ReminderTextStep, Vec<u16>) -> Option<Vec<u16>>,
) -> Vec<u16> {
    selected_units(
        from_me,
        settings,
        select(candidates, fallback),
        false,
        transform,
    )
}

fn select(
    candidates: Vec<ReminderCandidate>,
    fallback: impl FnOnce() -> ReminderCandidate,
) -> ReminderCandidate {
    // C9s.A00 004c..00dc collects every DBZ result before selecting.
    // FmQ.invokeSuspend 1b10 supplies false, selecting B0g at 019c.
    candidates
        .into_iter()
        .find(|item| !matches!(item, ReminderCandidate::Skip))
        .unwrap_or_else(fallback)
}
fn selected_units(
    from_me: bool,
    settings: ReminderTextSettings,
    picked: ReminderCandidate,
    mask: bool,
    mut transform: impl FnMut(ReminderTextStep, Vec<u16>) -> Option<Vec<u16>>,
) -> Vec<u16> {
    let ReminderCandidate::Text(text) = picked else {
        // 1xU.A0N 001c jumps to 03ac for every non-6Ej result.
        return Vec::new();
    };
    // C9s.A00 0104..019a. Outgoing messages always take Ici.A0A.
    let mode = if !from_me && (settings.special_chat || settings.special_sender) {
        ReminderTextStep::Special
    } else {
        ReminderTextStep::Ordinary
    };
    let initial = if mask && text.contains("||") {
        message_mask::conceal_preview(text.encode_utf16().collect())
    } else {
        limit(text.encode_utf16()).0
    };
    let formatted = transform(mode, initial).unwrap_or_default();
    let mut units = transform(ReminderTextStep::Mentions, formatted).unwrap_or_default();
    // StringUtils.A02 000c..0096 removes only the listed runs followed
    // immediately by U+0020. Work in place to preserve unpaired surrogates.
    if (26..=29).contains(&settings.sdk) {
        let mut written = 0;
        for read in 0..units.len() {
            let unit = units[read];
            if unit == 0x20 {
                while written > 0
                    && matches!(
                        units[written - 1],
                        0x1680 | 0x2000..=0x200a | 0x205f | 0x3000
                    )
                {
                    written -= 1;
                }
            }
            units[written] = unit;
            written += 1;
        }
        units.truncate(written);
    }
    // 1xU.A0N 0118 applies CMU.A01 again after decorations.
    limit(transform(ReminderTextStep::Context, units).unwrap_or_default()).0
}

#[cfg(test)]
mod tests {
    use super::*;
    use ReminderCandidate::{Other, Skip, Text};
    use ReminderTextStep::{Context, Mentions, Ordinary, Special};

    fn settings(sdk: i32) -> ReminderTextSettings {
        ReminderTextSettings {
            sdk,
            special_chat: false,
            special_sender: false,
        }
    }

    #[test]
    fn candidate_priority_and_fallback() {
        for first in [Other, Text(String::new())] {
            assert!(
                message_units(
                    false,
                    settings(29),
                    vec![Skip, first, Text("later".into())],
                    || panic!(),
                    |_, s| Some(s)
                )
                .is_empty()
            );
        }
        let text = message_units(
            false,
            settings(29),
            vec![Skip, Skip],
            || Text("fallback".into()),
            |_, s| Some(s),
        );
        assert_eq!(String::from_utf16(&text).unwrap(), "fallback");
        assert!(!format!("{:?}", Text("sensitive".into())).contains("sensitive"));
    }

    #[test]
    fn formatter_order_and_sdk_boundaries() {
        for sdk in 25..=30 {
            for flags in 0..8 {
                let mut seen = Vec::new();
                let units = message_units(
                    flags & 1 != 0,
                    ReminderTextSettings {
                        sdk,
                        special_chat: flags & 2 != 0,
                        special_sender: flags & 4 != 0,
                    },
                    vec![Text("x".into())],
                    || panic!(),
                    |step, mut units| {
                        seen.push(step);
                        if step == Mentions {
                            units.extend([
                                0x1680, 0x2000, 0x200a, 0x205f, 0x3000, 32, 32, 0xa0, 32, 0x2007,
                            ]);
                        }
                        Some(units)
                    },
                );
                assert_eq!(
                    seen,
                    [
                        if flags & 1 == 0 && flags & 6 != 0 {
                            Special
                        } else {
                            Ordinary
                        },
                        Mentions,
                        Context
                    ]
                );
                if (26..=29).contains(&sdk) {
                    assert_eq!(units, [120, 32, 32, 0xa0, 32, 0x2007]);
                } else {
                    assert_eq!(units.len(), 11);
                }
            }
        }
    }

    #[test]
    fn two_independent_utf16_limits() {
        let mut value = "x".repeat(1019);
        value.push_str("😀abcd");
        let units = message_units(
            false,
            settings(26),
            vec![Text(value)],
            || panic!(),
            |step, mut units| {
                if step == Ordinary {
                    assert_eq!(&units[1019..], &[0xd83d, 0x2026]);
                }
                if step == Context {
                    units.splice(0..0, [65; 10]);
                }
                Some(units)
            },
        );
        assert_eq!(units.len(), 1021);
        assert_eq!(&units[1019..], &[120, 0x2026]);
        let exact = message_units(
            false,
            settings(29),
            vec![Text("😀".repeat(512))],
            || panic!(),
            |_, s| Some(s),
        );
        assert_eq!(exact.len(), 1024);
        assert_eq!(exact.last(), Some(&0xde00));
    }
    #[test]
    fn mentions_precede_sdk_space_cleanup() {
        use super::super::{
            ReminderContext, ReminderMention, ReminderMentionName, ReminderMentions,
        };
        let entries = [ReminderMention::Named {
            key: "1",
            name: ReminderMentionName::Special("X\u{2000} Y"),
        }];
        let mentions = ReminderMentions {
            entries: &entries,
            alternate_order: false,
            isolate_start: false,
            isolate_end: false,
            max_code_points: 32,
        };
        let text = message_units(
            false,
            ReminderTextSettings {
                sdk: 29,
                special_chat: false,
                special_sender: false,
            },
            vec![],
            || Text("@1".into()),
            mentions.formatter(ReminderContext::default().plain_formatter()),
        );
        assert_eq!(String::from_utf16(&text).unwrap(), "@X Y");
    }

    fn pipeline() -> ReminderNotificationText<'static> {
        ReminderNotificationText {
            settings: ReminderTextSettings {
                special_sender: true,
                ..settings(29)
            },
            special_author: false,
            flags: 1 << 47,
            feature_5d63: true,
            removal: ReminderRemoval::Batch,
            styles: SpecialReminderStyles {
                feature_56cd: true,
                feature_2466: true,
                feature_30fb: true,
                feature_2aea: true,
                feature_34da: true,
                ..Default::default()
            },
            context: ReminderContext::default(),
            mentions: None,
        }
    }
    fn message_preview() -> ReminderPreview<'static> {
        ReminderPreview {
            generic: false,
            from_me: false,
            sender: None,
            chat: None,
            content: ReminderContent::Message,
        }
    }

    #[test]
    fn comparison_and_display_keep_distinct_mask_timing() {
        let p = message_preview();
        let plan = pipeline();
        let candidates = || vec![Skip, Text("||private||".into())];
        let raw = message_units(
            false,
            plan.settings,
            candidates(),
            || panic!(),
            plan.android_formatter(p),
        );
        assert_eq!(String::from_utf16(&raw).unwrap(), "private");
        for outgoing in [true, false] {
            for flag in [0, 1 << 46, 1 << 47] {
                for enabled in [true, false] {
                    let mut current = plan;
                    current.flags = flag;
                    current.styles.feature_56cd = enabled;
                    let view = ReminderPreview {
                        from_me: outgoing,
                        ..p
                    };
                    let shown = current.display_units(view, candidates(), || panic!());
                    let expected = if flag == 1 << 47 && enabled {
                        "⠁⠂⠃⠄⠅⠆⠇"
                    } else if !outgoing && enabled {
                        "private"
                    } else {
                        "||private||"
                    };
                    assert_eq!(String::from_utf16(&shown).unwrap(), expected);
                }
            }
        }
    }

    #[test]
    fn source_cut_never_imports_later_text_or_splits_a_recognized_spoiler() {
        let display = |s: String| {
            String::from_utf16(&pipeline().display_units(message_preview(), vec![], || Text(s)))
                .unwrap()
        };
        assert_eq!(
            display(format!("||{}|| tail", "a".repeat(1200))),
            "⠁⠂⠃⠄⠅⠆⠇…"
        );
        assert_eq!(
            display(format!("||{}|| {}", "b".repeat(1016), "tail".repeat(5))),
            "⠁⠂⠃⠄⠅⠆⠇…"
        );
        assert_eq!(
            display(format!("{} ||hidden||", "x".repeat(1014))),
            format!("{} ⠁⠂⠃⠄⠅⠆⠇…", "x".repeat(1014))
        );
        // Mask expansion exceeds 1024, so the first cut leaves three cells.
        assert_eq!(
            display(format!("{} ||hidden||", "x".repeat(1016))),
            format!("{} ⠁⠂⠃…", "x".repeat(1016))
        );
    }

    #[test]
    fn notification_stages_keep_author_and_sender_independent() {
        use super::super::{ReminderMention, ReminderMentionName};
        let entries = [ReminderMention::Named {
            key: "1",
            name: ReminderMentionName::Special("X\u{2000} Y"),
        }];
        let mut plan = pipeline();
        plan.mentions = Some(ReminderMentions {
            entries: &entries,
            alternate_order: false,
            isolate_start: false,
            isolate_end: false,
            max_code_points: 32,
        });
        for (author, prefix) in [(false, "## "), (true, "")] {
            plan.special_author = author;
            let rendered = plan.display_units(message_preview(), vec![Skip], || {
                Text("## [label](target) @1 ||@1||".into())
            });
            assert_eq!(
                String::from_utf16(&rendered).unwrap(),
                format!("{prefix}label @X Y ⠁⠂⠃⠄⠅⠆⠇")
            );
        }
        assert_eq!(format!("{plan:?}"), "ReminderNotificationText([redacted])");
    }
}
