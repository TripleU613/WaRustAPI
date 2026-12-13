//! Android 2.26.43.72 FZp.CxR and Cw9 applied to retained local children.
use super::{
    PollCheckpoint,
    edit::{Creator, creator_rows, retained_record, superseded},
    local::reservation_key,
};
use crate::{
    Result,
    model::{
        ids::{AccountGeneration, EventCursor, MessageId},
        message::{Direction, MessageContent},
        poll_results::{
            PollAckResult, PollAddition, PollChildVisibility, PollMessageViews, PollOptionAck,
        },
    },
    store::{ConsumerId, ProtocolStore, Table, to_json},
    sync::{EventEnvelope, SyncEvent},
};

/// Offline inputs for one acknowledgement. This does not authenticate a
/// network event or establish that the pending proposal was transmitted.
#[derive(Clone, Copy)]
pub struct LocalPollAck {
    /// Current 18c.A00.
    pub parent_state: i32,
    /// Child 18U.B96().
    pub status: i32,
    /// Acknowledged time in milliseconds.
    pub time_ms: i64,
    /// Effective Android 0x580 property.
    pub limit_property: Option<i32>,
    /// Android 0x9416 displacement mode.
    pub displacement_property: i32,
}

impl LocalPollAck {
    /// Resolve only the reserved child of this journal creation. The writer
    /// owns the entire decision. Missing or stale linkage returns Unresolved.
    pub fn apply(
        self,
        store: &ProtocolStore,
        expected: &EventEnvelope,
        child_id: &MessageId,
    ) -> Result<(PollAckResult, PollChildVisibility)> {
        use PollAckResult::*;
        let unresolved = (Unresolved, PollChildVisibility::Unchanged);
        store.write(|tx| {
            let read = store.read_snapshot()?;
            let Some(saved) = retained_record(&read, expected)? else {
                return Ok(unresolved);
            };
            let SyncEvent::NewMessage(parent) = &saved.event else {
                return Ok(unresolved);
            };
            let MessageContent::AndroidPoll { poll, .. } = &parent.content else {
                return Ok(unresolved);
            };
            let chat = &parent.key.chat;
            let key = reservation_key(tx.generation(), chat, child_id)?;
            let Some(at) = tx.get_json::<EventCursor>(Table::Inbox, &key, 1)? else {
                return Ok(unresolved);
            };
            if at <= saved.cursor || tx.generation() != read.generation() {
                return Ok(unresolved);
            }
            let consumer = ConsumerId::new("local-poll-ack")?;
            let Some(entry) = read
                .read_events(&consumer, EventCursor(at.0 - 1), 1)?
                .events
                .pop()
            else {
                return Ok(unresolved);
            };
            let SyncEvent::NewMessage(child) = &entry.event else {
                return Ok(unresolved);
            };
            let MessageContent::PollOptionAdded(proposal) = &child.content else {
                return Ok(unresolved);
            };
            if entry.cursor != at
                || entry.account_generation != tx.generation()
                || child.key.direction != Direction::Outgoing
                || child.key.chat != *chat
                || child.key.id != *child_id
                || proposal.poll_id != parent.key.id
                || superseded(&read, &consumer, &entry, &child.key)?
            {
                return Ok(unresolved);
            }
            let Creator::Known(owner, Some(stored)) = creator_rows(&read, &parent.key)? else {
                return Ok(unresolved);
            };
            // Same cursor-to-row mapping as save_local_option.
            let Some(id) = i64::try_from(at.0).ok().and_then(|n| n.checked_add(1)) else {
                return Ok(unresolved);
            };
            if owner.to_string() != proposal.creator || !stored.matches_originals(poll) {
                return Ok(unresolved);
            }
            let Some(visible) = super::results::VisibleBallot::replay(
                &read,
                &saved,
                &consumer,
                PollCheckpoint::capture(&stored.snapshot(), Default::default()),
            )?
            else {
                return Ok(unresolved);
            };
            // Only the saved pending child can transition to the late status.
            // Never downgrade an already accepted row on a conflicting replay.
            let mut matching = stored.rows.iter().filter(|r| r.child == Some(id));
            let Some(row) = matching.next() else {
                return Ok(unresolved);
            };
            if matching.next().is_some()
                || row.stanza_id.as_deref() != Some(child_id.as_str())
                || row.name.as_deref() != Some(proposal.name.as_str())
                || row.digest != Some(proposal.digest)
            {
                return Ok(unresolved);
            }
            use crate::model::poll_results::PollOptionSource;
            match row.source {
                PollOptionSource::Added(_) => {
                    return Ok((AlreadyResolved, PollChildVisibility::Unchanged));
                }
                PollOptionSource::Original => return Ok(unresolved),
                PollOptionSource::Pending => {}
            }
            // Fcy.run 0192..01be and 18U.A0J set 0x15 before update reason 0x17.
            const LATE: i32 = 21;
            let status_key = status_key(tx.generation(), at)?;
            if tx.get_json::<i32>(Table::Inbox, &status_key, 1)? == Some(LATE) {
                return Ok((PastDeadline, PollChildVisibility::Unchanged));
            }
            // F3D.A05 uses strict greater-than, unlike local creation.
            if self.time_ms > 0 && poll.end_time_ms.is_some_and(|end| self.time_ms > end) {
                tx.put_json(Table::Inbox, &status_key, 1, &LATE)?;
                return Ok((PastDeadline, PollChildVisibility::Unchanged));
            }
            // 16C.A00 0ba4..0c16 removes only originals. FZp.Cw9
            // resolves capacity against the surviving rows. Preserve the
            // full creation prefix for future parent verification.
            let mut state = visible.rows.snapshot();
            let removed = visible.removed.len();
            let originals = poll.options.len();
            if removed != 0
                && stored
                    .rows
                    .iter()
                    .take(originals)
                    .any(|r| r.source != PollOptionSource::Original)
            {
                return Ok(unresolved);
            }
            let mut views = PollMessageViews {
                persisted: stored.modes.clone(),
                ..Default::default()
            };
            let mut outcome = state.acknowledge_with_views(
                proposal,
                PollOptionAck {
                    from_me: true,
                    child: id,
                    status: self.status,
                    parent_state: self.parent_state,
                    time_ms: self.time_ms,
                },
                PollAddition::option_limit(self.limit_property),
                &mut views,
                self.displacement_property,
            );
            // 16P.A0E preserves references on a replacement. 16P.A01
            // removes them on displacement. Decision indexes are pre-update.
            use crate::model::poll_results::PollOptionDecision::{Displace, ReplaceDuplicate};
            if let Accepted(decision @ (ReplaceDuplicate(i) | Displace(i))) = outcome.0 {
                // Added rows follow the full original prefix in storage.
                let i = i + removed;
                outcome.0 = Accepted(if matches!(decision, ReplaceDuplicate(_)) {
                    ReplaceDuplicate(i)
                } else {
                    Displace(i)
                });
                let old = stored.rows[i]
                    .name
                    .as_deref()
                    .ok_or_else(|| crate::Error::invalid("poll", "missing accepted label"))?;
                let next =
                    matches!(decision, ReplaceDuplicate(_)).then_some(proposal.name.as_str());
                super::ballots::change_option(tx, chat, proposal, old, next)?;
            }
            if matches!(outcome.0, Accepted(_) | Duplicate | Capacity) {
                let scope = PollCheckpoint::inbox_key(
                    store,
                    tx.generation(),
                    chat,
                    &proposal.creator,
                    &proposal.poll_id,
                )?;
                if removed != 0 {
                    state.rows.splice(
                        ..originals - removed,
                        stored.snapshot().rows.into_iter().take(originals),
                    );
                }
                tx.put_json(
                    Table::Checkpoints,
                    &scope,
                    1,
                    &PollCheckpoint::capture(&state, views.persisted),
                )?;
                #[cfg(all(
                    feature = "experimental-signal-crypto",
                    feature = "experimental-noise",
                    feature = "experimental-transport"
                ))]
                if matches!(outcome.0, Accepted(_)) && parent.key.direction == Direction::Incoming {
                    super::ballots::reconcile(tx, chat, proposal, poll, &visible.removed)?;
                }
            }
            Ok(outcome)
        })
    }
}

impl std::fmt::Debug for LocalPollAck {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LocalPollAck([redacted])")
    }
}

pub(super) fn status_key(generation: AccountGeneration, at: EventCursor) -> Result<Vec<u8>> {
    to_json(&("poll-child-status-v1", generation, at))
}
