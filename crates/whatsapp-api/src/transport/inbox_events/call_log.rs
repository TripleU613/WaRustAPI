//! Android 2.26.43.72 FPs.CR7. See docs/protocol/call-log.md.
use super::MessageContent;
use crate::model::{
    call_log::{CallLog, CallOutcome, CallParticipant, CallType},
    jid::{Jid, Server},
};
use prost::Message;

// DiW.69, DfP.dynamicMethod 006e and DiX.dynamicMethod 003a.
#[derive(Message)]
struct Envelope {
    #[prost(message, optional, tag = "69")]
    log: Option<Log>,
}
#[derive(Message)]
struct Log {
    #[prost(bool, optional, tag = "1")]
    video: Option<bool>,
    #[prost(int32, optional, tag = "2")]
    outcome: Option<i32>,
    #[prost(int64, optional, tag = "3")]
    duration: Option<i64>,
    #[prost(int32, optional, tag = "4")]
    kind: Option<i32>,
    #[prost(message, repeated, tag = "5")]
    participants: Vec<Participant>,
}
#[derive(Message)]
struct Participant {
    #[prost(string, optional, tag = "1")]
    jid: Option<String>,
    #[prost(int32, optional, tag = "2")]
    outcome: Option<i32>,
}

// FPs.CR7 0074, 01a0 and DiX.AZv fall back to the first enum value.
fn outcome(n: i32) -> CallOutcome {
    match n {
        1 => CallOutcome::Missed,
        2 => CallOutcome::Failed,
        3 => CallOutcome::Rejected,
        4 => CallOutcome::AcceptedElsewhere,
        5 => CallOutcome::Ongoing,
        6 => CallOutcome::SilencedByDnd,
        7 => CallOutcome::SilencedUnknownCaller,
        _ => CallOutcome::Connected,
    }
}
fn kind(n: i32) -> CallType {
    match n {
        1 => CallType::ScheduledCall,
        2 => CallType::VoiceChat,
        _ => CallType::Regular,
    }
}

pub(super) fn decode(payload: &[u8], fields: &[u32]) -> Option<MessageContent> {
    if !matches!(fields, [69] | [35, 69] | [69, 35]) {
        return None;
    }
    let log = Envelope::decode(payload).ok()?.log?;
    // FPs.CR7 0030..0064 requires presence, including explicit false and zero.
    let video = log.video?;
    let result = outcome(log.outcome?);
    let call_type = kind(log.kind?);
    let mut participants = Vec::with_capacity(log.participants.len());
    for p in log.participants {
        // DiX.BMl and BLx. Restrict participant claims to bare user addresses.
        let jid = Jid::parse(&p.jid?).ok()?;
        if !matches!(jid.server, Server::User | Server::Lid)
            || jid.is_ad()
            || jid.user.is_empty()
            || !jid.user.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        participants.push(CallParticipant {
            jid: jid.to_string(),
            outcome: outcome(p.outcome?),
        });
    }
    Some(MessageContent::CallLog(Box::new(CallLog {
        video,
        outcome: result,
        call_type,
        duration_secs: log.duration,
        participants,
    })))
}

#[cfg(test)]
mod tests {
    use super::super::{
        SyncEvent, event,
        tests::{group_node, node},
    };
    use super::*;
    use crate::model::call_log::CallHistoryRow;

