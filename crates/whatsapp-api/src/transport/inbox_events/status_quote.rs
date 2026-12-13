//! Android 2.26.43.72 F2g.A05 and FPo.CR7. See docs/protocol/status-interactions.md.
use super::{MessageId, parent::Target};
use crate::model::{
    jid::Jid,
    status_notification::{QuotedStatusAnswer, StatusReference},
};
use prost::Message;

// DiW.109 -> Dee.dynamicMethod. E9N has only QUESTION_ANSWER,
// including the fallback at FPo.CR7 016c for absent or unknown types.
#[derive(Message)]
struct Envelope {
    #[prost(message, optional, tag = "109")]
    status: Option<Answer>,
}
#[derive(Message)]
struct Answer {
    #[prost(int32, optional, tag = "1")]
    kind: Option<i32>,
    #[prost(string, optional, tag = "2")]
    text: Option<String>,
    #[prost(bytes = "bytes", tag = "3")]
    thumbnail: bytes::Bytes,
    #[prost(message, optional, tag = "4")]
    original: Option<Target>,
}

// None denotes a known outgoing copy. Never use the quoted participant
// or embedded DiT participant to choose the owner in this branch.
pub(super) fn decode(raw: &[u8], incoming: Option<&Jid>) -> Option<Box<QuotedStatusAnswer>> {
    match crate::signal::direct::payload_fields(raw).ok()?.as_slice() {
        [109] | [35, 109] | [109, 35] => {}
        _ => return None,
    }
    let answer = Envelope::decode(raw).ok()?.status?;
    let key = answer.original?;
    // FPo.CR7 00b0..00dc and 0214..022e, ownership-checked branch.
    if key.remote.as_deref() != Some("status@broadcast") || (incoming.is_none() && !key.from_me) {
        return None;
    }
    Some(Box::new(QuotedStatusAnswer {
        original_event_id: None,
        original_post_id: None,
        original: StatusReference {
            id: MessageId::new(key.id).ok()?,
            from_account: Some(incoming.is_none()),
            participant: incoming.map(ToString::to_string),
        },
        text: answer.text?,
        // DBg.A1T delegates to E2EThumbnailValidator. Drop only the preview.
        thumbnail: answer.thumbnail.try_into().ok(),
    }))
}

// Android 2.26.43.72 ELa class initializer: field 0x8d81, default true.
// Resolve only for a decoded status quote and only in the publishing transaction.
pub(super) fn apply_policy(
    tx: &crate::store::WriteTx<'_>,
    message: &mut crate::model::message::Message,
    payload: &[u8],
    own: &[Jid],
) -> crate::Result<()> {
    resolve_ownership(tx, message, payload, own)?;
    if let Some(answer) = &mut message.quoted_status {
        answer.original_event_id = lookup::original_event(tx, &answer.original)?;
        answer.original_post_id = lookup::own_post(tx, &answer.original)?;
    }
    Ok(())
}

pub(super) mod lookup;

fn resolve_ownership(
    tx: &crate::store::WriteTx<'_>,
    message: &mut crate::model::message::Message,
    payload: &[u8],
    own: &[Jid],
) -> crate::Result<()> {
    use crate::model::message::Direction;
    if message.quoted_status.is_none() {
        return Ok(());
    }
    let checked = crate::transport::abprops::property_value_in_write(tx, 0x8d81)? != Some(0);
    if checked && message.key.direction == Direction::Incoming {
        return Ok(());
    }
    // Own copies were provisionally projected with the recipient as sender.
    // Never carry that attribution across the outgoing direction correction.
    message.quoted_status = (|| {
        let ctx = super::context::outer(payload, &message.content)?;
        let raw = super::context::snapshot(ctx, &message.content)?;
        if checked {
            return decode(raw, None);
        }
        let target = message.content.snapshot_target()?;
        let participant = super::context::field(ctx, 2)
            .and_then(|value| std::str::from_utf8(value).ok())
            .and_then(|value| Jid::parse(value).ok())
            .filter(Jid::is_user_like)
            .map(|jid| jid.to_non_ad());
        alternate(raw, target.key.direction, participant.as_ref(), own)
    })();
    Ok(())
}

