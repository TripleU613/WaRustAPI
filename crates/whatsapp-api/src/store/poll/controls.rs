//! Android 2.26.43.72 Eeb option rules and DGm.A03 row controls.
use super::{
    PollCheckpoint,
    edit::{Creator, creator_rows, retained},
};
use crate::{
    Result,
    model::{
        ids::ContactId,
        jid::{Jid, Server},
        message::{Direction, MessageContent},
        poll_results::{AndroidPoll, PollOptionSource},
    },
    store::{ConsumerId, ReadTx, Table, to_json},
    sync::{EventEnvelope, SyncEvent},
};

/// Runtime settings on the Android poll editor.
#[derive(Clone, Copy, Default, Debug)]
pub struct PollControlRules {
    /// 18c.A00, zero for an active parent.
    pub state: i32,
    /// 08q time in milliseconds.
    pub now_ms: i64,
    /// 18U.A0a, chat JID type 21.
    pub excluded_chat: bool,
    /// 0x9363.
    pub creator_original: bool,
    /// 0x9364.
    pub creator_addition: bool,
    /// 0x9366.
    pub participant_addition: bool,
    /// EWt.A05 and DE7.A0B together.
    pub edit_originals: bool,
    /// EWt.A04 permits the count to fall below two in this editor state.
    pub allow_below_two: bool,
}

/// Local eligibility only. No edits or revocations are dispatched.
#[derive(PartialEq, Eq)]
pub struct PollControls {
    /// 16P.A0F loaded option IDs before editor exclusions.
    pub visible: Vec<i64>,
    /// Eyh.A01 sender-local unresolved proposals, separate from loaded options.
    pub pending: Vec<i64>,
    /// Eeb.A01 over all loaded options, before filtering the editor rows.
    pub any_addition: bool,
    /// Existing option IDs whose DGm.A03 control is enabled.
    pub removable: Vec<i64>,
}
impl std::fmt::Debug for PollControls {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PollControls([redacted])")
    }
}

// FZp.A00 and Eyh.A00 both call 2LE.A0H -> 09F.Auj (0Dx, the account LID).
pub(super) fn own_lid(tx: &ReadTx<'_>) -> Result<Option<ContactId>> {
    let Some(identity) =
        tx.get_json::<serde_json::Value>(Table::Checkpoints, b"login-identity", 1)?
    else {
        return Ok(None);
    };
    let Some(jid) = identity["lid"].as_str().and_then(|s| Jid::parse(s).ok()) else {
        return Ok(None);
    };
    if jid.server != Server::Lid
        || jid.user.is_empty()
        || !jid.user.bytes().all(|b| b.is_ascii_digit())
    {
        return Ok(None);
    }
    Ok(Some(ContactId::from_jid(&jid)?))
}

impl PollCheckpoint {
    pub(super) fn loaded_rows(&self, contributor: Option<i64>) -> (Vec<&super::Row>, Vec<i64>) {
        // 16P.A0F 00d4..0148 partitions before computing ownership or counts.
        let mut rows = Vec::new();
        let mut additions = Vec::new();
        let mut pending = Vec::new();
        for row in &self.rows {
            match row.source {
                PollOptionSource::Original => rows.push(row),
                PollOptionSource::Pending => {
                    if contributor.is_some() && row.contributor == contributor {
                        pending.push(row.id);
                    }
                }
                PollOptionSource::Added(time) => {
                    // Eyh.<clinit>, FgZ.invoke 44/45: F1C.A06 then A02.
                    // 18c.A00 stores the computed label digest as NO_WRAP Base64.
                    let hash = row
                        .digest
                        .as_ref()
                        .map(|bytes| crate::registration::token::standard_base64_padded(bytes));
                    additions.push((time, hash, row));
                }
            }
        }
        additions.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        rows.extend(additions.into_iter().map(|(_, _, row)| row));
        (rows, pending)
    }
}

impl PollControls {
    /// Use one retained creation and the automatic checkpoint. Supply the union
    /// of EWt.A03 and F5D.A03 as excluded row IDs. None means unavailable.
    pub fn read(
        tx: &ReadTx<'_>,
        expected: &EventEnvelope,
        rules: PollControlRules,
        excluded: &[i64],
    ) -> Result<Option<Self>> {
        let Some(saved) = retained(tx, expected)? else {
            return Ok(None);
        };
        let SyncEvent::NewMessage(m) = &saved.event else {
            return Ok(None);
        };
        let MessageContent::AndroidPoll { poll, .. } = &m.content else {
            return Ok(None);
        };
        let Creator::Known(_, current) = creator_rows(tx, &m.key)? else {
            return Ok(None);
        };
        let checkpoint = current.unwrap_or_else(|| PollCheckpoint::originals(poll));
        if !checkpoint.matches_originals(poll) {
            return Ok(None);
        }
        let Some(current) = super::results::VisibleBallot::replay(
            tx,
            &saved,
            &ConsumerId::new("poll-controls")?,
            checkpoint,
        )?
        else {
            return Ok(None);
        };
        let contributor = if let Some(contact) = own_lid(tx)? {
            let key = to_json(&("poll-contributor-v1", tx.generation(), contact))?;
            tx.get_json::<i64>(Table::Inbox, &key, 1)?
                .filter(|id| *id != -1)
        } else {
            None
        };
        Ok(Some(Self::project(
            &current.rows,
            poll,
            m.key.direction == Direction::Outgoing,
            contributor,
            rules,
            excluded,
        )))
    }

