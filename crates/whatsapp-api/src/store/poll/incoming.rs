//! Apply a retained incoming DiW.121 child to an encrypted poll checkpoint.
use super::{PollCheckpoint, Row, save_preview};
use crate::{
    Error, Result,
    model::{
        ids::EventCursor,
        message::{Direction, MessageContent, MessageKey},
        poll_results::{
            PollAddition, PollChildVisibility, PollMessageViews, PollOptionDecision,
            PollOptionSource,
        },
        preview::{ChatPreview, PreviewQuery},
    },
    store::{ConsumerId, Table, WriteTx, preview::PreviewKey},
    sync::SyncEvent,
};

/// Android row mappings supplied by the caller for one validated incoming message.
/// Use journal order and the same chat mapping that seeded the checkpoint.
pub struct IncomingPollOption<'a> {
    /// Retained journal entry.
    pub cursor: EventCursor,
    /// Local add_option_message_row_id.
    pub child: i64,
    /// Resolved contributor_jid_row_id.
    pub contributor: i64,
    /// Reserved new option row ID. Duplicate replacements reuse the old ID.
    pub option: i64,
    /// Current child view mode.
    pub mode: Option<i32>,
    /// Effective input property 0x580, absent for the default.
    pub limit_property: Option<i32>,
    /// Android property 0x9416.
    pub displacement_property: i32,
    /// Expected chat preview checkpoint.
    pub prior: Option<ChatPreview>,
    /// Available rows for this chat before reconciliation.
    pub query: PreviewQuery<'a>,
}
impl std::fmt::Debug for IncomingPollOption<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("IncomingPollOption([redacted])")
    }
}

