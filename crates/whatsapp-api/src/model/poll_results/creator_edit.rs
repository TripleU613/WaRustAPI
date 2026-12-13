//! Android 2.26.43.72 EYm.A00, scoped to one loaded poll.
use super::{
    AndroidPollOption, PollOptionSnapshot, PollOptionSource, PollStoredOption, conflicts::key,
};

/// First failed creator-edit rule. No option text is retained.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PollEditError {
    /// The original message belongs to another account.
    NotCreator,
    /// The saved message is not a poll creation.
    NotPoll,
    /// The supplied snapshot cannot be matched to the original options.
    SnapshotMismatch,
    /// A supplied correct row is absent, not original or has no identity.
    UnknownAnswer,
    /// The edit would remove the correct original option.
    RemovesAnswer,
    /// A retained key is missing, repeated beyond its multiplicity or reordered.
    InvalidOrder,
    /// Removing original options would leave fewer than two choices.
    TooFewOptions,
}

impl crate::model::message::Message {
    /// Check an edit using this account's saved creation and optional current
    /// rows for the same poll. Supply the snapshot when additions are present.
    /// No message, ballot or stored row is changed.
    pub fn check_poll_edit(
        &self,
        current: Option<&PollOptionSnapshot<'_>>,
        kept: &[AndroidPollOption],
        new_additions: usize,
    ) -> Result<(), PollEditError> {
        use super::PollOptionRow;
        use crate::model::message::{Direction, MessageContent};
        use PollEditError::*;
        // EYm.A00 0004..000c reads 1dW.A02 from the original message key.
        if self.key.direction != Direction::Outgoing {
            return Err(NotCreator);
        }
        let (count, quiz) = match &self.content {
            MessageContent::AndroidPoll { poll, .. } => (poll.options.len(), poll.quiz),
            MessageContent::Poll { options, .. } => (options.len(), false),
            _ => return Err(NotPoll),
        };
        let mut original_rows = current
            .into_iter()
            .flat_map(|snapshot| snapshot.rows.iter())
            .filter(|row| row.option.source == PollOptionSource::Original);
        let mut answer = None;
        let mut fallback = PollOptionSnapshot::default();
        for i in 0..count {
            // FOy.A01 02a8..02be stores correctness on the matching original.
            let (name, hash, correct) = match &self.content {
                MessageContent::AndroidPoll { poll, .. } => {
                    let option = &poll.options[i];
                    (option.name.as_str(), option.hash.as_deref(), option.correct)
                }
                MessageContent::Poll { options, .. } => (options[i].as_str(), None, false),
                _ => return Err(NotPoll),
            };
            let id = if current.is_some() {
                let row = original_rows.next().ok_or(SnapshotMismatch)?;
                if row.option.name != Some(name) || row.option.hash != hash {
                    return Err(SnapshotMismatch);
                }
                row.id
            } else {
                // Same one-based original numbering as the local inbox checkpoint.
                let id = i as i64 + 1;
                fallback.rows.push(PollStoredOption {
                    id,
                    child: None,
                    contributor: None,
                    digest: None,
                    option: PollOptionRow {
                        name: Some(name),
                        hash,
                        source: PollOptionSource::Original,
                        stanza_id: None,
                    },
                });
                id
            };
            if correct && answer.replace(id).is_some() {
                return Err(UnknownAnswer);
            }
        }
        if original_rows.next().is_some() {
            return Err(SnapshotMismatch);
        }
        if quiz != answer.is_some() {
            return Err(UnknownAnswer);
        }
        let snapshot = current.unwrap_or(&fallback);
        if let Some(id) = answer
            && snapshot.rows.iter().filter(|row| row.id == id).count() != 1
        {
            return Err(SnapshotMismatch);
        }
        snapshot.check_creator_edit(true, answer, kept, new_additions)
    }
}

