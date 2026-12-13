//! Android 2.26.43.72 Dpl.A0H per-option quiz feedback.
use super::{Ballot, Ballots, GroupPollTally, key};
use crate::{
    Result,
    model::{
        ids::{ChatId, ContactId},
        jid::{Jid, Server},
        message::{MessageContent, MessageKey},
        poll_results::AndroidPoll,
    },
    store::{
        ConsumerId, ReadTx, Table,
        poll::edit::{retained, superseded},
        to_json,
    },
    sync::{EventEnvelope, SyncEvent},
};

/// Quiz row presentation, in creation order.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum QuizChoice {
    /// DpZ, no current selection.
    Hidden,
    /// DpW.
    SelectedCorrect,
    /// DpY.
    SelectedIncorrect,
    /// DpV.
    UnselectedCorrect,
    /// DpX.
    UnselectedIncorrect,
}
impl QuizChoice {
    /// Bind one row from a resolved personal ballot. None means there is
    /// no active selection on any row. Some(false) means another row was chosen.
    pub fn from_membership(selected: Option<bool>, correct: bool) -> Self {
        // Android 2.26.43.72 Dpl.A0H 01e6..023c and 028c..02b2.
        match (selected, correct) {
            (None, _) => Self::Hidden,
            (Some(true), true) => Self::SelectedCorrect,
            (Some(true), false) => Self::SelectedIncorrect,
            (Some(false), true) => Self::UnselectedCorrect,
            (Some(false), false) => Self::UnselectedIncorrect,
        }
    }

    /// Android 2.26.43.72 drawable ID only for the newsletter quiz branch
    /// where 7KM.A0t is false and the EEC argument is present.
    pub fn newsletter_drawable(self) -> u32 {
        // DpU.A09 01d8..01f4 and 05d0..0610, before applying any tint.
        match self {
            Self::Hidden => 0x7f08_0778,
            Self::SelectedIncorrect => 0x7f08_0545,
            Self::UnselectedIncorrect => 0x7f08_0776,
            Self::SelectedCorrect => 0x7f08_0570,
            Self::UnselectedCorrect => 0x7f08_0775,
        }
    }
}

impl std::fmt::Debug for QuizChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("QuizChoice([redacted])")
    }
}

/// Private feedback for this account's latest resolved quiz ballot.
#[derive(PartialEq, Eq)]
pub struct QuizFeedback {
    /// One state for each original option, without names or voter IDs.
    pub choices: Vec<QuizChoice>,
}
impl std::fmt::Debug for QuizFeedback {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("QuizFeedback([redacted])")
    }
}

impl QuizFeedback {
    /// Read the retained creation and its current personal ballot in one snapshot.
    /// None means unsupported, stale or ambiguous data. No numeric score is inferred.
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
        if !poll.quiz
            || poll.hide_participant_name == Some(true)
            || poll.allow_add_option == Some(true)
            || superseded(tx, &ConsumerId::new("quiz-feedback")?, &saved, &m.key)?
        {
            return Ok(None);
        }
        let Some(selected) = personal(tx, &m.key)? else {
            return Ok(None);
        };
        Ok(feedback(poll, &selected))
    }
}

pub(in crate::store::poll) fn personal(
    tx: &ReadTx<'_>,
    parent: &MessageKey,
) -> Result<Option<std::collections::BTreeSet<String>>> {
    let mut candidates = Vec::new();
    match &parent.chat {
        ChatId::Direct(_) => {
            let k = key(tx.generation(), &parent.chat, parent.direction, &parent.id)?;
            if let Some(vote) = tx
                .get_json::<Ballots>(Table::Inbox, &k, 1)?
                .and_then(|b| b.own)
            {
                candidates.push(vote);
            }
        }
        ChatId::Group(_) => {
            let Some(own) = group_ballots(tx, parent)? else {
                return Ok(None);
            };
            candidates = own;
        }
        _ => return Ok(None),
    }
    // F3D.A02 starts at zero and replaces only on a strict increase.
    let mut time = 0;
    let mut selected = std::collections::BTreeSet::new();
    for vote in candidates {
        if vote.time_ms > time {
            time = vote.time_ms;
            selected = vote.selected;
        }
    }
    Ok(Some(selected))
}

