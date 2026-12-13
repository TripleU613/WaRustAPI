//! Incoming poster revocation subset of Android 2.26.43.72 FWh.CR9 and Ev6.A01.
use super::{
    ChatId, DeviceAddress, Direction, MessageId, MessageKey, Node, Result, SyncEvent, WriteTx,
    context, stanza_timestamp, status_quote,
};
use crate::{
    model::{
        ids::EventId,
        jid::Jid,
        message::{MessageChange, MessageUpdate},
    },
    store::Table,
    transport::{chat_settings, inbox, status_cleanup},
};

fn target(node: &Node, payload: &[u8]) -> Option<(Jid, Jid, MessageId)> {
    let (chat, actor) = inbox::sender_key_chat(node)?;
    if node.description != "message"
        || chat.to_string() != "status@broadcast"
        || actor.agent != 0
        || node.get_attr("recipient").is_some()
        || !chat_settings::sender_revoke_edit(node)
        || context::root(payload) != Some(12)
    {
        return None;
    }
    // FWh.CR9 checks presence before comparing ECd.A0T (REVOKE = 0).
    let protocol = chat_settings::decode_envelope(payload)?.protocol?;
    let key = protocol.key?;
    if protocol.type_ != Some(0)
        || key.from_me != Some(true)
        || key.remote_jid.as_deref() != Some("status@broadcast")
        || key.participant.is_some_and(|p| !p.is_empty())
    {
        return None;
    }

    DeviceAddress::from_jid(&actor).ok()?;
    Some((chat, actor, MessageId::new(key.id?).ok()?))
}

// Android 2.26.43.72 ADn.A02 inserts type 5 for the authenticated poster
// and parent key. 1vq.A04 checks that pair within the insertion transaction.
fn orphan_key(actor: &Jid, id: &str) -> Vec<u8> {
    format!("{}{}:{id}", status_cleanup::PREFIX, actor.to_non_ad()).into_bytes()
}

pub(super) fn remember_missing(tx: &mut WriteTx<'_>, node: &Node, payload: &[u8]) -> Result<()> {
    let Some((_, actor, id)) = target(node, payload) else {
        return Ok(());
    };
    let raw = id.as_str();
    let base = status_quote::lookup::base_id(raw);
    for candidate in [Some(raw), (base != raw).then_some(base)]
        .into_iter()
        .flatten()
    {
        if tx
            .get(
                Table::Inbox,
                format!("received:status@broadcast:{candidate}").as_bytes(),
                1,
            )?
            .is_some()
        {
            return Ok(());
        }
    }
    status_cleanup::record(tx, &orphan_key(&actor, raw))
}

