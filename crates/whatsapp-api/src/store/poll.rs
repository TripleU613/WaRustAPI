//! Transactional poll option reconciliation on supplied Android message rows.
mod ballots;
mod controls;
pub use controls::{PollControlRules, PollControls};
mod display;
pub use display::PollDisplayRow;
mod newsletter;
pub use newsletter::{NewsletterMarker, NewsletterRole, NewsletterViewer};
mod edit;
mod local;
mod local_ack;
mod removal;
mod results;
#[cfg(all(
    feature = "experimental-signal-crypto",
    feature = "experimental-noise",
    feature = "experimental-transport"
))]
pub(crate) use ballots::record as record_ballot;
pub use ballots::{
    DirectPollTally, GroupPollTally, PollAgent, PollNotice, PollNoticeContext, PollSelection,
    PollTap, QuizChoice, QuizFeedback,
};
pub use edit::{JournalPollOption, PollEditCheck};
pub use local::LocalPollSave;
pub use local_ack::LocalPollAck;
pub use removal::PollChildRemoval;
pub(super) use results::VisibleBallot;
pub use results::{PollResultRow, PollResults};
mod inbox;
mod incoming;
pub use incoming::IncomingPollOption;
mod proposals;
use super::{
    ProtocolStore, ReadTx, Table, WriteTx,
    preview::{PreviewKey, PreviewSave},
};
use crate::{
    Error, Result,
    model::{
        poll_results::{
            PollAckResult, PollAddition, PollChildVisibility, PollMessageViews, PollOptionAck,
            PollOptionRow, PollOptionSnapshot, PollOptionSource, PollStoredOption,
        },
        preview::{ChatPreview, PreviewQuery},
    },
};
pub(super) use proposals::index_proposal;
pub use proposals::{PollProposals, ProposalBackfill, ResolvedPoll, WinningProposal};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize)]
struct Row {
    id: i64,
    child: Option<i64>,
    contributor: Option<i64>,
    digest: Option<[u8; 32]>,
    name: Option<String>,
    hash: Option<String>,
    source: PollOptionSource,
    stanza_id: Option<String>,
}

/// Owned encrypted checkpoint for one poll, including child modes and vote references.
#[derive(Serialize, Deserialize)]
pub struct PollCheckpoint {
    rows: Vec<Row>,
    selected: Vec<i64>,
    delivered: Vec<i64>,
    /// Persisted child modes. Absent children are not loaded.
    pub modes: BTreeMap<i64, Option<i32>>,
}

/// Inputs after Android deadline and parent validation. Supply current available
/// chat rows and the prior encrypted chat snapshot used to prepare them.
#[derive(Debug)]
pub struct PollReconciliation<'a> {
    /// Validated child acknowledgement.
    pub ack: PollOptionAck,
    /// Poll option capacity.
    pub limit: usize,
    /// 1xJ.A00 property 0x9416.
    pub displacement_property: i32,
    /// Prior chat checkpoint, absent for a poll without a chat row.
    pub prior: Option<ChatPreview>,
    /// Rows before this acknowledgement, excluding earlier deletions.
    pub query: PreviewQuery<'a>,
}

impl std::fmt::Debug for PollCheckpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PollCheckpoint([redacted])")
    }
}

impl PollCheckpoint {
    fn capture(state: &PollOptionSnapshot<'_>, modes: BTreeMap<i64, Option<i32>>) -> Self {
        Self {
            rows: state
                .rows
                .iter()
                .map(|r| Row {
                    id: r.id,
                    child: r.child,
                    contributor: r.contributor,
                    digest: r.digest,
                    name: r.option.name.map(str::to_owned),
                    hash: r.option.hash.map(str::to_owned),
                    source: r.option.source,
                    stanza_id: r.option.stanza_id.map(str::to_owned),
                })
                .collect(),
            selected: state.selected.clone(),
            delivered: state.delivered.clone(),
            modes,
        }
    }

