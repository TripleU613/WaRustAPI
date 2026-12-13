//! APK 2.26.43.72 Cf1.CR7. See docs/protocol/list-menus.md.
use super::{MessageContent, Node, SharedContext};
use crate::model::{
    jid::Jid,
    menu::{ListMenu, MenuKind, MenuRow, MenuSection, ProductCatalog, ProductSection},
};
use prost::Message;

// DiW.listMessage and BOY.dynamicMethod.
#[derive(Message)]
struct Envelope {
    #[prost(message, optional, tag = "36")]
    menu: Option<Menu>,
}
#[derive(Message)]
struct Menu {
    #[prost(string, tag = "1")]
    title: String,
    #[prost(string, tag = "2")]
    description: String,
    #[prost(string, tag = "3")]
    button: String,
    #[prost(int32, tag = "4")]
    kind: i32,
    #[prost(message, repeated, tag = "5")]
    sections: Vec<Section>,
    #[prost(message, optional, tag = "6")]
    catalog: Option<Catalog>,
    #[prost(string, tag = "7")]
    footer: String,
    #[prost(message, optional, tag = "8")]
    context: Option<SharedContext>,
}
// BO9 and BOK descriptors.
#[derive(Message)]
struct Section {
    #[prost(string, tag = "1")]
    title: String,
    #[prost(message, repeated, tag = "2")]
    rows: Vec<Row>,
}
#[derive(Message)]
struct Row {
    #[prost(string, tag = "1")]
    title: String,
    #[prost(string, tag = "2")]
    description: String,
    #[prost(string, tag = "3")]
    id: String,
}
// BOJ, BO8, BNv and BO7 descriptors.
#[derive(Message)]
struct Catalog {
    #[prost(message, repeated, tag = "1")]
    sections: Vec<Products>,
    #[prost(message, optional, tag = "2")]
    header: Option<Header>,
    #[prost(string, tag = "3")]
    owner: String,
}
#[derive(Message)]
struct Products {
    #[prost(string, tag = "1")]
    title: String,
    #[prost(message, repeated, tag = "2")]
    items: Vec<Item>,
}
#[derive(Message)]
struct Item {
    #[prost(string, tag = "1")]
    id: String,
}
#[derive(Message)]
struct Header {
    #[prost(string, tag = "1")]
    id: String,
    #[prost(bytes = "bytes", tag = "2")]
    thumbnail: bytes::Bytes,
}

