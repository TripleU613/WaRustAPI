//! APK 2.26.43.72 FPJ.CR7 and FPZ.CR7. A request never grants location access.
//! FPH.CR7 uses the same context-only shape for a phone number request.
use super::{
    ChatId, Direction, MessageContent, MessageId, MessageKey, Node, SharedContext, chat_and_sender,
};
use crate::model::{jid::Jid, message::LocationCancellation};
use prost::Message;

// DiW.dynamicMethod, DY7.dynamicMethod 003e, DdO.dynamicMethod 0046.
#[derive(Message)]
struct Envelope {
    // DiW.54 -> DY8.dynamicMethod 003e. FPH.CR7 checks presence only.
    #[prost(message, optional, tag = "54")]
    phone: Option<Request>,
    #[prost(message, optional, tag = "136")]
    request: Option<Request>,
    #[prost(message, optional, tag = "138")]
    update: Option<Update>,
}
#[derive(Message)]
struct Request {
    #[prost(message, optional, tag = "1")]
    context: Option<SharedContext>,
}
#[derive(Message)]
struct Update {
    #[prost(message, optional, tag = "1")]
    key: Option<Target>,
    #[prost(int32, tag = "2")]
    kind: i32,
    #[prost(int64, optional, tag = "3")]
    timestamp: Option<i64>,
}

// DiT.dynamicMethod 005c. These are sender claims, never a local row selector.
#[derive(Message)]
struct Target {
    #[prost(string, optional, tag = "1")]
    remote: Option<String>,
    #[prost(bool, optional, tag = "2")]
    from_me: Option<bool>,
    #[prost(string, optional, tag = "3")]
    id: Option<String>,
    #[prost(string, optional, tag = "4")]
    participant: Option<String>,
}

// 2.26.43.72 FPZ.CR7 passes false for both flags. DxC.A00 0016..0036,
// 00b4..00bc keeps the envelope chat except for the status singleton.
// DBf.A0P builds the key from chat, ID and authorship, without a device.
pub(super) fn resolve(c: &mut LocationCancellation, chat: &ChatId, actor: Direction) {
    let chat = c
        .remote_jid
        .as_deref()
        .filter(|remote| *remote == "status@broadcast")
        .and_then(|remote| Jid::parse(remote).ok())
        .and_then(|jid| ChatId::from_jid(&jid).ok())
        .unwrap_or_else(|| chat.clone());
    // DxC.A00 005a..00b4. DiT.fromMe defaults to false on the wire.
    let direction = if c.from_me.unwrap_or(false) == (actor == Direction::Outgoing) {
        Direction::Outgoing
    } else {
        Direction::Incoming
    };
    c.target = Some(Box::new(MessageKey {
        chat,
        direction,
        id: c.id.clone(),
        sender: None,
    }));
}

// Android 2.26.43.72 1tf.A00 looks up the parent key. DjZ.C9N
// 0020..0040 requires type 0x96 and matching fromMe on the two rows.
pub(super) fn link(tx: &super::WriteTx<'_>, message: &mut super::Message) -> crate::Result<()> {
    let MessageContent::LocationRequestCancelled(c) = &mut message.content else {
        return Ok(());
    };
    let Some(target) = c.target.as_deref() else {
        return Ok(());
    };
    if !matches!(target.chat, ChatId::Direct(_))
        || target.chat != message.key.chat
        || target.direction != message.key.direction
        || target.id == message.key.id
    {
        return Ok(());
    }
    let chat = target.chat.jid();
    let outgoing = target.direction == Direction::Outgoing;
    let prefix = if outgoing { "received-own" } else { "received" };
    let id = target.id.as_str();
    let stored;
    let chat = if !outgoing && chat.server == crate::model::jid::Server::Lid {
        let Some(found) = super::super::inbox::referenced_direct_chat(tx, chat, id)? else {
            return Ok(());
        };
        stored = found;
        &stored
    } else {
        chat
    };
    let key = format!("{prefix}:{chat}:{id}");
    let Some(marker) = tx.get_json::<serde_json::Value>(super::Table::Inbox, key.as_bytes(), 1)?
    else {
        return Ok(());
    };
    if marker["kind"] != "new_message" {
        return Ok(());
    }
    let Some(raw) = super::parent::load(tx, chat, chat, id, outgoing)? else {
        return Ok(());
    };
    // DiW field 136 is the request, distinct from phone requests and pins.
    if super::context::root(&raw) == Some(136)
        && Envelope::decode(raw.as_slice()).is_ok_and(|e| e.request.is_some())
    {
        c.request_event_id = serde_json::from_value(marker["event_id"].clone()).ok();
    }
    Ok(())
}

