//! Android 2.26.43.72 0ft.A00 and Eqw.A00. Local dependency storage.
use super::{DirectPollTally, GroupPollTally};
use crate::{
    Error, Result,
    model::{
        ids::{ChatId, ContactId, DeviceAddress, MessageId},
        jid::Jid,
        message::{Direction, MessageChange, MessageKey},
        poll_results::{AndroidPoll, PollAddition},
    },
    store::{Table, WriteTx, poll::PollCheckpoint, to_json},
    sync::SyncEvent,
    transport::polls,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize)]
struct Pending {
    by: ContactId,
    own: bool,
    time_ms: i64,
    // Eqw.A00 01b6..01cc. Legacy rows lack a trustworthy insertion clock.
    #[serde(default)]
    created_ms: Option<i64>,
    hashes: Vec<[u8; 32]>,
}
type Waiting = BTreeMap<String, Pending>;

fn index(tx: &WriteTx<'_>, chat: &ChatId, creator: &str, id: &MessageId) -> Result<Vec<u8>> {
    to_json(&("poll-pending-v1", tx.generation(), chat, creator, id))
}

const PREFIX: &[u8] = b"pending-poll-votes:";
fn checkpoint(tx: &WriteTx<'_>, logical: &[u8]) -> Vec<u8> {
    let mut key = PREFIX.to_vec();
    key.extend(tx.store.blinded_index(Table::Checkpoints, logical));
    key
}

fn load(tx: &WriteTx<'_>, logical: &[u8]) -> Result<Option<Waiting>> {
    if let Some(rows) = tx.get_json(Table::Checkpoints, &checkpoint(tx, logical), 1)? {
        return Ok(Some(rows));
    }
    // Blinded v1 Inbox keys cannot be enumerated by poll. Migrate on mutation.
    tx.get_json(Table::Inbox, logical, 1)
}

fn now(tx: &WriteTx<'_>) -> Result<i64> {
    // 0ft.A00 and CeD.onDailyCron both use 08q.A00. Use the confirmed
    // offset fallback locally until the preferred NTP source is available.
    crate::transport::clock::a04_now_in_write(tx, crate::model::time::Timestamp::now().0)
}

fn save(tx: &mut WriteTx<'_>, key: &[u8], waiting: &Waiting) -> Result<()> {
    let physical = checkpoint(tx, key);
    tx.delete(Table::Inbox, key)?;
    if waiting.is_empty() {
        tx.delete(Table::Checkpoints, &physical)?;
    } else {
        tx.put_json(Table::Checkpoints, &physical, 1, waiting)?;
    }
    Ok(())
}

fn apply(
    tx: &mut WriteTx<'_>,
    parent: &MessageKey,
    by: &ContactId,
    own: bool,
    time_ms: i64,
    selected: &[String],
) -> Result<()> {
    match &parent.chat {
        ChatId::Direct(_) => DirectPollTally::apply(tx, parent, own, time_ms, selected),
        ChatId::Group(_) => GroupPollTally::apply(tx, parent, by, time_ms, selected),
        _ => Ok(()),
    }
}

pub(crate) fn record(
    tx: &mut WriteTx<'_>,
    event: &SyncEvent,
    payload: &[u8],
    own: bool,
) -> Result<()> {
    let SyncEvent::MessageUpdated(update) = event else {
        return Ok(());
    };
    let MessageChange::PollVote {
        by,
        selected,
        unresolved,
    } = &update.change
    else {
        return Ok(());
    };
    let Some(time_ms) = polls::vote_key_fields(payload).and_then(|k| k.sender_timestamp_ms) else {
        return Ok(());
    };
    let parent = &update.key;
    if parent.direction == Direction::Incoming
        && let Some(author) = &parent.sender
    {
        let key = index(
            tx,
            &parent.chat,
            &author.contact.jid().to_string(),
            &parent.id,
        )?;
        let mut waiting = load(tx, &key)?.unwrap_or_default();
        let slot = match &parent.chat {
            ChatId::Direct(_) => own.to_string(),
            ChatId::Group(_) => by.contact.jid().to_string(),
            _ => return Ok(()),
        };
        // 0ft.A00 022c..02b0 upserts by parent and voter, skipping older rows.
        if waiting.get(&slot).is_none_or(|p| p.time_ms <= time_ms) {
            if !unresolved.is_empty() {
                let mut hashes: Vec<_> = selected.iter().map(|s| polls::option_hash(s)).collect();
                for hash in unresolved {
                    let mut bytes = [0; 32];
                    hex::decode_to_slice(hash, &mut bytes)
                        .map_err(|_| Error::invalid("poll", "invalid unresolved hash"))?;
                    hashes.push(bytes);
                }
                waiting.insert(
                    slot,
                    Pending {
                        by: by.contact.clone(),
                        own,
                        time_ms,
                        created_ms: Some(now(tx)?),
                        hashes,
                    },
                );
                return save(tx, &key, &waiting);
            }
            if waiting.remove(&slot).is_some() {
                save(tx, &key, &waiting)?;
            }
        }
    }
    if unresolved.is_empty() {
        apply(tx, parent, &by.contact, own, time_ms, selected)?;
    }
    Ok(())
}

