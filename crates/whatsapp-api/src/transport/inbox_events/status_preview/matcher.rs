//! Exact candidate checks from 2.26.43.72 1ae.A09/A03, 27N.A01 and 1af.A01.
//! This is a presentation rule only. Never use it to admit a network request.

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
        return (1..=59).contains(&p.len())
            && !p.ends_with('-')
            && p.bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'));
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
            if (1..=5).contains(&port.len()) && port.bytes().all(|c| c.is_ascii_digit()) =>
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

pub(super) fn recognized(s: &str) -> bool {
    // A03's 4096 UTF-16 search window and A09's equality check.
    if s.encode_utf16().take(4097).count() > 4096 {
        return false;
    }
    let Some((scheme, rest)) = s.split_once("://") else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
        return false;
    }
    // '?' may be either a query delimiter or part of the optional user info.
    if host_and_tail(rest) {
        return true;
    }
    let Some((info, host)) = rest.split_once('@') else {
        return false;
    };
    let valid = match info.split_once(':') {
        Some((name, password)) => tokens(name, Some(64)) && tokens(password, Some(25)),
        None => tokens(info, Some(64)),
    };
    valid && host_and_tail(host)
}

#[cfg(test)]
mod tests {
    use super::recognized;
    #[test]
    fn status_preview_matcher_java_vectors() {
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
        assert!(!recognized(&format!("{s}a")));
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
