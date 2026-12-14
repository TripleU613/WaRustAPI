//! Android 2.26.43.72 Ici.A0C ordinary null-Ich branch with 0x5d63 off.
use super::{
    OrdinaryReminderStyles, ReminderMarkup, ReminderRange, ReminderTextStep,
    message_mask::{range_limit, whitespace},
    message_styles::exclusions,
};
use crate::model::poll_results::emoji;
use icu_properties::{
    CodePointMapData,
    props::{GeneralCategory, GeneralCategoryGroup},
};
use std::ops::Range;

// 1cd.A00(false) uses the same table as poll labels. 1cc.A04 consumes
// the matched non-selector count, plus one optional trailing selector.
fn emoji_units(text: &[u16]) -> usize {
    let chars = char::decode_utf16(text.iter().copied()).map_while(Result::ok);
    let mut n = emoji::width(chars.clone());
    if n == 0 {
        return 0;
    }
    let mut used = 0;
    for c in chars {
        used += c.len_utf16();
        if c != '\u{fe0f}' {
            n -= 1;
            if n == 0 {
                return used + usize::from(text.get(used) == Some(&0xfe0f));
            }
        }
    }
    0
}

// Ici.<clinit> A09 holds 19 additional opening boundaries.
fn boundary(u: u16) -> bool {
    whitespace(u)
        || matches!(
            u,
            95 | 126
                | 42
                | 46
                | 44
                | 58
                | 34
                | 40
                | 47
                | 59
                | 0x3002
                | 0x200e
                | 0x200f
                | 0x2060
                | 0x2066..=0x2068 | 0x202d | 0x202e
        )
}

// 07f4–0804 tests the following code point, not a Java char.
fn word(text: &[u16]) -> bool {
    let Some(Ok(c)) = char::decode_utf16(text.iter().copied()).next() else {
        return false;
    };
    let category = CodePointMapData::<GeneralCategory>::new().get(c);
    GeneralCategoryGroup::Letter.contains(category) || category == GeneralCategory::DecimalNumber
}

impl OrdinaryReminderStyles {
    /// Detect ordinary formatting using the supplied Android 0x5d63 switch.
    /// Exclusions use original half-open LX/Key coordinates in UTF-16 units.
    pub fn detect_android(
        self,
        text: &[u16],
        key_spans: &[Range<i32>],
        feature_5d63: bool,
    ) -> Vec<ReminderRange> {
        if feature_5d63 {
            return self.detect_spanned(text, key_spans);
        }
        let mut excluded = exclusions(key_spans);
        let limit = range_limit(self.limit_input);
        let mut out = Vec::new();
        let mut open = [None; 3];
        let mut fence = None;
        let mut last = None;
        let mut history = [32, 32];
        let mut after_emoji = false;
        let mut i = 0;
        while i < text.len() {
            // 027a–0310 emoji lookup precedes span exclusion.
            let skip = emoji_units(&text[i..]);
            if skip != 0 {
                history = [history[1], 32];
                after_emoji = true;
                i += skip;
                continue;
            }
            if excluded(i) {
                history = [0x2060; 2];
                i += 1;
                continue;
            }
            let [older, prev] = history;
            let next = text.get(i + 1).copied();
            let unit = match text[i] {
                42 if matches!(next, Some(0x20e3 | 0xfe0f)) => 32,
                u => u,
            };
            if let Some(k) = [42, 95, 126].iter().position(|&u| u == unit) {
                if let Some(start) = open[k] {
                    if (!whitespace(prev) || after_emoji) && !word(&text[i + 1..]) {
                        if start < i {
                            out.push(ReminderRange {
                                start,
                                end: i,
                                width: 1,
                            });
                            if out.len() >= limit {
                                break;
                            }
                        }
                        // 0400–0430 cancels unfinished children, even for empty pairs.
                        for slot in &mut open {
                            if *slot >= Some(start) {
                                *slot = None;
                            }
                        }
                        if fence > Some(start) {
                            fence = None;
                        }
                    }
                } else if prev != unit
                    && (boundary(prev) || after_emoji)
                    && next.is_some_and(|u| !whitespace(u))
                {
                    open[k] = Some(i + 1);
                }
            } else if unit == 10 {
                open.fill(None);
            } else if unit == 96
                && [older, prev] == [96, 96]
                && i >= 2
                && last.is_none_or(|p| p < i - 2)
            {
                // 085c–098c fences span lines. A completed fence owns its contents.
                if let Some(start) = fence {
                    let end = i - 2;
                    if start < end && text[start..end].iter().any(|&u| !whitespace(u)) {
                        out.retain(|r| r.start < start || r.end >= end);
                        out.push(ReminderRange {
                            start,
                            end,
                            width: 3,
                        });
                        if out.len() >= limit {
                            break;
                        }
                        open.fill(None);
                        last = Some(i);
                        fence = None;
                    }
                } else {
                    fence = Some(i + 1);
                }
            }
            history = [prev, unit];
            after_emoji = false;
            i += 1;
        }
        out
    }

