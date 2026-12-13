//! DiM.27 repeated Dgi, Android 2.26.43.72.
use super::super::context::repeated;
use crate::model::video::VideoVariant;
use prost::Message;

// Dgi.dynamicMethod 002e..0084. Skip download path and hash entirely.
#[derive(Message)]
struct Variant {
    #[prost(uint32, optional, tag = "3")]
    height: Option<u32>,
    #[prost(uint32, optional, tag = "4")]
    width: Option<u32>,
    #[prost(uint64, optional, tag = "5")]
    length: Option<u64>,
    #[prost(uint32, optional, tag = "6")]
    bitrate: Option<u32>,
    #[prost(int32, optional, tag = "7")]
    quality: Option<i32>,
}

// Local journal limits. Bound allocation before decoding repeated strings.
pub(super) fn decode(raw: &[u8]) -> Vec<VideoVariant> {
    repeated(raw, 27, 16)
        .unwrap_or_default()
        .into_iter()
        .filter_map(read)
        .collect()
}
fn read(raw: &[u8]) -> Option<VideoVariant> {
    let v = Variant::decode(raw).ok()?;
    let capabilities = repeated(raw, 8, 16)?
        .into_iter()
        .filter(|b| b.len() <= 128)
        .filter_map(|b| std::str::from_utf8(b).ok().map(str::to_owned))
        .collect();
    let item = VideoVariant {
        height: v.height,
        width: v.width,
        file_length: v.length,
        bitrate: v.bitrate,
        quality: v.quality.and_then(|n| n.try_into().ok()),
        capabilities,
    };
    (item != VideoVariant::default()).then_some(item)
}

#[cfg(test)]
mod tests {
    use super::super::tests::{media, nested};
    use super::*;
    use crate::model::message::{MediaDisplay, MediaKind};
    #[test]
    fn variants_replay_without_routes_or_hashes() {
        let mut raw = nested(1, b"private-route");
        raw.extend(nested(2, b"private-hash"));
        raw.extend_from_slice(
            b"\x18\x00\x20\x80\x05\x28\x80\x80\x80\x80\x10\x30\x07\x42\x01a\x42\x01b",
        );
        let mut video = Vec::new();
        for n in 0..=4 {
            video.extend(nested(27, &[raw.as_slice(), &[56, n]].concat()));
        }
        // DiM.34 signed int64 -1.
        video.extend_from_slice(b"\x90\x02\xff\xff\xff\xff\xff\xff\xff\xff\xff\x01");
        for tag in [9, 66] {
            let d = super::super::decode(&nested(tag, &video), &media(MediaKind::Video)).unwrap();
            assert_eq!(d.smart_thumbnail_ts, Some(-1));
            assert_eq!(d.processed_videos.len(), 5);
            let v = &d.processed_videos[4];
            assert_eq!(
                (v.height, v.width, v.file_length, v.bitrate),
                (Some(0), Some(640), Some(1 << 32), Some(7))
            );
            assert_eq!(v.capabilities, ["a", "b"]);
            assert!(v.quality.is_none());
            let json = serde_json::to_value(&d).unwrap();
            assert!(!json.to_string().contains("private-"));
            for (i, label) in ["undefined", "low", "mid", "high"].iter().enumerate() {
                assert_eq!(json["processed_videos"][i]["quality"], *label);
            }
            assert_eq!(serde_json::from_value::<MediaDisplay>(json).unwrap(), *d);
        }
    }
    #[test]
    fn malformed_variant_is_local_and_lists_are_bounded() {
        let mut raw = nested(8, &[1; 129]);
        raw.extend(nested(8, &[0xff]));
        raw.extend(nested(8, &[65; 128]).repeat(18));
        let mut video = nested(27, b"\x18\x80");
        video.extend(nested(27, &raw).repeat(18));
        let v = decode(&video);
        assert_eq!(v.len(), 15);
        assert_eq!(v[0].capabilities.len(), 14);
        assert_eq!(v[0].capabilities[0].len(), 128);
        video.extend_from_slice(b"\xa0\x01\x01");
        assert!(super::super::decode(&nested(9, &video), &media(MediaKind::Video)).is_none());
    }
}