    fn project(
        checkpoint: &PollCheckpoint,
        poll: &AndroidPoll,
        creator: bool,
        contributor: Option<i64>,
        rules: PollControlRules,
        excluded: &[i64],
    ) -> Self {
        let (rows, pending) = checkpoint.loaded_rows(contributor);
        let mut result = Self {
            visible: rows.iter().map(|r| r.id).collect(),
            pending,
            any_addition: false,
            removable: Vec::new(),
        };
        if rules.excluded_chat || poll.end_time_ms.is_some_and(|end| end <= rules.now_ms) {
            return result;
        }

        // DGm.A03 00ae..011e subtracts both exclusion sets before the size test.
        let enough =
            rules.allow_below_two || rows.iter().filter(|r| !excluded.contains(&r.id)).count() > 2;
        let mut originals = poll.options.iter();
        for row in rows {
            let original = row.source == PollOptionSource::Original;
            let correct = original && originals.next().is_some_and(|o| o.correct);
            // Eeb.A00 checks the correct flag only in the creator branch.
            let eligible = if creator {
                !correct
                    && if original {
                        rules.creator_original
                    } else {
                        row.child.is_some() && rules.creator_addition
                    }
            } else {
                rules.participant_addition
                    && row.child.is_some()
                    && contributor.is_some()
                    && row.contributor == contributor
            };
            if !eligible {
                continue;
            }
            // Eeb.A01 counts the full list, then skips original rows.
            result.any_addition |= !original && rules.state == 0 && result.visible.len() > 2;
            // DGm.A03 0190..01d8, 0Cf.A0q uses Kotlin whitespace.
            if enough
                && !excluded.contains(&row.id)
                && (!original || rules.edit_originals)
                && row.name.as_deref().is_some_and(|s| {
                    s.chars().any(|c| {
                        !(c.is_whitespace() && c != '\u{85}' || ('\u{1c}'..='\u{1f}').contains(&c))
                    })
                })
            {
                result.removable.push(row.id);
            }
        }
        result
    }
}

#[test]
fn poll_controls_protect_answer_and_count_visible_rows() {
    use crate::model::poll_results::AndroidPollOption;
    let poll = AndroidPoll {
        version: 6,
        name: "Q".into(),
        options: ["A", "B", "C"]
            .into_iter()
            .map(|name| AndroidPollOption {
                name: name.into(),
                hash: None,
                correct: name == "B",
            })
            .collect(),
        selectable_count: 1,
        quiz: true,
        images: false,
        end_time_ms: Some(10),
        hide_participant_name: None,
        allow_add_option: None,
    };
    let checkpoint = PollCheckpoint::originals(&poll);
    let rules = PollControlRules {
        creator_original: true,
        edit_originals: true,
        now_ms: 9,
        ..Default::default()
    };
    let visible = |rules, excluded: &[i64]| {
        PollControls::project(&checkpoint, &poll, true, None, rules, excluded).removable
    };
    let a = checkpoint.rows[0].id;
    let c = checkpoint.rows[2].id;
    assert_eq!(visible(rules, &[]), [a, c]);
    assert!(visible(rules, &[c]).is_empty());
    assert_eq!(
        visible(
            PollControlRules {
                allow_below_two: true,
                ..rules
            },
            &[c]
        ),
        [a]
    );
    for off in [
        PollControlRules {
            creator_original: false,
            ..rules
        },
        PollControlRules {
            edit_originals: false,
            ..rules
        },
        PollControlRules {
            excluded_chat: true,
            ..rules
        },
        PollControlRules {
            now_ms: 10,
            ..rules
        },
    ] {
        assert!(visible(off, &[]).is_empty());
    }

    // 0xfc starts with '/' in Base64 and sorts before 0x00 ('A').
    let mut checkpoint = checkpoint;
    for (id, time, byte) in [(31, 7, 0), (32, 7, 252), (33, 6, 0), (34, 7, 0)] {
        checkpoint.rows.push(super::Row {
            id,
            child: Some(id),
            contributor: Some(9),
            digest: Some([byte; 32]),
            name: Some(id.to_string()),
            hash: None,
            source: PollOptionSource::Added(time),
            stanza_id: None,
        });
    }
    let view = PollControls::project(
        &checkpoint,
        &poll,
        true,
        None,
        PollControlRules {
            creator_addition: true,
            ..rules
        },
        &[32],
    );
    assert_eq!(&view.visible[3..], &[33, 32, 31, 34]);
    assert_eq!(view.removable, [a, c, 33, 31, 34]);
    assert!(view.any_addition);
}