pub(super) fn decode(
    key: &[u8],
    node: &Node,
    payload: &[u8],
    fields: &[u32],
    own: &[Jid],
) -> Option<(MessageContent, Option<u32>)> {
    let mut roots = fields.iter().copied().filter(|n| *n != 35);
    if !matches!(roots.next(), Some(54 | 136 | 138)) || roots.next().is_some() {
        return None;
    }
    let envelope = Envelope::decode(payload).ok()?;
    let phone = envelope.phone.is_some();
    if let Some(request) = envelope.phone.or(envelope.request) {
        let (quoted, expiration) = request
            .context
            .unwrap_or_default()
            .resolve(key, node, own)?;
        let content = if phone {
            MessageContent::PhoneNumberRequest { quoted }
        } else {
            MessageContent::LocationRequest { quoted }
        };
        return Some((content, expiration));
    }
    let update = envelope.update?;
    // FPZ.CR7 0032..0096, E9o.forNumber(1) = A01 (CANCEL).
    let (chat, _) = chat_and_sender(key, node)?;
    if update.kind != 1 || !chat.jid().is_user_like() {
        return None;
    }
    let target = update.key?;
    let mut cancellation = LocationCancellation {
        request_event_id: None,
        target: None,
        id: MessageId::new(target.id?).ok()?,
        from_me: target.from_me,
        remote_jid: target.remote,
        participant: target.participant,
        sender_timestamp_ms: update.timestamp?,
    };
    resolve(&mut cancellation, &chat, Direction::Incoming);
    Some((MessageContent::LocationRequestCancelled(cancellation), None))
}

#[cfg(test)]
mod tests {
    use super::super::{
        SyncEvent, event,
        tests::{group_node, node},
    };
    use super::*;

