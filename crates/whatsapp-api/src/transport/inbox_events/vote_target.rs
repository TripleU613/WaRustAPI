//! Shared Android target and original-revision checks for incoming poll updates.
use super::{
    super::{polls, reactions},
    context,
};
use prost::Message;

fn unique(raw: &[u8], allowed: &[u32]) -> bool {
    crate::signal::direct::payload_fields(raw).is_ok_and(|fields| {
        fields
            .iter()
            .enumerate()
            .all(|(i, n)| allowed.contains(n) && !fields[..i].contains(n))
    })
}

// Android 2.26.43.72 Dea.3 -> DbC.dynamicMethod 0048.
#[derive(Message)]
struct Metadata {
    #[prost(bytes = "vec", optional, tag = "1")]
    name_hash: Option<Vec<u8>>,
    #[prost(string, optional, tag = "2")]
    edit_id: Option<String>,
}

pub(super) struct VoteTarget {
    pub key: reactions::Key,
    pub revision: Revision,
}

// 2.26.37.71 BWH, BZa and BSp.dynamicMethod. Reject merged keys and duplicate metadata.
pub(super) fn parse(payload: &[u8]) -> Option<VoteTarget> {
    let raw = context::field(payload, 50)?;
    if !unique(raw, &[1, 2, 3, 4])
        || !unique(context::field(raw, 1)?, &[1, 2, 3, 4])
        || !unique(context::field(raw, 2)?, &[1, 2])
    {
        return None;
    }
    let update = polls::Envelope::decode(payload).ok()?.update?;
    // Dji.A01 033e..038a defaults the edit ID to "" for the original.
    // An edited revision needs its own saved name history (Etc.A01).
    let mut edit_id = None;
    let original_hash = match update.metadata.as_deref() {
        None | Some([]) => None,
        Some(bytes) => {
            if !unique(bytes, &[1, 2]) {
                return None;
            }
            let metadata = Metadata::decode(bytes).ok()?;
            if let Some(id) = metadata.edit_id.filter(|id| !id.is_empty()) {
                edit_id = Some(super::MessageId::new(id).ok()?);
            }
            Some(metadata.name_hash?.try_into().ok()?)
        }
    };
    Some(VoteTarget {
        key: update.poll_creation_message_key?,
        revision: Revision(original_hash, edit_id),
    })
}

pub(super) struct Revision(Option<[u8; 32]>, Option<super::MessageId>);

impl Revision {
    // Dji.AET 01d6..021a uses SHA-256 over UTF-8, as in option_hash.
    pub(super) fn matches_name(&self, name: Option<&str>) -> bool {
        self.1.is_none()
            && self.0.is_none_or(|hash| {
                name.is_some_and(|s| !s.is_empty() && hash == polls::option_hash(s))
            })
    }

    pub(super) fn matches_saved(&self, row: &serde_json::Value, name: &str) -> crate::Result<bool> {
        let Some(hash) = self.0 else {
            return Ok(true);
        };
        let Some(history) = row.get("poll_name_history") else {
            return Ok(self.matches_name(Some(name)));
        };
        if let Some(id) = &self.1 {
            let Some(entry) = history.get(id.as_str()) else {
                return Ok(false);
            };
            let expected: [u8; 32] = serde_json::from_value(entry.clone())
                .map_err(|_| crate::Error::invalid("poll", "invalid edited question history"))?;
            return Ok(expected == hash);
        }
        // Eg4.A02 addresses the original revision with an empty edit stanza ID.
        let original: [u8; 32] = serde_json::from_value(history[""].clone())
            .map_err(|_| crate::Error::invalid("poll", "invalid original question history"))?;
        Ok(original == hash && self.matches_name(Some(name)))
    }
}

/// FXt.C0O 0028..00b8. Store history with the authenticated parent so
/// group author scope, transaction rollback and chat clearing share its lifetime.
pub(super) fn remember_original(
    tx: &mut super::WriteTx<'_>,
    key: &[u8],
    message: &super::Message,
    payload: &[u8],
) -> crate::Result<()> {
    use super::{ChatId, MessageContent, Table};
    let name = match &message.content {
        MessageContent::Poll { name, .. } => name,
        MessageContent::AndroidPoll { poll, .. } => &poll.name,
        _ => return Ok(()),
    };
    if name.is_empty()
        || !matches!(message.key.chat, ChatId::Direct(_) | ChatId::Group(_))
        || super::super::abprops::property_value_in_write(tx, 0x7b68)? != Some(1)
    {
        return Ok(());
    }
    let Some(mut row) = tx.get_json::<serde_json::Value>(Table::Checkpoints, key, 1)? else {
        return Ok(());
    };
    // Eg4.A00 0000..0024 never overwrites the original, even on conflict.
    if row["status"] != "decrypted" || row.get("poll_name_history").is_some() {
        return Ok(());
    }
    if !row["protobuf"].as_array().is_some_and(|bytes| {
        bytes.len() == payload.len()
            && bytes
                .iter()
                .zip(payload)
                .all(|(value, byte)| value.as_u64() == Some(u64::from(*byte)))
    }) {
        return Ok(());
    }
    row["poll_name_history"] = serde_json::json!({"":polls::option_hash(name)});
    tx.put_json(Table::Checkpoints, key, 1, &row)
}

