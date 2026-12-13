//! APK 2.26.43.72 Cf4.CR7. See docs/protocol/interactive-menus.md.
use super::{
    MessageContent, Node, SharedContext,
    buttons::{self, Document, Header, Image, Video},
    location::Pin,
};
use crate::model::{
    jid::Jid,
    menu::{FlowButton, InteractiveMenu},
};
use prost::Message;

// DiW.interactiveMessage and BOb.dynamicMethod 00c0.
#[derive(Message)]
struct Envelope {
    #[prost(message, optional, tag = "45")]
    interactive: Option<Interactive>,
}
#[derive(Message)]
struct Interactive {
    #[prost(message, optional, tag = "1")]
    header: Option<Heading>,
    #[prost(message, optional, tag = "2")]
    body: Option<Body>,
    #[prost(message, optional, tag = "3")]
    footer: Option<Footer>,
    #[prost(oneof = "Kind", tags = "4,5,6,7")]
    kind: Option<Kind>,
    #[prost(bytes, optional, tag = "8")]
    widget: Option<Vec<u8>>,
    #[prost(message, optional, tag = "15")]
    context: Option<SharedContext>,
}
#[derive(prost::Oneof)]
enum Kind {
    #[prost(bytes, tag = "4")]
    Shop(Vec<u8>),
    #[prost(bytes, tag = "5")]
    Collection(Vec<u8>),
    #[prost(message, tag = "6")]
    Native(Flow),
    #[prost(bytes, tag = "7")]
    Carousel(Vec<u8>),
}
// DiR 00ae uses the same media classes as BOX, with different tags.
#[derive(Message)]
struct Heading {
    #[prost(string, optional, tag = "1")]
    title: Option<String>,
    #[prost(string, optional, tag = "2")]
    subtitle: Option<String>,
    #[prost(oneof = "Media", tags = "3,4,6,7,8,9")]
    media: Option<Media>,
    #[prost(bool, optional, tag = "5")]
    attached: Option<bool>,
    #[prost(bytes, optional, tag = "10")]
    widget: Option<Vec<u8>>,
}
#[derive(prost::Oneof)]
enum Media {
    #[prost(message, tag = "3")]
    Document(Document),
    #[prost(message, tag = "4")]
    Image(Image),
    #[prost(bytes, tag = "6")]
    Thumbnail(Vec<u8>),
    #[prost(message, tag = "7")]
    Video(Video),
    #[prost(message, tag = "8")]
    Location(Pin),
    #[prost(bytes, tag = "9")]
    Other(Vec<u8>),
}
// BNu 003e and De0 0066.
#[derive(Message)]
struct Body {
    #[prost(string, optional, tag = "1")]
    text: Option<String>,
}
#[derive(Message)]
struct Footer {
    #[prost(string, optional, tag = "1")]
    text: Option<String>,
    #[prost(bytes, optional, tag = "2")]
    media: Option<Vec<u8>>,
    #[prost(bool, tag = "3")]
    attached: bool,
}
// BOG 0060 and BO5 0048. Preserve the original strings without dispatch.
#[derive(Message)]
struct Flow {
    #[prost(message, repeated, tag = "1")]
    buttons: Vec<Button>,
    #[prost(string, optional, tag = "2")]
    params: Option<String>,
    #[prost(int32, optional, tag = "3")]
    version: Option<i32>,
}
#[derive(Message)]
struct Button {
    #[prost(string, tag = "1")]
    name: String,
    #[prost(string, tag = "2")]
    params_json: String,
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
    let t = Envelope::decode(payload).ok()?.interactive?;
    let Kind::Native(flow) = t.kind? else {
        return None;
    };
    let h = t.header.unwrap_or_default();
    let f = t.footer.unwrap_or_default();
    if flow.buttons.is_empty()
        || t.widget.is_some()
        || h.widget.is_some()
        || f.media.is_some()
        || f.attached
    {
        return None;
    }
    let media = match h.media {
        None => None,
        Some(Media::Document(d)) => Some(Header::Document(d)),
        Some(Media::Image(i)) => Some(Header::Image(i)),
        Some(Media::Video(v)) => Some(Header::Video(v)),
        Some(Media::Location(p)) => Some(Header::Location(p)),
        _ => return None,
    };
    let (header, nested) = buttons::project_header(media)?;
    let (quoted, expiration) = buttons::contexts(key, node, own, t.context, nested)?;
    let menu = Box::new(InteractiveMenu {
        title: h.title,
        subtitle: h.subtitle,
        has_media_attachment: h.attached,
        header,
        text: t.body.and_then(|b| b.text),
        footer: f.text,
        params_json: flow.params,
        version: flow.version,
        buttons: flow
            .buttons
            .into_iter()
            .map(|Button { name, params_json }| FlowButton { name, params_json })
            .collect(),
    });
    Some((MessageContent::InteractiveMenu { menu, quoted }, expiration))
}

#[cfg(test)]
mod tests {
    use super::super::{
        SyncEvent, event,
        tests::{group_node, node},
    };
    use super::*;
    fn frame(extra: &[u8]) -> Vec<u8> {
        let mut body = extra.to_vec();
        body.extend_from_slice(
            b"\x32\x18\x0a\x06\x0a\x01X\x12\x01A\x0a\x06\x0a\x01X\x12\x01B\x12\x04data\x18\x00",
        );
        let mut raw = vec![0xea, 2, body.len() as u8];
        raw.extend(body);
        raw
    }
    #[test]
    fn interactive_menu_keeps_metadata_and_duplicate_names_private() {
        let raw =
            frame(b"\x0a\x0a\x0a\x01T\x12\x01S\x22\x00\x28\x01\x12\x03\x0a\x01Q\x1a\x02\x0a\x00");
        for n in [node(), group_node()] {
            let SyncEvent::NewMessage(m) = event(b"fixture", &n, &raw) else {
                panic!()
            };
            let MessageContent::InteractiveMenu { menu, .. } = m.content else {
                panic!()
            };
            assert_eq!(menu.title.as_deref(), Some("T"));
            assert_eq!(menu.subtitle.as_deref(), Some("S"));
            assert_eq!(menu.has_media_attachment, Some(true));
            assert_eq!(menu.header, crate::model::menu::ButtonHeader::Image);
            assert_eq!(menu.text.as_deref(), Some("Q"));
            assert_eq!(menu.footer.as_deref(), Some(""));
            assert_eq!(menu.version, Some(0));
            assert_eq!(menu.params_json.as_deref(), Some("data"));
            assert_eq!(
                menu.buttons
                    .iter()
                    .map(|b| (b.name.as_str(), b.params_json.as_str()))
                    .collect::<Vec<_>>(),
                [("X", "A"), ("X", "B")]
            );
            assert_eq!(format!("{menu:?}"), "InteractiveMenu([redacted])");
            assert_eq!(format!("{:?}", menu.buttons[0]), "FlowButton([redacted])");
        }
    }
    #[test]
    fn interactive_menu_rejects_expired_private_and_unsupported_shapes() {
        for raw in [
            frame(b"\x7a\x03\xc8\x01\x01"),
            frame(b"\x0a\x05\x22\x03\xc8\x01\x01"),
            frame(b"\x0a\x05\x3a\x03\xa0\x01\x01"),
            frame(b"\x42\x00"),
            frame(b"\x1a\x02\x12\x00"),
            [frame(b""), vec![10, 1, 65]].concat(),
            b"\xea\x02\x02\x32\x00".to_vec(),
            b"\xea\x02\x02\x3a\x00".to_vec(),
        ] {
            assert!(matches!(
                event(b"fixture", &node(), &raw),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
    }
}
