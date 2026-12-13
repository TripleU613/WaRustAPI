//! Android 2.26.43.72 Dpl.A0H and DpU.A09 option progress.
use super::{
    DirectPollTally, GroupPollTally, PollCheckpoint,
    edit::{invalidated, retained},
};
use crate::{
    Result,
    model::{ids::ChatId, message::Direction},
    store::{ConsumerId, ReadTx},
    sync::{EventEnvelope, SyncEvent},
};
use std::collections::{BTreeMap, BTreeSet};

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

pub(in crate::store) struct VisibleBallot {
    pub rows: PollCheckpoint,
    pub removed: BTreeSet<String>,
}

impl VisibleBallot {
    // Begin at the original rows. The caller supplies each retained edit
    // once, in journal order, while tracking the question's revision cursor.
    pub(in crate::store) fn for_question(
        tx: &ReadTx<'_>,
        parent: &crate::model::message::Message,
    ) -> Result<Option<Self>> {
        use crate::model::message::MessageContent;
        match &parent.content {
            MessageContent::Poll { options, .. } if options.len() >= 2 => {}
            MessageContent::AndroidPoll { poll, quoted: None }
                if !poll.quiz && !poll.images && poll.options.len() >= 2 => {}
            _ => return Ok(None),
        }
        Ok(PollCheckpoint::ballot_rows(tx, parent)?.map(Self::from_rows))
    }

    fn from_rows(rows: PollCheckpoint) -> Self {
        Self {
            rows,
            removed: BTreeSet::new(),
        }
    }

    pub(in crate::store::poll) fn load(
        tx: &ReadTx<'_>,
        saved: &EventEnvelope,
        consumer: &ConsumerId,
    ) -> Result<Option<Self>> {
        let SyncEvent::NewMessage(m) = &saved.event else {
            return Ok(None);
        };
        let Some(rows) = PollCheckpoint::ballot_rows(tx, m)? else {
            return Ok(None);
        };
        Self::replay(tx, saved, consumer, rows)
    }

    pub(super) fn replay(
        tx: &ReadTx<'_>,
        saved: &EventEnvelope,
        consumer: &ConsumerId,
        rows: PollCheckpoint,
    ) -> Result<Option<Self>> {
        let SyncEvent::NewMessage(m) = &saved.event else {
            return Ok(None);
        };
        let mut current = Self::from_rows(rows);
        if invalidated(tx, consumer, saved, &m.key, |next| {
            current.apply(&m.content, next)
        })? {
            return Ok(None);
        }
        Ok(Some(current))
    }

    pub(in crate::store) fn apply(
        &mut self,
        original: &crate::model::message::MessageContent,
        next: &crate::model::message::MessageContent,
    ) -> bool {
        use crate::model::{message::MessageContent::*, poll_results::PollOptionSource};
        let names: Vec<&str> = match (original, next) {
            (
                Poll {
                    selectable_count: a,
                    ..
                },
                Poll {
                    selectable_count: b,
                    options,
                    ..
                },
            ) if a == b => options.iter().map(String::as_str).collect(),
            (
                AndroidPoll {
                    poll: a,
                    quoted: None,
                },
                AndroidPoll {
                    poll: b,
                    quoted: None,
                },
            ) if !a.quiz && !a.images => {
                let mut expected = a.clone();
                expected.name.clone_from(&b.name);
                expected.options.clone_from(&b.options);
                let mut before = a.options.iter();
                if &expected != b || !b.options.iter().all(|choice| before.any(|o| o == choice)) {
                    return false;
                }
                b.options.iter().map(|o| o.name.as_str()).collect()
            }
            _ => return false,
        };
        if names.len() < 2 {
            return false;
        }
        // Android 2.26.43.72 16C.A00 0ba4..0c16 keeps original order
        // and separately added options. Never renumber a surviving row.
        let mut seen = BTreeSet::new();
        for row in self.rows.loaded_rows(None).0 {
            let Some(name) = row.name.as_deref() else {
                return false;
            };
            if !seen.insert(name) || self.removed.contains(name) {
                return false;
            }
        }
        let mut kept = names.into_iter().peekable();
        self.rows.rows.retain(|row| {
            if row.source != PollOptionSource::Original {
                return true;
            }
            let Some(name) = row.name.as_deref() else {
                return false;
            };
            if kept.next_if_eq(&name).is_some() {
                return true;
            }
            self.removed.insert(name.to_owned());
            false
        });
        kept.next().is_none()
    }
}

