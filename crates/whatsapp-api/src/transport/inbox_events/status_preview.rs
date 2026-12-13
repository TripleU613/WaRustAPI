//! Android 2.26.43.72 FWj.CR9. See docs/protocol/status-previews.md.
use crate::model::status_notification::{
    PreviewKind, PreviewLayout, StatusInviteGroupType, StatusLink, StatusPreview,
};
use prost::Message;

// DiW.dynamicMethod bit 106 is field 130. DYC.dynamicMethod style is 1.
#[derive(Message)]
struct Envelope {
    #[prost(message, optional, tag = "6")]
    extended: Option<Extended>,
    #[prost(message, optional, tag = "130")]
    metadata: Option<Metadata>,
}
#[derive(Message)]
struct Metadata {
    #[prost(int32, optional, tag = "1")]
    style: Option<i32>,
}
// Di6.dynamicMethod. Skip remote thumbnail paths and key material.
#[derive(Message)]
struct Extended {
    #[prost(string, tag = "2")]
    matched: String,
    #[prost(string, optional, tag = "5")]
    description: Option<String>,
    #[prost(string, optional, tag = "6")]
    title: Option<String>,
    #[prost(int32, optional, tag = "10")]
    kind: Option<i32>,
    #[prost(bytes = "bytes", tag = "16")]
    thumbnail: bytes::Bytes,
    // Di6.dynamicMethod 013e and 01bc. FWj.CR9 0188 tests bit 21
    // for inviteLinkGroupTypeV2, independently of the older field 26.
    #[prost(int32, optional, tag = "29")]
    invite_group_type_v2: Option<i32>,
}

mod matcher;
use matcher::recognized;

fn link(ext: Extended, body: &str) -> Option<StatusLink> {
    if !recognized(&ext.matched) || !body.contains(&ext.matched) {
        return None;
    }
    // FWj.CR9 00f6..0118 calls StringUtils.A0F with 0x10000.
    let bounded = |s: String| s.chars().take(65536).collect();
    Some(StatusLink {
        matched_text: ext.matched,
        title: ext.title.map(bounded),
        description: ext.description.map(bounded),
        // EBp.forNumber uses sparse values. FWj.CR9 falls back to NONE.
        kind: ext.kind.map(|n| match n {
            1 => PreviewKind::Video,
            4 => PreviewKind::Placeholder,
            5 => PreviewKind::Image,
            6 => PreviewKind::PaymentLinks,
            7 => PreviewKind::Profile,
            _ => PreviewKind::None,
        }),
        // EBD.forNumber, FWj.A06 inverse and 2LA.A03 map unknowns to zero.
        invite_group_type: ext.invite_group_type_v2.map(|value| match value {
            1 => StatusInviteGroupType::Parent,
            2 => StatusInviteGroupType::Sub,
            3 => StatusInviteGroupType::DefaultSub,
            _ => StatusInviteGroupType::Default,
        }),
        thumbnail: ext.thumbnail.try_into().ok(),
    })
}
pub(super) fn decode(payload: &[u8], body: &str) -> Option<Box<StatusPreview>> {
    let e = Envelope::decode(payload).ok()?;
    // FWj.CR9 027c..02cc reads layout independently of the URL match.
    let layout = e.metadata.and_then(|m| m.style).map(|n| match n {
        1 => PreviewLayout::Compact,
        2 => PreviewLayout::Full,
        3 => PreviewLayout::Immersive,
        _ => PreviewLayout::Auto,
    });
    let link = link(e.extended?, body);
    (layout.is_some() || link.is_some()).then(|| Box::new(StatusPreview { layout, link }))
}

#[cfg(test)]
mod tests {
    use super::super::{
        SyncEvent, event,
        tests::{group_node, node},
    };
    use super::*;
    use crate::model::message::MessageContent;

