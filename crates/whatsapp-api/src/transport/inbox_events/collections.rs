//! Android 2.26.43.72 group invitation and album readers.
use super::{MessageContent, Node, SharedContext, buttons};
use crate::model::{
    jid::Jid,
    message::{Album, GroupInvitation},
};
use prost::Message;

// DiW.dynamicMethod 05b0, presence bits 22 and 66.
#[derive(Message)]
struct Envelope {
    #[prost(message, optional, tag = "28")]
    invite: Option<Invite>,
    #[prost(message, optional, tag = "83")]
    album: Option<Header>,
}
// Dgf.dynamicMethod 007c and FPj.CR7.
#[derive(Message)]
struct Invite {
    #[prost(string, tag = "1")]
    group: String,
    #[prost(string, tag = "2")]
    code: String,
    #[prost(int64, tag = "3")]
    expiration: i64,
    #[prost(string, tag = "4")]
    name: String,
    #[prost(bytes = "bytes", tag = "5")]
    thumbnail: bytes::Bytes,
    #[prost(string, tag = "6")]
    caption: String,
    #[prost(message, optional, tag = "7")]
    context: Option<SharedContext>,
    #[prost(int32, tag = "8")]
    kind: i32,
}
// DeR.dynamicMethod 005c and FPV.CR7.
#[derive(Message)]
struct Header {
    #[prost(string, optional, tag = "1")]
    caption: Option<String>,
    #[prost(uint32, optional, tag = "2")]
    expected_images: Option<u32>,
    #[prost(uint32, optional, tag = "3")]
    expected_videos: Option<u32>,
    #[prost(message, optional, tag = "17")]
    context: Option<SharedContext>,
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
    if let Some(i) = envelope.invite {
        Jid::parse(&i.group).ok()?.require_group_id().ok()?;
        let (quoted, expiry) = buttons::contexts(key, node, own, i.context, None)?;
        // FPj 0072 calls 1dx.A16. A split surrogate is replaced in UTF-8.
        let name = String::from_utf16_lossy(&i.name.encode_utf16().take(500).collect::<Vec<_>>());
        let invite = Box::new(GroupInvitation {
            group: i.group,
            code: i.code,
            expiration: i.expiration,
            name,
            caption: i.caption,
            // E9j.forNumber falls back to DEFAULT in FPj 00aa.
            parent: i.kind == 1,
            thumbnail: i.thumbnail.try_into().ok(),
        });
        return Some((MessageContent::GroupInvitation { invite, quoted }, expiry));
    }
    let h = envelope.album?;
    let (quoted, expiry) = buttons::contexts(key, node, own, h.context, None)?;
    let album = Box::new(Album {
        caption: h.caption,
        expected_images: h.expected_images,
        expected_videos: h.expected_videos,
    });
    Some((MessageContent::Album { album, quoted }, expiry))
}
#[cfg(test)]
mod tests {
    use super::super::{
        SyncEvent, event,
        tests::{group_node, node},
    };
    use super::*;
    #[test]
    fn album_preserves_absence_and_zero() {
        for n in [node(), group_node()] {
            let SyncEvent::NewMessage(m) = event(b"fixture", &n, b"\x9a\x05\x05\x0a\x01C\x10\x00")
            else {
                panic!()
            };
            let MessageContent::Album { album, .. } = m.content else {
                panic!()
            };
            assert_eq!(
                (
                    album.caption.as_deref(),
                    album.expected_images,
                    album.expected_videos
                ),
                (Some("C"), Some(0), None)
            );
            assert_eq!(format!("{album:?}"), "Album([redacted])");
        }
    }
    #[test]
    fn invite_wire_defaults_and_private_code() {
        let raw = b"\xe2\x01\x10\x0a\x061@g.us\x12\x02XY\x18\x07\x40\x01";
        let SyncEvent::NewMessage(m) = event(b"fixture", &node(), raw) else {
            panic!()
        };
        let MessageContent::GroupInvitation { invite, .. } = m.content else {
            panic!()
        };
        assert!(invite.parent && invite.thumbnail.is_none());
        assert_eq!((invite.code.as_str(), invite.expiration), ("XY", 7));
        assert_eq!(format!("{invite:?}"), "GroupInvitation([redacted])");
    }
    #[test]
    fn invite_validates_target_and_limits_name() {
        let mut e = Envelope {
            invite: Some(Invite {
                group: "123@g.us".into(),
                name: format!("{}😀", "X".repeat(499)),
                kind: 99,
                ..Default::default()
            }),
            album: None,
        };
        let SyncEvent::NewMessage(m) = event(b"fixture", &node(), &e.encode_to_vec()) else {
            panic!()
        };
        let MessageContent::GroupInvitation { invite, .. } = m.content else {
            panic!()
        };
        assert!(!invite.parent);
        assert_eq!(invite.name.encode_utf16().count(), 500);
        e.invite.as_mut().unwrap().group = "1@s.whatsapp.net".into();
        assert!(decode(b"fixture", &node(), &e.encode_to_vec(), &[28], &[]).is_none());
    }

    #[test]
    fn album_expiry_and_conflicting_roots_are_not_projected() {
        let mut e = Envelope {
            invite: None,
            album: Some(Header {
                expected_videos: Some(2),
                context: Some(SharedContext {
                    expiration: Some(1),
                    ..Default::default()
                }),
                ..Default::default()
            }),
        };
        assert!(!matches!(
            event(b"fixture", &node(), &e.encode_to_vec()),
            SyncEvent::NewMessage(_)
        ));
        e.album.as_mut().unwrap().context = None;
        e.invite = Some(Invite {
            group: "123@g.us".into(),
            ..Default::default()
        });
        assert!(!matches!(
            event(b"fixture", &node(), &e.encode_to_vec()),
            SyncEvent::NewMessage(_)
        ));
    }
}
