//! Android 2.26.43.72 A9C.A02/A00. See docs/protocol/media-annotations.md.
use crate::model::annotation::{Action, Annotation, LinkStyle, Point};
use prost::{
    Message,
    encoding::{DecodeContext, WireType, decode_key, decode_varint, skip_field},
};

// A9C.A02 takes 64 before filtering. A9C.A00 rejects the entire polygon
// when the 65th point exists. Borrow only the bounded prefix.
const LIMIT: usize = 64;
fn repeated(mut raw: &[u8], tag: u32, limit: usize) -> Option<Vec<&[u8]>> {
    let mut values = Vec::new();
    while !raw.is_empty() && values.len() < limit {
        let (n, w) = decode_key(&mut raw).ok()?;
        if n != tag {
            skip_field(w, n, &mut raw, DecodeContext::default()).ok()?;
            continue;
        }
        if w != WireType::LengthDelimited {
            return None;
        }
        let len = usize::try_from(decode_varint(&mut raw).ok()?).ok()?;
        let (item, rest) = raw.split_at_checked(len)?;
        values.push(item);
        raw = rest;
    }
    Some(values)
}
pub(super) fn decode(raw: &[u8], tag: u32) -> Vec<Annotation> {
    repeated(raw, tag, LIMIT)
        .unwrap_or_default()
        .into_iter()
        .filter_map(read)
        .collect()
}

