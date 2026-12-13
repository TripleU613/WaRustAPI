//! Incoming single-post subset of Android 2.26.43.72 FWh.CR9 and Ev6.A01.
use super::{
    ChatId, DeviceAddress, Direction, MessageId, MessageKey, Node, Result, SyncEvent, WriteTx,
    context, stanza_timestamp, status_quote,
};
use crate::{
    model::{
        ids::EventId,
        message::{MessageChange, MessageUpdate},
    },
    transport::{chat_settings, inbox},
};

pub(super) fn project(
    tx: &WriteTx<'_>,
    node: &Node,
    payload: &[u8],
) -> Result<Option<(SyncEvent, EventId)>> {
    let Some((chat, actor)) = inbox::sender_key_chat(node) else {
        return Ok(None);
    };
    if node.description != "message"
        || chat.to_string() != "status@broadcast"
        || actor.agent != 0
        || node.get_attr("recipient").is_some()
        || !chat_settings::sender_revoke_edit(node)
        || context::root(payload) != Some(12)
    {
        return Ok(None);
    }
    // FWh.CR9 checks presence before comparing ECd.A0T (REVOKE = 0).
    let Some(protocol) = chat_settings::decode_envelope(payload).and_then(|p| p.protocol) else {
        return Ok(None);
    };
    let Some(key) = protocol.key else {
        return Ok(None);
    };
    if protocol.type_ != Some(0)
        || key.from_me != Some(true)
        || key.remote_jid.as_deref() != Some("status@broadcast")
        || key.participant.is_some_and(|p| !p.is_empty())
    {
        return Ok(None);
    }
    let Some(id) = key.id.and_then(|v| MessageId::new(v).ok()) else {
        return Ok(None);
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
        store::{ConsumerId, MasterKey, OpenOptions, ProtocolStore, StaticKeySource, Table},
        transport::{
            inbox_events::{publish, tests::group_node},
            reactions,
            status_receipts::recent_status,
        },
    };
    use prost::Message;
    #[test]
    fn status_revoke_is_atomic_poster_bound_and_cross_page() {
        let dir = tempfile::tempdir().unwrap();
        let open = |create| {
            ProtocolStore::open(OpenOptions {
                path: dir.path().join("test.redb"),
                account_id: AccountId::new("test").unwrap(),
                key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                    [3; 32],
                ))),
                create,
            })
            .unwrap()
        };
        let store = open(true);
        let status = group_node().attr("from", "status@broadcast");
        let key = b"received:status@broadcast:fixture";
        let route = Encoder::new(TokenDictionary::comparison_2_26_37_71())
            .encode(&status)
            .unwrap();
        let revoke = status.clone().attr("id", "rev").attr("edit", "7");
        let mut env = chat_settings::Envelope {
            protocol: Some(chat_settings::ProtocolMessage {
                type_: Some(0),
                key: Some(reactions::Key {
                    remote_jid: Some("status@broadcast".into()),
                    from_me: Some(true),
                    id: Some("fixture".into()),
                    participant: None,
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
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
