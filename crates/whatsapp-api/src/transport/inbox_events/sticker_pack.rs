//! Android 2.26.43.72 FPu.CR7. See docs/protocol/sticker-packs.md.
use super::{MessageContent, Node, SharedContext, buttons};
use crate::model::{
    jid::Jid,
    sticker_pack::{PackOrigin, PackSticker, PackThumbnail, StickerPack},
};
use prost::Message;
use zeroize::Zeroizing;

// DiW.stickerPackMessage, FPu.CR7 0060.
#[derive(Message)]
struct Envelope {
    #[prost(message, optional, tag = "86")]
    pack: Option<Pack>,
}
// Di2.dynamicMethod 0146.
#[derive(Message)]
struct Pack {
    #[prost(string, tag = "1")]
    id: String,
    #[prost(string, tag = "2")]
    name: String,
    #[prost(string, tag = "3")]
    publisher: String,
    #[prost(message, repeated, tag = "4")]
    stickers: Vec<Entry>,
    #[prost(uint64, optional, tag = "5")]
    length: Option<u64>,
    #[prost(bytes, tag = "6")]
    hash: Vec<u8>,
    #[prost(bytes, optional, tag = "7")]
    encrypted_hash: Option<Vec<u8>>,
    #[prost(bytes, tag = "8")]
    key: Vec<u8>,
    #[prost(string, optional, tag = "10")]
    caption: Option<String>,
    #[prost(message, optional, tag = "11")]
    context: Option<SharedContext>,
    #[prost(string, tag = "12")]
    description: String,
    #[prost(int64, optional, tag = "13")]
    timestamp: Option<i64>,
    #[prost(string, tag = "14")]
    tray: String,
    #[prost(string, tag = "15")]
    preview_path: String,
    #[prost(bytes, optional, tag = "16")]
    preview_hash: Option<Vec<u8>>,
    #[prost(bytes, optional, tag = "17")]
    preview_encrypted_hash: Option<Vec<u8>>,
    #[prost(uint32, tag = "18")]
    height: u32,
    #[prost(uint32, tag = "19")]
    width: u32,
    #[prost(string, tag = "20")]
    image_data_hash: String,
    #[prost(uint64, tag = "21")]
    pack_size: u64,
    #[prost(int32, optional, tag = "22")]
    origin: Option<i32>,
}
// Dg3.dynamicMethod 0070, FgC.invoke 0184..01d8.
#[derive(Message)]
struct Entry {
    #[prost(string, tag = "1")]
    file_name: String,
    #[prost(bool, tag = "2")]
    animated: bool,
    #[prost(string, repeated, tag = "3")]
    emojis: Vec<String>,
    #[prost(string, tag = "4")]
    accessibility_label: String,
    #[prost(bool, tag = "5")]
    lottie: bool,
    #[prost(string, tag = "6")]
    mime_type: String,
}

pub(super) fn decode(
    key: &[u8],
    node: &Node,
    payload: &[u8],
    fields: &[u32],
    own: &[Jid],
) -> Option<(MessageContent, Option<u32>)> {
    if payload.len() > 65536 || !matches!(fields, [86] | [35, 86] | [86, 35]) {
        return None;
    }
    let p = Envelope::decode(payload).ok()?.pack?;
    let media_key = Zeroizing::new(p.key);
    // Ordinary FPu.CR7 00a2..015c and Exc.A00. Java rejects negative long lengths.
    if media_key.len() != 32
        || p.hash.len() != 32
        || p.encrypted_hash.is_some_and(|v| v.len() != 32)
        || p.length.is_some_and(|v| v > i64::MAX as u64)
    {
        return None;
    }
    let (quoted, expiry) = buttons::contexts(key, node, own, p.context, None)?;
    // FPu.CR7 0222..02ae checks path and both thumbnail hash presence bits.
    let thumbnail = (!p.preview_path.is_empty()
        && p.preview_hash.is_some()
        && p.preview_encrypted_hash.is_some())
    .then_some(PackThumbnail {
        width: p.width,
        height: p.height,
    });
    let pack = Box::new(StickerPack {
        id: p.id,
        name: p.name,
        publisher: p.publisher,
        stickers: p
            .stickers
            .into_iter()
            .map(|e| PackSticker {
                file_name: e.file_name,
                animated: e.animated,
                emojis: e.emojis,
                accessibility_label: e.accessibility_label,
                lottie: e.lottie,
                mime_type: e.mime_type,
            })
            .collect(),
        file_length: p.length,
        caption: p.caption,
        description: p.description,
        // FPu.CR7 00f0..0102 multiplies seconds by 1000 as a Java long.
        key_timestamp_ms: p.timestamp.map(|v| v.wrapping_mul(1000)),
        tray_icon_file_name: p.tray,
        thumbnail,
        image_data_hash: p.image_data_hash,
        pack_size: p.pack_size,
        // EAR.forNumber and FPu.CR7 01ee..0222.
        origin: match p.origin {
            Some(1) => PackOrigin::ThirdParty,
            Some(2) => PackOrigin::UserCreated,
            _ => PackOrigin::FirstParty,
        },
        origin_code: p.origin,
    });
    Some((MessageContent::StickerPack { pack, quoted }, expiry))
}

