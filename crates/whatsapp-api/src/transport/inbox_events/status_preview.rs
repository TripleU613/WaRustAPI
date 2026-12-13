//! Android 2.26.43.72 FWj.CR9. See docs/protocol/status-previews.md.
use crate::model::status_notification::{
    PreviewKind, PreviewLayout, StatusInviteGroupType, StatusLink, StatusPreview,
    StatusPreviewImage,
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

pub(in crate::transport) mod matcher;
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
// Di6 fields 19..25 and DgQ fields 1..7 share the same order.
// Borrow opaque bytes only to check presence. Malformed image fields
// cannot suppress the other image or the separately decoded layout.
fn image(mut raw: &[u8], first: u32) -> Option<StatusPreviewImage> {
    use prost::encoding::{DecodeContext, WireType, decode_key, decode_varint, skip_field};
    let mut present = 0u8;
    let mut values = [None; 3];
    while !raw.is_empty() {
        let (tag, wire) = decode_key(&mut raw).ok()?;
        if !(first..first + 7).contains(&tag) {
            skip_field(wire, tag, &mut raw, DecodeContext::default()).ok()?;
            continue;
        }
        let index = tag - first;
        if present & (1 << index) != 0 {
            return None;
        }
        present |= 1 << index;
        match (index, wire) {
            (0..=3, WireType::LengthDelimited) => {
                let len = usize::try_from(decode_varint(&mut raw).ok()?).ok()?;
                let (bytes, tail) = raw.split_at_checked(len)?;
                if index == 0 && std::str::from_utf8(bytes).ok()?.is_empty() {
                    return None;
                }
                raw = tail;
            }
            (4..=6, WireType::Varint) => {
                values[(index - 4) as usize] = Some(decode_varint(&mut raw).ok()?)
            }
            _ => return None,
        }
    }
    // FWj.CR9 02cc..038a and 0390..045e require path and hash
    // presence. Java long multiplication wraps and getInt keeps low bits.
    (present & 3 == 3).then(|| StatusPreviewImage {
        width: values[2].map(|v| v as i32),
        height: values[1].map(|v| v as i32),
        key_timestamp_ms: values[0].map(|v| (v as i64).wrapping_mul(1000)),
        has_encrypted_hash: present & 4 != 0,
        has_media_key: present & 8 != 0,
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
    // FWj.CR9 attaches 9Lq and 9Lp separately after the link branch.
    let raw = super::context::field(payload, 6)?;
    let remote_thumbnail = image(raw, 19);
    let favicon = super::context::field(raw, 33).and_then(|icon| image(icon, 1));
    (layout.is_some() || link.is_some() || remote_thumbnail.is_some() || favicon.is_some()).then(
        || {
            Box::new(StatusPreview {
                layout,
                link,
                remote_thumbnail,
                favicon,
            })
        },
    )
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
    fn status_preview_images_are_independent_inert_and_private() {
        use prost::encoding::{bytes, uint64};
        let status = group_node().attr("from", "status@broadcast");
        let wrap = |tag, data: &[u8]| {
            let mut buf = Vec::new();
            bytes::encode(tag, &data.to_vec(), &mut buf);
            buf
        };
        let mut text = wrap(1, b"body");
        text.extend(wrap(2, b"https://x.com"));
        let base = text.clone();
        text.extend(wrap(19, b"private-path"));
        text.extend(wrap(20, b"private-hash"));
        text.extend(wrap(21, b""));
        text.extend(wrap(22, b"private-key"));
        uint64::encode(23, &7, &mut text);
        uint64::encode(24, &0, &mut text);
        uint64::encode(25, &u64::from(u32::MAX), &mut text);
        let mut icon = wrap(1, b"icon-path");
        icon.extend(wrap(2, b""));
        uint64::encode(5, &(i64::MAX as u64), &mut icon);
        uint64::encode(6, &20, &mut icon);
        let mut both = text.clone();
        both.extend(wrap(33, &icon));
        let SyncEvent::NewMessage(m) = event(b"fixture", &status, &wrap(6, &both)) else {
            panic!()
        };
        let p = m.status_preview.unwrap();
        assert!(p.link.is_none() && p.layout.is_none());
        let thumb = p.remote_thumbnail.unwrap();
        assert_eq!(
            (thumb.width, thumb.height, thumb.key_timestamp_ms),
            (Some(-1), Some(0), Some(7000))
        );
        assert!(thumb.has_media_key && thumb.has_encrypted_hash);
        let fav = p.favicon.unwrap();
        assert_eq!(
            (fav.width, fav.height, fav.key_timestamp_ms),
            (None, Some(20), Some(-1000))
        );
        assert!(!fav.has_media_key && !fav.has_encrypted_hash);
        let json = serde_json::to_string(&p).unwrap();
        assert!(!json.contains("private") && !json.contains("icon-path"));
        assert_eq!(
            serde_json::from_str::<Box<StatusPreview>>(&json).unwrap(),
            p
        );
        assert_eq!(format!("{fav:?}"), "StatusPreviewImage([redacted])");
        let old = r#"{"layout":"Auto","link":null}"#;
        assert_eq!(
            serde_json::to_string(&serde_json::from_str::<StatusPreview>(old).unwrap()).unwrap(),
            old
        );
        for bad in [
            wrap(19, b"a"),
            wrap(20, b"b"),
            [wrap(19, b""), wrap(20, b"b")].concat(),
            [text.clone(), wrap(20, b"duplicate")].concat(),
        ] {
            let raw = wrap(6, &[base.clone(), bad, wrap(33, &icon)].concat());
            let p = decode(&raw, "body").unwrap();
            assert!(p.remote_thumbnail.is_none() && p.favicon.is_some());
        }
        let raw = wrap(6, &[text, wrap(33, b"\x0a\x08x")].concat());
        let p = decode(&raw, "body").unwrap();
        assert!(p.remote_thumbnail.is_some() && p.favicon.is_none());
        both.extend(wrap(17, b"\xc8\x04\x01"));
        let SyncEvent::NewMessage(m) = event(b"fixture", &status, &wrap(6, &both)) else {
            panic!()
        };
        assert!(matches!(m.content, MessageContent::Spoiler(_)) && m.status_preview.is_none());
    }

    #[test]
    fn status_preview_uploads_round_trip_without_secrets() {
        use super::super::context::field;
        use crate::transport::{
            group_send::{
                StatusPreviewUpload, status_preview_payload, status_preview_with_uploads,
            },
            quotes::{StatusFont, TextStyle},
        };
        let style = TextStyle {
            text_argb: Some(0),
            background_argb: Some(1),
            font: Some(StatusFont::SansSerif),
        };
        let p = StatusPreview {
            layout: Some(PreviewLayout::Compact),
            link: None,
            remote_thumbnail: None,
            favicon: None,
        };
        let large = StatusPreviewUpload {
            direct_path: "/private-thumb",
            sha256: &[65; 32],
            encrypted_sha256: Some(&[66; 32]),
            media_key: Some(&[67; 32]),
            key_timestamp_ms: 1999,
            height: 200,
            width: 301,
        };
        let small = StatusPreviewUpload {
            direct_path: "/private-icon",
            sha256: &[68; 32],
            encrypted_sha256: None,
            media_key: None,
            key_timestamp_ms: 999,
            height: 0,
            width: -1,
        };
        let encode = |a, b| status_preview_with_uploads("X", &style, &p, a, b);
        assert_eq!(
            encode(None, None).unwrap().as_bytes(),
            status_preview_payload("X", &style, &p).unwrap()
        );
        for (a, b) in [
            (Some(&large), None),
            (None, Some(&small)),
            (Some(&large), Some(&small)),
        ] {
            let payload = encode(a, b).unwrap();
            let raw = field(payload.as_bytes(), 6).unwrap();
            assert_eq!(field(raw, 19), a.map(|v| v.direct_path.as_bytes()));
            assert_eq!(field(raw, 20), a.map(|v| v.sha256.as_slice()));
            assert_eq!(field(raw, 21), a.map(|_| [66; 32].as_slice()));
            assert_eq!(field(raw, 22), a.map(|_| [67; 32].as_slice()));
            let icon = field(raw, 33);
            assert_eq!(icon.is_some(), b.is_some());
            if let Some(bytes) = icon {
                assert_eq!(field(bytes, 1), Some(small.direct_path.as_bytes()));
                assert_eq!(field(bytes, 2), Some(small.sha256.as_slice()));
                assert!(bytes.ends_with(&[0x28, 0]));
            }
            let event = decode(payload.as_bytes(), "X").unwrap();
            assert_eq!(event.layout, p.layout);
            assert!(event.link.is_none());
            assert_eq!(
                event.remote_thumbnail,
                a.map(|_| StatusPreviewImage {
                    height: Some(200),
                    width: Some(301),
                    key_timestamp_ms: Some(1000),
                    has_encrypted_hash: true,
                    has_media_key: true
                })
            );
            assert_eq!(
                event.favicon,
                b.map(|_| StatusPreviewImage {
                    height: None,
                    width: None,
                    key_timestamp_ms: Some(0),
                    has_encrypted_hash: false,
                    has_media_key: false
                })
            );
            let visible = format!(
                "{large:?} {payload:?} {}",
                serde_json::to_string(&event).unwrap()
            );
            for marker in ["private-", "AAAA", "BBBB", "CCCC", "DDDD", "67, 67"] {
                assert!(!visible.contains(marker));
            }
            assert!(status_preview_with_uploads("X", &style, &event, a, b).is_err());
        }
        let path = "x".repeat(65536);
        for direct_path in ["", path.as_str()] {
            let bad = StatusPreviewUpload {
                direct_path,
                ..small
            };
            assert!(status_preview_with_uploads("X", &style, &p, None, Some(&bad)).is_err());
        }
    }

    #[test]
    fn status_preview_writer_round_trips_and_omits_auto() {
        use crate::transport::{
            group_send::status_preview_payload,
            quotes::{StatusFont, TextStyle},
        };
        let style = TextStyle {
            text_argb: Some(0),
            background_argb: Some(1),
            font: Some(StatusFont::SansSerif),
        };
        let mut p = StatusPreview {
            layout: Some(PreviewLayout::Auto),
            link: None,
            remote_thumbnail: None,
            favicon: None,
        };
        let plain = status_preview_payload("X", &style, &p).unwrap();
        assert_eq!(
            plain,
            b"\x32\x14\x0a\x01X\x3d\0\0\0\0\x45\x01\0\0\0\x48\0\x50\0\xe8\x01\0"
        );
        assert!(status_preview_payload("X", &TextStyle::default(), &p).is_err());
        let url = "https://x.com/a(b)";
        let body = format!("See ({url}), https://y.org");
        p.link = Some(StatusLink {
            matched_text: url.into(),
            title: Some("T".into()),
            description: Some(String::new()),
            kind: Some(PreviewKind::Profile),
            invite_group_type: Some(StatusInviteGroupType::DefaultSub),
            thumbnail: Some(
                bytes::Bytes::from_static(b"\xff\xd8\xff")
                    .try_into()
                    .unwrap(),
            ),
        });
        let status = group_node().attr("from", "status@broadcast");
        for layout in [
            PreviewLayout::Auto,
            PreviewLayout::Compact,
            PreviewLayout::Full,
            PreviewLayout::Immersive,
        ] {
            p.layout = Some(layout);
            let raw = status_preview_payload(&body, &style, &p).unwrap();
            let SyncEvent::NewMessage(m) = event(b"fixture", &status, &raw) else {
                panic!()
            };
            let preview = m.status_preview.unwrap();
            assert_eq!(
                preview.layout,
                (layout != PreviewLayout::Auto).then_some(layout)
            );
            let link = preview.link.unwrap();
            assert_eq!(link.matched_text, url);
            assert_eq!(link.title.as_deref(), Some("T"));
            assert_eq!(link.description, None);
            assert_eq!(link.kind, Some(PreviewKind::Profile));
            assert_eq!(
                link.invite_group_type,
                Some(StatusInviteGroupType::DefaultSub)
            );
            assert!(link.thumbnail.is_some());
            assert!(matches!(m.content,MessageContent::Text{style:s,..} if s==style));
        }
        assert!(status_preview_payload("https://y.org", &style, &p).is_err());
        p.link.as_mut().unwrap().title = Some("x".repeat(65536));
        assert!(status_preview_payload(&body, &style, &p).is_err());
        p.link = None;
        p.remote_thumbnail = Some(StatusPreviewImage {
            width: None,
            height: None,
            key_timestamp_ms: None,
            has_encrypted_hash: false,
            has_media_key: false,
        });
        assert!(status_preview_payload(&body, &style, &p).is_err());
    }

    #[test]
    fn status_preview_writer_first_link_boundaries() {
        use super::matcher::first_for_status;
        for (body, expected) in [
            ("see https://x.com/path.,!?", Some("https://x.com/path")),
            ("_https://x.com/a_", Some("https://x.com/a")),
            ("https://x.com/a(b))", Some("https://x.com/a(b)")),
            ("[https://x.com/path]", Some("https://x.com/path")),
            ("www.x.com https://a.org", Some("https://a.org")),
            ("@https://x.com https://a.org", Some("https://a.org")),
            ("wordhttps://x.com", None),
            ("www.x.com/https://a.org", None),
            ("https://例子.测试/😀!", Some("https://例子.测试/😀")),
            ("https://x.com/path?x=2", Some("https://x.com/path?x=2")),
        ] {
            assert_eq!(first_for_status(body), expected, "{body}");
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
