//! Android 2.26.43.72 saved call data usage in default English.
use super::CallHistoryRow;

impl CallHistoryRow {
    /// CallLogActivityViewModel.A05 014e..016c and 02a0..02bc.
    /// Uses only a positive local DxN.A0B for results 5, 8 and 100.
    pub fn data_usage_en(&self) -> Option<String> {
        let bytes = self.local.as_ref()?.bytes_transferred;
        (matches!(self.result, 5 | 8 | 100) && bytes > 0).then(|| format_usage(bytes))
    }
}

fn format_usage(bytes: i64) -> String {
    // CPG.A01 0000..002e converts once, then divides by the binary64
    // constant 0x408f400000000000 only while strictly greater than 1000.
    let mut scaled = bytes as f64;
    let mut divisions = 0;
    while scaled > 1000.0 && divisions < 3 {
        scaled /= 1000.0;
        divisions += 1;
    }
    // CPG.A01 00ca..0194 and cldr_strings.pack English quantity templates.
    let (unit, precision) = match divisions {
        0 => {
            scaled /= 1000.0;
            ("kB", 1) // 0x11a, additional division at 0162.
        }
        1 => ("kB", 0), // 0x11a, %1$.0f at 015c.
        2 => ("MB", 1), // 0x11b at 0146.
        _ => ("GB", 1), // 0x116 at 0114.
    };
    // CPG.A07 uses Java Formatter. Round the positive decimal digits half
    // up, avoiding a second floating-point multiply at a rounding boundary.
    let decimal = scaled.to_string();
    let (whole, fraction) = decimal.split_once('.').unwrap_or((&decimal, ""));
    let digit = |i| fraction.as_bytes().get(i).copied().unwrap_or(b'0') - b'0';
    let mut units = whole.parse::<u64>().expect("finite positive call size");
    if precision == 1 {
        units = units * 10 + u64::from(digit(0));
    }
    units += u64::from(digit(precision) >= 5);
    // CPG.A06 joins C4S prefix, formatted number and suffix.
    if precision == 0 {
        format!("{units} {unit}")
    } else {
        format!("{}.{} {unit}", units / 10, units % 10)
    }
}

#[test]
fn volume_switches_only_above_decimal_thresholds() {
    for (bytes, expected) in [
        (1, "0.0 kB"),
        (49, "0.0 kB"),
        (50, "0.1 kB"),
        (250, "0.3 kB"),
        (999, "1.0 kB"),
        (1000, "1.0 kB"),
        (1001, "1 kB"),
        (1499, "1 kB"),
        (1500, "2 kB"),
        (2500, "3 kB"),
        (1_000_000, "1000 kB"),
        (1_000_001, "1.0 MB"),
        (1_050_000, "1.1 MB"),
        (1_000_000_000, "1000.0 MB"),
        (1_000_000_001, "1.0 GB"),
        (1_i64 << 36, "68.7 GB"),
        (i64::MAX, "9223372036.9 GB"),
    ] {
        assert_eq!(format_usage(bytes), expected, "{bytes}");
    }
}

#[test]
fn call_data_usage_requires_positive_local_counter_and_duration_result() {
    use super::{CallHistoryColumns, CallHistoryKey};
    let mut row = CallHistoryColumns::default().project(
        CallHistoryKey {
            call_id: "fixture".into(),
            user: "12345@lid".into(),
            from_me: false,
            transaction_id: 0,
        },
        None,
        &[],
        |_| None,
    );
    for result in [5, 8, 100] {
        row.result = result;
        for bytes in [i64::MIN, -1, 0] {
            row.local.as_mut().unwrap().bytes_transferred = bytes;
            assert_eq!(row.data_usage_en(), None);
        }
        row.local.as_mut().unwrap().bytes_transferred = 1500;
        assert_eq!(row.data_usage_en().as_deref(), Some("2 kB"));
    }
    for result in [0, 2, 4, 6, 7, 9] {
        row.result = result;
        assert_eq!(row.data_usage_en(), None);
    }
    row.result = 5;
    row.local = None;
    assert_eq!(row.data_usage_en(), None);
}
