use super::{ReminderCurrency as Currency, ReminderCurrencySource as Source};
use serde_json::json;

#[test]
fn builtins_precede_metadata_and_tables() {
    let data = json!({"fiat_currencies":[
        {"code":"USD","symbol":"test","offset":500,"displayExponent":0,"weight":1},
        {"code":"CAD","symbol":"first","offset":100,"displayExponent":2,"weight":1},
        {"code":"CAD","symbol":"second","offset":1000,"displayExponent":3,"weight":1},
        {"code":"JPY","symbol":"¥","offset":1,"displayExponent":0,"weight":1}
    ]});
    let get = |code| Currency::lookup(Some(code), Some(&data));
    let usd = get("USD");
    assert_eq!(
        (usd.source, usd.symbol, usd.scale),
        (Source::BuiltIn, "$", 2)
    );
    let cad = get("CAD");
    assert_eq!(
        (cad.source, cad.symbol, cad.scale, cad.offset),
        (Source::Metadata, "second", 3, 1000)
    );
    assert_eq!(cad.amount_us(1234, 100).format_en().unwrap(), "CA$12.340");
    assert_eq!(get("JPY").amount_us(33, 2).format_en().unwrap(), "¥16");
    assert_eq!(get("KWD").scale, 3);
    assert_eq!(get("usd").source, Source::Unset);
    assert!(!format!("{cad:?}").contains("second"));
}

#[test]
fn bad_required_row_stops_after_prior_inserts() {
    let data = json!({"fiat_currencies":[
        {"code":"GTQ","symbol":"local","offset":100,"displayExponent":"2","weight":1},
        {"code":"CAD","symbol":"bad","offset":100,"displayExponent":0},
        {"code":"JPY","symbol":"¥","offset":1,"displayExponent":0,"weight":1}
    ]});
    let get = |k| Currency::lookup(Some(k), Some(&data));
    assert_eq!(
        get("GTQ").amount_us(1234, 100).format_en().unwrap(),
        "local12.34"
    );
    assert_eq!(get("CAD").source, Source::Table);
    assert_eq!(get("JPY").source, Source::Unset);
    assert_eq!(Currency::lookup(None, None).scale, 1);
    assert_eq!(Currency::lookup(Some("XXX"), None).source, Source::BuiltIn);
}

#[test]
fn profile_scale_is_independent_of_message_divisor() {
    for (code, scale, expected) in [
        ("CLP", 0, "CLP\u{a0}12"),
        ("JOD", 3, "JOD\u{a0}12.345"),
        ("GTQ", 2, "Q12.35"),
        ("MXN", 2, "$12.35\u{a0}MXN"),
        ("INR", 2, "₹12.35"),
        ("IDR", 2, "IDR\u{a0}12.35"),
    ] {
        let p = Currency::lookup(Some(code), None);
        assert_eq!(p.scale, scale);
        assert_eq!(p.amount_us(12345, 1000).format_en().unwrap(), expected);
    }
}

#[test]
fn country_path_uses_only_first_currency_and_country_overrides() {
    for (country, code) in [
        ("pa", "USD"),
        ("Sl", "SLE"),
        ("MX", "MXN"),
        ("LS", "ZAR"),
        ("PS", "ILS"),
        ("HT", "XXX"),
        ("BR", "XXX"),
        ("ZZ", "XXX"),
    ] {
        assert_eq!(Currency::for_country(country).unwrap().code, code);
    }
    assert_eq!(Currency::for_country("MX").unwrap().symbol, "Mex$");
    assert_eq!(Currency::lookup(Some("MXN"), None).symbol, "$");
    assert!(Currency::for_country("us").is_none());
    assert!(Currency::for_country("USA").is_none());
}

#[test]
fn calling_code_uses_shared_defaults_and_conditional_hint() {
    for (code, hint, expected) in [
        ("1", "CA", "CA"),
        ("1", "GU", "US"),
        ("1", "GB", "US"),
        ("1", "ZZ", "US"),
        ("01", "CA", "US"),
        ("44", "CA", "GB"),
        ("599", "XX", "CW"),
        ("7", "XX", "RU"),
        ("358", "XX", "FI"),
        ("262", "XX", "RE"),
        ("590", "XX", "GP"),
    ] {
        assert_eq!(Currency::calling_country(code, Some(hint)), Some(expected));
    }
    assert_eq!(Currency::calling_country("1", Some("ca")), None);
    assert_eq!(Currency::calling_country("1", None), Some("US"));
    assert_eq!(Currency::calling_country("unknown", None), None);
}
