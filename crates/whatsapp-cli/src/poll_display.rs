//! Offline poll row preview using supplied counts and Android view state.
use clap::{Args, ValueEnum};
use whatsapp_api::{
    Error,
    store::poll::{NewsletterRole, NewsletterViewer, PollDisplayRow, QuizChoice, QuizFeedback},
};

#[derive(Clone, Copy, ValueEnum)]
enum Role {
    Guest,
    Subscribed,
    Admin,
    Owner,
}

#[derive(Args)]
pub struct Preview {
    /// Signed counts in option order, separated by commas.
    #[arg(
        long,
        required = true,
        value_delimiter = ',',
        allow_hyphen_values = true
    )]
    counts: Vec<i32>,
    /// Android 18c.A00 poll state. Zero enables the base checkbox.
    #[arg(long, default_value_t = 0, allow_negative_numbers = true)]
    state: i32,
    /// Preview quiz rows. With no selection the answer stays hidden.
    #[arg(long)]
    quiz: bool,
    /// One-based selected quiz option. Supply with --correct and --quiz.
    #[arg(long,requires_all=["quiz","correct"])]
    selected: Option<usize>,
    /// One-based correct quiz option. Supply with --selected and --quiz.
    #[arg(long,requires_all=["quiz","selected"])]
    correct: Option<usize>,
    /// One-based checked positions for a regular poll, separated by commas.
    #[arg(long, value_delimiter=',', conflicts_with_all=["quiz","withdrawn"])]
    checked: Vec<usize>,
    /// Preview a regular poll with a known empty personal ballot.
    #[arg(long, conflicts_with = "quiz")]
    withdrawn: bool,
    /// Newsletter role. Omit for an ordinary chat.
    #[arg(long, value_enum)]
    newsletter: Option<Role>,
    /// Treat the newsletter record as deleted.
    #[arg(long, requires = "newsletter")]
    deleted: bool,
}

impl Preview {
    pub fn run(&self, json: bool) -> Result<(), Error> {
        let viewer = self.newsletter.map(|role| NewsletterViewer {
            role: match role {
                Role::Guest => NewsletterRole::Guest,
                Role::Subscribed => NewsletterRole::Subscribed,
                Role::Admin => NewsletterRole::Admin,
                Role::Owner => NewsletterRole::Owner,
            },
            a0q: self.deleted,
        });
        let counts: Vec<_> = self
            .counts
            .iter()
            .enumerate()
            .map(|(i, &count)| (i as i64 + 1, count))
            .collect();
        if [self.selected, self.correct]
            .into_iter()
            .flatten()
            .any(|i| !(1..=counts.len()).contains(&i))
        {
            return Err(Error::invalid(
                "quiz",
                "expected one-based positions within the supplied rows",
            ));
        }
        let feedback = self.quiz.then(|| QuizFeedback {
            choices: (1..=counts.len())
                .map(|i| {
                    QuizChoice::from_membership(
                        self.selected.map(|selected| selected == i),
                        self.correct == Some(i),
                    )
                })
                .collect(),
        });
        let mut rows = PollDisplayRow::bind(&counts, feedback.as_ref(), viewer)
            .ok_or_else(|| Error::invalid("counts", "expected at least one poll row"))?;
        if self.withdrawn || !self.checked.is_empty() {
            // Android 2.26.43.72 Dpl.A0H 01e6..020a tests personal membership
            // before the quiz branch. Positions stand in for synthetic row IDs.
            for row in &mut rows {
                row.checked = Some(false);
            }
            for &position in &self.checked {
                let Some(row) = position.checked_sub(1).and_then(|i| rows.get_mut(i)) else {
                    return Err(Error::invalid(
                        "checked",
                        "expected one-based positions within the supplied rows",
                    ));
                };
                if row.checked == Some(true) {
                    return Err(Error::invalid("checked", "duplicate position"));
                }
                row.checked = Some(true);
            }
        }
        let outcome = |choice: QuizChoice| match choice {
            QuizChoice::Hidden => "hidden",
            QuizChoice::SelectedCorrect => "selected_correct",
            QuizChoice::SelectedIncorrect => "selected_incorrect",
            QuizChoice::UnselectedCorrect => "unselected_correct",
            QuizChoice::UnselectedIncorrect => "unselected_incorrect",
        };
        if json {
            let output = rows
                .iter()
                .map(|row| {
                    let mut value = serde_json::json!({
                        "position": row.id,
                        "votes": row.votes,
                        "progress": row.progress,
                        "checked": row.checked,
                        "enabled": row.checkbox_enabled(self.state, viewer),
                    });
                    if let Some(choice) = row.feedback {
                        value["feedback"] = outcome(choice).into();
                        if viewer.is_some_and(|v| !v.is_active_manager()) {
                            value["newsletter_drawable"] =
                                format!("0x{:08x}", choice.newsletter_drawable()).into();
                        }
                    }
                    value
                })
                .collect();
            println!("{}", serde_json::Value::Array(output));
        } else {
            for row in rows {
                let votes = row
                    .votes
                    .map_or_else(|| "hidden".to_owned(), |n| n.to_string());
                let checked = match row.checked {
                    None => "unknown",
                    Some(true) => "yes",
                    Some(false) => "no",
                };
                let feedback = row
                    .feedback
                    .map(|choice| format!("  feedback={}", outcome(choice)))
                    .unwrap_or_default();
                println!(
                    "Option {}  votes={votes}  progress={}%  checked={checked}  enabled={}{feedback}",
                    row.id,
                    row.progress,
                    row.checkbox_enabled(self.state, viewer)
                );
            }
        }
        Ok(())
    }
}
