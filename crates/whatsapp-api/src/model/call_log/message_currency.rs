//! Android 2.26.43.72 local interactive amount previews.
use std::fmt;

/// Snapshot of CV4.A0M and CV4.A0O with English locale inputs.
/// Formatting performs no store or network access.
#[derive(Clone, Copy)]
pub struct ReminderAmount<'a> {
    /// CUG.A01, before Math.abs.
    pub units: i64,
    /// CUG.A00. Nonpositive offsets use one.
    pub offset: i32,
    /// Uppercase 0wl.A05 currency identifier.
    pub code: &'a str,
    /// 0wi.A01 decimal places. This comes from the currency object,
    /// independently of the amount offset.
    pub scale: u8,
    /// English region, for example US, IN, or empty for the en record.
    pub region: &'a str,
    /// CV4.A0K present suppresses the amount in BWd.A01.
    pub has_details: bool,
    /// 0wl.A06 symbol used by COX.A03 for GTQ only.
    pub gtq_symbol: Option<&'a str>,
    /// Local DecimalFormat grouping separator.
    pub grouping: char,
    /// Local DecimalFormat decimal separator.
    pub decimal: char,
}

impl fmt::Debug for ReminderAmount<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ReminderAmount([redacted])")
    }
}

impl<'a> ReminderAmount<'a> {
    /// English US separators and region. Supply the currency object's scale.
    pub fn us(units: i64, offset: i32, code: &'a str, scale: u8) -> Self {
        Self {
            units,
            offset,
            code,
            scale,
            region: "US",
            has_details: false,
            gtq_symbol: None,
            grouping: ',',
            decimal: '.',
        }
    }

    /// BWd.A01 preview. None for ineligible amounts or invalid currency codes.
    /// The returned string may contain private data.
    pub fn format_en(self) -> Option<String> {
        if self.has_details
            || self.units == 0
            || self.code.len() != 3
            || !self.code.bytes().all(|c| c.is_ascii_uppercase())
        {
            return None;
        }
        // CV4.A01 uses Math.abs(long), including Java's Long.MIN_VALUE case.
        // CH1.A00 constructs BigDecimal(double), not BigDecimal.valueOf.
        // Fixed precision rounds the exact binary quotient ties-to-even,
        // matching 0wq.<init>. 5gc.A03 fixes both fraction digit limits.
        #[allow(clippy::cast_precision_loss)]
        let quotient = self.units.wrapping_abs() as f64 / f64::from(self.offset.max(1));
        let fixed = format!("{:.*}", usize::from(self.scale), quotient);
        let magnitude = fixed.trim_start_matches('-');
        let (whole, fraction) = magnitude.split_once('.').unwrap_or((magnitude, ""));
        let mut number = String::new();
        if fixed.starts_with('-') {
            number.push('-');
        }
        // 14T.A01 uses CLDR key 5 for Latin digits. en-IN alone has a
        // secondary grouping size of two in the English pack.
        let secondary = if self.region == "IN" { 2 } else { 3 };
        for (i, digit) in whole.char_indices() {
            let remaining = whole.len() - i;
            if i != 0 && remaining >= 3 && (remaining - 3).is_multiple_of(secondary) {
                number.push(self.grouping);
            }
            number.push(digit);
        }
        if !fraction.is_empty() {
            number.push(self.decimal);
            number.push_str(fraction);
        }

        // 0wi.ATG 0094..00ea uses the MXN profile's dollar prefix,
        // the numeric formatter without currency, and a hard space.
        if self.code == "MXN" {
            return Some(format!("${number}\u{a0}MXN"));
        }
        // COX.<clinit>/A03 removes hard spaces and substitutes 0wl.A06.
        if self.code == "GTQ" {
            return Some(format!("{}{number}", self.gtq_symbol.unwrap_or(self.code)));
        }
        let symbol = english_symbol(self.region, self.code);
        // K0T.A00 and JxQ.A00 check the adjacent character pair. In
        // this table every non-symbol final character is a letter or a period.
        let explicit = matches!(self.region, "AT" | "MV" | "NL")
            || (self.region == "CH" && !fixed.starts_with('-'));
        let spacing = explicit
            || (symbol.ends_with(|c: char| c.is_ascii_alphabetic() || c == '.')
                && !number.starts_with('-'));
        let space = if spacing { "\u{a0}" } else { "" };
        Some(format!("{symbol}{space}{number}"))
    }
}

