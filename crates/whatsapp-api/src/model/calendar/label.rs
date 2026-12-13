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
    resource_id: &'static str,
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
        // LX/CMU.A01 takes 0x3fc units plus ellipsis above 0x400.
        // A02 prepends the calendar and space only after this cut.
        let mut units: Vec<_> = titlecase(&text).encode_utf16().take(1025).collect();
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
