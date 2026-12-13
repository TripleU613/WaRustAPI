//! Incoming subset of Android 2.26.43.72 0kh.A08 -> A8u.A06 -> 1tj.A0O.
use super::{Jid, StatusReference};
use crate::{
    Result,
    model::ids::EventId,
    store::{Table, WriteTx},
    transport::{group_inbox, inbox},
};
use serde_json::Value;

// F2a.A01 strips only when the first marker starts after index zero.
fn base_id(raw: &str) -> &str {
    match raw.split_once("__part__") {
        Some((prefix, _)) if !prefix.is_empty() => prefix,
        _ => raw,
    }
}

pub(super) fn original_event(
    tx: &WriteTx<'_>,
    original: &StatusReference,
) -> Result<Option<EventId>> {
    if original.from_account != Some(false) {
        return Ok(None);
    }
    let Some(expected) = original
        .participant
        .as_deref()
        .and_then(|s| Jid::parse(s).ok())
    else {
        return Ok(None);
    };
    let id = base_id(original.id.as_str());
    // The local inbox key alone does not authenticate the status author.
    let key = format!("received:status@broadcast:{id}");
    let Some(marker) = tx.get_json::<Value>(Table::Inbox, key.as_bytes(), 1)? else {
        return Ok(None);
    };
    if marker["kind"] != "new_message" {
        return Ok(None);
    }
    let Some(saved) = tx.get_json::<Value>(Table::Checkpoints, key.as_bytes(), 1)? else {
        return Ok(None);
    };
    if saved["status"] != "decrypted" || (saved["route"].is_null() && saved["capture"].is_null()) {
        return Ok(None);
    }
    let node = group_inbox::route(&saved, &mut |k| tx.get(Table::Checkpoints, k, 1))?;
    let Some((chat, sender)) = inbox::sender_key_chat(&node) else {
        return Ok(None);
    };
    if node.description != "message"
        || node.get_attr("id").and_then(|v| v.as_text()) != Some(id)
        || chat.to_string() != "status@broadcast"
        || sender.to_non_ad() != expected.to_non_ad()
    {
        return Ok(None);
    }
    Ok(serde_json::from_value(marker["event_id"].clone()).ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        binary::{Encoder, TokenDictionary},
        model::ids::{AccountId, EventCursor},
        store::{ConsumerId, MasterKey, OpenOptions, ProtocolStore, StaticKeySource},
        sync::SyncEvent,
        transport::{
            inbox_events::{
                publish,
                tests::{group_node, node},
            },
            quotes::reply_payload,
        },
    };
    use prost::Message;
    #[test]
    fn status_quote_part_key() {
        assert_eq!(base_id("id__part__2__part__3"), "id");
        assert_eq!(base_id("__part__a__part__2"), "__part__a__part__2");
        assert_eq!(base_id("id__part__"), "id");
        assert_eq!(base_id("id"), "id");
    }
    #[test]
    fn status_quote_requires_saved_sender_and_preserves_wire_id() {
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
        let mut env = super::super::tests::fixture();
        let raw = "fixture__part__2";
        env.status.as_mut().unwrap().original.as_mut().unwrap().id = raw.into();
        let payload = reply_payload("reply", "TARGET", "4@lid", env.encode_to_vec());
        store
            .write(|tx| {
                tx.put_json(
                    Table::Checkpoints,
                    key,
                    1,
                    &serde_json::json!({"status":"decrypted","route":route}),
                )?;
                publish(tx, key, &status, b"\x0a\x04test")?;
                publish(tx, b"reply", &node().attr("id", "reply"), &payload)?;
                publish(
                    tx,
                    b"other",
                    &node().attr("from", "2@lid").attr("id", "other"),
                    &payload,
                )?;
                tx.put_json(
                    Table::Checkpoints,
                    key,
                    1,
                    &serde_json::json!({"status":"consumed","route":route}),
                )?;
                publish(tx, b"late", &node().attr("id", "late"), &payload)
            })
            .unwrap();
        drop(store);
        let batch = open(false)
            .read_events(&ConsumerId::new("test").unwrap(), EventCursor::START, 10)
            .unwrap();
        assert_eq!(batch.events.len(), 4);
        for (index, event) in batch.events.iter().enumerate().skip(1) {
            let SyncEvent::NewMessage(m) = &event.event else {
                panic!()
            };
            let answer = m.quoted_status.as_ref().unwrap();
            assert_eq!(answer.original.id.as_str(), raw);
            assert_eq!(
                answer.original_event_id,
                (index == 1).then_some(batch.events[0].event_id)
            );
        }
    }
}
