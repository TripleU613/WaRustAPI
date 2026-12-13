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

// 2.26.37.71 BWH, BZa and BSp.dynamicMethod. Reject merged keys and edits.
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
    let original_hash = match update.metadata.as_deref() {
        None | Some([]) => None,
        Some(bytes) => {
            if !unique(bytes, &[1, 2]) {
                return None;
            }
            let metadata = Metadata::decode(bytes).ok()?;
            if metadata.edit_id.is_some_and(|id| !id.is_empty()) {
                return None;
            }
            Some(metadata.name_hash?.try_into().ok()?)
        }
    };
    Some(VoteTarget {
        key: update.poll_creation_message_key?,
        revision: Revision(original_hash),
    })
}

pub(super) struct Revision(Option<[u8; 32]>);

impl Revision {
    // Dji.AET 01d6..021a uses SHA-256 over UTF-8, as in option_hash.
    pub(super) fn matches_name(&self, name: Option<&str>) -> bool {
        self.0
            .is_none_or(|hash| name.is_some_and(|s| !s.is_empty() && hash == polls::option_hash(s)))
    }

    pub(super) fn matches_saved(&self, row: &serde_json::Value, name: &str) -> crate::Result<bool> {
        let Some(hash) = self.0 else {
            return Ok(true);
        };
        let Some(history) = row.get("poll_name_history") else {
            return Ok(self.matches_name(Some(name)));
        };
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
        let raw = polls::creation_payload("Q", &["A".into(), "B".into()], 1, [7; 32]).unwrap();
        let save = |tx: &mut super::super::WriteTx<'_>, key: &str, n: Node| {
            tx.put_json(
                Table::Checkpoints,
                key.as_bytes(),
                1,
                &serde_json::json!({"status":"decrypted","protobuf":raw}),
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
        let props = Node::new("props").attr("hash", "h").children(vec![prop]);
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
            assert!(Revision(Some(hash)).matches_saved(&row, "Q").unwrap());
            assert!(
                !Revision(Some(polls::option_hash("X")))
                    .matches_saved(&row, "X")
                    .unwrap()
            );
        }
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
