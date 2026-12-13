//! Android 2.26.43.72 media descriptors. See docs/protocol/media-display.md.
use super::context::{field, root, unwrap};
use crate::model::message::{MediaDisplay, MediaKind, MessageContent};
use prost::Message;

mod previews;
mod scans;
mod variants;

// APK 2.26.43.72 Eel.A01, 9JR.A13 and DBg.A11 use StringUtils.A0F
// with 0x10000 Unicode code points after skipping empty text.
pub(in crate::transport) fn media_label(mut text: String) -> Option<String> {
    const LIMIT: usize = 0x10000;
    if text.len() > LIMIT
        && let Some((end, _)) = text.char_indices().nth(LIMIT)
    {
        text.truncate(end);
    }
    (!text.is_empty()).then_some(text)
}

// DiL.dynamicMethod. Optional scalars preserve zero and explicit false.
#[derive(Message)]
struct Image {
    #[prost(int64, optional, tag = "12")]
    key_timestamp: Option<i64>,
    // Android EBE.forNumber, verified by the descriptor above.
    #[prost(int32, optional, tag = "31")]
    image_source: Option<i32>,
    #[prost(uint32, optional, tag = "6")]
    height: Option<u32>,
    #[prost(uint32, optional, tag = "7")]
    width: Option<u32>,
    #[prost(bool, tag = "25")]
    once: bool,
}
// DiM.dynamicMethod, shared by regular video and video notes.
#[derive(Message)]
struct Video {
    #[prost(int64, optional, tag = "14")]
    key_timestamp: Option<i64>,
    // DiM.dynamicMethod 0198..01a8, type 0x1002.
    #[prost(int64, optional, tag = "34")]
    smart_thumbnail_ts: Option<i64>,
    // Android EBG.forNumber, verified by the descriptor above.
    #[prost(int32, optional, tag = "19")]
    gif_attribution: Option<i32>,
    // Android E9s.forNumber, verified by the descriptor above.
    #[prost(int32, optional, tag = "31")]
    video_source: Option<i32>,
    // DiM.dynamicMethod 01a4 and F1B.A05 0368..0398.
    #[prost(uint32, optional, tag = "28")]
    external_seconds: Option<u32>,
    #[prost(uint64, optional, tag = "29")]
    motion_offset: Option<u64>,
    #[prost(uint32, optional, tag = "5")]
    seconds: Option<u32>,
    #[prost(bool, optional, tag = "8")]
    gif: Option<bool>,
    #[prost(uint32, optional, tag = "9")]
    height: Option<u32>,
    #[prost(uint32, optional, tag = "10")]
    width: Option<u32>,
    #[prost(bool, tag = "20")]
    once: bool,
}
// Dhn.dynamicMethod
#[derive(Message)]
struct Audio {
    #[prost(uint32, optional, tag = "5")]
    seconds: Option<u32>,
    #[prost(bool, optional, tag = "6")]
    ptt: Option<bool>,
    // Dhn.dynamicMethod, bit 13.
    #[prost(fixed32, optional, tag = "20")]
    background_argb: Option<u32>,
    #[prost(bool, tag = "21")]
    once: bool,
}
// Di0.dynamicMethod
#[derive(Message)]
struct Document {
    #[prost(int64, optional, tag = "11")]
    key_timestamp: Option<i64>,
    #[prost(uint32, optional, tag = "6")]
    pages: Option<u32>,
    #[prost(bool, optional, tag = "12")]
    vcard: Option<bool>,
    #[prost(uint32, optional, tag = "18")]
    height: Option<u32>,
    #[prost(uint32, optional, tag = "19")]
    width: Option<u32>,
}

