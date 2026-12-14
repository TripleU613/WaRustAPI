//! Android 2.26.43.72 0Pq.A01 decimal operands and 1VS.A01 dispatch.
use super::{Quantity, mapped};

/// Select a pack category for a decimal spelling such as "1.00" or ".5".
/// The whole component must fit i32, and the unsigned fraction must fit a
/// Java long. Requires an ASCII point and digits after it. No exponent.
pub fn decimal(language: &str, region: &str, spelling: &str) -> Option<Quantity> {
    let rule = mapped(language, region)?;
    Some(Operands::parse(spelling)?.select(rule.id))
}

struct Operands {
    n: f64,
    i: i32,
    v: usize,
    f: i64,
    t: i64,
}

impl Operands {
    // 0Pq.A01 at 0116–018c passes Double.parseDouble, visible digits,
    // signed integer part, fraction, and fraction without trailing zeros.
    fn parse(value: &str) -> Option<Self> {
        let (whole, fraction) = value.split_once('.')?;
        if fraction.is_empty() || !fraction.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let i = if whole.is_empty() {
            0
        } else {
            whole.parse().ok()?
        };
        let trimmed = fraction.trim_end_matches('0');
        Some(Self {
            n: value.parse().ok()?,
            i,
            v: fraction.len(),
            f: fraction.parse().ok()?,
            t: if trimmed.is_empty() {
                0
            } else {
                trimmed.parse().ok()?
            },
        })
    }

    // Keep exact comparisons: cmpl-double and cmpg-double use the parsed
    // IEEE value, while rem-long operates on the independent digit strings.
    fn select(&self, id: u8) -> Quantity {
        use Quantity::*;
        let Self { n, i, v, f, t } = *self;
        let whole = n == f64::from(i);
        let digit = n % 10.0;
        let pair = n % 100.0;
        let last = f % 10;
        let two = f % 100;
        match id {
            0 if n == 1.0 || (t != 0 && matches!(i, 0 | 1)) => One,
            1 if t != 0 || (i % 10 == 1 && i % 100 != 11) => One,
            2 | 11 if last == 1 && two != 11 => One,
            3 if !matches!(last, 4 | 6 | 9) => One,
            // Latvian 0xb16 distinguishes exactly two visible digits.
            4 if digit == 0.0
                || (whole && (11.0..=19.0).contains(&pair))
                || (v == 2 && (11..=19).contains(&two)) =>
            {
                Zero
            }
            4 if (digit == 1.0 && pair != 11.0) || (last == 1 && (v != 2 || two != 11)) => One,
            5 | 6 | 27 | 28 if n == 0.0 => Zero,
            5 | 29 | 30 if matches!(i, 0 | 1) => One,
            6 | 7 | 8 | 20 | 21 | 23 | 24 | 26..=28 | 32 | 35 if n == 1.0 => One,
            7 | 24 | 27 | 28 if n == 2.0 => Two,
            8 | 21 if i == 0 => One,
            8 if whole && (2..=10).contains(&i) => Few,
            9 | 13 => Few,
            11 if (2..=4).contains(&last) && !(12..=14).contains(&two) => Few,
            // Gaelic 0958–097c compares doubles before the integer-part guard.
            12 if matches!(n, 1.0 | 11.0) => One,
            12 if matches!(n, 2.0 | 12.0) => Two,
            12 | 18 | 20 | 23 | 24 | 26..=28 | 33 | 34 if whole => super::select(id, i),
            14 => match two {
                1 => One,
                2 => Two,
                3 | 4 => Few,
                _ => Other,
            },
            // Czech/Slovak and Manx always use many for visible fractions.
            16 | 25 => Many,
            18 if digit == 1.0 && pair != 11.0 => One,
            18 if digit == 0.0 => Many,
            19 if digit == 1.0 && (!whole || !(11.0..=19.0).contains(&pair)) => One,
            19 if whole && (2.0..=9.0).contains(&digit) && !(11.0..=19.0).contains(&pair) => Few,
            19 if f != 0 => Many,
            20 if n == 0.0 => Few,
            23 if digit == 1.0 && !matches!(pair, 11.0 | 71.0 | 91.0) => One,
            23 if digit == 2.0 && !matches!(pair, 12.0 | 72.0 | 92.0) => Two,
            23 if digit == 9.0 => Few,
            23 if n != 0.0 && n % 1_000_000.0 == 0.0 => Many,
            26 if n == 0.0 => Zero,
            26 if matches!(pair, 2.0 | 22.0 | 42.0 | 62.0 | 82.0)
                || matches!(n % 100_000.0, 40_000.0 | 60_000.0 | 80_000.0)
                || n % 1_000_000.0 == 100_000.0 =>
            {
                Two
            }
            26 if matches!(pair, 3.0 | 23.0 | 43.0 | 63.0 | 83.0) => Few,
            26 if matches!(pair, 1.0 | 21.0 | 41.0 | 61.0 | 81.0) => Many,
            28 if n == 3.0 => Few,
            28 if n == 6.0 => Many,
            32 if n == 0.0 || (i == 0 && f == 1) => One,
            _ => Other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn visible_digits() {
        use Quantity::*;
        assert!(matches!(decimal("sr", "", "1.1"), Some(One)));
        assert!(matches!(decimal("sr", "", "1.10"), Some(Other)));
        assert!(matches!(decimal("en", "US", "1.0"), Some(Other)));
        assert!(matches!(decimal("pt", "BR", "1.0"), Some(One)));
        assert!(matches!(decimal("pt", "PT", "1.0"), Some(Other)));
        assert!(matches!(
            decimal("gd", "", "0.999999999999999999"),
            Some(One)
        ));
        assert!(matches!(decimal("da", "", ".5"), Some(One)));
        for invalid in [
            "1",
            "1.",
            ".",
            "-.1",
            "1.2e3",
            "0.1.2",
            "2147483648.1",
            "1.9223372036854775808",
        ] {
            assert!(decimal("sr", "", invalid).is_none());
        }
    }
    #[test]
    fn bytecode_fingerprint() {
        // APK 2.26.43.72 1VS.A01, signed inputs and rounded boundary cases.
        let mut hash = 0xcbf29ce484222325u64;
        for id in 0..36 {
            for whole in (-21..=124).chain([
                999,
                1000,
                19000,
                20000,
                21000,
                40000,
                100000,
                1000000,
                i32::MAX,
                i32::MIN,
            ]) {
                for fraction in [
                    "0",
                    "00",
                    "1",
                    "01",
                    "11",
                    "12",
                    "13",
                    "14",
                    "19",
                    "21",
                    "02",
                    "03",
                    "04",
                    "05",
                    "06",
                    "09",
                    "10",
                    "20",
                    "100",
                    "110",
                    "101",
                    "111",
                    "121",
                    "000000001",
                    "999999999",
                    "999999999999999999",
                    "100000000000000001",
                ] {
                    let op = Operands::parse(&format!("{whole}.{fraction}")).unwrap();
                    hash = (hash ^ op.select(id) as u64).wrapping_mul(0x100000001b3);
                }
            }
        }
        assert_eq!(hash, 0x63b734152f2636ca);
    }
}
