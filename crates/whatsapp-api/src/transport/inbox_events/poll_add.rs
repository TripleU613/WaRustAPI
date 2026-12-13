//! Android 2.26.43.72 FOw.CR7. See docs/protocol/poll-add.md.
use super::{
    MessageContent, MessageId, Node, WriteTx, calendar,
    parent::{self, Target},
    poll_creation::{self, Choice},
};
use crate::{
    Result,
    model::{
        jid::Jid,
        poll_results::{AndroidPoll, PollAddition},
    },
};
use prost::Message;

// DiW.121 -> DdN.dynamicMethod. Metadata (3) is unused.
#[derive(Message)]
struct Envelope {
    #[prost(message, optional, tag = "121")]
    addition: Option<Addition>,
}
#[derive(Message)]
struct Addition {
    #[prost(message, optional, tag = "1")]
    target: Option<Target>,
    #[prost(message, optional, tag = "2")]
    choice: Option<Choice>,
}
fn parse(payload: &[u8]) -> Option<(Target, Choice)> {
    let fields = crate::signal::direct::payload_fields(payload).ok()?;
    if !matches!(fields.as_slice(), [121] | [35, 121] | [121, 35]) {
        return None;
    }
    let update = Envelope::decode(payload).ok()?.addition?;
    let t = update.target?;
    let c = update.choice?;
    // FOw.CR7 / 0Cf.A0q: Java length and nonblank name.
    if t.id.is_empty()
        || t.id.len() > 128
        || c.name.encode_utf16().count() > 2500
        || calendar::trimmed(c.name.clone()).is_empty()
    {
        return None;
    }
    MessageId::new(t.id.clone()).ok()?;
    Some((t, c))
}
pub(super) struct ProposalParent {
    pub poll: Box<AndroidPoll>,
    pub removed: std::collections::BTreeSet<String>,
}

pub(super) fn resolve(
    tx: &WriteTx<'_>,
    node: &Node,
    chat: &Jid,
    actor: &Jid,
    payload: &[u8],
    own: &[Jid],
) -> Result<Option<(MessageContent, ProposalParent)>> {
    let Some((target, c)) = parse(payload) else {
        return Ok(None);
    };
    let Some((creator, ours)) = parent::creator(&target, chat, actor, own) else {
        return Ok(None);
    };
    let Some(record) = parent::load_record(tx, chat, &creator, &target.id, ours)? else {
        return Ok(None);
    };
    let Some((content, poll)) = project(&record.raw, &creator, target.id, c, node) else {
        return Ok(None);
    };
    // 16C.A00 0ba4..0c16 filters originals before Etx.A03 capacity.
    // Keep the creation intact for row identity and duplicate checks.
    let retained = poll_creation::retained_indices(&record.saved, poll.options.len())?;
    if retained.len() >= 12 {
        return Ok(None);
    }
    let removed = poll
        .options
        .iter()
        .enumerate()
        .filter(|(i, _)| !retained.contains(i))
        .map(|(_, o)| o.name.clone())
        .collect();
    Ok(Some((content, ProposalParent { poll, removed })))
}
fn project(
    raw: &[u8],
    creator: &Jid,
    id: String,
    c: Choice,
    proposal: &Node,
) -> Option<(MessageContent, Box<AndroidPoll>)> {
    let node = Node::new("message")
        .attr("from", creator.clone())
        .attr("id", id.as_str());
    let (MessageContent::AndroidPoll { poll, .. }, None) =
        poll_creation::decode(b"parent", &node, raw, &[])?
    else {
        return None;
    };
    // FQZ.CxL 0004..001c checks the proposal time. Other eligibility rules are local.
    let name = calendar::trimmed(c.name.clone());
    if poll.allow_add_option != Some(true)
        || poll.quiz
        || poll.images
        || !super::within_poll_deadline(proposal, poll.end_time_ms)
        || poll
            .options
            .iter()
            .any(|o| calendar::trimmed(o.name.clone()) == name)
    {
        return None;
    }
    Some((
        MessageContent::PollOptionAdded(Box::new(PollAddition {
            poll_id: MessageId::new(id).ok()?,
            creator: creator.to_string(),
            // 18c.A00: digest the untrimmed label independently of Db9.hash.
            digest: super::super::polls::option_hash(&c.name),
            name: c.name,
            hash: c.hash.filter(|h| !calendar::trimmed(h.clone()).is_empty()),
        })),
        poll,
    ))
}

#[cfg(test)]
mod tests {
    use super::super::{super::group_inbox, Table};
    use super::super::{
        own_device_message, publish,
        tests::{group_node, node},
    };
    use super::*;
    use crate::{
        binary::{Encoder, TokenDictionary},
        model::{
            ids::{AccountId, EventCursor},
            message::Direction,
        },
        store::{ConsumerId, MasterKey, OpenOptions, ProtocolStore, StaticKeySource},
        sync::SyncEvent,
    };
    const PEER: &str = "15555550100@s.whatsapp.net";
    const OTHER: &str = "15555550101@s.whatsapp.net";

