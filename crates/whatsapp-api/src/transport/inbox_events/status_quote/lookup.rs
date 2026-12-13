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

// Android 2.26.43.72 A8u.A01 -> 0Ws.A0H/A0G compares user identities
// in the LID namespace. Both endpoints are known here, so check the exact
// authenticated pair without scanning unrelated checkpoints.
fn same_author(tx: &WriteTx<'_>, saved: &Jid, quoted: &Jid) -> Result<bool> {
    use crate::model::jid::Server;
    let saved = saved.to_non_ad();
    let quoted = quoted.to_non_ad();
    if saved == quoted {
        return Ok(true);
    }
    let (lid, phone) = match (&saved.server, &quoted.server) {
        (Server::Lid, Server::User) => (saved, quoted),
        (Server::User, Server::Lid) => (quoted, saved),
        _ => return Ok(false),
    };
    let key = format!("authenticated-lid:{lid}");
    Ok(tx.get_json::<Jid>(Table::Checkpoints, key.as_bytes(), 1)? == Some(phone))
}

pub(in crate::transport::inbox_events) fn original_event(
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
        || !same_author(tx, &sender, &expected)?
    {
        return Ok(None);
    }
    Ok(serde_json::from_value(marker["event_id"].clone()).ok())
}

// Android 2.26.43.72 FOp.CR7 00dc..00f8 uses the self sender for
// account-owned keys. The comparison CLI stores these posts under a private
// request key, with no incoming journal row. Never return that private key.
pub(in crate::transport::inbox_events) fn own_post(
    tx: &WriteTx<'_>,
    original: &StatusReference,
) -> Result<Option<crate::model::ids::MessageId>> {
    use crate::transport::{group_receipts, receipts};
    if original.from_account != Some(true) {
        return Ok(None);
    }
    let id = base_id(original.id.as_str());
    // messaging::new_message_id emits exactly 16 bytes in uppercase hex.
    if id.len() != 32
        || !id
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_lowercase())
    {
        return Ok(None);
    }
    // Ignore large wire and device arrays on unrelated sends.
    #[derive(serde::Deserialize)]
    struct Header {
        wire_id: Option<String>,
        chat: Option<String>,
        status: Option<String>,
    }
    #[derive(serde::Deserialize)]
    struct Frame {
        wire: Option<Vec<u8>>,
    }
    let mut cursor = None;
    let mut found = false;
    loop {
        let page = tx.checkpoint_keys_after(b"message:", cursor.as_deref(), 256)?;
        if page.is_empty() {
            break;
        }
        cursor = page.last().cloned();
        for key in page {
            if !key.ends_with(b":send") {
                continue;
            }
            let Some(bytes) = tx.get(Table::Checkpoints, &key, 1)? else {
                continue;
            };
            let Ok(header) = serde_json::from_slice::<Header>(&bytes) else {
                continue;
            };
            if header.wire_id.as_deref() != Some(id)
                || header.chat.as_deref() != Some("status@broadcast")
            {
                continue;
            }
            if found || header.status.as_deref() != Some("server_acknowledged") {
                return Ok(None);
            }
            let Some(node) = serde_json::from_slice::<Frame>(&bytes)
                .ok()
                .and_then(|frame| frame.wire)
                .and_then(|wire| group_receipts::decode_wire(&wire).ok())
            else {
                return Ok(None);
            };
            if node.description != "message"
                || node.get_attr("id").and_then(|v| v.as_text()) != Some(id)
                || receipts::jid(&node, "to").is_none_or(|j| j.to_string() != "status@broadcast")
            {
                return Ok(None);
            }
            found = true;
        }
    }
    if found {
        Ok(Some(crate::model::ids::MessageId::new(id)?))
    } else {
        Ok(None)
    }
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
    fn status_quote_own_post_requires_unique_acknowledged_status_route() {
        use crate::{binary::Node, model::ids::MessageId};
        let dir = tempfile::tempdir().unwrap();
        let store = ProtocolStore::open(OpenOptions {
            path: dir.path().join("sent.redb"),
            account_id: AccountId::new("test").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([3; 32]))),
            create: true,
        })
        .unwrap();
        let id = "0123456789ABCDEF0123456789ABCDEF";
        let mut original = StatusReference {
            id: MessageId::new(format!("{id}__part__2")).unwrap(),
            from_account: Some(true),
            participant: None,
        };
        let chat = "status@broadcast";
        let ack = "server_acknowledged";
        let row = |status: &str, to: &str, wire_id: &str| {
            let node = Node::new("message")
                .attr("to", to.to_owned())
                .attr("id", wire_id.to_owned());
            let wire = Encoder::new(TokenDictionary::comparison_2_26_37_71())
                .encode(&node)
                .unwrap();
            serde_json::json!({"wire_id":id,"chat":chat,"status":status,"wire":wire})
        };
        store
            .write(|tx| {
                for i in 0..260 {
                    tx.put_json(
                        Table::Checkpoints,
                        format!("message:{i}:send").as_bytes(),
                        1,
                        &serde_json::json!({"wire_id":"other"}),
                    )?;
                }
                let key = b"message:private:send";
                for saved in [
                    row("outcome_unknown", chat, id),
                    row("server_refused", chat, id),
                    row(ack, "123@g.us", id),
                    row(ack, chat, "other"),
                ] {
                    tx.put_json(Table::Checkpoints, key, 1, &saved)?;
                    assert!(own_post(tx, &original)?.is_none());
                }
                let saved = row(ack, chat, id);
                tx.put_json(Table::Checkpoints, key, 1, &saved)?;
                assert_eq!(own_post(tx, &original)?.unwrap().as_str(), id);
                use crate::model::{
                    message::MessageContent,
                    status_notification::{StatusNotification, StatusNotificationKind},
                };
                let mut content =
                    MessageContent::StatusNotification(Box::new(StatusNotification {
                        original_event_id: None,
                        original_post_id: None,
                        kind: StatusNotificationKind::Reshare,
                        original: original.clone(),
                        response: original.clone(),
                    }));
                crate::transport::inbox_events::status_notification::enrich(tx, &mut content)?;
                let json = serde_json::to_value(content).unwrap();
                let notice = &json["StatusNotification"];
                assert_eq!(notice["original_post_id"], id);
                assert!(notice.get("original_event_id").is_none());
                assert!(!json.to_string().contains("private"));
                for owner in [Some(false), None] {
                    original.from_account = owner;
                    assert!(own_post(tx, &original)?.is_none());
                }
                original.from_account = Some(true);
                tx.put_json(Table::Checkpoints, b"message:second:send", 1, &saved)?;
                assert!(own_post(tx, &original)?.is_none());
                Ok(())
            })
            .unwrap();
    }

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
                let phone = Jid::parse("15555550100@s.whatsapp.net").unwrap();
                let lid = Jid::parse("2@lid").unwrap();
                let alias = |id: &str| node().attr("from", lid.clone()).attr("id", id.to_owned());
                tx.put_json(
                    Table::Checkpoints,
                    format!("lid-for:{phone}").as_bytes(),
                    1,
                    &lid,
                )?;
                publish(tx, b"contact", &alias("contact"), &payload)?;
                let mapping = b"authenticated-lid:2@lid";
                tx.put_json(
                    Table::Checkpoints,
                    mapping,
                    1,
                    &Jid::parse("15555550101@s.whatsapp.net").unwrap(),
                )?;
                publish(tx, b"mismatch", &alias("mismatch"), &payload)?;
                tx.put_json(Table::Checkpoints, mapping, 1, &phone)?;
                assert!(same_author(tx, &lid.with_device(3), &phone)?);
                assert!(!same_author(tx, &lid, &Jid::parse("3@lid").unwrap())?);
                publish(tx, b"matched", &alias("matched"), &payload)?;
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
        assert_eq!(batch.events.len(), 7);
        for (index, event) in batch.events.iter().enumerate().skip(1) {
            let SyncEvent::NewMessage(m) = &event.event else {
                panic!()
            };
            let answer = m.quoted_status.as_ref().unwrap();
            assert_eq!(answer.original.id.as_str(), raw);
            assert_eq!(
                answer.original_event_id,
                matches!(index, 1 | 5).then_some(batch.events[0].event_id)
            );
        }
    }
}