fn group_ballots(tx: &ReadTx<'_>, parent: &MessageKey) -> Result<Option<Vec<Ballot>>> {
    let Some(scope) = GroupPollTally::scope(tx.generation(), parent)? else {
        return Ok(None);
    };
    let Some(identity) =
        tx.get_json::<serde_json::Value>(Table::Checkpoints, b"login-identity", 1)?
    else {
        return Ok(None);
    };
    let mut known = false;
    let mut own = Vec::new();
    for (field, server) in [("pn", Server::User), ("lid", Server::Lid)] {
        if identity[field].is_null() {
            continue;
        }
        let Some(jid) = identity[field].as_str().and_then(|s| Jid::parse(s).ok()) else {
            return Ok(None);
        };
        if jid.server != server
            || jid.user.is_empty()
            || !jid.user.bytes().all(|b| b.is_ascii_digit())
        {
            return Ok(None);
        }
        known = true;
        let k = to_json(&("group-ballot-v1", &scope, ContactId::from_jid(&jid)?))?;
        if let Some(vote) = tx.get_json::<Ballot>(Table::Inbox, &k, 1)? {
            own.push(vote)
        }
    }
    // F3D.A02 breaks ties by list order, which separate identity rows lack.
    if let [a, b] = own.as_slice()
        && a.time_ms > 0
        && a.time_ms == b.time_ms
        && a.selected != b.selected
    {
        return Ok(None);
    }
    Ok(known.then_some(own))
}

pub(in crate::store::poll) fn feedback(
    poll: &AndroidPoll,
    selected: &std::collections::BTreeSet<String>,
) -> Option<QuizFeedback> {
    // F1C.A01 is a row ID. Exact labels can stand in only when unique.
    let names: std::collections::BTreeSet<_> = poll.options.iter().map(|o| &o.name).collect();
    if names.len() != poll.options.len() || poll.options.iter().filter(|o| o.correct).count() != 1 {
        return None;
    }
    if selected.iter().any(|label| !names.contains(label)) {
        return None;
    }
    let choices = poll
        .options
        .iter()
        .map(|o| {
            let membership = (!selected.is_empty()).then(|| selected.contains(&o.name));
            QuizChoice::from_membership(membership, o.correct)
        })
        .collect();
    Some(QuizFeedback { choices })
}

#[cfg(all(
    test,
    feature = "experimental-transport",
    feature = "experimental-noise",
    feature = "experimental-signal-crypto"
))]
mod tests {
    use super::super::DirectPollTally;
    use super::*;
    use crate::{
        model::{
            ids::{AccountId, DeviceAddress, MessageId},
            message::{Direction, Message},
            poll_results::AndroidPollOption,
        },
        store::{MasterKey, OpenOptions, ProtocolStore, StaticKeySource},
    };
    use QuizChoice::*;

