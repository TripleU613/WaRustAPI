//! Android 2.26.43.72 FQH.C9d. See docs/protocol/questions.md.
use super::{MessageContent, Node, text_quote};
use crate::model::{jid::Jid, message::TextQuestion};
use prost::Message;

// DiW.101 -> DXv.message (field 1). Keep opaque bytes until the root
// checks have ruled out duplicate, mixed or recursively nested content.
#[derive(Message)]
struct Envelope {
    #[prost(bytes = "vec", optional, tag = "101")]
    wrapper: Option<Vec<u8>>,
}
#[derive(Message)]
struct Wrapper {
    #[prost(bytes = "vec", optional, tag = "1")]
    message: Option<Vec<u8>>,
}

pub(super) fn decode(
    key: &[u8],
    node: &Node,
    payload: &[u8],
    fields: &[u32],
    own: &[Jid],
) -> Option<(MessageContent, Option<u32>)> {
    use crate::signal::direct::payload_fields;
    if !matches!(fields, [101] | [35, 101] | [101, 35]) {
        return None;
    }
    let wrapper = Envelope::decode(payload).ok()?.wrapper?;
    if payload_fields(&wrapper).ok()?.as_slice() != [1] {
        return None;
    }
    let inner = Wrapper::decode(wrapper.as_slice()).ok()?.message?;
    // FQH.C9d 004e..0094 checks extended text or conversation for selector 22.
    if !matches!(
        payload_fields(&inner).ok()?.as_slice(),
        [1 | 6] | [35, 1 | 6] | [1 | 6, 35]
    ) {
        return None;
    }
    let text = super::super::quotes::decode(&inner)?;
    let quoted = text_quote(key, node, &text, own)?;
    Some((
        MessageContent::Question(Box::new(TextQuestion {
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
    fn wrap(inner: &[u8]) -> Vec<u8> {
        Envelope {
            wrapper: Some(
                Wrapper {
                    message: Some(inner.to_vec()),
                }
                .encode_to_vec(),
            ),
        }
        .encode_to_vec()
    }
    #[test]
    fn question_text_and_extended_quote() {
        for n in [node(), group_node()] {
            let SyncEvent::NewMessage(m) = event(b"fixture", &n, b"\xaa\x06\x05\x0a\x03\x0a\x01?")
            else {
                panic!()
            };
            let MessageContent::Question(q) = m.content else {
                panic!()
            };
            assert_eq!(q.body, "?");
            assert!(q.quoted.is_none());
            assert_eq!(format!("{q:?}"), "TextQuestion([redacted])");
        }
        let raw = wrap(b"\x32\x0e\x0a\x01Q\x3d\x01\x02\x03\x04\x8a\x01\x03\x0a\x01A");
        let SyncEvent::NewMessage(m) = event(b"fixture", &node(), &raw) else {
            panic!()
        };
        let MessageContent::Question(q) = m.content else {
            panic!()
        };
        assert_eq!(q.style.text_argb, Some(0x04030201));
        assert_eq!(q.quoted.as_ref().unwrap().key.id.as_str(), "A");
        assert_eq!(
            *q,
            serde_json::from_slice::<TextQuestion>(&serde_json::to_vec(&q).unwrap()).unwrap()
        );
    }
    #[test]
    fn question_rejects_recursive_mixed_and_expired_content() {
        let q = wrap(b"\x0a\x01Q");
        for raw in [
            wrap(&q),
            [q.clone(), q.clone()].concat(),
            [q, b"\x0a\x01X".to_vec()].concat(),
            wrap(b"\x0a\x01Q\x32\x00"),
            wrap(b"\x0a\x01Q\x1a\x00"),
            wrap(b"\x32\x08\x0a\x01Q\x8a\x01\x02\x1a\x00"),
            wrap(b"\x32\x09\x0a\x01Q\x8a\x01\x03\xc8\x01\x01"),
            b"\xaa\x06\x04\x0a\x00\x0a\x00".to_vec(),
            b"\xaa\x06\x01\x0a".to_vec(),
        ] {
            assert!(matches!(
                event(b"fixture", &node(), &raw),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
    }
}
