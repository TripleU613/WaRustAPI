//! Android 2.26.43.72 FPc.CR7 and FPa.CR7. See docs/protocol/channel-invitations.md.
use super::{MessageContent, Node, SharedContext, buttons};
use crate::model::{
    jid::{Jid, Server},
    message::ChannelInvitation,
};
use prost::Message;

// DiW.dynamicMethod. FPa reads only the V2 follower field.
#[derive(Message)]
struct Envelope {
    #[prost(message, optional, tag = "78")]
    admin: Option<Admin>,
    #[prost(message, optional, tag = "113")]
    follower: Option<Follower>,
}
// Dg2.dynamicMethod 0070.
#[derive(Message)]
struct Admin {
    #[prost(string, tag = "1")]
    channel: String,
    #[prost(string, tag = "2")]
    name: String,
    #[prost(bytes = "bytes", tag = "3")]
    thumbnail: bytes::Bytes,
    #[prost(string, optional, tag = "4")]
    caption: Option<String>,
    #[prost(int64, tag = "5")]
    expiration: i64,
    #[prost(message, optional, tag = "6")]
    context: Option<SharedContext>,
}
// DfQ.dynamicMethod 0066.
#[derive(Message)]
struct Follower {
    #[prost(string, tag = "1")]
    channel: String,
    #[prost(string, tag = "2")]
    name: String,
    #[prost(bytes = "bytes", tag = "3")]
    thumbnail: bytes::Bytes,
    #[prost(string, tag = "4")]
    caption: String,
    #[prost(message, optional, tag = "5")]
    context: Option<SharedContext>,
}

pub(super) fn decode(
    key: &[u8],
    node: &Node,
    payload: &[u8],
    fields: &[u32],
    own: &[Jid],
) -> Option<(MessageContent, Option<u32>)> {
    if !matches!(fields, [78 | 113] | [35, 78 | 113] | [78 | 113, 35]) {
        return None;
    }
    let e = Envelope::decode(payload).ok()?;
    // FPc 0064..0092 checks caption presence and uses Java long multiplication.
    // FPa 0058 reads the default empty caption even when absent.
    let (channel, name, caption, admin_expiration_ms, thumbnail, context) = if let Some(a) = e.admin
    {
        (
            a.channel,
            a.name,
            a.caption,
            Some(a.expiration.wrapping_mul(1000)),
            a.thumbnail,
            a.context,
        )
    } else {
        let f = e.follower?;
        (
            f.channel,
            f.name,
            Some(f.caption),
            None,
            f.thumbnail,
            f.context,
        )
    };
    let id = Jid::parse(&channel).ok()?;
    if id.server != Server::Newsletter
        || id.is_ad()
        || id.user.is_empty()
        || !id.user.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let (quoted, expiry) = buttons::contexts(key, node, own, context, None)?;
    let invite = Box::new(ChannelInvitation {
        channel,
        // StringUtils.A0F counts Unicode code points, including supplementary characters.
        name: name.chars().take(100).collect(),
        caption: caption.map(|s| s.chars().take(65536).collect()),
        admin_expiration_ms,
        thumbnail: thumbnail.try_into().ok(),
    });
    Some((MessageContent::ChannelInvitation { invite, quoted }, expiry))
}

#[cfg(test)]
mod tests {
    use super::super::{
        SyncEvent, event,
        tests::{group_node, node},
    };
    use super::*;

    #[test]
    fn channel_invitation_defaults_and_quotes() {
        for n in [node(), group_node()] {
            for (raw, admin) in [
                (&b"\xf2\x04\x0e\x0a\x0c1@newsletter"[..], true),
                (b"\x8a\x07\x0e\x0a\x0c1@newsletter", false),
            ] {
                let SyncEvent::NewMessage(m) = event(b"fixture", &n, raw) else {
                    panic!()
                };
                let MessageContent::ChannelInvitation {
                    invite,
                    quoted: None,
                } = m.content
                else {
                    panic!()
                };
                assert_eq!(invite.caption.as_deref(), (!admin).then_some(""));
                assert_eq!(invite.admin_expiration_ms, admin.then_some(0));
                assert_eq!(format!("{invite:?}"), "ChannelInvitation([redacted])");
            }
        }
        for raw in [
            &b"\xf2\x04\x13\x0a\x0c1@newsletter\x32\x03\x0a\x01Q"[..],
            b"\x8a\x07\x13\x0a\x0c1@newsletter\x2a\x03\x0a\x01Q",
        ] {
            let SyncEvent::NewMessage(m) = event(b"fixture", &node(), raw) else {
                panic!()
            };
            assert!(
                matches!(m.content,MessageContent::ChannelInvitation{quoted:Some(q),..} if q.key.id.as_str()=="Q")
            );
        }
    }

    #[test]
    fn channel_invitation_limits_and_expiration() {
        for (thumb, valid) in [(b"\xff\xd8\xff".as_slice(), true), (b"bad", false)] {
            let raw = Envelope {
                admin: Some(Admin {
                    channel: "12@newsletter".into(),
                    name: "😀".repeat(101),
                    caption: Some("🙂".repeat(65537)),
                    expiration: i64::MAX,
                    thumbnail: bytes::Bytes::from_static(thumb),
                    context: None,
                }),
                follower: None,
            }
            .encode_to_vec();
            let Some((MessageContent::ChannelInvitation { invite, .. }, None)) =
                decode(b"fixture", &node(), &raw, &[78], &[])
            else {
                panic!()
            };
            assert_eq!(invite.name, "😀".repeat(100));
            assert_eq!(invite.caption.as_deref().unwrap().chars().count(), 65536);
            assert_eq!(invite.admin_expiration_ms, Some(-1000));
            assert_eq!(invite.thumbnail.is_some(), valid);
            assert_eq!(
                *invite,
                serde_json::from_slice::<ChannelInvitation>(&serde_json::to_vec(&invite).unwrap())
                    .unwrap()
            );
        }
    }

    #[test]
    fn channel_invitation_rejects_wrong_targets_and_mixed_roots() {
        for raw in [
            &b"\xf2\x04\x00"[..],
            b"\x8a\x07\x07\x0a\x051@lid",
            b"\xf2\x04\x10\x0a\x0e1:2@newsletter",
            b"\xf2\x04\x0e\x0a\x0c1@newsletter\x8a\x07\x00",
            b"\x8a\x07\x0e\x0a\x0c1@newsletter\x8a\x07\x00",
            b"\xe2\x06\x0e\x0a\x0c1@newsletter",
            b"\x8a\x07\x13\x0a\x0c1@newsletter\x2a\x03\xc8\x01\x01",
        ] {
            assert!(matches!(
                event(b"fixture", &node(), raw),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
    }
}