    fn poll(extra: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut body = b"\x12\x01Q\x1a\x03\x0a\x01A\x1a\x03\x0a\x01B\x20\x01".to_vec();
        body.extend_from_slice(extra);
        prost::encoding::bytes::encode(119, &body, &mut out);
        out
    }
    fn parent() -> Vec<u8> {
        poll(b"\x58\x01")
    }
    fn response(from_me: bool, participant: Option<&str>) -> Vec<u8> {
        Envelope {
            addition: Some(Addition {
                target: Some(Target {
                    from_me,
                    id: "EVENT".into(),
                    participant: participant.map(str::to_owned),
                    ..Default::default()
                }),
                choice: Some(Choice {
                    name: " C ".into(),
                    hash: Some("opaque".into()),
                }),
            }),
        }
        .encode_to_vec()
    }
    fn store(dir: &tempfile::TempDir) -> ProtocolStore {
        ProtocolStore::open(OpenOptions {
            path: dir.path().join("events.redb"),
            account_id: AccountId::new("test").unwrap(),
            create: true,
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([3; 32]))),
        })
        .unwrap()
    }
    fn timed(end: i64) -> Vec<u8> {
        let mut fields = vec![0x58, 1];
        prost::encoding::int64::encode(9, &end, &mut fields);
        poll(&fields)
    }
    #[test]
    fn explicit_zero_is_a_deadline_and_clock_conversion_is_checked() {
        let peer = Jid::parse(PEER).unwrap();
        let accept = |raw: &[u8], node: &Node| {
            let (t, c) = parse(&response(true, None)).unwrap();
            project(raw, &peer, t.id, c, node).is_some()
        };
        let bare = Node::new("message");
        assert!(accept(&parent(), &bare));
        assert!(!accept(&timed(0), &bare));
        assert!(accept(&timed(0), &bare.clone().attr("t", "0")));
        for t in ["1", "-1", "bad", "2305843009213693952"] {
            assert!(!accept(&timed(0), &bare.clone().attr("t", t)));
        }
        assert!(!accept(&timed(122999), &node()));
        assert!(accept(&timed(123000), &node()));
        assert!(accept(&timed(123001), &node()));
    }
    #[test]
    fn poll_resolution_replays_in_arrival_order_across_pages() {
        use crate::store::poll::PollProposals;
        let dir = tempfile::tempdir().unwrap();
        let db = store(&dir);
        let original = node().attr("id", "EVENT");
        let route = Encoder::new(TokenDictionary::comparison_2_26_37_71())
            .encode(&original)
            .unwrap();
        let creation = parent();
        let (MessageContent::AndroidPoll { poll, .. }, None) =
            poll_creation::decode(b"parent", &original, &creation, &[]).unwrap()
        else {
            panic!()
        };
        db.write(|tx| {
            tx.put_json(
                Table::Checkpoints,
                format!("received:{PEER}:EVENT").as_bytes(),
                1,
                &serde_json::json!({"status":"decrypted","route":route,"protobuf":creation}),
            )?;
            let mut add = |id: &str, name: &str, time: Option<&str>| -> Result<()> {
                let mut payload = Envelope::decode(response(true, None).as_slice()).unwrap();
                payload
                    .addition
                    .as_mut()
                    .unwrap()
                    .choice
                    .as_mut()
                    .unwrap()
                    .name = name.into();
                let mut n = Node::new("message").attr("from", PEER).attr("id", id);
                if let Some(t) = time {
                    n = n.attr("t", t);
                }
                assert!(publish(tx, id.as_bytes(), &n, &payload.encode_to_vec())?);
                Ok(())
            };
            add("first", " C ", Some("120"))?;
            add("z", "D", Some("110"))?;
            for i in 0..65 {
                add(&format!("copy{i}"), "C", Some("120"))?;
            }
            add("early", "C", Some("100"))?;
            add("a", "E", Some("110"))?;
            add("unresolved", "F", None)?;
            Ok(())
        })
        .unwrap();
        drop(db);
        let db = store(&dir);
        let batch = db
            .read_events(
                &ConsumerId::new("projection").unwrap(),
                EventCursor::START,
                1,
            )
            .unwrap();
        let SyncEvent::NewMessage(m) = &batch.events[0].event else {
            panic!()
        };
        let parent = MessageId::new("EVENT").unwrap();
        let tx = db.read_snapshot().unwrap();
        let view = PollProposals::resolve(&tx, &m.key.chat, PEER, &parent, &poll).unwrap();
        assert_eq!(
            (view.limit, view.duplicates, view.capacity, view.deferred),
            (12, 66, 0, 1)
        );
        let ids = |v: &crate::store::poll::ResolvedPoll| {
            v.additions
                .iter()
                .map(|p| p.key.id.as_str().to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&view), ["early", "z", "a"]);
        let automatic =
            crate::store::poll::PollCheckpoint::read_inbox(&tx, &m.key.chat, PEER, &parent)
                .unwrap()
                .unwrap();
        let snapshot = automatic.snapshot();
        assert_eq!(snapshot.rows.len(), 5);
        assert_eq!(snapshot.rows[0].option.name, Some("A"));
        assert_eq!(snapshot.rows[1].option.name, Some("B"));
        assert_eq!(snapshot.rows[2].id, 13);
        assert_eq!(snapshot.rows[2].child, Some(69));
        assert_eq!(
            snapshot.rows[2..]
                .iter()
                .map(|r| r.option.stanza_id.unwrap())
                .collect::<Vec<_>>(),
            ids(&view)
        );
        assert!(snapshot.rows[2..].iter().all(|r| r.contributor == Some(1)));
        assert!(!automatic.modes.contains_key(&2));
        assert_eq!(
            automatic
                .modes
                .values()
                .filter(|mode| **mode == Some(100))
                .count(),
            65
        );
        assert!(!automatic.modes.contains_key(&71));
        let resolve = |value| {
            PollProposals::resolve_with_property(
                &tx,
                &m.key.chat,
                PEER,
                &parent,
                &poll,
                Some(value),
            )
            .unwrap()
        };
        let limited = resolve(4);
        assert_eq!(ids(&limited), ["early", "a"]);
        assert_eq!(limited.capacity, 1);
        assert_eq!(limited.additions[0].time_ms, 100000);
        assert_eq!(resolve(99).limit, 12);
        assert!(resolve(-1).additions.is_empty());
        assert!(!format!("{limited:?}").contains("early"));
        assert_eq!(tx.journal_head().unwrap(), EventCursor(70));
    }
    #[test]
    fn incoming_option_transaction_preserves_only_surviving_vote_references() {
        use crate::model::{
            poll_results::{
                PollOptionDecision::*, PollOptionRow, PollOptionSnapshot, PollOptionSource::Added,
                PollStoredOption,
            },
            preview::{ChatPreview, PreviewPointer, PreviewQuery, PreviewRow},
        };
        use crate::store::{
            poll::{IncomingPollOption, PollCheckpoint},
            preview::{ChatInsert, PreviewKey},
        };
        for (label, old_time, limit, decision) in [
            ("C", 130000, 1, ReplaceDuplicate(0)),
            ("D", 130000, 1, Displace(0)),
            ("C", 100000, 1, Duplicate),
            ("D", 100000, 1, Capacity),
            ("D", 100000, 2, Insert),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let db = store(&dir);
            let original = node().attr("id", "EVENT");
            let route = Encoder::new(TokenDictionary::comparison_2_26_37_71())
                .encode(&original)
                .unwrap();
            db.write(|tx| {
                tx.put_json(
                    Table::Checkpoints,
                    format!("received:{PEER}:EVENT").as_bytes(),
                    1,
                    &serde_json::json!({"status":"decrypted","route":route,"protobuf":parent()}),
                )?;
                assert!(publish(tx, b"fixture", &node(), &response(true, None))?);
                Ok(())
            })
            .unwrap();
            let batch = db
                .read_events(&ConsumerId::new("incoming").unwrap(), EventCursor::START, 1)
                .unwrap();
            let SyncEvent::NewMessage(m) = &batch.events[0].event else {
                panic!()
            };
            let MessageContent::PollOptionAdded(p) = &m.content else {
                panic!()
            };
            let chat = PreviewKey::Jid(44);
            let old = PollStoredOption {
                id: 7,
                child: Some(41),
                contributor: Some(2),
                digest: Some([1; 32]),
                option: PollOptionRow {
                    name: Some(label),
                    hash: None,
                    source: Added(old_time),
                    stanza_id: Some("old"),
                },
            };
            let state = PollOptionSnapshot {
                rows: vec![old],
                selected: vec![7, 9, 7],
                delivered: vec![9, 7],
            };
            let replace = matches!(decision, ReplaceDuplicate(_) | Displace(_));
            let hidden = if replace { 41 } else { 42 };
            let pointer = PreviewPointer {
                id: hidden,
                sort: 30,
            };
            let prior = ChatPreview {
                display: pointer,
                last: pointer,
                last_sticker_annotation_sort_id: 30,
                sort_timestamp: 300,
            };
            db.write(|tx| {
                assert!(PollCheckpoint::seed(
                    tx,
                    chat,
                    p,
                    &state,
                    [(41, None)].into()
                )?);
                chat.save(
                    tx,
                    None,
                    prior,
                    Some(ChatInsert {
                        restricted: false,
                        exempt_origin: false,
                        phone: false,
                        phone_exception: false,
                        orphaned_bot: false,
                        columns_ready: true,
                    }),
                )?;
                Ok(())
            })
            .unwrap();
            let rows = [PreviewRow {
                id: 33,
                sort: 20,
                ..Default::default()
            }];
            let input = || IncomingPollOption {
                cursor: batch.events[0].cursor,
                child: 42,
                contributor: 5,
                option: 8,
                mode: None,
                limit_property: Some(limit),
                displacement_property: 1,
                prior: Some(prior),
                query: PreviewQuery {
                    rows: &rows,
                    now: 0,
                    extended: false,
                    mode_nine_fallback: false,
                },
            };
            let mut wrong = m.key.clone();
            wrong.id = MessageId::new("other").unwrap();
            assert!(
                db.write(|tx| input().apply(tx, chat, &wrong, |_| None))
                    .is_err()
            );
            let abort: Result<()> = db.write(|tx| {
                assert_eq!(
                    input().apply(tx, chat, &m.key, |_| None)?.unwrap().0,
                    decision
                );
                Err(crate::Error::Cancelled)
            });
            assert!(abort.is_err());
            assert_eq!(db.read(|tx| chat.read(tx)).unwrap(), Some(prior));
            let result = db
                .write(|tx| input().apply(tx, chat, &m.key, |_| Some((200, None))))
                .unwrap()
                .unwrap();
            assert_eq!(result.0, decision);
            drop(db);
            let db = store(&dir);
            assert!(
                db.write(|tx| input().apply(tx, chat, &m.key, |_| panic!()))
                    .unwrap()
                    .is_none()
            );
            let saved = db
                .read(|tx| PollCheckpoint::read(tx, chat, p))
                .unwrap()
                .unwrap();
            let after = saved.snapshot();
            if decision == Displace(0) {
                assert_eq!(after.selected, [9]);
                assert_eq!(after.delivered, [9]);
                assert_eq!(after.rows[0].id, 8);
            } else {
                assert_eq!(after.selected, state.selected);
                assert_eq!(after.delivered, state.delivered);
                assert_eq!(after.rows[0].id, 7);
            }
            if replace || decision == Insert {
                let added = after.rows.last().unwrap();
                assert_eq!(added.child, Some(42));
                assert_eq!(added.digest, Some(p.digest));
                assert_eq!(added.option.name, Some(" C "));
                assert_eq!(added.option.source, Added(123000));
            } else {
                assert_eq!(after.rows[0].child, Some(41));
            }
            let chat = db.read(|tx| chat.read(tx)).unwrap().unwrap();
            if decision == Insert {
                assert_eq!(chat, prior);
                assert_eq!(after.rows.len(), 2);
            } else {
                assert_eq!(after.rows.len(), 1);
                assert_eq!(saved.modes[&hidden], Some(100));
                assert_eq!(chat.display.id, 33);
                assert_eq!(chat.sort_timestamp, 200);
            }
        }
    }
    #[test]
    fn poll_backfill_resumes_around_live_appends_and_trim() {
        use crate::store::poll::{PollProposals, ProposalBackfill};
        let dir = tempfile::tempdir().unwrap();
        let db = store(&dir);
        let raw = response(true, None);
        let original = node().attr("id", "EVENT");
        let route = Encoder::new(TokenDictionary::comparison_2_26_37_71())
            .encode(&original)
            .unwrap();
        let append = |tx: &mut WriteTx<'_>, id: &str| -> Result<()> {
            assert!(publish(tx, id.as_bytes(), &node().attr("id", id), &raw)?);
            Ok(())
        };
        db.write(|tx| {
            tx.put_json(
                Table::Checkpoints,
                format!("received:{PEER}:EVENT").as_bytes(),
                1,
                &serde_json::json!({"status":"decrypted","route":route,"protobuf":parent()}),
            )?;
            for id in ["old1", "old2", "old3", "old4"] {
                append(tx, id)?;
            }
            Ok(())
        })
        .unwrap();
        let batch = db
            .read_events(&ConsumerId::new("history").unwrap(), EventCursor::START, 10)
            .unwrap();
        let SyncEvent::NewMessage(m) = &batch.events[0].event else {
            panic!()
        };
        let parent = MessageId::new("EVENT").unwrap();
        let cursors = |db: &ProtocolStore| {
            db.read(|tx| PollProposals::read(tx, &m.key.chat, PEER, &parent, None, 10))
                .unwrap()
                .events
                .into_iter()
                .map(|e| e.cursor.0)
                .collect::<Vec<_>>()
        };
        // Simulate a pre-index database while preserving its original sealed journal.
        db.write(|tx| {
            for c in 0..=4 {
                let key = serde_json::to_vec(&(
                    "poll-proposal-v1",
                    tx.generation(),
                    &m.key.chat,
                    PEER,
                    &parent,
                    EventCursor(c),
                ))
                .unwrap();
                assert!(tx.delete(Table::Inbox, &key)?);
                if c == 0 {
                    assert!(
                        tx.delete(Table::Inbox, &[b"proposal-tail:".as_slice(), &key].concat())?
                    );
                }
            }
            append(tx, "recent")
        })
        .unwrap();
        assert_eq!(cursors(&db), [5]);
        assert!(db.write(|tx| PollProposals::backfill(tx, 0)).is_err());
        assert!(db.write(|tx| PollProposals::backfill(tx, 257)).is_err());
        let abort: Result<()> = db.write(|tx| {
            assert_eq!(PollProposals::backfill(tx, 2)?.indexed, 1);
            Err(crate::Error::Cancelled)
        });
        assert!(abort.is_err());
        assert_eq!(cursors(&db), [5]);
        assert_eq!(
            db.write(|tx| PollProposals::backfill(tx, 2)).unwrap(),
            ProposalBackfill {
                scanned: 2,
                indexed: 1,
                has_more: true
            }
        );
        assert_eq!(cursors(&db), [5, 4]);
        drop(db);
        let db = store(&dir);
        db.write(|tx| append(tx, "live")).unwrap();
        db.write(|tx| tx.trim_events(EventCursor(1))).unwrap();
        assert_eq!(
            db.write(|tx| PollProposals::backfill(tx, 2)).unwrap(),
            ProposalBackfill {
                scanned: 2,
                indexed: 2,
                has_more: false
            }
        );
        assert_eq!(cursors(&db), [6, 5, 4, 3, 2]);
        assert_eq!(
            db.write(|tx| PollProposals::backfill(tx, 2)).unwrap(),
            ProposalBackfill::default()
        );
        assert_eq!(db.journal_head().unwrap(), EventCursor(6));
    }
    #[test]
    fn group_vote_keeps_original_author_and_voter_separate() {
        for quiz in [false, true] {
            check_group_vote(quiz);
        }
    }
    fn check_group_vote(quiz: bool) {
        use crate::{
            model::{ids::DeviceAddress, message::MessageChange},
            transport::{polls, reactions},
        };
        let dir = tempfile::tempdir().unwrap();
        let db = store(&dir);
        let chat = Jid::parse("120363000000000001@g.us").unwrap();
        let author = Jid::parse(OTHER).unwrap();
        let voter = Jid::parse(PEER).unwrap();
        let original = author.with_device(2);
        let actor = voter.with_device(3);
        db.write(|tx| {
            tx.put_json(
                Table::Checkpoints,
                b"login-identity",
                1,
                &serde_json::json!({"pn":"15555550199@s.whatsapp.net"}),
            )?;
            for (sender, secret) in [(&original, 5u8), (&actor, 6)] {
                let mut creation = if quiz && sender == &actor {
                    // The self-voter selects A while the quiz declares B correct.
                    poll(b"\x38\x01\x42\x03\x0a\x01B")
                } else {
                    timed(123000)
                };
                let mut ctx = vec![];
                prost::encoding::bytes::encode(3, &vec![secret; 32], &mut ctx);
                prost::encoding::bytes::encode(35, &ctx, &mut creation);
                let route = Encoder::new(TokenDictionary::comparison_2_26_37_71()).encode(
                    &group_node()
                        .attr("participant", sender.clone())
                        .attr("id", "EVENT"),
                )?;
                let parent_key = group_inbox::key(&chat, sender, "EVENT")?;
                tx.put_json(
                    Table::Checkpoints,
                    parent_key.as_bytes(),
                    1,
                    &serde_json::json!({"status":"decrypted","route":route,"protobuf":creation}),
                )?;
            }
            assert!(publish(
                tx,
                b"fixture",
                &group_node(),
                &response(false, Some(OTHER))
            )?);
            Ok(())
        })
        .unwrap();
        drop(db);
        let db = store(&dir);
        let mut parents = vec![];
        for (i, case) in [
            "valid",
            "missing",
            "collision",
            "wrong_voter",
            "late",
            "mixed",
            "over_limit",
            "self",
            "original_hash",
            "empty_edit",
            "wrong_hash",
            "edited",
            "duplicate_hash",
            "short_hash",
            "no_hash",
            "unknown_field",
        ]
        .into_iter()
        .enumerate()
        {
            let own = case == "self";
            let creator = if own { &voter } else { &author };
            let selected = if own {
                vec!["A".to_owned()]
            } else if case == "over_limit" {
                vec!["A".into(), "B".into()]
            } else {
                vec![" C ".into()]
            };
            let encrypted = polls::encrypt_vote(
                &[if own { 6 } else { 5 }; 32],
                "EVENT",
                creator,
                if case == "wrong_voter" {
                    &author
                } else {
                    &voter
                },
                &selected,
                [i as u8; 12],
            )
            .unwrap();
            // Independent SHA-256 fixture for the literal question "Q".
            let mut metadata = vec![10, 32];
            metadata.extend(
                hex::decode("4ae81572f06e1b88fd5ced7a1a000945432e83e1551e6f721ee9c00b8cc33260")
                    .unwrap(),
            );
            match case {
                "original_hash" => {}
                "empty_edit" => metadata.extend([18, 0]),
                "wrong_hash" => metadata[2] ^= 1,
                "edited" => metadata.extend([18, 1, b'E']),
                "duplicate_hash" => metadata.extend_from_within(..),
                "short_hash" => metadata = vec![10, 1, 1],
                "no_hash" => metadata = vec![18, 0],
                "unknown_field" => metadata.extend([24, 1]),
                _ => metadata.clear(),
            }
            let mut body = polls::Envelope {
                context: None,
                creation_v3: None,
                update: Some(polls::PollUpdate {
                    poll_creation_message_key: Some(reactions::Key {
                        remote_jid: Some(chat.to_string()),
                        from_me: Some(own),
                        id: Some("EVENT".into()),
                        participant: match case {
                            "missing" | "self" => None,
                            "collision" => Some(PEER.into()),
                            _ => Some(OTHER.into()),
                        },
                    }),
                    vote: Some(encrypted),
                    metadata: Some(metadata),
                    sender_timestamp_ms: Some(7),
                }),
            }
            .encode_to_vec();
            if case == "mixed" {
                body.extend([10, 1, 65]);
            }
            let n = group_node()
                .attr("participant", actor.clone())
                .attr("id", case)
                .attr("t", if case == "late" { "124" } else { "123" });
            let k = group_inbox::key(&chat, &actor, case).unwrap();
            db.write(|tx| {
                assert!(publish(tx, k.as_bytes(), &n, &body)?);
                assert!(!publish(tx, k.as_bytes(), &n, &body)?);
                Ok(())
            })
            .unwrap();
            let events = db
                .read_events(
                    &ConsumerId::new("group-votes").unwrap(),
                    EventCursor::START,
                    20,
                )
                .unwrap()
                .events;
            assert_eq!(events.len(), i + 2);
            let event = &events.last().unwrap().event;
            if !matches!(case, "valid" | "self" | "original_hash" | "empty_edit") {
                assert!(matches!(event, SyncEvent::UnsupportedMessage(_)), "{case}");
                continue;
            }
            let SyncEvent::MessageUpdated(update) = event else {
                panic!("missing group vote {case}")
            };
            assert_eq!(
                update.key.sender,
                Some(DeviceAddress::from_jid(if own { &actor } else { &original }).unwrap())
            );
            assert_eq!(update.key.id.as_str(), "EVENT");
            parents.push(update.key.clone());
            assert_eq!(update.key.chat.jid(), &chat);
            assert_eq!(
                update.change,
                MessageChange::PollVote {
                    by: DeviceAddress::from_jid(&actor).unwrap(),
                    selected,
                    unresolved: vec![]
                }
            );
        }
        use crate::store::poll::GroupPollTally;
        let tally = |db: &ProtocolStore, i: usize| {
            db.read(|tx| GroupPollTally::read(tx, &parents[i]))
                .unwrap()
                .unwrap()
        };
        assert_eq!(tally(&db, 0).counts[" C "], 1);
        assert_eq!(tally(&db, 1).counts["A"], 1);
        let other = Jid::parse("15555550102@s.whatsapp.net").unwrap();
        let cast = |tx: &mut WriteTx<'_>,
                    seq: u8,
                    by: &Jid,
                    time: i64,
                    label: Option<&str>|
         -> Result<()> {
            let names = label.into_iter().map(str::to_owned).collect::<Vec<_>>();
            let encrypted = polls::encrypt_vote(
                &[5; 32],
                "EVENT",
                &author,
                &by.to_non_ad(),
                &names,
                [seq; 12],
            )?;
            let body = polls::Envelope {
                context: None,
                creation_v3: None,
                update: Some(polls::PollUpdate {
                    poll_creation_message_key: Some(reactions::Key {
                        remote_jid: Some(chat.to_string()),
                        from_me: Some(false),
                        id: Some("EVENT".into()),
                        participant: Some(OTHER.into()),
                    }),
                    vote: Some(encrypted),
                    metadata: None,
                    sender_timestamp_ms: Some(time),
                }),
            }
            .encode_to_vec();
            let id = format!("vote-{seq}");
            let n = group_node()
                .attr("participant", by.clone())
                .attr("id", id.as_str());
            let k = group_inbox::key(&chat, by, &id)?;
            assert!(publish(tx, k.as_bytes(), &n, &body)?);
            Ok(())
        };
        let head = db.journal_head().unwrap();
        let aborted: Result<()> = db.write(|tx| {
            cast(tx, 11, &other, 8, Some(" C "))?;
            Err(crate::Error::Cancelled)
        });
        assert!(aborted.is_err());
        assert_eq!(db.journal_head().unwrap(), head);
        assert_eq!(tally(&db, 0).voters, 1);
        db.write(|tx| cast(tx, 11, &other, 8, Some(" C "))).unwrap();
        assert_eq!(tally(&db, 0).counts[" C "], 2);
        db.write(|tx| cast(tx, 12, &voter.with_device(8), 7, Some("A")))
            .unwrap();
        db.write(|tx| cast(tx, 13, &voter, 6, Some("B"))).unwrap();
        db.write(|tx| cast(tx, 14, &other, 10, Some("unknown")))
            .unwrap();
        let current = tally(&db, 0);
        assert_eq!(current.voters, 2);
        assert_eq!(current.counts.len(), 2);
        assert_eq!(current.counts[" C "], 1);
        assert_eq!(current.counts["A"], 1);
        assert_eq!(format!("{current:?}"), "GroupPollTally([redacted])");
        db.write(|tx| cast(tx, 15, &other, 9, None)).unwrap();
        drop(db);
        let db = store(&dir);
        db.write(|tx| cast(tx, 16, &other, 8, Some("B"))).unwrap();
        assert_eq!(tally(&db, 0).voters, 1);
        assert_eq!(tally(&db, 0).counts.len(), 1);
        db.write(|tx| cast(tx, 17, &voter, 11, None)).unwrap();
        assert_eq!(tally(&db, 0).voters, 0);
        assert!(tally(&db, 0).counts.is_empty());
        assert_eq!(tally(&db, 1).counts["A"], 1);
        // The still-newer unresolved vote at t=10 survives the t=9 withdrawal.
        let mut late = Envelope::decode(response(false, Some(OTHER)).as_slice()).unwrap();
        late.addition
            .as_mut()
            .unwrap()
            .choice
            .as_mut()
            .unwrap()
            .name = "unknown".into();
        let late_node = group_node()
            .attr("id", "LATE")
            .attr("participant", other.clone());
        db.write(|tx| publish(tx, b"late", &late_node, &late.encode_to_vec()))
            .unwrap();
        assert_eq!(tally(&db, 0).counts["unknown"], 1);
        assert_eq!(tally(&db, 1).counts["A"], 1);
        db.write(|tx| cast(tx, 18, &voter, 12, Some("unknown")))
            .unwrap();
        assert_eq!(tally(&db, 0).counts["unknown"], 2);
        let add = |tx: &mut WriteTx<'_>, id: &str, label: &str, t: &str| -> Result<()> {
            let mut body = Envelope::decode(response(false, Some(OTHER)).as_slice()).unwrap();
            body.addition
                .as_mut()
                .unwrap()
                .choice
                .as_mut()
                .unwrap()
                .name = label.into();
            let n = late_node.clone().attr("id", id).attr("t", t);
            assert!(publish(tx, id.as_bytes(), &n, &body.encode_to_vec())?);
            Ok(())
        };
        let aborted: Result<()> = db.write(|tx| {
            add(tx, "EARLY", " unknown ", "122")?;
            Err(crate::Error::Cancelled)
        });
        assert!(aborted.is_err());
        assert_eq!(tally(&db, 0).counts["unknown"], 2);
        db.write(|tx| add(tx, "EARLY", " unknown ", "122")).unwrap();
        let result = tally(&db, 0);
        assert_eq!(result.counts.len(), 1);
        assert_eq!(result.counts[" unknown "], 2);
        db.write(|tx| {
            for i in 0..9 {
                let id = format!("fill-{i}");
                add(tx, &id, &id, "110")?;
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(tally(&db, 0).counts[" unknown "], 2);
        drop(db);
        let db = store(&dir);
        db.write(|tx| add(tx, "WIN", "winner", "109")).unwrap();
        let winner = db
            .read_events(
                &ConsumerId::new("group-winner").unwrap(),
                EventCursor(db.journal_head().unwrap().0 - 1),
                1,
            )
            .unwrap()
            .events
            .pop()
            .unwrap();
        assert_eq!(tally(&db, 0).voters, 0);
        assert!(tally(&db, 0).counts.is_empty());
        assert_eq!(tally(&db, 1).counts["A"], 1);
        db.write(|tx| cast(tx, 19, &voter, 11, Some("A"))).unwrap();
        assert_eq!(tally(&db, 0).voters, 0);
        db.write(|tx| cast(tx, 20, &voter, 13, Some("A"))).unwrap();
        assert_eq!(tally(&db, 0).counts["A"], 1);
        db.write(|tx| cast(tx, 21, &voter, 15, Some("winner")))
            .unwrap();
        db.write(|tx| cast(tx, 22, &other, 16, Some("winner")))
            .unwrap();
        let revoke = crate::store::poll::PollChildRemoval::Revoked {
            displacement_property: 1,
            status: None,
        };
        assert_eq!(tally(&db, 0).counts["winner"], 2);
        let cancelled: Result<()> = db.write(|tx| {
            assert!(revoke.apply(tx, &winner)?);
            Err(crate::Error::Cancelled)
        });
        assert!(matches!(cancelled, Err(crate::Error::Cancelled)));
        assert_eq!(tally(&db, 0).counts["winner"], 2);
        assert!(db.write(|tx| revoke.apply(tx, &winner)).unwrap());
        drop(db);
        let db = store(&dir);
        assert_eq!(tally(&db, 0).voters, 0);
        assert!(tally(&db, 0).counts.is_empty());
        assert_eq!(tally(&db, 1).counts["A"], 1);
        db.write(|tx| cast(tx, 23, &voter, 14, Some("A"))).unwrap();
        assert_eq!(tally(&db, 0).voters, 0);
        db.write(|tx| cast(tx, 24, &voter, 17, Some("B"))).unwrap();
        assert_eq!(tally(&db, 0).counts["B"], 1);

        // Same group and stanza ID, different authors. Only the original
        // author's tally should contribute to this retained creation.
        let at = db.journal_head().unwrap();
        let creation = group_node()
            .attr("participant", original.clone())
            .attr("id", "EVENT");
        assert!(
            db.write(|tx| publish(tx, b"group-result-parent", &creation, &timed(123000)))
                .unwrap()
        );
        let header = db
            .read_events(&ConsumerId::new("group-results").unwrap(), at, 1)
            .unwrap()
            .events
            .pop()
            .unwrap();
        let results = db
            .read(|tx| crate::store::poll::PollResults::read(tx, &header))
            .unwrap()
            .unwrap();
        assert_eq!(results.voters, 1);
        assert_eq!(results.rows[0].votes, 0);
        assert_eq!(results.rows[1].progress, 100);
        assert!(results.rows[2..].iter().all(|r| r.votes == 0));
    }

    #[test]
    fn pending_vote_resolves_atomically_after_all_choices_arrive() {
        use crate::{
            model::{
                ids::{ChatId, MessageId},
                message::{MessageKey, MessageRef},
            },
            store::poll::DirectPollTally,
            transport::polls,
        };
        for superseded in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let db = store(&dir);
            let peer = Jid::parse(PEER).unwrap();
            let target = MessageRef {
                key: MessageKey {
                    chat: ChatId::from_jid(&peer).unwrap(),
                    sender: None,
                    direction: Direction::Outgoing,
                    id: MessageId::new("EVENT").unwrap(),
                },
            };
            let mut creation = parent();
            let bound = creation.iter().position(|v| *v == 0x20).unwrap();
            creation[bound + 1] = 0;
            let mut ctx = vec![];
            prost::encoding::bytes::encode(3, &vec![5u8; 32], &mut ctx);
            prost::encoding::bytes::encode(35, &ctx, &mut creation);
            let cast = |tx: &mut WriteTx<'_>, id: u8, time: i64, labels: &[&str]| -> Result<()> {
                let labels: Vec<_> = labels.iter().map(|s| s.to_string()).collect();
                let encrypted =
                    polls::encrypt_vote(&[5; 32], "EVENT", &peer, &peer, &labels, [id; 12])?;
                let body = polls::vote_payload(&peer, &target, encrypted, time);
                let name = format!("VOTE{id}");
                assert!(publish(
                    tx,
                    format!("received:{PEER}:{name}").as_bytes(),
                    &node().attr("id", name.as_str()),
                    &body
                )?);
                Ok(())
            };
            let add = |tx: &mut WriteTx<'_>, name: &str| -> Result<()> {
                let mut raw = Envelope::decode(response(true, None).as_slice()).unwrap();
                raw.addition.as_mut().unwrap().choice.as_mut().unwrap().name = name.into();
                assert!(publish(
                    tx,
                    name.as_bytes(),
                    &node().attr("id", name),
                    &raw.encode_to_vec()
                )?);
                Ok(())
            };
            let tally = |db: &ProtocolStore| {
                db.read(|tx| {
                    DirectPollTally::read(tx, &target.key.chat, Direction::Incoming, &target.key.id)
                })
                .unwrap()
                .unwrap()
            };
            db.write(|tx| {
                tx.put_json(
                    Table::Checkpoints,
                    format!("received:{PEER}:EVENT").as_bytes(),
                    1,
                    &serde_json::json!({"status":"decrypted","protobuf":creation}),
                )?;
                cast(tx, 1, 1, &["A"])?;
                cast(tx, 2, 5, &["B", "C", "D"])?;
                cast(tx, 3, 4, &["C"])?;
                add(tx, "C")?;
                if superseded {
                    cast(tx, 4, 5, &[])?;
                }
                Ok(())
            })
            .unwrap();
            drop(db);
            let db = store(&dir);
            let before = tally(&db);
            assert_eq!(before.voters, usize::from(!superseded));
            if !superseded {
                assert_eq!(before.counts["A"], 1);
            }
            let head = db.journal_head().unwrap();
            let aborted: Result<()> = db.write(|tx| {
                add(tx, "D")?;
                Err(crate::Error::Cancelled)
            });
            assert!(aborted.is_err());
            assert_eq!(tally(&db), before);
            db.write(|tx| add(tx, "D")).unwrap();
            assert_eq!(db.journal_head().unwrap().0, head.0 + 1);
            let after = tally(&db);
            if superseded {
                assert!(after.counts.is_empty());
            } else {
                assert_eq!(after.voters, 1);
                assert_eq!(after.counts.len(), 3);
                for label in ["B", "C", "D"] {
                    assert_eq!(after.counts[label], 1);
                }
            }
            let child = db
                .read_events(&ConsumerId::new("direct-remove").unwrap(), head, 1)
                .unwrap()
                .events
                .pop()
                .unwrap();
            let revoke = crate::store::poll::PollChildRemoval::Revoked {
                displacement_property: 1,
                status: None,
            };
            assert!(db.write(|tx| revoke.apply(tx, &child)).unwrap());
            drop(db);
            let db = store(&dir);
            let cleaned = tally(&db);
            assert!(!cleaned.counts.contains_key("D"));
            assert_eq!(cleaned.voters, after.voters);
            if !superseded {
                assert_eq!(cleaned.counts.len(), 2);
                assert_eq!(cleaned.counts["B"], 1);
                assert_eq!(cleaned.counts["C"], 1);
            }
        }
    }

    #[test]
    fn addable_vote_uses_saved_exact_label_after_reopen() {
        use crate::{
            model::{
                ids::{ChatId, MessageId},
                message::{MessageKey, MessageRef},
            },
            store::poll::DirectPollTally,
            transport::polls,
        };
        let dir = tempfile::tempdir().unwrap();
        let db = store(&dir);
        let peer = Jid::parse(PEER).unwrap();
        let target = MessageRef {
            key: MessageKey {
                chat: ChatId::from_jid(&peer).unwrap(),
                sender: None,
                direction: Direction::Outgoing,
                id: MessageId::new("EVENT").unwrap(),
            },
        };
        let route = Encoder::new(TokenDictionary::comparison_2_26_37_71())
            .encode(&node().attr("id", "EVENT"))
            .unwrap();
        let mut creation = parent();
        let mut ctx = vec![];
        prost::encoding::bytes::encode(3, &vec![5u8; 32], &mut ctx);
        prost::encoding::bytes::encode(35, &ctx, &mut creation);
        db.write(|tx| {
            tx.put_json(
                Table::Checkpoints,
                format!("received:{PEER}:EVENT").as_bytes(),
                1,
                &serde_json::json!({"status":"decrypted","route":route,"protobuf":creation}),
            )?;
            assert!(publish(
                tx,
                b"creation",
                &node().attr("id", "EVENT"),
                &parent()
            )?);
            assert!(publish(tx, b"fixture", &node(), &response(true, None))?);
            Ok(())
        })
        .unwrap();
        drop(db);
        let db = store(&dir);
        let voter = Jid::parse(OTHER).unwrap();
        let account = crate::session::AccountRecord {
            own_jid: Some(voter.clone()),
            registration: crate::session::RegistrationStatus::Registered,
            ..Default::default()
        };
        let head = db.journal_head().unwrap();
        let saved = db
            .read_events(&ConsumerId::new("draft").unwrap(), EventCursor::START, 1)
            .unwrap()
            .events
            .pop()
            .unwrap();
        let Some(MessageContent::PollVote {
            target: parent_ref,
            selected: draft,
        }) = db
            .read(|tx| {
                let choices = PollSelection::read(tx, &saved)?.unwrap();
                PollSelection::draft(tx, &saved, choices.visible()[2], 0, None)
            })
            .unwrap()
        else {
            panic!()
        };
        let (encoded, binding) =
            crate::transport::outgoing::prepare_vote(&db, &account, &peer, &parent_ref, &draft)
                .unwrap();
        let intent = MessageContent::PollVote {
            target: parent_ref.clone(),
            selected: draft.clone(),
        };
        let check = |tx: &crate::store::ReadTx<'_>| {
            crate::transport::outgoing::vote::check(tx, &intent, binding)
        };
        db.read(check).unwrap();
        let ballot = polls::decode_vote(&encoded).unwrap();
        assert_eq!(
            polls::decrypt_vote(&[5; 32], "EVENT", &peer, &voter, &ballot).unwrap(),
            [polls::option_hash(" C ").to_vec()]
        );
        assert_eq!(db.journal_head().unwrap(), head);
        for (i, label) in ["opaque", "C", " C "].into_iter().enumerate() {
            let encrypted = polls::encrypt_vote(
                &[5; 32],
                "EVENT",
                &peer,
                &peer,
                &[label.to_owned()],
                [i as u8; 12],
            )
            .unwrap();
            let payload = polls::vote_payload(&peer, &target, encrypted, 7);
            let id = format!("VOTE{i}");
            db.write(|tx| {
                publish(
                    tx,
                    format!("received:{PEER}:{id}").as_bytes(),
                    &node().attr("id", id.as_str()),
                    &payload,
                )
            })
            .unwrap();
            let tally = db
                .read(|tx| {
                    DirectPollTally::read(tx, &target.key.chat, Direction::Incoming, &target.key.id)
                })
                .unwrap();
            if i < 2 {
                assert!(tally.is_none());
            } else {
                assert_eq!(tally.unwrap().counts[" C "], 1);
            }
        }
        let own = Jid::parse(OTHER).unwrap();
        let mut received = target.clone();
        received.key.direction = Direction::Incoming;
        received.key.sender = Some(crate::model::ids::DeviceAddress::from_jid(&peer).unwrap());
        let encrypted =
            polls::encrypt_vote(&[5; 32], "EVENT", &peer, &own, &[" C ".into()], [12; 12]).unwrap();
        let payload = polls::vote_payload(&peer, &received, encrypted, 8);
        let stanza = Node::new("message")
            .attr("from", own.with_device(4))
            .attr("recipient", PEER)
            .attr("id", "OWN")
            .attr("type", "poll")
            .attr("t", "123");
        db.write(|tx| {
            crate::session::AccountRecord {
                own_jid: Some(own.clone()),
                registration: crate::session::RegistrationStatus::Registered,
                ..Default::default()
            }
            .save(tx)?;
            let event = own_device_message(
                tx,
                b"received-own:fixture:OWN",
                &peer,
                &stanza,
                &payload,
                &[],
            )?
            .unwrap();
            crate::store::poll::record_ballot(tx, &event, &payload, true)
        })
        .unwrap();
        drop(db);
        let db = store(&dir);
        let tally = db
            .read(|tx| {
                DirectPollTally::read(
                    tx,
                    &received.key.chat,
                    Direction::Incoming,
                    &received.key.id,
                )
            })
            .unwrap()
            .unwrap();
        assert_eq!(tally.counts[" C "], 2);
        // New ballots and a store reopen preserve the selected row.
        db.read(check).unwrap();
        let mut earlier = Envelope::decode(response(true, None).as_slice()).unwrap();
        earlier
            .addition
            .as_mut()
            .unwrap()
            .choice
            .as_mut()
            .unwrap()
            .name = "C".into();
        let n = node().attr("id", "EARLY").attr("t", "122");
        db.write(|tx| publish(tx, b"early", &n, &earlier.encode_to_vec()))
            .unwrap();
        // Displacement invalidates both the prepared vote and a fresh draft.
        assert!(db.read(check).is_err());
        assert!(
            crate::transport::outgoing::vote_payload_for(&db, &account, &peer, &parent_ref, &draft)
                .is_err()
        );
        let changed = db
            .read(|tx| {
                DirectPollTally::read(
                    tx,
                    &received.key.chat,
                    Direction::Incoming,
                    &received.key.id,
                )
            })
            .unwrap()
            .unwrap();
        assert_eq!(changed.counts.len(), 1);
        let header = db
            .read_events(
                &ConsumerId::new("ordered-results").unwrap(),
                EventCursor::START,
                1,
            )
            .unwrap()
            .events
            .pop()
            .unwrap();
        let results = db
            .read(|tx| crate::store::poll::PollResults::read(tx, &header))
            .unwrap()
            .unwrap();
        use crate::store::poll::{PollSelection, PollTap};
        let selection = db
            .read(|tx| PollSelection::read(tx, &header))
            .unwrap()
            .unwrap();
        let replacement = results.rows[2].id;
        assert_eq!(selection.visible(), [1, 2, replacement]);
        assert_eq!(selection.checked(), [replacement]);
        assert_eq!(selection.tap(replacement, 0, None), PollTap::Withdraw);
        assert_eq!(selection.tap(1, 0, None), PollTap::Propose(vec![1]));
        assert_eq!(selection.checked(), [replacement]);
        let rows = db
            .read(|tx| crate::store::poll::PollDisplayRow::read(tx, &header))
            .unwrap()
            .unwrap();
        assert_eq!(rows[2].id, replacement);
        assert_eq!(rows[2].checked, Some(true));
        assert_eq!(results.voters, 2);
        assert_eq!(
            results
                .rows
                .iter()
                .map(|r| (r.votes, r.progress))
                .collect::<Vec<_>>(),
            [(0, 0), (0, 0), (2, 100)]
        );
        assert_eq!(changed.counts["C"], 2);
    }

    #[test]
    fn poll_add_after_edit_uses_last_slot_in_direct_and_group_chats() {
        use crate::store::poll::PollCheckpoint;
        for group in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let db = store(&dir);
            let (n, raw, key, creator) = if group {
                (
                    group_node(),
                    response(false, Some(OTHER)),
                    group_inbox::key(
                        &Jid::parse("120363000000000001@g.us").unwrap(),
                        &Jid::parse(OTHER).unwrap(),
                        "EVENT",
                    )
                    .unwrap(),
                    OTHER,
                )
            } else {
                (
                    node(),
                    response(true, None),
                    format!("received:{PEER}:EVENT"),
                    PEER,
                )
            };
            let mut original = n.clone().attr("id", "EVENT");
            if group {
                original = original.attr("participant", OTHER);
            }
            let route = Encoder::new(TokenDictionary::comparison_2_26_37_71())
                .encode(&original)
                .unwrap();
            let mut fields = vec![0x58, 1];
            for name in b"DEFGHIJKLM" {
                fields.extend([0x1a, 3, 0x0a, 1, *name]);
            }
            let creation = poll(&fields);
            let retained: Vec<_> = (0..12).filter(|&i| i != 1).collect();
            db.write(|tx| {
                let mut row =
                    serde_json::json!({"status":"decrypted","route":route,"protobuf":creation});
                tx.put_json(Table::Checkpoints, key.as_bytes(), 1, &row)?;
                let chat = if group {
                    Jid::parse("120363000000000001@g.us")?
                } else {
                    Jid::parse(PEER)?
                };
                let actor = Jid::parse(PEER)?;
                assert!(resolve(tx, &n, &chat, &actor, &raw, &[])?.is_none());
                row["poll_edit"] = serde_json::json!({"id":"R","retained":retained});
                tx.put_json(Table::Checkpoints, key.as_bytes(), 1, &row)?;
                let mut removed = Envelope::decode(raw.as_slice()).unwrap();
                removed
                    .addition
                    .as_mut()
                    .unwrap()
                    .choice
                    .as_mut()
                    .unwrap()
                    .name = " B ".into();
                assert!(resolve(tx, &n, &chat, &actor, &removed.encode_to_vec(), &[])?.is_none());
                assert!(publish(tx, b"first", &n, &raw)?);
                Ok(())
            })
            .unwrap();
            drop(db);
            let db = store(&dir);
            let event = db
                .read_events(
                    &ConsumerId::new("edited-proposal").unwrap(),
                    EventCursor::START,
                    1,
                )
                .unwrap()
                .events
                .pop()
                .unwrap();
            let SyncEvent::NewMessage(m) = event.event else {
                panic!()
            };
            let MessageContent::PollOptionAdded(p) = m.content else {
                panic!()
            };
            let read = || {
                db.read(|tx| PollCheckpoint::read_inbox(tx, &m.key.chat, creator, &p.poll_id))
                    .unwrap()
                    .unwrap()
            };
            let first = read();
            let rows = first.snapshot();
            assert_eq!(rows.rows.len(), 13);
            assert_eq!(rows.rows[1].option.name, Some("B"));
            assert_eq!(rows.rows[12].option.name, Some(" C "));
            assert_eq!(rows.rows[12].id, 13);
            let early = n.clone().attr("id", "earlier").attr("t", "100");
            let mut other = Envelope::decode(raw.as_slice()).unwrap();
            other
                .addition
                .as_mut()
                .unwrap()
                .choice
                .as_mut()
                .unwrap()
                .name = "N".into();
            assert!(
                db.write(|tx| publish(tx, b"earlier", &early, &other.encode_to_vec()))
                    .unwrap()
            );
            let after = read();
            let rows = after.snapshot();
            assert_eq!(rows.rows.len(), 13);
            assert_eq!(rows.rows[1].option.name, Some("B"));
            assert_eq!(rows.rows[12].option.name, Some("N"));
            assert_eq!(rows.rows[12].id, 14);
        }
    }

    #[test]
    fn poll_add_direct_and_group_reopen_once() {
        for (group, creation) in [
            (false, parent()),
            (true, parent()),
            (false, timed(123000)),
            (true, timed(123000)),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let db = store(&dir);
            let (n, raw, key, creator) = if group {
                (
                    group_node(),
                    response(false, Some(OTHER)),
                    group_inbox::key(
                        &Jid::parse("120363000000000001@g.us").unwrap(),
                        &Jid::parse(OTHER).unwrap(),
                        "EVENT",
                    )
                    .unwrap(),
                    OTHER,
                )
            } else {
                (
                    node(),
                    response(true, None),
                    format!("received:{PEER}:EVENT"),
                    PEER,
                )
            };
            let mut original = n.clone().attr("id", "EVENT");
            if group {
                original = original.attr("participant", OTHER);
            }
            let route = Encoder::new(TokenDictionary::comparison_2_26_37_71())
                .encode(&original)
                .unwrap();
            db.write(|tx| {
                tx.put_json(
                    Table::Checkpoints,
                    key.as_bytes(),
                    1,
                    &serde_json::json!({"status":"decrypted","route":route,"protobuf":creation}),
                )?;
                assert!(publish(tx, b"fixture", &n, &raw)?);
                Ok(())
            })
            .unwrap();
            drop(db);
            let db = store(&dir);
            assert!(!db.write(|tx| publish(tx, b"fixture", &n, &raw)).unwrap());
            let batch = db
                .read_events(
                    &ConsumerId::new("poll_add").unwrap(),
                    EventCursor::START,
                    10,
                )
                .unwrap();
            assert_eq!(batch.events.len(), 1);
            let SyncEvent::NewMessage(m) = &batch.events[0].event else {
                panic!("group={group}")
            };
            let MessageContent::PollOptionAdded(r) = &m.content else {
                panic!()
            };
            assert_eq!(r.creator, creator);
            let automatic = || {
                db.read(|tx| PollCheckpoint::read_inbox(tx, &m.key.chat, creator, &r.poll_id))
                    .unwrap()
            };
            let saved = automatic().unwrap();
            let snapshot = saved.snapshot();
            assert_eq!(snapshot.rows.len(), 3);
            assert_eq!(snapshot.rows[2].digest, Some(r.digest));
            assert_eq!(snapshot.rows[2].child, Some(2));
            assert_eq!(snapshot.rows[2].option.stanza_id, Some(m.key.id.as_str()));
            assert_eq!(
                snapshot.rows[2].option.source,
                crate::model::poll_results::PollOptionSource::Added(123000)
            );
            assert_eq!(r.poll_id.as_str(), "EVENT");

            assert_eq!(r.name, " C ");
            assert_eq!(r.hash.as_deref(), Some("opaque"));
            assert_eq!(r.digest, super::super::super::polls::option_hash(" C "));
            assert_eq!(format!("{r:?}"), "PollAddition([redacted])");
            use crate::store::poll::PollProposals;
            let page = |start| {
                db.read(|tx| PollProposals::read(tx, &m.key.chat, creator, &r.poll_id, start, 1))
                    .unwrap()
            };
            assert_eq!(page(None).events, batch.events);
            assert!(page(None).next.is_none());
            assert!(
                db.read(|tx| PollProposals::read(
                    tx,
                    &m.key.chat,
                    "different",
                    &r.poll_id,
                    None,
                    1
                ))
                .unwrap()
                .events
                .is_empty()
            );
            use crate::store::poll::PollChildRemoval;
            let rollback: Result<()> = db.write(|tx| {
                let original_child = &batch.events[0];
                let change = PollChildRemoval::Changed { status: Some(21) };
                assert!(!change.apply(tx, original_child)?);
                let revoke = PollChildRemoval::Revoked {
                    displacement_property: 1,
                    status: None,
                };
                assert!(revoke.apply(tx, original_child)?);
                Err(crate::Error::Cancelled)
            });
            assert!(matches!(rollback, Err(crate::Error::Cancelled)));
            let second = n.clone().attr("id", "second");
            let aborted: Result<()> = db.write(|tx| {
                assert!(publish(tx, b"second", &second, &raw)?);
                Err(crate::Error::Cancelled)
            });
            assert!(aborted.is_err());
            assert_eq!(automatic().unwrap().modes.len(), 1);
            assert_eq!(page(None).events, batch.events);
            assert!(
                db.write(|tx| publish(tx, b"second", &second, &raw))
                    .unwrap()
            );
            assert_eq!(automatic().unwrap().modes.get(&3), Some(&Some(100)));
            let latest = page(None);
            assert_eq!(latest.events[0].cursor, EventCursor(2));
            assert_eq!(latest.next, Some(EventCursor(1)));
            assert_eq!(page(latest.next).events, batch.events);
            assert_eq!(db.write(|tx| tx.trim_events(EventCursor(1))).unwrap(), 1);
            assert!(page(None).next.is_none());
            assert_eq!(db.write(|tx| tx.trim_events(EventCursor(100))).unwrap(), 1);
            assert!(page(None).events.is_empty());
            assert_eq!(db.journal_head().unwrap(), EventCursor(2));
            assert_eq!(db.write(|tx| tx.trim_events(EventCursor(1))).unwrap(), 0);
            let third = n.clone().attr("id", "third");
            assert!(db.write(|tx| publish(tx, b"third", &third, &raw)).unwrap());
            let retained = page(None);
            assert_eq!(retained.events[0].cursor, EventCursor(3));
            assert!(retained.next.is_none());
            assert_eq!(
                db.read_events(&ConsumerId::new("poll_add").unwrap(), EventCursor(2), 1)
                    .unwrap()
                    .events,
                retained.events
            );
            // A late journal creation must still use the stored participant's
            // proposals, even if the caller supplies creator privileges.
            use crate::model::poll_results::{LocalPollError, LocalPollRules};
            use crate::store::poll::{JournalPollOption, PollCheckpoint};
            assert!(
                db.write(|tx| publish(tx, b"late-parent", &original, &creation))
                    .unwrap()
            );
            let saved_parent = db
                .read_events(&ConsumerId::new("late-parent").unwrap(), EventCursor(3), 1)
                .unwrap()
                .events
                .pop()
                .unwrap();
            let prepare = |status| {
                db.read(|tx| {
                    PollCheckpoint::prepare_journal_option(
                        tx,
                        &saved_parent,
                        "C",
                        LocalPollRules {
                            from_me: true,
                            state: 0,
                            excluded_chat: false,
                            group_status: status,
                            participant_enabled: true,
                            creator_enabled: true,
                            group_override: None,
                            now_ms: 1,
                            label_limit: 1,
                            option_limit: None,
                        },
                    )
                })
                .unwrap()
            };
            assert_eq!(
                prepare(None),
                JournalPollOption::Refused(LocalPollError::Duplicate)
            );
            if group {
                assert_eq!(
                    prepare(Some(3)),
                    JournalPollOption::Refused(LocalPollError::Ineligible)
                );
            }
            db.write(|tx| tx.bump_generation()).unwrap();
            assert!(automatic().is_none());
            assert!(page(None).events.is_empty());
        }
    }
    #[test]
    fn pending_poll_ack_after_edit_reclaims_capacity_without_reusing_original_ids() {
        use crate::model::{
            ids::MessageId,
            message::{MessageChange, MessageUpdate},
            poll_results::{LocalPollError, LocalPollRules, PollAckResult, PollOptionDecision},
        };
        use crate::store::poll::{
            JournalPollOption, LocalPollAck, LocalPollSave, PollCheckpoint, PollDisplayRow,
        };
        let dir = tempfile::tempdir().unwrap();
        let db = store(&dir);
        db.write(|tx| {
            tx.put_json(
                Table::Checkpoints,
                b"login-identity",
                1,
                &serde_json::json!({"pn":OTHER,"lid":"67890@lid"}),
            )?;
            assert!(publish(
                tx,
                b"parent",
                &node().attr("id", "EVENT"),
                &poll(b"\x1a\x03\x0a\x01D\x58\x01")
            )?);
            Ok(())
        })
        .unwrap();
        let header = db
            .read_events(&ConsumerId::new("edit-ack").unwrap(), EventCursor::START, 1)
            .unwrap()
            .events
            .pop()
            .unwrap();
        let SyncEvent::NewMessage(m) = &header.event else {
            panic!()
        };
        let save = |db: &ProtocolStore, id: &str, label: &str, limit| {
            PollCheckpoint::save_local_option(
                db,
                &header,
                &MessageId::new(id).unwrap(),
                label,
                LocalPollRules {
                    from_me: false,
                    state: 0,
                    excluded_chat: false,
                    group_status: None,
                    participant_enabled: true,
                    creator_enabled: false,
                    group_override: None,
                    now_ms: 1,
                    label_limit: 1,
                    option_limit: Some(limit),
                },
            )
            .unwrap()
        };
        assert_eq!(
            save(&db, "LOCAL", "C", 4),
            LocalPollSave::Saved(EventCursor(2))
        );
        let mut replacement = m.content.clone();
        let MessageContent::AndroidPoll { poll, .. } = &mut replacement else {
            panic!()
        };
        poll.options.remove(1);
        db.append_event(SyncEvent::MessageUpdated(MessageUpdate {
            key: m.key.clone(),
            server_timestamp: None,
            change: MessageChange::Edited(Box::new(replacement)),
        }))
        .unwrap();
        drop(db);
        let db = store(&dir);
        let ack = LocalPollAck {
            parent_state: 0,
            status: 4,
            time_ms: 200,
            limit_property: Some(3),
            displacement_property: 0,
        };
        let id = MessageId::new("LOCAL").unwrap();
        assert_eq!(
            ack.apply(&db, &header, &id).unwrap().0,
            PollAckResult::Accepted(PollOptionDecision::Insert)
        );
        assert_eq!(
            save(&db, "REMOVED", " B ", 4),
            LocalPollSave::Refused(JournalPollOption::Refused(LocalPollError::Duplicate))
        );
        assert_eq!(
            save(&db, "SECOND", "E", 4),
            LocalPollSave::Saved(EventCursor(4))
        );
        let earlier = LocalPollAck {
            time_ms: 100,
            ..ack
        };
        let second = MessageId::new("SECOND").unwrap();
        assert_eq!(
            earlier.apply(&db, &header, &second).unwrap().0,
            PollAckResult::Accepted(PollOptionDecision::Displace(3))
        );
        drop(db);
        let db = store(&dir);
        assert_eq!(
            earlier.apply(&db, &header, &second).unwrap().0,
            PollAckResult::AlreadyResolved
        );
        let rows = db
            .read(|tx| PollDisplayRow::read(tx, &header))
            .unwrap()
            .unwrap();
        assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), [1, 3, 16]);
        db.append_event(SyncEvent::MessageDeleted(m.key.clone()))
            .unwrap();
        assert_eq!(
            earlier.apply(&db, &header, &second).unwrap().0,
            PollAckResult::Unresolved
        );
    }

    #[test]
    fn local_poll_child_is_pending_once_across_reopen() {
        use crate::model::poll_results::{LocalPollError, LocalPollRules};
        use crate::store::poll::{
            JournalPollOption, LocalPollSave::*, PollCheckpoint, PollProposals,
        };
        let dir = tempfile::tempdir().unwrap();
        let db = store(&dir);
        let original = node().attr("id", "EVENT");
        db.write(|tx| {
            assert!(publish(tx, b"original", &original, &timed(123000))?);
            Ok(())
        })
        .unwrap();
        let header = db
            .read_events(
                &ConsumerId::new("poll-child").unwrap(),
                EventCursor::START,
                1,
            )
            .unwrap()
            .events
            .pop()
            .unwrap();
        let SyncEvent::NewMessage(m) = &header.event else {
            panic!()
        };
        let save = |db: &ProtocolStore, id: &str, label: &str| {
            PollCheckpoint::save_local_option(
                db,
                &header,
                &MessageId::new(id).unwrap(),
                label,
                LocalPollRules {
                    from_me: true,
                    state: 0,
                    excluded_chat: false,
                    group_status: None,
                    participant_enabled: true,
                    creator_enabled: false,
                    group_override: None,
                    now_ms: 123,
                    label_limit: 1,
                    option_limit: None,
                },
            )
            .unwrap()
        };
        assert_eq!(save(&db, "LOCAL", " C "), MissingContributor);
        assert_eq!(db.journal_head().unwrap(), header.cursor);
        db.write(|tx| {
            tx.put_json(
                Table::Checkpoints,
                b"login-identity",
                1,
                &serde_json::json!({"pn":OTHER}),
            )
        })
        .unwrap();
        assert_eq!(save(&db, "LOCAL", " C "), MissingContributor);
        let identity = |db: &ProtocolStore, lid: &str| {
            db.write(|tx| {
                tx.put_json(
                    Table::Checkpoints,
                    b"login-identity",
                    1,
                    &serde_json::json!({"pn":OTHER,"lid":lid}),
                )
            })
            .unwrap();
        };
        identity(&db, "67890@lid");
        let outcomes = std::thread::scope(|scope| {
            let a = scope.spawn(|| save(&db, "LOCAL", " C "));
            let b = scope.spawn(|| save(&db, "LOCAL", " C "));
            [a.join().unwrap(), b.join().unwrap()]
        });
        let at = EventCursor(2);
        assert!(outcomes.contains(&Saved(at)));
        assert!(outcomes.contains(&IdInUse(at)));
        drop(db);
        let db = store(&dir);
        assert_eq!(save(&db, "LOCAL", "D"), IdInUse(at));
        assert_eq!(
            save(&db, "OTHER", "C"),
            Refused(JournalPollOption::Refused(LocalPollError::Duplicate))
        );
        assert_eq!(db.journal_head().unwrap(), at);
        let (checkpoint, page) = db
            .read(|tx| {
                Ok((
                    PollCheckpoint::read_inbox(tx, &m.key.chat, PEER, &m.key.id)?.unwrap(),
                    PollProposals::read(tx, &m.key.chat, PEER, &m.key.id, None, 10)?,
                ))
            })
            .unwrap();
        let state = checkpoint.snapshot();
        assert_eq!(state.rows.len(), 3);
        let row = &state.rows[2];
        assert_eq!(
            row.option.source,
            crate::model::poll_results::PollOptionSource::Pending
        );
        assert_eq!(row.option.stanza_id, Some("LOCAL"));
        assert_eq!(row.option.name, Some("C"));
        use crate::store::poll::{PollControlRules, PollControls};
        let controls = |db: &ProtocolStore, excluded: &[i64]| {
            db.read(|tx| {
                PollControls::read(
                    tx,
                    &header,
                    PollControlRules {
                        participant_addition: true,
                        now_ms: 123,
                        ..Default::default()
                    },
                    excluded,
                )
            })
            .unwrap()
            .unwrap()
        };
        let pending = controls(&db, &[]);
        assert_eq!(pending.visible.len(), 2);
        assert_eq!(pending.pending, [14]);
        assert!(!pending.any_addition);
        assert!(pending.removable.is_empty());
        identity(&db, "67891@lid");
        assert!(controls(&db, &[]).pending.is_empty());
        identity(&db, "67890@lid");
        assert_eq!(row.child, Some(3));
        assert_eq!(page.events.len(), 1);
        let SyncEvent::NewMessage(child) = &page.events[0].event else {
            panic!()
        };
        assert_eq!(child.key.direction, Direction::Outgoing);
        assert_eq!(child.observed_at.0, 123);
        assert_eq!(child.server_timestamp, None);
        let MessageContent::PollOptionAdded(p) = &child.content else {
            panic!()
        };
        assert_eq!(p.name, "C");
        assert_eq!(Some(p.digest), row.digest);
        let mut names = vec!["A".to_owned(), "B".to_owned()];
        db.write(|tx| {
            PollCheckpoint::extend_vote_options(tx, &m.key.chat, PEER, &m.key.id, &mut names)
        })
        .unwrap();
        assert_eq!(names, ["A", "B"]);
        use crate::model::poll_results::{
            PollAckResult as Ack, PollChildVisibility as Visibility, PollOptionDecision,
        };
        use crate::store::poll::LocalPollAck;
        let ack = LocalPollAck {
            parent_state: 0,
            status: 4,
            time_ms: 123000,
            limit_property: None,
            displacement_property: 0,
        };
        let id = MessageId::new("LOCAL").unwrap();
        for invalid in [
            LocalPollAck { time_ms: 0, ..ack },
            LocalPollAck { status: 7, ..ack },
            LocalPollAck {
                parent_state: 1,
                ..ack
            },
        ] {
            assert_eq!(
                invalid.apply(&db, &header, &id).unwrap(),
                (Ack::Ignored, Visibility::Unchanged)
            );
        }
        let mut forged = header.clone();
        forged.account_generation.0 += 1;
        assert_eq!(ack.apply(&db, &forged, &id).unwrap().0, Ack::Unresolved);
        assert_eq!(
            ack.apply(&db, &header, &MessageId::new("UNKNOWN").unwrap())
                .unwrap()
                .0,
            Ack::Unresolved
        );
        assert_eq!(
            ack.apply(&db, &header, &id).unwrap(),
            (
                Ack::Accepted(PollOptionDecision::Insert),
                Visibility::Unchanged
            )
        );
        drop(db);
        let db = store(&dir);
        assert_eq!(
            ack.apply(&db, &header, &id).unwrap().0,
            Ack::AlreadyResolved
        );
        db.write(|tx| {
            PollCheckpoint::extend_vote_options(tx, &m.key.chat, PEER, &m.key.id, &mut names)
        })
        .unwrap();
        assert_eq!(names, ["A", "B", "C"]);
        assert!(controls(&db, &[]).pending.is_empty());
        assert_eq!(controls(&db, &[]).visible.last(), Some(&14));
        assert!(controls(&db, &[]).any_addition);
        assert_eq!(controls(&db, &[]).removable, [14]);
        assert!(controls(&db, &[14]).any_addition);
        assert!(controls(&db, &[14]).removable.is_empty());
        identity(&db, "67891@lid");
        assert!(!controls(&db, &[]).any_addition);
        assert!(controls(&db, &[]).removable.is_empty());
        identity(&db, "67890@lid");

        assert_eq!(save(&db, "REJECT", "D"), Saved(EventCursor(3)));
        let reject = MessageId::new("REJECT").unwrap();
        let full = LocalPollAck {
            limit_property: Some(2),
            ..ack
        };
        assert_eq!(
            full.apply(&db, &header, &reject).unwrap(),
            (
                Ack::Capacity,
                Visibility::Hidden {
                    refresh_preview: false
                }
            )
        );
        assert_eq!(ack.apply(&db, &header, &reject).unwrap().0, Ack::Unresolved);
        let updated = db
            .read(|tx| PollCheckpoint::read_inbox(tx, &m.key.chat, PEER, &m.key.id))
            .unwrap()
            .unwrap();
        assert_eq!(updated.modes.get(&4), Some(&Some(100)));
        assert_eq!(updated.snapshot().rows.len(), 3);
        let late = LocalPollAck {
            time_ms: 123001,
            ..ack
        };
        assert_eq!(
            late.apply(&db, &header, &id).unwrap().0,
            Ack::AlreadyResolved
        );
        assert_eq!(save(&db, "LATE", "D"), Saved(EventCursor(4)));
        let late_id = MessageId::new("LATE").unwrap();
        assert_eq!(
            late.apply(&db, &header, &late_id).unwrap().0,
            Ack::PastDeadline
        );
        drop(db);
        let db = store(&dir);
        assert_eq!(
            ack.apply(&db, &header, &late_id).unwrap().0,
            Ack::PastDeadline
        );
        use crate::store::poll::PollChildRemoval::{Changed, Revoked};
        let late_entry = db
            .read_events(&ConsumerId::new("poll-child").unwrap(), EventCursor(3), 1)
            .unwrap()
            .events
            .pop()
            .unwrap();
        let cleanup = Changed { status: None };
        let mut forged = late_entry.clone();
        forged.event_id = header.event_id;
        assert!(!db.write(|tx| cleanup.apply(tx, &forged)).unwrap());
        assert_eq!(
            save(&db, "NEW", "D"),
            Refused(JournalPollOption::Refused(LocalPollError::Duplicate))
        );
        let aborted: Result<()> = db.write(|tx| {
            assert!(cleanup.apply(tx, &late_entry)?);
            Err(crate::Error::Cancelled)
        });
        assert!(aborted.is_err());
        assert!(db.write(|tx| cleanup.apply(tx, &late_entry)).unwrap());
        assert!(!db.write(|tx| cleanup.apply(tx, &late_entry)).unwrap());
        assert_eq!(save(&db, "LATE", "D"), IdInUse(EventCursor(4)));
        assert_eq!(save(&db, "NEW", "D"), Saved(EventCursor(5)));
        let revoke = |property| Revoked {
            displacement_property: property,
            status: Some(7),
        };
        assert!(!db.write(|tx| revoke(0).apply(tx, &page.events[0])).unwrap());
        assert!(db.write(|tx| revoke(1).apply(tx, &page.events[0])).unwrap());
        assert_eq!(ack.apply(&db, &header, &id).unwrap().0, Ack::Unresolved);
        let mut remaining = vec!["A".to_owned(), "B".to_owned()];
        db.write(|tx| {
            PollCheckpoint::extend_vote_options(tx, &m.key.chat, PEER, &m.key.id, &mut remaining)
        })
        .unwrap();
        assert_eq!(remaining, ["A", "B"]);
        assert_eq!(db.write(|tx| tx.trim_events(EventCursor(5))).unwrap(), 5);
        assert_eq!(save(&db, "LOCAL", "C"), IdInUse(at));
        db.write(|tx| tx.bump_generation()).unwrap();
        assert_eq!(save(&db, "LOCAL", "C"), Refused(JournalPollOption::Stale));
    }
    #[test]
    fn creator_edit_uses_retained_account_chat_and_poll_after_reopen() {
        use crate::model::poll_results::{AndroidPollOption, PollEditError};
        use crate::store::poll::{PollCheckpoint, PollEditCheck::*};
        let dir = tempfile::tempdir().unwrap();
        let db = store(&dir);
        let me = Jid::parse(OTHER).unwrap();
        let peer = Jid::parse(PEER).unwrap();
        let creation = poll(b"\x1a\x03\x0a\x01D\x58\x01");
        let key = format!("received-own:{PEER}:EVENT");
        let mut sent = Vec::new();
        prost::encoding::string::encode(1, &PEER.to_owned(), &mut sent);
        prost::encoding::bytes::encode(2, &creation, &mut sent);
        let mut wrapped = Vec::new();
        prost::encoding::bytes::encode(31, &sent, &mut wrapped);
        let header = db
            .write(|tx| {
                let n = Node::new("message")
                    .attr("from", me.with_device(2))
                    .attr("recipient", peer.clone())
                    .attr("id", "EVENT");
                tx.put_json(
                    Table::Checkpoints,
                    key.as_bytes(),
                    1,
                    &serde_json::json!({"status":"decrypted","protobuf":wrapped}),
                )?;
                let event = own_device_message(
                    tx,
                    key.as_bytes(),
                    &peer,
                    &n,
                    &creation,
                    std::slice::from_ref(&me),
                )?
                .unwrap();
                tx.append_event(event)
            })
            .unwrap();
        let kept = [AndroidPollOption {
            name: "B".into(),
            hash: None,
            correct: false,
        }];
        let check = |db: &ProtocolStore, row: &crate::sync::EventEnvelope| {
            db.read(|tx| PollCheckpoint::check_journal_edit(tx, row, &kept, 0))
                .unwrap()
        };
        use crate::model::poll_results::{LocalPollError, LocalPollRules};
        use crate::store::poll::JournalPollOption as Proposal;
        let prepare = |db: &ProtocolStore, row: &crate::sync::EventEnvelope, label: &str| {
            db.read(|tx| {
                PollCheckpoint::prepare_journal_option(
                    tx,
                    row,
                    label,
                    LocalPollRules {
                        from_me: false,
                        state: 0,
                        excluded_chat: false,
                        group_status: Some(3),
                        participant_enabled: true,
                        creator_enabled: false,
                        group_override: None,
                        now_ms: 1,
                        label_limit: 1,
                        option_limit: None,
                    },
                )
            })
            .unwrap()
        };
        assert_eq!(prepare(&db, &header, "C"), Proposal::UnresolvedCreator);
        assert_eq!(check(&db, &header), UnresolvedCreator);
        db.write(|tx| {
            tx.put_json(
                Table::Checkpoints,
                b"login-identity",
                1,
                &serde_json::json!({"pn":OTHER,"lid":"67890@lid"}),
            )
        })
        .unwrap();
        assert_eq!(
            prepare(&db, &header, " A "),
            Proposal::Refused(LocalPollError::Duplicate)
        );
        assert!(matches!(
            prepare(&db, &header, " C "),
            Proposal::Prepared(_)
        ));
        assert_eq!(check(&db, &header), Refused(PollEditError::TooFewOptions));
        db.write(|tx| {
            assert!(publish(tx, b"child", &node(), &response(false, None))?);
            Ok(())
        })
        .unwrap();
        drop(db);
        let db = store(&dir);
        assert_eq!(check(&db, &header), Allowed);
        assert_eq!(
            prepare(&db, &header, "C"),
            Proposal::Refused(LocalPollError::Duplicate)
        );
        assert!(matches!(prepare(&db, &header, "👩‍💻"), Proposal::Prepared(_)));
        let mut forged = header.clone();
        forged.account_generation.0 += 1;
        assert_eq!(check(&db, &forged), Stale);
        let mut forged = header.clone();
        let SyncEvent::NewMessage(m) = &mut forged.event else {
            panic!()
        };
        m.key.chat =
            crate::model::ChatId::from_jid(&Jid::parse("15555550200@s.whatsapp.net").unwrap())
                .unwrap();
        assert_eq!(check(&db, &forged), Stale);
        let other = db.append_event(forged.event).unwrap();
        assert_eq!(check(&db, &other), Refused(PollEditError::TooFewOptions));
        let SyncEvent::NewMessage(m) = &header.event else {
            panic!()
        };
        let SyncEvent::NewMessage(other_m) = &other.event else {
            panic!()
        };
        db.write(|tx| {
            for _ in 0..130 {
                tx.append_event(SyncEvent::MessageDeleted(other_m.key.clone()))?;
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(check(&db, &header), Allowed);
        let mut replacement = m.content.clone();
        let MessageContent::AndroidPoll { poll, .. } = &mut replacement else {
            panic!()
        };
        let removed = poll.options.remove(0);
        poll.name = "updated".into();
        db.append_event(SyncEvent::MessageUpdated(
            crate::model::message::MessageUpdate {
                key: m.key.clone(),
                server_timestamp: None,
                change: crate::model::message::MessageChange::Edited(Box::new(replacement)),
            },
        ))
        .unwrap();
        drop(db);
        let db = store(&dir);
        assert_eq!(check(&db, &header), Allowed);
        assert_eq!(
            db.read(|tx| PollCheckpoint::check_journal_edit(tx, &header, &[removed], 0))
                .unwrap(),
            Refused(PollEditError::InvalidOrder)
        );
        use crate::store::poll::{PollControlRules, PollControls};
        let controls = |excluded: &[i64]| {
            db.read(|tx| {
                PollControls::read(
                    tx,
                    &header,
                    PollControlRules {
                        creator_original: true,
                        creator_addition: true,
                        edit_originals: true,
                        ..Default::default()
                    },
                    excluded,
                )
            })
            .unwrap()
        };
        let visible = controls(&[]).unwrap();
        assert_eq!(&visible.visible[..2], &[2, 3]);
        assert_eq!(visible.visible.len(), 3);
        assert!(visible.any_addition);
        assert_eq!(visible.visible, visible.removable);
        assert!(controls(&[2]).unwrap().removable.is_empty());
        db.append_event(SyncEvent::MessageDeleted(m.key.clone()))
            .unwrap();
        assert!(controls(&[]).is_none());
        assert_eq!(prepare(&db, &header, "D"), Proposal::Stale);
        assert_eq!(check(&db, &header), Stale);
    }

    #[test]
    fn poll_add_own_copy_uses_account_actor_and_received_parent() {
        let dir = tempfile::tempdir().unwrap();
        let db = store(&dir);
        let peer = Jid::parse(PEER).unwrap();
        let me = Jid::parse(OTHER).unwrap();
        let n = Node::new("message")
            .attr("from", me.with_device(2))
            .attr("recipient", peer.clone())
            .attr("id", "REPLY");
        let raw = response(false, None);
        let result = db
            .write(|tx| {
                tx.put_json(
                    Table::Checkpoints,
                    format!("received:{PEER}:EVENT").as_bytes(),
                    1,
                    &serde_json::json!({"status":"decrypted","protobuf":parent()}),
                )?;
                assert!(own_device_message(tx, b"own", &peer, &n, &raw, &[])?.is_none());
                assert!(
                    own_device_message(tx, b"own", &peer, &n, &raw, std::slice::from_ref(&me))?
                        .is_some()
                );
                tx.put_json(
                    Table::Checkpoints,
                    format!("received:{PEER}:EVENT").as_bytes(),
                    1,
                    &serde_json::json!({"status":"decrypted","protobuf":timed(123000)}),
                )?;
                for time in [None, Some("124")] {
                    let mut late = n.clone();
                    if let Some(t) = time {
                        late = late.attr("t", t);
                    }
                    assert!(
                        own_device_message(
                            tx,
                            b"own",
                            &peer,
                            &late,
                            &raw,
                            std::slice::from_ref(&me)
                        )?
                        .is_none()
                    );
                }
                own_device_message(tx, b"own", &peer, &n.attr("t", "123"), &raw, &[me])
            })
            .unwrap();
        let Some(SyncEvent::NewMessage(m)) = result else {
            panic!()
        };
        assert_eq!(m.key.direction, Direction::Outgoing);
        let saved = db.append_event(SyncEvent::NewMessage(m.clone())).unwrap();
        let page = db
            .read(|tx| {
                crate::store::poll::PollProposals::read(
                    tx,
                    &m.key.chat,
                    PEER,
                    &MessageId::new("EVENT")?,
                    None,
                    1,
                )
            })
            .unwrap();
        assert_eq!(page.events, vec![saved]);
        let (MessageContent::AndroidPoll { poll, .. }, None) =
            poll_creation::decode(b"parent", &node(), &parent(), &[]).unwrap()
        else {
            panic!()
        };
        let view = db
            .read(|tx| {
                crate::store::poll::PollProposals::resolve(
                    tx,
                    &m.key.chat,
                    PEER,
                    &MessageId::new("EVENT")?,
                    &poll,
                )
            })
            .unwrap();
        assert_eq!(view.deferred, 1);
        assert!(view.additions.is_empty());
        let MessageContent::PollOptionAdded(r) = m.content else {
            panic!()
        };

        assert_eq!(r.creator, PEER);
    }
    #[test]
    fn poll_add_boundaries() {
        let peer = Jid::parse(PEER).unwrap();
        let mut envelope = Envelope::decode(response(true, None).as_slice()).unwrap();
        for (name, valid) in [
            ("\u{2003}".into(), false),
            ("😀".repeat(1250), true),
            ("😀".repeat(1251), false),
        ] {
            envelope
                .addition
                .as_mut()
                .unwrap()
                .choice
                .as_mut()
                .unwrap()
                .name = name;
            assert_eq!(parse(&envelope.encode_to_vec()).is_some(), valid);
        }
        let (mut t, mut c) = parse(&response(true, None)).unwrap();
        t.remote = Some(OTHER.into());
        assert!(parent::creator(&t, &peer, &peer, &[]).is_none());
        for raw in [poll(&[]), poll(b"\x58\x01\x48\x01"), vec![]] {
            assert!(
                project(
                    &raw,
                    &peer,
                    t.id.clone(),
                    Choice {
                        name: c.name.clone(),
                        hash: None
                    },
                    &node()
                )
                .is_none()
            );
        }
        c.name = " A ".into();
        assert!(project(&parent(), &peer, t.id, c, &node()).is_none());
    }
}
