//! APK 2.26.43.72 FOx.CR7 and FPi.CR7. See docs/protocol/calendar.md.
use super::{MessageContent, Node, SharedContext, buttons};
use crate::model::{
    calendar::{CalendarEvent, EventInvitation, EventLocation, InvitationStatus},
    jid::Jid,
};
use prost::Message;
// DiW eventMessage and eventInviteMessage.
#[derive(Message)]
struct Envelope {
    #[prost(message, optional, tag = "75")]
    event: Option<Event>,
    #[prost(message, optional, tag = "122")]
    invite: Option<Invite>,
}
// DhP.dynamicMethod 00bc
#[derive(Message)]
struct Event {
    #[prost(message, optional, tag = "1")]
    context: Option<SharedContext>,
    #[prost(bool, optional, tag = "2")]
    canceled: Option<bool>,
    #[prost(string, optional, tag = "3")]
    name: Option<String>,
    #[prost(string, optional, tag = "4")]
    description: Option<String>,
    #[prost(message, optional, tag = "5")]
    location: Option<Place>,
    #[prost(string, optional, tag = "6")]
    join_link: Option<String>,
    #[prost(int64, optional, tag = "7")]
    start: Option<i64>,
    #[prost(int64, optional, tag = "8")]
    end: Option<i64>,
    #[prost(bool, optional, tag = "9")]
    extra_guests_allowed: Option<bool>,
    #[prost(bool, optional, tag = "10")]
    scheduled_call: Option<bool>,
    #[prost(bool, optional, tag = "11")]
    has_reminder: Option<bool>,
    #[prost(int64, optional, tag = "12")]
    reminder_offset_sec: Option<i64>,
}
// DhX.dynamicMethod 00b8
#[derive(Message)]
struct Invite {
    #[prost(message, optional, tag = "1")]
    context: Option<SharedContext>,
    #[prost(string, optional, tag = "2")]
    id: Option<String>,
    #[prost(string, optional, tag = "3")]
    title: Option<String>,
    #[prost(bytes = "bytes", tag = "4")]
    thumbnail: bytes::Bytes,
    #[prost(int64, optional, tag = "5")]
    start: Option<i64>,
    #[prost(string, optional, tag = "6")]
    caption: Option<String>,
    #[prost(bool, optional, tag = "7")]
    canceled: Option<bool>,
    #[prost(int64, optional, tag = "8")]
    end: Option<i64>,
    #[prost(string, optional, tag = "9")]
    call_link: Option<String>,
    #[prost(string, optional, tag = "10")]
    cover_image_handle: Option<String>,
    #[prost(string, optional, tag = "11")]
    location_name: Option<String>,
    #[prost(int64, optional, tag = "12")]
    last_updated_usec: Option<i64>,
    #[prost(int32, optional, tag = "13")]
    status_code: Option<i32>,
}
// DhQ.dynamicMethod 00be. Preserve coordinate presence.
#[derive(Message)]
struct Place {
    #[prost(double, optional, tag = "1")]
    latitude: Option<f64>,
    #[prost(double, optional, tag = "2")]
    longitude: Option<f64>,
    #[prost(string, optional, tag = "3")]
    name: Option<String>,
    #[prost(string, optional, tag = "4")]
    address: Option<String>,
    #[prost(message, optional, tag = "17")]
    context: Option<SharedContext>,
}

pub(super) fn trimmed(s: String) -> String {
    // 2LC.A0z and 3q5.A0l delegate to Kotlin 0Cf.A0R.
    s.trim_matches(|c: char| {
        (c.is_whitespace() && c != '\u{85}') || ('\u{1c}'..='\u{1f}').contains(&c)
    })
    .to_owned()
}
fn nonempty(s: Option<String>) -> Option<String> {
    s.filter(|v| !v.is_empty())
}

// G0Z.A0U requires route 0x21. Recognize the two traced host forms only.
fn call_route(link: &str) -> bool {
    let Some((scheme, tail)) = link.split_once("://") else {
        return false;
    };
    let host = tail.split(['/', '?', '#']).next().unwrap_or_default();
    (scheme.eq_ignore_ascii_case("https") && host.eq_ignore_ascii_case("call.whatsapp.com"))
        || (scheme.eq_ignore_ascii_case("whatsapp") && host.eq_ignore_ascii_case("call"))
}