    #[test]
    fn status_preview_layout_and_route() {
        let status = group_node().attr("from", "status@broadcast");
        // Literal DiW.6 {text, matchedText, description, title, previewType, jpegThumbnail}, DiW.130 {style}.
        let mut raw=b"\x32\x2c\x0a\x0dhttps://x.com\x12\x0dhttps://x.com\x2a\x01D\x32\x01T\x50\x05\x82\x01\x03\xff\xd8\xff\x92\x08\x02\x08\x03".to_vec();
        for (code, layout) in [
            (0, PreviewLayout::Auto),
            (1, PreviewLayout::Compact),
            (2, PreviewLayout::Full),
            (3, PreviewLayout::Immersive),
            (99, PreviewLayout::Auto),
        ] {
            *raw.last_mut().unwrap() = code;
            let SyncEvent::NewMessage(m) = event(b"fixture", &status, &raw) else {
                panic!()
            };
            let p = m.status_preview.unwrap();
            assert_eq!(p.layout, Some(layout));
            assert_eq!(format!("{p:?}"), "StatusPreview([redacted])");
            let l = p.link.unwrap();
            assert_eq!(l.kind, Some(PreviewKind::Image));
            assert_eq!(l.title.as_deref(), Some("T"));
            assert_eq!(l.description.as_deref(), Some("D"));
            assert!(l.thumbnail.is_some());
        }
        for n in [node(), group_node()] {
            assert!(matches!(
                event(b"fixture", &n, &raw),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
        for extra in [b"\x92\x08\x00".as_slice(), b"\x1a\x00"] {
            assert!(matches!(
                event(b"fixture", &status, &[raw.as_slice(), extra].concat()),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
        raw.truncate(raw.len() - 5);
        let SyncEvent::NewMessage(m) = event(b"fixture", &status, &raw) else {
            panic!()
        };
        assert!(m.status_preview.unwrap().layout.is_none());
        raw[12] = b'y';
        let SyncEvent::NewMessage(m) = event(b"fixture", &status, &raw) else {
            panic!()
        };
        assert!(m.status_preview.is_none());
        assert!(matches!(m.content,MessageContent::Text{body,..} if body=="https://y.com"));
    }

    #[test]
    fn status_preview_first_match_preserves_layout_on_rejection() {
        let prefix = format!("https://x.com/{}", "😀".repeat(2041));
        for (matched, accepted) in [
            (format!("{prefix}/"), true),
            (format!("{prefix}//"), false),
            ("https://x.com?u@a.com,".into(), false),
            ("https://x.com?u@a.com1".into(), true),
        ] {
            let raw = Envelope {
                extended: Some(Extended {
                    matched: matched.clone(),
                    ..Default::default()
                }),
                metadata: Some(Metadata { style: Some(2) }),
            }
            .encode_to_vec();
            let preview = decode(&raw, &format!("before {matched} after")).unwrap();
            assert_eq!(preview.layout, Some(PreviewLayout::Full));
            assert_eq!(
                preview.link.map(|l| l.matched_text),
                accepted.then_some(matched)
            );
            assert!(decode(&raw, "unrelated").unwrap().link.is_none());
        }
    }

    #[test]
    fn status_preview_invite_v2_requires_valid_link_and_preserves_presence() {
        use StatusInviteGroupType as Group;
        let status = group_node().attr("from", "status@broadcast");
        // DiW.6 text, matchedText, legacy field 26=2, then optional field 29.
        let base = b"\x0a\x0dhttps://x.com\x12\x0dhttps://x.com\xd0\x01\x02";
        for (wire, expected) in [
            (None, None),
            (Some(0), Some(Group::Default)),
            (Some(1), Some(Group::Parent)),
            (Some(2), Some(Group::Sub)),
            (Some(3), Some(Group::DefaultSub)),
            (Some(99), Some(Group::Default)),
        ] {
            let mut extended = base.to_vec();
            if let Some(value) = wire {
                extended.extend_from_slice(&[0xe8, 0x01, value]);
            }
            let mut raw = vec![0x32, extended.len() as u8];
            raw.extend(extended);
            raw.extend_from_slice(b"\x92\x08\x02\x08\x01");
            let SyncEvent::NewMessage(message) = event(b"fixture", &status, &raw) else {
                panic!()
            };
            let preview = message.status_preview.unwrap();
            let link = preview.link.unwrap();
            assert_eq!(link.invite_group_type, expected);
            assert_eq!(link.kind, None);
            let json = serde_json::to_value(&link).unwrap();
            assert_eq!(json.get("invite_group_type").is_some(), wire.is_some());
            assert_eq!(serde_json::from_value::<StatusLink>(json).unwrap(), link);
            assert_eq!(format!("{link:?}"), "StatusLink([redacted])");
            raw[12] = b'y';
            let SyncEvent::NewMessage(message) = event(b"fixture", &status, &raw) else {
                panic!()
            };
            let preview = message.status_preview.unwrap();
            assert!(preview.link.is_none());
            assert_eq!(preview.layout, Some(PreviewLayout::Compact));
        }
    }

    #[test]
    fn status_preview_inert_links() {
        for s in [
            "https://example.org/a",
            "HTTP://x.com:80",
            "https://x.org",
            "https://例子.测试",
        ] {
            assert!(recognized(s))
        }
        for s in [
            "",
            "a b.com",
            "x.com\ny.com",
            "ftp://x.com",
            "www.x.com",
            "https://x..com",
            "abc",
        ] {
            assert!(!recognized(s))
        }
        assert!(!recognized(&format!("https://x.com/{}", "😀".repeat(2046))));
        let e = Extended {
            matched: "https://x.com".into(),
            title: Some("😀".repeat(65537)),
            thumbnail: bytes::Bytes::from_static(b"bad"),
            ..Default::default()
        };
        let l = link(e, "see https://x.com").unwrap();
        assert!(l.thumbnail.is_none());
        assert_eq!(l.title.unwrap().chars().count(), 65536);
    }
}
