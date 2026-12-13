//! Exact candidate checks from 2.26.43.72 1ae.A09/A03, 27N.A01 and 1af.A01.
//! This is a presentation rule only. Never use it to admit a network request.

use icu_properties::{
    CodePointMapData, CodePointSetData,
    props::{Alphabetic, GeneralCategory, GeneralCategoryGroup},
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

// Percent triplets count as one token in the user and password bounds.
fn tokens(s: &str, limit: Option<usize>) -> bool {
    let mut chars = s.chars();
    let mut count = 0;
    while let Some(c) = chars.next() {
        count += 1;
        if c == '%' {
            if !(0..2).all(|_| chars.next().is_some_and(|d| d.is_ascii_hexdigit())) {
                return false;
            }
        } else if !(c.is_ascii_alphanumeric()
            || match limit {
                Some(_) => "$-_.+!*'(),;?&=".contains(c),
                None => international(c) || ";/?:@&=#~$|[]-.+!*'(),_".contains(c),
            })
        {
            return false;
        }
    }
    limit.is_none_or(|max| (1..=max).contains(&count))
}

fn host_and_tail(rest: &str) -> bool {
    let split = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(split);
    let host = match authority.split_once(':') {
        // The pattern constrains width, not the socket port range.
        Some((name, port))
            if (1..=5).contains(&port.chars().count()) && port.chars().all(decimal) =>
        {
            name
        }
        Some(_) => return false,
        None => authority,
    };
    let Some((labels, tld)) = host.rsplit_once('.') else {
        return false;
    };
    suffix(tld) && labels.split('.').all(label) && tokens(tail, None)
}

// 27N.A01 ends the authority with a non-word, end or underscore lookahead.
// When a greedy user-info branch succeeds on a shorter authority, Matcher.find
// commits to it. A09 then rejects the shorter string instead of retrying it
// as a longer query. Only inspect possible suffixes after valid labels.
fn has_host_prefix(mut rest: &str) -> bool {
    while let Some((name, next)) = rest.split_once('.') {
        if !label(name) {
            break;
        }
        for (end, c) in next.char_indices().take(64) {
            if (c == '_' || !word(c)) && suffix(&next[..end]) {
                return true;
            }
            if c == '.' {
                break;
            }
        }
        rest = next;
    }
    false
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
    // '?' may be either a query delimiter or part of the optional user info.
    if let Some((info, host)) = rest.split_once('@') {
        let valid = match info.split_once(':') {
            Some((name, password)) => tokens(name, Some(64)) && tokens(password, Some(25)),
            None => tokens(info, Some(64)),
        };
        if valid {
            if host_and_tail(host) {
                return true;
            }
            if info.contains('?') && has_host_prefix(host) {
                return false;
            }
        }
    }
    host_and_tail(rest)
}

// Android 2.26.43.72 1ae.A05 uses the first accepted match with
// punctuation adjustment enabled. The caller caps input at 4096 bytes.
pub(in crate::transport) fn first_for_status(body: &str) -> Option<&str> {
    let mut resume = 0;
    for (start, initial) in body.char_indices() {
        if start < resume || !matches!(initial, 'h' | 'H' | 'w' | 'W') {
            continue;
        }
        let previous = body[..start].chars().next_back();
        if previous.is_some_and(|c| c != '_' && word(c)) {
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
        // Stop at a hard separator. Try the longest matching prefix whose
        // following character satisfies 27N's nonword/end/underscore check.
        let limit = rest
            .find(|c: char| !(c.is_ascii_graphic() || international(c)))
            .unwrap_or(rest.len());
        // A dotted host is required. Avoid testing every suffix of
        // repeated malformed scheme prefixes.
        let authority = rest[offset..limit]
            .split(['/', '#'])
            .next()
            .unwrap_or_default();
        if !authority.contains('.') {
            continue;
        }
        let mut ends = std::iter::once(limit).chain(
            rest[..limit]
                .char_indices()
                .rev()
                .filter_map(|(i, c)| (c == '_' || !word(c)).then_some(i)),
        );
        let Some(end) = ends.find(|&end| {
            end > offset
                && if www {
                    host_and_tail(&rest[offset..end])
                } else {
                    recognized(&rest[..end])
                }
        }) else {
            continue;
        };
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
