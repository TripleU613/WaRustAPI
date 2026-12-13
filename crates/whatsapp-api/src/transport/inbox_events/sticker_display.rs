//! Android 2.26.43.72 Di4.dynamicMethod and FPx.A00. See docs/protocol/stickers.md.
use super::context::{field, root, unwrap};
use crate::model::message::{MediaKind, MessageContent, StickerDisplay};
use prost::Message;

// Read only scalars here. Borrow display bytes separately, so oversized
// previews and sidecars never need a second allocation.
#[derive(Message)]
struct Numbers {
    // Di4.dynamicMethod 0144. FPx.A00 reads the key time separately from sent.
    #[prost(int64, optional, tag = "10")]
    key_time: Option<i64>,
    #[prost(bool, optional, tag = "13")]
    animated: Option<bool>,
    #[prost(bool, optional, tag = "19")]
    avatar: Option<bool>,
    #[prost(bool, optional, tag = "20")]
    ai: Option<bool>,
    #[prost(bool, optional, tag = "21")]
    lottie: Option<bool>,
    #[prost(uint32, optional, tag = "11")]
    length: Option<u32>,
    #[prost(int64, optional, tag = "18")]
    sent: Option<i64>,
    #[prost(int32, optional, tag = "24")]
    premium: Option<i32>,
}

pub(super) fn decode(payload: &[u8], content: &MessageContent) -> Option<Box<StickerDisplay>> {
    let MessageContent::Media { reference, .. } = content else {
        return None;
    };
    if reference.kind != MediaKind::Sticker || reference.spoiler {
        return None;
    }
    // FPx.CR7 accepts DiW.26 directly or inside the DiW.74 WAS wrapper.
    // Attachment admission already checked its MIME, flags and root shape.
    let raw = if root(payload)? == 74 {
        unwrap(payload)?
    } else {
        payload
    };
    if root(raw)? != 26 {
        return None;
    }
    display(field(raw, 26)?)
}

