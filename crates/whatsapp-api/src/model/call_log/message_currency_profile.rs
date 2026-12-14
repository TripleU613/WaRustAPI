//! Local Android 2.26.43.72 payment currency lookup for reminder text.
use super::ReminderAmount;
mod countries;
use countries::{calling_region, primary};
#[cfg(test)]
mod tests;

/// Which Android lookup supplied the profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReminderCurrencySource {
    /// Direct match in 0wd.A01's six built-in objects.
    BuiltIn,
    /// Local fiat_currencies row.
    Metadata,
    /// 14M.A04 table.
    Table,
    /// 0wl.A0E through the unknown currency or unset country.
    Unset,
}

/// 0wl display fields for an interactive reminder. No account lookup.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ReminderCurrency<'a> {
    /// 0wl.A05.
    pub code: &'a str,
    /// 0wl.A06, used for the special GTQ substitution.
    pub symbol: &'a str,
    /// 0wl.A02 currency offset, independent of a message's CUG.A00.
    pub offset: i32,
    /// 0wi.A01 decimal places.
    pub scale: u8,
    /// Source selected by the lookup.
    pub source: ReminderCurrencySource,
}

impl std::fmt::Debug for ReminderCurrency<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReminderCurrency([redacted])")
    }
}

const UNSET: ReminderCurrency<'static> = ReminderCurrency {
    code: "XXX",
    symbol: "XXX",
    offset: 10,
    scale: 1,
    source: ReminderCurrencySource::Unset,
};

impl<'a> ReminderCurrency<'a> {
    /// 0wd.A01. Supply a parsed local currency_metadata.json object when
    /// available. Matching is case sensitive and a missing code uses XXX.
    pub fn lookup(code: Option<&str>, metadata: Option<&'a serde_json::Value>) -> Self {
        let Some(code) = code else {
            return UNSET;
        };
        // 0wl.<clinit> and 0wd.<clinit>, including the inherited MXN dollar sign.
        let builtin = match code {
            "XXX" => Some(UNSET),
            "INR" => Some(profile("INR", "₹", 2)),
            "BRL" => Some(profile("BRL", "R$", 2)),
            "USD" => Some(profile("USD", "$", 2)),
            "MXN" => Some(profile("MXN", "$", 2)),
            "IDR" => Some(profile("IDR", "Rp", 2)),
            _ => None,
        };
        if let Some(p) = builtin {
            return Self {
                source: ReminderCurrencySource::BuiltIn,
                ..p
            };
        }
        let mut found = None;
        if let Some(rows) = metadata
            .and_then(|v| v.get("fiat_currencies"))
            .and_then(serde_json::Value::as_array)
        {
            // 0wd.A01 0114..021c puts each row immediately. A later
            // duplicate wins. A JSON failure leaves the earlier puts intact.
            for row in rows {
                let Some(p) = Self::from_row(row) else {
                    break;
                };
                if p.code == code {
                    found = Some(p);
                }
            }
        }
        found.or_else(|| table(code)).unwrap_or(UNSET)
    }

    fn from_row(row: &'a serde_json::Value) -> Option<Self> {
        let integer = |key: &str| {
            let field = row.get(key)?;
            field
                .as_i64()
                .and_then(|n| i32::try_from(n).ok())
                .or_else(|| field.as_str()?.parse::<i32>().ok())
        };
        // The icon and requestIcon reads have their own exception handler.
        // Weight is required by the constructor but unused by the caption.
        integer("weight")?;
        Some(Self {
            code: row.get("code")?.as_str()?,
            symbol: row.get("symbol")?.as_str()?,
            offset: integer("offset")?,
            scale: u8::try_from(integer("displayExponent")?).ok()?,
            source: ReminderCurrencySource::Metadata,
        })
    }

    /// Create US English inputs for ReminderInteractive.raw_amount.
    /// Preserve the actual message offset even when it differs from the profile.
    pub fn amount_us(self, units: i64, message_offset: i32) -> ReminderAmount<'a> {
        ReminderAmount {
            gtq_symbol: (self.code == "GTQ").then_some(self.symbol),
            ..ReminderAmount::us(units, message_offset, self.code, self.scale)
        }
    }
}

