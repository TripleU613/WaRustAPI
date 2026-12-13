//! Exact candidate checks from 2.26.43.72 1ae.A09/A03, 27N.A01 and 1af.A01.
//! This is a presentation rule only. Never use it to admit a network request.

use icu_properties::{
    CodePointMapData, CodePointSetData,
    props::{Alphabetic, GeneralCategory, GeneralCategoryGroup, GraphemeExtend},
};

// 27N.A01 uses ICU \d for port digits and \w in the xn-- branch.
// Numeric symbols and fractions do not count as decimal digits.
fn decimal(c: char) -> bool {
    CodePointMapData::<GeneralCategory>::new().get(c) == GeneralCategory::DecimalNumber
}

fn word(c: char) -> bool {
    let category = CodePointMapData::<GeneralCategory>::new().get(c);
    CodePointSetData::new::<Alphabetic>().contains(c)
        || GeneralCategoryGroup::Mark.contains(category)
        || matches!(
            category,
            GeneralCategory::DecimalNumber | GeneralCategory::ConnectorPunctuation
        )
        || matches!(c, '\u{200c}' | '\u{200d}')
}

// Non-ASCII ranges shared by label and path character classes in 27N.<clinit>.
// Supplementary planes exclude their final two code points and most of plane 14.
fn international(c: char) -> bool {
    let n = u32::from(c);
    (matches!(n,0xa0..=0xd7ff|0xf900..=0xfdcf|0xfdf0..=0xffef)
        || (matches!(n,0x10000..=0xdfffd|0xe1000..=0xefffd) && n & 0xffff <= 0xfffd))
        && !matches!(
            n,
            0xa0 | 0x2000..=0x200a | 0x2028 | 0x2029 | 0x202f | 0x3000 | 0x3002 | 0xff09
        )
}

fn label(s: &str) -> bool {
    (1..=63).contains(&s.chars().count())
        && !s.starts_with('-')
        && !s.ends_with('-')
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || international(c))
}

fn suffix(s: &str) -> bool {
    if let Some(p) = s.strip_prefix("xn--") {
        return (1..=59).contains(&p.chars().count())
            && !p.ends_with('-')
            && p.chars().all(|c| c == '-' || word(c));
    }
    (2..=63).contains(&s.chars().count())
        && s.chars()
            .all(|c| c.is_ascii_alphabetic() || international(c))
}

// 27N.A01 counts a percent triplet as one token in user information
// and accepts a malformed escape only as the end of a preceding match.
fn token_end(s: &str, user: bool, max: usize) -> usize {
    let mut end = 0;
    for _ in 0..max {
        let rest = &s[end..];
        let Some(c) = rest.chars().next() else { break };
        if c == '%'
            && rest
                .as_bytes()
                .get(1..3)
                .is_some_and(|b| b.iter().all(u8::is_ascii_hexdigit))
        {
            end += 3;
        } else if c.is_ascii_alphanumeric()
            || if user {
                "$-_.+!*'(),;?&=".contains(c)
            } else {
                international(c) || ";/?:@&=#~$|[]-.+!*'(),_".contains(c)
            }
        {
            end += c.len_utf8();
        } else {
            break;
        }
    }
    end
}

fn user_end(s: &str) -> Option<usize> {
    let mut end = token_end(s, true, 64);
    if end == 0 {
        return None;
    }
    if let Some(password) = s[end..].strip_prefix(':') {
        let len = token_end(password, true, 25);
        if len == 0 {
            return None;
        }
        end += 1 + len;
    }
    s[end..].starts_with('@').then_some(end + 1)
}

fn boundary(s: &str) -> bool {
    s.chars().next().is_none_or(|c| c == '_' || !word(c))
}

