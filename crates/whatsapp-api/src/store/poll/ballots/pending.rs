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
    hashes: Vec<[u8; 32]>,
}
type Waiting = BTreeMap<String, Pending>;

fn index(tx: &WriteTx<'_>, chat: &ChatId, creator: &str, id: &MessageId) -> Result<Vec<u8>> {
    to_json(&("poll-pending-v1", tx.generation(), chat, creator, id))
}

fn save(tx: &mut WriteTx<'_>, key: &[u8], waiting: &Waiting) -> Result<()> {
    if waiting.is_empty() {
        tx.delete(Table::Inbox, key)?;
    } else {
        tx.put_json(Table::Inbox, key, 1, waiting)?;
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
        let mut waiting = tx
            .get_json::<Waiting>(Table::Inbox, &key, 1)?
            .unwrap_or_default();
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
) -> Result<()> {
    let key = index(tx, chat, &p.creator, &p.poll_id)?;
    let Some(mut waiting) = tx.get_json::<Waiting>(Table::Inbox, &key, 1)? else {
        return Ok(());
    };
    let mut names: Vec<_> = parent.options.iter().map(|o| o.name.clone()).collect();
    PollCheckpoint::extend_vote_options(tx, chat, &p.creator, &p.poll_id, &mut names)?;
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
