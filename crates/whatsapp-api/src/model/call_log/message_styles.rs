//! Android 2.26.43.72 Ici.A0C ordinary formatting branch through Icn.A02.
use super::{ReminderMarkup, ReminderRange, ReminderRemoval, ReminderTextStep, message_mask};
use icu_properties::{
    CodePointMapData,
    props::{GeneralCategory, GeneralCategoryGroup},
};
use std::ops::Range;

/// Ordinary reminder settings. The default methods select 0x5d63.
/// Use detect_android or android_formatter to supply the switch.
#[derive(Clone, Copy, Debug)]
pub struct OrdinaryReminderStyles {
    /// 1mz.A00 input to Ici.A00.
    pub limit_input: i32,
    /// Icg.A01 removal strategy.
    pub removal: ReminderRemoval,
}

// 0Fv.A01 accepts both Java whitespace and space characters.
fn space(unit: u16) -> bool {
    message_mask::whitespace(unit) || matches!(unit, 0xa0 | 0x2007 | 0x202f)
}

// Icn.A00 checks char categories. A surrogate pair is an allowed boundary,
// even when the decoded scalar is a letter. K3b.A03 differs here.
fn blocks(unit: u16, next: u16) -> bool {
    if matches!(unit, 0xfe0f | 0x20e3) || matches!(next, 0xfe0f | 0x20e3) {
        return false;
    }
    let Some(c) = char::from_u32(unit.into()) else {
        return false;
    };
    let cat = CodePointMapData::<GeneralCategory>::new().get(c);
    GeneralCategoryGroup::Letter.contains(cat)
        || matches!(
            cat,
            GeneralCategory::DecimalNumber
                | GeneralCategory::NonspacingMark
                | GeneralCategory::SpacingMark
        )
}

// Icn.<clinit> and A02 04de–050e exclude the shrug's two underscores.
fn shrug(s: &[u16], i: usize) -> bool {
    [2, 6].into_iter().any(|offset| {
        i.checked_sub(offset).is_some_and(|start| {
            s[start..]
                .iter()
                .copied()
                .take(9)
                .eq(r"¯\_(ツ)_/¯".encode_utf16())
        })
    })
}

fn remove_inside(out: &mut Vec<ReminderRange>, left: usize, right: usize) {
    // Jz2 stores inclusive marker positions. Ici.A0C converts them to content.
    out.retain(|r| r.start - r.width <= left || r.end + r.width > right);
}

impl OrdinaryReminderStyles {
    /// Return content ranges in Android completion order for bold, italic,
    /// strikethrough, inline code and fenced code. Keep all offsets in UTF-16.
    pub fn detect(self, text: &[u16]) -> Vec<ReminderRange> {
        self.detect_spanned(text, &[])
    }

    /// Detect styles with original Android LX/Key span coordinates. These
    /// half-open UTF-16 intervals suppress marker recognition within them.
    /// Ignore detached spans with either endpoint equal to -1.
    pub fn detect_spanned(self, text: &[u16], key_spans: &[Range<i32>]) -> Vec<ReminderRange> {
        let mut excluded = exclusions(key_spans);
        let limit = message_mask::range_limit(self.limit_input);
        let mut out = Vec::new();
        let mut open = [None; 4];
        let mut fence = None;
        let mut closed = None;
        let mut history = [32, 32];
        for (i, &unit) in text.iter().enumerate() {
            if excluded(i) {
                // Icn.A02 0092–00a2 keeps pending styles and fences.
                history = [0xfffc; 2];
                continue;
            }
            let [older, prev] = history;
            history = [prev, unit];
            let next = text.get(i + 1).copied().unwrap_or(32);
            let after = text.get(i + 2).copied().unwrap_or(32);
            // Icn.A02 021e–0256 and 04d6–0528.
            let slot = match unit {
                42 if matches!(next, 0xfe0f | 0x20e3) => {
                    history[1] = 32;
                    continue;
                }
                42 => Some(0),
                95 if !shrug(text, i) => Some(1),
                126 => Some(2),
                96 if next != 96 && prev != 96 => Some(3),
                _ => None,
            };
            if let Some(k) = slot {
                if let Some(left) = open[k] {
                    // Icn.A02 0168–01a8. Closing cancels later openers.
                    if !space(prev) && !blocks(next, after) {
                        // 019e jumps to 00e8 even when no content was emitted.
                        if i > left + 1 {
                            if k == 3 {
                                remove_inside(&mut out, left, i);
                            }
                            out.push(ReminderRange {
                                start: left + 1,
                                end: i,
                                width: 1,
                            });
                            if out.len() >= limit {
                                break;
                            }
                        }
                        for pending in &mut open {
                            if *pending >= Some(left) {
                                *pending = None;
                            }
                        }
                        if fence > Some(left) {
                            fence = None;
                        }
                    }
                } else if prev != unit && !blocks(prev, unit) && !space(next) {
                    open[k] = Some(i);
                }
            } else if unit == 96
                && i >= 2
                && [older, prev] == [96, 96]
                && closed.is_none_or(|end| end < i - 2)
            {
                // Icn.A02 025a–0358. The fence survives LF and empty candidates.
                let marker = i - 2;
                if let Some(left) = fence {
                    if left + 3 < marker && text[left + 3..marker].iter().any(|&u| !space(u)) {
                        remove_inside(&mut out, left, i);
                        out.push(ReminderRange {
                            start: left + 3,
                            end: marker,
                            width: 3,
                        });
                        if out.len() >= limit {
                            break;
                        }
                        open.fill(None);
                        closed = Some(i);
                        fence = None;
                    }
                } else {
                    fence = Some(marker);
                }
            } else if unit == 10 {
                open.fill(None);
            }
        }
        out
    }