pub(super) struct PendingEdit {
    pub parent: Vec<u8>,
    pub id: super::MessageId,
    pub change: super::poll_creation::PeerEdit,
    pub time: i64,
}

impl PendingEdit {
    pub(super) fn apply(self, tx: &mut super::WriteTx<'_>) -> crate::Result<bool> {
        use super::Table;
        let Some(mut row) =
            tx.get_json::<serde_json::Value>(Table::Checkpoints, &self.parent, 1)?
        else {
            return Ok(false);
        };
        if row["status"] != "decrypted"
            || row["poll_edit"]["time"]
                .as_i64()
                .is_some_and(|t| t > self.time)
        {
            return Ok(false);
        }
        let previous = super::poll_creation::retained_indices(&row, self.change.originals)?;
        if self.change.retained.iter().any(|i| !previous.contains(i)) {
            return Ok(false);
        }
        // Eec.A00 only appends to existing history. Eg4.A00 preserves the first digest.
        if let Some(history) = row.get_mut("poll_name_history") {
            let entries = history
                .as_object_mut()
                .ok_or_else(|| crate::Error::invalid("poll", "invalid question history"))?;
            if !entries.contains_key("") || entries.contains_key(self.id.as_str()) {
                return Ok(false);
            }
            entries.insert(
                self.id.as_str().to_owned(),
                serde_json::json!(polls::option_hash(&self.change.name)),
            );
        }
        row["poll_edit"] = serde_json::json!({"time":self.time,"retained":self.change.retained,"id":self.id.as_str(),"hash":polls::option_hash(&self.change.name)});
        tx.put_json(Table::Checkpoints, &self.parent, 1, &row)?;
        Ok(true)
    }
}