pub(crate) fn reconcile(
    tx: &mut WriteTx<'_>,
    chat: &ChatId,
    p: &PollAddition,
    parent: &AndroidPoll,
    removed: &std::collections::BTreeSet<String>,
) -> Result<()> {
    let key = index(tx, chat, &p.creator, &p.poll_id)?;
    let Some(mut waiting) = load(tx, &key)? else {
        return Ok(());
    };
    let mut names: Vec<_> = parent.options.iter().map(|o| o.name.clone()).collect();
    PollCheckpoint::extend_vote_options(tx, chat, &p.creator, &p.poll_id, &mut names)?;
    names.retain(|label| !removed.contains(label));
    let target = MessageKey {
        chat: chat.clone(),
        sender: Some(DeviceAddress::from_jid(&Jid::parse(&p.creator)?)?),
        direction: Direction::Incoming,
        id: p.poll_id.clone(),
    };
    let options: BTreeMap<_, _> = names
        .into_iter()
        .map(|n| (polls::option_hash(&n), n))
        .collect();
    let mut done = Vec::new();
    for (slot, vote) in &waiting {
        let Some(labels) = vote
            .hashes
            .iter()
            .map(|hash| options.get(hash).cloned())
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        apply(tx, &target, &vote.by, vote.own, vote.time_ms, &labels)?;
        done.push(slot.clone());
    }
    if !done.is_empty() {
        for slot in done {
            waiting.remove(&slot);
        }
        save(tx, &key, &waiting)?;
    }
    Ok(())
}

impl PollCheckpoint {
    /// Run the gated daily pending-vote cleanup in a local write transaction.
    /// Returns the number of expired ballots removed. No events are emitted.
    pub fn cleanup_pending_votes(tx: &mut WriteTx<'_>) -> Result<usize> {
        use crate::transport::abprops::property_value_in_write;
        // 2.26.43.72 C0g.<clinit> 0022..0032, CeD.onDailyCron 0010..0034.
        if property_value_in_write(tx, 0x7d26)?.unwrap_or(0) == 0 {
            return Ok(0);
        }
        let days = property_value_in_write(tx, 0x582)?;
        let current = now(tx)?;
        cleanup(tx, current, days)
    }
}

fn cleanup(tx: &mut WriteTx<'_>, current: i64, days: Option<i32>) -> Result<usize> {
    // 08Y.A0Q 125c..127e defaults to 31. 2L8.A03 multiplies by milliseconds per day.
    let days = days.unwrap_or(31);
    if days < 0 {
        return Err(Error::invalid("poll", "negative pending vote retention"));
    }
    let cutoff = current
        .checked_sub(i64::from(days) * 86_400_000)
        .ok_or_else(|| Error::invalid("poll", "invalid pending vote cutoff"))?;
    let mut after = None;
    let mut removed = 0;
    loop {
        let keys = tx.checkpoint_keys_after(PREFIX, after.as_deref(), 128)?;
        if keys.is_empty() {
            break;
        }
        for key in &keys {
            let Some(mut rows) = tx.get_json::<Waiting>(Table::Checkpoints, key, 1)? else {
                continue;
            };
            let before = rows.len();
            // CeD.onDailyCron 006a..0084 uses created_timestamp_ms < cutoff.
            rows.retain(|_, vote| vote.created_ms.is_none_or(|t| t >= cutoff));
            if before == rows.len() {
                continue;
            }
            removed += before - rows.len();
            if rows.is_empty() {
                tx.delete(Table::Checkpoints, key)?;
            } else {
                tx.put_json(Table::Checkpoints, key, 1, &rows)?;
            }
        }
        after = keys.last().cloned();
    }
    Ok(removed)
}

