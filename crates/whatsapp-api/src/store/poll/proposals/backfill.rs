//! Resumable migration of retained DiW.121 proposals from older Rust journals.
use super::{Link, PollProposals, key};
use crate::{
    Error, Result,
    model::{ids::EventCursor, message::MessageContent},
    store::{EVENTS, META, StoreError, Table, WriteTx, journal_floor_in, read_events_in, to_json},
    sync::{EventEnvelope, SyncEvent},
};
use redb::ReadableTable;

/// One committed migration batch. Run again while has_more is true.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ProposalBackfill {
    /// Journal entries visited, including unrelated messages.
    pub scanned: usize,
    /// Previously missing links added.
    pub indexed: usize,
    /// Older retained entries remain to be visited.
    pub has_more: bool,
}

pub(super) fn tail_key(head: &[u8]) -> Vec<u8> {
    [b"proposal-tail:".as_slice(), head].concat()
}

impl PollProposals {
    /// Index up to 256 historical journal entries newest first. Call inside a
    /// write transaction and propagate errors. Progress is per generation.
    pub fn backfill(tx: &mut WriteTx<'_>, limit: usize) -> Result<ProposalBackfill> {
        if !(1..=256).contains(&limit) {
            return Err(Error::invalid("poll", "invalid backfill page size"));
        }
        let progress = to_json(&("poll-backfill-v1", tx.generation()))?;
        let upper = match tx.get_json(Table::Inbox, &progress, 1)? {
            Some(c) => c,
            None => tx.journal_head()?,
        };
        let meta = tx.tx.open_table(META).map_err(StoreError::from)?;
        let floor = journal_floor_in(&meta)?;
        drop(meta);
        if upper <= floor {
            return Ok(ProposalBackfill::default());
        }
        // Bound by rows, not by cursor distance. Reuse authenticated journal decoding.
        let events = tx.tx.open_table(EVENTS).map_err(StoreError::from)?;
        let mut range = events
            .range(floor.0 + 1..=upper.0)
            .map_err(StoreError::from)?
            .rev();
        let mut oldest = None;
        let mut count = 0;
        for item in range.by_ref().take(limit) {
            oldest = Some(item.map_err(StoreError::from)?.0.value());
            count += 1;
        }
        let more = range
            .next()
            .transpose()
            .map_err(StoreError::from)?
            .is_some();
        drop(range);
        let Some(oldest) = oldest else {
            return Ok(ProposalBackfill::default());
        };
        let after = EventCursor(oldest - 1);
        let batch = read_events_in(tx.store, &events, floor, after, count)?;
        drop(events);
        let mut report = ProposalBackfill {
            scanned: batch.events.len(),
            indexed: 0,
            has_more: more,
        };
        for envelope in batch.events.iter().rev() {
            if envelope.account_generation == tx.generation() && attach(tx, envelope)? {
                report.indexed += 1;
            }
        }
        tx.put_json(Table::Inbox, &progress, 1, &after)?;
        Ok(report)
    }
}

fn attach(tx: &mut WriteTx<'_>, entry: &EventEnvelope) -> Result<bool> {
    let SyncEvent::NewMessage(m) = &entry.event else {
        return Ok(false);
    };
    let MessageContent::PollOptionAdded(p) = &m.content else {
        return Ok(false);
    };
    let at = |c| {
        key(
            entry.account_generation,
            &m.key.chat,
            &p.creator,
            &p.poll_id,
            c,
        )
    };
    let head = at(EventCursor::START)?;
    let tail = tail_key(&head);
    let cursor = entry.cursor;
    let invalid = || Error::invalid("poll", "inconsistent historical proposal link");
    let current = tx
        .get_json::<EventCursor>(Table::Inbox, &head, 1)?
        .unwrap_or_default();
    let mut previous = EventCursor::START;
    if current < cursor {
        previous = current;
        tx.put_json(Table::Inbox, &head, 1, &cursor)?;
    } else if current > cursor {
        // The tail is the nearest newer proposal already visited for this parent.
        let newer: EventCursor = tx.get_json(Table::Inbox, &tail, 1)?.ok_or_else(invalid)?;
        if newer <= cursor || newer > current {
            return Err(invalid());
        }
        let mut link: Link = tx
            .get_json(Table::Inbox, &at(newer)?, 1)?
            .ok_or_else(invalid)?;
        if link.previous > cursor {
            return Err(invalid());
        }
        if link.previous < cursor {
            previous = link.previous;
            link.previous = cursor;
            tx.put_json(Table::Inbox, &at(newer)?, 1, &link)?;
        }
    }
    let existing = tx.get_json::<Link>(Table::Inbox, &at(cursor)?, 1)?;
    if let Some(link) = &existing {
        if link.event_id != entry.event_id || link.previous >= cursor {
            return Err(invalid());
        }
    } else {
        tx.put_json(
            Table::Inbox,
            &at(cursor)?,
            1,
            &Link {
                event_id: entry.event_id,
                previous,
            },
        )?;
    }
    tx.put_json(Table::Inbox, &tail, 1, &cursor)?;
    Ok(existing.is_none())
}