impl PollResults {
    /// Read an observed tally for a retained Android poll. Missing ballots,
    /// ambiguous rows and unsupported parents return None.
    pub fn read(tx: &ReadTx<'_>, expected: &EventEnvelope) -> Result<Option<Self>> {
        Ok(Self::load(tx, expected, false)?.map(|(results, _)| results))
    }

    pub(super) fn for_display(
        tx: &ReadTx<'_>,
        expected: &EventEnvelope,
    ) -> Result<Option<(Self, VisibleBallot)>> {
        Self::load(tx, expected, true)
    }

    fn load(
        tx: &ReadTx<'_>,
        expected: &EventEnvelope,
        display: bool,
    ) -> Result<Option<(Self, VisibleBallot)>> {
        let Some(saved) = retained(tx, expected)? else {
            return Ok(None);
        };
        let SyncEvent::NewMessage(m) = &saved.event else {
            return Ok(None);
        };
        let Some(ballot) = VisibleBallot::load(tx, &saved, &ConsumerId::new("poll-results")?)?
        else {
            return Ok(None);
        };
        let observed = match &m.key.chat {
            ChatId::Direct(_) => DirectPollTally::visible(
                tx,
                &m.key.chat,
                m.key.direction,
                &m.key.id,
                &ballot.removed,
            )?
            .map(|t| (t.voters, t.counts)),
            ChatId::Group(_)
                if m.key.direction == Direction::Incoming && m.key.sender.is_some() =>
            {
                let mut tally = GroupPollTally::read(tx, &m.key)?;
                if let Some(t) = &mut tally
                    && !t.restrict(tx, &m.key, &ballot.removed)?
                {
                    return Ok(None);
                }
                tally.map(|t| (t.voters, t.counts))
            }
            _ => return Ok(None),
        };
        // Android 2.26.43.72 0ft.A03 0142..0186 starts every option at
        // zero, even with no ballots. Only the display assumes an empty list.
        let (voters, counts) = match observed {
            Some(tally) => tally,
            None if display => (0, BTreeMap::new()),
            None => return Ok(None),
        };
        Ok(Self::project(&ballot.rows, voters, counts).map(|results| (results, ballot)))
    }

    fn project(
        checkpoint: &PollCheckpoint,
        voters: usize,
        mut counts: BTreeMap<String, usize>,
    ) -> Option<Self> {
        let mut seen = BTreeSet::new();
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
            row.progress = super::display::progress(
                i32::try_from(row.votes).ok()?,
                i32::try_from(maximum).ok()?,
            );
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

#[test]
fn poll_edit_preserves_added_rows_and_rejects_restoration() {
    use crate::model::{
        message::MessageContent,
        poll_results::{AndroidPoll, AndroidPollOption, PollOptionSource},
    };
    let poll = AndroidPoll {
        version: 6,
        name: "Q".into(),
        options: ["A", "B", "C", "D"]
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
        end_time_ms: Some(100),
        hide_participant_name: None,
        allow_add_option: Some(true),
    };
    let mut rows = PollCheckpoint::originals(&poll);
    rows.rows[3].source = PollOptionSource::Added(10);
    let mut original = poll;
    original.options.pop();
    let content = |poll| MessageContent::AndroidPoll {
        poll: Box::new(poll),
        quoted: None,
    };
    let mut changed = original.clone();
    changed.options.remove(1);
    let original = content(original);
    let mut ballot = VisibleBallot {
        rows,
        removed: BTreeSet::new(),
    };
    let mut late = changed.clone();
    late.end_time_ms = Some(101);
    assert!(!ballot.apply(&original, &content(late)));
    assert!(ballot.apply(&original, &content(changed)));
    assert_eq!(
        ballot
            .rows
            .loaded_rows(None)
            .0
            .iter()
            .map(|r| r.id)
            .collect::<Vec<_>>(),
        [1, 3, 4]
    );
    assert!(ballot.removed.contains("B"));
    assert!(!ballot.apply(&original, &original));
}
