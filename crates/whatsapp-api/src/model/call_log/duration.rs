//! Android 2.26.43.72 call duration text from the English CLDR pack.
use super::CallDuration;

/// The three distinct English resource combinations in cldr_strings.pack.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct CallDurationLabels {
    /// Base English and regions without a duration override.
    pub en: String,
    /// Australian English overrides both minutes and seconds.
    pub en_au: String,
    /// Canadian English overrides minutes only.
    pub en_ca: String,
}

impl CallDuration {
    /// Resolve an English language tag. Unknown regions inherit base English.
    /// Unsupported languages and malformed tags return None.
    pub fn english_label(&self, tag: &str) -> Option<String> {
        // CallLogActivityViewModel.A03 selects quantity keys 0x11d and
        // 0x123. Only these two English rows replace either suffix.
        match tag {
            "en-AU" => Some(self.render("min.", "s.")),
            "en-CA" => Some(self.render("min", "s")),
            "en" => Some(self.render("m", "s")),
            _ if matches!(tag.as_bytes(), [b'e', b'n', b'-', b'A'..=b'Z', b'A'..=b'Z']) => {
                Some(self.render("m", "s"))
            }
            _ => None,
        }
    }

    /// All English alternatives for the matched call inspection.
    pub fn english_labels(&self) -> CallDurationLabels {
        CallDurationLabels {
            en: self.render("m", "s"),
            en_au: self.render("min.", "s."),
            en_ca: self.render("min", "s"),
        }
    }

    fn render(&self, minute: &str, second: &str) -> String {
        // A05 0340..03a4 uses 0xEF ("%1$s %2$s") to join minutes and
        // seconds first. Hours use 0x118 and retain both lower units.
        let seconds = self.seconds;
        match (self.hours, self.minutes) {
            (Some(h), m) => format!("{h}h {}{minute} {seconds}{second}", m.unwrap_or(0)),
            (None, Some(m)) => format!("{m}{minute} {seconds}{second}"),
            (None, None) => format!("{seconds}{second}"),
        }
    }
}

#[test]
fn english_duration_preserves_lower_units_and_regional_suffixes() {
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
    row.result = 5;
    for (total, en, au, ca) in [
        (0, "0s", "0s.", "0s"),
        (59, "59s", "59s.", "59s"),
        (60, "1m 0s", "1min. 0s.", "1min 0s"),
        (3600, "1h 0m 0s", "1h 0min. 0s.", "1h 0min 0s"),
        (90062, "25h 1m 2s", "25h 1min. 2s.", "25h 1min 2s"),
    ] {
        row.local.as_mut().unwrap().duration = total;
        let duration = row.display_duration().unwrap();
        let labels = duration.english_labels();
        assert_eq!((&*labels.en, &*labels.en_au, &*labels.en_ca), (en, au, ca));
        for (tag, expected) in [
            ("en", en),
            ("en-US", en),
            ("en-GB", en),
            ("en-AU", au),
            ("en-CA", ca),
            ("en-ZZ", en),
        ] {
            assert_eq!(duration.english_label(tag).as_deref(), Some(expected));
        }
        for tag in ["fr", "en-ca", "en-UK ", "en-1", "en-Latn-US"] {
            assert!(duration.english_label(tag).is_none());
        }
    }
}