    /// Select the ordinary plain-text parser before mention substitution.
    /// Special, Mentions and Context remain delegated to the supplied callback.
    pub fn android_formatter(
        self,
        feature_5d63: bool,
        mut next: impl FnMut(ReminderTextStep, Vec<u16>) -> Option<Vec<u16>>,
    ) -> impl FnMut(ReminderTextStep, Vec<u16>) -> Option<Vec<u16>> {
        move |step, text| {
            if step == ReminderTextStep::Ordinary {
                ReminderMarkup {
                    ranges: &self.detect_android(&text, &[], feature_5d63),
                    removal: self.removal,
                }
                .strip(text)
            } else {
                next(step, text)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::call_log::ReminderRemoval;
    fn units(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }
    const STYLE: OrdinaryReminderStyles = OrdinaryReminderStyles {
        limit_input: 0,
        removal: ReminderRemoval::Batch,
    };
    fn check(cases: &[(&str, &str)]) {
        for removal in [ReminderRemoval::Batch, ReminderRemoval::Sequential] {
            let mut format = OrdinaryReminderStyles { removal, ..STYLE }
                .android_formatter(false, |_, t| Some(t));
            for &(raw, expected) in cases {
                assert_eq!(
                    format(ReminderTextStep::Ordinary, units(raw)),
                    Some(units(expected)),
                    "{raw}"
                );
                assert_eq!(
                    format(ReminderTextStep::Special, units(raw)),
                    Some(units(raw))
                );
            }
        }
    }
    #[test]
    fn alternate_boundaries_and_switch() {
        check(&[
            ("!*x*", "!*x*"),
            ("/*x*", "/x"),
            ("*x*𐐀", "*x*𐐀"),
            ("*x*\u{301}", "x\u{301}"),
            ("*\u{a0}*", "\u{a0}"),
            ("`code`", "`code`"),
        ]);
        for s in ["!*x*", "`code`", "*x*𐐀"] {
            assert_eq!(STYLE.detect_android(&units(s), &[], true).len(), 1);
        }
    }
    #[test]
    fn emoji_units_and_keycaps() {
        check(&[
            ("👩‍💻*x*", "👩‍💻x"),
            ("*❤️*", "❤️"),
            ("*️⃣ x*", "*️⃣ x*"),
            ("*😀*", "😀"),
            ("🇮🇹_a_", "🇮🇹a"),
        ]);
        let s = [42, 0xd800, 42];
        assert_eq!(STYLE.detect_android(&s, &[], false).len(), 1);
        assert_eq!(emoji_units(&units("👩‍💻x")), 5);
        assert_eq!(emoji_units(&units("❤️x")), 2);
    }
    #[test]
    fn nested_styles_fences_and_exclusions() {
        check(&[
            ("*_~a~_*", "a"),
            ("*a _b* c_", "a _b c_"),
            ("*a\nb*", "*a\nb*"),
            ("```*a*\n_b_```", "*a*\n_b_"),
            ("```  ```", "```  ```"),
            ("**.x*", "**.x*"),
        ]);
        let r = STYLE.detect_android(&units("a*x* _b_"), &[0..1, 5..6], false);
        assert_eq!(
            r.iter().map(|x| (x.start, x.end)).collect::<Vec<_>>(),
            [(2, 3)]
        );
        assert_eq!(
            STYLE
                .detect_android(&units(&"*a* ".repeat(600)), &[], false)
                .len(),
            512
        );
    }
}
