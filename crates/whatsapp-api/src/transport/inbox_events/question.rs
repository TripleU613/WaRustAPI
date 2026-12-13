//! Android 2.26.43.72 FQH.C9d. See docs/protocol/questions.md.
use super::{
    ChatId, Direction, MessageContent, MessageId, MessageKey, Node, chat_and_sender,
    parent::Target, text_quote,
};
use crate::model::{
    jid::Jid,
    message::{QuestionAnswer, TextQuestion},
};
use prost::Message;

pub(super) mod quote;

// DiW.101 -> DXv.message (field 1). Keep opaque bytes until the root
// checks have ruled out duplicate, mixed or recursively nested content.
#[derive(Message)]
struct Envelope {
    #[prost(bytes = "vec", optional, tag = "101")]
    wrapper: Option<Vec<u8>>,
    // DiW.106 FQG.C9d, 105 and 107 FP0.A01.
    #[prost(bytes = "vec", optional, tag = "106")]
    reply: Option<Vec<u8>>,
    // DiW.110 -> DdS.dynamicMethod, FP0.A01
    #[prost(message, optional, tag = "110")]
    sticker: Option<Sticker>,
    #[prost(message, optional, tag = "105")]
    status: Option<Answer>,
    #[prost(message, optional, tag = "107")]
    response: Option<Answer>,
}
#[derive(Message)]
struct Sticker {
    #[prost(message, optional, tag = "1")]
    key: Option<Target>,
    #[prost(string, tag = "2")]
    sticker_key: String,
    #[prost(int32, tag = "3")]
    kind: i32,
}
// DbH and DbD.dynamicMethod 003c use DBg.A1F for the key/text field names.
#[derive(Message)]
struct Answer {
    #[prost(message, optional, tag = "1")]
    key: Option<Target>,
    #[prost(string, tag = "2")]
    text: String,
}
#[derive(Message)]
struct Wrapper {
    #[prost(bytes = "vec", optional, tag = "1")]
    message: Option<Vec<u8>>,
}

fn answer(a: Answer, chat: ChatId, actor: Direction, own: &[Jid]) -> Option<Box<QuestionAnswer>> {
    // EJl.A00 and FP0.A01 017a..01ae use Java length, not a trim.
    if a.text.is_empty() {
        return None;
    }
    let (target, participant) = scoped_target(a.key?, chat, actor, own)?;
    Some(Box::new(QuestionAnswer {
        body: a.text,
        target,
        participant,
    }))
}

fn scoped_target(
    t: Target,
    chat: ChatId,
    actor: Direction,
    own: &[Jid],
) -> Option<(MessageKey, Option<String>)> {
    // EG0.A00 requires a nonempty ID and parseable nonempty remote.
    let remote = Jid::parse(t.remote.as_deref()?).ok()?;
    if remote.is_ad() || remote.user.is_empty() {
        return None;
    }
    let remote_chat = ChatId::from_jid(&remote).ok()?;
    let id = MessageId::new(t.id).ok()?;
    // DxC.A00 uses the actual chat unless the embedded remote denotes status.
    let multi_party = matches!(chat, ChatId::Group(_) | ChatId::Broadcast(_));
    let chat = if t.remote.as_deref() == Some("status@broadcast") {
        remote_chat
    } else {
        chat
    };
    let participant = t
        .participant
        .as_deref()
        .and_then(|p| Jid::parse(p).ok())
        .filter(Jid::is_user_like)
        .map(|j| j.to_non_ad());
    // DxC.A00 005a..00b4: own copies keep fromMe. Incoming group
    // references may name a third member instead of this account.
    let other_member = multi_party
        && participant
            .as_ref()
            .is_some_and(|p| !own.iter().any(|o| o.to_non_ad() == *p));
    let outgoing = match actor {
        Direction::Outgoing => t.from_me,
        Direction::Incoming => !t.from_me && !other_member,
    };
    Some((
        MessageKey {
            chat,
            id,
            direction: if outgoing {
                Direction::Outgoing
            } else {
                Direction::Incoming
            },
            sender: None,
        },
        participant.map(|p| p.to_string()),
    ))
}