// FPo.CR7 0234..0260 keeps DxC's key but replaces its participant
// with F2D.A06, the quoted author. Only status remotes are supported.
fn alternate(
    raw: &[u8],
    direction: crate::model::message::Direction,
    participant: Option<&Jid>,
    own: &[Jid],
) -> Option<Box<QuotedStatusAnswer>> {
    let answer = Envelope::decode(raw).ok()?.status?;
    let key = answer.original?;
    if key.remote.as_deref() != Some("status@broadcast") {
        return None;
    }
    // DxC.A00 00ac copies fromMe for an outgoing target. On an incoming
    // target 005a..0072 clears it, otherwise 0092 checks the embedded author.
    let from_account = if direction == crate::model::message::Direction::Outgoing {
        key.from_me
    } else {
        !key.from_me
            && key
                .participant
                .as_deref()
                .and_then(|s| Jid::parse(s).ok())
                .is_some_and(|id| own.iter().any(|me| me.to_non_ad() == id.to_non_ad()))
    };
    Some(Box::new(QuotedStatusAnswer {
        original_event_id: None,
        original_post_id: None,
        original: StatusReference {
            id: MessageId::new(key.id).ok()?,
            from_account: Some(from_account),
            participant: participant.map(ToString::to_string),
        },
        text: answer.text?,
        thumbnail: answer.thumbnail.try_into().ok(),
    }))
}

#[cfg(test)]
mod tests {
    use super::super::{
        SyncEvent, event,
        tests::{group_node, node},
    };
    use super::*;
    use crate::transport::quotes::reply_payload;

    pub(super) fn fixture() -> Envelope {
        Envelope {
            status: Some(Answer {
                kind: Some(99),
                text: Some("private".into()),
                thumbnail: bytes::Bytes::from_static(b"\xff\xd8\xff"),
                original: Some(Target {
                    remote: Some("status@broadcast".into()),
                    id: "STATUS".into(),
                    participant: Some("3@lid".into()),
                    from_me: true,
                }),
            }),
        }
    }
    #[test]
    fn quoted_status_writer_preserves_presence_and_reply_target() {
        use crate::model::{
            ids::ChatId,
            message::{Direction, LocationThumbnail, MessageKey},
        };
        use crate::transport::reactions::quoted_status_payload;
        let chat = |s| ChatId::from_jid(&Jid::parse(s).unwrap()).unwrap();
        let mut key = MessageKey {
            chat: chat("status@broadcast"),
            direction: Direction::Outgoing,
            sender: None,
            id: MessageId::new("STATUS").unwrap(),
        };
        let thumb =
            LocationThumbnail::try_from(bytes::Bytes::from_static(b"\xff\xd8\xff")).unwrap();
        for explicit in [false, true] {
            for image in [None, Some(&thumb)] {
                let raw = quoted_status_payload(&key, "", image, explicit).unwrap();
                let fields = Envelope::decode(raw.as_slice()).unwrap().status.unwrap();
                assert_eq!(fields.kind, explicit.then_some(1));
                assert_eq!(fields.text.as_deref(), Some(""));
                let answer = decode(&raw, None).unwrap();
                assert_eq!(answer.thumbnail.as_ref(), image);
                let payload = reply_payload("reply", "TARGET", "4@lid", raw);
                for n in [node(), group_node()] {
                    let SyncEvent::NewMessage(m) = event(b"fixture", &n, &payload) else {
                        panic!()
                    };
                    assert_eq!(m.quoted_status.unwrap().original.id.as_str(), "STATUS");
                    let super::super::MessageContent::Text {
                        quoted: Some(q), ..
                    } = m.content
                    else {
                        panic!()
                    };
                    assert_eq!(q.key.id.as_str(), "TARGET");
                }
            }
        }
        assert!(quoted_status_payload(&key, &"x".repeat(65536), None, false).is_err());
        key.direction = Direction::Incoming;
        let peer = Jid::parse("3@lid").unwrap();
        let raw = quoted_status_payload(&key, "answer", None, true).unwrap();
        assert!(decode(&raw, None).is_none());
        assert_eq!(decode(&raw, Some(&peer)).unwrap().text, "answer");
        let original = Envelope::decode(raw.as_slice())
            .unwrap()
            .status
            .unwrap()
            .original
            .unwrap();
        assert!(original.participant.is_none());
        // DiW.109 -> Dee.4 -> DiT.2 is present even when false.
        assert_eq!(raw,b"\xea\x06\x28\x08\x01\x12\x06answer\x22\x1c\x0a\x10status@broadcast\x10\x00\x1a\x06STATUS");
        assert!(!original.from_me);
        for remote in ["123@broadcast", "4@lid"] {
            key.chat = chat(remote);
            assert!(quoted_status_payload(&key, "", None, false).is_err());
        }
    }