// 14U.<clinit> 16c4..23ea maps codes to keys 12..166. English
// assets/cldr_strings.pack records override the base en entry. A missing
// symbol falls back to the code in 14T.A02.
fn english_symbol<'a>(region: &str, code: &'a str) -> &'a str {
    match (region, code) {
        ("SX", "ANG") => "NAf.",
        ("AU" | "CC" | "CX" | "KI" | "NF" | "NR" | "TV", "AUD") => "$",
        ("BB", "BBD") => "$",
        ("BI", "BIF") => "FBu",
        ("BM", "BMD") => "$",
        ("AU", "BRL") => "BRL",
        ("BS", "BSD") => "$",
        ("BW", "BWP") => "P",
        ("BZ", "BZD") => "$",
        ("CA", "CAD") => "$",
        ("AU", "CAD") => "CAD",
        ("AU", "CNY") => "CNY",
        ("DK", "DKK") => "kr.",
        ("ER", "ERN") => "Nfk",
        ("AU", "EUR") => "EUR",
        ("FJ", "FJD") => "$",
        ("FK", "FKP") => "£",
        ("AU", "GBP") => "GBP",
        ("FK" | "GI" | "MT" | "SH" | "SS", "GBP") => "GB£",
        ("GH", "GHS") => "GH₵",
        ("GI", "GIP") => "£",
        ("GM", "GMD") => "D",
        ("GY", "GYD") => "$",
        ("AU", "HKD") => "HKD",
        ("AU", "ILS") => "ILS",
        ("AU", "INR") => "INR",
        ("JM", "JMD") => "$",
        ("AU", "JPY") => "JPY",
        ("AS" | "GU" | "MH" | "MP" | "PR" | "UM" | "US" | "VI", "JPY") => "¥",
        ("KE", "KES") => "Ksh",
        ("AU", "KRW") => "KRW",
        ("KY", "KYD") => "$",
        ("LR", "LRD") => "$",
        ("MG", "MGA") => "Ar",
        ("MO", "MOP") => "MOP$",
        ("MU", "MUR") => "Rs",
        ("MV", "MVR") => "Rf",
        ("MW", "MWK") => "MK",
        ("AU", "MXN") => "MXN",
        ("MY", "MYR") => "RM",
        ("NA", "NAD") => "$",
        ("NG", "NGN") => "₦",
        ("CK" | "NU" | "NZ" | "PN" | "TK", "NZD") => "$",
        ("AU", "NZD") => "NZD",
        ("PG", "PGK") => "K",
        ("AU", "PHP") => "PHP",
        ("PK", "PKR") => "Rs",
        ("RW", "RWF") => "RF",
        ("SB", "SBD") => "$",
        ("AU", "SCR") => "Rs",
        ("SC", "SCR") => "SR",
        ("SE", "SEK") => "kr",
        ("SG", "SGD") => "$",
        ("SH", "SHP") => "£",
        ("SL", "SLL") => "Le",
        ("SS", "SSP") => "£",
        ("SZ", "SZL") => "E",
        ("TO", "TOP") => "T$",
        ("TT", "TTD") => "$",
        ("AU", "TWD") => "TWD",
        ("TZ", "TZS") => "TSh",
        ("UG", "UGX") => "USh",
        ("AS" | "GU" | "IN" | "MH" | "MP" | "PR" | "UM" | "US" | "VI", "USD") => "$",
        ("AU", "USD") => "USD",
        ("AU", "VND") => "VND",
        ("VU", "VUV") => "VT",
        ("WS", "WST") => "WS$",
        ("AU", "XAF") => "XAF",
        ("AG" | "AI" | "DM" | "GD" | "KN" | "LC" | "MS" | "VC", "XCD") => "$",
        ("AU", "XCD") => "XCD",
        ("AU", "XOF") => "XOF",
        ("AU", "XPF") => "CFP",
        ("LS" | "ZA", "ZAR") => "R",
        ("ZM", "ZMW") => "K",
        (_, "AUD") => "A$",
        (_, "BRL") => "R$",
        (_, "CAD") => "CA$",
        (_, "CNY") => "CN¥",
        (_, "EUR") => "€",
        (_, "GBP") => "£",
        (_, "HKD") => "HK$",
        (_, "ILS") => "₪",
        (_, "INR") => "₹",
        (_, "JPY") => "JP¥",
        (_, "KRW") => "₩",
        (_, "MXN") => "MX$",
        (_, "NZD") => "NZ$",
        (_, "PHP") => "₱",
        (_, "TWD") => "NT$",
        (_, "USD") => "US$",
        (_, "VND") => "₫",
        (_, "XAF") => "FCFA",
        (_, "XCD") => "EC$",
        (_, "XOF") => "F CFA",
        (_, "XPF") => "CFPF",
        _ => code,
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        ReminderCandidate, ReminderDetail, ReminderFormatter, ReminderInteractive,
        ReminderRenderInputs,
    };
    use super::ReminderAmount as Amount;
    #[test]
    fn exact_binary_quotient_and_ties() {
        for (raw, offset, scale, expected) in [
            (2675, 1000, 2, "$2.67"),
            (125, 1000, 2, "$0.12"),
            (-375, 1000, 2, "$0.38"),
            (5, 2, 0, "$2"),
            (1005, 1000, 2, "$1.00"),
            (1, 1000, 2, "$0.00"),
            (-1234, -1, 3, "$1,234.000"),
            (i64::MAX, 0, 2, "$9,223,372,036,854,775,808.00"),
            (i64::MIN, 1, 2, "$-9,223,372,036,854,775,808.00"),
        ] {
            assert_eq!(
                Amount::us(raw, offset, "USD", scale).format_en().as_deref(),
                Some(expected)
            );
        }
    }
    #[test]
    fn english_symbols_and_exceptions() {
        for (region, code, expected) in [
            ("US", "USD", "$1,234,567.89"),
            ("", "USD", "US$1,234,567.89"),
            ("US", "BRL", "R$1,234,567.89"),
            ("US", "MXN", "$1,234,567.89\u{a0}MXN"),
            ("US", "GTQ", "Q1,234,567.89"),
            ("IN", "INR", "₹12,34,567.89"),
            ("AT", "EUR", "€\u{a0}1,234,567.89"),
            ("AU", "USD", "USD\u{a0}1,234,567.89"),
            ("DK", "DKK", "kr.\u{a0}1,234,567.89"),
            ("US", "ZZZ", "ZZZ\u{a0}1,234,567.89"),
        ] {
            let amount = Amount {
                region,
                gtq_symbol: Some("Q"),
                ..Amount::us(123456789, 100, code, 2)
            };
            assert_eq!(amount.format_en().unwrap(), expected);
        }
        let custom = Amount {
            grouping: '.',
            decimal: ',',
            ..Amount::us(12345, 10, "EUR", 2)
        };
        assert_eq!(custom.format_en().unwrap(), "€1.234,50");
        assert!(!format!("{custom:?}").contains("12345"));
    }
    #[test]
    fn raw_source_obeys_interactive_priority() {
        let mut source = ReminderInteractive {
            kind: 3,
            raw_amount: Some(Amount::us(1200, 100, "USD", 2)),
            ..Default::default()
        };
        source.parts.body = Some("fallback");
        let render = |s: &ReminderInteractive<'_>| {
            let Some(ReminderCandidate::Text(v)) = ReminderFormatter::for_kind(45)
                .renderer()
                .unwrap()
                .candidate_en(
                    false,
                    ReminderRenderInputs {
                        detail: Some(ReminderDetail::InteractiveSource(s)),
                        ..Default::default()
                    },
                )
            else {
                panic!()
            };
            v
        };
        assert_eq!(render(&source), "$12.00");
        source.amount = Some("");
        assert_eq!(render(&source), "");
        source.amount = None;
        source.raw_amount.as_mut().unwrap().has_details = true;
        assert_eq!(render(&source), "fallback");
        source.raw_amount = Some(Amount::us(0, 1, "USD", 2));
        assert_eq!(render(&source), "fallback");
        source.raw_amount = Some(Amount::us(2, 1, "USD", 2));
        source.upr = true;
        assert_eq!(render(&source), "Payment request");
        source.action = "split_payment";
        assert_eq!(render(&source), "Asked to split a payment");
    }
}
