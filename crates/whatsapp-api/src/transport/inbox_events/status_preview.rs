//! Android 2.26.43.72 FWj.CR9. See docs/protocol/status-previews.md.
use crate::model::status_notification::{PreviewKind, PreviewLayout, StatusLink, StatusPreview};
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
}

// 1ae.A09 requires a single exact match within A03's first 4096 UTF-16
// units. Local subset of 27N.A01 for HTTP(S) links and bare domain names.
fn recognized(s: &str) -> bool {
    if s.encode_utf16().count() > 4096 || s.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return false;
    }
    let rest = match s.split_once("://") {
        Some((scheme, rest))
            if scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http") =>
        {
            rest
        }
        Some(_) => return false,
        None => s,
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = match host.split_once(':') {
        Some((name, port)) if port.parse::<u16>().is_ok() => name,
        Some(_) => return false,
        None => host,
    };
    host.contains('.')
        && host.split('.').all(|part| {
            !part.is_empty()
                && !part.starts_with('-')
                && !part.ends_with('-')
                && part.chars().all(|c| c.is_alphanumeric() || c == '-')
        })
}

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
        let mut raw=b"\x32\x1c\x0a\x05x.com\x12\x05x.com\x2a\x01D\x32\x01T\x50\x05\x82\x01\x03\xff\xd8\xff\x92\x08\x02\x08\x03".to_vec();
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
        raw[4] = b'y';
        let SyncEvent::NewMessage(m) = event(b"fixture", &status, &raw) else {
            panic!()
        };
        assert!(m.status_preview.is_none());
        assert!(matches!(m.content,MessageContent::Text{body,..} if body=="y.com"));
    }

    #[test]
    fn status_preview_inert_links() {
        for s in [
            "https://example.org/a",
            "HTTP://x.com:80",
            "x.org",
            "例子.测试",
        ] {
            assert!(recognized(s))
        }
        for s in [
            "",
            "a b.com",
            "x.com\ny.com",
            "ftp://x.com",
            "http://name@x.com",
            "https://x..com",
            "abc",
        ] {
            assert!(!recognized(s))
        }
        assert!(!recognized(&format!("x.com/{}", "😀".repeat(2046))));
        let e = Extended {
            matched: "x.com".into(),
            title: Some("😀".repeat(65537)),
            thumbnail: bytes::Bytes::from_static(b"bad"),
            ..Default::default()
        };
        let l = link(e, "see x.com").unwrap();
        assert!(l.thumbnail.is_none());
        assert_eq!(l.title.unwrap().chars().count(), 65536);
    }
}
