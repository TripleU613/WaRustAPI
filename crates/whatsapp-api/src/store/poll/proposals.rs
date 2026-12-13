//! Parent lookup for journaled DiW.121 proposals. No second copy of message content.
mod resolve;
pub use resolve::{ResolvedPoll, WinningProposal};
mod backfill;
use crate::{
    Error, Result,
    model::{
        ids::{AccountGeneration, ChatId, EventCursor, EventId, MessageId},
        message::MessageContent,
    },
    store::{
        EVENTS, META, ReadTx, StoreError, Table, WriteTx, journal_floor_in, read_events_in, to_json,
    },
    sync::{EventEnvelope, SyncEvent},
};
pub use backfill::ProposalBackfill;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct Link {
    event_id: EventId,
    previous: EventCursor,
}

fn key(
    generation: AccountGeneration,
    chat: &ChatId,
    creator: &str,
    parent: &MessageId,
    cursor: EventCursor,
) -> Result<Vec<u8>> {
    // Table::Inbox blinds keys. START names the head, other cursors name links.
    to_json(&(
        "poll-proposal-v1",
        generation,
        chat,
        creator,
        parent,
        cursor,
    ))
}

pub(in crate::store) fn index_proposal(
    tx: &mut WriteTx<'_>,
    event: &SyncEvent,
    cursor: EventCursor,
    event_id: EventId,
) -> Result<()> {
    let SyncEvent::NewMessage(m) = event else {
        return Ok(());
    };
    let MessageContent::PollOptionAdded(p) = &m.content else {
        return Ok(());
    };
    let generation = tx.generation();
    let at = |c| key(generation, &m.key.chat, &p.creator, &p.poll_id, c);
    let head = at(EventCursor::START)?;
    let previous = tx
        .get_json(Table::Inbox, &head, 1)?
        .unwrap_or(EventCursor::START);
    if previous >= cursor {
        return Err(Error::invalid("poll", "unordered proposal cursor"));
    }
    tx.put_json(Table::Inbox, &at(cursor)?, 1, &Link { event_id, previous })?;
    if previous == EventCursor::START {
        // First live arrival can precede discovery of older, unindexed rows.
        tx.put_json(Table::Inbox, &backfill::tail_key(&head), 1, &cursor)?;
    }
    tx.put_json(Table::Inbox, &head, 1, &cursor)
}

/// Latest-first page of retained proposals, including own-device copies.
/// These are proposal events, without an implication of acceptance.
pub struct PollProposals {
    /// Original journal entries. No payload is duplicated in the index.
    pub events: Vec<EventEnvelope>,
    /// Pass this cursor back as start on the same read snapshot.
    pub next: Option<EventCursor>,
}

impl std::fmt::Debug for PollProposals {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PollProposals([redacted])")
    }
}

impl PollProposals {
    /// Read up to 256 proposals scoped by chat, creator, parent ID and account
    /// generation. Start with None. Links at or below the journal floor expire.
    pub fn read(
        tx: &ReadTx<'_>,
        chat: &ChatId,
        creator: &str,
        parent: &MessageId,
        start: Option<EventCursor>,
        limit: usize,
    ) -> Result<Self> {
        if !(1..=256).contains(&limit) {
            return Err(Error::invalid("poll", "invalid proposal page size"));
        }
        let at = |c| key(tx.generation(), chat, creator, parent, c);
        let mut cursor = match start {
            Some(c) => c,
            None => tx
                .get_json(Table::Inbox, &at(EventCursor::START)?, 1)?
                .unwrap_or(EventCursor::START),
        };
        let meta = tx.tx.open_table(META).map_err(StoreError::from)?;
        let floor = journal_floor_in(&meta)?;
        let journal = tx.tx.open_table(EVENTS).map_err(StoreError::from)?;
        let mut events = Vec::new();
        let invalid = || Error::invalid("poll", "inconsistent proposal index");
        while cursor > floor && events.len() < limit {
            let link: Link = tx
                .get_json(Table::Inbox, &at(cursor)?, 1)?
                .ok_or_else(invalid)?;
            if link.previous >= cursor {
                return Err(invalid());
            }
            let envelope = read_events_in(tx.store, &journal, floor, EventCursor(cursor.0 - 1), 1)?
                .events
                .pop()
                .ok_or_else(invalid)?;
            if envelope.cursor != cursor
                || envelope.event_id != link.event_id
                || envelope.account_generation != tx.generation()
                || !matches!(&envelope.event,SyncEvent::NewMessage(m) if &m.key.chat==chat &&
                    matches!(&m.content,MessageContent::PollOptionAdded(p) if p.creator==creator && &p.poll_id==parent))
            {
                return Err(invalid());
            }
            events.push(envelope);
            cursor = link.previous;
        }
        Ok(Self {
            events,
            next: (cursor > floor).then_some(cursor),
        })
    }
}