    #[test]
    fn call_history_uses_all_lookup_columns_and_only_preserves_local_silence() {
        use CallOutcome::*;
        assert_eq!(
            [
                Connected,
                Missed,
                Failed,
                Rejected,
                AcceptedElsewhere,
                Ongoing,
                SilencedByDnd,
                SilencedUnknownCaller
            ]
            .map(CallOutcome::history_result),
            [5, 2, 3, 4, 6, 0, 2, 2]
        );
        for (n, group) in [(node(), false), (group_node(), true)] {
            let SyncEvent::NewMessage(mut m) =
                event(b"fixture", &n, b"\xaa\x04\x06\x08\x00\x10\x01\x20\x01")
            else {
                panic!()
            };
            let row = CallHistoryRow::from_message(&m, None).unwrap();
            assert_eq!(row.key.call_id, "call:fixture");
            assert_eq!(row.key.user, "15555550100@s.whatsapp.net");
            assert_eq!(row.key.transaction_id, -1);
            assert!(!row.key.from_me);
            assert_eq!(
                row.group.as_deref(),
                group.then_some("120363000000000001@g.us")
            );
            assert_eq!(
                (row.result, row.call_type, row.offer_silence_reason),
                (2, 1, 0)
            );
            assert!(!format!("{row:?}{:?}", row.key).contains("fixture"));
            let mut old = row.clone();
            old.offer_silence_reason = 1;
            old.result = 5;
            old.video = true;
            let merged = CallHistoryRow::from_message(&m, Some(&old)).unwrap();
            assert_eq!(
                (merged.offer_silence_reason, merged.result, merged.video),
                (1, 2, false)
            );
            for field in 0..4 {
                let mut other = old.clone();
                match field {
                    0 => other.key.user.push('x'),
                    1 => other.key.transaction_id = 0,
                    2 => other.key.call_id.push('x'),
                    _ => other.key.from_me = true,
                }
                assert_eq!(CallHistoryRow::from_message(&m, Some(&other)).unwrap(), row);
            }
            m.key.sender = None;
            m.key.direction = crate::model::message::Direction::Outgoing;
            if group {
                assert!(CallHistoryRow::from_message(&m, None).is_none());
            } else {
                assert!(CallHistoryRow::from_message(&m, None).unwrap().key.from_me);
            }
        }
    }

