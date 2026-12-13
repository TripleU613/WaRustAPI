//! Android 2.26.43.72 FOp.CR7. See docs/protocol/status-notifications.md.
use super::{Direction, MessageContent, MessageId, parent::Target};
use crate::model::{
    jid::Jid,
    status_notification::{StatusNotification, StatusNotificationKind as Kind, StatusReference},
};
use prost::Message;

// DiW.98 and DiE.dynamicMethod 0046. Response precedes original on the wire.
#[derive(Message)]
struct Envelope {
    #[prost(message, optional, tag = "98")]
    notice: Option<Notice>,
}
#[derive(Message)]
struct Notice {
    #[prost(message, optional, tag = "1")]
    response: Option<Target>,
    #[prost(message, optional, tag = "2")]
    original: Option<Target>,
    #[prost(int32, optional, tag = "3")]
    kind: Option<i32>,
}

// FOp.CR7 0056..00aa uses the status singleton for both DxC calls.
// An embedded remote never selects the chat or an inbox record.
fn reference(t: Target, actor: Direction, own: &[Jid]) -> Option<StatusReference> {
    let participant = t
        .participant
        .as_deref()
        .and_then(|s| Jid::parse(s).ok())
        .filter(Jid::is_user_like)
        .map(|j| j.to_non_ad());
    // DxC.A00 005a..00b4 keeps fromMe on synchronized copies. For
    // incoming statuses compare the other claimed author to account identities.
    let from_account = match actor {
        Direction::Outgoing => Some(t.from_me),
        Direction::Incoming if t.from_me => Some(false),
        Direction::Incoming => participant.as_ref().and_then(|p| {
            if own.iter().any(|j| j.to_non_ad() == *p) {
                Some(true)
            } else if own.iter().any(|j| j.server == p.server) {
                Some(false)
            } else {
                None
            }
        }),
    };
    Some(StatusReference {
        id: MessageId::new(t.id).ok()?,
        from_account,
        participant: participant.map(|p| p.to_string()),
    })
}

pub(super) fn decode(
    payload: &[u8],
    fields: &[u32],
    actor: Direction,
    own: &[Jid],
) -> Option<MessageContent> {
    if !matches!(fields, [98] | [98, 35] | [35, 98]) {
        return None;
    }
    let n = Envelope::decode(payload).ok()?.notice?;
    // FOp.CR7 0024..0040 requires all three bits. EBf.forNumber and
    // DiE.A00 default unmapped values to UNKNOWN, distinct from absence.
    let kind = match n.kind? {
        1 => Kind::AddYours,
        2 => Kind::Reshare,
        3 => Kind::QuestionAnswerReshare,
        4 => Kind::GroupStatusReply,
        _ => Kind::Unknown,
    };
    Some(MessageContent::StatusNotification(Box::new(
        StatusNotification {
            kind,
            original: reference(n.original?, actor, own)?,
            response: reference(n.response?, actor, own)?,
        },
    )))
}

#[cfg(test)]
mod tests {
    use super::super::{
        SyncEvent, event,
        tests::{group_node, node},
    };
    use super::*;

    #[test]
    fn status_notification_distinguishes_keys_and_unknown_types() {
        for n in [node(), group_node()] {
            for (code, kind) in [
                (0, Kind::Unknown),
                (1, Kind::AddYours),
                (2, Kind::Reshare),
                (3, Kind::QuestionAnswerReshare),
                (4, Kind::GroupStatusReply),
                (99, Kind::Unknown),
            ] {
                let mut raw =
                    b"\x92\x06\x0e\x0a\x05\x10\x01\x1a\x01R\x12\x03\x1a\x01O\x18".to_vec();
                raw.push(code);
                let SyncEvent::NewMessage(m) = event(b"fixture", &n, &raw) else {
                    panic!()
                };
                let MessageContent::StatusNotification(s) = m.content else {
                    panic!()
                };
                assert_eq!(s.kind, kind);
                assert_eq!(s.original.id.as_str(), "O");
                assert_eq!(s.response.id.as_str(), "R");
                assert_eq!(s.original.from_account, None);
                assert_eq!(s.response.from_account, Some(false));
                assert_eq!(format!("{s:?}"), "StatusNotification([redacted])");
                assert_eq!(format!("{:?}", s.original), "StatusReference([redacted])");
                assert_eq!(
                    *s,
                    serde_json::from_slice::<StatusNotification>(&serde_json::to_vec(&s).unwrap())
                        .unwrap()
                );
            }
        }
    }
    #[test]
    fn status_notification_scopes_author_and_requires_complete_fields() {
        let me = Jid::parse("1@lid").unwrap();

        for (who, expected) in [
            ("1:2@lid", Some(true)),
            ("2@lid", Some(false)),
            ("3@s.whatsapp.net", None),
            ("bad", None),
        ] {
            let t = Target {
                id: "X".into(),
                participant: Some(who.into()),
                remote: Some("4@lid".into()),
                ..Default::default()
            };
            assert_eq!(
                reference(t, Direction::Incoming, std::slice::from_ref(&me))
                    .unwrap()
                    .from_account,
                expected
            );
        }
        for raw in [
            &b"\x92\x06\x0a\x0a\x03\x1a\x01R\x12\x03\x1a\x01O"[..],
            b"\x92\x06\x07\x0a\x03\x1a\x01R\x18\x02",
            b"\x92\x06\x07\x12\x03\x1a\x01O\x18\x02",
            b"\x92\x06\x09\x0a\x00\x12\x03\x1a\x01O\x18\x01",
            b"\x92\x06\x00\x92\x06\x00",
            b"\x92\x06\x0c\x0a\x03\x1a\x01R\x12\x03\x1a\x01O\x18\x01\x0a\x01x",
        ] {
            assert!(matches!(
                event(b"fixture", &node(), raw),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
    }
}
