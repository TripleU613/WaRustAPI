//! Integer application and duration quantities from Android 2.26.43.72.
use super::Quantity;

/// Select the application pack slot for a signed integer and canonical locale.
/// Unknown languages have no rule. Scripts do not displace the region.
pub fn integer(language: &str, region: &str, count: i32) -> Option<Quantity> {
    if language == "pt" && super::language::european_portuguese(region) {
        return Some(select(31, count));
    }
    Some(rule(language)?(count))
}

/// Resolve a canonical language or region tag for [super::Locale::quantity].
/// Use lowercase languages and uppercase regions. Unknown languages return None.
/// Accepts signed 32-bit integer counts. Fraction operands are zero.
pub fn rule(tag: &str) -> Option<fn(i32) -> Quantity> {
    let mut parts = tag.split(['-', '_']);
    let lang = parts.next()?;
    // 0Q6.A00 expands pt_PT via 0Pt.<clinit>.
    if lang == "pt"
        && parts
            .next()
            .is_some_and(super::language::european_portuguese)
    {
        return Some(|n| select(31, n));
    }
    // 0Q6.<clinit> stores these language groups with the 1VS switch IDs.
    Some(match lang {
        "bm" | "bo" | "dz" | "id" | "ig" | "ii" | "in" | "ja" | "jbo" | "jv" | "jw" | "kde"
        | "kea" | "km" | "ko" | "lkt" | "lo" | "ms" | "my" | "nqo" | "osa" | "root" | "sah"
        | "ses" | "sg" | "su" | "th" | "to" | "vi" | "wo" | "yo" | "yue" | "zh" => {
            |n| select(10, n)
        }
        "am" | "as" | "bn" | "fa" | "gu" | "hi" | "kn" | "zu" => |n| select(21, n),
        "ff" | "fr" | "hy" | "kab" => |n| select(29, n),
        "pt" => |n| select(30, n),
        "ast" | "ca" | "de" | "en" | "et" | "fi" | "fy" | "gl" | "ia" | "io" | "it" | "ji"
        | "nl" | "sc" | "scn" | "sv" | "sw" | "ur" | "yi" => |n| select(31, n),
        "si" => |n| select(32, n),
        "ak" | "bho" | "guw" | "ln" | "mg" | "nso" | "pa" | "ti" | "wa" => |n| select(33, n),
        "tzm" => |n| select(34, n),
        "af" | "an" | "asa" | "az" | "bem" | "bez" | "bg" | "brx" | "ce" | "cgg" | "chr"
        | "ckb" | "dv" | "ee" | "el" | "eo" | "es" | "eu" | "fo" | "fur" | "gsw" | "ha" | "haw"
        | "hu" | "jgo" | "jmc" | "ka" | "kaj" | "kcg" | "kk" | "kkj" | "kl" | "ks" | "ksb"
        | "ku" | "ky" | "lb" | "lg" | "mas" | "mgo" | "ml" | "mn" | "mr" | "nah" | "nb" | "nd"
        | "ne" | "nn" | "nnh" | "no" | "nr" | "ny" | "nyn" | "om" | "or" | "os" | "pap" | "ps"
        | "rm" | "rof" | "rwk" | "saq" | "sd" | "sdh" | "seh" | "sn" | "so" | "sq" | "ss"
        | "ssy" | "st" | "syr" | "ta" | "te" | "teo" | "tig" | "tk" | "tn" | "tr" | "ts" | "ug"
        | "uz" | "ve" | "vo" | "vun" | "wae" | "xh" | "xog" => |n| select(35, n),
        "da" => |n| select(0, n),
        "is" => |n| select(1, n),
        "mk" => |n| select(2, n),
        "ceb" | "fil" | "tl" => |n| select(3, n),
        "lv" | "prg" => |n| select(4, n),
        "lag" => |n| select(5, n),
        "ksh" => |n| select(6, n),
        "iu" | "naq" | "se" | "sma" | "smi" | "smj" | "smn" | "sms" => |n| select(7, n),
        "shi" => |n| select(8, n),
        "mo" | "ro" => |n| select(9, n),
        "bs" | "hr" | "sh" | "sr" => |n| select(11, n),
        "gd" => |n| select(12, n),
        "sl" => |n| select(13, n),
        "dsb" | "hsb" => |n| select(14, n),
        "he" | "iw" => |n| select(15, n),
        "cs" | "sk" => |n| select(16, n),
        "pl" => |n| select(17, n),
        "be" => |n| select(18, n),
        "lt" => |n| select(19, n),
        "mt" => |n| select(20, n),
        "ru" | "uk" => |n| select(22, n),
        "br" => |n| select(23, n),
        "ga" => |n| select(24, n),
        "gv" => |n| select(25, n),
        "kw" => |n| select(26, n),
        "ar" | "ars" => |n| select(27, n),
        "cy" => |n| select(28, n),
        _ => return None,
    })
}