// 27N.A01 greedy host labels. Keep the latest eligible suffix so an
// invalid final label can fall back to a previous dot boundary. Only
// scan a path once, after choosing the host and optional decimal port.
fn host_end(s: &str) -> Option<usize> {
    let mut start = 0;
    let mut best = None;
    while let Some(dot) = s[start..]
        .char_indices()
        .take(64)
        .find_map(|(i, c)| (c == '.').then_some(i))
    {
        let name = &s[start..start + dot];
        let next = &s[start + dot + 1..];
        if !label(name) {
            break;
        }
        start += name.len() + 1;
        let mut len = 0;
        for c in next.chars().take(63) {
            if c == '.' {
                break;
            }
            len += c.len_utf8();
            if boundary(&next[len..]) && suffix(&next[..len]) {
                best = Some(start + len);
            }
        }
    }
    let mut end = best?;
    if let Some(port) = s[end..].strip_prefix(':') {
        let digits: usize = port
            .chars()
            .take(5)
            .take_while(|&c| decimal(c))
            .map(char::len_utf8)
            .sum();
        if digits != 0 && boundary(&port[digits..]) {
            end += digits + 1;
        }
    }
    if s[end..].starts_with(['/', '?', '#']) {
        let limit = end + token_end(&s[end..], false, usize::MAX);
        if boundary(&s[limit..]) {
            return Some(limit);
        }
        if let Some((i, _)) = s[end..limit]
            .char_indices()
            .rev()
            .find(|&(_, c)| c == '_' || !word(c))
        {
            return Some(end + i);
        }
    }
    Some(end)
}

// Prefer the first successful user-info interpretation, even if the
// alternative query interpretation would consume more characters.
fn match_end(s: &str, www: bool) -> Option<usize> {
    if !www
        && let Some(n) = user_end(s)
        && let Some(len) = host_end(&s[n..])
    {
        return Some(n + len);
    }
    host_end(s)
}

pub(super) fn recognized(s: &str) -> bool {
    // 1ae.A03 001c..0038 searches at most 4096 UTF-16 units. 1af.A00
    // 001c..003c uses the original string and can add one following slash.
    // No other expansion can satisfy A09's exact equality check.
    let s = match s.encode_utf16().take(4098).count() {
        0..=4096 => s,
        4097 => match s.strip_suffix('/') {
            Some(prefix) => prefix,
            None => return false,
        },
        _ => return false,
    };
    let Some((scheme, rest)) = s.split_once("://") else {
        return false;
    };
    // 27N.A01 inline case folding and 1af.A01 regionMatches(true,...)
    // also admit the long s in the final position of HTTPS.
    let base = scheme.strip_suffix(['s', 'S', 'ſ']).unwrap_or(scheme);
    if !base.eq_ignore_ascii_case("http") {
        return false;
    }
    match_end(rest, false) == Some(rest.len())
}

// ICU word boundaries ignore grapheme extensions and format controls.
// The explicit underscore lookbehind in 27N only checks the adjacent byte.
fn scheme_boundary(prefix: &str) -> bool {
    prefix.ends_with('_')
        || prefix
            .chars()
            .rev()
            .find(|&c| {
                !CodePointSetData::new::<GraphemeExtend>().contains(c)
                    && CodePointMapData::<GeneralCategory>::new().get(c) != GeneralCategory::Format
            })
            .is_none_or(|c| !word(c))
}