impl IncomingPollOption<'_> {
    /// Load the original event by cursor and check its full key. Apply the decision,
    /// child visibility, references, preview and replay marker together. None means
    /// a replay. Propagate errors out of the transaction for rollback.
    pub fn apply(
        self,
        tx: &mut WriteTx<'_>,
        chat: PreviewKey,
        expected: &MessageKey,
        load: impl FnMut(i64) -> Option<(i64, Option<i32>)>,
    ) -> Result<Option<(PollOptionDecision, PollChildVisibility)>> {
        let invalid = || Error::invalid("poll", "unresolved incoming option mapping");
        if self.cursor == EventCursor::START
            || self.child <= 0
            || self.contributor <= 0
            || expected.direction != Direction::Incoming
            || expected.sender.is_none()
        {
            return Err(invalid());
        }
        let event = tx
            .read_events(
                &ConsumerId::new("poll-incoming")?,
                EventCursor(self.cursor.0 - 1),
                1,
            )?
            .events
            .pop()
            .ok_or_else(invalid)?;
        if event.cursor != self.cursor || event.account_generation != tx.generation() {
            return Err(invalid());
        }
        let SyncEvent::NewMessage(m) = event.event else {
            return Err(invalid());
        };
        if &m.key != expected {
            return Err(invalid());
        }
        self.apply_message(tx, Some(chat), &m, &Default::default(), load)
    }

    pub(super) fn apply_message(
        self,
        tx: &mut WriteTx<'_>,
        chat: Option<PreviewKey>,
        m: &crate::model::message::Message,
        removed: &std::collections::BTreeSet<String>,
        load: impl FnMut(i64) -> Option<(i64, Option<i32>)>,
    ) -> Result<Option<(PollOptionDecision, PollChildVisibility)>> {
        use PollOptionDecision::*;
        let expected = &m.key;
        let invalid = || Error::invalid("poll", "unresolved incoming option mapping");
        let MessageContent::PollOptionAdded(p) = &m.content else {
            return Err(invalid());
        };
        let namespace = if chat.is_some() {
            "incoming-option-v1"
        } else {
            "inbox-option-v1"
        };
        let marker = crate::store::to_json(&(namespace, tx.generation(), expected))?;
        if tx.get_json::<bool>(Table::Inbox, &marker, 1)?.is_some() {
            return Ok(None);
        }
        let Some(time) = m.server_timestamp.map(|t| t.0).filter(|t| *t >= 0) else {
            return Ok(Some((Deferred, PollChildVisibility::Unchanged)));
        };
        let key = match chat {
            Some(chat) => PollCheckpoint::key(tx.store, chat, p)?,
            None => PollCheckpoint::inbox_key(
                tx.store,
                tx.generation(),
                &expected.chat,
                &p.creator,
                &p.poll_id,
            )?,
        };
        let mut poll = tx
            .get_json::<PollCheckpoint>(Table::Checkpoints, &key, 1)?
            .ok_or_else(invalid)?;
        if poll.rows.iter().any(|r| r.child == Some(self.child)) {
            return Err(invalid());
        }
        let state = poll.snapshot();
        // 16C.A00 0ba4..0c16. Resolve against active options, then
        // translate the winning position back to the stored checkpoint.
        let (positions, rows): (Vec<_>, Vec<_>) = state
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                r.option.source != PollOptionSource::Original
                    || !r.option.name.is_some_and(|n| removed.contains(n))
            })
            .map(|(i, r)| (i, r.option))
            .unzip();
        if state.rows.len() - rows.len() != removed.len() {
            return Err(invalid());
        }
        let decision = p.resolve_option(
            &rows,
            PollAddition::option_limit(self.limit_property),
            Some(time),
            Some(expected.id.as_str()),
        );
        let decision = match decision {
            ReplaceDuplicate(i) => ReplaceDuplicate(positions[i]),
            Displace(i) => Displace(positions[i]),
            other => other,
        };
        let before = self
            .prior
            .map_or([None; 2], |c| [Some(c.display.id), Some(c.last.id)]);
        let mut views = PollMessageViews {
            persisted: std::mem::take(&mut poll.modes),
            preview: before,
            ..Default::default()
        };
        if views
            .persisted
            .insert(self.child, self.mode)
            .is_some_and(|old| old != self.mode)
        {
            return Err(invalid());
        }
        let (changed, effect) = match decision {
            Duplicate | Capacity => (Some(self.child), views.hide(self.child)),
            Deferred => return Ok(Some((Deferred, PollChildVisibility::Unchanged))),
            Insert | ReplaceDuplicate(_) | Displace(_) => {
                // Android 2.26.43.72 16P.A02 001a..00d8. Keep sender hash
                // and calculated digest distinct, even for equivalent labels.
                let mut row = Row {
                    id: self.option,
                    child: Some(self.child),
                    contributor: Some(self.contributor),
                    digest: Some(p.digest),
                    name: Some(p.name.clone()),
                    hash: p.hash.clone(),
                    source: PollOptionSource::Added(time),
                    stanza_id: Some(expected.id.as_str().to_owned()),
                };
                if !matches!(decision, ReplaceDuplicate(_))
                    && (self.option <= 0
                        || poll.rows.iter().any(|r| r.id == self.option)
                        || poll.selected.contains(&self.option)
                        || poll.delivered.contains(&self.option))
                {
                    return Err(invalid());
                }
                if let ReplaceDuplicate(i) | Displace(i) = decision {
                    let old = poll.rows[i].id;
                    let child = poll.rows[i].child.ok_or_else(invalid)?;
                    if !views.persisted.contains_key(&child)
                        || poll
                            .rows
                            .iter()
                            .filter(|r| r.id == old || r.child == Some(child))
                            .count()
                            != 1
                    {
                        return Err(invalid());
                    }
                    if chat.is_none() {
                        let prior = poll.rows[i].name.as_deref().ok_or_else(invalid)?;
                        let replacement =
                            matches!(decision, ReplaceDuplicate(_)).then_some(p.name.as_str());
                        super::ballots::change_option(tx, &expected.chat, p, prior, replacement)?;
                    }
                    if matches!(decision, ReplaceDuplicate(_)) {
                        // 16P.A0E updates by _id. Existing votes retain their target.
                        row.id = old;
                        poll.rows[i] = row;
                    } else {
                        // FZp.CwC 0338/0454 -> 16P.A0D -> A01 deletes both vote lists.
                        poll.rows.push(row);
                        poll.rows.remove(i);
                        poll.selected.retain(|id| *id != old);
                        poll.delivered.retain(|id| *id != old);
                    }
                    (
                        Some(child),
                        views.displace(child, self.displacement_property),
                    )
                } else {
                    poll.rows.push(row);
                    (None, PollChildVisibility::Unchanged)
                }
            }
        };
        let updates = views.refresh(before, changed, effect, self.query);
        if let Some(chat) = chat {
            save_preview(tx, chat, self.prior, updates, load)?;
        }
        poll.modes = views.persisted;
        tx.put_json(Table::Checkpoints, &key, 1, &poll)?;
        tx.put_json(Table::Inbox, &marker, 1, &true)?;
        Ok(Some((decision, effect)))
    }
}
