//! Android 2.26.43.72 Ici.A0C shared ordinary and special scanner.
use super::{
    OrdinaryReminderStyles, ReminderMarkup, ReminderRange, ReminderTextStep, SpecialReminderMarkup,
    SpecialReminderRange,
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
        scan(text, key_spans, self.limit_input, None)
            .into_iter()
            .map(|item| item.range)
            .collect()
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

fn item(kind: i32, start: usize, end: usize, width: usize) -> SpecialReminderRange {
    SpecialReminderRange {
        kind,
        range: ReminderRange { start, end, width },
    }
}

fn scan(
    text: &[u16],
    key_spans: &[Range<i32>],
    limit_input: i32,
    special: Option<SpecialReminderStyles>,
) -> Vec<SpecialReminderRange> {
    let mut excluded = exclusions(key_spans);
    let limit = range_limit(limit_input);
    let mut out: Vec<SpecialReminderRange> = Vec::new();
    let mut extras = Extras::default();
    let bars = special.is_some_and(|s| s.feature_56cd);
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
                        out.push(item(0, start, i, 1));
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
                && (boundary(prev) || after_emoji || (bars && prev == 124))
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
                    out.retain(|r| r.range.start < start || r.range.end >= end);
                    out.push(item(1, start, end, 3));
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
        if bars && let Some(range) = extras.spoilers.feed(text, i, older, prev) {
            out.push(SpecialReminderRange { kind: 15, range });
            if out.len() >= limit {
                break;
            }
        }
        if let Some(settings) = special {
            extras.observe(text, i, [older, prev, unit], settings, &mut out);
        }
        history = [prev, unit];
        after_emoji = false;
        i += 1;
    }
    out
}

/// Resolved Android 2.26.43.72 Ici.A09 settings for incoming special text.
#[derive(Clone, Copy, Debug, Default)]
pub struct SpecialReminderStyles {
    /// 1mz.A00 value for Ici.A00.
    pub limit_input: i32,
    /// First heading prerequisite.
    pub feature_30fb: bool,
    /// Second heading prerequisite.
    pub feature_2aea: bool,
    /// Allow H2 through H4 in addition to H1.
    pub feature_34da: bool,
    /// Recognize bracketed links and remove their destinations.
    pub feature_2466: bool,
    /// Recognize paired bars. Stripping their markers exposes their content.
    pub feature_56cd: bool,
}

impl SpecialReminderStyles {
    /// Detect mixed formatting in parser order with original LX/Key exclusions.
    pub fn detect(self, text: &[u16], key_spans: &[Range<i32>]) -> Vec<SpecialReminderRange> {
        scan(text, key_spans, self.limit_input, Some(self))
    }

    /// Project underlying text. Use the original text for masked notifications.
    pub fn strip(self, text: Vec<u16>) -> Option<Vec<u16>> {
        SpecialReminderMarkup {
            ranges: &self.detect(&text, &[]),
            feature_30fb: self.feature_30fb,
            feature_2aea: self.feature_2aea,
        }
        .strip(text)
    }

    /// Handle Special before mentions and pass other steps to the next formatter.
    pub fn formatter(
        self,
        mut next: impl FnMut(ReminderTextStep, Vec<u16>) -> Option<Vec<u16>>,
    ) -> impl FnMut(ReminderTextStep, Vec<u16>) -> Option<Vec<u16>> {
        move |step, text| {
            if step == ReminderTextStep::Special {
                self.strip(text)
            } else {
                next(step, text)
            }
        }
    }
}

#[derive(Default)]
struct Extras {
    spoilers: super::message_mask::Spoilers,
    label: Option<usize>,
    close: Option<usize>,
    destination: Option<usize>,
    emitted: bool,
}