// 99v.dynamicMethod, A9C.A00 0064..00aa. Even deprecated zero is rejected.
#[derive(Message)]
struct Vertex {
    #[prost(int32, optional, tag = "1")]
    old_x: Option<i32>,
    #[prost(int32, optional, tag = "2")]
    old_y: Option<i32>,
    #[prost(double, tag = "3")]
    x: f64,
    #[prost(double, tag = "4")]
    y: f64,
}
// 9AO.dynamicMethod. DiC holds the payload of the embedded content action.
#[derive(Message)]
struct Wire {
    #[prost(oneof = "Choice", tags = "2,3,6,7")]
    action: Option<Choice>,
    #[prost(bool, tag = "4")]
    skip: bool,
    #[prost(message, optional, tag = "5")]
    embedded: Option<Embedded>,
    #[prost(int32, optional, tag = "8")]
    style: Option<i32>,
}
#[derive(prost::Oneof)]
enum Choice {
    #[prost(message, tag = "2")]
    Location(Location),
    #[prost(bytes, tag = "3")]
    Channel(Vec<u8>),
    #[prost(bool, tag = "6")]
    Content(bool),
    #[prost(message, tag = "7")]
    Link(Link),
}
// 99g and 99J.dynamicMethod
#[derive(Message)]
struct Location {
    #[prost(double, tag = "1")]
    latitude: f64,
    #[prost(double, tag = "2")]
    longitude: f64,
    #[prost(string, tag = "3")]
    name: String,
}
#[derive(Message)]
struct Link {
    #[prost(string, tag = "1")]
    title: String,
    #[prost(string, tag = "2")]
    tap_url: String,
}
#[derive(Message)]
struct Embedded {
    #[prost(oneof = "Content", tags = "1,2")]
    content: Option<Content>,
}
#[derive(prost::Oneof)]
enum Content {
    #[prost(message, tag = "1")]
    Reference(Reference),
    #[prost(message, tag = "2")]
    Music(Music),
}
// Dar.dynamicMethod. Never decode the nested message in field 2.
#[derive(Message)]
struct Reference {
    #[prost(string, optional, tag = "1")]
    stanza_id: Option<String>,
}
// 9AJ.dynamicMethod and A5F.A01. Omit artwork and regional data.
#[derive(Message)]
struct Music {
    #[prost(string, tag = "1")]
    media_id: String,
    #[prost(string, tag = "2")]
    song_id: String,
    #[prost(string, tag = "3")]
    author: String,
    #[prost(string, tag = "4")]
    title: String,
    #[prost(string, tag = "8")]
    artist: String,
    #[prost(bool, tag = "10")]
    explicit: bool,
    #[prost(int64, tag = "12")]
    song_start_ms: i64,
    #[prost(int64, tag = "13")]
    content_start_ms: i64,
    #[prost(int64, tag = "14")]
    overlap_ms: i64,
}
fn read(raw: &[u8]) -> Option<Annotation> {
    let vertices = repeated(raw, 1, LIMIT + 1)?;
    if vertices.len() > LIMIT {
        return None;
    }
    let mut points = Vec::with_capacity(vertices.len());
    for bytes in vertices {
        let p = Vertex::decode(bytes).ok()?;
        if p.old_x.is_some() || p.old_y.is_some() {
            return None;
        }
        points.push(Point::try_from([p.x, p.y]).ok()?);
    }
    let w = Wire::decode(raw).ok()?;
    let action = match w.action? {
        Choice::Location(l) => Action::Location {
            latitude: l.latitude.try_into().ok()?,
            longitude: l.longitude.try_into().ok()?,
            name: l.name,
        },
        Choice::Channel(raw) => Action::Channel(super::forwarding::annotation_channel(&raw)?),
        Choice::Link(l) => Action::Link {
            title: l.title,
            tap_url: l.tap_url,
        },
        Choice::Content(_) => match w.embedded?.content? {
            Content::Reference(r) => Action::Reference {
                stanza_id: r.stanza_id,
                style: w.style.map(|n| match n {
                    2 => LinkStyle::Truncated,
                    3 => LinkStyle::FullUrl,
                    _ => LinkStyle::Preview,
                }),
            },
            Content::Music(m) => {
                // AHE.A03 checks A07 and A08, the first two string arguments.
                if m.media_id.is_empty() || m.song_id.is_empty() {
                    return None;
                }
                Action::Music {
                    media_id: m.media_id,
                    song_id: m.song_id,
                    author: m.author,
                    title: m.title,
                    artist: m.artist,
                    explicit: m.explicit,
                    song_start_ms: m.song_start_ms,
                    content_start_ms: m.content_start_ms,
                    overlap_ms: m.overlap_ms,
                }
            }
        },
    };
    Some(Annotation {
        points,
        skip_confirmation: w.skip,
        action,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn nested(tag: u32, b: &[u8]) -> Vec<u8> {
        let mut out = vec![];
        prost::encoding::bytes::encode(tag, &b.to_vec(), &mut out);
        out
    }
    const PLACE: &[u8] = b"\x12\x03\x1a\x01X\x20\x01";
    #[test]
    fn annotation_geometry_and_limits() {
        let mut point = vec![0x19];
        point.extend_from_slice(&(-2.5f64).to_le_bytes());
        point.push(0x21);
        point.extend_from_slice(&0.25f64.to_le_bytes());
        let p = nested(1, &point);
        let raw = [p.repeat(64), PLACE.to_vec()].concat();
        let a = read(&raw).unwrap();
        assert_eq!(a.points.len(), 64);
        assert_eq!(a.points[63].coordinates(), [-2.5, 0.25]);
        assert!(a.skip_confirmation);
        assert!(matches!(&a.action,Action::Location{name,..} if name=="X"));
        assert!(read(&[raw, p].concat()).is_none());
        for bad in [
            b"\x08\x00".to_vec(),
            b"\x10\x01".to_vec(),
            [vec![25], f64::NAN.to_le_bytes().to_vec()].concat(),
            [vec![33], f64::INFINITY.to_le_bytes().to_vec()].concat(),
        ] {
            assert!(read(&[nested(1, &bad), PLACE.to_vec()].concat()).is_none());
        }
        for tag in [25, 30] {
            let items = [nested(tag, b"\x08"), nested(tag, PLACE).repeat(64)].concat();
            assert_eq!(decode(&items, tag).len(), 63);
        }
    }
    #[test]
    fn annotation_actions_private_round_trip() {
        let channel = nested(3, &nested(1, b"123@newsletter"));
        let link = b"\x3a\x06\x0a\x01L\x12\x01U";
        let reference = b"\x30\x00\x2a\x0d\x0a\x0b\x0a\x01R\x12\x06secret\x40\x03";
        let music = b"\x30\x01\x2a\x0c\x12\x0a\x0a\x01M\x12\x01S\x50\x01\x60\x05";
        let values = [PLACE, channel.as_slice(), link, reference, music].map(|b| read(b).unwrap());
        assert!(
            matches!(&values[1].action,Action::Channel(c) if c.jid=="123@newsletter" && c.server_message_id==0 && c.kind.is_some())
        );
        assert!(matches!(&values[2].action,Action::Link{tap_url,..} if tap_url=="U"));
        assert!(matches!(
            &values[3].action,
            Action::Reference {
                style: Some(LinkStyle::FullUrl),
                ..
            }
        ));
        assert!(matches!(
            &values[4].action,
            Action::Music {
                song_start_ms: 5,
                explicit: true,
                ..
            }
        ));
        let json = serde_json::to_string(&values).unwrap();
        assert!(!json.contains("secret"));
        assert_eq!(
            serde_json::from_str::<Vec<Annotation>>(&json).unwrap(),
            values
        );
        assert_eq!(format!("{:?}", values[2]), "Annotation([redacted])");
        assert!(read(b"\x30\x01\x2a\x05\x12\x03\x0a\x01M").is_none());
        assert!(read(&nested(3, &nested(1, b"123@lid"))).is_none());
        assert!(matches!(
            read(&[PLACE, link].concat()).unwrap().action,
            Action::Link { .. }
        ));
    }
}