    #[test]
    fn status_quote_sender_owns_original_not_reply_target() {
        let raw = fixture().encode_to_vec();
        assert_eq!(raw[..2], [0xea, 6]);
        for n in [node(), group_node()] {
            let payload = reply_payload("reply", "TARGET", "4@lid", raw.clone());
            let SyncEvent::NewMessage(m) = event(b"fixture", &n, &payload) else {
                panic!()
            };
            let s = m.quoted_status.as_ref().unwrap();
            assert_eq!(s.original.id.as_str(), "STATUS");
            assert_eq!(
                s.original.participant.as_deref(),
                Some("15555550100@s.whatsapp.net")
            );
            assert_eq!(s.original.from_account, Some(false));
            assert_eq!(s.text, "private");
            assert!(s.thumbnail.is_some());
            assert_eq!(format!("{s:?}"), "QuotedStatusAnswer([redacted])");
            let json = serde_json::to_vec(&m).unwrap();
            assert_eq!(
                serde_json::from_slice::<crate::model::message::Message>(&json).unwrap(),
                m
            );
            let mut old = serde_json::to_value(&m).unwrap();
            old.as_object_mut().unwrap().remove("quoted_status");
            let restored: crate::model::message::Message =
                serde_json::from_value(old.clone()).unwrap();
            assert!(restored.quoted_status.is_none());
            assert_eq!(serde_json::to_value(restored).unwrap(), old);
            let super::super::MessageContent::Text {
                quoted: Some(q), ..
            } = m.content
            else {
                panic!()
            };
            assert_eq!(q.key.id.as_str(), "TARGET");
        }
        assert!(matches!(
            event(b"fixture", &node(), &raw),
            SyncEvent::UnsupportedMessage(_)
        ));
    }
    #[test]
    fn status_quote_presence_owner_and_preview_checks() {
        let mut a = fixture().status.unwrap();
        let wire = |a: &Answer| {
            let mut raw = vec![0xea, 6];
            a.encode_length_delimited(&mut raw).unwrap();
            raw
        };
        a.thumbnail = bytes::Bytes::from_static(b"bad");
        a.text = Some(String::new());
        a.kind = None;
        let s = decode(&wire(&a), None).unwrap();
        assert_eq!(s.original.from_account, Some(true));
        assert!(s.original.participant.is_none() && s.thumbnail.is_none());
        assert!(decode(&wire(&a).repeat(2), None).is_none());
        a.text = None;
        assert!(decode(&wire(&a), None).is_none());
        a.text = Some("answer".into());
        a.original.as_mut().unwrap().from_me = false;
        assert!(decode(&wire(&a), None).is_none());
        a.original.as_mut().unwrap().from_me = true;
        a.original.as_mut().unwrap().remote = Some("1@lid".into());
        assert!(decode(&wire(&a), None).is_none());
        a.original = None;
        assert!(decode(&wire(&a), None).is_none());
    }
}

