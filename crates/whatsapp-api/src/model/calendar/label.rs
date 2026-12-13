//! Default English calendar notification resources in Android 2.26.43.72.
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum Body {
    Formatted(String),
    Event(EventText),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EventText {
    event_name: String,
    utc_offset_minutes: i32,
}

#[derive(Debug, Serialize)]
pub(super) struct Label {
    resource_id: Option<&'static str>,
    shortened: bool,
    split_surrogate: bool,
}

// LX/1ac.A00 formats the event start with SimpleDateFormat("h:mma").
fn clock(start_ms: i64, offset: i32) -> String {
    let minutes = (start_ms.div_euclid(60_000) + i64::from(offset)).rem_euclid(1440);
    let hour = (minutes / 60 + 11) % 12 + 1;
    let suffix = if minutes < 720 { "AM" } else { "PM" };
    format!("{hour}:{:02}{suffix}", minutes % 60)
}

// LX/1ac.A00 titlecases the first Java char. Supplementary initials
// start with a high surrogate, which Java leaves unchanged.
fn titlecase(s: &str) -> String {
    let Some(first) = s.chars().next() else {
        return String::new();
    };
    if first.len_utf16() > 1 {
        return s.to_owned();
    }
    let mut upper = first.to_uppercase().to_string();
    if let Some((cut, _)) = upper.char_indices().nth(1)
        && first != 'ŉ'
    {
        let rest = upper.split_off(cut);
        upper.push_str(&rest.to_lowercase());
    }
    match first {
        'Ǆ'..='ǆ' => upper = "ǅ".into(),
        'Ǉ'..='ǉ' => upper = "ǈ".into(),
        'Ǌ'..='ǌ' => upper = "ǋ".into(),
        'Ǳ'..='ǳ' => upper = "ǲ".into(),
        _ => {}
    }
    upper.push_str(&s[first.len_utf8()..]);
    upper
}

impl EventText {
    pub(super) fn render(&self, reminder: Option<(i64, i64)>) -> (Vec<u16>, Label) {
        // LX/02X.A15 = 7 (start), A1R = 9 (reminder). LX/1ac.A00
        // selects the tomorrow resource only for one day in seconds.
        let (resource_id, text) = match reminder {
            None => ("0x7f121ab5", format!("{} has started", self.event_name)),
            Some((start, offset)) => {
                let time = clock(start, self.utc_offset_minutes);
                if offset == 86400 {
                    (
                        "0x7f121a77",
                        format!("{} starts tomorrow at {time}", self.event_name),
                    )
                } else {
                    (
                        "0x7f121a7e",
                        format!("{} starts at {time}", self.event_name),
                    )
                }
            }
        };
        decorate(Some(resource_id), &text)
    }
}

fn decorate(resource_id: Option<&'static str>, text: &str) -> (Vec<u16>, Label) {
    // LX/CMU.A01 takes 0x3fc units plus ellipsis above 0x400.
    // A02 prepends the calendar and space only after this cut.
    let mut units: Vec<_> = titlecase(text).encode_utf16().take(1025).collect();
    let shortened = units.len() > 1024;
    let split_surrogate = shortened && matches!(units[1020], 0xdc00..=0xdfff);
    if shortened {
        units.truncate(1020);
        units.push(0x2026);
    }
    let body = "🗓 ".encode_utf16().chain(units).collect();
    (
        body,
        Label {
            resource_id,
            shortened,
            split_surrogate,
        },
    )
}

/// English date pattern after resolving key 171 against the regional and parent rows.
#[derive(Clone, Copy, Debug)]
pub enum DateLocale {
    /// Day before month.
    English,
    /// Month before day.
    Us,
    /// Two-digit day.
    SouthAfrica,
}

impl<'de> Deserialize<'de> for DateLocale {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let tag = String::deserialize(deserializer)?;
        // LX/0Pj.A00 requests CLDR mode. LX/0GL.A01 loads en before
        // en-XX, then LX/0Pr.<init> overlays the regional keys.
        match tag.as_str() {
            "en-AS" | "en-GU" | "en-MH" | "en-MP" | "en-PR" | "en-UM" | "en-US" | "en-VI" => {
                Ok(Self::Us)
            }
            "en-BW" | "en-BZ" | "en-MT" | "en-ZA" | "en-ZW" => Ok(Self::SouthAfrica),
            "en" => Ok(Self::English),
            _ if matches!(tag.as_bytes(), [b'e', b'n', b'-', b'A'..=b'Z', b'A'..=b'Z']) => {
                Ok(Self::English)
            }
            _ => Err(serde::de::Error::custom(
                "expected en or en plus a two-letter uppercase region",
            )),
        }
    }
}