    /// Borrow the stored labels and reconstruct both ordered vote reference lists.
    pub fn snapshot(&self) -> PollOptionSnapshot<'_> {
        PollOptionSnapshot {
            rows: self
                .rows
                .iter()
                .map(|r| PollStoredOption {
                    id: r.id,
                    child: r.child,
                    contributor: r.contributor,
                    digest: r.digest,
                    option: PollOptionRow {
                        name: r.name.as_deref(),
                        hash: r.hash.as_deref(),
                        source: r.source,
                        stanza_id: r.stanza_id.as_deref(),
                    },
                })
                .collect(),
            selected: self.selected.clone(),
            delivered: self.delivered.clone(),
        }
    }

    fn key(store: &ProtocolStore, chat: PreviewKey, p: &PollAddition) -> Result<Vec<u8>> {
        if p.creator.is_empty() {
            return Err(Error::invalid("poll", "missing poll creator"));
        }
        let mut logical = chat.key(store)?;
        logical.extend(super::to_json(&(&p.creator, &p.poll_id))?);
        let mut key = b"poll-options:".to_vec();
        key.extend(store.blinded_index(Table::Checkpoints, &logical));
        Ok(key)
    }

    /// Seed a complete poll, keyed by chat, creator and parent message ID.
    /// Returns false without overwriting an existing poll.
    pub fn seed(
        tx: &mut WriteTx<'_>,
        chat: PreviewKey,
        parent: &PollAddition,
        state: &PollOptionSnapshot<'_>,
        modes: BTreeMap<i64, Option<i32>>,
    ) -> Result<bool> {
        let key = Self::key(tx.store, chat, parent)?;
        if tx.get_json::<Self>(Table::Checkpoints, &key, 1)?.is_some() {
            return Ok(false);
        }
        tx.put_json(Table::Checkpoints, &key, 1, &Self::capture(state, modes))?;
        Ok(true)
    }

    /// Read an encrypted poll for the supplied proposal's parent.
    pub fn read(tx: &ReadTx<'_>, chat: PreviewKey, parent: &PollAddition) -> Result<Option<Self>> {
        tx.get_json(Table::Checkpoints, &Self::key(tx.store, chat, parent)?, 1)
    }
}

impl PollReconciliation<'_> {
    /// Reconcile the current stored poll and matching preview in a single write.
    /// Propagate errors to the transaction owner. The lookup returns the loaded
    /// replacement timestamp and mode, or None if the message failed to load.
    pub fn apply(
        self,
        tx: &mut WriteTx<'_>,
        chat: PreviewKey,
        proposal: &PollAddition,
        load: impl FnMut(i64) -> Option<(i64, Option<i32>)>,
    ) -> Result<(PollAckResult, PollChildVisibility)> {
        let key = PollCheckpoint::key(tx.store, chat, proposal)?;
        let Some(stored) = tx.get_json::<PollCheckpoint>(Table::Checkpoints, &key, 1)? else {
            return Ok((PollAckResult::Unresolved, PollChildVisibility::Unchanged));
        };
        let mut state = stored.snapshot();
        let mut views = PollMessageViews {
            persisted: stored.modes.clone(),
            preview: self
                .prior
                .map_or([None; 2], |c| [Some(c.display.id), Some(c.last.id)]),
            ..Default::default()
        };
        // FZp.Cw9 and A04 apply the option decision and child cleanup together here.
        let (result, effect, updates) = state.acknowledge_with_preview(
            proposal,
            self.ack,
            self.limit,
            &mut views,
            self.displacement_property,
            self.query,
        );
        if !matches!(
            result,
            PollAckResult::Accepted(_) | PollAckResult::Capacity | PollAckResult::Duplicate
        ) {
            return Ok((result, effect));
        }
        save_preview(tx, chat, self.prior, updates, load)?;
        let checkpoint = PollCheckpoint::capture(&state, views.persisted);
        tx.put_json(Table::Checkpoints, &key, 1, &checkpoint)?;
        Ok((result, effect))
    }
}

fn save_preview(
    tx: &mut WriteTx<'_>,
    chat: PreviewKey,
    expected: Option<ChatPreview>,
    updates: [Option<crate::model::preview::PreviewPointer>; 2],
    mut load: impl FnMut(i64) -> Option<(i64, Option<i32>)>,
) -> Result<()> {
    if tx.get_json::<ChatPreview>(Table::Checkpoints, &chat.key(tx.store)?, 1)? != expected {
        return Err(Error::invalid("poll", "stale chat preview"));
    }
    if let Some(prior) = expected {
        let next = match updates {
            // 0wZ.A0Y 0192..01c2 applies the mode-nine last pointer first,
            // then the fallback display message. Reason 16 leaves bit 4 clear.
            [Some(display), Some(last)] if display != last => prior
                .hidden_write([None, Some(last)], &mut load)
                .and_then(|c| c.hidden_write([Some(display), None], load)),
            _ => prior.hidden_write(updates, load),
        };
        if let Some(next) = next
            && chat.save(tx, expected, next, None)? != PreviewSave::Updated
        {
            return Err(Error::invalid("poll", "chat preview update failed"));
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests;
