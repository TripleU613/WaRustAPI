//! Read-only creator edit validation from a retained poll creation.
use super::PollCheckpoint;
use crate::{
    Result,
    model::{
        ids::EventCursor,
        jid::{Jid, Server},
        message::{Direction, MessageChange, MessageContent, MessageKey},
        poll_results::{AndroidPollOption, PollEditError},
    },
    store::{ConsumerId, ReadTx, Table},
    sync::{EventEnvelope, SyncEvent},
};

/// Outcome for the selected account and retained message.
#[derive(Debug, PartialEq, Eq)]
pub enum PollEditCheck {
    /// The option-retention rules passed. No edit was sent.
    Allowed,
    /// The original event is unavailable, has changed or was removed.
    Stale,
    /// No reliable creator lookup or multiple independent sets of additions.
    UnresolvedCreator,
    /// The loaded creation or options failed validation.
    Refused(PollEditError),
}

impl PollCheckpoint {
    /// Re-read a saved creation and its automatically maintained options under
    /// one read transaction. Trimmed history propagates a cursor error.
    /// The count covers successful additions outside the current checkpoint.
    pub fn check_journal_edit(
        tx: &ReadTx<'_>,
        expected: &EventEnvelope,
        kept: &[AndroidPollOption],
        new_additions: usize,
    ) -> Result<PollEditCheck> {
        use PollEditCheck::*;
        if expected.account_generation != tx.generation()
            || expected.account_id != *tx.store.account_id()
            || expected.cursor == EventCursor::START
        {
            return Ok(Stale);
        }
        let consumer = ConsumerId::new("poll-edit-check")?;
        let Some(saved) = tx
            .read_events(&consumer, EventCursor(expected.cursor.0 - 1), 1)?
            .events
            .pop()
        else {
            return Ok(Stale);
        };
        if saved != *expected {
            return Ok(Stale);
        }
        let SyncEvent::NewMessage(m) = &saved.event else {
            return Ok(Stale);
        };
        // EYm.A00 uses the saved key, never a caller's direction.
        if m.key.direction != Direction::Outgoing {
            return Ok(Refused(PollEditError::NotCreator));
        }
        let addable = match &m.content {
            MessageContent::AndroidPoll { poll, .. } => poll.allow_add_option == Some(true),
            MessageContent::Poll { .. } => false,
            _ => return Ok(Refused(PollEditError::NotPoll)),
        };
        if superseded(tx, &consumer, &saved, &m.key)? {
            return Ok(Stale);
        }
        let mut checkpoint = None;
        if addable {
            // Synchronized outgoing events have no sender. Use the same local
            // account identities as incoming proposal resolution in parent.rs.
            let Some(identity) =
                tx.get_json::<serde_json::Value>(Table::Checkpoints, b"login-identity", 1)?
            else {
                return Ok(UnresolvedCreator);
            };
            let mut found = false;
            let mut sender_matches = m.key.sender.is_none();
            for (field, server) in [("pn", Server::User), ("lid", Server::Lid)] {
                if identity[field].is_null() {
                    continue;
                }
                let Some(jid) = identity[field]
                    .as_str()
                    .and_then(|s| Jid::parse(s).ok())
                    .map(|j| j.to_non_ad())
                else {
                    return Ok(UnresolvedCreator);
                };
                if jid.server != server
                    || jid.user.is_empty()
                    || !jid.user.bytes().all(|b| b.is_ascii_digit())
                {
                    return Ok(UnresolvedCreator);
                }
                found = true;
                sender_matches |= m
                    .key
                    .sender
                    .as_ref()
                    .is_some_and(|s| s.contact.jid() == &jid);
                if let Some(rows) = Self::read_inbox(tx, &m.key.chat, &jid.to_string(), &m.key.id)?
                    && checkpoint.replace(rows).is_some()
                {
                    return Ok(UnresolvedCreator);
                }
            }
            if !found || !sender_matches {
                return Ok(UnresolvedCreator);
            }
        }
        let snapshot = checkpoint.as_ref().map(Self::snapshot);
        Ok(
            match m.check_poll_edit(snapshot.as_ref(), kept, new_additions) {
                Ok(()) => Allowed,
                Err(e) => Refused(e),
            },
        )
    }
}

fn superseded(
    tx: &ReadTx<'_>,
    consumer: &ConsumerId,
    saved: &EventEnvelope,
    key: &MessageKey,
) -> Result<bool> {
    let same =
        |k: &MessageKey| k.direction == key.direction && k.chat == key.chat && k.id == key.id;
    let mut after = saved.cursor;
    loop {
        let batch = tx.read_events(consumer, after, 128)?;
        for row in batch.events {
            if row.account_generation != saved.account_generation {
                continue;
            }
            let stale = match row.event {
                SyncEvent::ChatCleared { chat, .. } => chat == key.chat,
                SyncEvent::MessageDeleted(k) => same(&k),
                SyncEvent::NewMessage(m) => same(&m.key),
                SyncEvent::MessageUpdated(u) => {
                    same(&u.key)
                        && matches!(
                            u.change,
                            MessageChange::Revoked { .. } | MessageChange::Edited(_)
                        )
                }
                _ => false,
            };
            if stale {
                return Ok(true);
            }
        }
        if !batch.has_more {
            return Ok(false);
        }
        after = batch.ack_cursor;
    }
}