impl DateLocale {
    fn date(self, start_ms: i64, offset: i32) -> String {
        // LX/0Fe.A04 formats the local date. Divide first to avoid overflowing
        // a Java long when the input is near either endpoint.
        let day = (start_ms.div_euclid(60_000) + i64::from(offset)).div_euclid(1440);
        let (month, day) = month_day(day);
        let name = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ][month - 1];
        // assets/cldr_strings.pack, LX/0Pq.A00 key 0xab at the three locale rows.
        match self {
            Self::English => format!("{day} {name}"),
            Self::Us => format!("{name} {day}"),
            Self::SouthAfrica => format!("{day:02} {name}"),
        }
    }
}

// March-based civil years put the leap day last. Preserve GregorianCalendar's
// default change from Julian 1582-10-04 to Gregorian 1582-10-15.
fn month_day(epoch_day: i64) -> (usize, i64) {
    let march_day = if epoch_day < -141427 {
        let cycle = (epoch_day + 719470).rem_euclid(1461);
        cycle - 365 * (cycle / 365).min(3)
    } else {
        let cycle = (epoch_day + 719468).rem_euclid(146097);
        let year = (cycle - cycle / 1460 + cycle / 36524 - cycle / 146096) / 365;
        cycle - (year * 365 + year / 4 - year / 100)
    };
    let march_month = (5 * march_day + 2) / 153;
    let day = march_day - (153 * march_month + 2) / 5 + 1;
    (((march_month + 2) % 12 + 1) as usize, day)
}

fn creation(
    name: &str,
    is_self: bool,
    date: &str,
    start_ms: i64,
    offset: i32,
) -> (&'static str, String) {
    let time = clock(start_ms, offset);
    let (id, prefix) = if is_self {
        ("0x7f1219b7", "created an event")
    } else {
        ("0x7f1219b8", "invited you to an event")
    };
    (id, format!("{prefix}: {name} on {date} at {time}"))
}

