//! APK 2.26.43.72 Cf4.CR7. See docs/protocol/interactive-menus.md.
use super::{
    MessageContent, Node, SharedContext,
    buttons::{self, Document, Header, Image, Video},
    location::Pin,
};
use crate::model::{
    jid::Jid,
    menu::{Carousel, Catalog, CatalogImage, FlowButton, InteractiveMenu, ProductCard},
    message::MessageRef,
};
use prost::Message;

// DiW.interactiveMessage and BOb.dynamicMethod 00c0.
#[derive(Message)]
struct Envelope {
    #[prost(message, optional, tag = "30")]
    product: Option<Product>,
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
    #[prost(message, tag = "7")]
    Carousel(Deck),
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
    #[prost(message, tag = "9")]
    Product(Box<Product>),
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

// APK 2.26.43.72 BOE.dynamicMethod 0052. Decode each BOb separately
// to bound nesting to one level even for malicious carousel chains.
#[derive(Message)]
struct Deck {
    #[prost(bytes = "vec", repeated, tag = "1")]
    cards: Vec<Vec<u8>>,
    #[prost(int32, optional, tag = "2")]
    version: Option<i32>,
    #[prost(int32, optional, tag = "3")]
    card_type: Option<i32>,
}
// APK 2.26.43.72 BOL.dynamicMethod 0056, Cf0.CR7 00a8..00e4.
#[derive(Message)]
struct CatalogWire {
    #[prost(message, optional, tag = "1")]
    image: Option<CatalogPhoto>,
    #[prost(string, optional, tag = "2")]
    title: Option<String>,
    #[prost(string, optional, tag = "3")]
    description: Option<String>,
}
// DiL descriptor, EwA.A03. Omit URLs, keys, hashes and file contents.
#[derive(Message)]
struct CatalogPhoto {
    #[prost(string, optional, tag = "2")]
    mime_type: Option<String>,
    #[prost(string, optional, tag = "3")]
    caption: Option<String>,
    #[prost(uint32, optional, tag = "6")]
    height: Option<u32>,
    #[prost(uint32, optional, tag = "7")]
    width: Option<u32>,
    #[prost(message, optional, tag = "17")]
    context: Option<SharedContext>,
    #[prost(bool, tag = "25")]
    view_once: bool,
    #[prost(string, optional, tag = "32")]
    accessibility_label: Option<String>,
}
// BOW.dynamicMethod 0074 and BOZ.dynamicMethod 00bc. Tag 10 is unused.
#[derive(Message)]
struct Product {
    #[prost(message, optional, tag = "1")]
    snapshot: Option<Snapshot>,
    #[prost(string, optional, tag = "2")]
    owner: Option<String>,
    #[prost(message, optional, tag = "4")]
    catalog: Option<CatalogWire>,
    #[prost(string, optional, tag = "5")]
    body: Option<String>,
    #[prost(string, optional, tag = "6")]
    footer: Option<String>,
    #[prost(message, optional, tag = "17")]
    context: Option<SharedContext>,
}
#[derive(Message)]
struct Snapshot {
    #[prost(message, optional, tag = "1")]
    image: Option<Image>,
    #[prost(string, optional, tag = "2")]
    id: Option<String>,
    #[prost(string, optional, tag = "3")]
    title: Option<String>,
    #[prost(string, optional, tag = "4")]
    description: Option<String>,
    #[prost(string, optional, tag = "5")]
    currency: Option<String>,
    #[prost(int64, optional, tag = "6")]
    price_amount_1000: Option<i64>,
    #[prost(string, optional, tag = "7")]
    retailer_id: Option<String>,
    #[prost(string, optional, tag = "8")]
    url: Option<String>,
    #[prost(uint32, optional, tag = "9")]
    image_count: Option<u32>,
    #[prost(string, optional, tag = "11")]
    first_image_id: Option<String>,
    #[prost(int64, optional, tag = "12")]
    sale_price_amount_1000: Option<i64>,
    #[prost(string, optional, tag = "13")]
    signed_url: Option<String>,
}
#[derive(Default)]
struct Context {
    quoted: Option<MessageRef>,
    expiry: Option<u32>,
}
impl Context {
    fn merge(&mut self, (quote, expiry): (Option<MessageRef>, Option<u32>)) -> Option<()> {
        if self.quoted.is_some() && quote.is_some() && self.quoted != quote {
            return None;
        }
        self.quoted = self.quoted.take().or(quote);
        self.expiry = self.expiry.into_iter().chain(expiry).min();
        Some(())
    }
}
impl Product {
    fn project(
        self,
        key: &[u8],
        node: &Node,
        own: &[Jid],
        ctx: &mut Context,
    ) -> Option<Box<ProductCard>> {
        if self.catalog.is_some() {
            return None;
        }
        let s = self.snapshot?;
        let has_image = s.image.is_some();
        let (_, image) = buttons::project_header(s.image.map(Header::Image))?;
        ctx.merge(buttons::contexts(key, node, own, self.context, image)?)?;
        Some(Box::new(ProductCard {
            owner: self.owner,
            body: self.body,
            footer: self.footer,
            has_image,
            id: s.id,
            title: s.title,
            description: s.description,
            currency: s.currency,
            price_amount_1000: s.price_amount_1000,
            retailer_id: s.retailer_id,
            url: s.url,
            image_count: s.image_count,
            first_image_id: s.first_image_id,
            sale_price_amount_1000: s.sale_price_amount_1000,
            signed_url: s.signed_url,
        }))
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
    let envelope = Envelope::decode(payload).ok()?;
    let mut ctx = Context::default();
    if let Some(p) = envelope.product {
        if let Some(c) = p.catalog {
            // Cf0.CR7 and 0Dj.A01 require a UserJid. Mixed snapshots are ambiguous.
            let owner = p.owner?;
            let jid = Jid::parse(&owner).ok()?;
            if !jid.is_user_like()
                || jid.is_ad()
                || !jid.user.bytes().all(|b| b.is_ascii_digit())
                || p.snapshot.is_some()
            {
                return None;
            }
            let (image, inner) = match c.image {
                Some(i) if i.view_once => return None,
                Some(i) => (
                    Some(CatalogImage {
                        mime_type: i.mime_type,
                        caption: i.caption,
                        height: i.height,
                        width: i.width,
                        accessibility_label: i.accessibility_label,
                    }),
                    i.context,
                ),
                None => (None, None),
            };
            let (quoted, expiry) = buttons::contexts(key, node, own, p.context, inner)?;
            let catalog = Box::new(Catalog {
                owner,
                title: c.title,
                description: c.description,
                image,
            });
            return Some((MessageContent::Catalog { catalog, quoted }, expiry));
        }
        let product = p.project(key, node, own, &mut ctx)?;
        return Some((
            MessageContent::Product {
                product,
                quoted: ctx.quoted,
            },
            ctx.expiry,
        ));
    }
    let t = envelope.interactive?;
    if let Some(Kind::Carousel(deck)) = t.kind {
        // CNK.A02 0518..065a checks each card for case 6.
        let f = t.footer.unwrap_or_default();
        if deck.cards.is_empty()
            || t.widget.is_some()
            || t.header.is_some()
            || f.attached
            || f.media.is_some()
        {
            return None;
        }
        ctx.merge(buttons::contexts(key, node, own, t.context, None)?)?;
        let cards = deck
            .cards
            .into_iter()
            .map(|raw| {
                card(
                    Interactive::decode(raw.as_slice()).ok()?,
                    key,
                    node,
                    own,
                    &mut ctx,
                )
            })
            .collect::<Option<Vec<_>>>()?;
        let carousel = Box::new(Carousel {
            text: t.body.and_then(|b| b.text),
            footer: f.text,
            version: deck.version,
            card_type: deck.card_type,
            cards,
        });
        return Some((
            MessageContent::Carousel {
                carousel,
                quoted: ctx.quoted,
            },
            ctx.expiry,
        ));
    }
    let menu = Box::new(card(t, key, node, own, &mut ctx)?);
    Some((
        MessageContent::InteractiveMenu {
            menu,
            quoted: ctx.quoted,
        },
        ctx.expiry,
    ))
}
fn card(
    t: Interactive,
    key: &[u8],
    node: &Node,
    own: &[Jid],
    ctx: &mut Context,
) -> Option<InteractiveMenu> {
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
    let mut product = None;
    let media = match h.media {
        None => None,
        Some(Media::Product(p)) => {
            product = Some(p.project(key, node, own, ctx)?);
            None
        }
        Some(Media::Document(d)) => Some(Header::Document(d)),
        Some(Media::Image(i)) => Some(Header::Image(i)),
        Some(Media::Video(v)) => Some(Header::Video(v)),
        Some(Media::Location(p)) => Some(Header::Location(p)),
        _ => return None,
    };
    let (header, nested) = buttons::project_header(media)?;
    ctx.merge(buttons::contexts(key, node, own, t.context, nested)?)?;
    Some(InteractiveMenu {
        product,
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
    })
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
    fn deck(cards: Vec<Vec<u8>>) -> Vec<u8> {
        Envelope {
            product: None,
            interactive: Some(Interactive {
                kind: Some(Kind::Carousel(Deck {
                    cards,
                    version: Some(3),
                    card_type: Some(1),
                })),
                body: Some(Body {
                    text: Some("outer".into()),
                }),
                ..Default::default()
            }),
        }
        .encode_to_vec()
    }
    #[test]
    fn carousel_keeps_card_order_and_product_prices() {
        // DiR product 9 -> BOW snapshot 1 -> BOZ ID 2, price 6,
        // first image 11, sale price 12. Explicit free sale.
        let product = frame(b"\x0a\x0f\x4a\x0d\x0a\x0b\x12\x01P\x30\xe8\x07\x5a\x01F\x60\x00");
        let ordinary = frame(b"\x12\x03\x0a\x01Q");
        let raw = deck(vec![ordinary[3..].to_vec(), product[3..].to_vec()]);
        let SyncEvent::NewMessage(m) = event(b"fixture", &group_node(), &raw) else {
            panic!()
        };
        let MessageContent::Carousel { carousel, .. } = m.content else {
            panic!()
        };
        assert_eq!(carousel.text.as_deref(), Some("outer"));
        assert_eq!((carousel.version, carousel.card_type), (Some(3), Some(1)));
        assert_eq!(carousel.cards.len(), 2);
        assert_eq!(carousel.cards[0].text.as_deref(), Some("Q"));
        let p = carousel.cards[1].product.as_ref().unwrap();
        assert_eq!(p.id.as_deref(), Some("P"));
        assert_eq!(p.price_amount_1000, Some(1000));
        assert_eq!(p.first_image_id.as_deref(), Some("F"));
        assert_eq!(p.sale_price_amount_1000, Some(0));
        assert_eq!(format!("{carousel:?}"), "Carousel([redacted])");
        assert_eq!(format!("{p:?}"), "ProductCard([redacted])");
    }
    #[test]
    fn carousel_rejects_invalid_or_private_siblings() {
        let first = frame(b"\x7a\x03\x0a\x01A");
        for other in [
            frame(b"\x7a\x03\x0a\x01B")[3..].to_vec(),
            frame(b"\x7a\x03\xc8\x01\x01")[3..].to_vec(),
            frame(b"\x0a\x09\x4a\x07\x0a\x05\x0a\x03\xc8\x01\x01")[3..].to_vec(),
            deck(vec![first[3..].to_vec()])[3..].to_vec(),
            vec![0x22, 0],
            vec![0x12],
        ] {
            let raw = deck(vec![first[3..].to_vec(), other]);
            assert!(matches!(
                event(b"fixture", &node(), &raw),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
    }
    #[test]
    fn standalone_product_card_preserves_presence_and_refuses_private_images() {
        let raw = b"\xf2\x01\x0c\x0a\x05\x0a\x00\x12\x01P\x12\x01O\x32\x00";
        let SyncEvent::NewMessage(m) = event(b"fixture", &node(), raw) else {
            panic!()
        };
        let MessageContent::Product { product, .. } = m.content else {
            panic!()
        };
        assert_eq!(product.owner.as_deref(), Some("O"));
        assert_eq!(product.footer.as_deref(), Some(""));
        assert!(product.has_image);
        assert_eq!(product.sale_price_amount_1000, None);
        for invalid in [
            &b"\xf2\x01\x07\x0a\x05\x0a\x03\xc8\x01\x01"[..],
            b"\xf2\x01\x02\x22\x00",
            b"\xf2\x01\x02\x0a\x00\x0a\x00",
        ] {
            assert!(matches!(
                event(b"fixture", &node(), invalid),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
    }

    #[test]
    fn catalog_card_projects_private_display_metadata() {
        // Literal DiW.30 -> BOW.4 -> BOL.1 -> DiL, with an unexported media key.
        let raw=b"\xf2\x01\x24\x12\x051@lid\x22\x1b\x0a\x14\x12\x01M\x1a\x01C\x30\x02\x38\x03\x42\x04hide\x82\x02\x01A\x12\x01T\x1a\x00";
        for n in [node(), group_node()] {
            let SyncEvent::NewMessage(m) = event(b"fixture", &n, raw) else {
                panic!()
            };
            let MessageContent::Catalog { catalog, .. } = m.content else {
                panic!()
            };
            assert_eq!(catalog.title.as_deref(), Some("T"));
            assert_eq!(catalog.description.as_deref(), Some(""));
            let i = catalog.image.as_ref().unwrap();
            assert_eq!((i.height, i.width), (Some(2), Some(3)));
            assert_eq!(i.accessibility_label.as_deref(), Some("A"));
            assert_eq!(i.caption.as_deref(), Some("C"));
            assert_eq!(i.mime_type.as_deref(), Some("M"));
            assert_eq!(format!("{catalog:?}"), "Catalog([redacted])");
            assert_eq!(format!("{i:?}"), "CatalogImage([redacted])");
            assert!(!serde_json::to_string(&catalog).unwrap().contains("hide"));
        }
    }
    #[test]
    fn catalog_card_image_presence_and_owner_validation() {
        for (owner, photo, valid) in [
            ("1@lid", false, true),
            ("123@s.whatsapp.net", true, true),
            ("1@g.us", true, false),
            ("1:3@lid", false, false),
            ("bad", false, false),
            ("x@lid", true, false),
        ] {
            let raw = Envelope {
                product: Some(Product {
                    owner: Some(owner.into()),
                    catalog: Some(CatalogWire {
                        image: photo.then(CatalogPhoto::default),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            }
            .encode_to_vec();
            let e = event(b"fixture", &node(), &raw);
            if valid {
                let SyncEvent::NewMessage(m) = e else {
                    panic!()
                };
                let MessageContent::Catalog { catalog, .. } = m.content else {
                    panic!()
                };
                assert_eq!(catalog.image.is_some(), photo);
                assert_eq!(catalog.owner, owner);
            } else {
                assert!(matches!(e, SyncEvent::UnsupportedMessage(_)))
            }
        }
    }
    #[test]
    fn catalog_card_rejects_conflicting_context_expiry_view_once_and_mixed_products() {
        for mode in 0..4 {
            let photo = CatalogPhoto {
                view_once: mode == 0,
                context: Some(SharedContext {
                    stanza: (mode == 1).then(|| "B".into()),
                    expiration: (mode == 2).then_some(1),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let raw = Envelope {
                product: Some(Product {
                    owner: Some("1@lid".into()),
                    snapshot: (mode == 3).then(Snapshot::default),
                    catalog: Some(CatalogWire {
                        image: Some(photo),
                        ..Default::default()
                    }),
                    context: Some(SharedContext {
                        stanza: Some("A".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            }
            .encode_to_vec();
            assert!(matches!(
                event(b"fixture", &node(), &raw),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
    }
}
