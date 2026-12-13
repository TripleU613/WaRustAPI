//! Android APK 2.26.43.72 Cf5.CR7 -> Eem.A01. See docs/protocol/location.md.
use super::{MessageContent, Node, SharedContext};
use crate::model::{jid::Jid, message::LocationPin};
use prost::Message;

#[derive(Message)]
struct Envelope {
    // DiW.dynamicMethod locationMessage. Live updates have their own root.
    #[prost(message, optional, tag = "5")]
    pin: Option<Pin>,
}

// DhQ.dynamicMethod descriptor at 00be. Eem.A01 reads the double defaults.
#[derive(Message)]
struct Pin {
    #[prost(double, tag = "1")]
    latitude: f64,
    #[prost(double, tag = "2")]
    longitude: f64,
    #[prost(string, optional, tag = "3")]
    name: Option<String>,
    #[prost(string, optional, tag = "4")]
    address: Option<String>,
    #[prost(string, optional, tag = "5")]
    url: Option<String>,
    #[prost(bool, tag = "6")]
    live: bool,
    #[prost(bytes = "bytes", tag = "16")]
    thumbnail: bytes::Bytes,
    #[prost(message, optional, tag = "17")]
    context: Option<SharedContext>,
}

// StringUtils.A0F counts Unicode code points, including supplementary ones.
fn label(mut value: Option<String>, limit: usize) -> Option<String> {
    if let Some(s) = value.as_mut()
        && let Some((end, _)) = s.char_indices().nth(limit)
    {
        s.truncate(end);
    }
    value
}

pub(super) fn decode(
    key: &[u8],
    node: &Node,
    payload: &[u8],
    fields: &[u32],
    own: &[Jid],
) -> Option<(MessageContent, Option<u32>)> {
    if fields.iter().any(|n| !matches!(n, 5 | 35))
        || fields.iter().filter(|n| **n == 5).count() != 1
    {
        return None;
    }
    let p = Envelope::decode(payload).ok()?.pin?;
    if p.live {
        return None;
    }
    // Always select the checked Eem.A01 branch (property 0x96c5).
    let pin = LocationPin {
        latitude: p.latitude.try_into().ok()?,
        longitude: p.longitude.try_into().ok()?,
        name: label(p.name, 256),
        address: label(p.address, 1024),
        url: label(p.url, 8192),
        // Eem.A01 0112..0146 drops failed previews without losing the pin.
        thumbnail: p.thumbnail.try_into().ok(),
    };
    let (quoted, expiration) = p.context.unwrap_or_default().resolve(key, node, own)?;
    Some((MessageContent::Location { pin, quoted }, expiration))
}

#[cfg(test)]
mod tests {
    use super::super::{
        SyncEvent, event,
        tests::{group_node, node},
    };
    use super::*;
    fn wire(lat: f64, lon: f64) -> Vec<u8> {
        let mut bytes = vec![0x2a, 18, 9];
        bytes.extend(lat.to_le_bytes());
        bytes.push(17);
        bytes.extend(lon.to_le_bytes());
        bytes
    }

    #[test]
    fn location_pin_uses_inclusive_limits_and_preserves_precision() {
        for (lat, lon) in [(90., -180.), (-90., 180.), (12.3456789012345, -0.125)] {
            let SyncEvent::NewMessage(m) = event(b"fixture", &node(), &wire(lat, lon)) else {
                panic!()
            };
            let value = serde_json::to_string(&m.content).unwrap();
            let restored: MessageContent = serde_json::from_str(&value).unwrap();
            assert_eq!(restored, m.content);
            let MessageContent::Location { pin, .. } = restored else {
                panic!()
            };
            assert_eq!(pin.latitude.value(), lat);
            assert_eq!(pin.longitude.value(), lon);
            assert_eq!(format!("{pin:?}"), "LocationPin([redacted])");
        }
        assert!(serde_json::from_str::<crate::model::message::Degrees<90>>("91").is_err());
    }

    #[test]
    fn location_pin_rejects_live_mixed_expired_and_invalid_angles() {
        for bytes in [
            wire(f64::NAN, 0.),
            wire(0., f64::INFINITY),
            wire(-90.0001, 0.),
            wire(0., 180.001),
            vec![0x2a, 2, 0x30, 1],
            vec![0x92, 1, 0],
            vec![0x2a, 0, 0x2a, 0],
            vec![0x2a, 0, 0x0a, 1, 65],
            vec![0x2a, 6, 0x8a, 1, 3, 0xc8, 1, 1],
            vec![0x2a, 1, 9],
        ] {
            assert!(matches!(
                event(b"fixture", &node(), &bytes),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
    }

    #[test]
    fn optional_preview_uses_android_signature_branch() {
        for (data, accepted) in [
            (&b"\xff\xd8\xff"[..], true),
            (b"\x89PNG\r\n\x1a\nextra", true),
            (b"", false),
            (b"\xff\xd8", false),
            (b"\x89PNG\r\n\x1a\x00", false),
            (b"RIFF1234WEBP", false),
        ] {
            let mut raw = vec![0x2a, 3 + data.len() as u8, 0x82, 1, data.len() as u8];
            raw.extend(data);
            let SyncEvent::NewMessage(m) = event(b"fixture", &node(), &raw) else {
                panic!()
            };
            let MessageContent::Location { pin, .. } = m.content else {
                panic!()
            };
            assert_eq!(
                pin.thumbnail.as_ref().map(|t| t.as_bytes()),
                accepted.then_some(data)
            );
            if let Some(t) = &pin.thumbnail {
                assert_eq!(format!("{t:?}"), "LocationThumbnail([redacted])");
            }
            let json = serde_json::to_value(&pin).unwrap();
            assert_eq!(json.get("thumbnail").is_some(), accepted);
            assert_eq!(serde_json::from_value::<LocationPin>(json).unwrap(), pin);
        }
    }

    #[test]
    fn location_pin_group_quote_and_unicode_limits() {
        let payload = Envelope {
            pin: Some(Pin {
                name: Some("🌍".repeat(257)),
                address: Some("a".repeat(1025)),
                url: Some("u".repeat(8193)),
                context: Some(SharedContext {
                    stanza: Some("quoted".into()),
                    ..Default::default()
                }),
                ..Default::default()
            }),
        }
        .encode_to_vec();
        let SyncEvent::NewMessage(m) = event(b"fixture", &group_node(), &payload) else {
            panic!()
        };
        let MessageContent::Location {
            pin,
            quoted: Some(q),
        } = m.content
        else {
            panic!()
        };
        assert_eq!(q.key.id.as_str(), "quoted");
        assert_eq!(q.key.chat, m.key.chat);
        assert_eq!(pin.latitude.value(), 0.);
        assert_eq!(pin.longitude.value(), 0.);
        assert_eq!(pin.name.unwrap(), "🌍".repeat(256));
        assert_eq!(pin.address.unwrap().len(), 1024);
        assert_eq!(pin.url.unwrap().len(), 8192);
    }
}