pub(super) fn decode(payload: &[u8], content: &MessageContent) -> Option<Box<MediaDisplay>> {
    let reference = match content {
        MessageContent::Media { reference, .. } => reference,
        MessageContent::EventCover { cover, .. } => &cover.reference,
        MessageContent::PollOptionImage { image, .. } => &image.reference,
        MessageContent::MediaQuestion(q) | MessageContent::MediaQuestionReply(q) => &q.reference,
        _ => return None,
    };
    if reference.spoiler || reference.kind == MediaKind::Sticker {
        return None;
    }
    // DiW wrappers already admitted by media::unwrap_attachment. Never
    // descend through a quote or a spoiler/view-once envelope.
    let payload = match root(payload)? {
        53 | 85 | 90 | 101 | 106 => unwrap(payload)?,
        _ => payload,
    };
    let tag = root(payload)?;
    let raw = field(payload, tag)?;
    let mut result = MediaDisplay::default();
    let text = |id| std::str::from_utf8(field(raw, id)?).ok().map(str::to_owned);
    let label = match (reference.kind, tag) {
        (MediaKind::Image, 3) => {
            let i = Image::decode(raw).ok()?;
            if i.once {
                return None;
            }
            result.remote_thumbnail = previews::decode(raw, 26, i.key_timestamp);
            // DiL.dynamicMethod 0184..0194. Retain a unique candidate only.
            result.image_qr = field(raw, 34).and_then(crate::model::image_qr::ImageQr::from_bytes);
            result.progressive = scans::decode(raw).map(Box::new);
            result.image_source = i.image_source.and_then(|n| n.try_into().ok());
            result.width = i.width;
            result.height = i.height;
            32
        }
        (MediaKind::Video, 9 | 66) => {
            let v = Video::decode(raw).ok()?;
            if v.once {
                return None;
            }
            result.remote_thumbnail = previews::decode(raw, 21, v.key_timestamp);
            result.video_source = v.video_source.and_then(|n| n.try_into().ok());
            result.gif_attribution = v.gif_attribution.and_then(|n| n.try_into().ok());
            // DiM.dynamicMethod and F1B.A05 03a8..0460.
            result.video_links = crate::model::video::VideoLinks::from_fields(
                field(raw, 30).and_then(|b| std::str::from_utf8(b).ok()),
                field(raw, 33).and_then(|b| std::str::from_utf8(b).ok()),
            )
            .map(Box::new);
            result.processed_videos = variants::decode(raw);
            result.smart_thumbnail_ts = v.smart_thumbnail_ts;
            result.width = v.width;
            result.height = v.height;
            result.seconds = v.seconds;
            result.external_video_seconds = v.external_seconds;
            result.motion_photo_offset_ms = v.motion_offset;
            result.gif_playback = v.gif;
            26
        }
        (MediaKind::Audio, 8) => {
            let a = Audio::decode(raw).ok()?;
            if a.once {
                return None;
            }
            result.seconds = a.seconds;
            // Etl.A00 0022..0090 and 019a..01a6. Borrow the waveform
            // to count bytes without copying samples into the journal.
            result.waveform_bytes = field(raw, 19)
                .filter(|bytes| (1..=192).contains(&bytes.len()))
                .and_then(|bytes| u8::try_from(bytes.len()).ok());
            result.audio_background_argb = a.background_argb.filter(|v| *v != 0);
            result.voice_note = a.ptt;
            22
        }
        (MediaKind::Document, 7) => {
            let d = Document::decode(raw).ok()?;
            result.remote_thumbnail = previews::decode(raw, 13, d.key_timestamp);
            result.title = text(3).and_then(media_label);
            result.page_count = d.pages;
            result.contact_vcard = d.vcard;
            result.thumbnail_width = d.width;
            result.thumbnail_height = d.height;
            21
        }
        _ => return None,
    };
    // EwA.A03 0054..006a and F1B.A05 0256..0274 skip empty labels.
    result.accessibility_label =
        text(label).filter(|s| !matches!(tag, 3 | 9 | 66) || !s.is_empty());
    // DiL.30 and DiM.25 behind EwA.A03 and F1B.A05.
    result.annotations = match tag {
        3 => super::annotation::decode(raw, 30),
        9 | 66 => super::annotation::decode(raw, 25),
        _ => Vec::new(),
    };
    // DiL, DiM and Di0 share field 16. No remote thumbnail paths or keys.
    if tag != 8 {
        result.thumbnail = field(raw, 16)
            .filter(|b| b.len() <= 65536)
            .and_then(|b| bytes::Bytes::copy_from_slice(b).try_into().ok());
    }
    (result != MediaDisplay::default()).then(|| Box::new(result))
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) fn nested(tag: u32, b: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        prost::encoding::bytes::encode(tag, &b.to_vec(), &mut out);
        out
    }
    pub(super) fn media(kind: MediaKind) -> MessageContent {
        MessageContent::Media {
            reference: crate::model::message::MediaReference {
                spoiler: false,
                kind,
                mime_type: String::new(),
                sealed: Default::default(),
                album: None,
                length: None,
            },
            caption: None,
            file_name: None,
            quoted: None,
        }
    }
    #[test]
    fn media_source_values_survive_replay_without_inventing_defaults() {
        for (tag, kind, key, field, labels) in [
            (
                3,
                MediaKind::Image,
                0xf8,
                "image_source",
                &[
                    "user_image",
                    "ai_generated",
                    "ai_modified",
                    "rasterized_text_status",
                ][..],
            ),
            (
                9,
                MediaKind::Video,
                0xf8,
                "video_source",
                &["user_video", "ai_generated"][..],
            ),
            (
                9,
                MediaKind::Video,
                0x98,
                "gif_attribution",
                &["none", "giphy", "tenor", "klipy"][..],
            ),
        ] {
            let m = media(kind);
            for (value, label) in labels.iter().enumerate() {
                let raw = [key, 1, value as u8];
                let d = decode(&nested(tag, &raw), &m).unwrap();
                let json = serde_json::to_value(&d).unwrap();
                assert_eq!(json[field], *label);
                assert_eq!(serde_json::from_value::<MediaDisplay>(json).unwrap(), *d);
            }
            assert!(decode(&nested(tag, &[key, 1, labels.len() as u8]), &m).is_none());
        }
    }
    #[test]
    fn video_note_attribution_is_independent_of_source_and_playback() {
        let m = media(MediaKind::Video);
        let raw = b"\xf8\x01\x02\x98\x01\x03\x40\x00";
        let d = decode(&nested(66, raw), &m).unwrap();
        assert!(d.video_source.is_none());
        assert_eq!(d.gif_playback, Some(false));
        assert_eq!(
            d.gif_attribution,
            Some(crate::model::message::GifAttribution::Klipy)
        );
        assert!(decode(&nested(66, &[raw.as_slice(), b"\xa0\x01\x01"].concat()), &m).is_none());
    }
    #[test]
    fn qr_field_is_image_only_and_fails_independently() {
        let m = media(MediaKind::Image);
        let raw = b"\x92\x02\x01X";
        assert!(decode(&nested(9, raw), &media(MediaKind::Video)).is_none());
        assert!(decode(&nested(3, &[raw.as_slice(), b"\xc8\x01\x01"].concat()), &m).is_none());
        for bad in [raw.repeat(2), nested(34, &[255]), nested(34, &[0; 4097])] {
            let body = [bad, nested(32, b"label")].concat();
            let d = decode(&nested(3, &body), &m).unwrap();
            assert_eq!(d.accessibility_label.as_deref(), Some("label"));
            assert!(d.image_qr.is_none());
        }
    }
    #[test]
    fn video_link_candidates_are_independent_and_exclude_view_once() {
        let m = media(MediaKind::Video);
        let url = "https://video.whatsapp.net/fixture";
        let mut raw = nested(30, b"bad");
        raw.extend(nested(33, url.as_bytes()));
        for tag in [9, 66] {
            let d = decode(&nested(tag, &raw), &m).unwrap();
            let links = d.video_links.unwrap();
            assert_eq!(links.metadata(|_| Some(true)), None);
            assert_eq!(links.dash_manifest(21, |_| Some(true)), Some(url));
            assert!(
                decode(
                    &nested(tag, &[raw.as_slice(), b"\xa0\x01\x01"].concat()),
                    &m
                )
                .is_none()
            );
        }
        raw.extend(nested(33, url.as_bytes()));
        assert!(decode(&nested(9, &raw), &m).is_none());
        let d = decode(&nested(9, &nested(30, url.as_bytes())), &m).unwrap();
        assert_eq!(d.video_links.unwrap().metadata(|_| Some(true)), Some(url));
    }
    #[test]
    fn partial_dimension_writes_after_event_replay() {
        use crate::model::dimensions::{DimensionContext, DimensionWrites};
        let ctx = DimensionContext {
            mode: 0,
            a06: false,
            chat_jid_type: 0,
        };
        for (tag, kind, key, label) in [
            (3, MediaKind::Image, 7, 32),
            (9, MediaKind::Video, 10, 26),
            (66, MediaKind::Video, 10, 26),
        ] {
            let m = media(kind);
            let mut body = nested(label, b"");
            assert!(decode(&nested(tag, &body), &m).is_none());
            body.extend_from_slice(&[key << 3, 9]);
            let d = decode(&nested(tag, &body), &m).unwrap();
            let d: MediaDisplay = serde_json::from_value(serde_json::to_value(d).unwrap()).unwrap();
            assert_eq!(
                (d.width, d.height, d.accessibility_label.as_deref()),
                (Some(9), None, None)
            );
            assert_eq!(
                d.dimension_writes(kind, ctx),
                DimensionWrites {
                    width: Some(9),
                    height: Some(0)
                }
            );
            for paired in [
                DimensionContext { a06: true, ..ctx },
                DimensionContext {
                    chat_jid_type: 21,
                    ..ctx
                },
            ] {
                assert_eq!(d.dimension_writes(kind, paired), DimensionWrites::default());
            }
            let d = decode(&nested(tag, &nested(label, b" ")), &m).unwrap();
            assert_eq!(d.accessibility_label.as_deref(), Some(" "));
        }
        let d = decode(&nested(7, b"\x90\x01\x05"), &media(MediaKind::Document)).unwrap();
        assert_eq!(d.thumbnail_height, Some(5));
        assert_eq!(
            d.dimension_writes(MediaKind::Document, ctx),
            DimensionWrites::default()
        );
    }
    #[test]
    fn document_title_counts_code_points_and_skips_empty_fields() {
        let m = media(MediaKind::Document);
        let title = "x".repeat(65535) + "😀";
        for suffix in ["", "z", "😀"] {
            assert_eq!(
                media_label(format!("{title}{suffix}")).as_deref(),
                Some(title.as_str())
            );
        }
        // The 64 KiB envelope limit applies before string projection.
        assert!(decode(&nested(7, &nested(3, title.as_bytes())), &m).is_none());
        let small = "😀".repeat(1000);
        let d = decode(&nested(7, &nested(3, small.as_bytes())), &m).unwrap();
        assert_eq!(d.title.as_deref(), Some(small.as_str()));
        assert!(decode(&nested(7, b"\x1a\x00"), &m).is_none());
        let d = decode(&nested(7, b"\x1a\x01 "), &m).unwrap();
        assert_eq!(d.title.as_deref(), Some(" "));
        let combining = "x".repeat(65535) + "e\u{301}";
        assert_eq!(media_label(combining).unwrap(), "x".repeat(65535) + "e");
    }
    #[test]
    fn audio_display_preserves_color_independently_of_waveform() {
        let m = media(MediaKind::Audio);
        for (len, expected) in [
            (0, None),
            (1, Some(1)),
            (192, Some(192)),
            (193, None),
            (257, None),
        ] {
            let mut raw = nested(19, &vec![42; len]);
            raw.extend_from_slice(b"\xa5\x01\x03\x02\x01\xff");
            let d = decode(&nested(8, &raw), &m).unwrap();
            assert_eq!(d.waveform_bytes, expected);
            assert_eq!(d.audio_background_argb, Some(0xff010203));
            assert_eq!(d.voice_note, None);
            let json = serde_json::to_value(&d).unwrap();
            assert!(!json.to_string().contains("42,42"));
            assert_eq!(serde_json::from_value::<MediaDisplay>(json).unwrap(), *d);
            raw.extend_from_slice(b"\xa8\x01\x01");
            assert!(decode(&nested(8, &raw), &m).is_none());
        }
        let zero = b"\xa5\x01\x00\x00\x00\x00";
        assert!(decode(&nested(8, zero), &m).is_none());
        let mut raw = nested(19, &[9]);
        raw.extend_from_slice(b"\x30\x01");
        let d = decode(&nested(8, &raw), &m).unwrap();
        assert_eq!(d.waveform_bytes, Some(1));
        assert_eq!(d.voice_note, Some(true));
        raw.extend_from_slice(&nested(19, &[8]));
        assert_eq!(decode(&nested(8, &raw), &m).unwrap().waveform_bytes, None);
    }
    #[test]
    fn media_display_timing_is_independent_of_clip_length() {
        // DiM.28 = explicit zero, .29 = 2^32 milliseconds.
        let timing = b"\xe0\x01\x00\xe8\x01\x80\x80\x80\x80\x10";
        for tag in [9, 66] {
            let d = decode(&nested(tag, timing), &media(MediaKind::Video)).unwrap();
            assert_eq!(d.seconds, None);
            assert_eq!(d.external_video_seconds, Some(0));
            assert_eq!(d.motion_photo_offset_ms, Some(1 << 32));
            let json = serde_json::to_value(&d).unwrap();
            assert_eq!(serde_json::from_value::<MediaDisplay>(json).unwrap(), *d);
            assert!(
                decode(
                    &nested(tag, &[timing.as_slice(), b"\xa0\x01\x01"].concat()),
                    &media(MediaKind::Video)
                )
                .is_none()
            );
        }
        assert!(decode(&nested(3, timing), &media(MediaKind::Image)).is_none());
    }
    #[test]
    fn media_display_refuses_only_invalid_scans() {
        let mut body = nested(32, b"label");
        body.extend(nested(21, &[1; 20]));
        body.extend(nested(22, &[1, 0]));
        let d = decode(&nested(3, &body), &media(MediaKind::Image)).unwrap();
        assert!(d.progressive.is_none());
        assert_eq!(d.accessibility_label.as_deref(), Some("label"));
    }
    #[test]
    fn media_display_literal_fields_and_view_once() {
        for (tag, kind, raw, once) in [
            (
                3,
                MediaKind::Image,
                b"\x30\x07\x38\x08\x82\x02\x01A".as_slice(),
                b"\xc8\x01\x01".as_slice(),
            ),
            (
                8,
                MediaKind::Audio,
                b"\x28\x00\x30\x01\xb2\x01\x01A",
                b"\xa8\x01\x01",
            ),
            (
                9,
                MediaKind::Video,
                b"\x28\x06\x40\x00\x48\x07\x50\x08\xd2\x01\x01A",
                b"\xa0\x01\x01",
            ),
            (
                66,
                MediaKind::Video,
                b"\x28\x06\x40\x00\x48\x07\x50\x08\xd2\x01\x01A",
                b"\xa0\x01\x01",
            ),
        ] {
            let m = media(kind);
            let payload = nested(tag, raw);
            let d = decode(&payload, &m).unwrap();
            assert_eq!(d.accessibility_label.as_deref(), Some("A"));
            if tag == 8 {
                assert_eq!((d.seconds, d.voice_note), (Some(0), Some(true)));
            } else {
                assert_eq!((d.width, d.height), (Some(8), Some(7)));
                if tag != 3 {
                    assert_eq!((d.seconds, d.gif_playback), (Some(6), Some(false)))
                }
            }
            assert!(decode(&nested(tag, &[raw, once].concat()), &m).is_none());
            assert!(decode(&nested(37, &nested(1, &payload)), &m).is_none());
            assert!(decode(&payload.repeat(2), &m).is_none());
        }
    }
    #[test]
    fn media_display_document_wrapper_and_malformed_labels() {
        let m = media(MediaKind::Document);
        let raw=b"\x1a\x01T\x30\x03\x60\x00\x82\x01\x03\xff\xd8\xff\x90\x01\x05\x98\x01\x06\xaa\x01\x01A";
        let payload = nested(7, raw);
        let d = decode(&payload, &m).unwrap();
        assert_eq!(d.title.as_deref(), Some("T"));
        assert_eq!(d.accessibility_label.as_deref(), Some("A"));
        assert_eq!((d.page_count, d.contact_vcard), (Some(3), Some(false)));
        assert_eq!((d.thumbnail_height, d.thumbnail_width), (Some(5), Some(6)));
        assert!(d.thumbnail.is_some());
        assert_eq!(decode(&nested(53, &nested(1, &payload)), &m).unwrap(), d);
        let bad = decode(&nested(7, &[raw.as_slice(), b"\xaa\x01\x01B"].concat()), &m).unwrap();
        assert!(bad.accessibility_label.is_none());
        assert_eq!(bad.title, d.title);
        assert!(decode(&nested(7, b"\xaa\x01\x01\xff"), &m).is_none());
        assert!(decode(&nested(7, &nested(16, &vec![0; 65537])), &m).is_none());
    }
}