impl Extras {
    fn observe(
        &mut self,
        text: &[u16],
        i: usize,
        [older, prev, unit]: [u16; 3],
        settings: SpecialReminderStyles,
        out: &mut Vec<SpecialReminderRange>,
    ) {
        // Ici.A0C 0528–0538 and 0652–0798. A09 passes no link callback.
        if settings.feature_2466 {
            match unit {
                91 => {
                    self.label = Some(i);
                    self.emitted = false;
                }
                93 if prev != 91 => self.close = Some(i),
                40 if prev == 93 => self.destination = Some(i),
                41 if prev != 40 && !self.emitted => {
                    if let (Some(a), Some(b), Some(c)) = (self.label, self.close, self.destination)
                        && a < b
                        && b < c
                        && c < i
                    {
                        out.push(item(7, a + 1, b, 1));
                        out.push(item(8, c, i + 1, 1));
                        self.emitted = true;
                    }
                }
                _ => {}
            }
        }
        // 0540–05de writes the range *before* the matched hash. The
        // Context stage strips the visible heading prefix separately.
        if unit != 35 || prev != 10 || !settings.feature_30fb || !settings.feature_2aea {
            return;
        }
        let n = text[i..].iter().take(5).take_while(|&&u| u == 35).count();
        if n > if settings.feature_34da { 4 } else { 1 }
            || i < n + 1
            || text[i - 1] != 10
            || text.get(i + n) != Some(&32)
            || text.get(i + n + 1).is_none_or(|&u| u == 10)
        {
            return;
        }
        out.push(item(9, i - n - 1, i, 0));
        if older == 10 && settings.feature_34da {
            out.push(item(0, i - 1, i, 0));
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

    const MIXED: SpecialReminderStyles = SpecialReminderStyles {
        limit_input: 0,
        feature_30fb: true,
        feature_2aea: true,
        feature_34da: true,
        feature_56cd: true,
        feature_2466: true,
    };

    #[test]
    fn special_completion_order_and_fences() {
        let text = units("*[x](dest)* ||_😀_||");
        let r = MIXED.detect(&text, &[]);
        assert_eq!(
            r.iter().map(|v| v.kind).collect::<Vec<_>>(),
            [7, 8, 0, 0, 15]
        );
        assert_eq!(MIXED.strip(text), Some(units("x 😀")));
        assert_eq!(
            MIXED.strip(units("```[x](dest) ||_y_||```")),
            Some(units("[x](dest) ||_y_||"))
        );
    }
    #[test]
    fn special_link_gate_and_empty_parts() {
        for s in ["[](x)", "[x]()", "[x] (y)", "[x](y"] {
            assert_eq!(MIXED.strip(units(s)), Some(units(s)));
        }
        let raw = units("[one](1) [two](2) ||three||");
        assert_eq!(MIXED.strip(raw.clone()), Some(units("one two three")));
        assert_eq!(
            SpecialReminderStyles::default().strip(raw.clone()),
            Some(raw.clone())
        );
        let excluded = [0..1, 18..19];
        assert_eq!(
            MIXED
                .detect(&raw, &excluded)
                .iter()
                .map(|v| v.kind)
                .collect::<Vec<_>>(),
            [7, 8]
        );
    }

    #[test]
    fn heading_offsets_precede_hash_and_context_keeps_its_turn() {
        let raw = units("abc\n\n## Title");
        let ranges = MIXED.detect(&raw, &[]);
        assert_eq!(
            ranges
                .iter()
                .map(|r| (r.kind, r.range.start, r.range.end))
                .collect::<Vec<_>>(),
            [(9, 2, 5), (0, 4, 5)]
        );
        assert!(
            SpecialReminderStyles {
                feature_34da: false,
                ..MIXED
            }
            .detect(&raw, &[])
            .is_empty()
        );
        assert!(MIXED.detect(&units("# First"), &[]).is_empty());
        let mut format = MIXED.formatter(STYLE.android_formatter(true, |_, t| Some(t)));
        assert_eq!(format(ReminderTextStep::Special, raw.clone()), Some(raw));
        assert_eq!(
            format(ReminderTextStep::Ordinary, units("*a*")),
            Some(units("a"))
        );
    }
    #[test]
    fn special_limit_checked_at_style_completion() {
        let raw = units(&("[x](y) ".repeat(256) + "*a* _b_"));
        let result = MIXED.detect(&raw, &[]);
        assert_eq!(result.len(), 513);
        assert_eq!(result.last().unwrap().kind, 0);
    }
}
