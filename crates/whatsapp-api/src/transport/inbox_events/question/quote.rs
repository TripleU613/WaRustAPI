//! Android 2.26.43.72 F2g.A05 2a40..2bda. See docs/protocol/questions.md.
use super::super::context::{field, root, unwrap};
use super::{ChatId, Envelope, Jid, MessageContent, MessageId};
#[cfg(test)]
use crate::model::message::MediaKind;
use crate::model::message::QuotedQuestion;
use crate::transport::questions::prompt;
use prost::Message;
#[derive(Message)]
struct Id {
    #[prost(int32, optional, tag = "1")]
    value: Option<i32>,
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
    pair(context)
}

pub(in crate::transport::inbox_events) fn pair(context: &[u8]) -> Option<Box<QuotedQuestion>> {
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
        prompt: prompt.map(str::to_owned),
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
    fn question_key() -> crate::model::message::MessageKey {
        crate::model::message::MessageKey {
            chat: ChatId::from_jid(&Jid::parse("1@lid").unwrap()).unwrap(),
            sender: None,
            direction: crate::model::message::Direction::Incoming,
            id: MessageId::new("Q").unwrap(),
        }
    }
    #[test]
    fn question_pair_writer_round_trip() {
        use crate::transport::{questions, quotes};
        let key = question_key();
        let prompt = questions::question_payload(&quotes::conversation("?")).unwrap();
        assert_eq!(prompt, QUESTION);
        let original = quotes::reply_payload("!", "R", "1@lid", quotes::conversation("prior"));
        for (id, want) in [
            (None, None),
            (Some(0), Some(0)),
            (Some(0x1_8000_0000), Some(i32::MIN)),
            (Some(-1), Some(-1)),
        ] {
            let out = questions::reply_payload(&original, &prompt, &key, None, "A", id).unwrap();
            assert_eq!(root(&out), Some(106));
            let inner = unwrap(&out).unwrap();
            let ctx = field(field(inner, 6).unwrap(), 17).unwrap();
            let pair = field(ctx, 68).unwrap();
            assert_eq!(field(pair, 2), Some(QUESTION));
            assert_eq!(
                field(pair, 3),
                Some(b"\xda\x06\x11\x0a\x0c\x0a\x051@lid\x10\x00\x1a\x01Q\x12\x01A".as_slice())
            );
            assert_eq!(field(ctx, 3).unwrap(), quotes::conversation("prior"));
            for n in [node(), group_node()] {
                let SyncEvent::NewMessage(m) = event(b"fixture", &n, &out) else {
                    panic!()
                };
                let q = m.quoted_question.unwrap();
                assert_eq!(q.server_id, want);
                assert_eq!(q.response, "A");
                assert_eq!(q.prompt.as_deref(), Some("?"));
                let MessageContent::QuestionReply(r) = m.content else {
                    panic!()
                };
                assert_eq!(r.body, "!");
                assert_eq!(r.quoted.unwrap().key.id.as_str(), "R");
            }
        }
    }
    #[test]
    fn question_pair_writer_carriers_and_rejections() {
        use crate::transport::{
            questions::{question_payload, reply_payload},
            quotes,
        };
        let key = question_key();
        let plain = quotes::conversation("reply");
        let image = nested(3, &nested(3, b"caption"));
        let q = question_payload(&image).unwrap();
        let out = reply_payload(&plain, &q, &key, None, "answer", None).unwrap();
        let SyncEvent::NewMessage(m) = event(b"fixture", &node(), &out) else {
            panic!()
        };
        let quoted = m.quoted_question.unwrap();
        assert_eq!(quoted.prompt.as_deref(), Some("caption"));
        assert_eq!(quoted.media, Some(MediaKind::Image));
        let concealed = nested(
            6,
            &[nested(1, b"hidden"), nested(17, &[0xc8, 4, 1, 0xc8, 4, 0])].concat(),
        );
        assert!(question_payload(&concealed).is_err());
        let concealed_prompt = nested(101, &nested(1, &concealed));
        assert!(prompt(&concealed_prompt).is_none());
        assert!(reply_payload(&plain, &concealed_prompt, &key, None, "a", None).is_err());
        let marked = b"\x1a\x09\x1a\x01C\x8a\x01\x03\xf8\x03\x01";
        for tag in [3, 8, 9, 66] {
            let carrier = nested(tag, &nested(1, b"fixture"));
            let out = reply_payload(&carrier, marked, &key, None, "answer", Some(0)).unwrap();
            let body = field(unwrap(&out).unwrap(), tag).unwrap();
            assert_eq!(field(body, 1), Some(b"fixture".as_slice()));
            assert_eq!(
                pair(field(body, 17).unwrap()).unwrap().prompt.as_deref(),
                Some("C")
            );
        }
        for bad in [
            QUESTION.to_vec(),
            plain.repeat(2),
            nested(55, &nested(1, &image)),
            nested(3, b"\xc8\x01\x01"),
            nested(6, b"\x0a\x01x\x8a\x01\x03\xc8\x04\x01"),
            nested(6, b"\x0a\x01x\x8a\x01\x03\xc8\x01\x01"),
        ] {
            assert!(question_payload(&bad).is_err());
            assert!(reply_payload(&bad, QUESTION, &key, None, "a", None).is_err());
        }
        assert!(reply_payload(&plain, &plain, &key, None, "a", None).is_err());
        assert!(
            reply_payload(
                &reply(QUESTION, ANSWER, b""),
                QUESTION,
                &key,
                None,
                "a",
                None
            )
            .is_err()
        );
        assert!(reply_payload(&plain, QUESTION, &key, None, "", None).is_err());
        assert!(reply_payload(&plain, QUESTION, &key, None, &"a".repeat(65500), None).is_err());
    }
    #[test]
    fn styled_status_question_snapshot() {
        let mut raw = reply(QUESTION, ANSWER, b"");
        raw.extend_from_slice(b"\x92\x08\x02\x08\x03");
        let status = group_node().attr("from", "status@broadcast");
        let SyncEvent::NewMessage(m) = event(b"fixture", &status, &raw) else {
            panic!()
        };
        assert_eq!(m.quoted_question.unwrap().response, "A");
        assert!(m.status_preview.is_some());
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
