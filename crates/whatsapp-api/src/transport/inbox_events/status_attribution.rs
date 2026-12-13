//! Android 2.26.43.72 F2g.A05 and M1U.A00. See docs/protocol/status-attribution.md.
use crate::model::status_notification::{
    StatusAttribution, StatusCredit, StatusOrigin, StatusSource,
};
use prost::Message;
use prost::encoding::{DecodeContext, WireType, decode_key, decode_varint, skip_field};

// DiB.dynamicMethod. Read list entries separately to limit allocations.
#[derive(Message)]
struct Header {
    #[prost(int32, optional, tag = "57")]
    origin: Option<i32>,
    #[prost(int32, optional, tag = "64")]
    source: Option<i32>,
    #[prost(bool, optional, tag = "66")]
    group: Option<bool>,
}
// LDY.dynamicMethod. The outer actionUrl is unused by M1U.A00.
#[derive(Message)]
struct Entry {
    #[prost(int32, tag = "1")]
    kind: i32,
    #[prost(oneof = "Data", tags = "3,4,5,6,7,8")]
    data: Option<Data>,
}
#[derive(prost::Oneof)]
enum Data {
    #[prost(message, tag = "3")]
    Reshare(Reshare),
    #[prost(message, tag = "4")]
    ExternalShare(ExternalShare),
    #[prost(message, tag = "5")]
    Music(Music),
    #[prost(message, tag = "6")]
    GroupStatus(GroupStatus),
    #[prost(message, tag = "7")]
    Rl(Rl),
    #[prost(message, tag = "8")]
    AiCreated(AiCreated),
}
// LDN.dynamicMethod and LfO.A00
#[derive(Message)]
struct Reshare {
    #[prost(int32, tag = "1")]
    source: i32,
    #[prost(message, optional, tag = "2")]
    metadata: Option<Metadata>,
}
// LDX.dynamicMethod
#[derive(Message)]
struct Metadata {
    #[prost(int32, tag = "1")]
    duration: i32,
    #[prost(string, tag = "2")]
    channel_jid: String,
    #[prost(int32, tag = "3")]
    channel_message_id: i32,
    #[prost(bool, tag = "4")]
    multiple: bool,
}
// LDW.dynamicMethod
#[derive(Message)]
struct ExternalShare {
    #[prost(string, tag = "1")]
    action_url: String,
    #[prost(int32, tag = "2")]
    source: i32,
    #[prost(int32, tag = "3")]
    duration: i32,
    #[prost(string, tag = "4")]
    fallback_url: String,
}
// LDf.dynamicMethod
#[derive(Message)]
struct Music {
    #[prost(string, tag = "1")]
    author_name: String,
    #[prost(string, tag = "2")]
    song_id: String,
    #[prost(string, tag = "3")]
    title: String,
    #[prost(string, tag = "4")]
    author: String,
    #[prost(string, tag = "5")]
    artist_attribution: String,
    #[prost(bool, tag = "6")]
    explicit: bool,
}
// LDI.dynamicMethod
#[derive(Message)]
struct GroupStatus {
    #[prost(string, tag = "1")]
    author_jid: String,
}
// LDJ.dynamicMethod
#[derive(Message)]
struct Rl {
    #[prost(int32, tag = "1")]
    source: i32,
}
// LDH.dynamicMethod
#[derive(Message)]
struct AiCreated {
    #[prost(int32, tag = "1")]
    source: i32,
}

