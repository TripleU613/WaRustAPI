//! Android 2.26.43.72 Dpl.A0H and DpU.A09 option progress.
use super::{
    DirectPollTally, GroupPollTally, PollCheckpoint,
    edit::{Creator, creator_rows, retained, superseded},
};
use crate::{
    Result,
    model::{
        ids::ChatId,
        message::{Direction, MessageContent},
    },
    store::{ConsumerId, ReadTx},
    sync::{EventEnvelope, SyncEvent},
};
use std::collections::BTreeMap;

/// One visible choice in the loaded Android poll.
#[derive(PartialEq, Eq)]
pub struct PollResultRow {
    /// Local option ID in the parent checkpoint.
    pub id: i64,
    /// Observed votes selecting this option.
    pub votes: usize,
    /// Relative bar length from 0 through 100.
    pub progress: u8,
}

/// Local poll counts in loader order, including zero-count options.
#[derive(PartialEq, Eq)]
pub struct PollResults {
    /// Distinct observed nonempty ballots.
    pub voters: usize,
    /// Original options followed by accepted additions.
    pub rows: Vec<PollResultRow>,
}

impl std::fmt::Debug for PollResultRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PollResultRow([redacted])")
    }
}
impl std::fmt::Debug for PollResults {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PollResults([redacted])")
    }
}

impl PollResults {
    /// Read an observed tally for a retained Android poll. Missing ballots,
    /// ambiguous rows and unsupported parents return None.
    pub fn read(tx: &ReadTx<'_>, expected: &EventEnvelope) -> Result<Option<Self>> {
        let Some(saved) = retained(tx, expected)? else {
            return Ok(None);
        };
        let SyncEvent::NewMessage(m) = &saved.event else {
            return Ok(None);
        };
        let MessageContent::AndroidPoll { poll, .. } = &m.content else {
            return Ok(None);
        };
        if poll.hide_participant_name == Some(true)
            || superseded(tx, &ConsumerId::new("poll-results")?, &saved, &m.key)?
        {
            return Ok(None);
        }
        let checkpoint = if poll.allow_add_option == Some(true) {
            let Creator::Known(_, current) = creator_rows(tx, &m.key)? else {
                return Ok(None);
            };
            current.unwrap_or_else(|| PollCheckpoint::originals(poll))
        } else {
            PollCheckpoint::originals(poll)
        };
        if !checkpoint.matches_originals(poll) {
            return Ok(None);
        }
        let observed = match &m.key.chat {
            ChatId::Direct(_) => {
                DirectPollTally::read(tx, &m.key.chat, m.key.direction, &m.key.id)?
                    .map(|t| (t.voters, t.counts))
            }
            ChatId::Group(_) if m.key.direction == Direction::Incoming => {
                GroupPollTally::read(tx, &m.key)?.map(|t| (t.voters, t.counts))
            }
            _ => None,
        };
        Ok(observed.and_then(|(voters, counts)| Self::project(&checkpoint, voters, counts)))
    }

    fn project(
        checkpoint: &PollCheckpoint,
        voters: usize,
        mut counts: BTreeMap<String, usize>,
    ) -> Option<Self> {
        let mut seen = std::collections::BTreeSet::new();
        let mut rows = Vec::new();
        // Dpl.A0H 009e..00d2 takes the maximum over 18c.A0A.
        let mut maximum = 0;
        for row in checkpoint.loaded_rows(None).0 {
            let name = row.name.as_deref()?;
            if !seen.insert(name) {
                return None;
            }
            let votes = counts.remove(name).unwrap_or_default();
            if votes > voters {
                return None;
            }
            maximum = maximum.max(votes);
            rows.push(PollResultRow {
                id: row.id,
                votes,
                progress: 0,
            });
        }
        if !counts.is_empty() {
            return None;
        }
        for row in &mut rows {
            // DpU.A09 026c..0296 and 0552..055a, signed Dalvik mul-int.
            let scaled = i32::try_from(row.votes).ok()?.wrapping_mul(100);
            row.progress = scaled
                .checked_div(i32::try_from(maximum).ok()?)
                .unwrap_or_default()
                .clamp(0, 100) as u8;
        }
        Some(Self { voters, rows })
    }
}

#[test]
fn poll_progress_uses_peak_and_rejects_ambiguous_labels() {
    use crate::model::poll_results::{AndroidPoll, AndroidPollOption};
    let mut checkpoint = PollCheckpoint::originals(&AndroidPoll {
        version: 6,
        name: "Q".into(),
        options: ["C", "A", "B", "D"]
            .into_iter()
            .map(|name| AndroidPollOption {
                name: name.into(),
                hash: None,
                correct: false,
            })
            .collect(),
        selectable_count: 1,
        quiz: false,
        images: false,
        end_time_ms: None,
        hide_participant_name: None,
        allow_add_option: None,
    });
    let counts = BTreeMap::from([("A".into(), 3), ("B".into(), 2), ("C".into(), 1)]);
    let results = PollResults::project(&checkpoint, 6, counts.clone()).unwrap();
    assert_eq!(
        results
            .rows
            .iter()
            .map(|r| (r.id, r.progress))
            .collect::<Vec<_>>(),
        [(1, 33), (2, 100), (3, 66), (4, 0)]
    );
    assert!(
        PollResults::project(&checkpoint, 0, BTreeMap::new())
            .unwrap()
            .rows
            .iter()
            .all(|r| r.progress == 0)
    );
    assert!(PollResults::project(&checkpoint, 2, counts.clone()).is_none());
    assert!(PollResults::project(&checkpoint, 1, BTreeMap::from([("stale".into(), 1)])).is_none());
    checkpoint.rows[3].name = Some("A".into());
    assert!(PollResults::project(&checkpoint, 6, counts).is_none());
}
