//! Android 2.26.43.72 K3b spoiler ranges in Java character units.
use super::{ReminderRange, SpecialReminderRange};
use icu_properties::{
    CodePointMapData,
    props::{GeneralCategory, GeneralCategoryGroup},
};

// K3b.A03 tests the complete code point even at a trailing surrogate.
fn boundary(s: &[u16], i: usize) -> bool {
    if s[i] == 47 {
        return false;
    }
    if matches!(s[i], 0xfe0f | 0x20e3) || matches!(s.get(i + 1), Some(0xfe0f | 0x20e3)) {
        return true;
    }
    let at = if i > 0 && (0xdc00..=0xdfff).contains(&s[i]) && (0xd800..=0xdbff).contains(&s[i - 1])
    {
        i - 1
    } else {
        i
    };
    let Some(Ok(c)) = char::decode_utf16(s[at..].iter().copied()).next() else {
        return true;
    };
    let category = CodePointMapData::<GeneralCategory>::new().get(c);
    !(GeneralCategoryGroup::Letter.contains(category)
        || GeneralCategoryGroup::Mark.contains(category)
        || category == GeneralCategory::DecimalNumber)
}

pub(super) fn whitespace(unit: u16) -> bool {
    matches!(unit,9..=13|28..=32|0x1680|0x2000..=0x2006|0x2008..=0x200a|0x2028|0x2029|0x205f|0x3000)
}

// Ici.A00 chooses the same range budget for both parsers.
pub(super) fn range_limit(input: i32) -> usize {
    if input >= 0x7db { 0x400 } else { 0x200 }
}

impl SpecialReminderRange {
    /// Detect spoiler ranges in the special reminder parser's paired-bar branch.
    /// Supply the resolved 0x56cd switch and the 1mz.A00 result. Other styles
    /// and their competition for the range budget are outside this scan.
    /// Stripping the returned markers exposes the contents. Keep concealment
    /// on the original input when preparing a masked notification.
    pub fn detect_spoilers(text: &[u16], feature_56cd: bool, limit_input: i32) -> Vec<Self> {
        let mut result = Vec::new();
        if feature_56cd {
            // Android 2.26.43.72 Ici.A00 compares 1mz.A00 against 0x7db.
            let limit = range_limit(limit_input);
            visit_pairs(text, |range| {
                // Ici.A0C 0a32–0a66 sets JzD.A02 to 15 before checking size.
                result.push(Self { range, kind: 15 });
                result.len() < limit
            });
        }
        result
    }
}

// Ici.A0C 0990–0a88 and K3b.A05 track the open content index and
// last completed pair. A06 permits reopening after a bad closing boundary.
fn visit_pairs(s: &[u16], mut visit: impl FnMut(ReminderRange) -> bool) {
    let mut copied = 0;
    let mut open = None;
    for i in 1..s.len() {
        if s[i] != 124 || s[i - 1] != 124 || i - 1 < copied {
            continue;
        }
        if let Some(start) = open {
            if s.get(i + 1) == Some(&124) || start >= i - 1 {
                continue;
            }
            if !whitespace(s[start])
                && !whitespace(s[i - 2])
                && (i + 1 == s.len() || boundary(s, i + 1))
            {
                if !visit(ReminderRange {
                    start,
                    end: i - 1,
                    width: 2,
                }) {
                    break;
                }
                copied = i + 1;
                open = None;
                continue;
            }
        } else if i >= 2 && s[i - 2] == 124 {
            continue;
        }
        if i + 1 < s.len() && !whitespace(s[i + 1]) && (i == 1 || boundary(s, i - 2)) {
            open = Some(i + 1);
        }
    }
}

