//! Android 2.26.43.72 FOp.CR7. See docs/protocol/status-notifications.md.
use super::{Direction, MessageContent, MessageId, parent::Target};
use crate::model::{
    jid::Jid,
    status_notification::{StatusNotification, StatusNotificationKind as Kind, StatusReference},
};
use prost::Message;

// DiW.98 and DiE.dynamicMethod 0046. Response precedes original on the wire.
#[derive(Message)]
struct Envelope {
    #[prost(message, optional, tag = "98")]
    notice: Option<Notice>,
}
#[derive(Message)]
struct Notice {
    #[prost(message, optional, tag = "1")]
    response: Option<Target>,
    #[prost(message, optional, tag = "2")]
    original: Option<Target>,
    #[prost(int32, optional, tag = "3")]
    kind: Option<i32>,
}

// FOp.CR7 0056..00aa uses the status singleton for both DxC calls.
// An embedded remote never selects the chat or an inbox record.
fn reference(t: Target, actor: Direction, own: &[Jid]) -> Option<StatusReference> {
    let participant = t
        .participant
        .as_deref()
        .and_then(|s| Jid::parse(s).ok())
        .filter(Jid::is_user_like)
        .map(|j| j.to_non_ad());
    // DxC.A00 005a..00b4 keeps fromMe on synchronized copies. For
    // incoming statuses compare the other claimed author to account identities.
    let from_account = match actor {
        Direction::Outgoing => Some(t.from_me),
        Direction::Incoming if t.from_me => Some(false),
        Direction::Incoming => participant.as_ref().and_then(|p| {
            if own.iter().any(|j| j.to_non_ad() == *p) {
                Some(true)
            } else if own.iter().any(|j| j.server == p.server) {
                Some(false)
            } else {
                None
            }
        }),
    };
    Some(StatusReference {
        id: MessageId::new(t.id).ok()?,
        from_account,
        participant: participant.map(|p| p.to_string()),
    })
}

pub(super) fn decode(
    payload: &[u8],
    fields: &[u32],
    actor: Direction,
    own: &[Jid],
) -> Option<MessageContent> {
    if !matches!(fields, [98] | [98, 35] | [35, 98]) {
        return None;
    }
    let n = Envelope::decode(payload).ok()?.notice?;
    // FOp.CR7 0024..0040 requires all three bits. EBf.forNumber and
    // DiE.A00 default unmapped values to UNKNOWN, distinct from absence.
    let kind = match n.kind? {
        1 => Kind::AddYours,
        2 => Kind::Reshare,
        3 => Kind::QuestionAnswerReshare,
        4 => Kind::GroupStatusReply,
        _ => Kind::Unknown,
    };
    Some(MessageContent::StatusNotification(Box::new(
        StatusNotification {
            original_event_id: None,
            original_post_id: None,
            kind,
            original: reference(n.original?, actor, own)?,
            response: reference(n.response?, actor, own)?,
        },
    )))
}

