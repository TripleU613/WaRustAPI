//! Resolve received options in journal order without changing the ballot ledger.
use super::PollProposals;
use crate::{
    Error, Result,
    model::{
        ids::{ChatId, EventCursor, MessageId},
        message::{Direction, MessageContent, MessageKey},
        poll_results::{
            AndroidPoll, PollAddition, PollOptionDecision, PollOptionRow, PollOptionSource,
        },
    },
    store::ReadTx,
    sync::SyncEvent,
};

/// An incoming proposal retained by the local conflict rules.
pub struct WinningProposal {
    /// Original journal position.
    pub cursor: EventCursor,
    /// Child identity, including contributor.
    pub key: MessageKey,
    /// Resolved server time used for conflict comparisons.
    pub time_ms: i64,
    /// Original untrimmed proposal.
    pub proposal: PollAddition,
}

impl std::fmt::Debug for WinningProposal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("WinningProposal([redacted])")
    }
}

/// Read-only projection over a supplied original poll and indexed proposals.
#[derive(Debug)]
pub struct ResolvedPoll {
    /// Effective maximum including original options.
    pub limit: usize,
    /// Surviving additions in row order.
    pub additions: Vec<WinningProposal>,
    /// Own copies and proposals without a usable timestamp.
    pub deferred: usize,
    /// Rejected duplicates and later entries that lost a duplicate comparison.
    pub duplicates: usize,
    /// Rejected or displaced entries at capacity.
    pub capacity: usize,
}

impl ResolvedPoll {
    fn consider(&mut self, poll: &AndroidPoll, candidate: WinningProposal) {
        use PollOptionDecision::*;
        let original = poll.options.len();
        let rows: Vec<_> = poll
            .options
            .iter()
            .map(|o| PollOptionRow {
                name: Some(o.name.as_str()),
                hash: o.hash.as_deref(),
                source: PollOptionSource::Original,
                stanza_id: None,
            })
            .chain(self.additions.iter().map(|o| PollOptionRow {
                name: Some(o.proposal.name.as_str()),
                hash: o.proposal.hash.as_deref(),
                source: PollOptionSource::Added(o.time_ms),
                stanza_id: Some(o.key.id.as_str()),
            }))
            .collect();
        // FZp.CwC 0338..034c inserts a capacity winner, then removes the
        // displaced row at 0454. 03e4 updates a duplicate in place.
        match candidate.proposal.resolve_option(
            &rows,
            self.limit,
            Some(candidate.time_ms),
            Some(candidate.key.id.as_str()),
        ) {
            Insert => self.additions.push(candidate),
            Deferred => self.deferred += 1,
            Duplicate => self.duplicates += 1,
            Capacity => self.capacity += 1,
            ReplaceDuplicate(i) => {
                self.duplicates += 1;
                self.additions[i - original] = candidate;
            }
            Displace(i) => {
                self.capacity += 1;
                self.additions.remove(i - original);
                self.additions.push(candidate);
            }
        }
    }
}

impl PollProposals {
    /// Resolve retained incoming proposals for this original Android poll.
    /// Reads the saved option limit where transport properties are available.
    /// Run backfill first for journals created before parent indexing.
    pub fn resolve(
        tx: &ReadTx<'_>,
        chat: &ChatId,
        creator: &str,
        parent: &MessageId,
        poll: &AndroidPoll,
    ) -> Result<ResolvedPoll> {
        #[cfg(all(
            feature = "experimental-signal-crypto",
            feature = "experimental-noise",
            feature = "experimental-transport"
        ))]
        // Fg4.invoke 01d6..01e0 reads 0x580 through 00E.A0a.
        let property = crate::transport::abprops::property_value_in(tx, 0x580)?;
        #[cfg(not(all(
            feature = "experimental-signal-crypto",
            feature = "experimental-noise",
            feature = "experimental-transport"
        )))]
        let property = None;
        Self::resolve_with_property(tx, chat, creator, parent, poll, property)
    }

    /// Resolve a supplied 0x580 value against the same read snapshot.
    pub fn resolve_with_property(
        tx: &ReadTx<'_>,
        chat: &ChatId,
        creator: &str,
        parent: &MessageId,
        poll: &AndroidPoll,
        property: Option<i32>,
    ) -> Result<ResolvedPoll> {
        if poll.allow_add_option != Some(true)
            || poll.quiz
            || poll.images
            || poll.options.is_empty()
            || poll.options.len() > 12
        {
            return Err(Error::invalid("poll", "ineligible proposal parent"));
        }
        let mut view = ResolvedPoll {
            limit: PollAddition::option_limit(property),
            additions: Vec::new(),
            deferred: 0,
            duplicates: 0,
            capacity: 0,
        };
        // Links run newest first. Retain page boundaries only, then replay
        // oldest first so equal timestamps keep the first matching label.
        const PAGE: usize = 64;
        let mut starts = Vec::new();
        let mut start = None;
        let mut page = loop {
            let page = Self::read(tx, chat, creator, parent, start, PAGE)?;
            let Some(next) = page.next else { break page };
            starts.push(start);
            start = Some(next);
        };
        loop {
            for envelope in page.events.into_iter().rev() {
                let SyncEvent::NewMessage(m) = envelope.event else {
                    unreachable!("validated proposal page")
                };
                let MessageContent::PollOptionAdded(p) = m.content else {
                    unreachable!("validated proposal content")
                };
                // FZp.CwC 006a..0082 and 0410..043c distinguish own-copy
                // timestamps. Journal direction alone cannot establish an ACK.
                let Some(time_ms) = m
                    .server_timestamp
                    .map(|t| t.0)
                    .filter(|t| *t >= 0 && m.key.direction == Direction::Incoming)
                else {
                    view.deferred += 1;
                    continue;
                };
                if poll.end_time_ms.is_some_and(|end| time_ms > end) {
                    return Err(Error::invalid(
                        "poll",
                        "proposal outside supplied parent deadline",
                    ));
                }
                view.consider(
                    poll,
                    WinningProposal {
                        cursor: envelope.cursor,
                        key: m.key,
                        time_ms,
                        proposal: *p,
                    },
                );
            }
            let Some(previous) = starts.pop() else { break };
            page = Self::read(tx, chat, creator, parent, previous, PAGE)?;
        }
        Ok(view)
    }
}
