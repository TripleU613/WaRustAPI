//! Android 2.26.43.72 reply readers. See docs/protocol/selection-replies.md.
use super::{Direction, MessageContent, Node, SharedContext};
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
    // DiW.interactiveResponseMessage. BOa.dynamicMethod 006e.
    #[prost(message, optional, tag = "48")]
    interactive: Option<Interactive>,
}

#[derive(Message)]
struct Interactive {
    #[prost(message, optional, tag = "1")]
    body: Option<Body>,
    // BOa.A00 checks oneof case 2 and casts to BOI.
    #[prost(message, optional, tag = "2")]
    flow: Option<Flow>,
    #[prost(message, optional, tag = "15")]
    context: Option<SharedContext>,
}

// BO6.dynamicMethod and BtJ.forNumber.
#[derive(Message)]
struct Body {
    #[prost(string, tag = "1")]
    text: String,
    #[prost(int32, tag = "2")]
    format: i32,
}

// BOI.dynamicMethod 0056. The version is int32.
#[derive(Message)]
struct Flow {
    #[prost(string, tag = "1")]
    name: String,
    #[prost(string, tag = "2")]
    params_json: String,
    #[prost(int32, tag = "3")]
    version: i32,
}

impl Interactive {
    fn selection(self, direction: Direction) -> Option<(SelectionReply, Option<SharedContext>)> {
        let f = self.flow?;
        let b = self.body?;
        // Cf2.CR7 0158..017c, 08Y.A0I 4f7c..4f9a. The outer 64 KiB
        // admission limit is stricter than property 0x7e6f's bundled value.
        if f.params_json.encode_utf16().count() > 0x40000 {
            return None;
        }
        // Cf2.CR7 01a8..0254, 02fa..0302. The call permission exception
        // requires 09O.BU8(false) = local device ID > 0. We are primary,
        // even when processing a synchronized copy from a different device.
        if f.version > 3 || (direction == Direction::Incoming && f.version < 3) {
            return None;
        }
        // Cf2.CR7 0298..02b4 counts Java UTF-16 units.
        if b.text.is_empty() || b.text.encode_utf16().count() > 1024 {
            return None;
        }
        Some((
            SelectionReply::NativeFlow {
                name: f.name,
                params_json: f.params_json,
                version: f.version,
                text: b.text,
                extensions_1: b.format == 1,
            },
            self.context,
        ))
    }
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
    direction: Direction,
) -> Option<(MessageContent, Option<u32>)> {
    if fields.iter().filter(|&&n| n != 35).count() != 1 {
        return None;
    }
    let e = Envelope::decode(payload).ok()?;
    let (reply, context) = if let Some(i) = e.interactive {
        i.selection(direction)?
    } else if let Some(t) = e.template {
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
    fn native_flow_literal_keeps_opaque_parameters_and_quote() {
        let raw=b"\x82\x03\x19\x0a\x05\x0a\x01X\x10\x01\x12\x0b\x0a\x01F\x12\x04oops\x18\x03\x7a\x03\x0a\x01Q";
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
            SelectionReply::NativeFlow {
                name: "F".into(),
                params_json: "oops".into(),
                version: 3,
                text: "X".into(),
                extensions_1: true
            }
        );
    }

    #[test]
    fn native_flow_direction_limits_defaults_and_fallbacks() {
        let make = |version| Interactive {
            body: Some(Body {
                text: "🌍".repeat(512),
                format: 99,
            }),
            flow: Some(Flow {
                version,
                ..Default::default()
            }),
            context: None,
        };
        for version in [-1, 0, 1, 2, 3, 4] {
            for direction in [Direction::Incoming, Direction::Outgoing] {
                let expected = version == 3 || (version < 3 && direction == Direction::Outgoing);
                let result = make(version).selection(direction);
                assert_eq!(result.is_some(), expected);
                if let Some((reply, _)) = result {
                    assert!(matches!(
                        reply,
                        SelectionReply::NativeFlow {
                            extensions_1: false,
                            ..
                        }
                    ));
                }
            }
        }
        let mut max = make(3);
        max.flow.as_mut().unwrap().params_json = "a".repeat(0x40000);
        assert!(max.selection(Direction::Incoming).is_some());
        let mut permission = make(3);
        permission.flow.as_mut().unwrap().name = "call_permission_request".into();
        assert!(
            matches!(permission.selection(Direction::Incoming),Some((SelectionReply::NativeFlow{name,..},None)) if name=="call_permission_request")
        );
        for case in 0..5 {
            let mut i = make(3);
            match case {
                0 => i.body = None,
                1 => i.flow = None,
                2 => i.body.as_mut().unwrap().text.clear(),
                3 => i.body.as_mut().unwrap().text.push('x'),
                _ => i.flow.as_mut().unwrap().params_json = "a".repeat(0x40001),
            }
            assert!(i.selection(Direction::Incoming).is_none());
        }
        for raw in [
            &b"\x82\x03\x00"[..],
            b"\x82\x03\x00\xea\x01\x00",
            b"\x82\x03\x00\x82\x03\x00",
            b"\x82\x03\x09\x0a\x03\x0a\x01X\x12\x02\x18\x02",
            b"\x82\x03\x0e\x0a\x03\x0a\x01X\x12\x02\x18\x03\x7a\x03\xc8\x01\x01",
        ] {
            assert!(matches!(
                event(b"fixture", &node(), raw),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
    }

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
