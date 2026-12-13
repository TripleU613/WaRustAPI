//! Local poll counts from authenticated incoming and own-device updates.
use crate::{
    Result,
    model::{
        ids::{AccountGeneration, ChatId, MessageId},
        message::{Direction, MessageKey},
    },
    store::{ReadTx, Table, to_json},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Serialize, Deserialize)]
struct Ballot {
    time_ms: i64,
    selected: BTreeSet<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct Ballots {
    peer: Option<Ballot>,
    own: Option<Ballot>,
}

/// Counts over locally observed, fully resolved direct ballots. Option names
/// are private. Missing entries have no observed selections.
#[derive(PartialEq, Eq)]
pub struct DirectPollTally {
    /// Number of nonempty latest ballots.
    pub voters: usize,
    /// Exact poll label to number of voters selecting it.
    pub counts: BTreeMap<String, usize>,
}

impl std::fmt::Debug for DirectPollTally {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DirectPollTally([redacted])")
    }
}

fn key(
    generation: AccountGeneration,
    chat: &ChatId,
    direction: Direction,
    id: &MessageId,
) -> Result<Vec<u8>> {
    to_json(&("direct-ballots-v1", generation, chat, direction, id))
}

impl DirectPollTally {
    /// Read the current generation's direct tally. Direction belongs to the
    /// parent poll. None means no complete ballot has been recorded.
    pub fn read(
        tx: &ReadTx<'_>,
        chat: &ChatId,
        direction: Direction,
        id: &MessageId,
    ) -> Result<Option<Self>> {
        if !matches!(chat, ChatId::Direct(_)) {
            return Ok(None);
        }
        let Some(ballots) =
            tx.get_json::<Ballots>(Table::Inbox, &key(tx.generation(), chat, direction, id)?, 1)?
        else {
            return Ok(None);
        };
        let mut counts = BTreeMap::new();
        let mut voters = 0;
        // 2.26.43.72 0ft.A03 0136..0186 counts list membership per ballot.
        for vote in [ballots.peer, ballots.own].into_iter().flatten() {
            voters += usize::from(!vote.selected.is_empty());
            for name in vote.selected {
                *counts.entry(name).or_default() += 1;
            }
        }
        Ok(Some(Self { voters, counts }))
    }

    #[cfg(all(
        feature = "experimental-signal-crypto",
        feature = "experimental-noise",
        feature = "experimental-transport"
    ))]
    pub(crate) fn record(
        tx: &mut crate::store::WriteTx<'_>,
        event: &crate::sync::SyncEvent,
        payload: &[u8],
        own: bool,
    ) -> Result<()> {
        use crate::{model::message::MessageChange, sync::SyncEvent, transport::polls};
        let SyncEvent::MessageUpdated(update) = event else {
            return Ok(());
        };
        let MessageChange::PollVote {
            selected,
            unresolved,
            ..
        } = &update.change
        else {
            return Ok(());
        };
        if !matches!(&update.key.chat, ChatId::Direct(_)) || !unresolved.is_empty() {
            return Ok(());
        }
        let Some(time_ms) = polls::vote_key_fields(payload).and_then(|v| v.sender_timestamp_ms)
        else {
            return Ok(());
        };
        let k = key(
            tx.generation(),
            &update.key.chat,
            update.key.direction,
            &update.key.id,
        )?;
        let mut ballots = tx
            .get_json::<Ballots>(Table::Inbox, &k, 1)?
            .unwrap_or_default();
        let slot = if own {
            &mut ballots.own
        } else {
            &mut ballots.peer
        };
        // 0ft.A04 00da..0100 rejects strictly older sender timestamps.
        // EeA.A01 0014..0084 deletes prior selections even for an empty vote.
        if slot.as_ref().is_some_and(|old| old.time_ms > time_ms) {
            return Ok(());
        }
        *slot = Some(Ballot {
            time_ms,
            selected: selected.iter().cloned().collect(),
        });
        tx.put_json(Table::Inbox, &k, 1, &ballots)
    }
}