pub(super) fn decode(
    key: &[u8],
    node: &Node,
    payload: &[u8],
    fields: &[u32],
    own: &[Jid],
) -> Option<(MessageContent, Option<u32>)> {
    if fields.iter().filter(|&&n| n != 35).count() != 1 {
        return None;
    }
    let envelope = Envelope::decode(payload).ok()?;
    if let Some(e) = envelope.event {
        // FOx.CR7 0054..00ee requires name, cancellation and start presence.
        let name = nonempty(e.name.map(trimmed))?;
        let (location, inner) =
            match e.location {
                None => (None, None),
                Some(p) => {
                    // FOx 01ba..01ec requires matching coordinate presence.
                    let (latitude, longitude) = match (p.latitude, p.longitude) {
                        (None, None) => (None, None),
                        (Some(a), Some(b)) => (Some(a.try_into().ok()?), Some(b.try_into().ok()?)),
                        _ => return None,
                    };
                    let place = (latitude.is_some() || p.name.is_some() || p.address.is_some())
                        .then(|| EventLocation {
                            latitude,
                            longitude,
                            name: p.name.map(trimmed),
                            address: p.address.map(trimmed),
                        });
                    (place, p.context)
                }
            };
        let (quoted, expiry) = buttons::contexts(key, node, own, e.context, inner)?;
        let join_link = e.join_link.map(trimmed);
        if join_link.as_deref().is_some_and(|s| !call_route(s)) {
            return None;
        }
        let event = Box::new(CalendarEvent {
            name,
            canceled: e.canceled?,
            description: e.description.map(trimmed),
            join_link,
            location,
            // TimeUnit.SECONDS.toMillis saturates at the signed long limits.
            start_ms: e.start?.saturating_mul(1000),
            end_ms: e.end.map(|v| v.saturating_mul(1000)),
            extra_guests_allowed: e.extra_guests_allowed,
            scheduled_call: e.scheduled_call,
            has_reminder: e.has_reminder,
            reminder_offset_sec: e.reminder_offset_sec,
        });
        return Some((MessageContent::CalendarEvent { event, quoted }, expiry));
    }
    let i = envelope.invite?;
    let (quoted, expiry) = i.context.unwrap_or_default().resolve(key, node, own)?;
    // EC5.forNumber and FPi.CR7 0080..00d4. Field 7 is a separate legacy claim.
    let status = match i.status_code {
        Some(1) => InvitationStatus::Active,
        Some(2) => InvitationStatus::Canceled,
        Some(3) => InvitationStatus::Suspended,
        Some(4) => InvitationStatus::Deleted,
        Some(5) => InvitationStatus::LeftEvent,
        Some(6) => InvitationStatus::RemovedFromInviteList,
        _ => InvitationStatus::Unknown,
    };
    let event = Box::new(EventInvitation {
        id: nonempty(i.id)?,
        title: nonempty(i.title)?,
        caption: i.caption.unwrap_or_default(),
        status,
        status_code: i.status_code,
        canceled: i.canceled,
        // FPi 00dc..0112 boxes only positive values without conversion.
        start: i.start.filter(|v| *v > 0),
        end: i.end.filter(|v| *v > 0),
        last_updated_usec: i.last_updated_usec.unwrap_or_default(),
        call_link: nonempty(i.call_link),
        cover_image_handle: nonempty(i.cover_image_handle),
        location_name: nonempty(i.location_name),
        thumbnail: i.thumbnail.try_into().ok(),
    });
    Some((MessageContent::EventInvitation { event, quoted }, expiry))
}