impl PollOptionSnapshot<'_> {
    /// Evaluate a creator edit against loaded rows without modifying ballots.
    /// Supply the existing correct original row ID for quizzes and None for
    /// ordinary polls. Kept options exclude additions. The final argument
    /// counts successful additions not yet reflected in this snapshot.
    /// This checks option retention only, without sending or authorizing an edit.
    pub fn check_creator_edit(
        &self,
        from_me: bool,
        correct_id: Option<i64>,
        kept: &[AndroidPollOption],
        new_additions: usize,
    ) -> Result<(), PollEditError> {
        if !from_me {
            return Err(PollEditError::NotCreator);
        }
        // F1C.A01 keeps only rows with neither A06 nor A07.
        let original = |r: &&PollStoredOption<'_>| r.option.source == PollOptionSource::Original;
        let mut originals = self.rows.iter().filter(original);
        let original_count = originals.clone().count();
        // EYm.A00 0078..00da compares Shm.A00 keys, not proposed answer flags.
        if let Some(id) = correct_id {
            let answer = originals
                .clone()
                .find(|r| r.id == id)
                .and_then(|r| key(r.option.name, r.option.hash))
                .ok_or(PollEditError::UnknownAnswer)?;
            if !kept
                .iter()
                .any(|o| key(Some(&o.name), o.hash.as_deref()).as_ref() == Some(&answer))
            {
                return Err(PollEditError::RemovesAnswer);
            }
        }
        // EYm.A00 018c..0202 consumes a single iterator across all kept keys.
        for choice in kept {
            let wanted = key(Some(&choice.name), choice.hash.as_deref())
                .ok_or(PollEditError::InvalidOrder)?;
            if !originals.any(|r| key(r.option.name, r.option.hash).as_ref() == Some(&wanted)) {
                return Err(PollEditError::InvalidOrder);
            }
        }
        // 3q4.A1U is strict less-than. The minimum applies only on removal.
        // FmU case 15 passes Erj.A00's successful add count or zero.
        if kept.len() < original_count
            && (self.rows.len() - original_count + kept.len()).saturating_add(new_additions) < 2
        {
            return Err(PollEditError::TooFewOptions);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::PollOptionRow;
    use super::*;
    use PollEditError::*;
    use PollOptionSource::*;

    fn row(id: i64, name: &'static str, source: PollOptionSource) -> PollStoredOption<'static> {
        PollStoredOption {
            id,
            child: None,
            contributor: None,
            digest: None,
            option: PollOptionRow {
                name: Some(name),
                hash: Some("image"),
                source,
                stanza_id: None,
            },
        }
    }
    fn choice(name: &str) -> AndroidPollOption {
        AndroidPollOption {
            name: name.into(),
            hash: None,
            correct: false,
        }
    }
    #[test]
    fn creator_edit_preserves_quiz_answer_and_order() {
        let poll = PollOptionSnapshot {
            rows: vec![
                row(1, " A ", Original),
                row(2, "B", Original),
                row(3, "C", Original),
            ],
            selected: vec![2, 1],
            delivered: vec![3],
        };
        let check = |kept: &[AndroidPollOption]| poll.check_creator_edit(true, Some(2), kept, 0);
        assert_eq!(
            poll.check_creator_edit(false, Some(2), &[], 0),
            Err(NotCreator)
        );
        assert_eq!(
            poll.check_creator_edit(true, Some(4), &[], 0),
            Err(UnknownAnswer)
        );
        assert_eq!(check(&[choice("A"), choice("C")]), Err(RemovesAnswer));
        assert_eq!(check(&[choice(" B "), choice("C")]), Ok(()));
        assert_eq!(check(&[choice("B"), choice("A")]), Err(InvalidOrder));
        assert_eq!(check(&[choice("B"), choice("B")]), Err(InvalidOrder));
        assert_eq!(check(&[choice("B")]), Err(TooFewOptions));
        assert_eq!(check(&[choice("A"), choice("B")]), Ok(()));
        assert_eq!(poll.selected, [2, 1]);
        assert_eq!(poll.delivered, [3]);
    }
    #[test]
    fn creator_edit_counts_pending_and_sent_additions_separately() {
        let mut poll = PollOptionSnapshot::default();
        poll.rows.push(row(1, "A", Original));
        assert_eq!(
            poll.check_creator_edit(true, None, &[choice("A")], 0),
            Ok(())
        );
        assert_eq!(
            poll.check_creator_edit(true, None, &[], 1),
            Err(TooFewOptions)
        );
        assert_eq!(poll.check_creator_edit(true, None, &[], 2), Ok(()));
        poll.rows.push(row(2, "X", Pending));
        assert_eq!(poll.check_creator_edit(true, None, &[], 1), Ok(()));
        poll.rows.push(row(3, "Y", Added(0)));
        assert_eq!(poll.check_creator_edit(true, None, &[], 0), Ok(()));
        assert_eq!(
            poll.check_creator_edit(true, None, &[choice("X")], 0),
            Err(InvalidOrder)
        );
        assert_eq!(
            poll.check_creator_edit(true, Some(2), &[], 0),
            Err(UnknownAnswer)
        );
    }
    #[test]
    fn creator_edit_distinguishes_hash_and_label() {
        let poll = PollOptionSnapshot {
            rows: vec![row(1, " ", Original), row(2, "B", Original)],
            ..Default::default()
        };
        let mut hashed = choice("");
        hashed.hash = Some("image".into());
        assert_eq!(
            poll.check_creator_edit(true, Some(1), &[choice("image"), choice("B")], 0),
            Err(RemovesAnswer)
        );
        assert_eq!(
            poll.check_creator_edit(true, Some(1), &[hashed, choice("B")], 0),
            Ok(())
        );
        assert_eq!(
            poll.check_creator_edit(true, None, &[choice("")], 1),
            Err(InvalidOrder)
        );
    }
}