    #[test]
    fn quiz_feedback_requires_own_current_ballot() {
        for group in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let open = || {
                ProtocolStore::open(OpenOptions {
                    path: dir.path().join("quiz.redb"),
                    account_id: AccountId::new("quiz").unwrap(),
                    create: true,
                    key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                        [7; 32],
                    ))),
                })
                .unwrap()
            };
            let db = open();
            let peer = Jid::parse("15555550101@s.whatsapp.net").unwrap();
            let me = Jid::parse("15555550102@s.whatsapp.net").unwrap();
            let chat = if group {
                Jid::parse("120363000000000001@g.us").unwrap()
            } else {
                peer.clone()
            };
            let key = MessageKey {
                chat: ChatId::from_jid(&chat).unwrap(),
                sender: Some(DeviceAddress::from_jid(&peer).unwrap()),
                direction: Direction::Incoming,
                id: MessageId::new("QUIZ").unwrap(),
            };
            let poll = AndroidPoll {
                version: 6,
                name: "Question".into(),
                options: ["A", "B", "C"]
                    .map(|name| AndroidPollOption {
                        name: name.into(),
                        hash: None,
                        correct: name == "B",
                    })
                    .to_vec(),
                selectable_count: 1,
                quiz: true,
                images: group,
                end_time_ms: None,
                hide_participant_name: None,
                allow_add_option: None,
            };
            let saved = db
                .append_event(SyncEvent::NewMessage(Message {
                    key: key.clone(),
                    observed_at: Default::default(),
                    server_timestamp: None,
                    content: MessageContent::AndroidPoll {
                        poll: Box::new(poll),
                        quoted: None,
                    },
                    pending_album: None,
                    media_display: None,
                    sticker_display: None,
                    status_context: None,
                    status_preview: None,
                    selected_text: None,
                    feature_eligibilities: None,
                    forwarding: None,
                    quoted_question: None,
                    quoted_call: None,
                    quoted_status: None,
                    ephemerality: Default::default(),
                }))
                .unwrap();
            let read = |db: &ProtocolStore| db.read(|tx| QuizFeedback::read(tx, &saved)).unwrap();
            let vote = |db: &ProtocolStore, own: bool, t: i64, label: Option<&str>| {
                let selected = label.into_iter().map(str::to_owned).collect::<Vec<_>>();
                db.write(|tx| {
                    if group {
                        GroupPollTally::apply(
                            tx,
                            &key,
                            &ContactId::from_jid(if own { &me } else { &peer })?,
                            t,
                            &selected,
                        )
                    } else {
                        DirectPollTally::apply(tx, &key, own, t, &selected)
                    }
                })
                .unwrap();
            };
            if group {
                assert!(read(&db).is_none());
            }
            db.write(|tx| {
                tx.put_json(
                    Table::Checkpoints,
                    b"login-identity",
                    1,
                    &serde_json::json!({"pn":me.to_string()}),
                )
            })
            .unwrap();
            use crate::store::poll::{PollDisplayRow, PollSelection};
            let SyncEvent::NewMessage(mut plain) = saved.event.clone() else {
                panic!()
            };
            // Keep the same quiz shape and identity context. Only the
            // message lifetime changes. Check the public views independently.
            use crate::model::time::Timestamp;
            for (id, once, sent, ttl, visible) in [
                ("ONCE", true, None, None, false),
                ("EXPIRED", false, Some(Timestamp(1)), Some(1), false),
                ("MISSING", false, None, Some(60), false),
                ("CURRENT", false, Some(Timestamp::now()), Some(3600), true),
            ] {
                let mut host = plain.clone();
                host.key.id = MessageId::new(id).unwrap();
                host.ephemerality.view_once = once;
                host.ephemerality.expiration_seconds = ttl;
                host.server_timestamp = sent;
                let row = db.append_event(SyncEvent::NewMessage(host)).unwrap();
                db.read(|tx| {
                    assert!(crate::store::poll::edit::retained_record(tx, &row)?.is_some());
                    assert_eq!(PollDisplayRow::read(tx, &row)?.is_some(), visible, "{id}");
                    assert_eq!(QuizFeedback::read(tx, &row)?.is_some(), visible, "{id}");
                    assert_eq!(PollSelection::read(tx, &row)?.is_some(), visible, "{id}");
                    Ok(())
                })
                .unwrap();
            }
            plain.key.id = MessageId::new("PLAIN").unwrap();
            plain.content = MessageContent::Poll {
                name: "Q".into(),
                options: vec!["A".into(), " B ".into(), "C".into()],
                selectable_count: 0,
            };
            let target_key = plain.key.clone();
            let header = db.append_event(SyncEvent::NewMessage(plain)).unwrap();
            let head = db.journal_head().unwrap();
            for (parent, feedback, size) in [(&header, None, 3), (&saved, Some(Hidden), 3)] {
                db.read(|tx| {
                    let rows = PollDisplayRow::read(tx, parent)?.unwrap();
                    assert_eq!(rows.len(), size);
                    for (index, row) in rows.iter().enumerate() {
                        assert_eq!(row.id, index as i64 + 1);
                        assert_eq!(row.votes, Some(0));
                        assert_eq!(row.progress, 0);
                        assert_eq!(row.feedback, feedback);
                        assert_eq!(row.checked, Some(false));
                    }
                    assert!(crate::store::poll::PollResults::read(tx, parent)?.is_none());
                    Ok(())
                })
                .unwrap();
            }
            assert_eq!(db.journal_head().unwrap(), head);
            let draft = |id| {
                db.read(|tx| PollSelection::draft(tx, &header, id, 123, None))
                    .unwrap()
            };
            let Some(MessageContent::PollVote { target, selected }) = draft(2) else {
                panic!()
            };
            assert_eq!(target.key, target_key);
            assert_eq!(selected, [" B "]);
            assert!(draft(4).is_none());
            let selected = vec![" B ".to_string()];
            db.write(|tx| {
                if group {
                    GroupPollTally::apply(tx, &target_key, &ContactId::from_jid(&me)?, 1, &selected)
                } else {
                    DirectPollTally::apply(tx, &target_key, true, 1, &selected)
                }
            })
            .unwrap();
            let Some(MessageContent::PollVote { selected, .. }) = draft(2) else {
                panic!()
            };
            assert!(selected.is_empty());
            let rows = db
                .read(|tx| PollDisplayRow::read(tx, &header))
                .unwrap()
                .unwrap();
            assert_eq!(rows[1].votes, Some(1));
            assert_eq!(rows[0].checked, Some(false));
            assert_eq!(rows[1].checked, Some(true));
            assert!(rows[1].feedback.is_none());
            if group {
                db.write(|tx| tx.delete(Table::Checkpoints, b"login-identity"))
                    .unwrap();
                let rows = db
                    .read(|tx| PollDisplayRow::read(tx, &header))
                    .unwrap()
                    .unwrap();
                assert_eq!(rows[1].votes, Some(1));
                assert!(rows.iter().all(|row| row.checked.is_none()));
                assert!(
                    db.read(|tx| PollDisplayRow::read(tx, &saved))
                        .unwrap()
                        .is_none()
                );
                db.write(|tx| {
                    tx.put_json(
                        Table::Checkpoints,
                        b"login-identity",
                        1,
                        &serde_json::json!({"pn":me.to_string()}),
                    )
                })
                .unwrap();
            }
            let edit = |choices: Vec<String>| {
                db.append_event(SyncEvent::MessageUpdated(
                    crate::model::message::MessageUpdate {
                        key: target_key.clone(),
                        server_timestamp: None,
                        change: crate::model::message::MessageChange::Edited(Box::new(
                            MessageContent::Poll {
                                name: "Updated".into(),
                                options: choices,
                                selectable_count: 0,
                            },
                        )),
                    },
                ))
                .unwrap()
            };
            edit(vec!["A".into(), " B ".into(), "C".into()]);
            assert_eq!(
                db.read(|tx| PollDisplayRow::read(tx, &header))
                    .unwrap()
                    .unwrap()[1]
                    .checked,
                Some(true)
            );
            edit(vec!["A".into(), "C".into()]);
            let rows = db
                .read(|tx| PollDisplayRow::read(tx, &header))
                .unwrap()
                .unwrap();
            assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), [1, 3]);
            assert!(
                rows.iter()
                    .all(|r| r.checked == Some(false) && r.votes == Some(0))
            );
            assert_eq!(
                db.read(|tx| crate::store::poll::PollResults::read(tx, &header))
                    .unwrap()
                    .unwrap()
                    .voters,
                0
            );
            assert!(draft(2).is_none());
            assert!(
                matches!(draft(3),Some(MessageContent::PollVote{selected,..}) if selected==["C"])
            );
            if group {
                // One other voter on both surviving rows must count once.
                db.write(|tx| {
                    GroupPollTally::apply(
                        tx,
                        &target_key,
                        &ContactId::from_jid(&Jid::parse("15555550103@s.whatsapp.net")?)?,
                        2,
                        &["A".into(), "C".into()],
                    )
                })
                .unwrap();
                let results = db
                    .read(|tx| crate::store::poll::PollResults::read(tx, &header))
                    .unwrap()
                    .unwrap();
                assert_eq!(results.voters, 1);
                assert!(
                    results
                        .rows
                        .iter()
                        .all(|r| r.votes == 1 && r.progress == 100)
                );
            }
            db.append_event(SyncEvent::MessageDeleted(target_key))
                .unwrap();
            assert!(draft(1).is_none());
            assert!(
                db.read(|tx| PollDisplayRow::read(tx, &header))
                    .unwrap()
                    .is_none()
            );
            vote(&db, false, 99, Some("B"));
            vote(&db, true, 0, Some("B"));
            assert_eq!(read(&db).unwrap().choices, [Hidden; 3]);
            let display = |db: &ProtocolStore| {
                db.read(|tx| PollDisplayRow::read(tx, &saved))
                    .unwrap()
                    .unwrap()
            };
            assert_eq!(display(&db)[1].votes, Some(2));
            assert_eq!(display(&db)[1].feedback, Some(Hidden));
            vote(&db, true, 2, Some("A"));
            vote(&db, true, 1, Some("B"));
            drop(db);
            let db = open();
            let selection = db
                .read(|tx| PollSelection::read(tx, &saved))
                .unwrap()
                .unwrap();
            assert_eq!(selection.checked(), [1]);
            assert_eq!(
                selection.tap(2, 0, None),
                crate::store::poll::PollTap::AnsweredQuiz
            );
            let shown = display(&db);
            assert_eq!(shown[0].feedback, Some(SelectedIncorrect));
            assert_eq!(shown[0].checked, Some(true));
            assert_eq!(shown[1].checked, Some(false));
            assert_eq!(shown[1].progress, 100);
            let answer = read(&db).unwrap();
            assert_eq!(
                answer.choices,
                [SelectedIncorrect, UnselectedCorrect, UnselectedIncorrect]
            );
            assert_eq!(format!("{answer:?}"), "QuizFeedback([redacted])");
            vote(&db, true, 3, Some("B"));
            assert_eq!(
                read(&db).unwrap().choices,
                [UnselectedIncorrect, SelectedCorrect, UnselectedIncorrect]
            );
            if group {
                db.write(|tx| {
                    tx.put_json(
                        Table::Checkpoints,
                        b"login-identity",
                        1,
                        &serde_json::json!({"pn":me.to_string(),"lid":"12345@lid"}),
                    )?;
                    let alt = ContactId::from_jid(&Jid::parse("12345@lid")?)?;
                    GroupPollTally::apply(tx, &key, &alt, 3, &["A".into()])
                })
                .unwrap();
                assert!(read(&db).is_none());
            }
            vote(&db, true, 4, None);
            assert!(display(&db).iter().all(|row| row.checked == Some(false)));
            assert_eq!(read(&db).unwrap().choices, [Hidden; 3]);
            db.append_event(SyncEvent::MessageDeleted(key.clone()))
                .unwrap();
            assert!(read(&db).is_none());
        }
    }
}
