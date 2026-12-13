//! Android 2.26.43.72 F2g.A05 2730..282e. See docs/protocol/status-context.md.
use super::context::field;
use crate::model::status_notification::{StatusAudience, StatusAudienceKind, StatusContext};
use prost::Message;

// DiB.dynamicMethod. Decode independent fields separately so a malformed
// list or poster string cannot suppress the remaining metadata.
#[derive(Message)]
struct Ranking {
    #[prost(int32, optional, tag = "60")]
    version: Option<i32>,
}
// DeO.dynamicMethod
#[derive(Message)]
struct Audience {
    #[prost(int32, tag = "1")]
    kind: i32,
    #[prost(string, optional, tag = "2")]
    name: Option<String>,
    #[prost(string, optional, tag = "3")]
    emoji: Option<String>,
    #[prost(string, optional, tag = "4")]
    org: Option<String>,
}
// Android 2.26.43.72 DiB.dynamicMethod field 66, F2g.A05 298e..29a4.
// A local declaration cannot change routing. Require a single true marker
// before treating a group text with an extra layout as a status.
pub(super) fn group_marker(mut raw: &[u8]) -> bool {
    use prost::encoding::{DecodeContext, WireType, decode_key, decode_varint, skip_field};
    let mut marked = false;
    while !raw.is_empty() {
        let Ok((tag, wire)) = decode_key(&mut raw) else {
            return false;
        };
        if tag == 66 {
            if marked || wire != WireType::Varint || decode_varint(&mut raw).ok() != Some(1) {
                return false;
            }
            marked = true;
        } else if skip_field(wire, tag, &mut raw, DecodeContext::default()).is_err() {
            return false;
        }
    }
    marked
}

pub(super) fn decode_group(raw: &[u8]) -> Option<Box<StatusContext>> {
    if !group_marker(raw) {
        return None;
    }
    decode_inner(raw, true)
}

pub(super) fn decode(raw: &[u8]) -> Option<Box<StatusContext>> {
    decode_inner(raw, false)
}

fn decode_inner(raw: &[u8], is_group_status: bool) -> Option<Box<StatusContext>> {
    let ranking_version = Ranking::decode(raw).ok().and_then(|r| r.version);
    let poster_status_id = field(raw, 79)
        .and_then(|s| std::str::from_utf8(s).ok())
        .map(str::to_owned);
    let audience = field(raw, 69)
        .and_then(|data| Audience::decode(data).ok())
        .map(|v| StatusAudience {
            list_metadata_applied: None,
            // EB9.forNumber. Preserve wire declarations independently of UI gate 0x4664.
            kind: match v.kind {
                1 => StatusAudienceKind::CloseFriends,
                2 => StatusAudienceKind::CustomList,
                3 => StatusAudienceKind::Organization,
                _ => StatusAudienceKind::Unknown,
            },
            list_name: v.name,
            list_emoji: v.emoji,
            org_id: v.org,
        });
    let attribution = super::status_attribution::decode(raw);
    if !is_group_status
        && attribution.is_none()
        && ranking_version.is_none()
        && poster_status_id.is_none()
        && audience.is_none()
    {
        return None;
    }
    Some(Box::new(StatusContext {
        is_group_status,
        attribution,
        ranking_version,
        poster_status_id,
        audience,
    }))
}

