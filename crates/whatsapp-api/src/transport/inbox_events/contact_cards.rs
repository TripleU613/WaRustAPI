//! APK 2.26.43.72 DiW, DeT and Dd9. See docs/protocol/contact-cards.md.
use super::{MessageContent, Node, quote_reference};
use crate::model::{jid::Jid, message::SharedContacts};
use prost::Message;

// DiW.dynamicMethod 0076, 00e2. Only decode a single admitted form.
#[derive(Message)]
struct Envelope {
    #[prost(message, optional, tag = "4")]
    single: Option<Card>,
    #[prost(message, optional, tag = "13")]
    bundle: Option<Bundle>,
}

// DeT.dynamicMethod 005e. Presence matters even for empty strings.
#[derive(Message)]
struct Card {
    #[prost(string, optional, tag = "1")]
    display_name: Option<String>,
    #[prost(string, optional, tag = "16")]
    vcard: Option<String>,
    #[prost(message, optional, tag = "17")]
    context: Option<Context>,
    #[prost(bool, optional, tag = "18")]
    is_self_contact: Option<bool>,
}

// Dd9.dynamicMethod 0048, 005c identifies the repeated element as DeT.
#[derive(Message)]
struct Bundle {
    #[prost(string, optional, tag = "1")]
    display_name: Option<String>,
    #[prost(message, repeated, tag = "2")]
    cards: Vec<Card>,
    #[prost(message, optional, tag = "17")]
    context: Option<Context>,
}

// Same context subset as quotes::Context. Bodies are never projected.
#[derive(Message)]
struct Context {
    #[prost(string, optional, tag = "1")]
    stanza: Option<String>,
    #[prost(string, optional, tag = "2")]
    participant: Option<String>,
    #[prost(bytes = "vec", optional, tag = "3")]
    quoted: Option<Vec<u8>>,
    #[prost(uint32, optional, tag = "25")]
    expiration: Option<u32>,
}

pub(super) fn decode(
    key: &[u8],
    node: &Node,
    payload: &[u8],
    fields: &[u32],
    own: &[Jid],
) -> Option<(MessageContent, Option<u32>)> {
    // payload_fields already imposed the inbox's 64 KiB inspection bound.
    if fields.iter().any(|v| !matches!(v, 4 | 13 | 35))
        || fields.iter().filter(|v| matches!(v, 4 | 13)).count() != 1
    {
        return None;
    }
    let e = Envelope::decode(payload).ok()?;
    let (cards, context) = if let Some(c) = e.single {
        // FPh.CR7 0034..006e independently tests all three presence bits.
        (
            SharedContacts::Single {
                display_name: c.display_name,
                vcard: c.vcard,
                is_self_contact: c.is_self_contact,
            },
            c.context,
        )
    } else {
        let b = e.bundle?;
        // FPW.CR7 006e..00ba counts present vCards, not input elements.
        let vcards: Vec<_> = b
            .cards
            .into_iter()
            .filter_map(|c| c.vcard)
            .take(0x101)
            .collect();
        if vcards.is_empty() {
            return None;
        }
        (
            SharedContacts::Bundle {
                display_name: b.display_name,
                vcards,
            },
            b.context,
        )
    };
    let context = context.unwrap_or_default();
    let quoted = match context.stanza {
        Some(id) => Some(quote_reference(
            key,
            node,
            &id,
            context.participant.as_deref(),
            own,
        )?),
        None if context.quoted.is_some() => return None,
        None => None,
    };
    Some((
        MessageContent::Contacts { cards, quoted },
        context.expiration.filter(|n| *n != 0),
    ))
}

#[cfg(test)]
mod tests {
    use super::super::{
        SyncEvent, event,
        tests::{group_node, node},
    };
    use super::*;

    fn wrap(tag: u8, body: &[u8]) -> Vec<u8> {
        let mut out = vec![tag];
        prost::encoding::encode_varint(body.len() as u64, &mut out);
        out.extend(body);
        out
    }

