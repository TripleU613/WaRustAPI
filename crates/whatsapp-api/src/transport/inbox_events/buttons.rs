//! Android 2.26.43.72 Cf3.CR7, ordinary DiW.buttonsMessage path.
use super::{MessageContent, Node, SharedContext, location::Pin};
use crate::model::{
    jid::Jid,
    menu::{ButtonHeader, ButtonMenu, MenuButton},
};
use prost::Message;

// DiW root 42 and BOX.dynamicMethod 00ba.
#[derive(Message)]
struct Envelope {
    #[prost(message, optional, tag = "42")]
    menu: Option<Menu>,
}
#[derive(Message)]
struct Menu {
    #[prost(oneof = "Header", tags = "1,2,3,4,5")]
    header: Option<Header>,
    #[prost(string, tag = "6")]
    text: String,
    #[prost(string, tag = "7")]
    footer: String,
    #[prost(message, optional, tag = "8")]
    context: Option<SharedContext>,
    #[prost(message, repeated, tag = "9")]
    buttons: Vec<Button>,
    #[prost(int32, tag = "10")]
    kind: i32,
}
#[derive(prost::Oneof)]
pub(super) enum Header {
    #[prost(string, tag = "1")]
    Text(String),
    #[prost(message, tag = "2")]
    Document(Document),
    #[prost(message, tag = "3")]
    Image(Image),
    #[prost(message, tag = "4")]
    Video(Video),
    #[prost(message, tag = "5")]
    Location(Pin),
}
// Di0, DiL, DiM: read context and privacy flags only. No media key projection.
#[derive(Message)]
pub(super) struct Document {
    #[prost(message, optional, tag = "17")]
    context: Option<SharedContext>,
}
#[derive(Message)]
pub(super) struct Image {
    #[prost(message, optional, tag = "17")]
    context: Option<SharedContext>,
    #[prost(bool, tag = "25")]
    view_once: bool,
}
#[derive(Message)]
pub(super) struct Video {
    #[prost(message, optional, tag = "17")]
    context: Option<SharedContext>,
    #[prost(bool, tag = "20")]
    view_once: bool,
}
// BOO, BNt and BO4 descriptors.
#[derive(Message)]
struct Button {
    #[prost(string, tag = "1")]
    id: String,
    #[prost(message, optional, tag = "2")]
    label: Option<Label>,
    #[prost(int32, tag = "3")]
    kind: i32,
    #[prost(message, optional, tag = "4")]
    flow: Option<Flow>,
}
#[derive(Message)]
struct Label {
    #[prost(string, tag = "1")]
    text: String,
}
#[derive(Message)]
struct Flow {
    #[prost(string, tag = "1")]
    name: String,
    #[prost(string, tag = "2")]
    params_json: String,
}
impl Button {
    fn project(self) -> Option<MenuButton> {
        // Cf3.CR7 0372..0424 and BtO.forNumber.
        if self.id.encode_utf16().count() > 256 {
            return None;
        }
        let id = self.id;
        let text = self.label.unwrap_or_default().text;
        match self.kind {
            1 if !id.is_empty() && !text.is_empty() => Some(MenuButton::Response { id, text }),
            2 => {
                let f = self.flow?;
                if f.name.is_empty() {
                    return None;
                }
                Some(MenuButton::NativeFlow {
                    id,
                    text,
                    name: f.name,
                    params_json: f.params_json,
                })
            }
            _ => None,
        }
    }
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
    let m = Envelope::decode(payload).ok()?.menu?;
    // Cf3.CR7 0322..0352 and 0426..0430. Leave forwarded exceptions opaque.
    if m.text.is_empty()
        || m.buttons.is_empty()
        || m.buttons.iter().filter(|b| b.kind == 2).count() > 2
    {
        return None;
    }
    let buttons = m
        .buttons
        .into_iter()
        .map(Button::project)
        .collect::<Option<Vec<_>>>()?;
    // EC4.forNumber, Cf3.CR7 09c2..0b8c.
    if !matches!(
        (m.kind, &m.header),
        (1, None)
            | (2, Some(Header::Text(_)))
            | (3, Some(Header::Document(_)))
            | (4, Some(Header::Image(_)))
            | (5, Some(Header::Video(_)))
            | (6, Some(Header::Location(_)))
    ) {
        return None;
    }
    let (header, nested) = project_header(m.header)?;
    let (quoted, expiry) = contexts(key, node, own, m.context, nested)?;
    let menu = Box::new(ButtonMenu {
        header,
        text: m.text,
        footer: m.footer,
        buttons,
    });
    Some((MessageContent::ButtonMenu { menu, quoted }, expiry))
}

pub(super) fn project_header(
    header: Option<Header>,
) -> Option<(ButtonHeader, Option<SharedContext>)> {
    Some(match header {
        None => (ButtonHeader::Empty, None),
        Some(Header::Text(s)) => (ButtonHeader::Text(s), None),
        Some(Header::Document(d)) => (ButtonHeader::Document, d.context),
        Some(Header::Image(i)) if !i.view_once => (ButtonHeader::Image, i.context),
        Some(Header::Video(v)) if !v.view_once => (ButtonHeader::Video, v.context),
        Some(Header::Location(p)) => {
            let (pin, ctx) = p.project()?;
            (ButtonHeader::Location(Box::new(pin)), ctx)
        }
        _ => return None,
    })
}

