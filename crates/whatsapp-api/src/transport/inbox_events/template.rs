//! Android 2.26.43.72 FPq.CR7 and F2S.A03. See docs/protocol/template-menus.md.
use super::{
    MessageContent, Node, SharedContext,
    buttons::{self, Document, Header, Image, Video},
    location::Pin,
};
use crate::model::{
    jid::Jid,
    menu::{TemplateAction, TemplateButton, TemplateMenu, WebviewPresentation},
};
use prost::Message;

// DiW.templateMessage and DiS.dynamicMethod 0088.
#[derive(Message)]
struct Envelope {
    #[prost(message, optional, tag = "25")]
    template: Option<Template>,
}
#[derive(Message)]
struct Template {
    #[prost(oneof = "Format", tags = "1,2,5")]
    format: Option<Format>,
    #[prost(message, optional, tag = "3")]
    context: Option<SharedContext>,
    #[prost(message, optional, tag = "4")]
    hydrated: Option<Hydrated>,
}
#[derive(prost::Oneof)]
enum Format {
    #[prost(bytes, tag = "1")]
    Structured(Vec<u8>),
    #[prost(message, tag = "2")]
    Hydrated(Box<Hydrated>),
    #[prost(bytes, tag = "5")]
    Interactive(Vec<u8>),
}
// DgY.dynamicMethod 00bc. Document and text cases differ from BOX.
#[derive(Message)]
struct Hydrated {
    #[prost(oneof = "Title", tags = "1,2,3,4,5")]
    title: Option<Title>,
    #[prost(string, tag = "6")]
    text: String,
    #[prost(string, optional, tag = "7")]
    footer: Option<String>,
    #[prost(message, repeated, tag = "8")]
    buttons: Vec<Button>,
    #[prost(string, tag = "9")]
    template_id: String,
    #[prost(bool, tag = "10")]
    mask_linked_devices: bool,
}
#[derive(prost::Oneof)]
enum Title {
    #[prost(message, tag = "1")]
    Document(Document),
    #[prost(string, tag = "2")]
    Text(String),
    #[prost(message, tag = "3")]
    Image(Image),
    #[prost(message, tag = "4")]
    Video(Video),
    #[prost(message, tag = "5")]
    Location(Pin),
}
impl Title {
    fn header(self) -> Header {
        match self {
            Self::Document(d) => Header::Document(d),
            Self::Text(t) => Header::Text(t),
            Self::Image(i) => Header::Image(i),
            Self::Video(v) => Header::Video(v),
            Self::Location(p) => Header::Location(p),
        }
    }
}
// DiG.dynamicMethod 0070. F2S uses position rather than field 4.
#[derive(Message)]
struct Button {
    #[prost(oneof = "Choice", tags = "1,2,3")]
    choice: Option<Choice>,
}
#[derive(prost::Oneof)]
enum Choice {
    #[prost(message, tag = "1")]
    Reply(Pair),
    #[prost(message, tag = "2")]
    Link(Link),
    #[prost(message, tag = "3")]
    Phone(Pair),
}
// Dau and Dat have identical layouts with different meanings for field 2.
#[derive(Message)]
struct Pair {
    #[prost(string, tag = "1")]
    text: String,
    #[prost(string, tag = "2")]
    value: String,
}
// DfO.dynamicMethod 005e.
#[derive(Message)]
struct Link {
    #[prost(string, tag = "1")]
    text: String,
    #[prost(string, tag = "2")]
    url: String,
    #[prost(string, tag = "3")]
    consented_url: String,
    #[prost(int32, optional, tag = "4")]
    presentation: Option<i32>,
    #[prost(bool, optional, tag = "5")]
    interaction: Option<bool>,
}
impl Button {
    fn project(self, position: usize) -> Option<TemplateButton> {
        let (mut text, action) = match self.choice? {
            Choice::Reply(p) => (p.text, TemplateAction::Reply(p.value)),
            Choice::Phone(p) => (p.text, TemplateAction::Phone(p.value)),
            Choice::Link(l) => (
                l.text,
                TemplateAction::Link {
                    url: l.url,
                    consented_url: l.consented_url,
                    // 2A9.forNumber and F2S.A03 00c8..011c.
                    presentation: l.presentation.map(|v| match v {
                        2 => WebviewPresentation::Tall,
                        3 => WebviewPresentation::Compact,
                        _ => WebviewPresentation::Full,
                    }),
                    interaction: l.interaction,
                },
            ),
        };
        // F2S.A03 0046..005e, StringUtils.A0G -> A0F.
        if text.is_empty() {
            return None;
        }
        if let Some((end, _)) = text.char_indices().nth(50) {
            text.truncate(end);
            text.push('…');
        }
        Some(TemplateButton {
            position: position.try_into().ok()?,
            text,
            action,
        })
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
    let t = Envelope::decode(payload).ok()?.template?;
    // FPq.CR7 0094..00a8 and 0120..012a. Never synthesize a missing format.
    let h = match (t.hydrated, t.format) {
        (Some(h), _) => h,
        (None, Some(Format::Hydrated(h))) => *h,
        _ => return None,
    };
    let (header, nested) = buttons::project_header(h.title.map(Title::header))?;
    let (quoted, expiration) = buttons::contexts(key, node, own, t.context, nested)?;
    let menu = Box::new(TemplateMenu {
        header,
        text: h.text,
        footer: h.footer,
        template_id: h.template_id,
        mask_linked_devices: h.mask_linked_devices,
        buttons: h
            .buttons
            .into_iter()
            .enumerate()
            .filter_map(|(i, b)| b.project(i))
            .collect(),
    });
    Some((MessageContent::TemplateMenu { menu, quoted }, expiration))
}

#[cfg(test)]
mod tests {
    use super::super::{
        SyncEvent, event,
        tests::{group_node, node},
    };
    use super::*;
    use crate::model::menu::ButtonHeader;
    #[test]
    fn template_menu_prefers_hydrated_and_keeps_absent_footer_distinct() {
        for (raw, text, footer) in [
            (&b"\xca\x01\x05\x12\x03\x32\x01A"[..], "A", None),
            (
                b"\xca\x01\x0c\x12\x03\x32\x01A\x22\x05\x32\x01B\x3a\x00",
                "B",
                Some(""),
            ),
        ] {
            let SyncEvent::NewMessage(m) = event(b"fixture", &node(), raw) else {
                panic!()
            };
            let MessageContent::TemplateMenu { menu, .. } = m.content else {
                panic!()
            };
            assert_eq!(menu.text, text);
            assert_eq!(menu.footer.as_deref(), footer);
            assert!(menu.buttons.is_empty());
        }
    }
    #[test]
    fn template_menu_preserves_positions_labels_and_inert_actions() {
        let buttons = vec![
            Button::default(),
            Button {
                choice: Some(Choice::Reply(Pair {
                    text: "🌍".repeat(51),
                    value: "yes".into(),
                })),
            },
            Button {
                choice: Some(Choice::Phone(Pair::default())),
            },
            Button {
                choice: Some(Choice::Link(Link {
                    text: "X".repeat(50),
                    url: "url".into(),
                    consented_url: "alternate".into(),
                    presentation: Some(3),
                    interaction: Some(false),
                })),
            },
            Button {
                choice: Some(Choice::Phone(Pair {
                    text: "Call".into(),
                    value: "phone".into(),
                })),
            },
        ];
        let raw = Envelope {
            template: Some(Template {
                hydrated: Some(Hydrated {
                    buttons,
                    title: Some(Title::Text("Heading".into())),
                    template_id: "inner".into(),
                    mask_linked_devices: true,
                    ..Default::default()
                }),
                context: Some(SharedContext {
                    stanza: Some("parent".into()),
                    ..Default::default()
                }),
                ..Default::default()
            }),
        }
        .encode_to_vec();
        let SyncEvent::NewMessage(m) = event(b"fixture", &group_node(), &raw) else {
            panic!()
        };
        let json = serde_json::to_vec(&m.content).unwrap();
        assert_eq!(
            serde_json::from_slice::<MessageContent>(&json).unwrap(),
            m.content
        );
        let MessageContent::TemplateMenu {
            menu,
            quoted: Some(q),
        } = m.content
        else {
            panic!()
        };
        assert_eq!(q.key.chat, m.key.chat);
        assert_eq!(menu.template_id, "inner");
        assert!(menu.mask_linked_devices);
        assert!(matches!(&menu.header,ButtonHeader::Text(s) if s=="Heading"));
        assert_eq!(
            menu.buttons.iter().map(|b| b.position).collect::<Vec<_>>(),
            [1, 3, 4]
        );
        assert_eq!(menu.buttons[0].text, format!("{}…", "🌍".repeat(50)));
        assert_eq!(menu.buttons[1].text, "X".repeat(50));
        assert!(
            matches!(&menu.buttons[1].action,TemplateAction::Link{url,consented_url,presentation:Some(WebviewPresentation::Compact),interaction:Some(false)} if url=="url"&&consented_url=="alternate")
        );
        assert!(matches!(&menu.buttons[2].action,TemplateAction::Phone(n) if n=="phone"));
        assert_eq!(format!("{menu:?}"), "TemplateMenu([redacted])");
    }
    #[test]
    fn template_menu_webview_presence_and_wire_index() {
        for (v, want) in [
            (None, None),
            (Some(1), Some(WebviewPresentation::Full)),
            (Some(2), Some(WebviewPresentation::Tall)),
            (Some(3), Some(WebviewPresentation::Compact)),
            (Some(77), Some(WebviewPresentation::Full)),
        ] {
            let b = Button {
                choice: Some(Choice::Link(Link {
                    text: "Go".into(),
                    presentation: v,
                    ..Default::default()
                })),
            }
            .project(0)
            .unwrap();
            assert!(
                matches!(b.action,TemplateAction::Link{presentation,interaction:None,..} if presentation==want)
            );
        }
        let raw = b"\xca\x01\x0b\x22\x09\x42\x07\x0a\x03\x0a\x01Y\x20\x09";
        let SyncEvent::NewMessage(m) = event(b"fixture", &node(), raw) else {
            panic!()
        };
        let MessageContent::TemplateMenu { menu, .. } = m.content else {
            panic!()
        };
        assert_eq!(menu.buttons[0].position, 0);
    }
    #[test]
    fn template_menu_refuses_expired_mixed_unsupported_and_view_once() {
        for raw in [
            &b"\xca\x01\x00"[..],
            b"\xca\x01\x02\x0a\x00",
            b"\xca\x01\x02\x2a\x00",
            b"\xca\x01\x02\x22\x00\x0a\x01X",
            b"\xca\x01\x02\x22\x00\xca\x01\x00",
            b"\xca\x01\x01\x22",
            b"\xca\x01\x07\x1a\x03\xc8\x01\x01\x22\x00",
            b"\xca\x01\x07\x22\x05\x1a\x03\xc8\x01\x01",
            b"\xca\x01\x07\x22\x05\x22\x03\xa0\x01\x01",
        ] {
            assert!(matches!(
                event(b"fixture", &node(), raw),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
    }
}