// 1VS.A01 with zero fraction operands. 0Pq.A01 maps returned masks to
// pack indices. 0Pq.A01 at 0196–01b6 passes signed long and double
// operands unchanged. Java remainder keeps the dividend sign.
fn select(id: u8, n: i32) -> Quantity {
    use Quantity::*;
    if n < 0 {
        return match id {
            3 => One,
            4 if n % 10 == 0 => Zero,
            15 | 17 | 18 | 22 if n % 10 == 0 => Many,
            23 if n % 1_000_000 == 0 => Many,
            25 if n % 100 == 0 => Few,
            _ => Other,
        };
    }
    let digit = n % 10;
    let pair = n % 100;
    let singular = digit == 1 && pair != 11;
    let small = matches!(digit, 2..=4) && !matches!(pair, 12..=14);
    match id {
        0 | 31 | 35 if n == 1 => One,
        1 | 2 if singular => One,
        3 if !matches!(digit, 4 | 6 | 9) => One,
        4 if digit == 0 || matches!(pair, 11..=19) => Zero,
        4 if digit == 1 => One,
        5 | 6 if n == 0 => Zero,
        5 | 6 | 7 | 9 | 15 | 16 | 17 | 20 | 24 | 26..=28 if n == 1 => One,
        7 | 15 | 24 | 27 | 28 if n == 2 => Two,
        8 | 21 | 29 | 30 | 32..=34 if n <= 1 => One,
        8 if n <= 10 => Few,
        9 if n == 0 || matches!(pair, 2..=19) => Few,
        11 | 18 | 22 if singular => One,
        11 | 17 | 18 | 22 if small => Few,
        12 if matches!(n, 1 | 11) => One,
        12 if matches!(n, 2 | 12) => Two,
        12 if matches!(n,3..=10|13..=19) => Few,
        13 | 14 => match pair {
            1 => One,
            2 => Two,
            3 | 4 => Few,
            _ => Other,
        },
        15 if n > 10 && digit == 0 => Many,
        16 if matches!(n, 2..=4) => Few,
        17 | 18 | 22 => Many,
        19 if !matches!(pair, 11..=19) => match digit {
            1 => One,
            2..=9 => Few,
            _ => Other,
        },
        20 if n == 0 || matches!(pair, 2..=10) => Few,
        20 if matches!(pair, 11..=19) => Many,
        23 if digit == 1 && !matches!(pair, 11 | 71 | 91) => One,
        23 if digit == 2 && !matches!(pair, 12 | 72 | 92) => Two,
        23 if matches!(digit, 3 | 4 | 9) && pair < 90 => Few,
        // 1VS.A01 0550, Breton nonzero multiples of a million.
        23 if n != 0 && n % 1_000_000 == 0 => Many,
        24 if matches!(n, 3..=6) => Few,
        // 1VS.A01 0550, Breton nonzero multiples of a million.
        23 if n != 0 && n % 1_000_000 == 0 => Many,
        24 if matches!(n, 7..=10) => Many,
        25 if digit == 1 => One,
        25 if digit == 2 => Two,
        25 if pair % 20 == 0 => Few,
        26..=28 if n == 0 => Zero,
        // Cornish 024a–02e2 tests the low five and six decimal digits.
        26 if n % 1000 == 0
            && (matches!(n % 100_000, 1000..=20_000 | 40_000 | 60_000 | 80_000)
                || n % 1_000_000 == 100_000) =>
        {
            Two
        }
        26 => match pair % 20 {
            1 => Many,
            2 => Two,
            3 => Few,
            _ => Other,
        },
        27 if matches!(pair, 3..=10) => Few,
        27 if pair >= 11 => Many,
        28 if n == 3 => Few,
        28 if n == 6 => Many,
        34 if matches!(n, 11..=99) => One,
        _ => Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn integer_rules() {
        // FNV-1a over each row of the 1VS integer trace, in switch order.
        for (tag, expected) in [
            ("da", 0x9af536d83e70486d),
            ("is", 0x1e20e1cbf90817af),
            ("mk", 0x1e20e1cbf90817af),
            ("ceb", 0xd17d9dfc4aee13a7),
            ("lv", 0x26371e1a9e9147bf),
            ("lag", 0x8e539dc991f3c98e),
            ("ksh", 0x8e539dc991f3c98e),
            ("iu", 0x757ca981a9e72b2c),
            ("shi", 0x0ade2c5372af7b2b),
            ("mo", 0x84a353dd12798811),
            ("bm", 0x68ee28ec81c36c0f),
            ("bs", 0x9e99c7d092cd83ef),
            ("gd", 0x125c7ffd2526dc77),
            ("sl", 0x201c921738c5ccbb),
            ("dsb", 0x201c921738c5ccbb),
            ("he", 0x24e9f7595e0eab84),
            ("cs", 0x35b7095283774a99),
            ("pl", 0xcb65dbd81ee91d1b),
            ("be", 0x225d2fa27cf55874),
            ("lt", 0x760d3a33a9d66d73),
            ("mt", 0x8b7f7bfb8dcb5aa1),
            ("am", 0x880e156f2b5c1bf7),
            ("ru", 0x225d2fa27cf55874),
            ("br", 0x82571a0493a44b63),
            ("ga", 0xe7cde7a022cf24b8),
            ("gv", 0xbc2ff23d5d9c2eef),
            ("kw", 0xebbc7782cd22aed3),
            ("ar", 0x2b1d4600d837ad40),
            ("cy", 0xf179683ea5efe2a0),
            ("ff", 0x880e156f2b5c1bf7),
            ("pt", 0x880e156f2b5c1bf7),
            ("ast", 0x9af536d83e70486d),
            ("si", 0x880e156f2b5c1bf7),
            ("ak", 0x880e156f2b5c1bf7),
            ("tzm", 0x9881bdddaed28405),
            ("af", 0x9af536d83e70486d),
        ] {
            let get = rule(tag).unwrap();
            let hash = (0..=596).fold(0xcbf29ce484222325_u64, |h, n| {
                (h ^ get(n) as u64).wrapping_mul(0x100000001b3)
            });
            assert_eq!(hash, expected, "{tag}");
        }
    }
    #[test]
    fn signed_bytecode_fingerprint() {
        // 1VS.A01, rules 0..35. Independent DEX interpreter, APK 2.26.43.72.
        let mut hash = 0xcbf29ce484222325_u64;
        for id in 0..36 {
            let counts = (-1000..=1000)
                .chain((-1100..=1100).flat_map(|n| [n * 1000 - 1, n * 1000, n * 1000 + 1]))
                .chain([i32::MIN, i32::MAX]);
            for n in counts {
                hash = (hash ^ select(id, n) as u64).wrapping_mul(0x100000001b3);
            }
        }
        assert_eq!(hash, 0x49c1a9c91bf08c4c);
    }
    #[test]
    fn application_counts() {
        use Quantity::*;
        assert!(matches!(integer("kw", "", 100_000), Some(Two)));
        assert!(matches!(integer("kw", "", 200_000), Some(Other)));
        assert!(matches!(integer("br", "", 1_000_000), Some(Many)));
        assert!(matches!(integer("ru", "", 1_001), Some(One)));
        assert!(matches!(integer("pt", "AO", 0), Some(Other)));
        assert!(matches!(integer("pt", "BR", 0), Some(One)));
        assert!(matches!(integer("ar", "", 103), Some(Few)));
        assert!(integer("und", "", 3).is_none());
    }
    #[test]
    fn region_and_language_choices() {
        use Quantity::*;
        assert!(matches!(rule("pt-BR").unwrap()(0), One));
        for tag in ["pt_PT", "pt-AO", "pt-CH"] {
            assert!(matches!(rule(tag).unwrap()(0), Other));
        }
        assert!(matches!(rule("ro").unwrap()(101), Other));
        assert!(matches!(rule("br").unwrap()(73), Few));
        assert!(matches!(rule("iw").unwrap()(20), Many));
        assert!(matches!(rule("ru-RU").unwrap()(22), Few));
        assert!(matches!(rule("ar").unwrap()(0), Zero));
        assert!(rule("unknown").is_none());
    }
}
