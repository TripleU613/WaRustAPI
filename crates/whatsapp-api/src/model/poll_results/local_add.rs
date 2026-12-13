//! Offline Android 2.26.43.72 EdN.A00 sender-side option preparation.
use super::{
    AndroidPoll, PollAddition, PollOptionSnapshot,
    conflicts::{Key, key},
};
use sha2::{Digest, Sha256};

/// Runtime inputs from the same poll and chat as the supplied option rows.
#[derive(Clone, Copy, Debug)]
pub struct LocalPollRules {
    /// Creation key belongs to this account.
    pub from_me: bool,
    /// 18c.A00.
    pub state: i32,
    /// 18U.A0a result.
    pub excluded_chat: bool,
    /// Group status from 0Fy.A0A, absent outside applicable groups.
    pub group_status: Option<i32>,
    /// 0x8b5d when the parent permits additions.
    pub participant_enabled: bool,
    /// 0x8bbb for a creator on a closed list.
    pub creator_enabled: bool,
    /// Applicable group override 0x8bbc, absent outside eligible groups.
    pub group_override: Option<bool>,
    /// 08q.A00 clock in milliseconds.
    pub now_ms: i64,
    /// Effective 0x57f count limit.
    pub label_limit: i32,
    /// 0x580 count property.
    pub option_limit: Option<i32>,
}

/// Sender-side refusal before constructing the local option.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalPollError {
    /// Eea feature gates.
    Disabled,
    /// Blank or over either limit.
    InvalidName,
    /// Reserved for callers using older builds without a bundled counter.
    CountRequired,
    /// Persisted options unavailable.
    MissingRows,
    /// State, poll kind, chat or contributor is ineligible.
    Ineligible,
    /// Deadline reached.
    Closed,
    /// No free option slots.
    Full,
    /// Existing trimmed label.
    Duplicate,
}

/// Local DwC data before assignment of a message key.
#[derive(PartialEq, Eq)]
pub struct PreparedPollOption {
    /// Kotlin-trimmed option text.
    pub name: String,
    /// 18c.A00 digest in Android NO_WRAP Base64.
    pub option_sha256: String,
}
impl std::fmt::Debug for PreparedPollOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PreparedPollOption([redacted])")
    }
}

impl AndroidPoll {
    /// Evaluate EdN.A00 on the supplied poll rows. The optional counter
    /// receives the trimmed label when the scalar upper bound exceeds 0x57f.
    /// Returning None selects the bundled Android 2.26.43.72 counter.
    /// No persistence, queueing or transmission occurs.
    pub fn prepare_local_option(
        &self,
        rows: Option<&PollOptionSnapshot<'_>>,
        label: &str,
        rules: LocalPollRules,
        count: impl FnOnce(&str) -> Option<usize>,
    ) -> Result<PreparedPollOption, LocalPollError> {
        self.prepare_after_edit(rows, label, rules, count, 0)
    }