// LU6.forNumber maps wire 12 to ordinal 11. M1U.A00 skips ordinal
// 4 and unknowns, and substitutes the default instance on case mismatch.
fn credit(bytes: &[u8]) -> Option<StatusCredit> {
    let Entry { kind, data } = Entry::decode(bytes).ok()?;
    Some(match kind {
        1 => {
            let r = if let Some(Data::Reshare(r)) = data {
                r
            } else {
                Reshare::default()
            };
            let m = r.metadata.unwrap_or_default();
            StatusCredit::Reshare {
                source: r.source,
                duration: m.duration,
                channel_jid: m.channel_jid,
                channel_message_id: m.channel_message_id,
                multiple: m.multiple,
            }
        }
        2 => {
            let ExternalShare {
                action_url,
                source,
                duration,
                fallback_url,
            } = if let Some(Data::ExternalShare(d)) = data {
                d
            } else {
                ExternalShare::default()
            };
            StatusCredit::ExternalShare {
                action_url,
                source,
                duration,
                fallback_url,
            }
        }
        3 => {
            let Music {
                author_name,
                song_id,
                title,
                author,
                artist_attribution,
                explicit,
            } = if let Some(Data::Music(d)) = data {
                d
            } else {
                Music::default()
            };
            StatusCredit::Music {
                author_name,
                song_id,
                title,
                author,
                artist_attribution,
                explicit,
            }
        }
        5 => {
            let GroupStatus { author_jid } = if let Some(Data::GroupStatus(d)) = data {
                d
            } else {
                GroupStatus::default()
            };
            StatusCredit::GroupStatus { author_jid }
        }
        6 => {
            let Rl { source } = if let Some(Data::Rl(d)) = data {
                d
            } else {
                Rl::default()
            };
            StatusCredit::Rl { source }
        }
        7 => {
            let AiCreated { source } = if let Some(Data::AiCreated(d)) = data {
                d
            } else {
                AiCreated::default()
            };
            StatusCredit::AiCreated { source }
        }
        8 => StatusCredit::Layouts,
        9 => StatusCredit::NewsletterStatus,
        10 => StatusCredit::CloseSharing,
        12 => StatusCredit::UsernameStatus,
        _ => return None,
    })
}

// DiB.65. M1U.A00 000a..007a limits input positions before filtering
// when the receive gate is enabled. Use that bounded branch locally.
fn credits(mut raw: &[u8]) -> Option<Vec<StatusCredit>> {
    let mut out = Vec::new();
    let mut seen = 0;
    while !raw.is_empty() && seen < 16 {
        let (tag, wire) = decode_key(&mut raw).ok()?;
        if tag != 65 || wire != WireType::LengthDelimited {
            skip_field(wire, tag, &mut raw, DecodeContext::default()).ok()?;
            continue;
        }
        let len = usize::try_from(decode_varint(&mut raw).ok()?).ok()?;
        let (item, rest) = raw.split_at_checked(len)?;
        raw = rest;
        seen += 1;
        if let Some(v) = credit(item) {
            out.push(v)
        }
    }
    Some(out)
}
pub(super) fn decode(raw: &[u8]) -> Option<Box<StatusAttribution>> {
    let h = Header::decode(raw).unwrap_or_default();
    let credits = credits(raw).unwrap_or_default();
    if credits.is_empty() && h.origin.is_none() && h.source.is_none() && h.group.is_none() {
        return None;
    }
    Some(Box::new(StatusAttribution {
        credits,
        group: h.group,
        // EBc.forNumber and EBn.forNumber -> DBi.A0C with F2g.A05 fallbacks.
        source: h.source.map(|n| match n {
            1 => StatusSource::Video,
            2 => StatusSource::Gif,
            3 => StatusSource::Audio,
            4 => StatusSource::Text,
            5 => StatusSource::StandaloneMusic,
            _ => StatusSource::Image,
        }),
        origin: h.origin.map(|n| match n {
            1 => StatusOrigin::ResharedFromMention,
            2 => StatusOrigin::ResharedFromPost,
            3 => StatusOrigin::ResharedManyTimes,
            4 => StatusOrigin::ForwardedFromStatus,
            _ => StatusOrigin::None,
        }),
    }))
}

