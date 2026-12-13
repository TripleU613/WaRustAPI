//! Android 2.26.43.72 Dpl.A0H and FGJ.C6b ballot preview.
use super::quiz::personal;
use crate::{
    Result,
    model::message::MessageContent,
    store::{
        ConsumerId, ReadTx,
        poll::{edit::retained, results::VisibleBallot},
    },
    sync::{EventEnvelope, SyncEvent},
};
use std::collections::BTreeSet;

/// Current personal choices and visible options from one retained poll.
pub struct PollSelection {
    visible: Vec<i64>,
    checked: Vec<i64>,
    labels: Vec<String>,
    quiz: bool,
    limit: u32,
    end: Option<i64>,
}

impl std::fmt::Debug for PollSelection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PollSelection([redacted])")
    }
}

/// What a tap would offer to the Android callback. No dispatch occurs.
#[derive(PartialEq, Eq)]
pub enum PollTap {
    /// No listener at the deadline or with message field A0M equal to 20.
    Disabled,
    /// FGJ.C6b ignores subsequent quiz answers.
    AnsweredQuiz,
    /// The local option is absent or unresolved.
    UnknownOption,
    /// Empty callback list, invoked directly.
    Withdraw,
    /// Ordered IDs offered to 6pv.A02. Its callback can still be declined.
    Propose(Vec<i64>),
}
impl std::fmt::Debug for PollTap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PollTap([redacted])")
    }
}

impl PollSelection {
    /// Load the latest resolved personal ballot. An unknown identity,
    /// ambiguous label or stale parent returns None.
    pub fn read(tx: &ReadTx<'_>, expected: &EventEnvelope) -> Result<Option<Self>> {
        let Some(saved) = retained(tx, expected)? else {
            return Ok(None);
        };
        let SyncEvent::NewMessage(m) = &saved.event else {
            return Ok(None);
        };
        let (quiz, limit, end) = match &m.content {
            MessageContent::AndroidPoll { poll, .. } => {
                (poll.quiz, poll.selectable_count, poll.end_time_ms)
            }
            MessageContent::Poll {
                selectable_count, ..
            } => (false, *selectable_count, None),
            _ => return Ok(None),
        };
        let Some(mut selected) = personal(tx, &m.key)? else {
            return Ok(None);
        };
        let Some(VisibleBallot {
            rows: checkpoint,
            removed,
        }) = VisibleBallot::load(tx, &saved, &ConsumerId::new("poll-selection")?)?
        else {
            return Ok(None);
        };
        selected.retain(|name| !removed.contains(name));
        let mut ordered = Vec::new();
        let mut labels = BTreeSet::new();
        let mut visible = Vec::new();
        let mut checked = Vec::new();
        for row in checkpoint.loaded_rows(None).0 {
            let Some(name) = row.name.as_deref() else {
                return Ok(None);
            };
            if !labels.insert(name) || visible.contains(&row.id) || row.id == -1 {
                return Ok(None);
            }
            visible.push(row.id);
            ordered.push(name.to_owned());
            if selected.remove(name) {
                checked.push(row.id)
            }
        }
        if !selected.is_empty() {
            return Ok(None);
        }
        Ok(Some(Self {
            visible,
            checked,
            labels: ordered,
            quiz,
            limit,
            end,
        }))
    }

    /// Build an unsent PollVote from a fresh retained parent and one tap.
    /// This never submits a vote, handles consent or updates a ballot.
    pub fn draft(
        tx: &ReadTx<'_>,
        expected: &EventEnvelope,
        id: i64,
        now_ms: i64,
        message_status: Option<i32>,
    ) -> Result<Option<MessageContent>> {
        let Some(current) = Self::read(tx, expected)? else {
            return Ok(None);
        };
        let SyncEvent::NewMessage(m) = &expected.event else {
            return Ok(None);
        };
        let Some(selected) = current.draft_labels(id, now_ms, message_status) else {
            return Ok(None);
        };
        // F1F.A05 calls F1A.A01 with the creation key and sender.
        // retained() has already checked the entire supplied event for equality.
        Ok(Some(MessageContent::PollVote {
            target: crate::model::message::MessageRef { key: m.key.clone() },
            selected,
        }))
    }