/// Latest complete ballots observed on a received group poll. The voter
/// count excludes withdrawals. Labels remain private even in debug output.
#[derive(PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct GroupPollTally {
    /// Number of user identities with a nonempty ballot.
    pub voters: usize,
    /// Number of voters selecting each exact label. Zero entries are omitted.
    pub counts: BTreeMap<String, usize>,
}

impl std::fmt::Debug for GroupPollTally {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GroupPollTally([redacted])")
    }
}

impl GroupPollTally {
    fn scope(generation: AccountGeneration, parent: &MessageKey) -> Result<Option<Vec<u8>>> {
        let (ChatId::Group(group), Direction::Incoming, Some(author)) =
            (&parent.chat, parent.direction, &parent.sender)
        else {
            return Ok(None);
        };
        // Same group and wire ID may name polls by different participants.
        to_json(&(
            "group-tally-v1",
            generation,
            group,
            &author.contact,
            &parent.id,
        ))
        .map(Some)
    }

    /// Read using the parent key from a group PollVote update. None means
    /// an unsupported key or no resolved ballot in this account generation.
    pub fn read(tx: &ReadTx<'_>, parent: &MessageKey) -> Result<Option<Self>> {
        let Some(scope) = Self::scope(tx.generation(), parent)? else {
            return Ok(None);
        };
        tx.get_json(Table::Inbox, &scope, 1)
    }

    #[cfg(all(
        feature = "experimental-signal-crypto",
        feature = "experimental-noise",
        feature = "experimental-transport"
    ))]
    pub(crate) fn record(
        tx: &mut crate::store::WriteTx<'_>,
        event: &crate::sync::SyncEvent,
        payload: &[u8],
    ) -> Result<()> {
        use crate::{Error, model::message::MessageChange, sync::SyncEvent, transport::polls};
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
        if !unresolved.is_empty() {
            return Ok(());
        }
        let Some(scope) = Self::scope(tx.generation(), &update.key)? else {
            return Ok(());
        };
        let Some(time_ms) = polls::vote_key_fields(payload).and_then(|k| k.sender_timestamp_ms)
        else {
            return Ok(());
        };
        let voter = to_json(&("group-ballot-v1", &scope, &by.contact))?;
        let prior = tx.get_json::<Ballot>(Table::Inbox, &voter, 1)?;
        // 2.26.43.72 0ft.A04 00da..0100 rejects strictly older votes.
        if prior.as_ref().is_some_and(|b| b.time_ms > time_ms) {
            return Ok(());
        }
        let invalid = || Error::invalid("poll", "inconsistent group vote totals");
        let mut totals = match tx.get_json::<Self>(Table::Inbox, &scope, 1)? {
            Some(t) => t,
            None if prior.is_none() => Self::default(),
            None => return Err(invalid()),
        };
        let old = prior.map(|b| b.selected).unwrap_or_default();
        let next = Ballot {
            time_ms,
            selected: selected.iter().cloned().collect(),
        };
        // 0ft.A03 00b0..00fc adjusts only the two set differences.
        for label in old.difference(&next.selected) {
            let n = totals.counts.get_mut(label).ok_or_else(invalid)?;
            *n = n.checked_sub(1).ok_or_else(invalid)?;
            if *n == 0 {
                totals.counts.remove(label);
            }
        }
        for label in next.selected.difference(&old) {
            let n = totals.counts.entry(label.clone()).or_default();
            *n = n.checked_add(1).ok_or_else(invalid)?;
        }
        totals.voters = totals
            .voters
            .checked_sub(usize::from(!old.is_empty()))
            .and_then(|n| n.checked_add(usize::from(!next.selected.is_empty())))
            .ok_or_else(invalid)?;
        // Keep the timestamp even for an empty ballot so older votes stay stale.
        tx.put_json(Table::Inbox, &voter, 1, &next)?;
        tx.put_json(Table::Inbox, &scope, 1, &totals)
    }
}