#[cfg(test)]
mod tests {
    use super::super::{
        SyncEvent, event,
        tests::{group_node, node},
    };
    use super::*;
    fn nested(tag: u32, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        prost::encoding::bytes::encode(tag, &data.to_vec(), &mut out);
        out
    }
    #[test]
    fn status_credits_all_cases_replay_in_order() {
        let mut ctx = b"\xc8\x03\x04\x80\x04\x05\x90\x04\x00".to_vec();
        for (kind, case, bytes) in [
            (
                1,
                3,
                b"\x08\x02\x12\x0a\x08\x03\x12\x02ab\x18\x04\x20\x01".as_slice(),
            ),
            (2, 4, b"\x0a\x01U\x10\x02\x18\x03\x22\x01F"),
            (
                3,
                5,
                b"\x0a\x01A\x12\x01S\x1a\x01T\x22\x01B\x2a\x01C\x30\x01",
            ),
            (5, 6, b"\x0a\x05x@lid"),
            (6, 7, b"\x08\x01"),
            (7, 8, b"\x08\x02"),
        ] {
            ctx.extend(nested(65, &[&[8, kind][..], &nested(case, bytes)].concat()));
        }
        for kind in [0, 4, 8, 9, 10, 11, 12, 99] {
            ctx.extend(nested(65, &[8, kind]))
        }
        let raw = nested(6, &[b"\x0a\x01X".as_slice(), &nested(17, &ctx)].concat());
        let status = group_node().attr("from", "status@broadcast");
        let SyncEvent::NewMessage(m) = event(b"fixture", &status, &raw) else {
            panic!()
        };
        let json = serde_json::to_vec(&m).unwrap();
        assert_eq!(
            serde_json::from_slice::<crate::model::message::Message>(&json).unwrap(),
            m
        );
        let a = m.status_context.unwrap().attribution.unwrap();
        assert_eq!(a.group, Some(false));
        assert_eq!(a.origin, Some(StatusOrigin::ForwardedFromStatus));
        assert_eq!(a.source, Some(StatusSource::StandaloneMusic));
        assert_eq!(format!("{a:?}"), "StatusAttribution([redacted])");
        use StatusCredit::*;
        assert_eq!(
            a.credits,
            vec![
                Reshare {
                    source: 2,
                    duration: 3,
                    channel_jid: "ab".into(),
                    channel_message_id: 4,
                    multiple: true
                },
                ExternalShare {
                    source: 2,
                    action_url: "U".into(),
                    duration: 3,
                    fallback_url: "F".into()
                },
                Music {
                    author_name: "A".into(),
                    song_id: "S".into(),
                    title: "T".into(),
                    author: "B".into(),
                    artist_attribution: "C".into(),
                    explicit: true
                },
                GroupStatus {
                    author_jid: "x@lid".into()
                },
                Rl { source: 1 },
                AiCreated { source: 2 },
                Layouts,
                NewsletterStatus,
                CloseSharing,
                UsernameStatus
            ]
        );
        let SyncEvent::NewMessage(m) = event(b"fixture", &node(), &raw) else {
            panic!()
        };
        assert!(m.status_context.is_none());
    }
    #[test]
    fn status_credits_bound_before_filter_and_default_case() {
        let mut raw = nested(65, b"\x08").repeat(14);
        raw.extend(nested(65, b"\x08\x05\x2a\x03\x0a\x01S"));
        raw.extend(nested(65, b"\x08\x0c"));
        raw.extend(nested(65, b"\x08\x09"));
        assert_eq!(
            decode(&raw).unwrap().credits,
            vec![
                StatusCredit::GroupStatus {
                    author_jid: String::new()
                },
                StatusCredit::UsernameStatus
            ]
        );
        assert!(decode(&nested(65, b"\x08\x04")).is_none());
        assert_eq!(
            credit(b"\x08\x07\x3a\x02\x08\x01\x42\x02\x08\x03"),
            Some(StatusCredit::AiCreated { source: 3 })
        );
    }
}