#[cfg(test)]
mod policy_tests {
    use super::*;
    use crate::{
        binary::Node,
        model::ids::{AccountId, EventCursor},
        store::{ConsumerId, MasterKey, OpenOptions, ProtocolStore, StaticKeySource},
        sync::SyncEvent,
        transport::{abprops, actions, quotes::reply_payload},
    };

    #[test]
    fn status_quote_settled_flag_uses_target_direction_and_survives_restart() {
        let dir = tempfile::tempdir().unwrap();
        let open = |create| {
            ProtocolStore::open(OpenOptions {
                path: dir.path().join("status-policy.redb"),
                account_id: AccountId::new("status-policy").unwrap(),
                key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                    [3; 32],
                ))),
                create,
            })
            .unwrap()
        };
        let store = open(true);
        let me = Jid::parse("3@lid").unwrap();
        let peer = Jid::parse("15555550100@s.whatsapp.net").unwrap();
        let node = Node::new("message")
            .attr("from", me.with_device(2))
            .attr("recipient", peer.clone())
            .attr("id", "sent");
        let payload = |target: &str, from_me: bool| {
            let mut log = tests::fixture();
            log.status
                .as_mut()
                .unwrap()
                .original
                .as_mut()
                .unwrap()
                .from_me = from_me;
            reply_payload("reply", "TARGET", target, log.encode_to_vec())
        };
        let outgoing = |store: &ProtocolStore, target: &str, flag: bool| {
            let Some(SyncEvent::NewMessage(m)) = store
                .write(|tx| {
                    super::super::own_device_message(
                        tx,
                        b"sent",
                        &peer,
                        &node,
                        &payload(target, flag),
                        std::slice::from_ref(&me),
                    )
                })
                .unwrap()
            else {
                panic!()
            };
            m.quoted_status.map(|v| v.original)
        };
        let id = abprops::queue(&store).unwrap();
        assert!(outgoing(&store, "4@lid", false).is_none());
        let settle = |store: &ProtocolStore, id: &str, value: &str| {
            actions::reserve_pending(store).unwrap();
            let prop = Node::new("prop")
                .attr("config_code", "36225")
                .attr("config_value", value.to_owned());
            let props = Node::new("props").attr("hash", "h").children(vec![prop]);
            assert!(
                actions::record_reply(
                    store,
                    &Node::new("iq")
                        .attr("type", "result")
                        .attr("id", id.to_owned())
                        .children(vec![props])
                )
                .unwrap()
            );
        };
        settle(&store, &id, "0");
        drop(store);
        let store = open(false);
        for (target, flag, expected) in [
            ("4@lid", false, true),
            ("4@lid", true, false),
            ("3@lid", false, false),
            ("3@lid", true, true),
        ] {
            let original = outgoing(&store, target, flag).unwrap();
            assert_eq!(original.from_account, Some(expected));
            assert_eq!(original.participant.as_deref(), Some(target));
        }
        let incoming = super::super::tests::group_node();
        store
            .write(|tx| {
                super::super::publish(tx, b"status-policy", &incoming, &payload("4@lid", true))
            })
            .unwrap();
        let batch = store
            .read_events(&ConsumerId::new("test").unwrap(), EventCursor::START, 20)
            .unwrap();
        assert!(batch.events.iter().any(|e|matches!(&e.event,SyncEvent::NewMessage(m) if m.quoted_status.as_ref().unwrap().original.participant.as_deref()==Some("4@lid"))));
        let id = abprops::queue_forced(&store).unwrap().unwrap();
        settle(&store, &id, "1");
        assert!(outgoing(&store, "4@lid", false).is_none());
        assert!(
            outgoing(&store, "4@lid", true)
                .unwrap()
                .participant
                .is_none()
        );
    }
}
