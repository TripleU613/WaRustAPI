//! Android 2.26.43.72 FZp.CwA poll association removal.
use super::{PollCheckpoint, local::reservation_key, local_ack::status_key};
use crate::{
    Result,
    model::{
        ids::EventCursor,
        message::{Direction, MessageContent},
        poll_results::PollOptionSource,
    },
    store::{ConsumerId, Table, WriteTx},
    sync::{EventEnvelope, SyncEvent},
};

/// Inputs to the removal callback, separate from the status-change notification.
#[derive(Clone, Copy, Debug)]
pub enum PollChildRemoval {
    /// FZp.CwA first flag false. A persisted late status takes precedence.
    Changed {
        /// Loaded child B96() if available.
        status: Option<i32>,
    },
    /// First flag true. The 1xJ property selects full removal or pending-only cleanup.
    Revoked {
        /// Effective 0x9416 value.
        displacement_property: i32,
        /// Loaded child B96() if available.
        status: Option<i32>,
    },
}

impl PollChildRemoval {
    /// Remove the linked option of a retained child in the automatic checkpoint.
    /// Returns true only for a row deletion. Propagate errors to roll back the write.
    pub fn apply(self, tx: &mut WriteTx<'_>, expected: &EventEnvelope) -> Result<bool> {
        if expected.account_id != *tx.store.account_id()
            || expected.account_generation != tx.generation()
            || expected.cursor == EventCursor::START
        {
            return Ok(false);
        }
        let SyncEvent::NewMessage(m) = &expected.event else {
            return Ok(false);
        };
        let MessageContent::PollOptionAdded(p) = &m.content else {
            return Ok(false);
        };
        // 0y7.Bfq/C4R resolve the actual child row and parent before CwA.
        let at = expected.cursor;
        let loaded = tx.read_events(
            &ConsumerId::new("poll-child-removal")?,
            EventCursor(at.0 - 1),
            1,
        )?;
        if loaded.events.first() != Some(expected) {
            return Ok(false);
        }
        let Some(child) = i64::try_from(at.0).ok().and_then(|n| n.checked_add(1)) else {
            return Ok(false);
        };
        let chat = &m.key.chat;
        if m.key.direction == Direction::Outgoing {
            let key = reservation_key(tx.generation(), chat, &m.key.id)?;
            if tx.get_json::<EventCursor>(Table::Inbox, &key, 1)? != Some(at) {
                return Ok(false);
            }
        }
        let scope =
            PollCheckpoint::inbox_key(tx.store, tx.generation(), chat, &p.creator, &p.poll_id)?;
        let Some(mut checkpoint) = tx.get_json::<PollCheckpoint>(Table::Checkpoints, &scope, 1)?
        else {
            return Ok(false);
        };
        // FZp.CwA 001c..003c and 1xJ.A00.
        let full = matches!(
            self,
            Self::Revoked {
                displacement_property: 1..,
                ..
            }
        );
        if !full {
            if m.key.direction != Direction::Outgoing {
                return Ok(false);
            }
            let (Self::Changed { status } | Self::Revoked { status, .. }) = self;
            let key = status_key(tx.generation(), at)?;
            // 1dX.A0J, called at 0118, recognizes exactly these failed statuses.
            if !matches!(
                tx.get_json::<i32>(Table::Inbox, &key, 1)?.or(status),
                Some(7 | 20 | 21)
            ) {
                return Ok(false);
            }
        }
        let Some(removed) = checkpoint.remove_link(child, m.key.id.as_str(), full) else {
            return Ok(false);
        };
        // 16P.A01 deletes selections only for the removed option ID.
        // Pending rows have never supplied ballot choices.
        if matches!(removed.source, PollOptionSource::Added(_)) {
            let label = removed
                .name
                .as_deref()
                .ok_or_else(|| crate::Error::invalid("poll", "missing accepted label"))?;
            super::ballots::change_option(tx, chat, p, label, None)?;
        }
        tx.put_json(Table::Checkpoints, &scope, 1, &checkpoint)?;
        Ok(true)
    }
}

impl PollCheckpoint {
    fn remove_link(&mut self, child: i64, stanza: &str, full: bool) -> Option<super::Row> {
        let mut matches = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.child == Some(child));
        let (index, row) = matches.next()?;
        if matches.next().is_some()
            || row.stanza_id.as_deref() != Some(stanza)
            || row.source == PollOptionSource::Original
            || (!full && row.source != PollOptionSource::Pending)
            || self.rows.iter().filter(|r| r.id == row.id).count() != 1
        {
            return None;
        }
        let removed = self.rows.remove(index);
        let id = removed.id;
        // 16P.A0D -> A01 deletes both reference sets. A04 only deletes
        // a matching row with NULL added_timestamp_ms.
        if full {
            self.selected.retain(|v| *v != id);
            self.delivered.retain(|v| *v != id);
        }
        Some(removed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::poll::Row;

    #[test]
    fn removal_preserves_unrelated_rows_and_repeated_references() {
        let option = |id, child| Row {
            id,
            child: Some(child),
            contributor: Some(1),
            digest: None,
            name: None,
            hash: None,
            source: PollOptionSource::Added(100),
            stanza_id: Some("child".into()),
        };
        let mut saved = PollCheckpoint {
            rows: vec![option(10, 3), option(11, 4)],
            selected: vec![10, 11, 10, 11],
            delivered: vec![11, 10, 10],
            modes: Default::default(),
        };
        assert!(saved.remove_link(3, "other", true).is_none());
        assert!(saved.remove_link(3, "child", false).is_none());
        assert!(saved.remove_link(3, "child", true).is_some());
        assert!(saved.remove_link(3, "child", true).is_none());
        assert_eq!(saved.rows.len(), 1);
        assert_eq!(saved.rows[0].id, 11);
        assert_eq!(saved.selected, [11, 11]);
        assert_eq!(saved.delivered, [11]);
    }
}