    /// Resolve and strip ordinary formatting before mention replacement.
    pub fn strip(self, text: Vec<u16>) -> Option<Vec<u16>> {
        ReminderMarkup {
            ranges: &self.detect(&text),
            removal: self.removal,
        }
        .strip(text)
    }

    /// Scan with LX/Key exclusions and remove markers. Pass all existing
    /// span positions separately for batch remapping. Preserve their flags
    /// and identities in the same order outside this plain-text model.
    /// Sequential removal supports only an empty positions slice.
    pub fn strip_spanned(
        self,
        text: Vec<u16>,
        key_spans: &[Range<i32>],
        positions: &mut [Range<i32>],
    ) -> Option<Vec<u16>> {
        ReminderMarkup {
            ranges: &self.detect_spanned(&text, key_spans),
            removal: self.removal,
        }
        .strip_with_spans(text, positions)
    }

    /// Detect styles with LX/Key exclusions and perform sequential edits
    /// with flag-aware span tracking. Batch callers use strip_spanned.
    pub fn strip_sequential(
        self,
        text: Vec<u16>,
        key_spans: &[Range<i32>],
        spans: &mut [super::ReminderSpan],
    ) -> Option<Vec<u16>> {
        ReminderMarkup {
            ranges: &self.detect_spanned(&text, key_spans),
            removal: self.removal,
        }
        .strip_sequential(text, spans)
    }

    /// Handle only the Ordinary stage. Forward other stages unchanged to next.
    pub fn formatter(
        self,
        mut next: impl FnMut(ReminderTextStep, Vec<u16>) -> Option<Vec<u16>>,
    ) -> impl FnMut(ReminderTextStep, Vec<u16>) -> Option<Vec<u16>> {
        move |step, text| {
            if step == ReminderTextStep::Ordinary {
                self.strip(text)
            } else {
                next(step, text)
            }
        }
    }
}