pub(super) fn decode(
    key: &[u8],
    node: &Node,
    payload: &[u8],
    fields: &[u32],
    own: &[Jid],
    actor: Direction,
) -> Option<(MessageContent, Option<u32>)> {
    use crate::signal::direct::payload_fields;
    let root = match fields {
        [n] | [35, n] | [n, 35] => *n,
        _ => return None,
    };
    let env = Envelope::decode(payload).ok()?;
    if root == 110 {
        use crate::model::status_notification::{StatusStickerInteraction, StickerInteractionKind};
        let s = env.sticker?;
        // EJm.A00 checks String.length, including whitespace.
        if s.sticker_key.is_empty() {
            return None;
        }
        let (chat, _) = chat_and_sender(key, node)?;
        let (target, participant) = scoped_target(s.key?, chat, actor, own)?;
        // E9r.forNumber and FP0.A01 009a fall back to UNKNOWN.
        let kind = if s.kind == 1 {
            StickerInteractionKind::Reaction
        } else {
            StickerInteractionKind::Unknown
        };
        return Some((
            MessageContent::StatusStickerInteraction(Box::new(StatusStickerInteraction {
                target,
                participant,
                sticker_key: s.sticker_key,
                kind,
            })),
            None,
        ));
    }
    if matches!(root, 105 | 107) {
        let (chat, _) = chat_and_sender(key, node)?;
        let content = if root == 105 {
            MessageContent::StatusQuestionAnswer(answer(env.status?, chat, actor, own)?)
        } else {
            MessageContent::QuestionResponse(answer(env.response?, chat, actor, own)?)
        };
        return Some((content, None));
    }
    // FQG.C9d checks the same text bits as FQH with a different selector.
    let wrapper = zeroize::Zeroizing::new(match root {
        101 => env.wrapper?,
        106 => env.reply?,
        _ => return None,
    });
    if payload_fields(&wrapper).ok()?.as_slice() != [1] {
        return None;
    }
    let inner = zeroize::Zeroizing::new(Wrapper::decode(wrapper.as_slice()).ok()?.message?);
    // FQH.C9d 004e..0094 checks extended text or conversation for selector 22.
    if !matches!(
        payload_fields(&inner).ok()?.as_slice(),
        [1 | 6] | [35, 1 | 6] | [1 | 6, 35]
    ) {
        return None;
    }
    let text = super::super::quotes::decode(&inner)?;
    let quoted = text_quote(key, node, &text, own)?;
    let q = Box::new(TextQuestion {
        body: text.text,
        quoted,
        style: text.style,
    });
    Some((
        if root == 106 {
            MessageContent::QuestionReply(q)
        } else {
            MessageContent::Question(q)
        },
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
            ..Default::default()
        }
        .encode_to_vec()
    }
    #[test]
    fn question_answer_writer_preserves_routes_and_direction() {
        use crate::transport::reactions::{AnswerTarget, answer_payload, newsletter_answer_text};
        let mut key = MessageKey {
            chat: ChatId::from_jid(&Jid::parse("1@lid").unwrap()).unwrap(),
            sender: None,
            direction: Direction::Incoming,
            id: MessageId::new("Q").unwrap(),
        };
        let target = AnswerTarget::Question(&key, None);
        assert_eq!(format!("{target:?}"), "AnswerTarget([redacted])");
        let raw = answer_payload(target, " ").unwrap();
        assert_eq!(
            raw,
            b"\xda\x06\x11\x0a\x0c\x0a\x051@lid\x10\x00\x1a\x01Q\x12\x01 "
        );
        assert!(newsletter_answer_text(&raw).is_none());
        let SyncEvent::NewMessage(m) = event(b"fixture", &node(), &raw) else {
            panic!()
        };
        let MessageContent::QuestionResponse(a) = m.content else {
            panic!()
        };
        assert_eq!(a.target.direction, Direction::Outgoing);
        assert_eq!(a.target.chat, m.key.chat);
        key.chat = ChatId::from_jid(&Jid::parse("status@broadcast").unwrap()).unwrap();
        let author = Jid::parse("2@lid").unwrap();
        for direction in [Direction::Outgoing, Direction::Incoming] {
            key.direction = direction;
            let bytes = answer_payload(AnswerTarget::Status(&key, Some(&author)), "🎉").unwrap();
            assert_eq!(&bytes[..2], &[0xca, 6]);
            assert_eq!(newsletter_answer_text(&bytes).as_deref(), Some("🎉"));
            let (MessageContent::StatusQuestionAnswer(a), None) = decode(
                b"fixture",
                &group_node(),
                &bytes,
                &[105],
                &[],
                Direction::Outgoing,
            )
            .unwrap() else {
                panic!()
            };
            assert_eq!(a.target, key);
            assert_eq!(a.participant.as_deref(), Some("2@lid"));
            assert_eq!(a.body, "🎉");
        }
        assert!(
            answer_payload(
                AnswerTarget::Status(&key, Some(&author.with_device(1))),
                "X"
            )
            .is_err()
        );
    }

    #[test]
    fn question_newsletter_answer_stays_out_of_ordinary_inbox() {
        use crate::transport::reactions::{
            AnswerTarget::Newsletter, answer_payload, newsletter_answer_text,
        };
        let raw = answer_payload(Newsletter, " ").unwrap();
        assert_eq!(raw, b"\xca\x06\x03\x12\x01 ");
        assert_eq!(newsletter_answer_text(&raw).as_deref(), Some(" "));
        let context = &[0x9a, 2, 0][..];
        assert_eq!(
            newsletter_answer_text(&[context, &raw].concat()).as_deref(),
            Some(" ")
        );
        for n in [node(), group_node()] {
            assert!(matches!(
                event(b"fixture", &n, &raw),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
        for invalid in [
            raw.repeat(2),
            [&raw[..], b"\x0a\x01X"].concat(),
            raw[..5].to_vec(),
            b"\xca\x06\x02\x12\x00".to_vec(),
        ] {
            assert!(newsletter_answer_text(&invalid).is_none());
        }
        assert!(answer_payload(Newsletter, "").is_err());
        let max = "a".repeat(65527);
        let bytes = answer_payload(Newsletter, &max).unwrap();
        assert_eq!(bytes.len(), 65536);
        assert_eq!(newsletter_answer_text(&bytes).as_ref(), Some(&max));
        assert!(answer_payload(Newsletter, &(max + "a")).is_err());
    }

    #[test]
    fn status_interaction_writer_direction_and_presence() {
        use crate::{
            model::status_notification::StickerInteractionKind::*,
            transport::reactions::status_sticker_payload as encode,
        };
        let mut target = MessageKey {
            chat: ChatId::from_jid(&Jid::parse("1@lid").unwrap()).unwrap(),
            sender: None,
            direction: Direction::Incoming,
            id: MessageId::new("Q").unwrap(),
        };
        let raw = encode(&target, None, " ", Unknown).unwrap();
        assert_eq!(
            raw,
            b"\xf2\x06\x13\x0a\x0c\x0a\x051@lid\x10\x00\x1a\x01Q\x12\x01 \x18\x00"
        );
        let SyncEvent::NewMessage(m) = event(b"fixture", &node(), &raw) else {
            panic!()
        };
        let MessageContent::StatusStickerInteraction(s) = m.content else {
            panic!()
        };
        assert_eq!(s.target.direction, Direction::Outgoing);
        assert_eq!(s.kind, Unknown);
        assert_eq!(s.sticker_key, " ");
        assert!(encode(&target, None, "", Reaction).is_err());
        assert!(encode(&target, None, &"x".repeat(65536), Reaction).is_err());
        let group = Jid::parse("123@g.us").unwrap();
        assert!(encode(&target, Some(&group), "S", Reaction).is_err());
        let author = Jid::parse("2@lid").unwrap();
        assert!(encode(&target, Some(&author.with_device(1)), "S", Reaction).is_err());
        target.chat = ChatId::from_jid(&Jid::parse("status@broadcast").unwrap()).unwrap();
        for direction in [Direction::Incoming, Direction::Outgoing] {
            target.direction = direction;
            let raw = encode(&target, Some(&author), "🎉", Reaction).unwrap();
            let (MessageContent::StatusStickerInteraction(s), None) = decode(
                b"fixture",
                &group_node(),
                &raw,
                &[110],
                &[],
                Direction::Outgoing,
            )
            .unwrap() else {
                panic!()
            };
            assert_eq!(s.target, target);
            assert_eq!(s.kind, Reaction);
            assert_eq!(s.sticker_key, "🎉");
            assert_eq!(s.participant.as_deref(), Some("2@lid"));
        }
    }

    #[test]
    fn status_interaction_scoped_and_redacted() {
        use crate::model::status_notification::StickerInteractionKind::*;
        let raw = b"\xf2\x06\x11\x0a\x0a\x0a\x051@lid\x1a\x01Q\x12\x01S\x18\x01";
        for (n, code, kind) in [(node(), 1, Reaction), (group_node(), 99, Unknown)] {
            let mut bytes = raw.to_vec();
            *bytes.last_mut().unwrap() = code;
            let SyncEvent::NewMessage(m) = event(b"fixture", &n, &bytes) else {
                panic!()
            };
            let MessageContent::StatusStickerInteraction(s) = m.content else {
                panic!()
            };
            assert_eq!(s.kind, kind);
            assert_eq!(s.target.chat, m.key.chat);
            assert_eq!(s.target.direction, Direction::Outgoing);
            assert_eq!(s.sticker_key, "S");
            assert_eq!(format!("{s:?}"), "StatusStickerInteraction([redacted])");
        }
        for bytes in [
            b"\xf2\x06\x0c\x0a\x0a\x0a\x051@lid\x1a\x01Q".to_vec(),
            b"\xf2\x06\x03\x12\x01S".to_vec(),
            raw.repeat(2),
        ] {
            assert!(matches!(
                event(b"fixture", &node(), &bytes),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
    }
    #[test]
    fn question_context_text_keeps_style_quote_and_expiration() {
        // DiW.6 -> Di6.17 -> DiB.63 with a reply to Q and font 3.
        let raw = b"\x32\x0e\x0a\x01?\x48\x03\x8a\x01\x06\x0a\x01Q\xf8\x03\x01";
        for n in [node(), group_node()] {
            let SyncEvent::NewMessage(m) = event(b"fixture", &n, raw) else {
                panic!()
            };
            let MessageContent::Question(q) = m.content else {
                panic!()
            };
            assert_eq!(q.body, "?");
            assert_eq!(q.quoted.unwrap().key.id.as_str(), "Q");
            assert_eq!(
                q.style.font,
                Some(crate::transport::quotes::StatusFont::BebasNeueRegular)
            );
        }
        let expired = b"\x32\x0c\x0a\x01?\x8a\x01\x06\xf8\x03\x01\xc8\x01\x01";
        assert!(matches!(
            event(b"fixture", &node(), expired),
            SyncEvent::UnsupportedMessage(_)
        ));
        let both = b"\x32\x0c\x0a\x01?\x8a\x01\x06\xf8\x03\x01\xc8\x04\x01";
        let SyncEvent::NewMessage(m) = event(b"fixture", &node(), both) else {
            panic!()
        };
        assert!(matches!(m.content, MessageContent::Spoiler(_)));
        let mut plain = raw.to_vec();
        *plain.last_mut().unwrap() = 0;
        let SyncEvent::NewMessage(m) = event(b"fixture", &node(), &plain) else {
            panic!()
        };
        assert!(matches!(m.content, MessageContent::Text { .. }));
    }

    #[test]
    fn question_reply_and_answers_keep_distinct_kinds() {
        let raw = b"\xd2\x06\x0d\x0a\x0b\x32\x09\x0a\x01A\x8a\x01\x03\x0a\x01Q";
        let SyncEvent::NewMessage(m) = event(b"fixture", &node(), raw) else {
            panic!()
        };
        assert!(
            matches!(m.content,MessageContent::QuestionReply(q) if q.quoted.as_ref().unwrap().key.id.as_str()=="Q"&&q.body=="A")
        );
        for (status, remote) in [(false, "1@lid"), (true, "status@broadcast")] {
            let a = Answer {
                key: Some(Target {
                    remote: Some(remote.into()),
                    id: "Q".into(),
                    ..Default::default()
                }),
                text: " ".into(),
            };
            let mut e = Envelope::default();
            if status {
                e.status = Some(a)
            } else {
                e.response = Some(a)
            }
            let SyncEvent::NewMessage(m) = event(b"fixture", &node(), &e.encode_to_vec()) else {
                panic!()
            };
            let a = match m.content {
                MessageContent::QuestionResponse(a) if !status => a,
                MessageContent::StatusQuestionAnswer(a) if status => a,
                _ => panic!(),
            };
            assert_eq!(a.target.direction, Direction::Outgoing);
            if status {
                assert_eq!(a.target.chat.jid().to_string(), remote)
            } else {
                assert_eq!(a.target.chat, m.key.chat)
            }
            assert_eq!(a.body, " ");
            assert_eq!(format!("{a:?}"), "QuestionAnswer([redacted])");
            assert_eq!(
                *a,
                serde_json::from_slice::<QuestionAnswer>(&serde_json::to_vec(&a).unwrap()).unwrap()
            );
        }
    }
    #[test]
    fn question_group_answer_participant_and_invalid_keys() {
        for (remote, id, text, ok) in [
            ("1@lid", "Q", "A", true),
            ("", "Q", "A", false),
            ("bad", "Q", "A", false),
            ("1@lid", "", "A", false),
            ("1@lid", "Q", "", false),
        ] {
            let raw = Envelope {
                response: Some(Answer {
                    key: Some(Target {
                        remote: Some(remote.into()),
                        id: id.into(),
                        participant: Some("2@lid".into()),
                        ..Default::default()
                    }),
                    text: text.into(),
                }),
                ..Default::default()
            }
            .encode_to_vec();
            let e = event(b"fixture", &group_node(), &raw);
            if ok {
                let SyncEvent::NewMessage(m) = e else {
                    panic!()
                };
                let MessageContent::QuestionResponse(a) = m.content else {
                    panic!()
                };
                assert_eq!(a.target.chat, m.key.chat);
                assert_eq!(a.participant.as_deref(), Some("2@lid"));
                assert_eq!(a.target.direction, Direction::Incoming);
                let own = [Jid::parse("2@lid").unwrap()];
                let Some((MessageContent::QuestionResponse(a), _)) = decode(
                    b"fixture",
                    &group_node(),
                    &raw,
                    &[107],
                    &own,
                    Direction::Incoming,
                ) else {
                    panic!()
                };
                assert_eq!(a.target.direction, Direction::Outgoing);
            } else {
                assert!(matches!(e, SyncEvent::UnsupportedMessage(_)))
            }
        }
        for raw in [
            &b"\xda\x06\x03\x12\x01A"[..],
            b"\xca\x06\x00",
            b"\xd2\x06\x05\x0a\x03\x0a\x01!\xaa\x06\x00",
        ] {
            assert!(matches!(
                event(b"fixture", &node(), raw),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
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