// Android 2.26.43.72 1ae.A05 uses the first accepted match with
// punctuation adjustment enabled. The caller caps input at 4096 bytes.
pub(in crate::transport) fn first_for_status(body: &str) -> Option<&str> {
    let mut resume = 0;
    for (start, initial) in body.char_indices() {
        if start < resume || !matches!(initial, 'h' | 'H' | 'w' | 'W') {
            continue;
        }
        let rest = &body[start..];
        let www = rest
            .get(..4)
            .is_some_and(|s| s.eq_ignore_ascii_case("www."));
        let offset = if www {
            4
        } else if rest
            .get(..7)
            .is_some_and(|s| s.eq_ignore_ascii_case("http://"))
        {
            7
        } else if rest
            .get(..8)
            .is_some_and(|s| s.eq_ignore_ascii_case("https://"))
        {
            8
        } else if rest
            .get(..9)
            .is_some_and(|s| s.eq_ignore_ascii_case("httpſ://"))
        {
            9
        } else {
            continue;
        };
        if !scheme_boundary(&body[..start]) {
            continue;
        }
        let previous = body[..start].chars().next_back();
        let Some(len) = match_end(&rest[offset..], www) else {
            continue;
        };
        let end = offset + len;
        resume = start + end;
        // 1af.A00 rejects a preceding @. The scheme filter skips www.
        if www || previous == Some('@') {
            continue;
        }
        let mut found = &rest[..end];
        // Ict.A00 checks the outer pair before the preceding/last pair.
        let closing = match previous {
            Some('(') => Some(')'),
            Some('[') => Some(']'),
            Some('{') => Some('}'),
            Some(c @ ('*' | '~' | '_')) => Some(c),
            _ => None,
        };
        if let Some(c) = closing
            && !rest[end..].starts_with(c)
            && let Some(inner) = found.strip_suffix(c)
        {
            found = inner;
        }
        // 1af.A00 00e2..01fa trims punctuation and only unmatched ')'.
        let mut depth = 0usize;
        let mut keep = 0;
        for (i, c) in found.char_indices() {
            match c {
                '(' => depth += 1,
                ')' if depth > 0 => depth -= 1,
                ')' | '.' | ',' | '!' | '?' => continue,
                _ => {}
            }
            keep = i + c.len_utf8();
        }
        return Some(&found[..keep]);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::recognized;
    #[test]
    fn status_preview_first_match_icu_boundaries() {
        use super::first_for_status;
        let link = "https://x.com";
        for prefix in [" \u{301}", " \u{20dd}", " \u{200d}", " \u{ad}", "x_", "x🏼"] {
            assert_eq!(
                first_for_status(&format!("{prefix}{link}")),
                Some(link),
                "{prefix:?}"
            );
        }
        for prefix in [
            "x\u{301}",
            "x\u{200b}",
            "x\u{200d}",
            "x\u{fe0f}",
            "_\u{301}",
            " \u{93e}",
        ] {
            assert_eq!(
                first_for_status(&format!("{prefix}{link} https://y.org")),
                Some("https://y.org"),
                "{prefix:?}"
            );
        }
        for (input, want) in [
            ("https://x.com:123456", "https://x.com"),
            ("https://x.com:٤٢/x%aa%z", "https://x.com:٤٢/x%aa"),
            ("https://x.com?u@a.org,yes", "https://x.com?u@a.org"),
            ("https://x.com?u@a.org1,yes", "https://x.com?u@a.org1,yes"),
            ("https://x.com/abc\u{e0100}", "https://x.com"),
            ("https://x.com/a(b(c)))).!?", "https://x.com/a(b(c))"),
        ] {
            assert_eq!(first_for_status(input), Some(want), "{input:?}");
        }
        let long = format!("{} {link}", "https://".repeat(500));
        assert_eq!(first_for_status(&long), Some(link));
    }

    #[test]
    fn status_preview_matcher_icu_vectors() {
        for row in include_str!("../../../../fixtures/status-link-vectors.txt").lines() {
            let (expected, s) = row.split_once(' ').unwrap();
            assert_eq!(recognized(s), expected == "1", "{s:?}");
        }
    }
    #[test]
    fn status_preview_matcher_boundaries() {
        let s = format!("https://x.com/{}", "😀".repeat(2041));
        assert_eq!(s.encode_utf16().count(), 4096);
        assert!(recognized(&s));
        assert!(recognized(&format!("{s}/")));
        assert!(!recognized(&format!("{s}//")));
        assert!(!recognized(&format!("{s}a")));
        let ascii = format!("https://x.com/{}/", "a".repeat(4082));
        assert_eq!(ascii.len(), 4097);
        assert!(recognized(&ascii));
        let incomplete = format!("https://x.com/{}%4/", "a".repeat(4080));
        assert_eq!(incomplete.len(), 4097);
        assert!(!recognized(&incomplete));
        assert!(!recognized(&format!(
            "https://x.com/{}😀",
            "a".repeat(4081)
        )));
        for (n, p, ok) in [(64, 25, true), (65, 25, false), (64, 26, false)] {
            assert_eq!(
                recognized(&format!(
                    "https://{}:{}@x.com",
                    "%41".repeat(n),
                    "a".repeat(p)
                )),
                ok
            );
        }
    }
}
