//! Android 2.26.43.72 reply readers. See docs/protocol/selection-replies.md.
use super::{MessageContent, Node, SharedContext};
use crate::model::{jid::Jid, message::SelectionReply};
use prost::Message;

// DiW.dynamicMethod, Cey.CR7, Cf2.CR7 and FPS.CR7.
#[derive(Message)]
struct Envelope {
    #[prost(message, optional, tag = "29")]
    template: Option<Template>,
    #[prost(message, optional, tag = "39")]
    list: Option<List>,
    #[prost(message, optional, tag = "43")]
    button: Option<Button>,
}

// BOV.dynamicMethod 006a. Cey.CR7 checks presence only for the carousel.
#[derive(Message)]
struct Template {
    #[prost(string, tag = "1")]
    id: String,
    #[prost(string, tag = "2")]
    text: String,
    #[prost(message, optional, tag = "3")]
    context: Option<SharedContext>,
    #[prost(uint32, tag = "4")]
    index: u32,
    #[prost(uint32, optional, tag = "5")]
    carousel: Option<u32>,
}

// Df1.dynamicMethod 005a. FPS.CR7 0054..0066 reads string case 2.
#[derive(Message)]
struct Button {
    #[prost(string, tag = "1")]
    id: String,
    #[prost(string, tag = "2")]
    text: String,
    #[prost(message, optional, tag = "3")]
    context: Option<SharedContext>,
    #[prost(int32, tag = "4")]
    kind: i32,
}

// BOU.dynamicMethod 005c and BNw.dynamicMethod.
#[derive(Message)]
struct List {
    #[prost(string, tag = "1")]
    title: String,
    #[prost(int32, tag = "2")]
    kind: i32,
    #[prost(message, optional, tag = "3")]
    row: Option<Row>,
    #[prost(message, optional, tag = "4")]
    context: Option<SharedContext>,
    #[prost(string, tag = "5")]
    description: String,
}
#[derive(Message)]
struct Row {
    #[prost(string, tag = "1")]
    id: String,
}

pub(super) fn decode(
    key: &[u8],
    node: &Node,
    payload: &[u8],
    fields: &[u32],
    own: &[Jid],
) -> Option<(MessageContent, Option<u32>)> {
    if fields.iter().filter(|&&n| n != 35).count() != 1 {
        return None;
    }
    let e = Envelope::decode(payload).ok()?;
    let (reply, context) = if let Some(t) = e.template {
        (
            SelectionReply::Template {
                id: t.id,
                text: t.text,
                index: t.index,
                carousel: t.carousel,
            },
            t.context,
        )
    } else if let Some(l) = e.list {
        let row_id = l.row.unwrap_or_default().id;
        // Cf2.CR7 0070..0108 calls Java String.length(), counting UTF-16 units.
        if l.title.encode_utf16().count() > 256
            || l.description.encode_utf16().count() > 1024
            || row_id.encode_utf16().count() > 200
        {
            return None;
        }
        // BtK.forNumber maps 1 to SINGLE_SELECT. Cf2 defaults to UNKNOWN.
        (
            SelectionReply::List {
                title: l.title,
                description: l.description,
                row_id,
                single_select: l.kind == 1,
            },
            l.context,
        )
    } else {
        let b = e.button?;
        // E9h.forNumber and FPS.CR7 0026..0042: only DISPLAY_TEXT.
        if b.kind != 1 {
            return None;
        }
        (
            SelectionReply::Button {
                id: b.id,
                text: b.text,
            },
            b.context,
        )
    };
    let (quoted, expiration) = context.unwrap_or_default().resolve(key, node, own)?;
    Some((MessageContent::Selection { reply, quoted }, expiration))
}

#[cfg(test)]
mod tests {
    use super::super::{
        SyncEvent, event,
        tests::{group_node, node},
    };
    use super::*;
    #[test]
    fn selection_wire_defaults_quotes_and_unknown_types() {
        for (bytes, want) in [
            (
                &b"\xea\x01\x00"[..],
                SelectionReply::Template {
                    id: String::new(),
                    text: String::new(),
                    index: 0,
                    carousel: None,
                },
            ),
            (
                b"\xea\x01\x04\x20\x02\x28\x00",
                SelectionReply::Template {
                    id: String::new(),
                    text: String::new(),
                    index: 2,
                    carousel: Some(0),
                },
            ),
            (
                b"\xda\x02\x02\x20\x01",
                SelectionReply::Button {
                    id: String::new(),
                    text: String::new(),
                },
            ),
            (
                b"\xba\x02\x02\x10\x09",
                SelectionReply::List {
                    title: String::new(),
                    description: String::new(),
                    row_id: String::new(),
                    single_select: false,
                },
            ),
        ] {
            let SyncEvent::NewMessage(m) = event(b"fixture", &node(), bytes) else {
                panic!()
            };
            assert_eq!(
                m.content,
                MessageContent::Selection {
                    reply: want,
                    quoted: None
                }
            );
        }
        let raw = b"\xda\x02\x0d\x0a\x01b\x12\x01B\x1a\x03\x0a\x01Q\x20\x01";
        let SyncEvent::NewMessage(m) = event(b"fixture", &group_node(), raw) else {
            panic!()
        };
        let json = serde_json::to_vec(&m.content).unwrap();
        assert_eq!(
            serde_json::from_slice::<MessageContent>(&json).unwrap(),
            m.content
        );
        let MessageContent::Selection {
            reply,
            quoted: Some(q),
        } = m.content
        else {
            panic!()
        };
        assert_eq!(q.key.id.as_str(), "Q");
        assert_eq!(q.key.chat, m.key.chat);
        assert_eq!(format!("{reply:?}"), "SelectionReply([redacted])");
        assert_eq!(
            reply,
            SelectionReply::Button {
                id: "b".into(),
                text: "B".into()
            }
        );
    }

    #[test]
    fn selection_refuses_unknown_buttons_mixed_malformed_and_expired() {
        for raw in [
            &b"\xda\x02\x00"[..],
            b"\xda\x02\x02\x20\x02",
            b"\xea\x01\x00\xba\x02\x00",
            b"\xba\x02\x00\xba\x02\x00",
            b"\xea\x01\x00\x0a\x01a",
            b"\xea\x01\x05\x1a\x03\xc8\x01\x01",
            b"\xba\x02\x02\x1a\x01",
        ] {
            assert!(matches!(
                event(b"fixture", &node(), raw),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
    }

    #[test]
    fn selection_list_limits_count_supplementary_characters_twice() {
        for (title, desc, row, ok) in [
            (128, 512, 100, true),
            (129, 0, 0, false),
            (0, 513, 0, false),
            (0, 0, 101, false),
        ] {
            let bytes = Envelope {
                list: Some(List {
                    title: "🌍".repeat(title),
                    description: "🌍".repeat(desc),
                    row: Some(Row {
                        id: "🌍".repeat(row),
                    }),
                    kind: 1,
                    context: None,
                }),
                ..Default::default()
            }
            .encode_to_vec();
            let result = event(b"fixture", &node(), &bytes);
            if ok {
                let SyncEvent::NewMessage(m) = result else {
                    panic!()
                };
                assert!(
                    matches!(m.content,MessageContent::Selection{reply:SelectionReply::List{single_select:true,row_id,..},..} if row_id=="🌍".repeat(100))
                );
            } else {
                assert!(matches!(result, SyncEvent::UnsupportedMessage(_)));
            }
        }
    }
}
