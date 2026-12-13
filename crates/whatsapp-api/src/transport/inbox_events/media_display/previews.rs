//! Android 2.26.43.72 remote thumbnail declarations. Borrow wire fields
//! for presence checks without retaining names, routes, keys or digests.
use super::field;
use crate::model::dimensions::RemoteThumbnail;

// Consecutive path, plain and encrypted digest tags start at Di0.13,
// DiM.21 or DiL.26. Native code tests presence, not digest size here.
pub(super) fn decode(raw: &[u8], base: u32, seconds: Option<i64>) -> Option<RemoteThumbnail> {
    let path = std::str::from_utf8(field(raw, base)?).ok()?;
    if path.is_empty() {
        return None;
    }
    field(raw, base + 1)?;
    // Java mul-long wraps on overflow. Eel.A01 0292, EwA.A03 0150, F1B.A05 033e.
    let ms = seconds.map(|s| s.wrapping_mul(1000));
    if base == 13 {
        field(raw, base + 2)?;
        field(raw, 7)?;
        return Some(RemoteThumbnail::Document {
            key_timestamp_ms: ms,
        });
    }
    // Distinguish missing encrypted digest from an ambiguous duplicate.
    let count = super::super::context::repeated(raw, base + 2, 2)?.len();
    match count {
        0 => Some(RemoteThumbnail::PlainOnly),
        1 => Some(RemoteThumbnail::BothDigests {
            key_timestamp_ms: ms.unwrap_or_default(),
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{media, nested};
    use super::*;
    use crate::model::{
        dimensions::{DimensionContext, DimensionWrites},
        message::{MediaDisplay, MediaKind},
    };
    const CTX: DimensionContext = DimensionContext {
        mode: 0,
        a06: false,
        chat_jid_type: 0,
    };

    #[test]
    fn document_preview_requires_complete_fields_but_inline_is_independent() {
        let m = media(MediaKind::Document);
        let fields = [
            nested(7, b"key"),
            nested(13, b"path"),
            nested(14, b"hash"),
            nested(15, b"cipher"),
        ];
        for mask in 0..16 {
            let mut raw = nested(16, b"\xff\xd8\xff");
            raw.extend_from_slice(b"\x90\x01\x05");
            for (i, part) in fields.iter().enumerate() {
                if mask & (1 << i) != 0 {
                    raw.extend(part);
                }
            }
            let d = super::super::decode(&nested(7, &raw), &m).unwrap();
            assert!(d.thumbnail.is_some());
            assert_eq!(d.thumbnail_height, Some(5));
            assert_eq!(d.thumbnail_write(CTX).is_some(), mask == 15);
            assert_eq!(
                d.dimension_writes(MediaKind::Document, CTX),
                DimensionWrites {
                    width: None,
                    height: (mask == 15).then_some(5)
                }
            );
        }
        let mut raw = fields.concat();
        assert_eq!(
            decode(&raw, 13, None),
            Some(RemoteThumbnail::Document {
                key_timestamp_ms: None
            })
        );
        raw.extend_from_slice(b"\x58\x00");
        let d = super::super::decode(&nested(7, &raw), &m).unwrap();
        assert_eq!(
            d.thumbnail_write(CTX),
            Some(RemoteThumbnail::Document {
                key_timestamp_ms: Some(0)
            })
        );
        assert_eq!(d.thumbnail_write(DimensionContext { mode: 1, ..CTX }), None);
        raw.extend(nested(13, b"duplicate"));
        assert_eq!(decode(&raw, 13, None), None);
    }

    #[test]
    fn image_video_preview_selection_survives_replay_without_secrets() {
        for (tag, kind, base, time_key) in [
            (3, MediaKind::Image, 26, 96),
            (9, MediaKind::Video, 21, 112),
            (66, MediaKind::Video, 21, 112),
        ] {
            let m = media(kind);
            let mut raw = nested(base, b"private-path");
            raw.extend(nested(base + 1, b"private-digest"));
            let d = super::super::decode(&nested(tag, &raw), &m).unwrap();
            assert_eq!(d.thumbnail_write(CTX), None);
            assert_eq!(
                d.thumbnail_write(DimensionContext {
                    chat_jid_type: 21,
                    ..CTX
                }),
                Some(RemoteThumbnail::PlainOnly)
            );
            raw.extend(nested(base + 2, b"private-encrypted"));
            assert_eq!(
                decode(&raw, base, None),
                Some(RemoteThumbnail::BothDigests {
                    key_timestamp_ms: 0
                })
            );
            raw.extend_from_slice(&[time_key, 3]);
            let d = super::super::decode(&nested(tag, &raw), &m).unwrap();
            let json = serde_json::to_value(&d).unwrap();
            assert!(!json.to_string().contains("private-"));
            let replay: MediaDisplay = serde_json::from_value(json).unwrap();
            assert_eq!(
                replay.thumbnail_write(CTX),
                Some(RemoteThumbnail::BothDigests {
                    key_timestamp_ms: 3000
                })
            );
            assert_eq!(
                decode(&raw, base, Some(i64::MAX)),
                Some(RemoteThumbnail::BothDigests {
                    key_timestamp_ms: -1000
                })
            );
            raw.extend(nested(base + 2, b"duplicate"));
            assert!(decode(&raw, base, None).is_none());
        }
    }
}
