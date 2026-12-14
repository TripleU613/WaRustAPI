//! String.format subset for Android 2.26.43.72 application templates.
//! 0Fc.A0S (00a4), 0Pj.A01 (003a), 0Pj.A03 (0058).
/// A host argument. Text is never interpreted as another format string.
#[derive(Clone, Copy, Debug)]
pub enum Argument<'a> {
    /// Already rendered text for %s.
    Text(&'a str),
    /// Signed integral value for %d or %s.
    Integer(i64),
    /// Finite number for %.1f.
    Float(f64),
    /// Java null.
    Null,
}

/// Host number symbols for the selected locale.
#[derive(Clone, Copy, Debug)]
pub struct Symbols {
    /// Zero of a contiguous decimal digit set.
    pub zero: char,
    /// Decimal separator.
    pub decimal: char,
}
impl Default for Symbols {
    fn default() -> Self {
        Self {
            zero: '0',
            decimal: '.',
        }
    }
}

impl Symbols {
    fn localize(self, s: &str) -> Option<String> {
        s.chars()
            .map(|c| match c {
                '.' => Some(self.decimal),
                '0'..='9' => char::from_u32((self.zero as u32) + c.to_digit(10)?),
                _ => Some(c),
            })
            .collect()
    }
}

// Round the decimal representation half up, including negative ties.
// Multiplying the binary float by ten can round before the tie check.
fn tenths(value: f64) -> Option<String> {
    if !value.is_finite() {
        return None;
    }
    let printed = value.abs().to_string();
    let (whole, fraction) = printed.split_once('.').unwrap_or((&printed, ""));
    let mut digits = whole.as_bytes().to_vec();
    digits.push(fraction.as_bytes().first().copied().unwrap_or(b'0'));
    if fraction.as_bytes().get(1).is_some_and(|b| *b >= b'5') {
        let mut carry = true;
        for d in digits.iter_mut().rev() {
            if *d != b'9' {
                *d += 1;
                carry = false;
                break;
            }
            *d = b'0';
        }
        if carry {
            digits.insert(0, b'1');
        }
    }
    digits.insert(digits.len() - 1, b'.');
    if value.is_sign_negative() {
        digits.insert(0, b'-');
    }
    String::from_utf8(digits).ok()
}

fn number(s: &mut &str) -> Option<Option<usize>> {
    let count = s.bytes().take_while(u8::is_ascii_digit).count();
    if count == 0 {
        return Some(None);
    }
    if s.starts_with('0') {
        return None;
    }
    let (raw, rest) = s.split_at(count);
    *s = rest;
    Some(Some(raw.parse().ok()?))
}

/// Substitute ordinary and indexed strings, decimal integers, one-place
/// floats and escaped percent signs. Width counts UTF-16 units. Rejects
/// invalid syntax, missing or incompatible arguments and output over 1 MiB.
pub fn render(mut template: &str, args: &[Argument<'_>], symbols: Symbols) -> Option<String> {
    const MAX: usize = 1024 * 1024;
    if template.len() > MAX {
        return None;
    }
    let mut out = String::new();
    let mut next = 0;
    while let Some((literal, rest)) = template.split_once('%') {
        if literal.len() > MAX - out.len() {
            return None;
        }
        out.push_str(literal);
        if let Some(rest) = rest.strip_prefix('%') {
            if out.len() == MAX {
                return None;
            }
            out.push('%');
            template = rest;
            continue;
        }
        template = rest;
        let first = number(&mut template)?;
        // Explicit positions do not advance the ordinary argument cursor.
        let (index, width) = if let Some(rest) = template.strip_prefix('$') {
            template = rest;
            (first?.checked_sub(1)?, number(&mut template)?)
        } else {
            next += 1;
            (next - 1, first)
        };
        let arg = *args.get(index)?;
        let (kind, rest) = if let Some(r) = template.strip_prefix(".1f") {
            ('f', r)
        } else if let Some(r) = template.strip_prefix('s') {
            ('s', r)
        } else {
            ('d', template.strip_prefix('d')?)
        };
        template = rest;
        let owned;
        let value = match (kind, arg) {
            (_, Argument::Null) => "null",
            ('s', Argument::Text(s)) => s,
            ('s', Argument::Integer(n)) => {
                owned = n.to_string();
                &owned
            }
            ('d', Argument::Integer(n)) => {
                owned = symbols.localize(&n.to_string())?;
                &owned
            }
            ('f', Argument::Float(n)) => {
                owned = symbols.localize(&tenths(n)?)?;
                &owned
            }
            _ => return None,
        };
        if value.len() > MAX - out.len() {
            return None;
        }
        let pad = width.map_or(0, |w| w.saturating_sub(value.encode_utf16().count()));
        if pad > MAX - out.len() - value.len() {
            return None;
        }
        out.extend(std::iter::repeat_n(' ', pad));
        out.push_str(value);
    }
    if template.len() > MAX - out.len() {
        return None;
    }
    out.push_str(template);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::{Argument::*, *};
    #[test]
    fn single_pass() {
        let args = [Text("%2$s"), Text("😀")];
        assert_eq!(
            render("%2$3s:%s:%2$s:%s%%", &args, Symbols::default()).as_deref(),
            Some(" 😀:%2$s:😀:😀%")
        );
        for bad in [
            "%",
            "%0$s",
            "%3$s",
            "%d",
            "%99999999s",
            "%f",
            "%9999999999999999999999s",
        ] {
            assert!(render(bad, &args, Symbols::default()).is_none());
        }
    }
    #[test]
    fn numbers() {
        let symbols = Symbols {
            zero: '٠',
            decimal: '٫',
        };
        let args = [Integer(-42), Float(9.95), Null];
        assert_eq!(
            render("%1$d %1$s %2$.1f %3$d", &args, symbols).as_deref(),
            Some("-٤٢ -42 ١٠٫٠ null")
        );
        assert_eq!(tenths(-0.0).as_deref(), Some("-0.0"));
        assert_eq!(tenths(-1.25).as_deref(), Some("-1.3"));
        assert!(tenths(f64::NAN).is_none());
    }
}
