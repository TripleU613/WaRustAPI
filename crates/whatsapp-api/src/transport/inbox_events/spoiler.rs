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