    #[test]
    fn location_request_link_requires_saved_request_and_matching_direction() {
        use crate::{
            binary::{Encoder, TokenDictionary},
            model::ids::{AccountId, EventCursor},
            store::{ConsumerId, MasterKey, OpenOptions, ProtocolStore, StaticKeySource, Table},
            transport::inbox_events::publish,
        };
        let dir = tempfile::tempdir().unwrap();
        let open = |create| {
            ProtocolStore::open(OpenOptions {
                path: dir.path().join("location.redb"),
                account_id: AccountId::new("test").unwrap(),
                key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                    [4; 32],
                ))),
                create,
            })
            .unwrap()
        };
        let store = open(true);
        let cancel = b"\xd2\x08\x0b\x0a\x05\x10\x01\x1a\x01Q\x10\x01\x18\x00";
        let request = node().attr("id", "Q");
        let parent = b"received:15555550100@s.whatsapp.net:Q";
        let route = Encoder::new(TokenDictionary::comparison_2_26_37_71())
            .encode(&request)
            .unwrap();
        store
            .write(|tx| {
                let send = |tx: &mut super::super::WriteTx<'_>, id: &str, n: Node, raw: &[u8]| {
                    publish(tx, id.as_bytes(), &n.attr("id", id), raw)
                };
                assert!(send(tx, "missing", node(), cancel)?);
                let set = |tx: &mut super::super::WriteTx<'_>, status: &str, raw: &[u8]| {
                    tx.put_json(
                        Table::Checkpoints,
                        parent,
                        1,
                        &serde_json::json!({"status":status,"route":route,"protobuf":raw}),
                    )
                };
                set(tx, "decrypted", b"\xc2\x08\x00")?;
                assert!(publish(tx, parent, &request, b"\xc2\x08\x00")?);
                assert!(send(tx, "match", node(), cancel)?);
                assert!(!send(tx, "match", node(), cancel)?);
                assert!(send(tx, "different", node().attr("from", "2@lid"), cancel)?);
                assert!(send(
                    tx,
                    "opposite",
                    node(),
                    b"\xd2\x08\x09\x0a\x03\x1a\x01Q\x10\x01\x18\x00"
                )?);
                set(tx, "decrypted", b"\xb2\x03\x00")?;
                assert!(send(tx, "phone", node(), cancel)?);
                set(tx, "cleared", &[])?;
                assert!(send(tx, "cleared", node(), cancel)?);
                let lid = node().attr("from", "2@lid");
                let legacy = lid
                    .clone()
                    .attr("sender_pn", "15555550100@s.whatsapp.net")
                    .attr("id", "Q");
                let row = serde_json::json!({"status":"decrypted","route":
                    Encoder::new(TokenDictionary::comparison_2_26_37_71()).encode(&legacy).unwrap(),
                    "protobuf":[194,8,0]});
                tx.put_json(Table::Checkpoints, parent, 1, &row)?;
                assert!(send(tx, "unmapped", lid.clone(), cancel)?);
                tx.put_json(
                    Table::Checkpoints,
                    b"authenticated-lid:2@lid",
                    1,
                    &Jid::parse("15555550100@s.whatsapp.net").unwrap(),
                )?;
                set(tx, "decrypted", b"\xc2\x08\x00")?;
                assert!(send(tx, "wrong-route", lid.clone(), cancel)?);
                tx.put_json(
                    Table::Checkpoints,
                    parent,
                    1,
                    &serde_json::json!({"status":"decrypted"}),
                )?;
                assert!(send(tx, "missing-proof", lid.clone(), cancel)?);
                tx.put_json(Table::Checkpoints, parent, 1, &row)?;
                assert!(send(tx, "legacy", lid.clone(), cancel)?);
                tx.put_json(Table::Checkpoints, b"received:2@lid:Q", 1, &row)?;
                assert!(send(tx, "ambiguous", lid, cancel)?);
                Ok(())
            })
            .unwrap();
        drop(store);
        let store = open(false);
        let batch = store
            .read_events(&ConsumerId::new("test").unwrap(), EventCursor::START, 16)
            .unwrap();
        assert_eq!(batch.events.len(), 12);
        for (i, e) in batch.events.iter().enumerate() {
            let SyncEvent::NewMessage(m) = &e.event else {
                panic!()
            };
            if i == 1 {
                assert!(matches!(m.content, MessageContent::LocationRequest { .. }));
                continue;
            }
            let MessageContent::LocationRequestCancelled(c) = &m.content else {
                panic!()
            };
            assert_eq!(
                c.request_event_id,
                (matches!(i, 2 | 10)).then_some(batch.events[1].event_id)
            );
            assert_eq!(
                serde_json::to_value(c)
                    .unwrap()
                    .get("request_event_id")
                    .is_some(),
                matches!(i, 2 | 10)
            );
        }
    }

    #[test]
    fn phone_request_presence_context_and_invalid_roots() {
        // field 54, wire type 2. Empty DY8 still sets DiW.bitField1_ 0x400.
        for n in [node(), group_node()] {
            for raw in [&b"\xb2\x03\x00"[..], b"\x9a\x02\x00\xb2\x03\x00"] {
                let SyncEvent::NewMessage(m) = event(b"fixture", &n, raw) else {
                    panic!()
                };
                assert!(matches!(
                    m.content,
                    MessageContent::PhoneNumberRequest { quoted: None }
                ));
                assert_eq!(
                    serde_json::to_value(&m.content).unwrap(),
                    serde_json::json!({"PhoneNumberRequest":{"quoted":null}})
                );
            }
        }
        let SyncEvent::NewMessage(m) = event(b"fixture", &node(), b"\xb2\x03\x05\x0a\x03\x0a\x01Q")
        else {
            panic!()
        };
        assert!(
            matches!(m.content,MessageContent::PhoneNumberRequest{quoted:Some(q)} if q.key.id.as_str()=="Q")
        );
        for raw in [
            &b"\xb2\x03\x05\x0a\x03\xc8\x01\x01"[..],
            b"\xb2\x03\x00\xb2\x03\x00",
            b"\xb2\x03\x00\xc2\x08\x00",
            b"\xb2\x03\x00\x0a\x01x",
            b"\xb2\x03\x02\x0a\x01",
            b"\xb0\x03\x01",
        ] {
            assert!(matches!(
                event(b"fixture", &node(), raw),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
    }

    #[test]
    fn location_request_presence_quote_expiry_and_mixed_roots() {
        for n in [node(), group_node()] {
            let SyncEvent::NewMessage(m) = event(b"fixture", &n, b"\xc2\x08\x00") else {
                panic!()
            };
            assert!(matches!(
                m.content,
                MessageContent::LocationRequest { quoted: None }
            ));
        }
        let SyncEvent::NewMessage(m) = event(b"fixture", &node(), b"\xc2\x08\x05\x0a\x03\x0a\x01Q")
        else {
            panic!()
        };
        assert!(
            matches!(m.content,MessageContent::LocationRequest{quoted:Some(q)} if q.key.id.as_str()=="Q")
        );
        for raw in [
            &b"\xc2\x08\x05\x0a\x03\xc8\x01\x01"[..],
            b"\xc2\x08\x00\xc2\x08\x00",
            b"\xc2\x08\x00\xd2\x08\x00",
            b"\xc2\x08\x00\x0a\x01x",
            b"\xc2\x08\x02\x0a\x01",
        ] {
            assert!(matches!(
                event(b"fixture", &node(), raw),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
    }

    #[test]
    fn location_request_cancel_requires_direct_key_timestamp_and_cancel_enum() {
        let literal = b"\xd2\x08\x09\x0a\x03\x1a\x01Q\x10\x01\x18\x00";
        let SyncEvent::NewMessage(m) = event(b"fixture", &node(), literal) else {
            panic!()
        };
        let MessageContent::LocationRequestCancelled(c) = m.content else {
            panic!()
        };
        assert_eq!(c.id.as_str(), "Q");
        assert_eq!(c.sender_timestamp_ms, 0);
        assert_eq!(c.from_me, None);
        assert!(matches!(
            event(b"fixture", &group_node(), literal),
            SyncEvent::UnsupportedMessage(_)
        ));
        for raw in [
            &b"\xd2\x08\x07\x0a\x03\x1a\x01Q\x10\x01"[..],
            b"\xd2\x08\x04\x10\x01\x18\x00",
            b"\xd2\x08\x08\x0a\x02\x1a\x00\x10\x01\x18\x00",
            b"\xd2\x08\x09\x0a\x03\x1a\x01Q\x10\x02\x18\x00",
            b"\xd2\x08\x07\x0a\x03\x1a\x01Q\x18\x00",
        ] {
            assert!(matches!(
                event(b"fixture", &node(), raw),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
    }

    #[test]
    fn location_request_target_uses_sender_perspective_and_status_exception() {
        for (from_me, incoming, synced) in [
            (None, Direction::Outgoing, Direction::Incoming),
            (Some(false), Direction::Outgoing, Direction::Incoming),
            (Some(true), Direction::Incoming, Direction::Outgoing),
        ] {
            for remote in [
                None,
                Some("other@lid"),
                Some("1@broadcast"),
                Some("status@broadcast"),
            ] {
                let payload = Envelope {
                    phone: None,
                    request: None,
                    update: Some(Update {
                        key: Some(Target {
                            remote: remote.map(str::to_owned),
                            from_me,
                            id: Some("Q".into()),
                            participant: None,
                        }),
                        kind: 1,
                        timestamp: Some(0),
                    }),
                }
                .encode_to_vec();
                let SyncEvent::NewMessage(m) = event(b"fixture", &node(), &payload) else {
                    panic!()
                };
                let MessageContent::LocationRequestCancelled(mut c) = m.content else {
                    panic!()
                };
                let expected = if remote == Some("status@broadcast") {
                    "status@broadcast"
                } else {
                    "15555550100@s.whatsapp.net"
                };
                for (actor, wanted) in [
                    (Direction::Incoming, incoming),
                    (Direction::Outgoing, synced),
                ] {
                    if actor == Direction::Outgoing {
                        resolve(&mut c, &m.key.chat, actor);
                    }
                    let target = c.target.as_deref().unwrap();
                    assert_eq!(target.direction, wanted);
                    assert_eq!(target.id.as_str(), "Q");
                    assert_eq!(target.chat.jid().to_string(), expected);
                    assert!(target.sender.is_none());
                }
                let mut legacy = serde_json::to_value(&c).unwrap();
                legacy.as_object_mut().unwrap().remove("target");
                let old: LocationCancellation = serde_json::from_value(legacy.clone()).unwrap();
                assert!(old.target.is_none());
                assert_eq!(serde_json::to_value(old).unwrap(), legacy);
            }
        }
    }

    #[test]
    fn location_request_cancel_keeps_private_claims_separate_from_chat() {
        let payload = Envelope {
            phone: None,
            request: None,
            update: Some(Update {
                key: Some(Target {
                    remote: Some("other@lid".into()),
                    participant: Some("author".into()),
                    id: Some("parent".into()),
                    from_me: Some(false),
                }),
                kind: 1,
                timestamp: Some(-1),
            }),
        }
        .encode_to_vec();
        let SyncEvent::NewMessage(m) = event(b"fixture", &node(), &payload) else {
            panic!()
        };
        assert_eq!(m.key.chat.jid().to_string(), "15555550100@s.whatsapp.net");
        let json = serde_json::to_vec(&m.content).unwrap();
        assert_eq!(
            serde_json::from_slice::<MessageContent>(&json).unwrap(),
            m.content
        );
        let MessageContent::LocationRequestCancelled(c) = m.content else {
            panic!()
        };
        assert_eq!(c.sender_timestamp_ms, -1);
        assert_eq!(c.from_me, Some(false));
        assert_eq!(c.remote_jid.as_deref(), Some("other@lid"));
        assert_eq!(c.participant.as_deref(), Some("author"));
        assert_eq!(format!("{c:?}"), "LocationCancellation([redacted])");
    }
}