#[cfg(test)]
mod tests {
    use super::super::{
        SyncEvent, event,
        tests::{group_node, node},
    };
    use super::*;
    fn valid() -> Pack {
        Pack {
            key: vec![7; 32],
            hash: vec![1; 32],
            ..Default::default()
        }
    }
    fn project(n: &Node, p: Pack) -> Option<Box<StickerPack>> {
        let raw = Envelope { pack: Some(p) }.encode_to_vec();
        let SyncEvent::NewMessage(m) = event(b"fixture", n, &raw) else {
            return None;
        };
        let MessageContent::StickerPack { pack, .. } = m.content else {
            return None;
        };
        Some(pack)
    }
    #[test]
    fn sticker_pack_literal_manifest_and_display_limits() {
        // Independent literal Di2/Dg3 tags. No prost pack encoder.
        let mut body=b"\x0a\x01I\x12\x01N\x1a\x01P\x22\x0d\x0a\x01A\x10\x01\x1a\x01x\x1a\x01y\x28\x01\x22\x03\x0a\x01B\x32\x20".to_vec();
        body.extend([1; 32]);
        body.extend(b"\x42\x20");
        body.extend([7; 32]);
        body.extend(b"\x52\x01C\x68\x02\xb0\x01\x02");
        let mut raw = vec![0xb2, 5, u8::try_from(body.len()).unwrap()];
        raw.extend(body);
        for n in [node(), group_node()] {
            let SyncEvent::NewMessage(m) = event(b"fixture", &n, &raw) else {
                panic!()
            };
            let MessageContent::StickerPack { pack, .. } = m.content else {
                panic!()
            };
            assert_eq!((&*pack.id, &*pack.name, &*pack.publisher), ("I", "N", "P"));
            assert_eq!(pack.caption.as_deref(), Some("C"));
            assert_eq!(pack.origin, PackOrigin::UserCreated);
            assert_eq!(pack.key_timestamp_ms, Some(2000));
            assert_eq!(pack.visible_stickers(1).len(), 1);
            for limit in [-1, 0, 2, 3] {
                assert_eq!(pack.visible_stickers(limit).len(), 2);
            }
            let first = &pack.stickers[0];
            assert!(first.animated && first.lottie);
            assert_eq!(first.emoji_label(), "x, y");
            assert_eq!(pack.stickers[1].file_name, "B");
            assert_eq!(format!("{first:?}"), "PackSticker([redacted])");
            assert_eq!(format!("{pack:?}"), "StickerPack([redacted])");
            let s = serde_json::to_string(&pack).unwrap();
            assert!(!s.contains("7,7,7") && !s.contains("1,1,1"));
            assert_eq!(serde_json::from_str::<StickerPack>(&s).unwrap(), *pack);
        }
    }
    #[test]
    fn sticker_pack_rejects_invalid_metadata_expiry_and_mixed_roots() {
        for p in [
            Pack {
                key: vec![0; 31],
                ..valid()
            },
            Pack {
                hash: vec![],
                ..valid()
            },
            Pack {
                encrypted_hash: Some(vec![1; 33]),
                ..valid()
            },
            Pack {
                length: Some(u64::MAX),
                ..valid()
            },
            Pack {
                context: Some(SharedContext {
                    expiration: Some(1),
                    ..Default::default()
                }),
                ..valid()
            },
        ] {
            assert!(project(&node(), p).is_none());
        }
        let mut raw = Envelope {
            pack: Some(valid()),
        }
        .encode_to_vec();
        raw.extend(b"\x0a\x01x");
        assert!(!matches!(
            event(b"fixture", &node(), &raw),
            SyncEvent::NewMessage(_)
        ));
    }
    #[test]
    fn sticker_pack_origin_fallback_preview_presence_and_time_overflow() {
        for code in [0, 1, 99] {
            let p = Pack {
                origin: Some(code),
                timestamp: Some(i64::MAX),
                length: Some(0),
                preview_path: "private".into(),
                preview_hash: Some(vec![1; 32]),
                preview_encrypted_hash: (code != 0).then(|| vec![2; 32]),
                width: 8,
                height: 5,
                ..valid()
            };
            let pack = project(&node(), p).unwrap();
            assert_eq!(pack.origin_code, Some(code));
            assert_eq!(
                pack.origin,
                if code == 1 {
                    PackOrigin::ThirdParty
                } else {
                    PackOrigin::FirstParty
                }
            );
            assert_eq!(
                pack.thumbnail,
                (code != 0).then_some(PackThumbnail {
                    width: 8,
                    height: 5
                })
            );
            assert_eq!(pack.key_timestamp_ms, Some(-1000));
            assert!(!serde_json::to_string(&pack).unwrap().contains("private"));
        }
    }
}