// K3b.A00 replaces the inclusive delimiter pair with seven fixed cells.
pub(super) fn conceal(s: Vec<u16>) -> Vec<u16> {
    let mut out = Vec::new();
    let mut copied = 0;
    visit_pairs(&s, |r| {
        out.extend_from_slice(&s[copied..r.start - r.width]);
        out.extend("⠁⠂⠃⠄⠅⠆⠇".encode_utf16());
        copied = r.end + r.width;
        true
    });
    if copied == 0 {
        return s;
    }
    out.extend_from_slice(&s[copied..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separators_and_unicode_boundaries() {
        let mask = |s: &str| String::from_utf16(&conceal(s.encode_utf16().collect())).unwrap();
        let cells = "⠁⠂⠃⠄⠅⠆⠇";
        for s in [
            "|| x||",
            "||x ||",
            "a||x||",
            "||x||/",
            "/||x||",
            "||x||9",
            "𐐀||x||",
            "||x||\u{301}",
            "||x",
            "||||",
        ] {
            assert_eq!(mask(s), s);
        }
        assert_eq!(mask("😀||x||! ||y||"), format!("😀{cells}! {cells}"));
        assert_eq!(mask("||x||1\u{fe0f}"), format!("{cells}1\u{fe0f}"));
        assert_eq!(mask("||one\ntwo||"), cells);
    }
    #[test]
    fn incomplete_surrogates_are_preserved() {
        let mut units = vec![0xd800];
        units.extend("||x||".encode_utf16());
        units.push(0xdc00);
        let out = conceal(units);
        assert_eq!(out[0], 0xd800);
        assert_eq!(out.len(), 9);
        assert_eq!(out[8], 0xdc00);
    }

    #[test]
    fn detected_ranges_feed_special_text_without_replacing_the_mask() {
        let text: Vec<_> = "😀||a😀||! ||b||".encode_utf16().collect();
        let ranges = SpecialReminderRange::detect_spoilers(&text, true, 0);
        assert_eq!(
            ranges
                .iter()
                .map(|r| (r.kind, r.range.start, r.range.end, r.range.width))
                .collect::<Vec<_>>(),
            [(15, 4, 7, 2), (15, 13, 14, 2)]
        );
        let markup = super::super::SpecialReminderMarkup {
            ranges: &ranges,
            feature_30fb: false,
            feature_2aea: false,
        };
        assert_eq!(
            markup.strip(text.clone()),
            Some("😀a😀! b".encode_utf16().collect())
        );
        assert_eq!(
            String::from_utf16(&conceal(text)).unwrap(),
            "😀⠁⠂⠃⠄⠅⠆⠇! ⠁⠂⠃⠄⠅⠆⠇"
        );
    }
    #[test]
    fn android_range_budget_and_flag() {
        let text: Vec<_> = "||x|| ".repeat(1025).encode_utf16().collect();
        for (flag, input, count) in [(false, 2048, 0), (true, 2010, 512), (true, 2011, 1024)] {
            let ranges = SpecialReminderRange::detect_spoilers(&text, flag, input);
            assert_eq!(ranges.len(), count);
            if let Some(last) = ranges.last() {
                assert_eq!(last.range.end, count * 6 - 3);
            }
        }
        assert_eq!(conceal(text).len(), 1025 * 8);
    }
    #[test]
    fn java_edges_and_reopening() {
        for s in [
            "𐐀||a||",
            "||a||𐐀",
            "||a||/",
            "||a||\u{301}",
            "||a ||",
            "|| a||",
        ] {
            assert!(
                SpecialReminderRange::detect_spoilers(
                    &s.encode_utf16().collect::<Vec<_>>(),
                    true,
                    0
                )
                .is_empty()
            );
        }
        for (s, start) in [
            // The first pair opens before the third bar becomes content.
            ("|||a||", 2),
            ("||a ||b||", 6),
            ("||a||1\u{fe0f}", 2),
            ("||a||1\u{20e3}", 2),
            ("||\u{a0}||", 2),
        ] {
            let ranges = SpecialReminderRange::detect_spoilers(
                &s.encode_utf16().collect::<Vec<_>>(),
                true,
                0,
            );
            assert_eq!(ranges.len(), 1);
            assert_eq!(ranges[0].range.start, start);
        }
    }
}