    fn draft_labels(
        &self,
        id: i64,
        now_ms: i64,
        message_status: Option<i32>,
    ) -> Option<Vec<String>> {
        use sha2::{Digest, Sha256};
        let ids = match self.tap(id, now_ms, message_status) {
            PollTap::Withdraw => return Some(Vec::new()),
            PollTap::Propose(ids) => ids,
            _ => return None,
        };
        let names: Vec<_> = self
            .visible
            .iter()
            .zip(&self.labels)
            .filter(|(id, _)| ids.contains(id))
            .map(|(_, name)| name.clone())
            .collect();
        let hashes: Vec<_> = names
            .iter()
            .map(|name| Sha256::digest(name.as_bytes()))
            .collect();
        (names.len() == ids.len()
            && crate::model::poll_results::valid_selection(&hashes, self.limit))
        .then_some(names)
    }

    /// Local option IDs in the same order as the rendered rows.
    pub fn visible(&self) -> &[i64] {
        &self.visible
    }

    /// Selected IDs in display order.
    pub fn checked(&self) -> &[i64] {
        &self.checked
    }

    /// Preview one tap from the saved snapshot. Supply Android 18U.A0M
    /// when present. Multi-choice candidates still need downstream validation.
    pub fn tap(&self, id: i64, now_ms: i64, message_status: Option<i32>) -> PollTap {
        // Dpl.A0H 0074..009e and 01c0, F3D.A04 closes at equality.
        if self.end.is_some_and(|end| end <= now_ms) || message_status == Some(20) {
            return PollTap::Disabled;
        }
        if !self.visible.contains(&id) {
            return PollTap::UnknownOption;
        }
        if self.quiz && !self.checked.is_empty() {
            return PollTap::AnsweredQuiz;
        }
        // FGJ.C6b 006c..0092 considers just the clicked checkbox for
        // limit one. Otherwise 07Z.A14 pairs options with checkbox views.
        let ids: Vec<_> = self
            .visible
            .iter()
            .copied()
            .filter(|row| {
                (*row == id || self.limit != 1) && (self.checked.contains(row) ^ (*row == id))
            })
            .collect();
        if ids.is_empty() {
            PollTap::Withdraw
        } else {
            PollTap::Propose(ids)
        }
    }
}

#[test]
fn preview_android_taps() {
    use PollTap::*;
    let mut s = PollSelection {
        visible: vec![1, 2, 15, 14],
        checked: vec![14],
        labels: vec!["A".into(), "B".into(), " C ".into(), "D".into()],
        quiz: false,
        limit: 1,
        end: Some(10),
    };
    assert_eq!(s.tap(14, 9, None), Withdraw);
    assert_eq!(s.tap(15, 9, None), Propose(vec![15]));
    assert_eq!(s.tap(2, 10, None), Disabled);
    assert_eq!(s.tap(2, 9, Some(20)), Disabled);
    assert_eq!(s.tap(11, 9, None), UnknownOption);
    s.limit = 0;
    assert_eq!(s.tap(15, 9, None), Propose(vec![15, 14]));
    s.checked = vec![1, 14];
    s.limit = 2;
    assert_eq!(s.tap(15, 9, None), Propose(vec![1, 15, 14]));
    assert!(s.draft_labels(15, 9, None).is_none());
    assert_eq!(s.draft_labels(14, 9, None).unwrap(), ["A"]);
    s.limit = 0;
    assert_eq!(s.draft_labels(15, 9, None).unwrap(), ["A", " C ", "D"]);
    assert_eq!(s.tap(14, 9, None), Propose(vec![1]));
    assert_eq!(s.checked(), [1, 14]);
    s.quiz = true;
    assert_eq!(s.tap(1, 9, None), AnsweredQuiz);
    s.checked.clear();
    assert_eq!(s.tap(2, 9, None), Propose(vec![2]));
}