fn display(raw: &[u8]) -> Option<Box<StickerDisplay>> {
    let n = Numbers::decode(raw).unwrap_or_default();
    let text = |tag| {
        std::str::from_utf8(field(raw, tag)?)
            .ok()
            .map(str::to_owned)
    };
    let result = StickerDisplay {
        // FPx.A00 0246..0282 writes 9JS.A02 separately from animated.
        display_flags: n.lottie.or(n.ai).or(n.avatar).map(|_| {
            u8::from(n.lottie.unwrap_or_default())
                | (u8::from(n.ai.unwrap_or_default()) << 1)
                | (u8::from(n.avatar.unwrap_or_default()) << 2)
        }),
        animated: n.animated,
        // DBe.A1C 0000..000a uses Dalvik mul-long, including signed overflow.
        media_key_timestamp_ms: n.key_time.map(|t| t.wrapping_mul(1000)),
        accessibility_label: text(22),
        emojis: text(25),
        premium: n.premium,
        sent_timestamp: n.sent,
        // FPx.A00 0200 uses Java signed int comparison for uint32.
        first_frame_length: n.length.filter(|v| (*v as i32) > 0),
        first_frame_sidecar: field(raw, 12)
            .filter(|b| b.len() <= 0x2800)
            .and_then(|b| bytes::Bytes::copy_from_slice(b).try_into().ok()),
        // FPx.A00 02d4..0304 -> DBg.A1T. Preserve only validated candidates.
        thumbnail: field(raw, 16)
            .filter(|b| b.len() <= 0x10000)
            .and_then(|b| bytes::Bytes::copy_from_slice(b).try_into().ok()),
    };
    (result != StickerDisplay::default()).then(|| Box::new(result))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn nested(tag: u32, b: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        prost::encoding::bytes::encode(tag, &b.to_vec(), &mut out);
        out
    }
    #[test]
    fn sticker_display_direct_root_and_exclusions() {
        let media = |kind, spoiler| MessageContent::Media {
            reference: crate::model::message::MediaReference {
                spoiler,
                kind,
                mime_type: "image/webp".into(),
                sealed: Default::default(),
                album: None,
                length: None,
            },
            caption: None,
            file_name: None,
            quoted: None,
        };
        let raw = nested(26, &nested(22, b"private"));
        let visible = media(MediaKind::Sticker, false);
        assert_eq!(
            decode(&raw, &visible)
                .unwrap()
                .accessibility_label
                .as_deref(),
            Some("private")
        );
        assert!(decode(&raw, &media(MediaKind::Sticker, true)).is_none());
        assert!(decode(&raw, &media(MediaKind::Image, false)).is_none());
        assert!(decode(&raw.repeat(2), &visible).is_none());
        assert!(decode(&nested(37, &nested(1, &raw)), &visible).is_none());
    }
    #[test]
    fn sticker_display_flags_and_key_time_follow_android() {
        for flags in 0..8 {
            let d = display(&[
                0xa8,
                1,
                flags & 1,
                0xa0,
                1,
                (flags >> 1) & 1,
                0x98,
                1,
                flags >> 2,
                0x68,
                0,
            ])
            .unwrap();
            assert_eq!(d.display_flags, Some(flags));
            assert_eq!(d.animated, Some(false));
            assert_eq!(d.media_key_timestamp_ms, None);
        }
        for (seconds, ms) in [(0, 0), (42, 42000), (-1, -1000), (i64::MAX, -1000)] {
            let mut wire = vec![0x50];
            prost::encoding::encode_varint(seconds as u64, &mut wire);
            let d = display(&wire).unwrap();
            assert_eq!(d.media_key_timestamp_ms, Some(ms));
            assert_eq!(d.sent_timestamp, None);
            assert_eq!(d.display_flags, None);
        }
        let old: StickerDisplay = serde_json::from_str(r#"{"premium":1}"#).unwrap();
        let json = serde_json::to_value(old).unwrap();
        for name in ["display_flags", "animated", "media_key_timestamp_ms"] {
            assert!(json.get(name).is_none());
        }
    }
    #[test]
    fn sticker_display_presence_and_frame_limits() {
        assert!(display(b"\x58\x00").is_none());
        assert!(display(b"\x58\xff\xff\xff\xff\x0f").is_none());
        let mut raw = b"\x58\x05\xb2\x01\x00\xc0\x01\x00\x90\x01\x80\x80\x80\x80\x10".to_vec();
        raw.extend(nested(25, "🐝👩‍💻".as_bytes()));
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.resize(65536, 0);
        for ok in [true, false] {
            let mut data = raw.clone();
            data.extend(nested(12, &vec![7; 10240 + usize::from(!ok)]));
            data.extend(nested(16, &png));
            let d = display(&data).unwrap();
            assert_eq!(d.first_frame_length, Some(5));
            assert_eq!(
                d.first_frame_sidecar.as_ref().map(|s| s.as_bytes().len()),
                ok.then_some(10240)
            );
            assert_eq!(
                d.thumbnail.as_ref().map(|s| s.as_bytes().len()),
                ok.then_some(65536)
            );
            assert_eq!(d.accessibility_label.as_deref(), Some(""));
            assert_eq!(d.emojis.as_deref(), Some("🐝👩‍💻"));
            assert_eq!(d.sent_timestamp, Some(1_i64 << 32));
            assert_eq!(d.premium, Some(0));
            let mut json = serde_json::to_value(&d).unwrap();
            assert_eq!(
                serde_json::from_value::<StickerDisplay>(json.clone()).unwrap(),
                *d
            );
            json["first_frame_sidecar"] = serde_json::json!(vec![0; 10241]);
            assert!(serde_json::from_value::<StickerDisplay>(json).is_err());
            png.push(0);
        }
    }
    #[test]
    fn sticker_display_rejects_ambiguous_or_malformed_text() {
        assert!(display(b"\xb2\x01\x01\xff\xca\x01\x00\xca\x01\x00\x82\x01\x01X").is_none());
    }
}
