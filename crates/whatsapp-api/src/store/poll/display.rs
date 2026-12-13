//! Android 2.26.43.72 DpU.A09 count visibility and quiz feedback.
use super::{PollResults, QuizChoice, QuizFeedback};
use crate::{
    Result,
    model::message::MessageContent,
    store::ReadTx,
    sync::{EventEnvelope, SyncEvent},
};

/// Android 7g4 newsletter roles.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NewsletterRole {
    /// 7g4.A03.
    Guest,
    /// 7g4.A05.
    Subscribed,
    /// 7g4.A02.
    Admin,
    /// 7g4.A04.
    Owner,
}

/// Fields read by 7KM.A0t on the chat's NewsletterInfo.
#[derive(Clone, Copy)]
pub struct NewsletterViewer {
    /// 7KM.A05.
    pub role: NewsletterRole,
    /// 7KM.A0Q. The producer of this flag is unverified.
    pub a0q: bool,
}

impl std::fmt::Debug for NewsletterViewer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NewsletterViewer([redacted])")
    }
}

/// One option's count display after DpU.A09 binding.
#[derive(PartialEq, Eq)]
pub struct PollDisplayRow {
    /// Local option ID.
    pub id: i64,
    /// None when the count label is hidden.
    pub votes: Option<i32>,
    /// Hidden count bars are reset to zero.
    pub progress: u8,
    /// None for a regular poll.
    pub feedback: Option<QuizChoice>,
}
impl std::fmt::Debug for PollDisplayRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PollDisplayRow([redacted])")
    }
}

impl PollDisplayRow {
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
        let restricted = matches!(
            viewer,
            Some(NewsletterViewer {
                role: NewsletterRole::Guest | NewsletterRole::Subscribed,
                a0q: false
            })
        );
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
                        feedback,
                    }
                })
                .collect(),
        )
    }

    /// Bind retained direct or incoming group rows and this account's quiz
    /// choices in the same transaction. Newsletter ingestion is separate.
    pub fn read(tx: &ReadTx<'_>, expected: &EventEnvelope) -> Result<Option<Vec<Self>>> {
        let Some(results) = PollResults::read(tx, expected)? else {
            return Ok(None);
        };
        let SyncEvent::NewMessage(m) = &expected.event else {
            return Ok(None);
        };
        let MessageContent::AndroidPoll { poll, .. } = &m.content else {
            return Ok(None);
        };
        let feedback = if poll.quiz {
            let Some(answers) = QuizFeedback::read(tx, expected)? else {
                return Ok(None);
            };
            Some(answers)
        } else {
            None
        };
        let counts = results
            .rows
            .iter()
            .map(|r| (r.id, r.votes as i32))
            .collect::<Vec<_>>();
        Ok(Self::bind(&counts, feedback.as_ref(), None))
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
    use NewsletterRole::*;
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
        if matches!(role, Guest | Subscribed) {
            assert!(rows.iter().all(|r| r.votes.is_none() && r.progress == 0));
        } else {
            assert_eq!(rows[0].votes, Some(2));
            assert_eq!(rows[0].progress, 66);
        }
        for shown in [
            bind(role, true, Some(&hidden)),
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
    assert_eq!(rows[0].votes, Some(0));
    assert_eq!(rows[0].progress, 0);
}
