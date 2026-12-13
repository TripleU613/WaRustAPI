//! Android 2.26.43.72 F2g.A05 and FPo.CR7. See docs/protocol/status-interactions.md.
use super::{MessageId, parent::Target};
use crate::model::{
    jid::Jid,
    status_notification::{QuotedStatusAnswer, StatusReference},
};
use prost::Message;

// DiW.109 -> Dee.dynamicMethod. E9N has only QUESTION_ANSWER,
// including the fallback at FPo.CR7 016c for absent or unknown types.
#[derive(Message)]
struct Envelope {
    #[prost(message, optional, tag = "109")]
    status: Option<Answer>,
}
#[derive(Message)]
struct Answer {
    #[prost(int32, optional, tag = "1")]
    kind: Option<i32>,
    #[prost(string, optional, tag = "2")]
    text: Option<String>,
    #[prost(bytes = "bytes", tag = "3")]
    thumbnail: bytes::Bytes,
    #[prost(message, optional, tag = "4")]
    original: Option<Target>,
}

// None denotes a known outgoing copy. Never use the quoted participant
// or embedded DiT participant to choose the owner in this branch.
pub(super) fn decode(raw: &[u8], incoming: Option<&Jid>) -> Option<Box<QuotedStatusAnswer>> {
    match crate::signal::direct::payload_fields(raw).ok()?.as_slice() {
        [109] | [35, 109] | [109, 35] => {}
        _ => return None,
    }
    let answer = Envelope::decode(raw).ok()?.status?;
    let key = answer.original?;
    // FPo.CR7 00b0..00dc and 0214..022e, ownership-checked branch.
    if key.remote.as_deref() != Some("status@broadcast") || (incoming.is_none() && !key.from_me) {
        return None;
    }
    Some(Box::new(QuotedStatusAnswer {
        original: StatusReference {
            id: MessageId::new(key.id).ok()?,
            from_account: Some(incoming.is_none()),
            participant: incoming.map(ToString::to_string),
        },
        text: answer.text?,
        // DBg.A1T delegates to E2EThumbnailValidator. Drop only the preview.
        thumbnail: answer.thumbnail.try_into().ok(),
    }))
}

#[cfg(test)]
mod tests {
    use super::super::{
        SyncEvent, event,
        tests::{group_node, node},
    };
    use super::*;
    use crate::transport::quotes::reply_payload;

    fn fixture() -> Envelope {
        Envelope {
            status: Some(Answer {
                kind: Some(99),
                text: Some("private".into()),
                thumbnail: bytes::Bytes::from_static(b"\xff\xd8\xff"),
                original: Some(Target {
                    remote: Some("status@broadcast".into()),
                    id: "STATUS".into(),
                    participant: Some("3@lid".into()),
                    from_me: true,
                }),
            }),
        }
    }
    #[test]
    fn status_quote_sender_owns_original_not_reply_target() {
        let raw = fixture().encode_to_vec();
        assert_eq!(raw[..2], [0xea, 6]);
        for n in [node(), group_node()] {
            let payload = reply_payload("reply", "TARGET", "4@lid", raw.clone());
            let SyncEvent::NewMessage(m) = event(b"fixture", &n, &payload) else {
                panic!()
            };
            let s = m.quoted_status.as_ref().unwrap();
            assert_eq!(s.original.id.as_str(), "STATUS");
            assert_eq!(
                s.original.participant.as_deref(),
                Some("15555550100@s.whatsapp.net")
            );
            assert_eq!(s.original.from_account, Some(false));
            assert_eq!(s.text, "private");
            assert!(s.thumbnail.is_some());
            assert_eq!(format!("{s:?}"), "QuotedStatusAnswer([redacted])");
            let json = serde_json::to_vec(&m).unwrap();
            assert_eq!(
                serde_json::from_slice::<crate::model::message::Message>(&json).unwrap(),
                m
            );
            let mut old = serde_json::to_value(&m).unwrap();
            old.as_object_mut().unwrap().remove("quoted_status");
            let restored: crate::model::message::Message =
                serde_json::from_value(old.clone()).unwrap();
            assert!(restored.quoted_status.is_none());
            assert_eq!(serde_json::to_value(restored).unwrap(), old);
            let super::super::MessageContent::Text {
                quoted: Some(q), ..
            } = m.content
            else {
                panic!()
            };
            assert_eq!(q.key.id.as_str(), "TARGET");
        }
        assert!(matches!(
            event(b"fixture", &node(), &raw),
            SyncEvent::UnsupportedMessage(_)
        ));
    }
    #[test]
    fn status_quote_presence_owner_and_preview_checks() {
        let mut a = fixture().status.unwrap();
        let wire = |a: &Answer| {
            let mut raw = vec![0xea, 6];
            a.encode_length_delimited(&mut raw).unwrap();
            raw
        };
        a.thumbnail = bytes::Bytes::from_static(b"bad");
        a.text = Some(String::new());
        a.kind = None;
        let s = decode(&wire(&a), None).unwrap();
        assert_eq!(s.original.from_account, Some(true));
        assert!(s.original.participant.is_none() && s.thumbnail.is_none());
        assert!(decode(&wire(&a).repeat(2), None).is_none());
        a.text = None;
        assert!(decode(&wire(&a), None).is_none());
        a.text = Some("answer".into());
        a.original.as_mut().unwrap().from_me = false;
        assert!(decode(&wire(&a), None).is_none());
        a.original.as_mut().unwrap().from_me = true;
        a.original.as_mut().unwrap().remote = Some("1@lid".into());
        assert!(decode(&wire(&a), None).is_none());
        a.original = None;
        assert!(decode(&wire(&a), None).is_none());
    }
}
