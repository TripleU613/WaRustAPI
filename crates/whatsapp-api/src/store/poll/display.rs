//! Android 2.26.43.72 DpU.A09 count visibility and quiz feedback.
use super::{NewsletterViewer, PollResults, QuizChoice, QuizFeedback};
use crate::{
    Result,
    model::message::MessageContent,
    store::ReadTx,
    sync::{EventEnvelope, SyncEvent},
};

/// One option's count display after DpU.A09 binding.
#[derive(PartialEq, Eq)]
pub struct PollDisplayRow {
    /// Local option ID.
    pub id: i64,
    /// None when the count label is hidden.
    pub votes: Option<i32>,
    /// Hidden count bars are reset to zero.
    pub progress: u8,
    /// Whether this account selected the row. None when personal
    /// membership is unresolved or no personal selection was supplied.
    pub checked: Option<bool>,
    /// None for a regular poll.
    pub feedback: Option<QuizChoice>,
}
impl std::fmt::Debug for PollDisplayRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PollDisplayRow([redacted])")
    }
}

impl PollDisplayRow {
    /// Android checkbox enabled state. Use the same viewer as for binding.
    /// This is independent of actual tap handling or ballot eligibility.
    pub fn checkbox_enabled(&self, state: i32, viewer: Option<NewsletterViewer>) -> bool {
        // Android 2.26.43.72 Dpl.A0H 024e..025a passes 2LD.A1I(18c.A00)
        // as v35. DpU.A09 01b4..01d8 applies the extra quiz-only AND.
        state == 0 && (self.feedback.is_none() || viewer.is_some_and(|v| !v.is_active_manager()))
    }

    /// Bind ordered (option ID, F1C.A00) rows. Supply feedback for quizzes
    /// in the same order and a viewer only for a resolved NewsletterInfo.
    pub fn bind(
        counts: &[(i64, i32)],
        quiz: Option<&QuizFeedback>,
        viewer: Option<NewsletterViewer>,
    ) -> Option<Vec<Self>> {
        let mut ids = std::collections::BTreeSet::new();
        if counts.is_empty()
            || counts.iter().any(|(id, _)| !ids.insert(*id))
            || quiz.is_some_and(|q| q.choices.len() != counts.len())
        {
            return None;
        }
        // Dpl.A0H 0210..023c chooses DpZ for every row or for none.
        if let Some(q) = quiz
            && q.choices.contains(&QuizChoice::Hidden)
            && q.choices.iter().any(|c| *c != QuizChoice::Hidden)
        {
            return None;
        }
        // DpU.A09 0020..0076 and 0192..01ae, 7KM.A0t.
        let restricted = viewer.is_some_and(|v| !v.is_active_manager());
        let peak = counts.iter().fold(0, |m, (_, v)| m.max(*v));
        Some(
            counts
                .iter()
                .enumerate()
                .map(|(i, &(id, count))| {
                    let feedback = quiz.map(|q| q.choices[i]);
                    let hide = restricted && feedback == Some(QuizChoice::Hidden);
                    // DpU.A09 072a..073e clamps the label separately from the bar.
                    Self {
                        id,
                        votes: (!hide).then_some(count.max(0)),
                        progress: if hide { 0 } else { progress(count, peak) },
                        checked: feedback.map(|choice| {
                            matches!(
                                choice,
                                QuizChoice::SelectedCorrect | QuizChoice::SelectedIncorrect
                            )
                        }),
                        feedback,
                    }
                })
                .collect(),
        )
    }

    /// Bind retained direct or incoming group rows and this account's quiz
    /// choices in the same transaction. Until a ballot is recorded, visible
    /// options show local zeros. Newsletter ingestion is separate.
    pub fn read(tx: &ReadTx<'_>, expected: &EventEnvelope) -> Result<Option<Vec<Self>>> {
        let Some((results, ballot)) = PollResults::for_display(tx, expected)? else {
            return Ok(None);
        };
        let SyncEvent::NewMessage(m) = &expected.event else {
            return Ok(None);
        };
        // Dpl.A0H 0042..0052 reads the personal ballot once, before
        // testing option IDs at 01e6..020a for both quizzes and polls.
        let personal = super::ballots::quiz::personal(tx, &m.key)?;
        let feedback = match &m.content {
            MessageContent::AndroidPoll { poll, .. } if poll.quiz => {
                if poll.allow_add_option == Some(true) {
                    return Ok(None);
                }
                let Some(answers) = personal
                    .as_ref()
                    .and_then(|selected| super::ballots::quiz::feedback(poll, selected))
                else {
                    return Ok(None);
                };
                Some(answers)
            }
            _ => None,
        };
        let counts = results
            .rows
            .iter()
            .map(|r| (r.id, r.votes as i32))
            .collect::<Vec<_>>();
        let Some(mut rows) = Self::bind(&counts, feedback.as_ref(), None) else {
            return Ok(None);
        };
        if feedback.is_none()
            && let Some(mut selected) = personal
        {
            // The tally projection already checked exact label uniqueness.
            // Never expose a partial selection if a chosen label went missing.
            selected.retain(|name| !ballot.removed.contains(name));
            for (row, option) in rows.iter_mut().zip(ballot.rows.loaded_rows(None).0) {
                row.checked = option.name.as_ref().map(|name| selected.remove(name));
            }
            if !selected.is_empty() {
                for row in &mut rows {
                    row.checked = None;
                }
            }
        }
        Ok(Some(rows))
    }
}

