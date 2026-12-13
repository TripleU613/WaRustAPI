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