// 1tj.A0e 01c4..021c skips insertion on a matching revoke tombstone.
pub(super) fn precedes(tx: &WriteTx<'_>, node: &Node, id: &MessageId) -> Result<bool> {
    let Some((chat, actor)) = inbox::sender_key_chat(node) else {
        return Ok(false);
    };
    if chat.to_string() != "status@broadcast" || actor.agent != 0 {
        return Ok(false);
    }
    let raw = id.as_str();
    let base = status_quote::lookup::base_id(raw);
    for candidate in [Some(raw), (base != raw).then_some(base)]
        .into_iter()
        .flatten()
    {
        if status_cleanup::present(tx, &orphan_key(&actor, candidate))? {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn project(
    tx: &WriteTx<'_>,
    node: &Node,
    payload: &[u8],
) -> Result<Option<(SyncEvent, EventId)>> {
    let Some((chat, actor, id)) = target(node, payload) else {
        return Ok(None);
    };
    // Android 2.26.43.72 F17.A03 0124, 027a..02bc checks the base
    // before the exact part. A revoked or mismatched base is still present.
    let base = status_quote::lookup::base_id(id.as_str());
    let id = if base != id.as_str()
        && tx
            .get(
                Table::Inbox,
                format!("received:status@broadcast:{base}").as_bytes(),
                1,
            )?
            .is_some()
    {
        let Ok(base) = MessageId::new(base) else {
            return Ok(None);
        };
        base
    } else {
        id
    };
    // Ev6.A01 checks the original poster. Never take ownership from the wire key.
    let Some((event, sender)) = status_quote::lookup::saved_status(tx, id.as_str(), &actor)? else {
        return Ok(None);
    };
    let (Ok(chat), Ok(sender), Ok(by)) = (
        ChatId::from_jid(&chat),
        DeviceAddress::from_jid(&sender),
        DeviceAddress::from_jid(&actor),
    ) else {
        return Ok(None);
    };
    Ok(Some((
        SyncEvent::MessageUpdated(MessageUpdate {
            key: MessageKey {
                chat,
                sender: Some(sender),
                direction: Direction::Incoming,
                id,
            },
            change: MessageChange::Revoked { by },
            server_timestamp: stanza_timestamp(node),
        }),
        event,
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        binary::{Encoder, TokenDictionary},
        model::{
            ids::{AccountId, EventCursor},
            time::Timestamp,
        },
        store::{ConsumerId, MasterKey, OpenOptions, ProtocolStore, StaticKeySource},
        transport::{
            inbox_events::{publish, tests::group_node},
            reactions,
            status_receipts::recent_status,
        },
    };
    use prost::Message;
    fn open_store(path: &std::path::Path, create: bool) -> ProtocolStore {
        ProtocolStore::open(OpenOptions {
            path: path.join("test.redb"),
            account_id: AccountId::new("test").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([3; 32]))),
            create,
        })
        .unwrap()
    }

    fn revoke_envelope(id: &str) -> chat_settings::Envelope {
        chat_settings::Envelope {
            protocol: Some(chat_settings::ProtocolMessage {
                type_: Some(0),
                key: Some(reactions::Key {
                    remote_jid: Some("status@broadcast".into()),
                    from_me: Some(true),
                    id: Some(id.into()),
                    participant: None,
                }),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn status_revoke_before_post_is_poster_bound_and_durable() {
        let dir = tempfile::tempdir().unwrap();
        let store = open_store(dir.path(), true);
        let status = group_node().attr("from", "status@broadcast");
        let revoke = status.clone().attr("id", "rev").attr("edit", "7");
        let payload = revoke_envelope("fixture").encode_to_vec();
        let rollback: Result<()> = store.write(|tx| {
            assert!(publish(tx, b"rev", &revoke, &payload)?);
            Err(crate::Error::invalid("test", "rollback"))
        });
        assert!(rollback.is_err());
        let id = MessageId::new("fixture").unwrap();
        store
            .write(|tx| {
                assert!(!precedes(tx, &status, &id)?);
                assert!(publish(tx, b"rev", &revoke, &payload)?);
                assert!(!publish(tx, b"rev", &revoke, &payload)?);
                Ok(())
            })
            .unwrap();
        drop(store);
        let store = open_store(dir.path(), false);
        store
            .write(|tx| {
                assert!(!precedes(
                    tx,
                    &status.clone().attr("participant", "2@lid"),
                    &id
                )?);
                assert!(!precedes(tx, &status, &MessageId::new("other")?)?);
                assert!(precedes(tx, &status, &MessageId::new("fixture__part__1")?)?);
                let key = b"received:status@broadcast:fixture";
                assert!(publish(tx, key, &status, b"\x0a\x04test")?);
                assert!(!publish(tx, key, &status, b"\x0a\x04test")?);
                Ok(())
            })
            .unwrap();
        let events = store
            .read_events(&ConsumerId::new("test").unwrap(), EventCursor::START, 10)
            .unwrap();
        assert_eq!(events.events.len(), 2);
        assert!(
            events
                .events
                .iter()
                .all(|e| matches!(e.event, SyncEvent::UnsupportedMessage(_)))
        );
    }

    #[test]
    fn multipart_status_revoke_prefers_base_and_does_not_fall_through_on_replay() {
        let dir = tempfile::tempdir().unwrap();
        let open = |create| open_store(dir.path(), create);
        let store = open(true);
        let status = group_node().attr("from", "status@broadcast");

        let revoke = status.clone().attr("id", "rev").attr("edit", "7");
        let part = "fixture__part__2__part__3";
        let payload = revoke_envelope(part).encode_to_vec();
        store
            .write(|tx| {
                let save = |tx: &mut WriteTx<'_>, id: &str| -> Result<()> {
                    let node = status.clone().attr("id", id);
                    let route = Encoder::new(TokenDictionary::comparison_2_26_37_71())
                        .encode(&node)
                        .unwrap();
                    let key = format!("received:status@broadcast:{id}");
                    tx.put_json(
                        Table::Checkpoints,
                        key.as_bytes(),
                        1,
                        &serde_json::json!({"status":"decrypted","route":route}),
                    )?;
                    assert!(publish(tx, key.as_bytes(), &node, b"\x0a\x04test")?);
                    Ok(())
                };
                save(tx, part)?;
                let Some((SyncEvent::MessageUpdated(update), part_event)) =
                    project(tx, &revoke, &payload)?
                else {
                    panic!()
                };
                assert_eq!(update.key.id.as_str(), part);
                save(tx, "fixture")?;
                let Some((SyncEvent::MessageUpdated(update), base_event)) =
                    project(tx, &revoke, &payload)?
                else {
                    panic!()
                };
                assert_ne!(base_event, part_event);
                assert_eq!(update.key.id.as_str(), "fixture");
                assert!(publish(tx, b"rev", &revoke, &payload)?);
                assert!(project(tx, &revoke, &payload)?.is_none());
                let actor = Jid::parse("15555550100@s.whatsapp.net").unwrap();
                assert_eq!(
                    status_quote::lookup::saved_status(tx, part, &actor)?
                        .unwrap()
                        .0,
                    part_event
                );
                Ok(())
            })
            .unwrap();
    }
    #[test]
    fn recent_page_checks_retained_identity_poster_scope_and_later_clears() {
        use crate::transport::{inbox_events::event, status_receipts::recent_status_page};
        let dir = tempfile::tempdir().unwrap();
        let store = open_store(dir.path(), true);
        let reader = ConsumerId::new("status-view").unwrap();
        let now = Timestamp(124000);
        let post = |actor: &str| {
            event(
                b"fixture",
                &group_node()
                    .attr("from", "status@broadcast")
                    .attr("participant", actor),
                b"\x0a\x04test",
            )
        };
        let original = store
            .append_event(post("15555550100@s.whatsapp.net"))
            .unwrap();
        let SyncEvent::NewMessage(first) = &original.event else {
            panic!()
        };
        let second = store
            .append_event(post("15555550101@s.whatsapp.net"))
            .unwrap();
        let SyncEvent::NewMessage(other) = &second.event else {
            panic!()
        };
        let page = |limit| {
            store
                .read(|tx| recent_status_page(tx, &reader, EventCursor::START, limit, now))
                .unwrap()
        };
        assert_eq!(page(2).messages.len(), 2);
        let mut forged = original.clone();
        forged.event = second.event.clone();
        assert!(
            store
                .read(|tx| Ok(recent_status(tx, &forged, now)?.is_none()))
                .unwrap()
        );
        let mut different = first.key.clone();
        different.direction = Direction::Outgoing;
        store
            .write(|tx| {
                for _ in 0..65 {
                    tx.append_event(SyncEvent::MessageDeleted(different.clone()))?;
                }
                Ok(())
            })
            .unwrap();
        let snapshot = store.read_snapshot().unwrap();
        let mut removed = first.key.clone();
        removed.sender = Some(
            DeviceAddress::from_jid(&Jid::parse("15555550100:2@s.whatsapp.net").unwrap()).unwrap(),
        );
        store
            .append_event(SyncEvent::MessageDeleted(removed))
            .unwrap();
        assert!(recent_status(&snapshot, &original, now).unwrap().is_some());
        drop(snapshot);
        let result = page(1);
        assert_eq!((result.scanned, result.has_more), (1, true));
        assert!(result.messages.is_empty());
        assert_eq!(page(2).messages.as_slice(), std::slice::from_ref(other));
        assert!(
            store
                .read(|tx| Ok(recent_status(tx, &original, now)?.is_none()))
                .unwrap()
        );
        store
            .append_event(SyncEvent::ChatCleared {
                chat: first.key.chat.clone(),
                cleared_at: now,
            })
            .unwrap();
        store
            .append_event(post("15555550102@s.whatsapp.net"))
            .unwrap();
        assert!(page(2).messages.is_empty());
        assert_eq!(page(100).messages.len(), 1);
        assert_eq!(store.consumer_cursor(&reader).unwrap(), EventCursor::START);
        store.write(|tx| tx.bump_generation()).unwrap();
        assert!(page(100).messages.is_empty());
    }

    #[test]
    fn status_revoke_is_atomic_poster_bound_and_cross_page() {
        let dir = tempfile::tempdir().unwrap();
        let open = |create| open_store(dir.path(), create);
        let store = open(true);
        let status = group_node().attr("from", "status@broadcast");
        let key = b"received:status@broadcast:fixture";
        let route = Encoder::new(TokenDictionary::comparison_2_26_37_71())
            .encode(&status)
            .unwrap();
        let revoke = status.clone().attr("id", "rev").attr("edit", "7");
        let mut env = revoke_envelope("fixture");
        let bytes = env.encode_to_vec();
        store
            .write(|tx| {
                assert!(project(tx, &revoke, &bytes)?.is_none());
                tx.put_json(
                    Table::Checkpoints,
                    key,
                    1,
                    &serde_json::json!({"status":"decrypted","route":route}),
                )?;
                assert!(publish(tx, key, &status, b"\x0a\x04test")?);
                for bad in [
                    revoke.clone().attr("participant", "2@lid"),
                    revoke.clone().attr("edit", "8"),
                    revoke.clone().attr("from", "123@g.us"),
                ] {
                    assert!(project(tx, &bad, &bytes)?.is_none());
                }
                env.protocol.as_mut().unwrap().type_ = None;
                assert!(project(tx, &revoke, &env.encode_to_vec())?.is_none());
                env.protocol.as_mut().unwrap().type_ = Some(0);
                env.protocol.as_mut().unwrap().key.as_mut().unwrap().from_me = Some(false);
                assert!(project(tx, &revoke, &env.encode_to_vec())?.is_none());
                Ok(())
            })
            .unwrap();
        let consumer = ConsumerId::new("test").unwrap();
        let page = store.read_events(&consumer, EventCursor::START, 1).unwrap();
        let visible = |store: &ProtocolStore| {
            store
                .read(|tx| Ok(recent_status(tx, &page.events[0], Timestamp(124000))?.is_some()))
                .unwrap()
        };
        assert!(visible(&store));
        let rollback: Result<()> = store.write(|tx| {
            assert!(publish(tx, b"rev", &revoke, &bytes)?);
            Err(crate::Error::invalid("test", "rollback"))
        });
        assert!(rollback.is_err());
        assert!(visible(&store));
        store
            .write(|tx| {
                assert!(publish(tx, b"rev", &revoke, &bytes)?);
                assert!(!publish(tx, b"rev", &revoke, &bytes)?);
                Ok(())
            })
            .unwrap();
        drop(store);
        let store = open(false);
        assert!(!visible(&store));
        let all = store
            .read_events(&consumer, EventCursor::START, 10)
            .unwrap();
        assert_eq!(all.events.len(), 2);
        let SyncEvent::NewMessage(original) = &all.events[0].event else {
            panic!()
        };
        let SyncEvent::MessageUpdated(update) = &all.events[1].event else {
            panic!()
        };
        assert_eq!(original.key, update.key);
        assert!(
            matches!(&update.change,MessageChange::Revoked{by} if Some(by)==original.key.sender.as_ref())
        );
    }
}
