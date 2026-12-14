//! Android 2.26.43.72 Ici.A0C ordinary plain-string branch through Icn.A02.
use super::{ReminderMarkup, ReminderRange, ReminderRemoval, ReminderTextStep, message_mask};
use icu_properties::{
    CodePointMapData,
    props::{GeneralCategory, GeneralCategoryGroup},
};

/// Plain ordinary reminders with the 0x5d63 parser selected. Android
/// Spanned inputs carrying pre-existing exclusion spans are outside this API.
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
        let limit = message_mask::range_limit(self.limit_input);
        let mut out = Vec::new();
        let mut open = [None; 4];
        let mut fence = None;
        let mut closed = None;
        let mut prev = 32;
        for (i, &unit) in text.iter().enumerate() {
            let next = text.get(i + 1).copied().unwrap_or(32);
            let after = text.get(i + 2).copied().unwrap_or(32);
            // Icn.A02 021e–0256 and 04d6–0528.
            let slot = match unit {
                42 if matches!(next, 0xfe0f | 0x20e3) => {
                    prev = 32;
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
                && text[i - 2..i] == [96, 96]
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
            prev = unit;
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
}
