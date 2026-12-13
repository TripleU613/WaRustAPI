//! Android 2.26.43.72 F2g.A05 2a40..2bda. See docs/protocol/questions.md.
use super::{ChatId, Envelope, Jid, MessageContent, MessageId};
use crate::model::message::{MediaKind, QuotedQuestion};
use prost::{
    Message,
    encoding::{DecodeContext, WireType, decode_key, decode_varint, skip_field},
};

// Borrow only the requested submessage. Reject duplicate values rather
// than combining unrelated snapshots or copying embedded attachment keys.
fn field(mut bytes: &[u8], wanted: u32) -> Option<&[u8]> {
    let mut found = None;
    while !bytes.is_empty() {
        let (tag, wire) = decode_key(&mut bytes).ok()?;
        if tag != wanted {
            skip_field(wire, tag, &mut bytes, DecodeContext::default()).ok()?;
            continue;
        }
        if found.is_some() || wire != WireType::LengthDelimited {
            return None;
        }
        let len = usize::try_from(decode_varint(&mut bytes).ok()?).ok()?;
        let (slice, rest) = bytes.split_at_checked(len)?;
        found = Some(slice);
        bytes = rest;
    }
    found
}

// DiW permits the message context alongside a single root.
fn root(bytes: &[u8]) -> Option<u32> {
    match crate::signal::direct::payload_fields(bytes)
        .ok()?
        .as_slice()
    {
        [n] | [35, n] | [n, 35] => Some(*n),
        _ => None,
    }
}
fn unwrap(bytes: &[u8]) -> Option<&[u8]> {
    let wrapper = field(bytes, root(bytes)?)?;
    if crate::signal::direct::payload_fields(wrapper)
        .ok()?
        .as_slice()
        != [1]
    {
        return None;
    }
    field(wrapper, 1)
}

// DiB.dynamicMethod: expiration, isQuestion, isSpoiler.
#[derive(Message)]
struct Flags {
    #[prost(uint32, tag = "25")]
    expiration: u32,
    #[prost(bool, tag = "63")]
    question: bool,
    #[prost(bool, tag = "73")]
    spoiler: bool,
}
#[derive(Message)]
struct Id {
    #[prost(int32, optional, tag = "1")]
    value: Option<i32>,
}
fn prompt(raw: &[u8]) -> Option<(Option<String>, Option<MediaKind>)> {
    let wrapped = root(raw)? == 101;
    let raw = if wrapped { unwrap(raw)? } else { raw };
    let kind = root(raw)?;
    let body = field(raw, kind)?;
    if kind == 1 && wrapped {
        return Some((Some(std::str::from_utf8(body).ok()?.into()), None));
    }
    if !matches!(kind, 3 | 6 | 8 | 9 | 66) {
        return None;
    }
    let tags = crate::signal::direct::payload_fields(body).ok()?;
    let flags = if tags.contains(&17) {
        Flags::decode(field(body, 17)?).ok()?
    } else {
        Flags::default()
    };
    if flags.spoiler || flags.expiration != 0 || !(wrapped || flags.question) {
        return None;
    }
    // Same caption and view-once tags as transport/media.rs. Never
    // follow a quoted media URL. Ignore even explicit view-once markers.
    let (caption, media) = match kind {
        6 if !tags.contains(&30) => (Some(1), None),
        3 if !tags.contains(&25) => (Some(3), Some(MediaKind::Image)),
        8 if !tags.contains(&21) => (None, Some(MediaKind::Audio)),
        9 | 66 if !tags.contains(&20) => (Some(7), Some(MediaKind::Video)),
        _ => return None,
    };
    let text = match caption {
        Some(n) if tags.contains(&n) => Some(std::str::from_utf8(field(body, n)?).ok()?.into()),
        _ if media.is_some() => None,
        _ => return None,
    };
    Some((text, media))
}

