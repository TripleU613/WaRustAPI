//! Android 2.26.43.72 Exd.A01 02d8 and FR3.C9h. See docs/protocol/spoilers.md.
use super::{MessageContent, Node, text_quote};
use crate::{
    model::{jid::Jid, message::Spoiler},
    signal::direct::payload_fields,
};
use prost::Message;

// DiW.118 -> DXv.message (1). Do not recurse into another wrapper.
#[derive(Message)]
struct Envelope {
    #[prost(bytes = "vec", optional, tag = "118")]
    wrapper: Option<Vec<u8>>,
}
#[derive(Message)]
struct Wrapper {
    #[prost(bytes = "vec", optional, tag = "1")]
    message: Option<Vec<u8>>,
}

pub(super) fn text(
    key: &[u8],
    node: &Node,
    payload: &[u8],
    fields: &[u32],
    own: &[Jid],
) -> Option<(MessageContent, Option<u32>)> {
    if !matches!(fields, [118] | [35, 118] | [118, 35]) || payload.len() > 65536 {
        return None;
    }
    let wrapper = zeroize::Zeroizing::new(Envelope::decode(payload).ok()?.wrapper?);
    if payload_fields(&wrapper).ok()?.as_slice() != [1] {
        return None;
    }
    let inner = zeroize::Zeroizing::new(Wrapper::decode(wrapper.as_slice()).ok()?.message?);
    if !matches!(
        payload_fields(&inner).ok()?.as_slice(),
        [1 | 6] | [35, 1 | 6] | [1 | 6, 35]
    ) {
        return None;
    }
    let text = super::super::quotes::decode(&inner)?;
    let quoted = text_quote(key, node, &text, own)?;
    Some((
        MessageContent::Spoiler(Box::new(Spoiler::Text {
            body: text.text,
            quoted,
            style: text.style,
        })),
        text.expiration,
    ))
}

#[cfg(test)]
mod tests {
    use super::super::{
        SyncEvent, event,
        tests::{group_node, node},
    };
    use super::*;
    #[test]
    fn status_spoiler_context_conceals_body_style_and_preview() {
        use crate::transport::quotes::{self, StatusFont};
        let status = group_node().attr("from", "status@broadcast");
        // DiW.6: body, fixed32 text/background colours, font, quote ID
        // and DiB.73=true. DiW.130 carries a separate immersive layout.
        let raw=b"\x32\x1d\x0a\x06secret\x3d\x11\x22\x33\x44\x45\x55\x66\x77\x88\x48\x08\x8a\x01\x06\x0a\x01Q\xc8\x04\x01\x92\x08\x02\x08\x03";
        let SyncEvent::NewMessage(m) = event(b"fixture", &status, raw) else {
            panic!()
        };
        assert!(m.status_preview.is_none() && m.quoted_status.is_none());
        assert!(!format!("{m:?}").contains("secret"));
        assert_eq!(
            serde_json::from_slice::<crate::model::message::Message>(
                &serde_json::to_vec(&m).unwrap()
            )
            .unwrap(),
            m
        );
        let MessageContent::Spoiler(s) = m.content else {
            panic!()
        };
        let Spoiler::Text {
            body,
            style,
            quoted: Some(q),
        } = *s
        else {
            panic!()
        };
        assert_eq!(body, "secret");
        assert_eq!(q.key.id.as_str(), "Q");
        assert_eq!(style.font, Some(StatusFont::CourierPrimeBold));
        assert_eq!(style.text_argb, Some(0x44332211));
        assert_eq!(style.background_argb, Some(0x88776655));
        assert!(quotes::decode(raw).is_none());
        let mut plain = raw.to_vec();
        plain[30] = 0;
        let SyncEvent::NewMessage(m) = event(b"fixture", &status, &plain) else {
            panic!()
        };
        assert!(matches!(m.content, MessageContent::Text { .. }));
        assert!(m.status_preview.is_some());
    }

    #[test]
    fn status_spoiler_context_respects_expiration_and_route() {
        let status = group_node().attr("from", "status@broadcast");
        let raw = b"\x32\x09\x0a\x01S\x8a\x01\x03\xc8\x04\x01";
        for n in [
            node(),
            group_node(),
            group_node().attr("from", "123@broadcast"),
        ] {
            let SyncEvent::NewMessage(m) = event(b"fixture", &n, raw) else {
                panic!()
            };
            assert!(matches!(m.content, MessageContent::Spoiler(_)));
        }
        assert!(matches!(
            event(b"fixture", &status, raw),
            SyncEvent::NewMessage(_)
        ));
        let expired = b"\x32\x0c\x0a\x01S\x8a\x01\x06\xc8\x04\x01\xc8\x01\x01";
        assert!(matches!(
            event(b"fixture", &status, expired),
            SyncEvent::UnsupportedMessage(_)
        ));
    }

    #[test]
    fn spoiler_preserves_concealment_quotes_and_expiry() {
        for n in [node(), group_node()] {
            let SyncEvent::NewMessage(m) =
                event(b"fixture", &n, b"\xb2\x07\x0a\x0a\x08\x0a\x06secret")
            else {
                panic!()
            };
            assert_eq!(format!("{:?}", m.content), "Spoiler(Spoiler([redacted]))");
            assert!(
                matches!(&m.content,MessageContent::Spoiler(s) if matches!(&**s,Spoiler::Text{body,..} if body=="secret"))
            );
            assert_eq!(
                m.content,
                serde_json::from_slice::<MessageContent>(&serde_json::to_vec(&m.content).unwrap())
                    .unwrap()
            );
        }
        let SyncEvent::NewMessage(m) = event(
            b"fixture",
            &node(),
            b"\xb2\x07\x0d\x0a\x0b\x32\x09\x0a\x01A\x8a\x01\x03\x0a\x01Q",
        ) else {
            panic!()
        };
        assert!(
            matches!(&m.content,MessageContent::Spoiler(s) if matches!(&**s,Spoiler::Text{quoted:Some(q),..} if q.key.id.as_str()=="Q"))
        );
        for raw in [
            &b"\xb2\x07\x0d\x0a\x0b\x32\x09\x0a\x01A\x8a\x01\x03\xc8\x01\x01"[..],
            b"\xb2\x07\x05\x0a\x03\x0a\x01S\x0a\x01A",
            b"\xb2\x07\x0a\x0a\x08\xb2\x07\x05\x0a\x03\x0a\x01S",
            b"\xb2\x07\x05\x0a\x03\x0a\x01S\xb2\x07\x00",
        ] {
            assert!(matches!(
                event(b"fixture", &node(), raw),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
    }
}