// Android 2.26.43.72 F2g.A05 27ac..282e and EfR.A01 054e..05ce.
// 08Y.A0M 1282..1294 registers false for 0x4664.
pub(super) fn apply_audience(
    tx: &crate::store::WriteTx<'_>,
    context: Option<&mut StatusContext>,
) -> crate::Result<()> {
    let Some(audience) = context.and_then(|c| c.audience.as_mut()) else {
        return Ok(());
    };
    let list = matches!(
        audience.kind,
        StatusAudienceKind::CloseFriends | StatusAudienceKind::CustomList
    );
    audience.list_metadata_applied =
        Some(list && crate::transport::abprops::property_value_in_write(tx, 0x4664)? == Some(1));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::{
        SyncEvent, event,
        tests::{group_node, node},
    };
    use super::*;
    fn nested(tag: u32, b: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        prost::encoding::bytes::encode(tag, &b.to_vec(), &mut out);
        out
    }
    const LAYOUT: &[u8] = b"\x92\x08\x02\x08\x03";
    const CONTEXT:&[u8]=b"\xe0\x03\x00\xfa\x04\x01P\xaa\x04\x08\x08\x02\x12\x01N\x1a\x01E\xb0\x01\x01\x8a\x03\x02\x20\x01\xda\x04\x03\x0a\x01S";
    fn body(ctx: &[u8]) -> Vec<u8> {
        nested(6, &[b"\x0a\x01X".as_slice(), &nested(17, ctx)].concat())
    }
    #[test]
    fn status_font_fallback_only_applies_to_present_status_fields() {
        use crate::model::message::{MessageContent, Spoiler};
        use crate::transport::quotes::{self, StatusFont};
        let status = group_node().attr("from", "status@broadcast");
        let payload = |font: Option<u8>, ctx: &[u8]| {
            let mut extended = b"\x0a\x01X\x3d\x01\x02\x03\x04\x45\x05\x06\x07\x08".to_vec();
            if let Some(value) = font {
                extended.extend_from_slice(&[0x48, value]);
            }
            extended.extend(nested(17, ctx));
            nested(6, &extended)
        };
        let font_of = |n: &crate::binary::Node, raw: &[u8]| {
            let SyncEvent::NewMessage(m) = event(b"fixture", n, raw) else {
                panic!()
            };
            let MessageContent::Text { style, .. } = m.content else {
                panic!()
            };
            assert_eq!(style.text_argb, Some(0x04030201));
            assert_eq!(style.background_argb, Some(0x08070605));
            style.font
        };
        assert_eq!(font_of(&status, &payload(None, &[])), None);
        for code in 0..=8 {
            assert_eq!(
                font_of(&status, &payload(Some(code), &[])),
                StatusFont::from_wire(i32::from(code))
            );
        }
        let raw = payload(Some(99), &[]);
        assert_eq!(font_of(&status, &raw), Some(StatusFont::SansSerif));
        assert_eq!(font_of(&node(), &raw), None);
        assert_eq!(font_of(&group_node(), &raw), None);
        assert_eq!(quotes::decode(&raw).unwrap().style.font, None);
        let marked = payload(Some(99), b"\x90\x04\x01");
        assert_eq!(font_of(&group_node(), &marked), Some(StatusFont::SansSerif));
        let concealed = payload(Some(99), b"\xc8\x04\x01");
        let SyncEvent::NewMessage(m) = event(b"fixture", &status, &concealed) else {
            panic!()
        };
        assert!(
            matches!(m.content,MessageContent::Spoiler(s) if matches!(*s,Spoiler::Text{style,..} if style.font==Some(StatusFont::SansSerif)))
        );
        assert!(m.status_preview.is_none());
        let question = payload(Some(99), b"\xf8\x03\x01");
        let SyncEvent::NewMessage(m) = event(b"fixture", &status, &question) else {
            panic!()
        };
        assert!(
            matches!(m.content,MessageContent::Question(q) if q.style.font==Some(StatusFont::SansSerif))
        );
    }

    #[test]
    fn status_text_payload_limit_precedes_android_display_limit() {
        use crate::model::message::MessageContent;
        let status = group_node().attr("from", "status@broadcast");
        // Both length-delimited fields have a one-byte key and a three-byte length.
        for text in ["a".repeat(65528), "😀".repeat(16382)] {
            let raw = nested(6, &nested(1, text.as_bytes()));
            assert_eq!(raw.len(), 65536);
            let SyncEvent::NewMessage(m) = event(b"fixture", &status, &raw) else {
                panic!()
            };
            assert!(matches!(m.content,MessageContent::Text{body,..} if body==text));
            let over = nested(6, &nested(1, format!("{text}a").as_bytes()));
            assert!(matches!(
                event(b"fixture", &status, &over),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
    }

    #[test]
    fn group_status_context_requires_outer_group_marker_and_preserves_route() {
        use crate::model::ids::ChatId;
        const MARK: &[u8] = b"\x90\x04\x01";
        let marked = body(&[CONTEXT, MARK].concat());
        for payload in [
            body(MARK),
            marked.clone(),
            [LAYOUT, &marked].concat(),
            [&marked[..], LAYOUT].concat(),
        ] {
            let SyncEvent::NewMessage(m) = event(b"fixture", &group_node(), &payload) else {
                panic!()
            };
            assert!(matches!(m.key.chat, ChatId::Group(_)));
            let c = m.status_context.as_ref().unwrap();
            assert!(c.is_group_status);
            assert_eq!(
                c.poster_status_id.as_deref(),
                (payload != body(MARK)).then_some("P")
            );
            assert_eq!(m.status_preview.is_some(), payload.len() > marked.len());
            let json = serde_json::to_vec(&m).unwrap();
            assert_eq!(
                serde_json::from_slice::<crate::model::message::Message>(&json).unwrap(),
                m
            );
        }
        for marker in [
            b"\x90\x04\x00".as_slice(),
            b"\x90\x04\x02",
            b"\x92\x04\x01X",
            &MARK.repeat(2),
            &nested(100, MARK),
            &[
                nested(1, b"target"),
                nested(2, b"3@lid"),
                nested(3, &body(MARK)),
            ]
            .concat(),
        ] {
            let payload = body(&[CONTEXT, marker].concat());
            let SyncEvent::NewMessage(m) = event(b"fixture", &group_node(), &payload) else {
                panic!("unexpected rejection for {marker:?}")
            };
            assert!(m.status_context.is_none());
            assert!(matches!(
                event(b"fixture", &group_node(), &[LAYOUT, &payload].concat()),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
        assert!(matches!(
            event(b"fixture", &group_node(), &body(&nested(3, MARK))),
            SyncEvent::UnsupportedMessage(_)
        ));
        let hidden = body(&[MARK, b"\xc8\x04\x01"].concat());
        for (n, payload) in [(node(), marked), (group_node(), [LAYOUT, &hidden].concat())] {
            let SyncEvent::NewMessage(m) = event(b"fixture", &n, &payload) else {
                panic!()
            };
            assert!(m.status_context.is_none() && m.status_preview.is_none());
        }
    }

    #[test]
    fn status_audience_writer_round_trips_independent_settings() {
        use crate::{
            binary::Node,
            model::ids::AccountId,
            store::{MasterKey, OpenOptions, ProtocolStore, StaticKeySource},
            transport::{
                abprops, actions,
                group_send::{status_post_payload, status_text_payload},
                messaging::StatusPost,
            },
        };
        let dir = tempfile::tempdir().unwrap();
        let store = ProtocolStore::open(OpenOptions {
            path: dir.path().join("writer.redb"),
            account_id: AccountId::new("test").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([3; 32]))),
            create: true,
        })
        .unwrap();
        let mut post: StatusPost =
            serde_json::from_value(serde_json::json!({"text":"X","audience":["3@lid"]})).unwrap();
        let recipients = post.recipients().unwrap();
        assert_eq!(
            status_post_payload(&store, &post).unwrap(),
            status_text_payload("X", &post.style().unwrap()).unwrap()
        );
        post.ranking_version = Some(0);
        assert_eq!(
            status_post_payload(&store, &post).unwrap(),
            body(b"\xe0\x03\x00")
        );
        post.list_metadata = Some(serde_json::from_str("{}").unwrap());
        assert!(status_post_payload(&store, &post).is_err());
        let id = abprops::queue(&store).unwrap();
        actions::reserve_pending(&store).unwrap();
        let prop = Node::new("prop")
            .attr("config_code", "19074")
            .attr("config_value", "1");
        let props = Node::new("props").attr("hash", "h").children(vec![prop]);
        assert!(
            actions::record_reply(
                &store,
                &Node::new("iq")
                    .attr("type", "result")
                    .attr("id", id)
                    .children(vec![props])
            )
            .unwrap()
        );
        for (name, emoji, kind) in [
            ("", "", StatusAudienceKind::CloseFriends),
            ("", "E", StatusAudienceKind::CloseFriends),
            ("N", "E", StatusAudienceKind::CustomList),
            (" ", "", StatusAudienceKind::CustomList),
        ] {
            post.list_metadata = Some(
                serde_json::from_value(serde_json::json!({"name":name,"emoji":emoji})).unwrap(),
            );
            let raw = status_post_payload(&store, &post).unwrap();
            if name == "N" {
                assert_eq!(
                    raw,
                    body(b"\xe0\x03\x00\xaa\x04\x08\x08\x02\x12\x01N\x1a\x01E")
                );
            }
            let SyncEvent::NewMessage(m) = event(
                b"fixture",
                &group_node().attr("from", "status@broadcast"),
                &raw,
            ) else {
                panic!()
            };
            let context = m.status_context.unwrap();
            assert_eq!(context.ranking_version, Some(0));
            let audience = context.audience.unwrap();
            assert_eq!(audience.kind, kind);
            assert_eq!(
                audience.list_name.as_deref(),
                (!name.is_empty()).then_some(name)
            );
            assert_eq!(
                audience.list_emoji.as_deref(),
                (!emoji.is_empty()).then_some(emoji)
            );
            assert_eq!(post.recipients().unwrap(), recipients);
        }
    }

    #[test]
    fn status_audience_uses_settled_list_setting_at_publication() {
        use crate::{
            binary::Node,
            model::ids::{AccountId, EventCursor},
            store::{ConsumerId, MasterKey, OpenOptions, ProtocolStore, StaticKeySource},
            transport::{abprops, actions},
        };
        let dir = tempfile::tempdir().unwrap();
        let open = |create| {
            ProtocolStore::open(OpenOptions {
                path: dir.path().join("audience.redb"),
                account_id: AccountId::new("test").unwrap(),
                key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                    [3; 32],
                ))),
                create,
            })
            .unwrap()
        };
        let store = open(true);
        let publish = |id: &str, kind: u8| {
            let status = group_node()
                .attr("from", "status@broadcast")
                .attr("id", id.to_owned());
            let audience = Audience {
                kind: i32::from(kind),
                name: Some("list".into()),
                emoji: Some("E".into()),
                org: None,
            };
            let payload = body(&nested(69, &audience.encode_to_vec()));
            store
                .write(|tx| super::super::publish(tx, id.as_bytes(), &status, &payload))
                .unwrap();
        };
        let settle = |id: String, value: &str| {
            actions::reserve_pending(&store).unwrap();
            let prop = Node::new("prop")
                .attr("config_code", "18020")
                .attr("config_value", value.to_owned());
            let props = Node::new("props").attr("hash", "h").children(vec![prop]);
            assert!(
                actions::record_reply(
                    &store,
                    &Node::new("iq")
                        .attr("type", "result")
                        .attr("id", id)
                        .children(vec![props])
                )
                .unwrap()
            );
        };
        let id = abprops::queue(&store).unwrap();
        publish("pending", 2);
        settle(id, "1");
        publish("custom", 2);
        publish("close", 1);
        publish("org", 3);
        publish("unknown", 44);
        settle(abprops::queue_forced(&store).unwrap().unwrap(), "0");
        publish("disabled", 2);
        drop(store);
        let batch = open(false)
            .read_events(&ConsumerId::new("test").unwrap(), EventCursor::START, 30)
            .unwrap();
        let decisions: Vec<_> = batch
            .events
            .iter()
            .filter_map(|e| {
                let SyncEvent::NewMessage(m) = &e.event else {
                    return None;
                };
                let a = m
                    .status_context
                    .as_ref()
                    .unwrap()
                    .audience
                    .as_ref()
                    .unwrap();
                assert_eq!(a.list_name.as_deref(), Some("list"));
                assert_eq!(a.list_emoji.as_deref(), Some("E"));
                Some(a.list_metadata_applied.unwrap())
            })
            .collect();
        assert_eq!(decisions, [false, true, true, false, false, false]);
    }

    #[test]
    fn styled_status_preserves_context_in_either_order() {
        let status = group_node().attr("from", "status@broadcast");
        let text = body(CONTEXT);
        for raw in [
            text.clone(),
            [LAYOUT, &text].concat(),
            [text.as_slice(), b"\x9a\x02\x00", LAYOUT].concat(),
        ] {
            let SyncEvent::NewMessage(m) = event(b"fixture", &status, &raw) else {
                panic!()
            };
            assert_eq!(m.status_preview.is_some(), raw != text);
            assert_eq!(m.selected_text.as_ref().unwrap().0, "S");
            assert_eq!(m.effective_forwarding_score(), Some(0));
            assert_eq!(m.forwarding.as_ref().unwrap().score, 1);
            let c = m.status_context.as_ref().unwrap();
            assert_eq!(c.ranking_version, Some(0));
            assert_eq!(c.poster_status_id.as_deref(), Some("P"));
            let a = c.audience.as_ref().unwrap();
            assert_eq!(a.kind, StatusAudienceKind::CustomList);
            assert_eq!(a.list_name.as_deref(), Some("N"));
            assert_eq!(a.list_emoji.as_deref(), Some("E"));
            assert_eq!(format!("{c:?}"), "StatusContext([redacted])");
            let json = serde_json::to_vec(&m).unwrap();
            assert_eq!(
                serde_json::from_slice::<crate::model::message::Message>(&json).unwrap(),
                m
            );
        }
        for n in [node(), group_node()] {
            let SyncEvent::NewMessage(m) = event(b"fixture", &n, &text) else {
                panic!()
            };
            assert!(m.status_context.is_none());
            assert!(matches!(
                event(b"fixture", &n, &[LAYOUT, &text].concat()),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
        let hidden = body(&[CONTEXT, b"\xc8\x04\x01"].concat());
        let SyncEvent::NewMessage(m) = event(b"fixture", &status, &[LAYOUT, &hidden].concat())
        else {
            panic!()
        };
        assert!(
            m.status_context.is_none()
                && m.selected_text.is_none()
                && m.forwarding.is_none()
                && m.status_preview.is_none()
        );
    }
    #[test]
    fn status_audience_values_and_malformed_records() {
        for (v, kind) in [
            (0, StatusAudienceKind::Unknown),
            (1, StatusAudienceKind::CloseFriends),
            (3, StatusAudienceKind::Organization),
            (99, StatusAudienceKind::Unknown),
        ] {
            let a = decode(&nested(69, &[8, v, 34, 1, 79]))
                .unwrap()
                .audience
                .unwrap();
            assert_eq!(a.kind, kind);
            assert_eq!(a.org_id.as_deref(), Some("O"));
        }
        let c = decode(b"\xe0\x03\x04\xaa\x04\x01\x08\xfa\x04\x01\xff").unwrap();
        assert_eq!(c.ranking_version, Some(4));
        assert!(c.poster_status_id.is_none() && c.audience.is_none());
        assert!(decode(&nested(69, b"").repeat(2)).is_none());
    }
}