    #[test]
    fn single_card_preserves_presence_and_redacts_debug() {
        let wire = wrap(0x22, b"\x0a\x03Ada\x82\x01\x04card\x90\x01\x00");
        let SyncEvent::NewMessage(m) = event(b"fixture", &node(), &wire) else {
            panic!()
        };
        assert!(!format!("{:?}", m.content).contains("Ada"));
        assert_eq!(
            serde_json::to_value(m.content).unwrap(),
            serde_json::json!({
                "Contacts":{"cards":{"Single":{"display_name":"Ada","vcard":"card","is_self_contact":false}},"quoted":null}
            })
        );
    }

    #[test]
    fn group_bundle_skips_absent_cards_before_the_android_limit() {
        let mut body = b"\x0a\x03Set\x12\x00\x12\x03\x82\x01\x00".to_vec();
        for i in 0..258 {
            let mut c = vec![0x82, 1];
            let value = i.to_string();
            c.push(value.len() as u8);
            c.extend(value.as_bytes());
            body.extend(wrap(0x12, &c));
        }
        let SyncEvent::NewMessage(m) = event(b"fixture", &group_node(), &wrap(0x6a, &body)) else {
            panic!()
        };
        let MessageContent::Contacts {
            cards:
                SharedContacts::Bundle {
                    display_name,
                    vcards,
                },
            ..
        } = m.content
        else {
            panic!()
        };
        assert_eq!(display_name.as_deref(), Some("Set"));
        assert_eq!(vcards.len(), 257);
        assert_eq!(vcards[0], "");
        assert_eq!(vcards[256], "255");
    }

    #[test]
    fn quoted_card_round_trips_once_through_encrypted_journal() {
        use crate::{
            model::ids::{AccountId, EventCursor},
            store::{ConsumerId, MasterKey, OpenOptions, ProtocolStore, StaticKeySource},
        };
        let dir = tempfile::tempdir().unwrap();
        let open = |create| {
            ProtocolStore::open(OpenOptions {
                path: dir.path().join("cards.redb"),
                account_id: AccountId::new("test").unwrap(),
                key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                    [9; 32],
                ))),
                create,
            })
            .unwrap()
        };
        let wire = wrap(0x22, b"\x82\x01\x03abc\x8a\x01\x05\x0a\x03ref");
        let store = open(true);
        let publish = |s: &ProtocolStore| {
            s.write(|tx| super::super::publish(tx, b"received:fixture", &node(), &wire))
                .unwrap()
        };
        assert!(publish(&store));
        drop(store);
        let store = open(false);
        assert!(!publish(&store));
        let events = store
            .read_events(
                &ConsumerId::new("card-test").unwrap(),
                EventCursor::START,
                10,
            )
            .unwrap();
        assert_eq!(events.events.len(), 1);
        let SyncEvent::NewMessage(m) = &events.events[0].event else {
            panic!()
        };
        let MessageContent::Contacts {
            cards: SharedContacts::Single {
                vcard: Some(vcard), ..
            },
            quoted: Some(q),
        } = &m.content
        else {
            panic!()
        };
        assert_eq!(vcard, "abc");
        assert_eq!(q.key.id.as_str(), "ref");
    }

    #[test]
    fn invalid_mixed_and_expired_cards_remain_opaque() {
        for wire in [
            b"\x6a\x02\x12\x00".as_slice(),
            b"\x22\x00\x22\x00",
            b"\x22\x00\x6a\x00",
            b"\x22\x00\x0a\x01x",
            b"\x22\x04\x82\x01\x01\xff",
            b"\x22\x06\x8a\x01\x03\xc8\x01\x01",
            b"\x22\x05\x8a\x01\x02\x1a\x00",
        ] {
            assert!(matches!(
                event(b"fixture", &node(), wire),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
    }
}