    pub(crate) fn prepare_after_edit(
        &self,
        rows: Option<&PollOptionSnapshot<'_>>,
        label: &str,
        rules: LocalPollRules,
        count: impl FnOnce(&str) -> Option<usize>,
        removed: usize,
    ) -> Result<PreparedPollOption, LocalPollError> {
        use LocalPollError::*;
        // Eea.A00/A01: the group override belongs only to the creator
        // branch when allowAddOption is false.
        let open = self.allow_add_option == Some(true);
        let enabled = if open {
            rules.participant_enabled
        } else {
            rules.from_me && (rules.creator_enabled || rules.group_override == Some(true))
        };
        if !enabled {
            return Err(Disabled);
        }
        let Some(Key::Name(name)) = key(Some(label), None) else {
            return Err(InvalidName);
        };
        // EdN.A00 005a..0082, Jue.A01 counts one per sequence or code point.
        if name.encode_utf16().count() > 2500 || rules.label_limit < 1 {
            return Err(InvalidName);
        }
        let limit = rules.label_limit as usize;
        if name.chars().count() > limit {
            let n = count(name).unwrap_or_else(|| super::emoji::count(name));
            if n == 0 || n > limit {
                return Err(InvalidName);
            }
        }
        let rows = rows.ok_or(MissingRows)?;
        if rules.state != 0 {
            return Err(Ineligible);
        }
        // F3D.A04: equality already closes a local addition.
        if self.end_time_ms.is_some_and(|end| end <= rules.now_ms) {
            return Err(Closed);
        }
        // Etx.A00 and 0Fy.A0a.
        if rules.excluded_chat
            || self.quiz
            || (!rules.from_me && (!open || rules.group_status == Some(3)))
        {
            return Err(Ineligible);
        }
        // Removed originals free capacity, but keep their keys reserved:
        // an old selection must not transfer to a new row with the same label.
        if rows.rows.len().checked_sub(removed).ok_or(MissingRows)?
            >= PollAddition::option_limit(rules.option_limit)
        {
            return Err(Full);
        }
        // 3q5.A0l trims persisted names. A hash cannot stand in for a label.
        if rows
            .rows
            .iter()
            .any(|r| key(r.option.name, None) == Some(Key::Name(name)))
        {
            return Err(Duplicate);
        }
        Ok(PreparedPollOption {
            name: name.into(),
            option_sha256: crate::registration::token::standard_base64_padded(&Sha256::digest(
                name.as_bytes(),
            )),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::{PollOptionRow, PollOptionSource, PollStoredOption};
    use super::*;
    use LocalPollError::*;
    fn fixture() -> (AndroidPoll, LocalPollRules, PollOptionSnapshot<'static>) {
        (
            AndroidPoll {
                version: 6,
                name: "Q".into(),
                options: vec![],
                selectable_count: 1,
                images: false,
                quiz: false,
                end_time_ms: Some(10),
                hide_participant_name: None,
                allow_add_option: Some(true),
            },
            LocalPollRules {
                from_me: false,
                state: 0,
                excluded_chat: false,
                group_status: None,
                participant_enabled: true,
                creator_enabled: false,
                group_override: None,
                now_ms: 9,
                label_limit: 2,
                option_limit: None,
            },
            PollOptionSnapshot {
                rows: vec![PollStoredOption {
                    id: 1,
                    child: None,
                    contributor: None,
                    digest: None,
                    option: PollOptionRow {
                        name: Some(" B "),
                        hash: None,
                        source: PollOptionSource::Original,
                        stanza_id: None,
                    },
                }],
                ..Default::default()
            },
        )
    }
    #[test]
    fn local_option_limits_trim_and_digest() {
        let (p, r, s) = fixture();
        let prepare = |name: &str| p.prepare_local_option(Some(&s), name, r, |_| None);
        let choice = prepare("  A ").unwrap();
        assert_eq!(choice.name, "A");
        assert_eq!(
            choice.option_sha256,
            "VZrq0IJk1XldOQlxjN0Fq9SVcuhP5VWQ7vMaiKCP3/0="
        );
        assert_eq!(format!("{choice:?}"), "PreparedPollOption([redacted])");
        assert_eq!(prepare(" B"), Err(Duplicate));
        assert!(prepare("b").is_ok());
        assert_eq!(prepare("  "), Err(InvalidName));
        assert_eq!(prepare(&"😀".repeat(1251)), Err(InvalidName));
        assert!(prepare("👩‍💻").is_ok());
        assert_eq!(prepare("👩‍💻AB"), Err(InvalidName));
        assert!(
            p.prepare_local_option(Some(&s), " 👩‍💻 ", r, |v| {
                assert_eq!(v, "👩‍💻");
                Some(1)
            })
            .is_ok()
        );
        assert_eq!(
            p.prepare_local_option(Some(&s), "ABC", r, |_| Some(3)),
            Err(InvalidName)
        );
        assert_eq!(
            p.prepare_local_option(None, "A", r, |_| None),
            Err(MissingRows)
        );
    }
    #[test]
    fn local_option_gates_and_deadline() {
        let (mut p, r, s) = fixture();
        let check = |p: &AndroidPoll, r| p.prepare_local_option(Some(&s), "A", r, |_| None);
        assert_eq!(check(&p, LocalPollRules { now_ms: 10, ..r }), Err(Closed));
        assert_eq!(
            check(
                &p,
                LocalPollRules {
                    option_limit: Some(1),
                    ..r
                }
            ),
            Err(Full)
        );
        assert_eq!(
            check(
                &p,
                LocalPollRules {
                    group_status: Some(3),
                    ..r
                }
            ),
            Err(Ineligible)
        );
        assert_eq!(
            check(
                &p,
                LocalPollRules {
                    participant_enabled: false,
                    from_me: true,
                    creator_enabled: true,
                    ..r
                }
            ),
            Err(Disabled)
        );
        p.allow_add_option = None;
        assert_eq!(check(&p, r), Err(Disabled));
        let owner = LocalPollRules {
            from_me: true,
            group_override: Some(true),
            group_status: Some(3),
            ..r
        };
        assert!(check(&p, owner).is_ok());
        p.quiz = true;
        assert_eq!(check(&p, owner), Err(Ineligible));
    }
}
