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
            } => {
                let time = clock(*start_ms, *utc_offset_minutes);
                let prefix = select("created an event", "invited you to an event");
                (
                    select("0x7f1219b7", "0x7f1219b8"),
                    format!("{prefix}: {name} on {date_label} at {time}"),
                )
            }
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