// DpU.A09 026c..0296 and 0552..055a, signed Dalvik mul-int.
pub(super) fn progress(value: i32, peak: i32) -> u8 {
    value
        .wrapping_mul(100)
        .checked_div(peak)
        .unwrap_or_default()
        .clamp(0, 100) as u8
}

#[test]
fn newsletter_quiz_count_visibility() {
    use super::NewsletterRole::*;
    let hidden = QuizFeedback {
        choices: vec![QuizChoice::Hidden; 2],
    };
    let revealed = QuizFeedback {
        choices: vec![QuizChoice::SelectedIncorrect, QuizChoice::UnselectedCorrect],
    };
    let bind = |role, a0q, feedback| {
        PollDisplayRow::bind(
            &[(4, 2), (9, 3)],
            feedback,
            Some(NewsletterViewer { role, a0q }),
        )
        .unwrap()
    };
    for role in [Guest, Subscribed, Admin, Owner] {
        let rows = bind(role, false, Some(&hidden));
        assert!(rows.iter().all(|r| r.checked == Some(false)));
        let answered = bind(role, false, Some(&revealed));
        assert_eq!(answered[0].checked, Some(true));
        assert_eq!(answered[1].checked, Some(false));
        if matches!(role, Guest | Subscribed) {
            assert!(rows.iter().all(|r| r.votes.is_none() && r.progress == 0));
        } else {
            assert_eq!(rows[0].votes, Some(2));
            assert_eq!(rows[0].progress, 66);
        }
        let deleted = bind(role, true, Some(&hidden));
        assert!(
            deleted
                .iter()
                .all(|row| row.votes.is_none() && row.progress == 0)
        );
        for shown in [
            bind(role, true, Some(&revealed)),
            bind(role, true, None),
            bind(role, false, Some(&revealed)),
            bind(role, false, None),
        ] {
            assert_eq!(shown[0].votes, Some(2));
            assert_eq!(shown[1].progress, 100);
        }
    }
    assert!(PollDisplayRow::bind(&[(1, 3)], Some(&hidden), None).is_none());
    assert!(PollDisplayRow::bind(&[(1, 3), (1, 4)], None, None).is_none());
    let rows = PollDisplayRow::bind(&[(1, -2), (2, 4)], None, None).unwrap();
    assert_eq!(rows[0].checked, None);
    assert_eq!(rows[0].votes, Some(0));
    assert_eq!(rows[0].progress, 0);
}

#[test]
fn checkbox_binding_is_independent_of_count_visibility() {
    use super::NewsletterRole::*;
    for role in [
        None,
        Some(Guest),
        Some(Subscribed),
        Some(Admin),
        Some(Owner),
    ] {
        for deleted in [false, true] {
            let viewer = role.map(|role| NewsletterViewer { role, a0q: deleted });
            for choice in [
                None,
                Some(QuizChoice::Hidden),
                Some(QuizChoice::SelectedCorrect),
            ] {
                let quiz = choice.map(|c| QuizFeedback { choices: vec![c] });
                let rows = PollDisplayRow::bind(&[(1, 9)], quiz.as_ref(), viewer).unwrap();
                let enabled = choice.is_none()
                    || matches!(role, Some(Guest | Subscribed))
                    || (role.is_some() && deleted);
                assert_eq!(rows[0].checkbox_enabled(0, viewer), enabled);
                for state in [-1, 1, i32::MAX] {
                    assert!(!rows[0].checkbox_enabled(state, viewer));
                }
            }
        }
    }
}