/// Own-device copies keep their sender timestamp ordering in own_device_edit.
/// Only a committed event reaches this function, inside the session transaction.
pub(in crate::transport) fn record_own(
    tx: &mut super::WriteTx<'_>,
    node: &super::Node,
    key: &[u8],
    event: &super::SyncEvent,
    payload: &[u8],
) -> crate::Result<()> {
    use super::{MessageContent, SyncEvent, Table};
    use crate::model::message::MessageChange;
    let (content, target) = match event {
        SyncEvent::NewMessage(m) => (&m.content, None),
        SyncEvent::MessageUpdated(u) => match &u.change {
            MessageChange::Edited(c) => (c.as_ref(), Some(&u.key)),
            _ => return Ok(()),
        },
        _ => return Ok(()),
    };
    let name = match content {
        MessageContent::Poll { name, .. } => name,
        MessageContent::AndroidPoll { poll, .. } => &poll.name,
        _ => return Ok(()),
    };
    let Some(target) = target else {
        if !name.is_empty()
            && super::super::abprops::property_value_in_write(tx, 0x7b68)? == Some(1)
            && let Some(mut row) = tx.get_json::<serde_json::Value>(Table::Checkpoints, key, 1)?
        {
            row["poll_name_history"] = serde_json::json!({"":polls::option_hash(name)});
            tx.put_json(Table::Checkpoints, key, 1, &row)?;
        }
        return Ok(());
    };
    let id = node
        .get_attr("id")
        .and_then(|v| v.as_text())
        .ok_or_else(|| crate::Error::invalid("poll", "missing own edit ID"))?;
    let local = format!("poll-secret:{}", target.id.as_str());
    let mut retained = None;
    let (parent, mut row) = if let Some(saved) =
        tx.get_json::<serde_json::Value>(Table::Checkpoints, local.as_bytes(), 1)?
    {
        let Some(chat) = polls::saved_chat(&saved)? else {
            return Ok(());
        };
        if !super::authenticated_direct_chat(tx, target.chat.jid(), &chat)? {
            return Ok(());
        }
        (local, saved)
    } else {
        let Some(record) =
            super::super::own_device::record_in(tx, target.chat.jid(), target.id.as_str())?
        else {
            return Ok(());
        };
        let Some(saved) = record.saved else {
            return Ok(());
        };
        let invalid = || crate::Error::invalid("poll", "inconsistent own poll edit");
        let edit = super::super::chat_settings::decode_edit(payload).ok_or_else(invalid)?;
        let time = super::stanza_timestamp(node).ok_or_else(invalid)?;
        retained = Some(
            super::poll_creation::synchronized_edit(
                &saved,
                &record.chat,
                &edit.replacement,
                time.0,
            )?
            .ok_or_else(invalid)?
            .retained,
        );
        (record.key, saved)
    };
    let hash = polls::option_hash(name);
    if let Some(history) = row.get_mut("poll_name_history") {
        let entries = history
            .as_object_mut()
            .ok_or_else(|| crate::Error::invalid("poll", "invalid own question history"))?;
        if entries.contains_key("") {
            entries.entry(id).or_insert_with(|| serde_json::json!(hash));
        }
    }
    row["poll_edit"] = serde_json::json!({"id":id,"hash":hash});
    if let Some(indices) = retained {
        row["poll_edit"]["retained"] = serde_json::json!(indices);
    }
    tx.put_json(Table::Checkpoints, parent.as_bytes(), 1, &row)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        binary::Node,
        model::{ids::AccountId, jid::Jid},
        store::{MasterKey, OpenOptions, ProtocolStore, StaticKeySource, Table},
        transport::{
            abprops, actions, chat_clear, group_inbox,
            inbox_events::{
                publish,
                tests::{group_node, node},
            },
        },
    };
    #[test]
    fn poll_original_history_obeys_property_scope_rollback_and_clear() {
        let dir = tempfile::tempdir().unwrap();
        let open = |create| {
            ProtocolStore::open(OpenOptions {
                path: dir.path().join("history.redb"),
                account_id: AccountId::new("test").unwrap(),
                key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                    [9; 32],
                ))),
                create,
            })
            .unwrap()
        };
        let store = open(true);
        let peer = Jid::parse("15555550100@s.whatsapp.net").unwrap();
        let group = Jid::parse("120363000000000001@g.us").unwrap();
        let direct = format!("received:{peer}:fixture");
        let grouped = group_inbox::key(&group, &peer, "fixture").unwrap();
        let raw =
            polls::creation_payload("Q", &["A".into(), "Removed".into(), "B".into()], 1, [7; 32])
                .unwrap();
        let save = |tx: &mut super::super::WriteTx<'_>, key: &str, n: Node| {
            let route = crate::binary::Encoder::new(
                crate::binary::TokenDictionary::comparison_2_26_37_71(),
            )
            .encode(&n)?;
            tx.put_json(
                Table::Checkpoints,
                key.as_bytes(),
                1,
                &serde_json::json!({"status":"decrypted","protobuf":raw,"route":route}),
            )?;
            assert!(publish(tx, key.as_bytes(), &n, &raw)?);
            Ok(())
        };
        let read = |s: &ProtocolStore, key: &str| {
            s.read(|tx| tx.get_json::<serde_json::Value>(Table::Checkpoints, key.as_bytes(), 1))
                .unwrap()
        };
        let id = abprops::queue(&store).unwrap();
        let before = format!("received:{peer}:before");
        store
            .write(|tx| save(tx, &before, node().attr("id", "before")))
            .unwrap();
        assert!(
            read(&store, &before)
                .unwrap()
                .get("poll_name_history")
                .is_none()
        );
        actions::reserve_pending(&store).unwrap();
        let prop = Node::new("prop")
            .attr("config_code", "31592")
            .attr("config_value", "1");
        let property = |code: &str, value: &str| {
            Node::new("prop")
                .attr("config_code", code.to_owned())
                .attr("config_value", value.to_owned())
        };
        let props = Node::new("props").attr("hash", "h").children(vec![
            prop,
            property("24886", "2"),
            property("2983", "60"),
            property("31593", "1"),
        ]);
        assert!(
            actions::record_reply(
                &store,
                &Node::new("iq")
                    .attr("type", "result")
                    .attr("id", id)
                    .children(vec![props])
            )
            .unwrap()
        );
        assert!(
            store
                .write::<()>(|tx| {
                    save(tx, &direct, node())?;
                    Err(crate::Error::invalid("test", "rollback"))
                })
                .is_err()
        );
        assert!(read(&store, &direct).is_none());
        store
            .write(|tx| {
                save(tx, &direct, node())?;
                save(tx, &grouped, group_node().attr("id", "fixture"))?;
                assert!(!publish(tx, direct.as_bytes(), &node(), &raw)?);
                Ok(())
            })
            .unwrap();
        drop(store);
        let store = open(false);
        let hash = polls::option_hash("Q");
        for key in [&direct, &grouped] {
            let row = read(&store, key).unwrap();
            assert_eq!(row["poll_name_history"][""], serde_json::json!(hash));
            assert!(Revision(Some(hash), None).matches_saved(&row, "Q").unwrap());
            assert!(
                !Revision(Some(polls::option_hash("X")), None)
                    .matches_saved(&row, "X")
                    .unwrap()
            );
        }
        let edit = |n: Node, id: &str, t: &str, question: &str, option: &str| {
            let replacement = polls::creation_payload(
                question,
                &if option == "restore" {
                    vec!["A".into(), "Removed".into(), "B".into()]
                } else {
                    vec![option.into(), "B".into()]
                },
                1,
                [8; 32],
            )
            .unwrap();
            let mut key = Vec::new();
            prost::encoding::string::encode(3, &"fixture".to_string(), &mut key);
            let mut protocol = Vec::new();
            prost::encoding::bytes::encode(1, &key, &mut protocol);
            protocol.extend([16, 14]);
            prost::encoding::bytes::encode(14, &replacement, &mut protocol);
            let mut body = Vec::new();
            prost::encoding::bytes::encode(12, &protocol, &mut body);
            let n = n
                .attr("id", id.to_owned())
                .attr("t", t.to_owned())
                .attr("edit", "1");
            store
                .write(|tx| publish(tx, id.as_bytes(), &n, &body))
                .unwrap()
        };
        assert!(edit(node(), "R1", "140", "New", "A"));
        assert!(!edit(node(), "R1", "140", "New", "A"));
        assert!(edit(node(), "R2", "139", "Stale", "A"));
        assert!(edit(node(), "R3", "141", "Changed", "X"));
        assert!(edit(node(), "R4", "142", "Resurrect", "restore"));
        assert!(edit(group_node(), "G1", "142", "Group", "A"));
        let direct_row = read(&store, &direct).unwrap();
        assert_eq!(direct_row["poll_edit"]["id"], "R1");
        assert_eq!(direct_row["protobuf"], serde_json::json!(raw));
        assert_eq!(
            direct_row["poll_name_history"].as_object().unwrap().len(),
            2
        );
        let revision = Revision(
            Some(polls::option_hash("New")),
            Some(super::super::MessageId::new("R1").unwrap()),
        );
        assert!(revision.matches_saved(&direct_row, "Q").unwrap());
        let group_row = read(&store, &grouped).unwrap();
        assert_eq!(group_row["poll_edit"]["id"], "G1");
        assert!(!revision.matches_saved(&group_row, "Q").unwrap());
        let events = store
            .read_events(
                &crate::store::ConsumerId::new("edits").unwrap(),
                crate::model::ids::EventCursor::START,
                20,
            )
            .unwrap();
        assert_eq!(
            events
                .events
                .iter()
                .filter(|e| matches!(e.event, super::super::SyncEvent::MessageUpdated(_)))
                .count(),
            2
        );
        drop(store);
        let store = open(false);
        assert!(
            revision
                .matches_saved(&read(&store, &direct).unwrap(), "Q")
                .unwrap()
        );
        let account = crate::session::AccountRecord {
            own_jid: Some(Jid::parse("15555550199@s.whatsapp.net").unwrap()),
            registration: crate::session::RegistrationStatus::Registered,
            ..Default::default()
        };
        let target = crate::model::message::MessageRef {
            key: super::super::MessageKey {
                chat: super::super::ChatId::from_jid(&peer).unwrap(),
                sender: None,
                direction: super::super::Direction::Incoming,
                id: super::super::MessageId::new("fixture").unwrap(),
            },
        };
        assert_eq!(
            direct_row["poll_edit"]["retained"],
            serde_json::json!([0, 2])
        );
        assert!(
            crate::transport::outgoing::vote_payload_for(
                &store,
                &account,
                &peer,
                &target,
                &["Removed".into()]
            )
            .is_err()
        );
        let vote = crate::transport::outgoing::vote_payload_for(
            &store,
            &account,
            &peer,
            &target,
            &["A".into()],
        )
        .unwrap();
        let stamped = parse(&vote).unwrap().revision;
        assert_eq!(stamped.1.as_ref().unwrap().as_str(), "R1");
        assert!(stamped.matches_saved(&direct_row, "Q").unwrap());
        let selected = polls::decrypt_vote(
            &[7; 32],
            "fixture",
            &peer,
            account.own_jid.as_ref().unwrap(),
            &polls::decode_vote(&vote).unwrap(),
        )
        .unwrap();
        assert_eq!(selected, vec![polls::option_hash("A").to_vec()]);
        chat_clear::clear_chat(&store, &peer).unwrap();
        assert!(
            read(&store, &direct)
                .unwrap()
                .get("poll_name_history")
                .is_none()
        );
        assert!(
            read(&store, &grouped)
                .unwrap()
                .get("poll_name_history")
                .is_some()
        );
    }
}