pub(in crate::transport::inbox_events) fn decode(
    payload: &[u8],
    content: &MessageContent,
) -> Option<Box<QuotedQuestion>> {
    let carrier = match content {
        MessageContent::QuestionReply(_) | MessageContent::MediaQuestionReply(_) => {
            unwrap(payload)?
        }
        MessageContent::Text { .. } | MessageContent::Media { .. } => payload,
        _ => return None,
    };
    let tag = root(carrier)?;
    if !matches!(tag, 3 | 6 | 8 | 9 | 66) {
        return None;
    }
    // DiB.68 -> Dd6 {serverQuestionId, quotedQuestion, quotedResponse}.
    let context = field(field(carrier, tag)?, 17)?;
    let pair = field(context, 68)?;
    let (prompt, media) = prompt(field(pair, 2)?)?;
    let response = field(pair, 3)?;
    // FP0.A01 builds DwZ only for DiW.107. Its key is validated
    // but cannot select a chat, account or stored parent.
    if root(response)? != 107 {
        return None;
    }
    let a = Envelope::decode(response).ok()?.response?;
    let key = a.key?;
    let remote = Jid::parse(key.remote.as_deref()?).ok()?;
    if remote.is_ad() || remote.user.is_empty() || a.text.is_empty() {
        return None;
    }
    ChatId::from_jid(&remote).ok()?;
    MessageId::new(key.id).ok()?;
    Some(Box::new(QuotedQuestion {
        server_id: Id::decode(pair).ok()?.value,
        prompt,
        media,
        response: a.text,
    }))
}

#[cfg(test)]
mod tests {
    use super::super::super::{
        SyncEvent, event,
        tests::{group_node, node},
    };
    use super::*;
    fn nested(tag: u32, bytes: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        prost::encoding::bytes::encode(tag, &bytes.to_vec(), &mut out);
        out
    }
    const ANSWER: &[u8] = b"\xda\x06\x0f\x0a\x0a\x0a\x051@lid\x1a\x01Q\x12\x01A";
    const QUESTION: &[u8] = b"\xaa\x06\x05\x0a\x03\x0a\x01?";
    fn reply(q: &[u8], a: &[u8], id: &[u8]) -> Vec<u8> {
        let pair = [id, &nested(2, q), &nested(3, a)].concat();
        let context = [b"\x0a\x01R".as_slice(), &nested(68, &pair)].concat();
        nested(
            6,
            &[b"\x0a\x01!".as_slice(), &nested(17, &context)].concat(),
        )
    }
    #[test]
    fn question_quote_preserves_snapshot_separately() {
        let raw = reply(QUESTION, ANSWER, b"\x08\x00");
        for n in [node(), group_node()] {
            for bytes in [raw.clone(), nested(106, &nested(1, &raw))] {
                let SyncEvent::NewMessage(m) = event(b"fixture", &n, &bytes) else {
                    panic!()
                };
                let q = m.quoted_question.as_ref().unwrap();
                assert_eq!(q.server_id, Some(0));
                assert_eq!(q.prompt.as_deref(), Some("?"));
                assert_eq!(q.response, "A");
                assert_eq!(format!("{q:?}"), "QuotedQuestion([redacted])");
                let json = serde_json::to_vec(&m).unwrap();
                assert_eq!(
                    serde_json::from_slice::<crate::model::message::Message>(&json).unwrap(),
                    m
                );
                let target = match m.content {
                    MessageContent::Text { quoted, .. } => quoted,
                    MessageContent::QuestionReply(t) => t.quoted,
                    _ => panic!(),
                };
                assert_eq!(target.unwrap().key.id.as_str(), "R");
            }
        }
    }
    #[test]
    fn question_quote_media_and_ineligible_pairs() {
        let img = b"\x1a\x09\x1a\x01C\x8a\x01\x03\xf8\x03\x01";
        let SyncEvent::NewMessage(m) = event(b"fixture", &node(), &reply(img, ANSWER, b"")) else {
            panic!()
        };
        let q = m.quoted_question.unwrap();
        assert_eq!(q.server_id, None);
        assert_eq!(q.prompt.as_deref(), Some("C"));
        assert_eq!(q.media, Some(MediaKind::Image));
        for raw in [
            reply(b"\x0a\x01?", ANSWER, b""),
            reply(QUESTION, b"\xda\x06\x03\x12\x01A", b""),
            reply(QUESTION, &ANSWER.repeat(2), b""),
            reply(&nested(101, &nested(1, QUESTION)), ANSWER, b""),
            reply(b"\x1a\x09\xc8\x01\x01\x8a\x01\x03\xf8\x03\x01", ANSWER, b""),
            reply(
                b"\x32\x0c\x0a\x01S\x8a\x01\x06\xf8\x03\x01\xc8\x04\x01",
                ANSWER,
                b"",
            ),
            reply(
                b"\x32\x0c\x0a\x01S\x8a\x01\x06\xf8\x03\x01\xc8\x01\x01",
                ANSWER,
                b"",
            ),
        ] {
            let SyncEvent::NewMessage(m) = event(b"fixture", &node(), &raw) else {
                panic!()
            };
            assert!(m.quoted_question.is_none());
            assert!(matches!(m.content, MessageContent::Text { .. }));
        }
    }
}