#[cfg(test)]
#[test]
fn pending_cleanup_uses_creation_clock_and_strict_cutoff_across_pages() {
    use crate::{
        model::ids::AccountId,
        store::{MasterKey, OpenOptions, ProtocolStore, StaticKeySource},
    };
    let dir = tempfile::tempdir().unwrap();
    let open = || {
        ProtocolStore::open(OpenOptions {
            path: dir.path().join("votes.redb"),
            account_id: AccountId::new("cleanup").unwrap(),
            create: true,
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([12; 32]))),
        })
        .unwrap()
    };
    let db = open();
    let current = 31 * 86_400_000i64 + 50;
    let row = |created_ms| Pending {
        by: ContactId::from_jid(&Jid::parse("15555550111@s.whatsapp.net").unwrap()).unwrap(),
        own: false,
        time_ms: current + 1,
        created_ms,
        hashes: vec![[8; 32]],
    };
    db.write(|tx| {
        for i in 0..130u32 {
            save(
                tx,
                &i.to_be_bytes(),
                &Waiting::from([("peer".into(), row(Some(49)))]),
            )?;
        }
        let mut legacy = serde_json::to_value(row(None)).unwrap();
        legacy.as_object_mut().unwrap().remove("created_ms");
        tx.put_json(Table::Inbox, b"old", 1, &serde_json::json!({"old":legacy}))?;
        let mut mixed = load(tx, b"old")?.unwrap();
        mixed.insert("boundary".into(), row(Some(50)));
        mixed.insert("expired".into(), row(Some(49)));
        save(tx, b"old", &mixed)?;
        assert!(tx.get(Table::Inbox, b"old", 1)?.is_none());
        assert_eq!(PollCheckpoint::cleanup_pending_votes(tx)?, 0);
        assert!(cleanup(tx, current, Some(-1)).is_err());
        Ok(())
    })
    .unwrap();
    let aborted: Result<()> = db.write(|tx| {
        assert_eq!(cleanup(tx, current, None)?, 131);
        Err(Error::Cancelled)
    });
    assert!(aborted.is_err());
    drop(db);
    let db = open();
    db.write(|tx| {
        assert_eq!(cleanup(tx, current, None)?, 131);
        assert_eq!(cleanup(tx, current, None)?, 0);
        let rows = load(tx, b"old")?.unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows["boundary"].created_ms, Some(50));
        assert_eq!(cleanup(tx, current, Some(1))?, 1);
        assert_eq!(load(tx, b"old")?.unwrap().len(), 1);
        let one_day_old = now(tx)? - 86_400_000;
        save(
            tx,
            b"recent",
            &Waiting::from([("peer".into(), row(Some(one_day_old)))]),
        )?;
        Ok(())
    })
    .unwrap();
    use crate::{
        binary::Node,
        transport::{abprops, actions},
    };
    let id = abprops::queue(&db).unwrap();
    actions::reserve_pending(&db).unwrap();
    let prop = |code: i32, value: &str| {
        Node::new("prop")
            .attr("config_code", code.to_string())
            .attr("config_value", value)
    };
    let reply = Node::new("iq")
        .attr("id", id)
        .attr("type", "result")
        .children(vec![
            Node::new("props")
                .attr("hash", "h")
                .children(vec![prop(0x7d26, "1"), prop(0x582, "0")]),
        ]);
    assert!(actions::record_reply(&db, &reply).unwrap());
    assert_eq!(db.write(PollCheckpoint::cleanup_pending_votes).unwrap(), 1);
    assert_eq!(db.write(PollCheckpoint::cleanup_pending_votes).unwrap(), 0);
}