/// Plain event label branches in Android 2.26.43.72 LX/1ac.A00.
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum SummaryAction {
    /// Case 0 with resolved LX/0Fe.A04 date.
    Created {
        /// Android-formatted date in the event time zone.
        date_label: String,
        /// Event timestamp in milliseconds.
        start_ms: i64,
        /// Effective offset at the event start.
        utc_offset_minutes: i32,
    },
    /// Case 0 with the local date derived from APK CLDR patterns.
    CreatedLocal {
        /// English date pattern selection.
        locale: DateLocale,
        /// Event timestamp in milliseconds.
        start_ms: i64,
        /// Offset at the event start including daylight saving.
        utc_offset_minutes: i32,
    },
    /// Case 1.
    Updated,
    /// Case 2.
    Canceled,
    /// Case 3.
    Going,
    /// Case 4.
    GoingWithGuest,
    /// Case 5.
    NotGoing,
    /// Case 6.
    Maybe,
    /// Case 7.
    Started,
    /// Case 8.
    Name,
}
impl std::fmt::Debug for SummaryAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SummaryAction([redacted])")
    }
}
impl SummaryAction {
    fn template(&self, name: &str, is_self: bool) -> (Option<&'static str>, String) {
        // LX/1ac.A00 0172–02b8, default strings from the same APK's resources.arsc.
        let select = |own, other| if is_self { own } else { other };
        let (id, text) = match self {
            Self::Created {
                date_label,
                start_ms,
                utc_offset_minutes,
            } => creation(name, is_self, date_label, *start_ms, *utc_offset_minutes),
            Self::CreatedLocal {
                locale,
                start_ms,
                utc_offset_minutes,
            } => creation(
                name,
                is_self,
                &locale.date(*start_ms, *utc_offset_minutes),
                *start_ms,
                *utc_offset_minutes,
            ),
            Self::Updated => (
                select("0x7f1219d3", "0x7f1219d4"),
                format!("Updated {name}"),
            ),
            Self::Canceled => (
                select("0x7f121993", "0x7f121994"),
                format!("Canceled {name}"),
            ),
            Self::Going => (
                select("0x7f121a9a", "0x7f121a9b"),
                format!("Going to {name}"),
            ),
            Self::GoingWithGuest => (
                select("0x7f121a9d", "0x7f121a9e"),
                format!("Going with guest to {name}"),
            ),
            Self::NotGoing => (
                select("0x7f121aa1", "0x7f121aa2"),
                format!("Not going to {name}"),
            ),
            Self::Maybe => (
                select("0x7f121a9f", "0x7f121aa0"),
                format!("Maybe going to {name}"),
            ),
            Self::Started => ("0x7f121ab5", format!("{name} has started")),
            Self::Name => return (None, name.to_owned()),
        };
        (Some(id), text)
    }
    pub(super) fn evaluate(&self, name: &str, is_self: bool) -> super::CalendarResult {
        let (resource_id, text) = self.template(name, is_self);
        let (units, label) = decorate(resource_id, &text);
        super::CalendarResult::EventSummary {
            resource_id,
            kept_utf16: units.len(),
            shortened: label.shortened,
            split_surrogate: label.split_surrogate,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn english_regions_inherit_missing_keys() {
        for tag in ["en-GB", "en-IN", "en-CA", "en-AU", "en-ZZ"] {
            let locale: DateLocale = serde_json::from_value(serde_json::json!(tag)).unwrap();
            assert_eq!(locale.date(0, 0), "1 Jan");
        }
        for tag in [
            "fr",
            "en-USA",
            "en-us",
            "en-01",
            "en-Å",
            "en-GB\n",
            "en-Latn-US",
        ] {
            assert!(serde_json::from_value::<DateLocale>(serde_json::json!(tag)).is_err());
        }
    }
    #[test]
    fn all_explicit_english_date_rows() {
        for (tags, expected) in [
            ("en en-AE", "1 Jan"),
            ("en-AS en-GU en-MH en-MP en-PR en-UM en-US en-VI", "Jan 1"),
            ("en-BW en-BZ en-MT en-ZA en-ZW", "01 Jan"),
        ] {
            for tag in tags.split_whitespace() {
                let locale: DateLocale = serde_json::from_value(serde_json::json!(tag)).unwrap();
                assert_eq!(locale.date(0, 0), expected, "{tag}");
            }
        }
    }
    #[test]
    fn date_rows_and_local_day_boundaries() {
        assert_eq!(DateLocale::English.date(0, 0), "1 Jan");
        assert_eq!(DateLocale::Us.date(0, -1), "Dec 31");
        assert_eq!(DateLocale::SouthAfrica.date(-1, 1), "01 Jan");
        assert_eq!(DateLocale::Us.date(951782400000, 0), "Feb 29");
        assert_eq!(month_day(-141428), (10, 4));
        assert_eq!(month_day(-141427), (10, 15));
        assert_eq!(month_day(-25508), (3, 1));
        assert_eq!(month_day(47541), (3, 1));
    }
    #[test]
    fn local_clock_and_default_templates() {
        assert_eq!(clock(-1, 0), "11:59PM");
        assert_eq!(clock(0, 0), "12:00AM");
        assert_eq!(clock(0, 720), "12:00PM");
        assert_eq!(clock(0, -210), "8:30PM");
        let event = EventText {
            event_name: "ßeta".into(),
            utc_offset_minutes: 330,
        };
        for (input, expected) in [
            (None, "🗓 Sseta has started"),
            (Some((0, 86400)), "🗓 Sseta starts tomorrow at 5:30AM"),
            (Some((0, 86399)), "🗓 Sseta starts at 5:30AM"),
        ] {
            assert_eq!(
                String::from_utf16(&event.render(input).0).unwrap(),
                expected
            );
        }
    }
}