    #[test]
    fn local_call_history_survives_restart_without_importing_reports() {
        use crate::{
            model::ids::{AccountId, EventCursor},
            store::{
                ConsumerId, MasterKey, OpenOptions, ProtocolStore, StaticKeySource,
                call_history::CallHistoryView::*,
            },
        };
        let dir = tempfile::tempdir().unwrap();
        let open = || {
            ProtocolStore::open(OpenOptions {
                path: dir.path().join("history.redb"),
                account_id: AccountId::new("fixture").unwrap(),
                key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                    [71; 32],
                ))),
                create: true,
            })
            .unwrap()
        };
        let db = open();
        let raw = b"\xaa\x04\x06\x08\x01\x10\x03\x20\x02";
        let ordinary = event(b"fixture", &node(), raw);
        let SyncEvent::NewMessage(m) = &ordinary else {
            panic!()
        };
        use crate::model::{
            call_log::{CallHistoryColumns, CallParticipantColumns},
            ids::ContactId,
            jid::Jid,
        };
        let candidate = CallHistoryRow::from_message(m, None).unwrap();
        let old = serde_json::to_value(&candidate).unwrap();
        assert!(old.get("local").is_none());
        assert_eq!(
            serde_json::from_value::<CallHistoryRow>(old).unwrap(),
            candidate
        );
        let columns = CallHistoryColumns {
            row_id: 42,
            timestamp: 123,
            video_call: -1,
            duration: 71,
            call_result: 2,
            bytes_transferred: 1_i64 << 36,
            is_joinable_group_call: 2,
            terminated_by_device_switch: -1,
            offer_silence_reason: Some(2),
            call_type: None,
        };
        let part = |row_id, call_log_row_id, jid_row_id, call_result| CallParticipantColumns {
            row_id,
            call_log_row_id,
            jid_row_id,
            call_result,
        };
        let rows = [
            part(5, 42, 1, 4),
            part(3, 42, 2, 5),
            part(2, 42, 1, 3),
            part(4, 42, 3, 1),
            part(6, 43, 1, 6),
            part(7, 42, 4, 0),
        ];
        let mut prior = columns.project(candidate.key.clone(), None, &rows, |id| {
            if id == 3 {
                return None;
            }
            Some((
                ContactId::from_jid(&Jid::parse(&format!("1234{id}@lid")).unwrap()).unwrap(),
                if id == 4 { 99 } else { 11 },
            ))
        });
        assert_eq!(
            prior.participants,
            [("12341@lid".into(), 4), ("12342@lid".into(), 5)]
        );
        assert_eq!(prior.call_type, 0);
        {
            let ids = prior
                .local
                .as_ref()
                .unwrap()
                .participant_row_ids
                .as_ref()
                .unwrap();
            assert_eq!(ids.len(), 2);
            assert_eq!(ids["12341@lid"], 5);
            assert_eq!(ids["12342@lid"], 3);
            let mut reversed = prior.clone();
            reversed.participants.reverse();
            assert_eq!(prior.same_participant_map(&reversed), Some(true));
            let local = reversed.local.as_mut().unwrap();
            local
                .participant_row_ids
                .as_mut()
                .unwrap()
                .insert("12341@lid".into(), 1_i64 << 36);
            assert_eq!(prior.same_participant_map(&reversed), Some(false));
            reversed.local.as_mut().unwrap().participant_row_ids = None;
            assert_eq!(prior.same_participant_map(&reversed), None);
            reversed.participants[0].1 = 0;
            assert_eq!(prior.same_participant_map(&reversed), Some(false));
            reversed.participants.pop();
            assert_eq!(prior.same_participant_map(&reversed), Some(false));
            assert_eq!(prior.same_participant_map(&candidate), None);
        }
        let details = prior.local.as_mut().unwrap();
        use crate::model::{call_log::CallCreator, ids::DeviceAddress};
        details
            .apply_identifier_columns(
                1_i64 << 36,
                Some("private-random"),
                Some("private-telecom"),
                |row| {
                    assert_eq!(row, 1_i64 << 36);
                    Ok(Some(CallCreator::Device(DeviceAddress::from_jid(
                        &Jid::parse("12345:7@lid")?,
                    )?)))
                },
            )
            .unwrap();
        assert_eq!(
            format!("{:?}", details.identifiers.as_ref().unwrap()),
            "LocalCallIdentifiers([redacted])"
        );
        use crate::model::call_log::CallExtraColumns;
        details
            .apply_extra_columns(
                CallExtraColumns {
                    call_log_row_id: Some(42),
                    call_id: Some("joined"),
                    group_jid_row_id: 1_i64 << 40,
                    phash_identifier: Some("private-hash"),
                    joinable_video_call: 2,
                    self_other_device_connected: -1,
                    is_lgc_add: 1,
                },
                |id| {
                    assert_eq!(id, 1_i64 << 40);
                    Ok(Some(crate::model::ids::GroupId::from_jid(&Jid::parse(
                        "12345@g.us",
                    )?)?))
                },
            )
            .unwrap();
        details.apply_link_columns(Some(17), true, 9, |id| {
            assert_eq!(id, 9);
            ContactId::from_jid(&Jid::parse("12341@lid").unwrap()).ok()
        });
        let link = details.call_link.as_ref().unwrap();
        assert!(link.creator.is_some());
        assert!(!format!("{link:?}").contains("12341"));
        details.apply_notification_columns(6, Some("private-id"), 19, 1_i64 << 36, 2);
        let reminder = details.reminder.as_ref().unwrap();
        assert!(reminder.notified);
        assert!(!format!("{reminder:?}").contains("private-id"));
        assert_eq!(
            (details.duration, details.bytes_transferred),
            (71, 1_i64 << 36)
        );
        assert!(details.joinable && !details.terminated_by_device_switch && !prior.video);
        assert_eq!(
            CallHistoryColumns::default()
                .project(candidate.key, None, &[], |_| None)
                .offer_silence_reason,
            0
        );
        let cursor = db.append_event(ordinary).unwrap().cursor;
        let reply = crate::transport::quotes::reply_payload(
            "reply",
            "fixture",
            "15555550100@s.whatsapp.net",
            raw.to_vec(),
        );
        db.append_event(event(b"reply", &node().attr("id", "reply"), &reply))
            .unwrap();
        let consumer = ConsumerId::new("history").unwrap();
        let read = |db: &ProtocolStore, view: crate::store::call_history::CallHistoryView| {
            db.read(|tx| view.read(tx, &consumer, EventCursor::START, 2))
                .unwrap()
        };
        assert!(read(&db, Matched).is_empty());
        assert_eq!(read(&db, Quotes)[0].offer_silence_reason, 0);
        let head = db.journal_head().unwrap();
        db.write(|tx| {
            let mut other = prior.clone();
            other.offer_silence_reason = 1;
            other.save_local(tx)?;
            prior.save_local(tx)?;
            other.key.from_me = true;
            other.save_local(tx)
        })
        .unwrap();
        drop(db);
        let db = open();
        assert_eq!(read(&db, Matched).as_slice(), std::slice::from_ref(&prior));
        assert!(
            db.read(|tx| Quotes.read(tx, &consumer, EventCursor::START, 0))
                .is_err()
        );
        use crate::store::call_history::MatchedCallSummary;
        let summaries =
            |after, limit| db.read(|tx| MatchedCallSummary::read(tx, &consumer, after, limit));
        let first = summaries(EventCursor::START, 2).unwrap();
        assert_eq!(first, summaries(EventCursor::START, 1).unwrap());
        assert!(summaries(cursor, 1).unwrap().is_empty());
        assert!(summaries(EventCursor::START, 0).is_err());
        assert_eq!(
            serde_json::to_value(first).unwrap(),
            serde_json::json!([{
                "from_me":false,"video":false,"result":2,"participant_count":2,
                "heading":{"compact":"Voice call link","expanded":"Voice call link","property":null,"compact_if_18a3":false},
                "notice":{"text":"Unknown caller","icon":"0x7f080df7","requires_18a3":false},
                "caller_name_modes":null,
                "appearances":{
                  "default_mode":{"icon":"0x7f080f35","tint":"0x7f060215","detail_color":"0x7f060371"},
                  "alternate_off":{"icon":"0x7f080f35","tint":"0x7f0607c9","detail_color":"0x7f060371"},
                  "alternate_on":{"icon":"0x7f080f35","tint":"0x7f0607c9","detail_color":"0x7f060371"}
                },
                "display_call_type":0,"participant_sheet_code":45,"display_duration":null,"time_source":"saved_link","duration_labels":null,"data_usage_en":null,"outcome_4515_off":null,"outcome_4515_on":null,"connected_participants":1,"participants_result_5_or_100":1,
                "offer_silence_reason":2,"silence_invariant_holds":true,
                "group_checks":{"distinct_participants":2,"group_call":true,"group_without_jid_except_types_2_3":true,"small_type_3_without_jid":false},
                "notification_checks":{"missed":true,"rejected":false,"incoming_except_5_6_9":true,
                    "missed_privacy":true,"missed_dnd":false,"missed_group_disabled":false,
                    "missed_app_or_calls_disabled":false,"mode_invariant_holds":true},
                "has_local_details":true,"participant_ids_complete":true,"notification_mode":"Silent","has_reminder":true,
                "has_call_link":true,"has_creator_device":true,"joinable_video_call":true,
                "self_other_device_connected":false
            }])
        );
        let mut diagnostic = read(&db, Matched).remove(0);
        let ids = diagnostic
            .local
            .as_ref()
            .unwrap()
            .identifiers
            .as_ref()
            .unwrap();
        assert_eq!(ids.creator_device.as_ref().unwrap().device.0, 7);
        assert_eq!(ids.call_random_id.as_deref(), Some("private-random"));
        assert_eq!(ids.telecom_uuid.as_deref(), Some("private-telecom"));
        let local = diagnostic.local.as_mut().unwrap();
        let extra = local.extra.as_ref().unwrap();
        assert!(extra.group.is_some() && extra.joinable_video_call && extra.is_lgc_add);
        assert!(!extra.self_other_device_connected);
        assert_eq!(extra.phash_identifier.as_deref(), Some("private-hash"));
        assert!(!format!("{extra:?}").contains("private-hash"));
        assert!(
            local
                .apply_extra_columns(
                    CallExtraColumns {
                        call_log_row_id: Some(0),
                        ..Default::default()
                    },
                    |_| panic!()
                )
                .is_err()
        );
        assert_eq!(local.extra.as_ref().unwrap().call_id, "joined");
        local
            .apply_extra_columns(
                CallExtraColumns {
                    call_log_row_id: Some(0),
                    call_id: Some(""),
                    ..Default::default()
                },
                |_| Ok(None),
            )
            .unwrap();
        assert_eq!(local.extra.as_ref().unwrap().row_id, 0);
        local
            .apply_extra_columns(Default::default(), |_| panic!())
            .unwrap();
        assert!(local.extra.is_none());
        diagnostic.result = 1;
        diagnostic.group = None;
        diagnostic.key.from_me = false;
        diagnostic.participants.clear();
        assert!(diagnostic.silence_invariant_holds(false));
        diagnostic.key.from_me = true;
        assert!(!diagnostic.silence_invariant_holds(false));
        diagnostic.key.from_me = false;
        for (id, present) in [(None, true), (Some(0), true), (Some(4), false)] {
            let details = diagnostic.local.as_mut().unwrap();
            details.apply_link_columns(Some(-2), true, i32::MIN, |row| {
                assert_eq!(row, i64::from(i32::MIN));
                None
            });
            assert_eq!(details.call_link.as_ref().unwrap().row_id, -2);
            details.apply_link_columns(id, present, 1, |_| panic!("unexpected lookup"));
            assert!(!diagnostic.silence_invariant_holds(false));
            assert!(diagnostic.silence_invariant_holds(true));
        }
        let reports = read(&db, Candidates);
        assert_eq!(reports.len(), 1);
        assert_eq!(
            (
                reports[0].offer_silence_reason,
                reports[0].video,
                reports[0].result
            ),
            (2, true, 4)
        );
        let quotes = read(&db, Quotes);
        assert_eq!(quotes.len(), 1);
        assert!(quotes[0].local.is_none() && reports[0].local.is_none());
        assert_eq!(
            (quotes[0].timestamp_ms, quotes[0].offer_silence_reason),
            (Some(0), 2)
        );
        assert!(
            db.read(|tx| Quotes.read(tx, &consumer, EventCursor::START, 1))
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            db.read(|tx| Quotes.read(tx, &consumer, cursor, 1)).unwrap(),
            quotes
        );
        assert_eq!(db.journal_head().unwrap(), head);
        let rollback: crate::Result<()> = db.write(|tx| {
            prior.key.delete_local(tx)?;
            Err(crate::Error::Cancelled)
        });
        assert!(rollback.is_err());
        assert_eq!(
            db.read(|tx| prior.key.read_local(tx)).unwrap(),
            Some(prior.clone())
        );
        assert!(db.write(|tx| prior.key.delete_local(tx)).unwrap());
        assert!(!db.write(|tx| prior.key.delete_local(tx)).unwrap());
        assert!(read(&db, Matched).is_empty());
        db.write(|tx| prior.save_local(tx)).unwrap();
        // Later events fall outside both original page limits. Withhold
        // removed reports without erasing independently stored local calls.
        let source = db.read_events(&consumer, EventCursor::START, 2).unwrap();
        let SyncEvent::NewMessage(report) = &source.events[0].event else {
            panic!()
        };
        let SyncEvent::NewMessage(quote) = &source.events[1].event else {
            panic!()
        };
        // Each host expires independently of the call time in the saved row.
        use crate::model::time::Timestamp;
        let mut timed = report.clone();
        timed.ephemerality.expiration_seconds = Some(1);
        timed.server_timestamp = Some(Timestamp(1_000));
        let mut reply = quote.clone();
        reply.ephemerality.expiration_seconds = Some(2);
        reply.server_timestamp = timed.server_timestamp;
        db.append_event(SyncEvent::NewMessage(timed.clone()))
            .unwrap();
        db.append_event(SyncEvent::NewMessage(reply)).unwrap();
        let count = |view: crate::store::call_history::CallHistoryView, now| {
            db.read(|tx| view.read_at(tx, &consumer, head, 2, Timestamp(now)))
                .unwrap()
                .len()
        };
        for view in [Candidates, Matched] {
            assert_eq!(count(view, 999), 0);
            assert_eq!(count(view, 1_999), 1);
            assert_eq!(count(view, 2_000), 0);
        }
        assert_eq!(count(Quotes, 2_000), 1);
        assert_eq!(count(Quotes, 3_000), 0);
        let after_timed = db.journal_head().unwrap();
        timed.server_timestamp = None;
        db.append_event(SyncEvent::NewMessage(timed)).unwrap();
        assert!(
            db.read(|tx| Matched.read_at(tx, &consumer, after_timed, 1, Timestamp(1_500)))
                .unwrap()
                .is_empty()
        );
        assert!(
            db.read(|tx| MatchedCallSummary::read(tx, &consumer, head, 3))
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            db.read(|tx| prior.key.read_local(tx)).unwrap(),
            Some(prior.clone())
        );
        db.append_event(SyncEvent::MessageDeleted(quote.key.clone()))
            .unwrap();
        assert!(read(&db, Quotes).is_empty());
        assert_eq!(read(&db, Matched).len(), 1);
        db.append_event(SyncEvent::ChatCleared {
            chat: report.key.chat.clone(),
            cleared_at: Timestamp(999),
        })
        .unwrap();
        assert!(read(&db, Candidates).is_empty());
        assert!(read(&db, Matched).is_empty());
        assert!(
            db.read(|tx| MatchedCallSummary::read(tx, &consumer, EventCursor::START, 1))
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            db.read(|tx| prior.key.read_local(tx)).unwrap(),
            Some(prior.clone())
        );
        assert_eq!(db.consumer_cursor(&consumer).unwrap(), EventCursor::START);
        db.write(|tx| tx.bump_generation()).unwrap();
        assert!(read(&db, Candidates).is_empty());
        assert!(read(&db, Quotes).is_empty());
        assert!(db.read(|tx| prior.key.read_local(tx)).unwrap().is_none());
    }

    #[test]
    fn call_history_cursor_order_and_privacy_silence() {
        let SyncEvent::NewMessage(m) =
            event(b"fixture", &node(), b"\xaa\x04\x06\x08\x00\x10\x00\x20\x00")
        else {
            panic!()
        };
        let mut row = CallHistoryRow::from_message(&m, None).unwrap();
        assert!(row.silence_invariant_holds(false));
        let mut first = row.clone();
        first.timestamp_ms = Some(999999);
        row.offer_silence_reason = 2;
        let mut unrelated = first.clone();
        unrelated.key.transaction_id = 0;
        assert_eq!(
            CallHistoryRow::reconcile_history(&m, &[first, row.clone(), unrelated]),
            Some(row.clone())
        );
        assert!(!row.silence_invariant_holds(false));
        assert!(row.silence_invariant_holds(true));
        row.participants = vec![("a".into(), 2), ("a".into(), 5)];
        assert!(!row.silence_invariant_holds(false));
        row.participants.push(("b".into(), 5));
        assert!(row.silence_invariant_holds(false));
        row.participants.clear();
        row.group = Some("group".into());
        assert!(row.silence_invariant_holds(false));
        row.group = None;
        row.result = 2;
        assert!(row.silence_invariant_holds(false));
        row.key.from_me = true;
        assert!(!row.silence_invariant_holds(true));
        row.result = 0;
        assert!(row.silence_invariant_holds(false));
    }

    #[test]
    fn call_history_quote_and_ordinary_return_branches_are_separate() {
        let raw = b"\xaa\x04\x06\x08\x01\x10\x03\x20\x02";
        for n in [node(), group_node()] {
            let SyncEvent::NewMessage(ordinary) = event(b"fixture", &n, raw) else {
                panic!()
            };
            let mut prior = CallHistoryRow::from_message(&ordinary, None).unwrap();
            prior.video = false;
            prior.result = 2;
            prior.offer_silence_reason = 1;
            assert!(CallHistoryRow::reconcile(&ordinary, None).is_none());
            assert_eq!(
                CallHistoryRow::reconcile(&ordinary, Some(&prior)),
                Some(prior.clone())
            );
            let reply = |id: &str, body: Vec<u8>| {
                let payload = crate::transport::quotes::reply_payload(
                    "reply",
                    id,
                    "15555550100@s.whatsapp.net",
                    body,
                );
                let SyncEvent::NewMessage(m) = event(b"fixture", &n, &payload) else {
                    panic!()
                };
                m
            };
            let m = reply("target", raw.to_vec());
            let row = CallHistoryRow::reconcile(&m, Some(&prior)).unwrap();
            assert_eq!(row.key.call_id, "call:target");
            assert_eq!(
                (row.video, row.result, row.call_type, row.timestamp_ms),
                (true, 4, 2, Some(0))
            );
            assert_eq!(row.offer_silence_reason, 0);
            prior.key.call_id = row.key.call_id.clone();
            assert!(CallHistoryRow::reconcile(&ordinary, Some(&prior)).is_none());
            let mut expected = row.clone();
            let mut last = prior.clone();
            last.offer_silence_reason = 2;
            last.video = false;
            expected.offer_silence_reason = 2;
            assert_eq!(
                CallHistoryRow::reconcile_history(&m, &[prior.clone(), last]),
                Some(expected.clone())
            );
            expected.offer_silence_reason = 1;
            assert_eq!(CallHistoryRow::reconcile(&m, Some(&prior)), Some(expected));
            assert_eq!(CallHistoryRow::reconcile(&m, None), Some(row));
            let mut json = serde_json::to_value(&m).unwrap();
            assert_eq!(
                serde_json::from_value::<crate::model::message::Message>(json.clone()).unwrap(),
                m
            );
            json.as_object_mut().unwrap().remove("quoted_call");
            let old: crate::model::message::Message = serde_json::from_value(json.clone()).unwrap();
            assert_eq!(serde_json::to_value(&old).unwrap(), json);
            assert!(CallHistoryRow::reconcile(&old, Some(&prior)).is_none());
            for bad in [raw[..5].to_vec(), [raw.as_slice(), b"\x0a\x00"].concat()] {
                assert!(reply("target", bad).quoted_call.is_none());
            }
        }
    }

    #[test]
    fn call_log_explicit_defaults_and_sender_claims() {
        for n in [node(), group_node()] {
            let SyncEvent::NewMessage(m) =
                event(b"fixture", &n, b"\xaa\x04\x06\x08\x00\x10\x00\x20\x00")
            else {
                panic!()
            };
            let MessageContent::CallLog(log) = m.content else {
                panic!()
            };
            assert!(!log.video);
            assert_eq!(log.outcome, CallOutcome::Connected);
            assert_eq!(log.call_type, CallType::Regular);
            assert_eq!(log.duration_secs, None);
            assert!(log.participants.is_empty());
        }
        let raw=b"\x9a\x02\x00\xaa\x04\x1e\x08\x01\x10\x07\x18\x3c\x20\x02\x2a\x09\x0a\x05\x31@lid\x10\x04\x2a\x09\x0a\x05\x32@lid\x10\x03";
        let SyncEvent::NewMessage(m) = event(b"fixture", &node(), raw) else {
            panic!()
        };
        let candidate = CallHistoryRow::from_message(&m, None).unwrap();
        assert_eq!(
            candidate.participants,
            [("1@lid".into(), 6), ("2@lid".into(), 4)]
        );
        assert_eq!((candidate.result, candidate.call_type), (2, 2));
        assert!(
            serde_json::to_value(candidate)
                .unwrap()
                .get("duration_secs")
                .is_none()
        );
        let MessageContent::CallLog(log) = m.content else {
            panic!()
        };
        assert!(log.video);
        assert_eq!(log.outcome, CallOutcome::SilencedUnknownCaller);
        assert_eq!(log.call_type, CallType::VoiceChat);
        assert_eq!(log.duration_secs, Some(60));
        assert_eq!(log.participants[0].jid, "1@lid");
        assert_eq!(log.participants[0].outcome, CallOutcome::AcceptedElsewhere);
        assert_eq!(log.participants[1].outcome, CallOutcome::Rejected);
        assert_eq!(format!("{log:?}"), "CallLog([redacted])");
        assert_eq!(
            format!("{:?}", log.participants[0]),
            "CallParticipant([redacted])"
        );
        assert_eq!(
            *log,
            serde_json::from_slice::<CallLog>(&serde_json::to_vec(&log).unwrap()).unwrap()
        );
    }

    #[test]
    fn call_log_missing_presence_and_mixed_roots() {
        for raw in [
            &b"\xaa\x04\x04\x10\x00\x20\x00"[..],
            b"\xaa\x04\x04\x08\x00\x20\x00",
            b"\xaa\x04\x04\x08\x00\x10\x00",
            b"\xaa\x04\x00\xaa\x04\x06\x08\x00\x10\x00\x20\x00",
            b"\xaa\x04\x06\x08\x00\x10\x00\x20\x00\x0a\x01x",
            b"\xaa\x04\x02\x08",
        ] {
            assert!(matches!(
                event(b"fixture", &node(), raw),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
        for (jid, status) in [
            (None, Some(1)),
            (Some("1@lid"), None),
            (Some("1@g.us"), Some(0)),
            (Some("1:2@lid"), Some(0)),
            (Some("1@lid"), Some(99)),
        ] {
            let raw = Envelope {
                log: Some(Log {
                    video: Some(true),
                    kind: Some(90),
                    outcome: Some(-1),
                    duration: None,
                    participants: vec![Participant {
                        jid: jid.map(str::to_owned),
                        outcome: status,
                    }],
                }),
            }
            .encode_to_vec();
            if status == Some(99) {
                let Some(MessageContent::CallLog(log)) = decode(&raw, &[69]) else {
                    panic!()
                };
                assert_eq!(log.call_type, CallType::Regular);
                assert_eq!(log.outcome, CallOutcome::Connected);
                assert_eq!(log.participants[0].outcome, CallOutcome::Connected);
            } else {
                assert!(decode(&raw, &[69]).is_none())
            }
        }
    }
}