// Both parsers visit offsets in ascending order.
pub(super) fn exclusions(key_spans: &[Range<i32>]) -> impl FnMut(usize) -> bool {
    // Icw.A00 filters detached endpoints. Icn.A02 tests membership
    // regardless of list order, so a sorted sweep handles overlaps.
    let mut spans: Vec<_> = key_spans
        .iter()
        .filter(|s| s.start != -1 && s.end != -1 && s.start < s.end)
        .map(|s| s.start.max(0) as usize..s.end.max(0) as usize)
        .collect();
    spans.sort_unstable_by_key(|r| r.start);
    let mut pending = spans.into_iter().peekable();
    let mut until = 0;
    move |i| {
        while let Some(span) = pending.next_if(|r| r.start <= i) {
            until = until.max(span.end);
        }
        i < until
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn units(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }
    const STYLE: OrdinaryReminderStyles = OrdinaryReminderStyles {
        limit_input: 0,
        removal: ReminderRemoval::Batch,
    };
    fn check(cases: &[(&str, &str)]) {
        for removal in [ReminderRemoval::Batch, ReminderRemoval::Sequential] {
            for &(raw, want) in cases {
                let parser = OrdinaryReminderStyles { removal, ..STYLE };
                assert_eq!(parser.strip(units(raw)), Some(units(want)), "{raw}");
            }
        }
    }
    #[test]
    fn nested_and_crossing() {
        check(&[
            ("*_~😀~_*", "😀"),
            ("*a _b* c_", "a _b c_"),
            ("*a\nb*", "*a\nb*"),
            ("*a* _b_ ~c~", "a b c"),
            ("*a*word", "*a*word"),
            ("**", "**"),
            ("**.x*", "**.x*"),
        ]);
        assert_eq!(
            STYLE
                .detect(&units("*_😀_*"))
                .iter()
                .map(|r| (r.start, r.end))
                .collect::<Vec<_>>(),
            [(2, 4), (1, 5)]
        );
    }
    #[test]
    fn code_drops_completed_children() {
        check(&[
            ("`*x*`", "*x*"),
            ("*`a`*", "a"),
            ("``` *a*\n_b_ ```", " *a*\n_b_ "),
            ("```  ```", "```  ```"),
            ("``x``", "``x``"),
            ("`x\ny`", "`x\ny`"),
        ]);
    }
    #[test]
    fn java_char_boundaries() {
        let shrug = r"¯\_(ツ)_/¯";
        check(&[
            (shrug, shrug),
            ("𐐀*x*𐐀", "𐐀x𐐀"),
            ("a*x*", "a*x*"),
            ("*\u{a0}x*", "*\u{a0}x*"),
            ("*x*\u{301}", "*x*\u{301}"),
            ("*\u{fe0f}x*", "*\u{fe0f}x*"),
            ("*x*1\u{20e3}", "x1\u{20e3}"),
        ]);
        assert_eq!(STYLE.strip(vec![42, 0xd800, 42]), Some(vec![0xd800]));
    }
    #[test]
    fn shared_budget_and_forwarding() {
        let text = units(&"*a* _b_ ~c~ `d` ".repeat(300));
        assert_eq!(STYLE.detect(&text).len(), 512);
        assert_eq!(
            OrdinaryReminderStyles {
                limit_input: 2011,
                ..STYLE
            }
            .detect(&text)
            .len(),
            1024
        );
        let mut format = STYLE.formatter(|_, t| Some(t));
        assert_eq!(
            format(ReminderTextStep::Special, units("*a*")),
            Some(units("*a*"))
        );
        assert_eq!(
            format(ReminderTextStep::Ordinary, units("*a*")),
            Some(units("a"))
        );
    }

    #[test]
    fn exclusions_keep_open_styles_and_original_lookahead() {
        let text = units("*a _b_ c*");
        let mut spans = [3..6, 0..9, 1..1, 9..9];
        assert_eq!(
            STYLE.strip_spanned(text, &[4..6, 3..5], &mut spans),
            Some(units("a _b_ c"))
        );
        assert_eq!(spans, [2..5, 0..7, 0..0, 7..7]);
        for (raw, span, want) in [
            ("*a*", -1..3, "a"),
            ("*a*", Range { start: 0, end: -1 }, "a"),
            ("*a*", 0..1, "*a*"),
            ("*a*", 2..3, "*a*"),
            ("*a*", 1..1, "a"),
            ("a*x*", 0..1, "ax"),
            ("*x*a", 3..4, "*x*a"),
            ("*a\nb*", 2..3, "a\nb"),
            ("```x```", 1..2, "```x```"),
        ] {
            assert_eq!(
                STYLE.strip_spanned(units(raw), &[span], &mut []),
                Some(units(want)),
                "{raw}"
            );
        }
    }

    #[test]
    fn span_positions_clamp_and_preserve_duplicate_order() {
        let mut spans = [-4..100, 2..4, 2..4, 4..6, 0..2];
        assert_eq!(
            STYLE.strip_spanned(units("*_😀_*"), &[], &mut spans),
            Some(units("😀"))
        );
        assert_eq!(spans, [0..2, 0..2, 0..2, 2..2, 0..0]);
        let sequential = OrdinaryReminderStyles {
            removal: ReminderRemoval::Sequential,
            ..STYLE
        };
        let old = spans.clone();
        assert_eq!(
            sequential.strip_spanned(units("*x*"), &[], &mut spans),
            None
        );
        assert_eq!(spans, old);
        assert_eq!(
            sequential.strip_spanned(units("*x*"), std::slice::from_ref(&(0..1)), &mut []),
            Some(units("*x*"))
        );
    }
}