pub(super) fn contexts(
    key: &[u8],
    node: &Node,
    own: &[Jid],
    outer: Option<SharedContext>,
    inner: Option<SharedContext>,
) -> Option<(Option<crate::model::message::MessageRef>, Option<u32>)> {
    let (outer, expiry) = outer.unwrap_or_default().resolve(key, node, own)?;
    let (inner, inner_expiry) = inner.unwrap_or_default().resolve(key, node, own)?;
    // Local rule: inconsistent quotes remain opaque and the earliest expiry wins.
    if outer.is_some() && inner.is_some() && outer != inner {
        return None;
    }
    Some((
        outer.or(inner),
        expiry.into_iter().chain(inner_expiry).min(),
    ))
}
#[cfg(test)]
mod tests {
    use super::super::{
        SyncEvent, event,
        tests::{group_node, node},
    };
    use super::*;
    fn menu() -> Menu {
        Menu {
            kind: 1,
            text: "Choose".into(),
            buttons: vec![Button {
                id: "yes".into(),
                kind: 1,
                label: Some(Label { text: "Yes".into() }),
                ..Default::default()
            }],
            ..Default::default()
        }
    }
    fn project(menu: Menu) -> SyncEvent {
        event(
            b"fixture",
            &group_node(),
            &Envelope { menu: Some(menu) }.encode_to_vec(),
        )
    }
    #[test]
    fn button_menu_preserves_response_flow_order_and_quote() {
        let mut m = menu();
        m.kind = 2;
        m.header = Some(Header::Text("Title".into()));
        m.context = Some(SharedContext {
            stanza: Some("Q".into()),
            ..Default::default()
        });
        m.buttons[0].id = "🌍".repeat(128);
        m.buttons.push(Button {
            kind: 2,
            flow: Some(Flow {
                name: "flow".into(),
                params_json: "opaque".into(),
            }),
            ..Default::default()
        });
        let SyncEvent::NewMessage(msg) = project(m) else {
            panic!()
        };
        let json = serde_json::to_vec(&msg.content).unwrap();
        assert_eq!(
            serde_json::from_slice::<MessageContent>(&json).unwrap(),
            msg.content
        );
        let MessageContent::ButtonMenu {
            menu,
            quoted: Some(q),
        } = msg.content
        else {
            panic!()
        };
        assert_eq!(q.key.chat, msg.key.chat);
        assert_eq!(format!("{menu:?}"), "ButtonMenu([redacted])");
        assert!(matches!(&menu.header,ButtonHeader::Text(s) if s=="Title"));
        assert!(matches!(&menu.buttons[0],MenuButton::Response{id,..} if *id=="🌍".repeat(128)));
        assert!(
            matches!(&menu.buttons[1],MenuButton::NativeFlow{params_json,..} if params_json=="opaque")
        );
    }
    #[test]
    fn button_menu_headers_and_nested_privacy() {
        for (kind, h) in [
            (3, Header::Document(Document::default())),
            (4, Header::Image(Image::default())),
            (5, Header::Video(Video::default())),
            (6, Header::Location(Pin::default())),
        ] {
            assert!(matches!(
                project(Menu {
                    kind,
                    header: Some(h),
                    ..menu()
                }),
                SyncEvent::NewMessage(_)
            ));
        }
        let ctx = || {
            Some(SharedContext {
                expiration: Some(1),
                ..Default::default()
            })
        };
        for (kind, h) in [
            (3, Header::Document(Document { context: ctx() })),
            (
                4,
                Header::Image(Image {
                    view_once: true,
                    context: None,
                }),
            ),
            (
                5,
                Header::Video(Video {
                    view_once: true,
                    context: None,
                }),
            ),
            (
                4,
                Header::Image(Image {
                    view_once: false,
                    context: ctx(),
                }),
            ),
        ] {
            assert!(matches!(
                project(Menu {
                    kind,
                    header: Some(h),
                    ..menu()
                }),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
    }
    #[test]
    fn button_menu_rejects_conflicting_quotes_and_uses_earlier_expiry() {
        for conflict in [true, false] {
            let outer = SharedContext {
                stanza: Some("A".into()),
                expiration: Some(u32::MAX),
                ..Default::default()
            };
            let inner = SharedContext {
                stanza: Some(if conflict { "B" } else { "A" }.into()),
                expiration: (!conflict).then_some(1),
                ..Default::default()
            };
            let m = Menu {
                kind: 3,
                header: Some(Header::Document(Document {
                    context: Some(inner),
                })),
                context: Some(outer),
                ..menu()
            };
            assert!(matches!(project(m), SyncEvent::UnsupportedMessage(_)));
        }
    }

    #[test]
    fn button_menu_rejects_invalid_shapes() {
        for case in 0..10 {
            let mut m = menu();
            match case {
                0 => m.kind = 2,
                1 => m.text.clear(),
                2 => m.buttons.clear(),
                3 => m.buttons[0].kind = 3,
                4 => m.buttons[0].id.clear(),
                5 => m.buttons[0].label = None,
                6 => m.buttons[0].id = "🌍".repeat(129),
                7 => m.buttons[0].kind = 2,
                8 => {
                    m.buttons = (0..3)
                        .map(|_| Button {
                            kind: 2,
                            flow: Some(Flow {
                                name: "x".into(),
                                ..Default::default()
                            }),
                            ..Default::default()
                        })
                        .collect()
                }
                _ => m.kind = 0,
            }
            assert!(matches!(project(m), SyncEvent::UnsupportedMessage(_)));
        }
        for raw in [
            &b"\xd2\x02\x00\xd2\x02\x00"[..],
            b"\xd2\x02\x00\x0a\x01X",
            b"\xd2\x02\x01\x32",
        ] {
            assert!(matches!(
                event(b"fixture", &node(), raw),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
    }
}