#[cfg(test)]
mod tests {
    use super::super::{
        SyncEvent, event,
        tests::{group_node, node},
    };
    use super::*;
    #[test]
    fn calendar_event_links_are_inert_and_match_whole_hosts() {
        for (link, accepted) in [
            ("https://call.whatsapp.com/test", true),
            ("whatsapp://call?x", true),
            ("https://call.whatsapp.com.invalid/", false),
            ("https://call.whatsapp.com@invalid/", false),
            ("", false),
        ] {
            let raw = Envelope {
                event: Some(Event {
                    name: Some("E".into()),
                    canceled: Some(false),
                    start: Some(0),
                    join_link: Some(link.into()),
                    ..Default::default()
                }),
                invite: None,
            }
            .encode_to_vec();
            assert_eq!(
                matches!(event(b"fixture", &node(), &raw), SyncEvent::NewMessage(_)),
                accepted
            );
        }
    }
    #[test]
    fn calendar_event_presence_location_and_units() {
        let raw=b"\xda\x04\x1a\x10\x00\x1a\x03 E \x2a\x05\x1a\x03 L \x38\x02\x40\x03\x48\x00\x50\x01\x58\x01\x60\x3c";
        for n in [node(), group_node()] {
            let SyncEvent::NewMessage(m) = event(b"fixture", &n, raw) else {
                panic!()
            };
            let MessageContent::CalendarEvent { event: e, .. } = m.content else {
                panic!()
            };
            assert_eq!(e.name, "E");
            assert!(!e.canceled);
            assert_eq!((e.start_ms, e.end_ms), (2000, Some(3000)));
            let p = e.location.as_ref().unwrap();
            assert_eq!(p.name.as_deref(), Some("L"));
            assert!(p.latitude.is_none() && p.longitude.is_none());
            assert_eq!(
                (
                    e.extra_guests_allowed,
                    e.scheduled_call,
                    e.has_reminder,
                    e.reminder_offset_sec
                ),
                (Some(false), Some(true), Some(true), Some(60))
            );
            assert_eq!(format!("{e:?}"), "CalendarEvent([redacted])");
        }
    }
    #[test]
    fn calendar_event_saturates_like_java_and_rejects_partial_or_expired_places() {
        for case in 0..6 {
            let p = Place {
                latitude: Some(0.0),
                longitude: (case != 1).then_some(0.0),
                context: (case == 2).then(|| SharedContext {
                    expiration: Some(1),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let e = Event {
                name: Some(if case == 3 { " \t" } else { "E" }.into()),
                start: (case != 4).then_some(i64::MAX),
                end: Some(i64::MIN),
                canceled: (case != 5).then_some(true),
                location: Some(p),
                ..Default::default()
            };
            let raw = Envelope {
                event: Some(e),
                invite: None,
            }
            .encode_to_vec();
            let result = event(b"fixture", &node(), &raw);
            if case == 0 {
                let SyncEvent::NewMessage(m) = result else {
                    panic!()
                };
                let MessageContent::CalendarEvent { event: e, .. } = m.content else {
                    panic!()
                };
                assert!(e.canceled);
                assert_eq!((e.start_ms, e.end_ms), (i64::MAX, Some(i64::MIN)));
                assert!(e.location.unwrap().latitude.is_some());
            } else {
                assert!(matches!(result, SyncEvent::UnsupportedMessage(_)))
            }
        }
    }
    #[test]
    fn calendar_invite_status_independent_of_cancellation() {
        for (code, status) in [
            (0, InvitationStatus::Unknown),
            (1, InvitationStatus::Active),
            (2, InvitationStatus::Canceled),
            (3, InvitationStatus::Suspended),
            (4, InvitationStatus::Deleted),
            (5, InvitationStatus::LeftEvent),
            (6, InvitationStatus::RemovedFromInviteList),
            (99, InvitationStatus::Unknown),
        ] {
            let raw=[&b"\xd2\x07\x19\x12\x01I\x1a\x01T\x22\x03\xff\xd8\xff\x28\x00\x38\x01\x40\x03\x4a\x00\x5a\x00\x60\x07\x68"[..],&[code]].concat();
            let SyncEvent::NewMessage(m) = event(b"fixture", &group_node(), &raw) else {
                panic!()
            };
            let MessageContent::EventInvitation { event: i, .. } = m.content else {
                panic!()
            };
            assert_eq!(i.status, status);
            assert_eq!(i.canceled, Some(true));
            assert_eq!((i.start, i.end, i.last_updated_usec), (None, Some(3), 7));
            assert!(i.thumbnail.is_some() && i.call_link.is_none() && i.location_name.is_none());
            assert_eq!(format!("{i:?}"), "EventInvitation([redacted])");
        }
    }
    #[test]
    fn calendar_invite_requires_id_and_title_and_single_root() {
        for raw in [
            &b"\xd2\x07\x03\x12\x01I"[..],
            b"\xd2\x07\x03\x1a\x01T",
            b"\xd2\x07\x06\x12\x01I\x1a\x01T\xda\x04\x00",
            b"\xd2\x07\x0b\x12\x01I\x1a\x01T\x0a\x03\xc8\x01\x01",
        ] {
            assert!(matches!(
                event(b"fixture", &node(), raw),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
    }
}
