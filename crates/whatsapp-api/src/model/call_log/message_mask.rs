//! Android 2.26.43.72 K3b spoiler ranges in Java character units.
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

// K3b.A05 tracks the open content index and last completed pair.
// A06 permits a new opener after an invalid closing boundary.
// A00 replaces the inclusive delimiter pair with seven fixed cells.
pub(super) fn conceal(s: Vec<u16>) -> Vec<u16> {
    let mut out = Vec::new();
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
                && (i + 1 == s.len() || boundary(&s, i + 1))
            {
                out.extend_from_slice(&s[copied..start - 2]);
                out.extend("⠁⠂⠃⠄⠅⠆⠇".encode_utf16());
                copied = i + 1;
                open = None;
                continue;
            }
        } else if i >= 2 && s[i - 2] == 124 {
            continue;
        }
        if i + 1 < s.len() && !whitespace(s[i + 1]) && (i == 1 || boundary(&s, i - 2)) {
            open = Some(i + 1);
        }
    }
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
}
