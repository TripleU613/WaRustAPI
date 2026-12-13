//! Read-only creator edit validation from a retained poll creation.
use super::PollCheckpoint;
use crate::{
    Result,
    model::{
        ids::{ChatId, EventCursor},
        jid::{Jid, Server},
        message::{Direction, MessageChange, MessageContent, MessageKey},
        poll_results::{
            AndroidPollOption, LocalPollError, LocalPollRules, PollEditError, PollOptionSource,
            PreparedPollOption,
        },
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
        let Some(saved) = retained(tx, expected)? else {
            return Ok(Stale);
        };
        let SyncEvent::NewMessage(m) = &saved.event else {
            return Ok(Stale);
        };
        // EYm.A00 uses the saved key, never a caller's direction.
        if m.key.direction != Direction::Outgoing {
            return Ok(Refused(PollEditError::NotCreator));
        }
        let checkpoint = match &m.content {
            MessageContent::AndroidPoll { poll, .. } => {
                let rows = if poll.allow_add_option == Some(true) {
                    let Creator::Known(_, rows) = creator_rows(tx, &m.key)? else {
                        return Ok(UnresolvedCreator);
                    };
                    rows
                } else {
                    None
                };
                let current = rows.unwrap_or_else(|| Self::originals(poll));
                if !current.matches_originals(poll) {
                    return Ok(Refused(PollEditError::SnapshotMismatch));
                }
                current
            }
            MessageContent::Poll { .. } => {
                let Some(rows) = Self::ballot_rows(tx, m)? else {
                    return Ok(Stale);
                };
                rows
            }
            _ => return Ok(Refused(PollEditError::NotPoll)),
        };
        let Some(current) = super::results::VisibleBallot::replay(
            tx,
            &saved,
            &ConsumerId::new("poll-edit-check")?,
            checkpoint,
        )?
        else {
            return Ok(Stale);
        };
        // EYm.A00 018c..0202 walks the remaining originals. Pair the
        // projected labels with their original IDs and all accepted additions.
        let mut parent = m.clone();
        match &mut parent.content {
            MessageContent::AndroidPoll { poll, .. } => {
                poll.options.retain(|o| !current.removed.contains(&o.name))
            }
            MessageContent::Poll { options, .. } => {
                options.retain(|name| !current.removed.contains(name))
            }
            _ => return Ok(Stale),
        }
        Ok(
            match parent.check_poll_edit(Some(&current.rows.snapshot()), kept, new_additions) {
                Ok(()) => Allowed,
                Err(e) => Refused(e),
            },
        )
    }
}

pub(super) fn retained(tx: &ReadTx<'_>, expected: &EventEnvelope) -> Result<Option<EventEnvelope>> {
    let Some(saved) = retained_record(tx, expected)? else {
        return Ok(None);
    };
    // Local display policy. The ballot closing time governs voting, while
    // the host's disappearing timer governs access to the whole poll.
    if let SyncEvent::NewMessage(m) = &saved.event
        && (m.ephemerality.view_once
            || !m.within_disappearing_timer(crate::model::time::Timestamp::now()))
    {
        return Ok(None);
    }
    Ok(Some(saved))
}

// Settlement still needs the exact journal record after a poll disappears.
pub(super) fn retained_record(
    tx: &ReadTx<'_>,
    expected: &EventEnvelope,
) -> Result<Option<EventEnvelope>> {
    if expected.account_generation != tx.generation()
        || expected.account_id != *tx.store.account_id()
        || expected.cursor == EventCursor::START
    {
        return Ok(None);
    }
    let consumer = ConsumerId::new("poll-edit-check")?;
    let Some(saved) = tx
        .read_events(&consumer, EventCursor(expected.cursor.0 - 1), 1)?
        .events
        .pop()
    else {
        return Ok(None);
    };
    if saved != *expected {
        return Ok(None);
    }
    Ok(Some(saved))
}

pub(super) enum Creator {
    Unknown,
    Known(Jid, Option<PollCheckpoint>),
}