impl ReminderCurrency<'static> {
    /// 14M.A00 and A01 consult the country table only. Invalid country
    /// syntax returns None. Unmapped or unsupported entries use the unset profile.
    pub fn for_country(country: &str) -> Option<Self> {
        let code = if country.eq_ignore_ascii_case("PA") {
            "USD"
        } else if country.eq_ignore_ascii_case("SL") {
            "SLE"
        } else if valid_country(country) {
            primary(country).unwrap_or_default()
        } else {
            return None;
        };
        Some(table(code).unwrap_or(UNSET))
    }

    /// 14M.A03 resolves a calling code with an optional country hint.
    /// Only a literal "1" considers the hint, and only if it changes the
    /// first currency to another one supported by 14M.A04.
    pub fn calling_country<'a>(calling_code: &str, hint: Option<&'a str>) -> Option<&'a str> {
        let original = calling_region(calling_code.parse().ok()?)?;
        if calling_code == "1"
            && let Some(hint) = hint.filter(|s| *s != "ZZ")
        {
            if !valid_country(hint) {
                return None;
            }
            if let Some(key) = primary(hint)
                && table(key).is_some()
                && Some(key) != primary(original)
            {
                return Some(hint);
            }
        }
        Some(original)
    }
}

// 0PU.A00 accepts exactly two ASCII capitals.
fn valid_country(s: &str) -> bool {
    s.len() == 2 && s.bytes().all(|c| c.is_ascii_uppercase())
}

fn profile(code: &'static str, symbol: &'static str, scale: u8) -> ReminderCurrency<'static> {
    // 14M.A02 001e. The five non-XXX built-ins use this offset too.
    ReminderCurrency {
        code,
        symbol,
        scale,
        offset: 100,
        source: ReminderCurrencySource::Table,
    }
}

// 14M.A04, arguments to A02 in insertion order.
fn table(code: &str) -> Option<ReminderCurrency<'static>> {
    Some(match code {
        "USD" => profile("USD", "$", 2),
        "CAD" => profile("CAD", "CA$", 2),
        "PEN" => profile("PEN", "S/", 2),
        "MXN" => profile("MXN", "Mex$", 2),
        "COP" => profile("COP", "Col$", 2),
        "ARS" => profile("ARS", "Arg$", 2),
        "CLP" => profile("CLP", "$", 0),
        "IDR" => profile("IDR", "Rp", 2),
        "ILS" => profile("ILS", "₪", 2),
        "AED" => profile("AED", "د.إ", 2),
        "TRY" => profile("TRY", "₺", 2),
        "HKD" => profile("HKD", "HK$", 2),
        "TWD" => profile("TWD", "NT$", 2),
        "EGP" => profile("EGP", "ج.م", 2),
        "GHS" => profile("GHS", "GH₵", 2),
        "ZAR" => profile("ZAR", "R", 2),
        "SAR" => profile("SAR", "ر.س", 2),
        "LKR" => profile("LKR", "ර\u{dd4}.", 2),
        "VES" => profile("VES", "Bs.S", 2),
        "BOB" => profile("BOB", "Bs", 2),
        "MAD" => profile("MAD", "د.م.", 2),
        "MRU" => profile("MRU", "UM", 2),
        "XOF" => profile("XOF", "FCFA", 0),
        "GTQ" => profile("GTQ", "Q", 2),
        "ETB" => profile("ETB", "Br", 2),
        "TZS" => profile("TZS", "TSh", 2),
        "XAF" => profile("XAF", "FCFA", 0),
        "JOD" => profile("JOD", "JD", 3),
        "DZD" => profile("DZD", "د.ج", 2),
        "AOA" => profile("AOA", "Kz", 2),
        "BHD" => profile("BHD", "BD", 3),
        "CRC" => profile("CRC", "₡", 2),
        "CDF" => profile("CDF", "FC", 2),
        "DJF" => profile("DJF", "DJF", 0),
        "KWD" => profile("KWD", "د.ك", 3),
        "IQD" => profile("IQD", "ع.د", 0),
        "TND" => profile("TND", "DT", 3),
        "SLE" => profile("SLE", "Le", 2),
        "QAR" => profile("QAR", "QR", 2),
        "OMR" => profile("OMR", "ر.ع.", 3),
        "MZN" => profile("MZN", "MT", 2),
        "UYU" => profile("UYU", "$U", 2),
        "DOP" => profile("DOP", "RD$", 2),
        "HNL" => profile("HNL", "L", 2),
        "NIO" => profile("NIO", "C$", 2),
        "PYG" => profile("PYG", "₲", 0),
        "LBP" => profile("LBP", "ل.ل", 0),
        "LYD" => profile("LYD", "ل.د", 3),
        _ => return None,
    })
}