// FOp.CR7 00d4..0152 stores AQ5.A0I (rowId) for the original only.
pub(super) fn enrich(
    tx: &crate::store::WriteTx<'_>,
    content: &mut MessageContent,
) -> crate::Result<()> {
    if let MessageContent::StatusNotification(notice) = content {
        notice.original_event_id =
            super::status_quote::lookup::original_event(tx, &notice.original)?;
        notice.original_post_id = super::status_quote::lookup::own_post(tx, &notice.original)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::{
        SyncEvent, event,
        tests::{group_node, node},
    };
    use super::*;

    #[test]
    fn status_notification_update_keeps_participants_in_their_own_slots() {
        use crate::{
            model::{ids::ChatId, message::MessageKey},
            transport::reactions::{
                status_notification_payload, update_status_notification_payload,
            },
        };
        let key = |id, direction| MessageKey {
            chat: ChatId::from_jid(&Jid::parse("status@broadcast").unwrap()).unwrap(),
            direction,
            sender: None,
            id: MessageId::new(id).unwrap(),
        };
        let first = key("FIRST", Direction::Outgoing);
        let second = key("SECOND", Direction::Incoming);
        let a = Jid::parse("1@lid").unwrap();
        let b = Jid::parse("2@lid").unwrap();
        let c = Jid::parse("3@lid").unwrap();
        let mut previous = b"\x9a\x02\x02\x08\x01".to_vec();
        previous.extend(
            status_notification_payload(&first, Some(&a), &second, Some(&b), Kind::AddYours)
                .unwrap(),
        );
        for (r, o, want_r, want_o) in [
            (Some(&c), None, "3@lid", "2@lid"),
            (None, Some(&c), "1@lid", "3@lid"),
            (None, None, "1@lid", "2@lid"),
        ] {
            let update =
                |old| update_status_notification_payload(old, &second, r, &first, o, Kind::Reshare);
            let changed = update(&previous).unwrap();
            assert_eq!(update(&changed).unwrap(), changed);
            assert!(changed.starts_with(&previous[..5]));
            let n = Envelope::decode(changed.as_slice())
                .unwrap()
                .notice
                .unwrap();
            assert_eq!(n.kind, Some(2));
            let response = n.response.unwrap();
            let original = n.original.unwrap();
            assert_eq!(response.id, "SECOND");
            assert_eq!(original.id, "FIRST");
            assert!(!response.from_me && original.from_me);
            assert_eq!(response.participant.as_deref(), Some(want_r));
            assert_eq!(original.participant.as_deref(), Some(want_o));
            for bad in [
                &b"\x92\x06\x04\x0a\x00\x0a\x00"[..],
                b"\x92\x06\x06\x12\x04\x10\x00\x10\x01",
                b"\xea\x06\x00",
            ] {
                assert!(update(bad).is_err());
            }
        }
    }

    #[test]
    fn status_notification_writer_separates_both_keys_and_rejects_unknown() {
        use crate::{
            model::{ids::ChatId, message::MessageKey},
            transport::reactions::status_notification_payload,
        };
        let key = |id, direction| MessageKey {
            chat: ChatId::from_jid(&Jid::parse("status@broadcast").unwrap()).unwrap(),
            direction,
            sender: None,
            id: MessageId::new(id).unwrap(),
        };
        let response = key("RESPONSE", Direction::Outgoing);
        let original = key("ORIGINAL", Direction::Incoming);
        let responder = Jid::parse("8@lid").unwrap();
        let author = Jid::parse("9@lid").unwrap();
        let encode = |kind| {
            status_notification_payload(&response, Some(&responder), &original, Some(&author), kind)
        };
        for (kind, value) in [
            (Kind::AddYours, 1),
            (Kind::Reshare, 2),
            (Kind::QuestionAnswerReshare, 3),
            (Kind::GroupStatusReply, 4),
        ] {
            let payload = encode(kind).unwrap();
            assert_eq!(&payload[..2], &[0x92, 0x06]);
            let wire = Envelope::decode(payload.as_slice())
                .unwrap()
                .notice
                .unwrap();
            assert_eq!(wire.kind, Some(value));
            let MessageContent::StatusNotification(notice) =
                decode(&payload, &[98], Direction::Outgoing, &[]).unwrap()
            else {
                panic!()
            };
            assert_eq!(notice.kind, kind);
            assert_eq!(notice.response.id.as_str(), "RESPONSE");
            assert_eq!(notice.response.from_account, Some(true));
            assert_eq!(notice.response.participant.as_deref(), Some("8@lid"));
            assert_eq!(notice.original.id.as_str(), "ORIGINAL");
            assert_eq!(notice.original.from_account, Some(false));
            assert_eq!(notice.original.participant.as_deref(), Some("9@lid"));
        }
        assert!(encode(Kind::Unknown).is_err());
        let mut wrong = key("DIRECT", Direction::Outgoing);
        wrong.chat = ChatId::from_jid(&responder).unwrap();
        assert!(status_notification_payload(&wrong, None, &original, None, Kind::Reshare).is_err());
        assert!(status_notification_payload(&response, None, &wrong, None, Kind::Reshare).is_err());
    }
    #[test]
    fn status_notification_links_only_the_original_saved_status() {
        use crate::{
            binary::{Encoder, TokenDictionary},
            model::ids::{AccountId, EventCursor},
            store::{ConsumerId, MasterKey, OpenOptions, ProtocolStore, StaticKeySource, Table},
            transport::inbox_events::publish,
        };
        let dir = tempfile::tempdir().unwrap();
        let store = ProtocolStore::open(OpenOptions {
            path: dir.path().join("notice.redb"),
            account_id: AccountId::new("test").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([3; 32]))),
            create: true,
        })
        .unwrap();
        let status = group_node().attr("from", "status@broadcast");
        let key = b"received:status@broadcast:fixture";
        let route = Encoder::new(TokenDictionary::comparison_2_26_37_71())
            .encode(&status)
            .unwrap();
        let target = |id: &str, author: &str| {
            Some(Target {
                from_me: true,
                id: id.into(),
                participant: Some(author.into()),
                remote: None,
            })
        };
        let peer = "15555550100@s.whatsapp.net";
        store
            .write(|tx| {
                tx.put_json(
                    Table::Checkpoints,
                    key,
                    1,
                    &serde_json::json!({"status":"decrypted","route":route}),
                )?;
                publish(tx, key, &status, b"\x0a\x04test")?;
                for (id, original, author) in [
                    ("hit", "fixture__part__3", peer),
                    ("response-only", "unknown", peer),
                    ("wrong", "fixture", "4@lid"),
                ] {
                    let payload = Envelope {
                        notice: Some(Notice {
                            response: target("fixture", peer),
                            original: target(original, author),
                            kind: Some(2),
                        }),
                    }
                    .encode_to_vec();
                    publish(tx, id.as_bytes(), &node().attr("id", id), &payload)?;
                }
                Ok(())
            })
            .unwrap();
        let batch = store
            .read_events(&ConsumerId::new("test").unwrap(), EventCursor::START, 10)
            .unwrap();
        assert_eq!(batch.events.len(), 4);
        for (i, e) in batch.events.iter().enumerate().skip(1) {
            let SyncEvent::NewMessage(m) = &e.event else {
                panic!()
            };
            let MessageContent::StatusNotification(n) = &m.content else {
                panic!()
            };
            assert_eq!(
                n.original_event_id,
                (i == 1).then_some(batch.events[0].event_id)
            );
            assert_eq!(
                serde_json::to_value(n)
                    .unwrap()
                    .get("original_event_id")
                    .is_some(),
                i == 1
            );
        }
    }

    #[test]
    fn status_notification_distinguishes_keys_and_unknown_types() {
        for n in [node(), group_node()] {
            for (code, kind) in [
                (0, Kind::Unknown),
                (1, Kind::AddYours),
                (2, Kind::Reshare),
                (3, Kind::QuestionAnswerReshare),
                (4, Kind::GroupStatusReply),
                (99, Kind::Unknown),
            ] {
                let mut raw =
                    b"\x92\x06\x0e\x0a\x05\x10\x01\x1a\x01R\x12\x03\x1a\x01O\x18".to_vec();
                raw.push(code);
                let SyncEvent::NewMessage(m) = event(b"fixture", &n, &raw) else {
                    panic!()
                };
                let MessageContent::StatusNotification(s) = m.content else {
                    panic!()
                };
                assert_eq!(s.kind, kind);
                assert_eq!(s.original.id.as_str(), "O");
                assert_eq!(s.response.id.as_str(), "R");
                assert_eq!(s.original.from_account, None);
                assert_eq!(s.response.from_account, Some(false));
                assert_eq!(format!("{s:?}"), "StatusNotification([redacted])");
                assert_eq!(format!("{:?}", s.original), "StatusReference([redacted])");
                assert_eq!(
                    *s,
                    serde_json::from_slice::<StatusNotification>(&serde_json::to_vec(&s).unwrap())
                        .unwrap()
                );
            }
        }
    }
    #[test]
    fn status_notification_scopes_author_and_requires_complete_fields() {
        let me = Jid::parse("1@lid").unwrap();

        for (who, expected) in [
            ("1:2@lid", Some(true)),
            ("2@lid", Some(false)),
            ("3@s.whatsapp.net", None),
            ("bad", None),
        ] {
            let t = Target {
                id: "X".into(),
                participant: Some(who.into()),
                remote: Some("4@lid".into()),
                ..Default::default()
            };
            assert_eq!(
                reference(t, Direction::Incoming, std::slice::from_ref(&me))
                    .unwrap()
                    .from_account,
                expected
            );
        }
        for raw in [
            &b"\x92\x06\x0a\x0a\x03\x1a\x01R\x12\x03\x1a\x01O"[..],
            b"\x92\x06\x07\x0a\x03\x1a\x01R\x18\x02",
            b"\x92\x06\x07\x12\x03\x1a\x01O\x18\x02",
            b"\x92\x06\x09\x0a\x00\x12\x03\x1a\x01O\x18\x01",
            b"\x92\x06\x00\x92\x06\x00",
            b"\x92\x06\x0c\x0a\x03\x1a\x01R\x12\x03\x1a\x01O\x18\x01\x0a\x01x",
        ] {
            assert!(matches!(
                event(b"fixture", &node(), raw),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
    }
}