impl Catalog {
    fn project(self) -> Option<ProductCatalog> {
        // Cf1.CR7 0362..038e discards the catalog on an invalid owner.
        let owner = Jid::parse(&self.owner).ok()?;
        if !owner.is_user_like() || owner.is_ad() {
            return None;
        }
        let header = self.header.unwrap_or_default();
        Some(ProductCatalog {
            owner: self.owner,
            header_id: header.id,
            thumbnail: header.thumbnail.try_into().ok(),
            sections: self
                .sections
                .into_iter()
                .map(|s| ProductSection {
                    title: s.title,
                    ids: s.items.into_iter().map(|i| i.id).collect(),
                })
                .collect(),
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
    let m = Envelope::decode(payload).ok()?.menu?;
    if m.description.is_empty() {
        return None;
    }
    // BtQ.forNumber and Cf1.CR7 0074..0112, 01e0..0312.
    let kind = match m.kind {
        1 => {
            if m.button.is_empty()
                || m.sections.is_empty()
                || m.sections.iter().enumerate().any(|(i, s)| {
                    (i > 0 && s.title.is_empty())
                        || s.rows.is_empty()
                        || s.rows.iter().any(|r| r.title.is_empty())
                })
            {
                return None;
            }
            MenuKind::SingleSelect
        }
        2 => {
            let sections = &m.catalog.as_ref()?.sections;
            if sections.is_empty()
                || sections
                    .iter()
                    .any(|s| s.items.is_empty() || s.items.iter().any(|p| p.id.is_empty()))
            {
                return None;
            }
            MenuKind::ProductList
        }
        _ => return None,
    };
    let (quoted, expiration) = m.context.unwrap_or_default().resolve(key, node, own)?;
    // EIi.A00 and 0HA.A0M: the bundled -1 means no extra list cap.
    let menu = ListMenu {
        kind,
        title: m.title,
        description: m.description,
        button: m.button,
        footer: m.footer,
        sections: m
            .sections
            .into_iter()
            .map(|s| MenuSection {
                title: s.title,
                rows: s
                    .rows
                    .into_iter()
                    .map(|r| MenuRow {
                        title: r.title,
                        description: r.description,
                        id: r.id,
                    })
                    .collect(),
            })
            .collect(),
        catalog: m.catalog.and_then(Catalog::project),
    };
    Some((
        MessageContent::ListMenu {
            menu: Box::new(menu),
            quoted,
        },
        expiration,
    ))
}

#[cfg(test)]
mod tests {
    use super::super::{
        SyncEvent, event,
        tests::{group_node, node},
    };
    use super::*;
    fn select() -> Menu {
        Menu {
            kind: 1,
            description: "D".into(),
            button: "B".into(),
            sections: vec![Section {
                title: String::new(),
                rows: vec![Row {
                    title: "R".into(),
                    ..Default::default()
                }],
            }],
            ..Default::default()
        }
    }
    fn product() -> Menu {
        Menu {
            kind: 2,
            description: "D".into(),
            catalog: Some(Catalog {
                owner: "12345@s.whatsapp.net".into(),
                header: Some(Header {
                    id: "A".into(),
                    thumbnail: bytes::Bytes::from_static(b"\xff\xd8\xff"),
                }),
                sections: vec![Products {
                    title: "S".into(),
                    items: vec![Item { id: "B".into() }, Item { id: "A".into() }],
                }],
            }),
            ..Default::default()
        }
    }
    fn project(m: Menu) -> SyncEvent {
        event(
            b"fixture",
            &group_node(),
            &Envelope { menu: Some(m) }.encode_to_vec(),
        )
    }
    #[test]
    fn list_preview_projects_typed_receive_fixtures_without_action_targets() {
        fn preview(menu: Menu) -> Menu {
            let original = Envelope { menu: Some(menu) }.encode_to_vec();
            let projected = crate::transport::quotes::saved_quote(&original);
            Envelope::decode(projected.as_slice())
                .unwrap()
                .menu
                .unwrap()
        }
        let mut menu = select();
        menu.sections[0].rows[0].id = "private".into();
        let display = preview(menu);
        assert_eq!(display.sections[0].rows[0].title, "R");
        assert!(display.sections[0].rows[0].id.is_empty());

        let summary = preview(product()).catalog.unwrap();
        assert_eq!(summary.sections[0].title, "S");
        assert!(summary.sections[0].items.is_empty());
        assert!(summary.header.is_none());
        assert!(summary.owner.is_empty());
    }
    #[test]
    fn list_menu_preserves_order_duplicate_ids_and_group_quote() {
        let mut m = select();
        m.context = Some(SharedContext {
            stanza: Some("Q".into()),
            ..Default::default()
        });
        m.sections.push(Section {
            title: "S".into(),
            rows: vec![Row {
                title: "R2".into(),
                ..Default::default()
            }],
        });
        let SyncEvent::NewMessage(msg) = project(m) else {
            panic!()
        };
        let json = serde_json::to_vec(&msg.content).unwrap();
        assert_eq!(
            serde_json::from_slice::<MessageContent>(&json).unwrap(),
            msg.content
        );
        let MessageContent::ListMenu {
            menu,
            quoted: Some(q),
        } = msg.content
        else {
            panic!()
        };
        assert_eq!(q.key.chat, msg.key.chat);
        assert_eq!(menu.sections.len(), 2);
        assert_eq!(menu.sections[0].rows[0].title, "R");
        assert_eq!(menu.sections[1].rows[0].title, "R2");
        assert_eq!(format!("{menu:?}"), "ListMenu([redacted])");
    }
    #[test]
    fn list_menu_product_header_and_owner_fail_independently() {
        for case in 0..3 {
            let mut m = product();
            let cat = m.catalog.as_mut().unwrap();
            if case == 1 {
                cat.header.as_mut().unwrap().thumbnail = bytes::Bytes::from_static(b"bad");
            }
            if case == 2 {
                cat.owner = "1@g.us".into();
            }
            let SyncEvent::NewMessage(msg) = project(m) else {
                panic!()
            };
            let MessageContent::ListMenu { menu, .. } = msg.content else {
                panic!()
            };
            assert_eq!(menu.kind, MenuKind::ProductList);
            if case == 2 {
                assert!(menu.catalog.is_none());
                continue;
            }
            let catalog = menu.catalog.unwrap();
            assert_eq!(catalog.sections[0].ids, ["B", "A"]);
            assert_eq!(catalog.header_id, "A");
            assert_eq!(catalog.thumbnail.is_some(), case == 0);
        }
    }
    #[test]
    fn list_menu_invalid_shapes_and_expiry_stay_opaque() {
        for case in 0..12 {
            let mut m = if case < 8 { select() } else { product() };
            match case {
                0 => m.kind = 3,
                1 => m.description.clear(),
                2 => m.button.clear(),
                3 => m.sections.clear(),
                4 => m.sections[0].rows.clear(),
                5 => m.sections[0].rows[0].title.clear(),
                6 => m.sections.extend(select().sections),
                7 => {
                    m.context = Some(SharedContext {
                        expiration: Some(1),
                        ..Default::default()
                    })
                }
                8 => m.catalog = None,
                9 => m.catalog.as_mut().unwrap().sections.clear(),
                10 => m.catalog.as_mut().unwrap().sections[0].items.clear(),
                _ => m.catalog.as_mut().unwrap().sections[0].items[0].id.clear(),
            }
            assert!(matches!(project(m), SyncEvent::UnsupportedMessage(_)));
        }
        for raw in [
            &b"\xa2\x02\x00"[..],
            b"\xa2\x02\x01\x12",
            b"\xa2\x02\x00\xa2\x02\x00",
            b"\xa2\x02\x00\x0a\x01X",
        ] {
            assert!(matches!(
                event(b"fixture", &node(), raw),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
    }
}