pub(super) fn creator_rows(tx: &ReadTx<'_>, key: &MessageKey) -> Result<Creator> {
    if key.direction == Direction::Incoming {
        let sender = key.sender.as_ref().map(|s| s.contact.jid());
        let jid = match (&key.chat, sender) {
            (ChatId::Direct(c), s) if s.is_none_or(|j| j == c.jid()) => c.jid(),
            (ChatId::Group(_), Some(j)) => j,
            _ => return Ok(Creator::Unknown),
        };
        return Ok(Creator::Known(
            jid.clone(),
            PollCheckpoint::read_inbox(tx, &key.chat, &jid.to_string(), &key.id)?,
        ));
    }
    let mut checkpoint = None;
    // Synchronized outgoing events have no sender. Use the same local
    // account identities as incoming proposal resolution in parent.rs.
    let Some(identity) =
        tx.get_json::<serde_json::Value>(Table::Checkpoints, b"login-identity", 1)?
    else {
        return Ok(Creator::Unknown);
    };
    let mut owner = None;
    let mut stored_owner = None;
    let mut sender_matches = key.sender.is_none();
    for (field, server) in [("pn", Server::User), ("lid", Server::Lid)] {
        if identity[field].is_null() {
            continue;
        }
        let Some(jid) = identity[field]
            .as_str()
            .and_then(|s| Jid::parse(s).ok())
            .map(|j| j.to_non_ad())
        else {
            return Ok(Creator::Unknown);
        };
        if jid.server != server
            || jid.user.is_empty()
            || !jid.user.bytes().all(|b| b.is_ascii_digit())
        {
            return Ok(Creator::Unknown);
        }
        if owner.is_none() || key.sender.as_ref().is_some_and(|s| s.contact.jid() == &jid) {
            owner = Some(jid.clone());
        }
        sender_matches |= key.sender.as_ref().is_some_and(|s| s.contact.jid() == &jid);
        if let Some(rows) = PollCheckpoint::read_inbox(tx, &key.chat, &jid.to_string(), &key.id)? {
            if checkpoint.replace(rows).is_some() {
                return Ok(Creator::Unknown);
            }
            stored_owner = Some(jid);
        }
    }
    if !sender_matches {
        return Ok(Creator::Unknown);
    }

    Ok(match stored_owner.or(owner) {
        Some(jid) => Creator::Known(jid, checkpoint),
        None => Creator::Unknown,
    })
}

pub(super) fn superseded(
    tx: &ReadTx<'_>,
    consumer: &ConsumerId,
    saved: &EventEnvelope,
    key: &MessageKey,
) -> Result<bool> {
    invalidated(tx, consumer, saved, key, |_| false)
}

pub(super) fn invalidated(
    tx: &ReadTx<'_>,
    consumer: &ConsumerId,
    saved: &EventEnvelope,
    key: &MessageKey,
    mut accept_edit: impl FnMut(&MessageContent) -> bool,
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
                        && match u.change {
                            MessageChange::Revoked { .. } => true,
                            MessageChange::Edited(content) => {
                                u.key != *key || !accept_edit(&content)
                            }
                            _ => false,
                        }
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

/// Read-only preparation against a specific journal creation.
#[derive(Debug, PartialEq, Eq)]
pub enum JournalPollOption {
    /// Validated label and digest before local message creation.
    Prepared(PreparedPollOption),
    /// Creation is absent, changed or deleted.
    Stale,
    /// The event is not an Android poll creation.
    NotPoll,
    /// Missing creator identity or ambiguous checkpoint.
    UnresolvedCreator,
    /// Stored originals disagree with the journal creation.
    SnapshotMismatch,
    /// Android local policy refused the option.
    Refused(LocalPollError),
}

impl PollCheckpoint {
    /// Apply EdN.A00 through label preparation. The journal overrides
    /// rules.from_me. No message is queued or reserved by this read.
    pub fn prepare_journal_option(
        tx: &ReadTx<'_>,
        expected: &EventEnvelope,
        label: &str,
        mut rules: LocalPollRules,
    ) -> Result<JournalPollOption> {
        use JournalPollOption::*;
        let Some(saved) = retained(tx, expected)? else {
            return Ok(Stale);
        };
        let SyncEvent::NewMessage(m) = &saved.event else {
            return Ok(NotPoll);
        };
        let MessageContent::AndroidPoll { poll, .. } = &m.content else {
            return Ok(NotPoll);
        };
        let Creator::Known(_, current) = creator_rows(tx, &m.key)? else {
            return Ok(UnresolvedCreator);
        };
        let checkpoint = current.unwrap_or_else(|| Self::originals(poll));
        if !checkpoint.matches_originals(poll) {
            return Ok(SnapshotMismatch);
        }
        let snapshot = checkpoint.snapshot();
        let Some(visible) = super::results::VisibleBallot::replay(
            tx,
            &saved,
            &ConsumerId::new("poll-edit-check")?,
            Self::capture(&snapshot, Default::default()),
        )?
        else {
            return Ok(Stale);
        };
        rules.from_me = m.key.direction == Direction::Outgoing;
        Ok(
            match poll.prepare_after_edit(
                Some(&snapshot),
                label,
                rules,
                |_| None,
                visible.removed.len(),
            ) {
                Ok(option) => Prepared(option),
                Err(e) => Refused(e),
            },
        )
    }
    pub(super) fn matches_originals(&self, poll: &crate::model::poll_results::AndroidPoll) -> bool {
        // A reused parent ID must not silently attach another poll's rows.
        let originals = self
            .rows
            .iter()
            .filter(|r| r.source == PollOptionSource::Original)
            .map(|r| (r.name.as_deref(), r.hash.as_deref()));
        originals.eq(poll
            .options
            .iter()
            .map(|o| (Some(o.name.as_str()), o.hash.as_deref())))
    }
}
