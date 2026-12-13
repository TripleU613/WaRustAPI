//! Ordinary incoming and synchronized own-device media retrieval. View-once content never enters
//! this replayable path. APK 37.71 BZD/BZ0/BZC schemas and 1qB image/audio key domains.
use crate::{
    Error, Result,
    registration::request::LabRegistrationConfig,
    store::{ProtocolStore, ReadTx, Table},
};
use prost::Message;
use sha2::{Digest, Sha256};
use zeroize::{Zeroize, Zeroizing};

/// Supported ordinary attachment kinds. JSON names are snake_case
/// (`voice_note`, `video_note`); CLI text output prints the variant name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    /// Image, not view-once.
    Image,
    /// Ogg/Opus push-to-talk audio, not view-once.
    VoiceNote,
    /// Ordinary non-PTT audio, distinct from a recorded voice note.
    Audio,
    /// Ordinary WebP sticker (including animated WebP).
    Sticker,
    /// Android WAS sticker. Export only, without animation playback.
    LottieSticker,
    /// Ordinary MP4 video.
    Video,
    /// MP4 push-to-video note; preserves its distinct inbox selector kind.
    VideoNote,
    /// Ordinary document; CLI uses explicit plaintext export.
    Document,
}
/// Redacted local attachment selector. Contains no phone, URL or media key.
#[derive(Debug, Clone, serde::Serialize)]
pub struct MediaEntry {
    /// Stable SHA-256 selector for the encrypted inbox record: the digest of
    /// its key `received:{chat}:{message id}` (or `received-own:…`), so it is
    /// not reversible to the chat without the message ID.
    pub id: String,
    /// Conceal this attachment until an explicit reveal.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub spoiler: bool,
    /// Attachment kind.
    pub kind: MediaKind,
    /// Advertised plaintext length.
    pub bytes: u64,
    /// Declared sticker attributes, omitted when no attributes were supplied.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sticker: Option<StickerAttributes>,
    /// Declared audio display metadata, without raw waveform samples.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio: Option<AudioAttributes>,
}

/// Redacted Android audio metadata for ordinary files and voice notes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize)]
pub struct AudioAttributes {
    /// Declared duration, independent of decoded playback length.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seconds: Option<u32>,
    /// Number of retained waveform bytes (1 through 192).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waveform_bytes: Option<usize>,
    /// Nonzero Android ARGB bit pattern.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_argb: Option<u32>,
}

/// Sender declarations only. No frame decoding or classification is implied.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize)]
pub struct StickerAttributes {
    /// Declared pixel height.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    /// Declared pixel width.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    /// Animation flag.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub animated: Option<bool>,
    /// Avatar sticker flag.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<bool>,
    /// AI sticker flag.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ai: Option<bool>,
    /// Embedded sound metadata only. Never a second download selector.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio: Option<StickerAudio>,
}

/// Declared sound properties on an ordinary sticker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct StickerAudio {
    /// Declared file length.
    pub bytes: u64,
    /// Duration when present in the audio message.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seconds: Option<u32>,
    /// APK suffix selected by the exact MIME match.
    pub format: &'static str,
}
// Pinned43.72 DiL.dynamicMethod and EwA.A03 confirm the core field mapping.
// See docs/protocol/apk/2.26.43.72-media-image-ingress; full HTTP parity remains open.
#[derive(Message)]
struct Image {
    #[prost(string, tag = "1")]
    url: String,
    #[prost(string, tag = "2")]
    mime: String,
    #[prost(bytes = "vec", tag = "4")]
    hash: Vec<u8>,
    #[prost(uint64, tag = "5")]
    length: u64,
    #[prost(bytes = "vec", tag = "8")]
    key: Vec<u8>,
    #[prost(bytes = "vec", tag = "9")]
    enc_hash: Vec<u8>,
    #[prost(bool, tag = "25")]
    once: bool,
}
#[derive(Message)]
struct Audio {
    #[prost(string, tag = "1")]
    url: String,
    #[prost(string, tag = "2")]
    mime: String,
    #[prost(bytes = "vec", tag = "3")]
    hash: Vec<u8>,
    #[prost(uint64, tag = "4")]
    length: u64,
    // 2.26.43.72 Dhn.dynamicMethod 00ba, also used in Di4.audio.
    #[prost(uint32, optional, tag = "5")]
    seconds: Option<u32>,
    #[prost(string, tag = "9")]
    direct_path: String,
    #[prost(bool, tag = "6")]
    ptt: bool,
    #[prost(bytes = "vec", tag = "7")]
    key: Vec<u8>,
    #[prost(bytes = "vec", tag = "8")]
    enc_hash: Vec<u8>,
    // APK 2.26.43.72 Dhn.dynamicMethod 00ba, presence bits 12 and 13.
    #[prost(bytes = "vec", tag = "19")]
    waveform: Vec<u8>,
    #[prost(fixed32, optional, tag = "20")]
    background_argb: Option<u32>,
    #[prost(bool, tag = "21")]
    once: bool,
}

#[derive(Default)]
struct AudioDisplay {
    attributes: AudioAttributes,
    waveform: Option<Zeroizing<Vec<u8>>>,
}

impl AudioDisplay {
    fn summary(&self) -> Option<AudioAttributes> {
        (self.attributes != AudioAttributes::default()).then_some(self.attributes)
    }
}

/// Apply Android's audio display setters to a prepared audio message (DiW.8).
/// Waveforms outside 1..=192 bytes and zero colors leave existing values
/// unchanged. This neither uploads audio nor selects a status audience.
pub fn audio_display_payload(
    payload: &[u8],
    waveform: &[u8],
    background_argb: u32,
) -> Result<Vec<u8>> {
    use super::quotes::field;
    use prost::encoding::{DecodeContext, bytes::encode, decode_key, skip_field};
    let bad = || Error::invalid("audio", "invalid or oversized audio display payload");
    let tags = crate::signal::payload_fields(payload)?;
    if !matches!(tags.as_slice(), [8] | [35, 8] | [8, 35]) {
        return Err(bad());
    }
    let context = if tags.contains(&35) {
        Some(field(payload, 35).ok_or_else(bad)?)
    } else {
        None
    };
    let mut raw = field(payload, 8).ok_or_else(bad)?;
    // Check the known Dhn wire types before preserving the remaining fields.
    let mut checked = Audio::decode(raw).map_err(|_| bad())?;
    checked.key.zeroize();
    checked.waveform.zeroize();
    // Android 2.26.43.72 FYS.AEU 01cc..01fe, FWg.AEV 038e..03c2.
    let set_wave = (1..=192).contains(&waveform.len());
    let mut body = Zeroizing::new(Vec::with_capacity(raw.len() + 202));
    let mut seen = [false; 2];
    while !raw.is_empty() {
        let start = raw;
        let (n, w) = decode_key(&mut raw).map_err(|_| bad())?;
        skip_field(w, n, &mut raw, DecodeContext::default()).map_err(|_| bad())?;
        // Keep view-once content outside the ordinary builder.
        if n == 21
            || ((19..=20).contains(&n) && std::mem::replace(&mut seen[(n - 19) as usize], true))
        {
            return Err(bad());
        }
        if !(n == 19 && set_wave || n == 20 && background_argb != 0) {
            body.extend_from_slice(&start[..start.len() - raw.len()]);
        }
    }
    // DWC.A04 and DWC.A00 set Dhn presence bits 12 and 13.
    if set_wave {
        let samples = Zeroizing::new(waveform.to_vec());
        encode(19, &*samples, &mut *body);
    }
    if background_argb != 0 {
        prost::encoding::fixed32::encode(20, &background_argb, &mut *body);
    }
    let mut out = Vec::new();
    encode(8, &*body, &mut out);
    if let Some(c) = context {
        encode(35, &c.to_vec(), &mut out);
    }
    if out.len() > 65536 {
        out.zeroize();
        return Err(bad());
    }
    Ok(out)
}

impl Audio {
    fn display(&mut self) -> AudioDisplay {
        // Etl.A00 0022..0090, 019a..01a6. The null waveform path jumps
        // back to the color check. A color alone can create AQa.
        let bytes = Zeroizing::new(std::mem::take(&mut self.waveform));
        let waveform = (1..=192).contains(&bytes.len()).then_some(bytes);
        AudioDisplay {
            attributes: AudioAttributes {
                seconds: self.seconds,
                waveform_bytes: waveform.as_ref().map(|w| w.len()),
                background_argb: self.background_argb.filter(|v| *v != 0),
            },
            waveform,
        }
    }
}
// APK 2.26.37.71 BZC.dynamicMethod 00de..00ec; names assembled by
// 6al.A1W and Ayq.A11. Sticker hashes/key use 2/3/4, unlike ImageMessage.
#[derive(Message)]
struct Sticker {
    #[prost(string, tag = "1")]
    url: String,
    #[prost(bytes = "vec", tag = "2")]
    hash: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    enc_hash: Vec<u8>,
    #[prost(bytes = "vec", tag = "4")]
    key: Vec<u8>,
    #[prost(string, tag = "5")]
    mime: String,
    // 2.26.43.72 Di4.dynamicMethod slots 8,9,15,19,20 and descriptor
    // at 0144. Preserve presence even for zero dimensions and false flags.
    #[prost(uint32, optional, tag = "6")]
    height: Option<u32>,
    #[prost(uint32, optional, tag = "7")]
    width: Option<u32>,
    #[prost(bool, optional, tag = "13")]
    animated: Option<bool>,
    #[prost(bool, optional, tag = "19")]
    avatar: Option<bool>,
    #[prost(bool, optional, tag = "20")]
    ai: Option<bool>,
    #[prost(uint64, tag = "9")]
    length: u64,
    #[prost(bool, tag = "21")]
    lottie: bool,
    // Di4.dynamicMethod 0138..0148, FPx.A00 0348..0358. Only one
    // member exists in this build's audio oneof.
    #[prost(message, optional, tag = "26")]
    audio: Option<Audio>,
}

// 2.26.43.72 FPx.A00 0450..04f2, fresh non-channel shape only.
// This does not authorize retrieval, infer the feature gate or require PTT.
fn sticker_audio(a: &Audio) -> Option<StickerAudio> {
    if a.once
        || a.key.len() != 32
        || (a.url.is_empty() && a.direct_path.is_empty())
        || !matches!(a.hash.len(), 0 | 32)
        || !matches!(a.enc_hash.len(), 0 | 32)
        || a.length == 0
        || a.length > i64::MAX as u64
    {
        return None;
    }
    // 0jZ.A08 uses String.equals and returns these literal suffixes.
    let format = audio_format(&a.mime)?;
    Some(StickerAudio {
        bytes: a.length,
        seconds: a.seconds,
        format,
    })
}

// APK 2.26.43.72 Etl.A00 and FPx.A00 both use 0jZ.A08.
fn audio_format(mime: &str) -> Option<&'static str> {
    Some(match mime {
        "audio/aac" => "aac",
        "audio/mp4" => "m4a",
        "audio/amr" => "amr",
        "audio/mpeg" => "mp3",
        "audio/ogg; codecs=opus" => "opus",
        _ => return None,
    })
}
// APK 2.26.37.71 BZE.dynamicMethod 01a4..01b2 plus Ayq.A12:
// videoMessage and ptvMessage share this schema; viewOnce is wire field 20.
// Pinned43.72 DiM/F1B confirms the core video tags; current PTV dispatch is separate.
// See docs/protocol/apk/2.26.43.72-media-video-ingress.
#[derive(Message)]
struct Video {
    #[prost(string, tag = "1")]
    url: String,
    #[prost(string, tag = "2")]
    mime: String,
    #[prost(bytes = "vec", tag = "3")]
    hash: Vec<u8>,
    #[prost(uint64, tag = "4")]
    length: u64,
    #[prost(bytes = "vec", tag = "6")]
    key: Vec<u8>,
    #[prost(bytes = "vec", tag = "11")]
    enc_hash: Vec<u8>,
    #[prost(bool, tag = "20")]
    once: bool,
}
// APK 37.71 BZB.dynamicMethod 011e..012c, with Ayp.A1K name helper:
// DocumentMessage tags differ from image/video; caption=20, fileName=8.
// Pinned43.72 Di0/Eel confirms the core tags; native parser permits zero size.
// Keep tag presence distinct from a declared empty file; see
// docs/protocol/apk/2.26.43.72-media-document-ingress.
#[derive(Message)]
struct Document {
    #[prost(string, tag = "1")]
    url: String,
    #[prost(string, tag = "2")]
    mime: String,
    #[prost(bytes = "vec", tag = "4")]
    hash: Vec<u8>,
    #[prost(uint64, optional, tag = "5")]
    length: Option<u64>,
    #[prost(bytes = "vec", tag = "7")]
    key: Vec<u8>,
    #[prost(bytes = "vec", tag = "9")]
    enc_hash: Vec<u8>,
}
#[derive(Message)]
struct Envelope {
    // BZc Message descriptor: documentMessage=7, type BZB.
    #[prost(message, optional, tag = "7")]
    document: Option<Document>,
    #[prost(message, optional, tag = "3")]
    image: Option<Image>,
    #[prost(message, optional, tag = "8")]
    audio: Option<Audio>,
    // APK 2.26.37.71 BZc Message descriptor: stickerMessage=26.
    #[prost(message, optional, tag = "26")]
    sticker: Option<Sticker>,
    // APK 2.26.37.71 BZc: videoMessage=9, ptvMessage=66; both BZE.
    #[prost(message, optional, tag = "9")]
    video: Option<Video>,
    #[prost(message, optional, tag = "66")]
    ptv: Option<Video>,
    #[prost(bytes = "vec", optional, tag = "37")]
    once: Option<Vec<u8>>,
    #[prost(bytes = "vec", optional, tag = "55")]
    once_v2: Option<Vec<u8>>,
    #[prost(bytes = "vec", optional, tag = "59")]
    once_ext: Option<Vec<u8>>,
}
struct Descriptor {
    spoiler: bool,
    audio: AudioDisplay,
    sticker: Option<StickerAttributes>,
    kind: MediaKind,
    url: String,
    mime: String,
    hash: Vec<u8>,
    key: Vec<u8>,
    enc_hash: Vec<u8>,
    length: u64,
}
impl Drop for Descriptor {
    fn drop(&mut self) {
        self.key.zeroize();
        self.url.zeroize();
    }
}
fn bad(reason: &'static str) -> Error {
    Error::invalid("media", reason)
}
#[derive(Message)]
struct RawEnvelope {
    #[prost(bytes = "vec", optional, tag = "7")]
    document: Option<Vec<u8>>,
    #[prost(bytes = "vec", optional, tag = "3")]
    image: Option<Vec<u8>>,
    #[prost(bytes = "vec", optional, tag = "8")]
    audio: Option<Vec<u8>>,
    #[prost(bytes = "vec", optional, tag = "26")]
    sticker: Option<Vec<u8>>,
    #[prost(bytes = "vec", optional, tag = "9")]
    video: Option<Vec<u8>>,
    #[prost(bytes = "vec", optional, tag = "66")]
    ptv: Option<Vec<u8>>,
}
#[derive(Message)]
struct ContextOnly {
    #[prost(message, optional, tag = "17")]
    context: Option<MediaContext>,
}
// contextInfo=17 (2.26.37.71 BZD/BZ0 contextInfo_, type BZL; BWp/BWZ/BWx are
// another release's names), stanzaId=1, participant=2, quotedMessage=3,
// expiration=25 (the same fields text replies use).
// Keep quote detection separate from expiry enforcement.
#[derive(Message)]
struct MediaContext {
    // 2.26.43.72 DiB.dynamicMethod field 63. F2g.A05 29ee.
    #[prost(bool, tag = "63")]
    question: bool,
    // 2.26.43.72 DiB.dynamicMethod field 73. F2g.A05 2a1a, EfR.A01 007e.
    #[prost(bool, tag = "73")]
    spoiler: bool,
    #[prost(string, optional, tag = "1")]
    stanza: Option<String>,
    #[prost(string, optional, tag = "2")]
    participant: Option<String>,
    #[prost(bytes = "vec", optional, tag = "3")]
    quoted: Option<Vec<u8>>,
    #[prost(uint32, optional, tag = "25")]
    expiration: Option<u32>,
}
fn media_context(payload: &[u8]) -> Result<Option<MediaContext>> {
    let raw = RawEnvelope::decode(payload).map_err(|_| bad("invalid media envelope"))?;
    let Some(nested) = raw
        .image
        .or(raw.audio)
        .or(raw.sticker)
        .or(raw.video)
        .or(raw.ptv)
        .or(raw.document)
    else {
        return Ok(None);
    };
    Ok(ContextOnly::decode(nested.as_slice())
        .map_err(|_| bad("invalid media context"))?
        .context)
}

fn unexpired(tx: &ReadTx<'_>, record: &serde_json::Value, duration: u32) -> Result<bool> {
    let wire: Option<Vec<u8>> = if !record["route"].is_null() {
        Some(
            serde_json::from_value(record["route"].clone())
                .map_err(|_| bad("invalid saved route"))?,
        )
    } else if let Ok(capture) = serde_json::from_value::<Vec<u8>>(record["capture"].clone()) {
        tx.get_json(Table::Checkpoints, &capture, 1)?
    } else {
        None
    };
    let Some(wire) = wire else {
        return Ok(false);
    };
    let limits = crate::profile::Limits::default();
    let raw = crate::binary::unpack_frame_payload(&wire, &limits)?;
    let node = crate::binary::Decoder::new(
        &raw,
        crate::binary::TokenDictionary::comparison_2_26_37_71(),
        &limits,
    )
    .decode_node()?;
    // Same explicit APK CgC.A01 timestamp as event projection. Unknown historical
    // time must not gain a current-clock fallback here; see message-timestamps.md.
    let sent = super::inbox_events::stanza_timestamp(&node).map(|time| time.0);
    Ok(sent.is_some_and(|sent| {
        sent.saturating_add(i64::from(duration) * 1000) > crate::model::time::Timestamp::now().0
    }))
}
fn descriptor(bytes: &[u8]) -> Result<Option<Descriptor>> {
    if bytes.len() > 65536 {
        return Err(bad("message exceeds descriptor bound"));
    }
    let e = Envelope::decode(bytes).map_err(|_| bad("invalid media protobuf"))?;
    if e.once.is_some() || e.once_v2.is_some() || e.once_ext.is_some() {
        return Ok(None);
    }
    if [
        e.image.is_some(),
        e.audio.is_some(),
        e.sticker.is_some(),
        e.video.is_some(),
        e.ptv.is_some(),
        e.document.is_some(),
    ]
    .into_iter()
    .filter(|present| *present)
    .count()
        > 1
    {
        return Err(bad("ambiguous media message"));
    }
    let video_kind = if e.ptv.is_some() {
        MediaKind::VideoNote
    } else {
        MediaKind::Video
    };
    let d = if let Some(i) = e.image {
        if i.once || !supported_mime(MediaKind::Image, &i.mime) {
            return Ok(None);
        }
        Descriptor {
            spoiler: false,
            audio: AudioDisplay::default(),
            sticker: None,
            kind: MediaKind::Image,
            url: i.url,
            mime: i.mime,
            hash: i.hash,
            key: i.key,
            enc_hash: i.enc_hash,
            length: i.length,
        }
    } else if let Some(mut a) = e.audio {
        // APK 2.26.43.72 FPQ.CR7 excludes view-once. DDS.A07 0144..0162
        // classifies Dhn.ptt=false as ordinary audio, including absent PTT.
        let kind = if a.ptt {
            MediaKind::VoiceNote
        } else {
            MediaKind::Audio
        };
        if a.once || !supported_mime(kind, &a.mime) {
            return Ok(None);
        }
        Descriptor {
            spoiler: false,
            audio: a.display(),
            sticker: None,
            kind,
            url: a.url,
            mime: a.mime,
            hash: a.hash,
            key: a.key,
            enc_hash: a.enc_hash,
            length: a.length,
        }
    } else if let Some(v) = e.video.or(e.ptv) {
        if v.once || !supported_mime(video_kind, &v.mime) {
            return Ok(None);
        }
        Descriptor {
            spoiler: false,
            audio: AudioDisplay::default(),
            sticker: None,
            kind: video_kind,
            url: v.url,
            mime: v.mime,
            hash: v.hash,
            key: v.key,
            enc_hash: v.enc_hash,
            length: v.length,
        }
    } else if let Some(doc) = e.document {
        Descriptor {
            spoiler: false,
            audio: AudioDisplay::default(),
            sticker: None,
            kind: MediaKind::Document,
            url: doc.url,
            mime: doc.mime,
            hash: doc.hash,
            key: doc.key,
            enc_hash: doc.enc_hash,
            length: doc
                .length
                .ok_or_else(|| bad("missing document file length"))?,
        }
    } else if let Some(s) = e.sticker {
        // Pinned43.72 FPx.A00 compares the whole non-Lottie WebP MIME
        // case-insensitively. Parameters/whitespace cannot authorize retrieval.
        // ASCII MIME scope; full Java Unicode case folding is not claimed.
        // See docs/protocol/apk/2.26.43.72-media-sticker-ingress.
        let kind = if s.lottie {
            MediaKind::LottieSticker
        } else {
            MediaKind::Sticker
        };
        if !supported_mime(kind, &s.mime) {
            return Ok(None);
        }
        let attributes = StickerAttributes {
            height: s.height,
            width: s.width,
            animated: s.animated,
            avatar: s.avatar,
            ai: s.ai,
            audio: s.audio.as_ref().and_then(sticker_audio),
        };
        Descriptor {
            spoiler: false,
            audio: AudioDisplay::default(),
            sticker: (attributes != StickerAttributes::default()).then_some(attributes),
            kind,
            url: s.url,
            mime: s.mime,
            hash: s.hash,
            key: s.key,
            enc_hash: s.enc_hash,
            length: s.length,
        }
    } else {
        return Ok(None);
    };
    // An empty document has a known plaintext digest before any download.
    if (d.length == 0 && (d.kind != MediaKind::Document || d.hash != Sha256::digest([]).as_slice()))
        || d.length > 8 * 1024 * 1024
        || d.key.len() != 32
        || d.hash.len() != 32
        || d.enc_hash.len() != 32
    {
        return Err(bad("invalid bounded media descriptor"));
    }
    Ok(Some(d))
}
type Candidate = (Vec<u8>, Descriptor, Zeroizing<Vec<u8>>);

// APK 2.26.43.72 F44.A0U 1d38 -> A0D -> A0E -> DBc.A0x.
// Borrow the inner DiW without copying its keys. The original inbox row
// remains the sole selector and expiry authority. Never recurse into wrappers.
fn wrapped_body(payload: &[u8], wrapper: u32, body: u32) -> Option<&[u8]> {
    if payload.len() > 65536 {
        return None;
    }
    use prost::encoding::{DecodeContext, WireType, decode_key, decode_varint, skip_field};
    fn single(mut bytes: &[u8], expected: u32, allow_context: bool) -> Option<&[u8]> {
        let mut result = None;
        let mut context_seen = false;
        while !bytes.is_empty() {
            let (tag, wire) = decode_key(&mut bytes).ok()?;
            if wire != WireType::LengthDelimited {
                return None;
            }
            if allow_context && tag == 35 && !context_seen {
                context_seen = true;
                skip_field(wire, tag, &mut bytes, DecodeContext::default()).ok()?;
                continue;
            }
            if tag != expected || result.is_some() {
                return None;
            }
            let n = usize::try_from(decode_varint(&mut bytes).ok()?).ok()?;
            let (value, rest) = bytes.split_at_checked(n)?;
            result = Some(value);
            bytes = rest;
        }
        result
    }
    // DXv.dynamicMethod 003e declares message at field 1.
    let inner = single(single(payload, wrapper, true)?, 1, false)?;
    single(inner, body, true)?;
    Some(inner)
}

fn cover_image(payload: &[u8]) -> Option<&[u8]> {
    wrapped_body(payload, 85, 3)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AttachmentRole {
    Ordinary,
    EventCover,
    PollOption,
    Question,
    QuestionReply,
    Spoiler,
}

/// Normalize exactly one Android wrapper for journal and cache lookup alike.
pub(super) fn ordinary_body(payload: &[u8]) -> Result<Option<(&[u8], AttachmentRole)>> {
    let fields = crate::signal::direct::payload_fields(payload)?;
    let Some((inner, role)) = unwrap_attachment(payload, &fields)? else {
        return Ok(None);
    };
    // A wrapper must not hide a context spoiler from the cache or journal.
    // F2g.A05 2a28 assigns the same flag used by 27O.A00 for DiW.118.
    // Check before prost can merge two media roots and let a later
    // unmarked item erase the first item's concealment flag.
    let roots = fields
        .iter()
        .filter(|f| matches!(f, 3 | 7 | 8 | 9 | 26 | 66))
        .count();
    if roots > 1 {
        return Ok(None);
    }
    if role == AttachmentRole::Spoiler || (inner.len() == payload.len() && roots == 0) {
        return Ok(Some((inner, role)));
    }
    let Some(context) = media_context(inner)? else {
        return Ok(Some((inner, role)));
    };
    if !context.spoiler {
        if !context.question
            || matches!(
                role,
                AttachmentRole::Question | AttachmentRole::QuestionReply
            )
        {
            return Ok(Some((inner, role)));
        }
        // No combined cover/poll/question role. Accept the same media roots
        // as FQH.C9d and reject ambiguous references in both cache and inbox.
        return Ok(matches!(
            fields.as_slice(),
            [3 | 8 | 9 | 66] | [35, 3 | 8 | 9 | 66] | [3 | 8 | 9 | 66, 35]
        )
        .then_some((inner, AttachmentRole::Question)));
    }
    // Other roles have no concealed representation in the event schema.
    if role != AttachmentRole::Ordinary
        || !matches!(
            fields.as_slice(),
            [3 | 8 | 9] | [3 | 8 | 9, 35] | [35, 3 | 8 | 9]
        )
    {
        return Ok(None);
    }
    Ok(Some((inner, AttachmentRole::Spoiler)))
}

fn unwrap_attachment<'a>(
    payload: &'a [u8],
    fields: &[u32],
) -> Result<Option<(&'a [u8], AttachmentRole)>> {
    // 2.26.43.72 FQH.C9d and FQG.C9d. F44.A0U ties their presence
    // masks to image, audio, video and PTV. See docs/protocol/questions.md.
    for (tag, role) in [
        (101, AttachmentRole::Question),
        (106, AttachmentRole::QuestionReply),
    ] {
        if fields.contains(&tag) {
            return Ok([3, 8, 9, 66]
                .into_iter()
                .find_map(|body| wrapped_body(payload, tag, body))
                .map(|inner| (inner, role)));
        }
    }
    // Android 2.26.43.72 Exd.A01 and FR3.C9h, DiW.118 -> DXv.message.
    // A single image or video only. Descriptor checks still reject view-once flags.
    if fields.contains(&118) {
        return Ok(wrapped_body(payload, 118, 3)
            .or_else(|| wrapped_body(payload, 118, 9))
            .map(|inner| (inner, AttachmentRole::Spoiler)));
    }
    // Android 2.26.43.72 FOs.CR7 0064..0090 -> DXv.message -> DiW.imageMessage.
    if fields.contains(&90) {
        return Ok(wrapped_body(payload, 90, 3).map(|inner| (inner, AttachmentRole::PollOption)));
    }
    if fields.contains(&85) {
        return Ok(cover_image(payload).map(|inner| (inner, AttachmentRole::EventCover)));
    }
    // 2.26.43.72 FOt.CR7 007e..009a, FPx.CR7 003a..0084.
    if fields.contains(&53) {
        return Ok(wrapped_body(payload, 53, 7).map(|inner| (inner, AttachmentRole::Ordinary)));
    }
    if fields.contains(&74) {
        let Some(inner) = wrapped_body(payload, 74, 26) else {
            return Ok(None);
        };
        // A WebP embedded under the Lottie wrapper is ambiguous.
        // Inspect just the Di4 flag here, without copying media keys.
        #[derive(Message)]
        struct StickerFlag {
            #[prost(bool, tag = "21")]
            lottie: bool,
        }
        #[derive(Message)]
        struct FlagEnvelope {
            #[prost(message, optional, tag = "26")]
            sticker: Option<StickerFlag>,
        }
        if !FlagEnvelope::decode(inner)
            .ok()
            .and_then(|e| e.sticker)
            .is_some_and(|s| s.lottie)
        {
            return Ok(None);
        }
        return Ok(Some((inner, AttachmentRole::Ordinary)));
    }
    Ok(Some((payload, AttachmentRole::Ordinary)))
}

fn candidate_descriptor(tx: &ReadTx<'_>, key: &[u8], bytes: &[u8]) -> Result<Option<Descriptor>> {
    let mut record: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|_| bad("invalid inbox record"))?;
    if record["status"] != "decrypted" {
        return Ok(None);
    }
    let plain: Zeroizing<Vec<u8>> = serde_json::from_value(record["protobuf"].take())
        .map_err(|_| bad("invalid protobuf record"))?;
    let plain = if let Some(suffix) = key.strip_prefix(b"received-own:") {
        let chat = std::str::from_utf8(suffix)
            .ok()
            .and_then(|s| s.split_once(':'))
            .and_then(|(chat, _)| crate::model::jid::Jid::parse(chat).ok())
            .ok_or_else(|| bad("invalid synchronized media chat"))?;
        super::own_device::payload(&plain, &chat)
            .ok_or_else(|| bad("invalid synchronized media wrapper"))?
    } else {
        plain
    };
    let Some((payload, role)) = ordinary_body(&plain)? else {
        return Ok(None);
    };
    if let Some(mut d) = descriptor(payload)? {
        d.spoiler = role == AttachmentRole::Spoiler;
        if let Some(duration) = media_context(payload)?
            .and_then(|c| c.expiration)
            .filter(|v| *v != 0)
            && !unexpired(tx, &record, duration)?
        {
            return Ok(None);
        }
        return Ok(Some(d));
    }
    Ok(None)
}

fn map_candidates<T>(
    store: &ProtocolStore,
    selector: Option<&str>,
    mut project: impl FnMut(&[u8], Descriptor, Zeroizing<Vec<u8>>) -> Result<T>,
) -> Result<Vec<T>> {
    store.read(|tx| {
        let mut out = Vec::new();
        // These prefixes are in physical key order, as in the original full-table scan.
        for prefix in [b"received-own:".as_slice(), b"received:"] {
            tx.visit_checkpoint_keys(prefix, |key| {
                if selector.is_some_and(|id| hex::encode(Sha256::digest(key)) != id) {
                    return Ok(());
                }
                let bytes = Zeroizing::new(
                    tx.get(Table::Checkpoints, key, 1)?
                        .ok_or_else(|| bad("missing inbox record"))?,
                );
                if let Some(d) = candidate_descriptor(tx, key, &bytes)? {
                    out.push(project(key, d, bytes)?);
                }
                Ok(())
            })?;
        }
        Ok(out)
    })
}

fn selected_candidate(store: &ProtocolStore, id: &str) -> Result<Option<Candidate>> {
    Ok(map_candidates(store, Some(id), |key, d, bytes| {
        Ok((key.to_vec(), d, bytes))
    })?
    .pop())
}

/// List ordinary attachments without opening, exporting, or contacting a server.
pub fn list(store: &ProtocolStore) -> Result<Vec<MediaEntry>> {
    map_candidates(store, None, |key, d, _| {
        Ok(MediaEntry {
            spoiler: d.spoiler,
            id: hex::encode(Sha256::digest(key)),
            kind: d.kind,
            bytes: d.length,
            sticker: d.sticker,
            audio: d.audio.summary(),
        })
    })
}

const REFERENCE_BINDING: &[u8] = b"incoming-ordinary-media-v1";

/// Test-only access to the ordinary-media seal binding, so receive regressions
/// can prove an edited caption still resolves the original attachment.
#[cfg(test)]
pub(super) fn reference_binding() -> &'static [u8] {
    REFERENCE_BINDING
}

pub(super) struct MediaCaption {
    pub(super) kind: i32,
    pub(super) caption: Option<String>,
}

// 152/16P clone original media; document A0w/A0x is caption, not filename.
pub(super) fn caption_fields(payload: &[u8]) -> Result<Option<MediaCaption>> {
    let fields = crate::signal::direct::payload_fields(payload)?;
    if fields.iter().any(|f| !matches!(f, 3 | 7 | 9 | 35))
        || fields.iter().filter(|&&f| matches!(f, 3 | 7 | 9)).count() != 1
    {
        return Ok(None);
    }
    #[derive(Message)]
    struct ImageCaption {
        #[prost(string, optional, tag = "3")]
        caption: Option<String>,
        #[prost(bool, tag = "25")]
        once: bool,
    }
    #[derive(Message)]
    struct VideoCaption {
        #[prost(string, optional, tag = "7")]
        caption: Option<String>,
        #[prost(bool, tag = "8")]
        gif: bool,
        #[prost(bool, tag = "20")]
        once: bool,
    }
    #[derive(Message)]
    struct DocumentCaption {
        #[prost(string, optional, tag = "20")]
        caption: Option<String>,
    }
    let raw = RawEnvelope::decode(payload).map_err(|_| bad("invalid caption envelope"))?;
    let (kind, caption, once) = if let Some(image) = raw.image {
        let nested = Zeroizing::new(image);
        let labels =
            ImageCaption::decode(nested.as_slice()).map_err(|_| bad("invalid image caption"))?;
        (1, labels.caption, labels.once)
    } else if let Some(video) = raw.video {
        let nested = Zeroizing::new(video);
        let labels =
            VideoCaption::decode(nested.as_slice()).map_err(|_| bad("invalid video caption"))?;
        (if labels.gif { 13 } else { 3 }, labels.caption, labels.once)
    } else if let Some(document) = raw.document {
        let nested = Zeroizing::new(document);
        let labels = DocumentCaption::decode(nested.as_slice())
            .map_err(|_| bad("invalid document caption"))?;
        (9, labels.caption, false)
    } else {
        return Ok(None);
    };
    // shortcut: quoted/expiring edits need their native context lifecycle before projection.
    if once
        || media_context(payload)?.is_some_and(|c| {
            c.spoiler
                || c.question
                || c.stanza.is_some()
                || c.quoted.is_some()
                || c.expiration.is_some_and(|v| v != 0)
        })
    {
        return Ok(None);
    }
    // The existing 64 KiB inspector bound is below StringUtils.A0F's 65536-code-point cap.
    Ok(Some(MediaCaption { kind, caption }))
}

/// The quote a media payload names, as (stanzaId, participant), when its BWx
/// context carries a stanza ID. Resolution and attribution belong to the caller.
pub(super) fn quote_context(payload: &[u8]) -> Result<Option<(String, Option<String>)>> {
    Ok(media_context(payload)?.and_then(|c| c.stanza.map(|stanza| (stanza, c.participant))))
}

/// Project unwrapped ordinary media while retaining expiry. With `allow_quote`,
/// a context naming a stanza ID projects with `quoted: None` for the caller to
/// attribute (see `quote_context`); otherwise any quote refuses. A quoted body
/// without a stanza ID names no target and always refuses, as for text. The
/// caller must atomically persist the authenticated inbox record with the event.
pub(super) fn event_content(
    tx: &crate::store::WriteTx<'_>,
    key: &[u8],
    payload: &[u8],
    allow_quote: bool,
) -> Result<Option<(crate::model::message::MessageContent, Option<u32>)>> {
    let fields = crate::signal::direct::payload_fields(payload)?;
    if fields
        .iter()
        .any(|v| !matches!(v, 3 | 7 | 8 | 9 | 26 | 35 | 66))
        || fields
            .iter()
            .filter(|v| matches!(v, 3 | 7 | 8 | 9 | 26 | 66))
            .count()
            != 1
    {
        return Ok(None);
    }
    #[derive(Message)]
    struct CaptionOnly {
        #[prost(string, optional, tag = "3")]
        caption: Option<String>,
    }
    let raw = RawEnvelope::decode(payload).map_err(|_| bad("invalid media envelope"))?;
    let nested = raw
        .image
        .as_ref()
        .or(raw.audio.as_ref())
        .or(raw.sticker.as_ref())
        .or(raw.video.as_ref())
        .or(raw.ptv.as_ref())
        .or(raw.document.as_ref())
        .ok_or_else(|| bad("missing media"))?;
    let context = media_context(payload)?;
    if context.as_ref().is_some_and(|c| {
        (!allow_quote && (c.spoiler || c.question))
            || (c.stanza.is_some() || c.quoted.is_some()) && (!allow_quote || c.stanza.is_none())
    }) {
        return Ok(None);
    }
    let expiration = context.and_then(|c| c.expiration).filter(|v| *v != 0);
    let Some(d) = descriptor(payload)? else {
        return Ok(None);
    };
    media_url(&d)?;
    #[derive(Message)]
    struct VideoCaptionOnly {
        // APK BZE.dynamicMethod: caption=7 (ImageMessage uses field 3).
        #[prost(string, optional, tag = "7")]
        caption: Option<String>,
    }
    let caption = if raw.image.is_some() {
        CaptionOnly::decode(nested.as_slice())
            .map_err(|_| bad("invalid image caption"))?
            .caption
    } else if raw.video.is_some() || raw.ptv.is_some() {
        VideoCaptionOnly::decode(nested.as_slice())
            .map_err(|_| bad("invalid video caption"))?
            .caption
    } else {
        None
    };
    #[derive(Message)]
    struct DocumentLabels {
        #[prost(string, optional, tag = "8")]
        file_name: Option<String>,
        #[prost(string, optional, tag = "20")]
        caption: Option<String>,
    }
    let (caption, file_name) = if raw.document.is_some() {
        let labels = DocumentLabels::decode(nested.as_slice())
            .map_err(|_| bad("invalid document labels"))?;
        // Display metadata only. Never use sender fileName as an output path.
        (labels.caption, labels.file_name)
    } else {
        (caption, None)
    };
    let id = hex::encode(Sha256::digest(key));
    Ok(Some((
        crate::model::message::MessageContent::Media {
            reference: crate::model::message::MediaReference {
                album: None,
                spoiler: d.spoiler,
                sealed: tx
                    .seal_media_reference(REFERENCE_BINDING, id.as_bytes())?
                    .into(),
                kind: match d.kind {
                    MediaKind::Image => crate::model::message::MediaKind::Image,
                    MediaKind::VoiceNote | MediaKind::Audio => {
                        crate::model::message::MediaKind::Audio
                    }
                    MediaKind::Sticker | MediaKind::LottieSticker => {
                        crate::model::message::MediaKind::Sticker
                    }
                    MediaKind::Document => crate::model::message::MediaKind::Document,
                    MediaKind::Video | MediaKind::VideoNote => {
                        crate::model::message::MediaKind::Video
                    }
                },
                mime_type: d.mime.clone(),
                length: Some(d.length),
            },
            caption: caption.and_then(super::inbox_events::media_label),
            file_name: file_name.and_then(super::inbox_events::media_label),
            quoted: None,
        },
        expiration,
    )))
}

/// Account-bound references to authenticated ordinary inbox attachments. This
/// operation is offline and excludes every supported view-once marker.
pub fn references(store: &ProtocolStore) -> Result<Vec<crate::model::message::MediaReference>> {
    map_candidates(store, None, |key, d, _| {
        media_url(&d)?;
        let id = hex::encode(Sha256::digest(key));
        Ok(crate::model::message::MediaReference {
            album: None,
            spoiler: d.spoiler,
            sealed: store
                .seal_media_reference(REFERENCE_BINDING, id.as_bytes())?
                .into(),
            kind: match d.kind {
                MediaKind::Image => crate::model::message::MediaKind::Image,
                MediaKind::VoiceNote | MediaKind::Audio => crate::model::message::MediaKind::Audio,
                MediaKind::Sticker | MediaKind::LottieSticker => {
                    crate::model::message::MediaKind::Sticker
                }
                MediaKind::Document => crate::model::message::MediaKind::Document,
                MediaKind::Video | MediaKind::VideoNote => crate::model::message::MediaKind::Video,
            },
            mime_type: d.mime.clone(),
            length: Some(d.length),
        })
    })
}

/// Validate a sealed reference against its still-present ordinary inbox record.
/// Outgoing references and references from another account cannot be opened.
pub fn reference_selector(
    store: &ProtocolStore,
    reference: &crate::model::message::MediaReference,
) -> Result<String> {
    validated_reference(store, reference).map(|(id, _)| id)
}

/// Retrieve sender-supplied waveform bytes locally for an ordinary sealed
/// audio reference. Rechecks account binding, metadata and expiry. No GET.
pub fn audio_waveform(
    store: &ProtocolStore,
    reference: &crate::model::message::MediaReference,
) -> Result<Option<Zeroizing<Vec<u8>>>> {
    let (_, mut d) = validated_reference(store, reference)?;
    if !matches!(d.kind, MediaKind::Audio | MediaKind::VoiceNote) {
        return Err(bad("expected ordinary audio"));
    }
    Ok(d.audio.waveform.take())
}

fn validated_reference(
    store: &ProtocolStore,
    reference: &crate::model::message::MediaReference,
) -> Result<(String, Descriptor)> {
    let plain = store.open_media_reference(REFERENCE_BINDING, &reference.sealed)?;
    let id = std::str::from_utf8(&plain).map_err(|_| bad("invalid reference"))?;
    if id.len() != 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(bad("invalid reference selector"));
    }
    let (_, d, _) =
        selected_candidate(store, id)?.ok_or_else(|| bad("ordinary attachment not found"))?;
    let kind = match d.kind {
        MediaKind::Image => crate::model::message::MediaKind::Image,
        MediaKind::VoiceNote | MediaKind::Audio => crate::model::message::MediaKind::Audio,
        MediaKind::Sticker | MediaKind::LottieSticker => crate::model::message::MediaKind::Sticker,
        MediaKind::Document => crate::model::message::MediaKind::Document,
        MediaKind::Video | MediaKind::VideoNote => crate::model::message::MediaKind::Video,
    };
    if reference.spoiler != d.spoiler
        || reference.kind != kind
        || reference.mime_type != d.mime
        || reference.length != Some(d.length)
    {
        return Err(bad("reference metadata mismatch"));
    }
    media_url(&d)?;
    Ok((id.to_owned(), d))
}

/// Export explicitly requested ordinary plaintext to a new private file. Never
/// overwrites existing files/symlinks. An I/O failure truncates this owned file
/// descriptor; the empty private file may remain for operator inspection.
pub(crate) fn export_new(path: &std::path::Path, plain: &[u8]) -> Result<u64> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    if let Err(error) = file.write_all(plain).and_then(|_| file.sync_all()) {
        let _ = file.set_len(0);
        return Err(error.into());
    }
    Ok(plain.len() as u64)
}
/// Authenticate/retrieve an ordinary attachment and export to a new private file.
/// Uses the caller's output path, never the sender's filename; never opens it.
/// Existing files/symlinks refuse. Download reservations and ciphertext persist.
pub async fn save(
    store: &ProtocolStore,
    config: &LabRegistrationConfig,
    id: &str,
    output: &std::path::Path,
) -> Result<u64> {
    // Refuse an existing target before reserving any network download. The
    // create_new writer still checks atomically after retrieval.
    match std::fs::symlink_metadata(output) {
        Ok(_) => return Err(bad("output already exists")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let (_, plain) = open(store, config, id).await?;
    ensure_available(store, id)?;
    export_new(output, &plain)
}
// Pinned43.72 EwA.A03 and 0jZ.A09/A0E compare whole MIME strings.
// These are the receiver's supported formats, not all native codec/context paths.
// See docs/protocol/apk/2.26.43.72-media-visual-mime.
pub(super) fn supported_mime(kind: MediaKind, mime: &str) -> bool {
    match kind {
        MediaKind::Image => ["image/jpeg", "image/png", "image/webp"]
            .iter()
            .any(|known| mime.eq_ignore_ascii_case(known)),
        MediaKind::Audio => audio_format(mime).is_some(),
        MediaKind::VoiceNote => mime == "audio/ogg; codecs=opus",
        MediaKind::Sticker => mime.eq_ignore_ascii_case("image/webp"),
        // 2.26.43.72 FPx.A00 015e..016a, only when Di4.isLottie is true.
        MediaKind::LottieSticker => mime.eq_ignore_ascii_case("application/was"),
        MediaKind::Video | MediaKind::VideoNote => mime == "video/mp4",
        // Export-only MIME policy is local. Preserve its existing parameter/base
        // handling; native document ingestion does not use these visual rules.
        MediaKind::Document => {
            let mime = mime.split(';').next().unwrap_or("").trim();
            let mut parts = mime.split('/');
            let token = |part: &str| {
                !part.is_empty()
                    && part
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"!#$&^_.+-".contains(&b))
            };
            mime.len() <= 256
                && parts.next().is_some_and(token)
                && parts.next().is_some_and(token)
                && parts.next().is_none()
        }
    }
}
fn media_url(d: &Descriptor) -> Result<reqwest::Url> {
    let allowed = supported_mime(d.kind, &d.mime);
    if !allowed || d.url.len() > 8192 {
        return Err(bad("unsupported media format"));
    }
    let url = reqwest::Url::parse(&d.url).map_err(|_| bad("invalid media URL"))?;
    if url.scheme() != "https"
        || !url
            .host_str()
            .is_some_and(super::image_upload::approved_host)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || url.fragment().is_some()
    {
        return Err(bad("unapproved media URL"));
    }
    Ok(url)
}
fn decrypt(d: &Descriptor, body: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    let f = match d.kind {
        // APK 1qB.<clinit> 02a0..02be passes the image-key label v7
        // to the sticker type constructor; there is no separate sticker domain.
        MediaKind::Image | MediaKind::Sticker | MediaKind::LottieSticker => {
            crate::signal::image::decrypt
        }
        MediaKind::VoiceNote | MediaKind::Audio => crate::signal::image::decrypt_audio,
        MediaKind::Document => crate::signal::image::decrypt_document,
        MediaKind::Video | MediaKind::VideoNote => crate::signal::image::decrypt_video,
    };
    let plain = f(
        body,
        d.key.as_slice().try_into().map_err(|_| bad("key width"))?,
        d.enc_hash
            .as_slice()
            .try_into()
            .map_err(|_| bad("hash width"))?,
        d.hash
            .as_slice()
            .try_into()
            .map_err(|_| bad("hash width"))?,
        d.length,
    )?;
    if d.kind == MediaKind::VoiceNote {
        super::voice_note::seconds(&plain)?;
    }
    Ok(plain)
}
/// Explicit retrieval for one opaque selector. Existing verified ciphertext is
/// reused; failed/uncertain GETs never retry automatically. Plaintext is returned
/// in zeroizing memory, not exported or persisted.
pub async fn open(
    store: &ProtocolStore,
    config: &LabRegistrationConfig,
    id: &str,
) -> Result<(MediaKind, Zeroizing<Vec<u8>>)> {
    config.validate()?;
    let (account, owner) = store.read(|tx| {
        let account = crate::session::AccountRecord::load(tx)?;
        let owner = super::account_authority::fingerprint(tx.generation(), account.as_ref())?;
        Ok((account.ok_or(Error::NotRegistered)?, owner))
    })?;
    if !account.is_registered() || account.phone.as_ref() != Some(&config.phone) {
        return Err(Error::NotRegistered);
    }
    if id.len() != 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(bad("invalid attachment selector"));
    }
    let (source_key, d, source) =
        selected_candidate(store, id)?.ok_or_else(|| bad("ordinary attachment not found"))?;
    let state_key = format!("media-download:{id}");
    let saved: Option<serde_json::Value> =
        store.read(|tx| tx.get_json(Table::Checkpoints, state_key.as_bytes(), 1))?;
    if let Some(mut saved) = saved {
        if saved["status"] == "server_refused" {
            let status = saved["http_status"]
                .as_u64()
                .filter(|status| (100..=599).contains(status) && *status != 200)
                .ok_or_else(|| bad("invalid saved media refusal status"))?;
            return Err(Error::invalid(
                "media",
                format!("media GET HTTP {status}; refusal retained; no retry"),
            ));
        }
        if saved["status"] != "downloaded" {
            return Err(bad("previous download uncertain/refused; no retry"));
        }
        let body: Zeroizing<Vec<u8>> = serde_json::from_value(saved["body"].take())
            .map_err(|_| bad("invalid saved ciphertext"))?;
        let plain = decrypt(&d, &body)?;
        ensure_source_available(store, id, &source_key, &source)?;
        check_download_owner(store, owner)?;
        return Ok((d.kind, plain));
    }
    let url = media_url(&d)?;
    let client = super::image_upload::client(config)?;
    let reservation = serde_json::json!({"status":"outcome_unknown", "reservation":super::messaging::new_message_id()?});
    store.write(|tx| {
        check_download_owner_in(tx, owner)?;
        ensure_source(tx, &source_key, &source)?;
        if tx
            .get_json::<serde_json::Value>(Table::Checkpoints, state_key.as_bytes(), 1)?
            .is_some()
        {
            return Err(bad("download already reserved"));
        }
        tx.put_json(Table::Checkpoints, state_key.as_bytes(), 1, &reservation)
    })?;
    check_download_owner(store, owner)?;
    let mut response = client
        .get(url)
        .header("Accept-Encoding", "identity")
        .send()
        .await
        .map_err(|_| bad("media GET failed; reservation retained"))?;
    let http_status = response.status().as_u16();
    if http_status != 200 {
        store.write(|tx| {
            check_download_owner_in(tx, owner)?;
            settle_download_in(
                tx,
                &state_key,
                &reservation,
                &serde_json::json!({"status":"server_refused", "http_status":http_status}),
            )
        })?;
        return Err(Error::invalid(
            "media",
            format!("media GET HTTP {http_status}; refusal retained; no retry"),
        ));
    }
    let expected = (d.length / 16 + 1) * 16 + 10;
    if response.content_length().is_some_and(|n| n != expected) {
        return Err(bad("media length mismatch"));
    }
    let mut body = Zeroizing::new(Vec::new());
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| bad("media GET interrupted"))?
    {
        if (body.len() + chunk.len()) as u64 > expected {
            return Err(bad("media exceeds size limit"));
        }
        body.extend_from_slice(&chunk);
    }
    let plain = decrypt(&d, &body)?;
    store.write(|tx| {
        check_download_owner_in(tx, owner)?;
        ensure_source(tx, &source_key, &source)?;
        settle_download_in(
            tx,
            &state_key,
            &reservation,
            &serde_json::json!({"status":"downloaded","body":&*body}),
        )
    })?;
    ensure_source_available(store, id, &source_key, &source)?;
    check_download_owner(store, owner)?;
    Ok((d.kind, plain))
}

// Local operation ownership.
pub(super) fn check_download_owner(store: &ProtocolStore, expected: [u8; 32]) -> Result<()> {
    store.read(|tx| {
        let account = crate::session::AccountRecord::load(tx)?;
        if super::account_authority::fingerprint(tx.generation(), account.as_ref())? != expected {
            return Err(bad("media download account changed"));
        }
        Ok(())
    })
}
pub(super) fn check_download_owner_in(
    tx: &crate::store::WriteTx<'_>,
    expected: [u8; 32],
) -> Result<()> {
    let account = crate::session::AccountRecord::load_in_write(tx)?;
    if super::account_authority::fingerprint(tx.generation(), account.as_ref())? != expected {
        return Err(bad("media download account changed"));
    }
    Ok(())
}

// A received HTTP refusal is a known outcome, unlike a transport interruption.
// Preserve only its numeric status; response bodies/headers can contain secrets.
#[cfg(test)]
fn retain_download_refusal(store: &ProtocolStore, state_key: &str, status: u16) -> Result<()> {
    let prior = store
        .read(|tx| tx.get_json(Table::Checkpoints, state_key.as_bytes(), 1))?
        .unwrap_or(serde_json::Value::Null);
    retain_download_refusal_bound(store, state_key, status, &prior)
}

#[cfg(test)]
fn settle_download(
    store: &ProtocolStore,
    state_key: &str,
    expected: &serde_json::Value,
    result: &serde_json::Value,
) -> Result<()> {
    store.write(|tx| settle_download_in(tx, state_key, expected, result))
}

// Local inbox authority fence, not an APK lifecycle/schema claim.
fn ensure_source(tx: &crate::store::WriteTx<'_>, key: &[u8], source: &[u8]) -> Result<()> {
    let current = tx.get(Table::Checkpoints, key, 1)?.map(Zeroizing::new);
    if current.as_deref().map(Vec::as_slice) != Some(source) {
        return Err(bad("ordinary media source changed before state transition"));
    }
    Ok(())
}

fn ensure_source_available(
    store: &ProtocolStore,
    id: &str,
    key: &[u8],
    source: &[u8],
) -> Result<()> {
    let available = store.read(|tx| {
        if hex::encode(Sha256::digest(key)) != id
            || !(key.starts_with(b"received:") || key.starts_with(b"received-own:"))
        {
            return Ok(false);
        }
        let current = tx.get(Table::Checkpoints, key, 1)?.map(Zeroizing::new);
        Ok(current.as_deref().map(Vec::as_slice) == Some(source)
            && candidate_descriptor(tx, key, source)?.is_some())
    })?;
    if !available {
        return Err(bad(
            "ordinary media source changed or expired before plaintext handoff",
        ));
    }
    Ok(())
}

fn settle_download_in(
    tx: &mut crate::store::WriteTx<'_>,
    state_key: &str,
    expected: &serde_json::Value,
    result: &serde_json::Value,
) -> Result<()> {
    let prior: Option<serde_json::Value> =
        tx.get_json(Table::Checkpoints, state_key.as_bytes(), 1)?;
    if expected["status"] != "outcome_unknown" || prior.as_ref() != Some(expected) {
        return Err(bad("media download reservation changed before settlement"));
    }
    tx.put_json(Table::Checkpoints, state_key.as_bytes(), 1, result)
}

#[cfg(test)]
fn retain_download_refusal_bound(
    store: &ProtocolStore,
    state_key: &str,
    status: u16,
    expected: &serde_json::Value,
) -> Result<()> {
    if !(100..=599).contains(&status) || status == 200 {
        return Err(bad("invalid media refusal status"));
    }
    settle_download(
        store,
        state_key,
        expected,
        &serde_json::json!({"status":"server_refused", "http_status":status}),
    )
}

pub(crate) fn ensure_available(store: &ProtocolStore, id: &str) -> Result<()> {
    if selected_candidate(store, id)?.is_none() {
        return Err(bad("attachment expired or no longer available"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    fn nested(tag: u32, body: &[u8]) -> Vec<u8> {
        let mut buf = Vec::new();
        prost::encoding::bytes::encode(tag, &body.to_vec(), &mut buf);
        buf
    }
    #[test]
    fn strict_document_and_sticker_wrappers() {
        use super::ordinary_body;
        let doc = nested(7, b"");
        let body = nested(1, &doc);
        let wrapped = nested(53, &body);
        assert_eq!(
            ordinary_body(&wrapped).unwrap(),
            Some((doc.as_slice(), AttachmentRole::Ordinary))
        );
        for bad in [
            nested(74, &body),
            nested(53, &nested(1, &nested(26, b""))),
            nested(53, &nested(1, &wrapped)),
            nested(53, &nested(1, &nested(37, &doc))),
            [wrapped.clone(), doc.clone()].concat(),
            [wrapped.clone(), wrapped.clone()].concat(),
            nested(53, &[body.clone(), body].concat()),
            nested(53, &nested(1, &[doc.clone(), doc].concat())),
            [wrapped, nested(35, b""), nested(35, b"")].concat(),
        ] {
            assert!(ordinary_body(&bad).unwrap().is_none());
        }
    }
    fn wrap_cover(image: &[u8]) -> Vec<u8> {
        nested(85, &nested(1, image))
    }
    #[test]
    fn event_cover_rejects_mixed_nested_duplicate_and_malformed_roots() {
        use super::cover_image;
        let image = b"\x1a\x00";
        let raw = b"\xaa\x05\x04\x0a\x02\x1a\x00";
        assert_eq!(cover_image(raw), Some(image.as_slice()));
        for bad in [
            wrap_cover(raw),
            wrap_cover(b"\x42\x00"),
            wrap_cover(b"\x1a\x00\x1a\x00"),
            wrap_cover(b"\x1a\x00\xaa\x03\x00"),
            [raw.as_slice(), image].concat(),
            [raw.as_slice(), raw].concat(),
            nested(85, b"\x0a\x02\x1a\x00\x0a\x00"),
            raw[..6].to_vec(),
        ] {
            assert!(cover_image(&bad).is_none());
        }
    }

    #[tokio::test]
    async fn event_cover_reference_survives_restart_and_rechecks_source() {
        check_wrapped_image(85).await;
    }
    #[tokio::test]
    async fn poll_option_reference_survives_restart_and_rechecks_source() {
        check_wrapped_image(90).await;
        wrapped_image_order(90, true).await;
    }
    #[tokio::test]
    async fn spoiler_reference_survives_restart_and_rechecks_source() {
        check_wrapped_image(118).await;
    }
    #[tokio::test]
    async fn context_spoiler_image_reopens_as_concealed() {
        check_wrapped_image(73).await;
    }
    #[tokio::test]
    async fn question_media_images_reopen_and_recheck_source() {
        for tag in [63, 101, 106] {
            check_wrapped_image(tag).await;
        }
    }
    async fn check_wrapped_image(tag: u32) {
        wrapped_image_order(tag, false).await;
    }
    #[tokio::test]
    async fn question_writers_reopen_encrypted_images() {
        for tag in [101, 106] {
            wrapped_image_fixture(tag, false, true).await;
        }
    }
    async fn wrapped_image_order(tag: u32, late: bool) {
        wrapped_image_fixture(tag, late, false).await;
    }
    async fn wrapped_image_fixture(tag: u32, late: bool, generated: bool) {
        use super::*;
        use crate::{
            binary::Node,
            model::{
                ids::{AccountId, EventCursor},
                message::MessageContent,
            },
            session::{AccountRecord, RegistrationStatus},
            store::{ConsumerId, MasterKey, OpenOptions, StaticKeySource},
            sync::SyncEvent,
        };
        let dir = tempfile::tempdir().unwrap();
        let reopen = |create| {
            ProtocolStore::open(OpenOptions {
                path: dir.path().join("cover.redb"),
                account_id: AccountId::new("fixture").unwrap(),
                create,
                key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                    [7; 32],
                ))),
            })
            .unwrap()
        };
        let store = reopen(true);
        let mut config: LabRegistrationConfig =
            serde_json::from_str(crate::registration::request::TEMPLATE_JSON).unwrap();
        config.token = Zeroizing::new("offline-fixture".into());
        let plain = b"synthetic cover";
        let enc = crate::signal::image::encrypt(plain).unwrap();
        let mut image = Image {
            url: "https://mmg.whatsapp.net/fixture".into(),
            mime: "image/png".into(),
            hash: enc.plaintext_hash.to_vec(),
            length: enc.plaintext_len,
            key: enc.media_key.to_vec(),
            enc_hash: enc.encrypted_hash.to_vec(),
            once: false,
        }
        .encode_to_vec();
        // DiL.32. Keep the private label distinct from the caption.
        // DiL.21 and .22, mixed packed and unpacked lengths.
        image.extend(nested(21, &[3; 29]));
        image.extend(nested(22, &[4]));
        image.extend_from_slice(b"\xb0\x01\x05");
        image.extend(nested(32, b"garden"));
        image.extend(nested(34, b"upi://pay?fixture"));
        image.extend(nested(30, b"\x12\x03\x1a\x01X"));
        let key = b"received:15555550100@s.whatsapp.net:COVER";
        let id = hex::encode(Sha256::digest(key));
        let node = Node::new("message")
            .attr("from", "15555550100@s.whatsapp.net")
            .attr("id", "COVER")
            .attr("t", "123");
        let cover = |suffix: &[u8]| {
            if tag == 63 {
                return nested(
                    3,
                    &[image.as_slice(), suffix, &nested(17, b"\xf8\x03\x01")].concat(),
                );
            }
            if tag == 73 {
                return nested(
                    3,
                    &[image.as_slice(), suffix, &nested(17, b"\xc8\x04\x01")].concat(),
                );
            }
            nested(
                tag,
                &nested(1, &nested(3, &[image.as_slice(), suffix].concat())),
            )
        };
        let mut raw = if generated {
            use crate::model::{
                ids::{ChatId, MessageId},
                jid::Jid,
                message::{Direction, MessageKey},
            };
            use crate::transport::{
                questions::{question_payload, reply_payload},
                quotes::conversation,
            };
            let mut inner = image.clone();
            inner.extend(nested(3, b"C"));
            if tag == 101 {
                question_payload(&nested(3, &inner)).unwrap()
            } else {
                // Keep DiB.75 selection and DiB.22 forwarding while adding the pair.
                inner.extend(nested(
                    17,
                    &[nested(75, &nested(1, b"fragment")), vec![0xb0, 1, 1]].concat(),
                ));
                let target = MessageKey {
                    chat: ChatId::from_jid(&Jid::parse("1@lid").unwrap()).unwrap(),
                    sender: None,
                    direction: Direction::Incoming,
                    id: MessageId::new("Q").unwrap(),
                };
                let prompt = question_payload(&conversation("?")).unwrap();
                reply_payload(&nested(3, &inner), &prompt, &target, None, "A", Some(0)).unwrap()
            }
        } else if tag == 106 {
            // DiB.68 -> Dd6 question and DwZ response (F2g.A05 2a40).
            let pair = [
                nested(2, b"\xaa\x06\x05\x0a\x03\x0a\x01?"),
                nested(3, b"\xda\x06\x0f\x0a\x0a\x0a\x051@lid\x1a\x01Q\x12\x01A"),
            ]
            .concat();
            cover(
                &[
                    b"\x1a\x01C".as_slice(),
                    &nested(
                        17,
                        &[
                            nested(68, &pair),
                            nested(75, &nested(1, b"fragment")),
                            b"\xb0\x01\x01".to_vec(),
                        ]
                        .concat(),
                    ),
                ]
                .concat(),
            )
        } else {
            cover(b"\x1a\x01C")
        };
        let mut delayed = None;
        if tag == 90 {
            // DiV.10 -> DiF MEDIA_POLL, DiT.fromMe and parent id P.
            raw.extend(nested(
                35,
                &nested(10, b"\x08\x07\x12\x05\x10\x01\x1a\x01P"),
            ));
            // Independent SHA256(hex(SHA256("B")) + Base64(SHA256("synthetic cover"))).
            let choice = [
                nested(1, b"B"),
                nested(
                    2,
                    b"39f2820e1439a670470c5ee066631c9912239b7f030ac4418c83a9829bafd4e9",
                ),
            ]
            .concat();
            let parent = nested(
                111,
                &[
                    nested(2, b"Q"),
                    nested(3, &nested(1, b"A")),
                    nested(3, &choice),
                    vec![0x20, 1, 0x30, 2],
                ]
                .concat(),
            );
            if late {
                delayed = Some(parent);
            } else {
                store
                    .write(|tx| {
                        tx.put_json(
                            Table::Checkpoints,
                            b"received:15555550100@s.whatsapp.net:P",
                            1,
                            &serde_json::json!({"status":"decrypted","protobuf":parent}),
                        )
                    })
                    .unwrap();
            }
        }

        store
            .write(|tx| {
                AccountRecord {
                    phone: Some(config.phone.clone()),
                    registration: RegistrationStatus::Registered,
                    ..Default::default()
                }
                .save(tx)?;
                tx.put_json(
                    Table::Checkpoints,
                    key,
                    1,
                    &serde_json::json!({"status":"decrypted","protobuf":raw}),
                )?;
                tx.put_json(
                    Table::Checkpoints,
                    format!("media-download:{id}").as_bytes(),
                    1,
                    &serde_json::json!({"status":"downloaded","body":enc.body}),
                )?;
                assert!(super::super::inbox_events::publish(tx, key, &node, &raw)?);
                if let Some(parent) = &delayed {
                    let n = Node::new("message")
                        .attr("from", "15555550100@s.whatsapp.net")
                        .attr("id", "P")
                        .attr("t", "124");
                    let k = b"received:15555550100@s.whatsapp.net:P";
                    tx.put_json(
                        Table::Checkpoints,
                        k,
                        1,
                        &serde_json::json!({"status":"decrypted","protobuf":parent}),
                    )?;
                    assert!(super::super::inbox_events::publish(tx, k, &n, parent)?);
                }
                Ok(())
            })
            .unwrap();
        drop(store);
        let store = reopen(false);
        assert!(
            !store
                .write(|tx| super::super::inbox_events::publish(tx, key, &node, &raw))
                .unwrap()
        );
        let batch = store
            .read_events(&ConsumerId::new("test").unwrap(), EventCursor::START, 10)
            .unwrap();
        if late {
            assert_eq!(batch.events.len(), 2);
            check_late_image(&batch.events[0], &batch.events[1]);
            return;
        }
        assert_eq!(batch.events.len(), 1);
        let SyncEvent::NewMessage(m) = &batch.events[0].event else {
            panic!()
        };
        if matches!(tag, 73 | 118) {
            assert!(m.media_display.is_none());
        } else {
            let d = m.media_display.as_ref().unwrap();
            let qr = d.image_qr.as_ref().unwrap();
            assert_eq!(qr.display_text(|_| None), None);
            assert_eq!(
                qr.display_text(|id| Some(id == 0x4c0a)),
                Some("upi://pay?fixture")
            );
            let scans = d.progressive.as_ref().unwrap();
            assert_eq!(scans.lengths(), &[4, 5]);
            assert_eq!(scans.first_scan(), (4, &[3; 10]));
            assert_eq!(d.accessibility_label.as_deref(), Some("garden"));
            assert_eq!(d.annotations.len(), 1);
            assert_eq!(format!("{d:?}"), "MediaDisplay([redacted])");
        }
        if tag == 106 {
            assert_eq!(m.selected_text.as_ref().unwrap().0, "fragment");
            assert_eq!(m.forwarding.as_ref().unwrap().score, 1);
            let pair = m.quoted_question.as_ref().unwrap();
            assert_eq!(pair.server_id, generated.then_some(0));
            assert_eq!(pair.prompt.as_deref(), Some("?"));
            assert_eq!(pair.response, "A");
        }
        let (reference, caption) = match (&m.content, tag) {
            (MessageContent::Spoiler(s), 118 | 73) => {
                let crate::model::message::Spoiler::Media {
                    reference, caption, ..
                } = s.as_ref()
                else {
                    panic!()
                };
                assert_eq!(format!("{s:?}"), "Spoiler([redacted])");
                assert!(reference.spoiler);
                assert!(list(&store).unwrap()[0].spoiler);
                assert!(references(&store).unwrap()[0].spoiler);
                let mut changed = reference.clone();
                changed.spoiler = false;
                assert!(reference_selector(&store, &changed).is_err());
                (reference, caption)
            }
            (MessageContent::MediaQuestion(c), 63 | 101)
            | (MessageContent::MediaQuestionReply(c), 106) => {
                assert_eq!(format!("{c:?}"), "QuestionMedia([redacted])");
                assert!(!c.reference.spoiler);
                assert_eq!(
                    *c,
                    serde_json::from_slice::<Box<crate::model::message::QuestionMedia>>(
                        &serde_json::to_vec(c).unwrap()
                    )
                    .unwrap()
                );
                (&c.reference, &c.caption)
            }
            (MessageContent::EventCover { cover: c, .. }, 85) => {
                assert_eq!(format!("{c:?}"), "EventCover([redacted])");
                (&c.reference, &c.caption)
            }
            (MessageContent::PollOptionImage { image: c, .. }, 90) => {
                assert_eq!(c.parent_id.as_ref().unwrap().as_str(), "P");
                assert_eq!(c.option_name.as_deref(), Some("B"));
                let mut old = serde_json::to_value(c).unwrap();
                old.as_object_mut().unwrap().remove("option_name");
                let legacy: crate::model::poll_results::PollOptionImage =
                    serde_json::from_value(old).unwrap();
                assert!(legacy.option_name.is_none());
                assert_eq!(format!("{c:?}"), "PollOptionImage([redacted])");
                (&c.reference, &c.caption)
            }
            _ => panic!(),
        };
        assert_eq!(caption.as_deref(), Some("C"));
        assert_eq!(reference_selector(&store, reference).unwrap(), id);
        let (kind, body) = open(&store, &config, &id).await.unwrap();
        assert_eq!(kind, MediaKind::Image);
        assert_eq!(&*body, plain);
        for blocked in [
            cover(b"\xc8\x01\x01"),
            cover(b"\x8a\x01\x03\xc8\x01\x01"),
            wrap_cover(&raw),
        ] {
            store
                .write(|tx| {
                    tx.put_json(
                        Table::Checkpoints,
                        key,
                        1,
                        &serde_json::json!({"status":"decrypted","protobuf":blocked}),
                    )
                })
                .unwrap();
            assert!(list(&store).unwrap().is_empty());
            assert!(reference_selector(&store, reference).is_err());
            assert!(open(&store, &config, &id).await.is_err());
        }
    }
    #[test]
    fn account_change_fences_download_settlement_and_handoff_after_reopen() {
        use super::*;
        use crate::{
            model::ids::AccountId,
            session::{AccountRecord, RegistrationStatus},
            store::{MasterKey, OpenOptions, StaticKeySource},
        };
        for change in ["same", "jid", "logout", "removed"] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("download-owner.redb");
            let reopen = |create| {
                ProtocolStore::open(OpenOptions {
                    path: path.clone(),
                    account_id: AccountId::new("fixture").unwrap(),
                    create,
                    key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                        [7; 32],
                    ))),
                })
                .unwrap()
            };
            let store = reopen(true);
            let original = AccountRecord {
                registration: RegistrationStatus::Registered,
                own_jid: Some(crate::model::jid::Jid::parse("100@s.whatsapp.net").unwrap()),
                ..Default::default()
            };
            let reservation =
                serde_json::json!({"status":"outcome_unknown","reservation":"original"});
            store
                .write(|tx| {
                    original.save(tx)?;
                    tx.put_json(Table::Checkpoints, b"download", 1, &reservation)
                })
                .unwrap();
            let owner = store
                .read(|tx| {
                    super::super::account_authority::fingerprint(
                        tx.generation(),
                        AccountRecord::load(tx)?.as_ref(),
                    )
                })
                .unwrap();
            if change != "same" {
                let mut replacement = original.clone();
                if change == "jid" {
                    replacement.own_jid =
                        Some(crate::model::jid::Jid::parse("200@s.whatsapp.net").unwrap());
                }
                if change == "logout" {
                    replacement.registration = RegistrationStatus::Unregistered;
                }
                if change == "removed" {
                    replacement = AccountRecord::default();
                }
                store.write(|tx| replacement.save(tx)).unwrap();
            }
            drop(store);
            let store = reopen(false);
            let before = store
                .read(|tx| tx.scan(Table::Checkpoints, 1, 100))
                .unwrap();
            let journal = store.journal_head().unwrap();
            assert_eq!(
                check_download_owner(&store, owner).is_ok(),
                change == "same"
            );
            for result in [
                serde_json::json!({"status":"downloaded","body":[1,2]}),
                serde_json::json!({"status":"server_refused","http_status":403}),
            ] {
                let outcome = store.write(|tx| {
                    check_download_owner_in(tx, owner)?;
                    settle_download_in(tx, "download", &reservation, &result)
                });
                assert_eq!(outcome.is_ok(), change == "same");
                if change == "same" {
                    store
                        .write(|tx| tx.put_json(Table::Checkpoints, b"download", 1, &reservation))
                        .unwrap();
                } else {
                    assert_eq!(
                        store
                            .read(|tx| tx.scan(Table::Checkpoints, 1, 100))
                            .unwrap(),
                        before
                    );
                    assert_eq!(store.journal_head().unwrap(), journal);
                }
            }
        }
    }

    #[tokio::test]
    async fn image_video_mime_admission_precedes_cached_plaintext_and_get_reservation() {
        use super::*;
        use crate::{
            model::ids::AccountId,
            session::{AccountRecord, RegistrationStatus},
            store::{MasterKey, OpenOptions, StaticKeySource},
        };
        for kind in [MediaKind::Image, MediaKind::Video, MediaKind::VideoNote] {
            let plain = b"synthetic visual crypto fixture";
            let encrypted = if kind == MediaKind::Image {
                crate::signal::image::encrypt(plain).unwrap()
            } else {
                crate::signal::image::encrypt_video(plain).unwrap()
            };
            let cases: &[(&str, bool)] = if kind == MediaKind::Image {
                &[
                    ("image/png", true),
                    ("IMAGE/PNG", true),
                    ("Image/Jpeg", true),
                    ("image/webp", true),
                    ("image/png; extra=1", false),
                    (" image/png", false),
                    ("image/png ", false),
                    ("image/gif", false),
                ]
            } else {
                &[
                    ("video/mp4", true),
                    ("VIDEO/MP4", false),
                    ("video/mp4; codecs=avc1", false),
                    (" video/mp4", false),
                    ("video/mp4 ", false),
                    ("video/3gpp", false),
                ]
            };
            for &(mime, accepted) in cases {
                let dir = tempfile::tempdir().unwrap();
                let path = dir.path().join("visual-mime.redb");
                let open_store = |create| {
                    ProtocolStore::open(OpenOptions {
                        path: path.clone(),
                        account_id: AccountId::new("fixture").unwrap(),
                        create,
                        key_source: std::sync::Arc::new(StaticKeySource::new(
                            MasterKey::from_bytes([7; 32]),
                        )),
                    })
                    .unwrap()
                };
                let store = open_store(true);
                let mut config: LabRegistrationConfig =
                    serde_json::from_str(crate::registration::request::TEMPLATE_JSON).unwrap();
                config.token = Zeroizing::new("offline-fixture".into());
                let mut envelope = Envelope::default();
                if kind == MediaKind::Image {
                    envelope.image = Some(Image {
                        url: "https://mmg.whatsapp.net/fixture".into(),
                        mime: mime.into(),
                        hash: encrypted.plaintext_hash.to_vec(),
                        length: encrypted.plaintext_len,
                        key: encrypted.media_key.to_vec(),
                        enc_hash: encrypted.encrypted_hash.to_vec(),
                        once: false,
                    });
                } else {
                    let video = Some(Video {
                        url: "https://mmg.whatsapp.net/fixture".into(),
                        mime: mime.into(),
                        hash: encrypted.plaintext_hash.to_vec(),
                        length: encrypted.plaintext_len,
                        key: encrypted.media_key.to_vec(),
                        enc_hash: encrypted.encrypted_hash.to_vec(),
                        once: false,
                    });
                    if kind == MediaKind::VideoNote {
                        envelope.ptv = video;
                    } else {
                        envelope.video = video;
                    }
                }
                let key = b"received:visual-mime";
                let id = hex::encode(Sha256::digest(key));
                let cache_key = format!("media-download:{id}");
                store.write(|tx| {
                    AccountRecord {phone:Some(config.phone.clone()),registration:RegistrationStatus::Registered,
                        ..Default::default()}.save(tx)?;
                    tx.put_json(Table::Checkpoints,key,1,&serde_json::json!({"status":"decrypted","protobuf":envelope.encode_to_vec()}))?;
                    tx.put_json(Table::Checkpoints,cache_key.as_bytes(),1,&serde_json::json!({"status":"downloaded","body":encrypted.body}))
                }).unwrap();
                let rows = store
                    .read(|tx| tx.scan(Table::Checkpoints, 1, 100))
                    .unwrap();
                let journal = store.journal_head().unwrap();
                assert_eq!(
                    list(&store).unwrap().len(),
                    usize::from(accepted),
                    "{kind:?} {mime}"
                );
                assert_eq!(
                    references(&store).unwrap().len(),
                    usize::from(accepted),
                    "{kind:?} {mime}"
                );
                if accepted {
                    let (actual, body) = open(&store, &config, &id).await.unwrap();
                    assert_eq!(actual, kind);
                    assert_eq!(&*body, plain);
                } else {
                    assert!(open(&store, &config, &id).await.is_err(), "{kind:?} {mime}");
                }
                assert_eq!(
                    store
                        .read(|tx| tx.scan(Table::Checkpoints, 1, 100))
                        .unwrap(),
                    rows
                );
                assert_eq!(store.journal_head().unwrap(), journal);
                if !accepted {
                    // A refused host ensures no live traffic even on regression.
                    let url = "https://not-a-media-host.invalid/fixture".to_owned();
                    if let Some(image) = envelope.image.as_mut() {
                        image.url = url;
                    } else if let Some(video) = envelope.video.as_mut().or(envelope.ptv.as_mut()) {
                        video.url = url;
                    }
                    store.write(|tx| {
                        tx.delete(Table::Checkpoints,cache_key.as_bytes())?;
                        tx.put_json(Table::Checkpoints,key,1,&serde_json::json!({"status":"decrypted","protobuf":envelope.encode_to_vec()}))
                    }).unwrap();
                    drop(store);
                    let store = open_store(false);
                    let rows = store
                        .read(|tx| tx.scan(Table::Checkpoints, 1, 100))
                        .unwrap();
                    let journal = store.journal_head().unwrap();
                    assert!(list(&store).unwrap().is_empty());
                    assert!(open(&store, &config, &id).await.is_err());
                    assert_eq!(
                        store
                            .read(|tx| tx.scan(Table::Checkpoints, 1, 100))
                            .unwrap(),
                        rows
                    );
                    assert_eq!(store.journal_head().unwrap(), journal);
                }
            }
        }
    }

    #[test]
    fn audio_display_writer_checks_wave_and_color_independently() {
        use super::super::quotes::field;
        let original = b"\x42\x04\x28\x02\x30\x01\x9a\x02\x02\x08\x01";
        for n in [0usize, 1, 192, 193] {
            for argb in [0, 0xff123456] {
                let wave = vec![7; n];
                let result = audio_display_payload(original, &wave, argb).unwrap();
                assert_eq!(field(&result, 35).unwrap(), b"\x08\x01");
                let mut a = Audio::decode(field(&result, 8).unwrap()).unwrap();
                assert!(a.ptt);
                assert_eq!(a.seconds, Some(2));
                assert_eq!(a.background_argb, (argb != 0).then_some(argb));
                assert_eq!(a.waveform, if matches!(n, 1 | 192) { wave } else { vec![] });
                let display = a.display().summary().unwrap();
                assert_eq!(display.waveform_bytes, matches!(n, 1 | 192).then_some(n));
                assert_eq!(display.background_argb, (argb != 0).then_some(argb));
                assert_eq!(audio_display_payload(&result, &[], 0).unwrap(), result);
            }
        }
        let raw = audio_display_payload(b"\x42\x02\x28\x01", &[7], 0xff123456).unwrap();
        assert_eq!(
            raw,
            b"\x42\x0c\x28\x01\x9a\x01\x01\x07\xa5\x01\x56\x34\x12\xff"
        );
        let changed = audio_display_payload(&raw, &[2, 3], 1).unwrap();
        let a = Audio::decode(field(&changed, 8).unwrap()).unwrap();
        assert_eq!(a.waveform, [2, 3]);
        assert_eq!(a.background_argb, Some(1));
        for bad in [
            &b"\x42\x03\xa8\x01\x01"[..],
            b"\x42\x00\x42\x00",
            b"\x42\x06\x9a\x01\x00\x9a\x01\x00",
            b"\x42\x03\xa0\x01\x00",
            b"\x0a\x00",
        ] {
            assert!(audio_display_payload(bad, &[], 0).is_err());
        }
        let mut full = vec![];
        prost::encoding::bytes::encode(8, &vec![0x28; 65530], &mut full);
        assert!(audio_display_payload(&full, &[1; 192], 0).is_err());
    }

    #[test]
    fn audio_display_preserves_independent_color_and_waveform_bounds() {
        // Dhn.dynamicMethod 00ba: 5 uint32, 19 bytes, 20 fixed32.
        for n in [0usize, 1, 192, 193] {
            for color in [None, Some(0u32), Some(0xff123456)] {
                let mut wire = vec![0x28, 0, 0x9a, 1];
                prost::encoding::encode_varint(n as u64, &mut wire);
                wire.extend(vec![0x7f; n]);
                if let Some(argb) = color {
                    wire.extend([0xa5, 1]);
                    wire.extend(argb.to_le_bytes());
                }
                let mut a = Audio::decode(wire.as_slice()).unwrap();
                let display = a.display();
                let summary = display.summary().unwrap();
                assert_eq!(summary.seconds, Some(0));
                assert_eq!(summary.background_argb, color.filter(|v| *v != 0));
                let expected = matches!(n, 1 | 192).then_some(n);
                assert_eq!(summary.waveform_bytes, expected);
                assert_eq!(display.waveform.as_ref().map(|w| w.len()), expected);
            }
        }
        assert!(Audio::default().display().summary().is_none());
    }

    #[test]
    fn ordinary_audio_without_ptt_keeps_its_own_format_and_key_domain() {
        // Dhn field 6 is absent. The fixture exercises authentication,
        // not playback. Applying the voice-note Opus parser would reject it.
        let plain = b"non-Opus audio fixture";
        let enc = crate::signal::image::encrypt_audio(plain).unwrap();
        let mut body = Vec::new();
        for (tag, bytes) in [
            (0x0a, b"https://mmg.whatsapp.net/audio".as_slice()),
            (0x12, b"audio/mpeg".as_slice()),
            (0x1a, enc.plaintext_hash.as_slice()),
            (0x3a, enc.media_key.as_slice()),
            (0x42, enc.encrypted_hash.as_slice()),
        ] {
            body.extend([tag, bytes.len() as u8]);
            body.extend(bytes);
        }
        body.extend([0x20, plain.len() as u8]);
        let flagged = nested(8, &[body.as_slice(), b"\x8a\x01\x03\xc8\x04\x01"].concat());
        let (inner, role) = ordinary_body(&flagged).unwrap().unwrap();
        assert_eq!(role, AttachmentRole::Spoiler);
        assert_eq!(
            &**decrypt(&descriptor(inner).unwrap().unwrap(), &enc.body).unwrap(),
            plain
        );
        let mut payload = vec![0x42]; // Message.audioMessage = 8
        prost::encoding::encode_varint(body.len() as u64, &mut payload);
        payload.extend(body);
        let d = descriptor(&payload).unwrap().unwrap();
        for (tag, role) in [
            (101, AttachmentRole::Question),
            (106, AttachmentRole::QuestionReply),
        ] {
            let wrapped = nested(tag, &nested(1, &payload));
            let (inner, actual) = ordinary_body(&wrapped).unwrap().unwrap();
            assert_eq!(actual, role);
            assert_eq!(
                &**decrypt(&descriptor(inner).unwrap().unwrap(), &enc.body).unwrap(),
                plain
            );
        }
        assert_eq!(serde_json::to_value(d.kind).unwrap(), "audio");
        assert_eq!(&**decrypt(&d, &enc.body).unwrap(), plain);
        let mut damaged = enc.body.clone();
        damaged[0] ^= 1;
        assert!(decrypt(&d, &damaged).is_err());
    }

    #[tokio::test]
    async fn voice_note_mime_gate_precedes_cache_handoff_and_network_reservation() {
        use super::*;
        use crate::{
            model::ids::AccountId,
            session::{AccountRecord, RegistrationStatus},
            store::{MasterKey, OpenOptions, StaticKeySource},
        };
        fn page(flags: u8, seq: u32, granule: u64, payload: &[u8]) -> Vec<u8> {
            let mut p = b"OggS".to_vec();
            p.extend([0, flags]);
            p.extend(granule.to_le_bytes());
            p.extend(1u32.to_le_bytes());
            p.extend(seq.to_le_bytes());
            p.extend([0; 4]);
            p.extend([1, u8::try_from(payload.len()).unwrap()]);
            p.extend(payload);
            p
        }
        let mut header = b"OpusHead".to_vec();
        header.extend([1, 1, 56, 1, 128, 187, 0, 0, 0, 0, 0]);
        let mut plain = page(2, 0, 0, &header);
        plain.extend(page(4, 1, 96_312, &[0]));
        assert_eq!(super::super::voice_note::seconds(&plain).unwrap(), 2);
        let encrypted = crate::signal::image::encrypt_audio(&plain).unwrap();
        for (mime, ptt, once, accepted) in [
            ("audio/ogg; codecs=opus", true, false, true),
            ("audio/ogg", true, false, false),
            ("audio/ogg; codecs=vorbis", true, false, false),
            ("audio/ogg; codecs=OPUS", true, false, false),
            ("audio/ogg;codecs=opus", true, false, false),
            (" audio/ogg; codecs=opus", true, false, false),
            ("audio/ogg; codecs=opus ", true, false, false),
            ("audio/ogg; codecs=opus; extra=1", true, false, false),
            ("audio/aac", true, false, false),
            ("audio/ogg; codecs=opus", false, false, true),
            ("audio/amr", false, false, true),
            ("audio/mp4", false, false, true),
            ("audio/mpeg", false, false, true),
            ("audio/aac", false, false, true),
            ("audio/mp4", false, true, false),
            ("audio/ogg", false, false, false),
            ("audio/mpeg ", false, false, false),
            ("audio/AAC", false, false, false),
            ("audio/ogg; codecs=opus", true, true, false),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("voice-mime.redb");
            let open_store = |create| {
                ProtocolStore::open(OpenOptions {
                    path: path.clone(),
                    account_id: AccountId::new("fixture").unwrap(),
                    create,
                    key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                        [8; 32],
                    ))),
                })
                .unwrap()
            };
            let store = open_store(true);
            let mut config: LabRegistrationConfig =
                serde_json::from_str(crate::registration::request::TEMPLATE_JSON).unwrap();
            config.token = Zeroizing::new("offline-fixture".into());
            let key = b"received:voice-mime";
            let id = hex::encode(Sha256::digest(key));
            let cache_key = format!("media-download:{id}");
            let mut envelope = Envelope {
                audio: Some(Audio {
                    seconds: Some(2),
                    waveform: vec![37, 88, 124],
                    background_argb: Some(0xff123456),
                    direct_path: String::new(),
                    url: "https://mmg.whatsapp.net/offline-fixture".into(),
                    mime: mime.into(),
                    hash: encrypted.plaintext_hash.to_vec(),
                    length: encrypted.plaintext_len,
                    key: encrypted.media_key.to_vec(),
                    enc_hash: encrypted.encrypted_hash.to_vec(),
                    ptt,
                    once,
                }),
                ..Default::default()
            };
            store.write(|tx| {
                AccountRecord {phone:Some(config.phone.clone()), registration:RegistrationStatus::Registered,
                    ..Default::default()}.save(tx)?;
                tx.put_json(Table::Checkpoints,key,1,&serde_json::json!({"status":"decrypted","protobuf":envelope.encode_to_vec()}))?;
                tx.put_json(Table::Checkpoints,cache_key.as_bytes(),1,&serde_json::json!({"status":"downloaded","body":encrypted.body}))
            }).unwrap();
            let rows = store
                .read(|tx| tx.scan(Table::Checkpoints, 1, 100))
                .unwrap();
            let journal = store.journal_head().unwrap();
            assert_eq!(list(&store).unwrap().len(), usize::from(accepted), "{mime}");
            assert_eq!(
                references(&store).unwrap().len(),
                usize::from(accepted),
                "{mime}"
            );
            if accepted {
                let (kind, body) = open(&store, &config, &id).await.unwrap();
                let expected = if ptt {
                    MediaKind::VoiceNote
                } else {
                    MediaKind::Audio
                };
                assert_eq!(kind, expected);
                assert_eq!(list(&store).unwrap()[0].kind, expected);
                let reference = references(&store).unwrap().pop().unwrap();
                assert_eq!(reference.kind, crate::model::message::MediaKind::Audio);
                assert_eq!(reference.mime_type, mime);
                assert_eq!(reference_selector(&store, &reference).unwrap(), id);
                let wave = audio_waveform(&store, &reference).unwrap().unwrap();
                assert_eq!(wave.as_slice(), &[37, 88, 124]);
                let mut altered = reference.clone();
                altered.length = None;
                assert!(audio_waveform(&store, &altered).is_err());
                let json = serde_json::to_value(list(&store).unwrap()).unwrap();
                assert_eq!(
                    json[0]["audio"],
                    serde_json::json!({
                        "seconds":2,"waveform_bytes":3,"background_argb":0xff123456u32
                    })
                );
                assert_eq!(&*body, &plain);
            } else {
                assert!(open(&store, &config, &id).await.is_err(), "{mime}");
            }
            assert_eq!(
                store
                    .read(|tx| tx.scan(Table::Checkpoints, 1, 100))
                    .unwrap(),
                rows
            );
            assert_eq!(store.journal_head().unwrap(), journal);
            if !accepted {
                // A regression must never contact a live CDN during this test.
                // Cache-hit cases above use real valid Opus ciphertext; uncached
                // cases additionally use a refused host as a network backstop.
                envelope.audio.as_mut().unwrap().url =
                    "https://not-a-media-host.invalid/fixture".into();
                store.write(|tx| {
                    tx.delete(Table::Checkpoints,cache_key.as_bytes())?;
                    tx.put_json(Table::Checkpoints,key,1,&serde_json::json!({"status":"decrypted","protobuf":envelope.encode_to_vec()}))
                }).unwrap();
                drop(store);
                let store = open_store(false);
                let rows = store
                    .read(|tx| tx.scan(Table::Checkpoints, 1, 100))
                    .unwrap();
                let journal = store.journal_head().unwrap();
                assert!(list(&store).unwrap().is_empty());
                assert!(open(&store, &config, &id).await.is_err());
                assert_eq!(
                    store
                        .read(|tx| tx.scan(Table::Checkpoints, 1, 100))
                        .unwrap(),
                    rows
                );
                assert_eq!(store.journal_head().unwrap(), journal);
            }
        }
    }

    #[test]
    fn changed_ordinary_source_cannot_adopt_ciphertext_after_reopen() {
        use super::*;
        use crate::{
            model::ids::AccountId,
            store::{MasterKey, OpenOptions, StaticKeySource},
        };
        for change in ["same", "replaced", "metadata", "removed"] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("source.redb");
            let open = |create| {
                ProtocolStore::open(OpenOptions {
                    path: path.clone(),
                    account_id: AccountId::new("fixture").unwrap(),
                    create,
                    key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                        [7; 32],
                    ))),
                })
                .unwrap()
            };
            let store = open(true);
            let image = Image {
                url: "https://mmg.whatsapp.net/test".into(),
                mime: "image/png".into(),
                hash: vec![1; 32],
                key: vec![2; 32],
                enc_hash: vec![3; 32],
                length: 32,
                once: false,
            }
            .encode_to_vec();
            let payload = RawEnvelope {
                image: Some(image),
                ..Default::default()
            }
            .encode_to_vec();
            let source =
                serde_json::to_vec(&serde_json::json!({"status":"decrypted","protobuf":payload}))
                    .unwrap();
            let source = source.as_slice();
            let reservation =
                serde_json::json!({"status":"outcome_unknown","reservation":"original"});
            store
                .write(|tx| {
                    tx.put(Table::Checkpoints, b"received:source", 1, source)?;
                    tx.put_json(Table::Checkpoints, b"download", 1, &reservation)
                })
                .unwrap();
            store
                .write(|tx| {
                    match change {
                        "replaced" => tx.put(
                            Table::Checkpoints,
                            b"received:source",
                            1,
                            br#"{"status":"decrypted","protobuf":[4,5,6]}"#,
                        )?,
                        "metadata" => {
                            let mut changed: serde_json::Value =
                                serde_json::from_slice(source).unwrap();
                            changed["local_note"] = "changed".into();
                            tx.put_json(Table::Checkpoints, b"received:source", 1, &changed)?;
                        }
                        "removed" => {
                            tx.delete(Table::Checkpoints, b"received:source")?;
                        }
                        _ => {}
                    }
                    Ok(())
                })
                .unwrap();
            drop(store);
            let store = open(false);
            let rows = store
                .read(|tx| tx.scan(Table::Checkpoints, 1, 100))
                .unwrap();
            let journal = store.journal_head().unwrap();
            let id = hex::encode(Sha256::digest(b"received:source"));
            assert_eq!(
                ensure_source_available(&store, &id, b"received:source", source).is_ok(),
                change == "same"
            );
            let result = store.write(|tx| {
                ensure_source(tx, b"received:source", source)?;
                settle_download_in(
                    tx,
                    "download",
                    &reservation,
                    &serde_json::json!({"status":"downloaded","body":[1,2,3]}),
                )
            });
            assert_eq!(result.is_ok(), change == "same");
            if change != "same" {
                assert_eq!(store.journal_head().unwrap(), journal);
                assert_eq!(
                    store
                        .read(|tx| tx.scan(Table::Checkpoints, 1, 100))
                        .unwrap(),
                    rows
                );
                // Refusal observations still belong to the attempt, independent
                // of whether its source remains eligible for payload adoption.
                retain_download_refusal_bound(&store, "download", 403, &reservation).unwrap();
            }
        }
    }

    #[test]
    fn late_download_result_cannot_replace_changed_or_settled_reservation_after_reopen() {
        use super::*;
        use crate::{
            model::ids::AccountId,
            store::{MasterKey, OpenOptions, StaticKeySource},
        };
        use std::sync::Arc;
        for status in [
            "missing",
            "outcome_unknown",
            "consumed",
            "server_refused",
            "downloaded",
            "valid",
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("download-owner.redb");
            let open = |create| {
                ProtocolStore::open(OpenOptions {
                    path: path.clone(),
                    account_id: AccountId::new("fixture").unwrap(),
                    create,
                    key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([9; 32]))),
                })
                .unwrap()
            };
            let store = open(true);
            let expected = serde_json::json!({"status":"outcome_unknown","reservation":"original"});
            let current = if status == "valid" {
                expected.clone()
            } else {
                serde_json::json!({"status":status,"reservation":"replacement"})
            };
            if status != "missing" {
                store
                    .write(|tx| tx.put_json(Table::Checkpoints, b"download", 1, &current))
                    .unwrap();
            }
            let rows = store
                .read(|tx| tx.scan(Table::Checkpoints, 1, 100))
                .unwrap();
            let journal = store.journal_head().unwrap();
            let result = serde_json::json!({"status":"downloaded","body":[1,2,3]});
            if status == "valid" {
                settle_download(&store, "download", &expected, &result).unwrap();
                assert!(settle_download(&store, "download", &expected, &result).is_err());
                assert!(retain_download_refusal_bound(&store, "download", 403, &expected).is_err());
            } else {
                assert!(settle_download(&store, "download", &expected, &result).is_err());
                assert!(retain_download_refusal_bound(&store, "download", 403, &expected).is_err());
                assert_eq!(store.journal_head().unwrap(), journal);
                assert_eq!(
                    store
                        .read(|tx| tx.scan(Table::Checkpoints, 1, 100))
                        .unwrap(),
                    rows
                );
                drop(store);
                let store = open(false);
                assert!(settle_download(&store, "download", &expected, &result).is_err());
                assert_eq!(
                    store
                        .read(|tx| tx.scan(Table::Checkpoints, 1, 100))
                        .unwrap(),
                    rows
                );
            }
        }
    }

    #[test]
    fn definite_http_refusal_survives_reopen_without_overwriting_other_outcomes() {
        use super::*;
        use crate::{
            model::ids::AccountId,
            store::{MasterKey, OpenOptions, StaticKeySource},
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("refusal.redb");
        let open = || {
            ProtocolStore::open(OpenOptions {
                path: path.clone(),
                account_id: AccountId::new("media-refusal-test").unwrap(),
                key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                    [3; 32],
                ))),
                create: true,
            })
            .unwrap()
        };
        let store = open();
        let key = "media-download:synthetic-selector";
        assert!(retain_download_refusal(&store, key, 503).is_err());
        for status in [302, 403, 404, 429, 503] {
            store
                .write(|tx| {
                    tx.put_json(
                        Table::Checkpoints,
                        key.as_bytes(),
                        1,
                        &serde_json::json!({"status":"outcome_unknown"}),
                    )
                })
                .unwrap();
            retain_download_refusal(&store, key, status).unwrap();
            assert!(retain_download_refusal(&store, key, 500).is_err());
            let saved: serde_json::Value = store
                .read(|tx| tx.get_json(Table::Checkpoints, key.as_bytes(), 1))
                .unwrap()
                .unwrap();
            assert_eq!(
                saved,
                serde_json::json!({"status":"server_refused", "http_status":status})
            );
        }
        drop(store);
        let store = open();
        let saved: serde_json::Value = store
            .read(|tx| tx.get_json(Table::Checkpoints, key.as_bytes(), 1))
            .unwrap()
            .unwrap();
        assert_eq!(saved["http_status"], 503);
        for prior in ["downloaded", "consumed", "server_refused"] {
            store
                .write(|tx| {
                    tx.put_json(
                        Table::Checkpoints,
                        key.as_bytes(),
                        1,
                        &serde_json::json!({"status":prior,"sentinel":"preserve"}),
                    )
                })
                .unwrap();
            assert!(retain_download_refusal(&store, key, 429).is_err());
            let saved: serde_json::Value = store
                .read(|tx| tx.get_json(Table::Checkpoints, key.as_bytes(), 1))
                .unwrap()
                .unwrap();
            assert_eq!(saved["sentinel"], "preserve");
        }
        assert!(retain_download_refusal(&store, key, 200).is_err());
    }

    #[test]
    fn own_device_media_references_use_original_wrapper_and_clear_with_chat() {
        use super::*;
        use crate::{
            binary::{Encoder, Node, TokenDictionary},
            model::jid::Jid,
            sync::SyncEvent,
        };
        #[derive(Message)]
        struct Sent {
            #[prost(string, tag = "1")]
            destination: String,
            #[prost(bytes = "vec", tag = "2")]
            message: Vec<u8>,
        }
        #[derive(Message)]
        struct Wrapper {
            #[prost(message, optional, tag = "31")]
            sent: Option<Sent>,
        }
        let dir = tempfile::tempdir().unwrap();
        let store = ProtocolStore::open(crate::store::OpenOptions {
            path: dir.path().join("own-media.redb"),
            account_id: crate::model::ids::AccountId::new("fixture").unwrap(),
            create: true,
            key_source: std::sync::Arc::new(crate::store::StaticKeySource::new(
                crate::store::MasterKey::from_bytes([9; 32]),
            )),
        })
        .unwrap();
        let own = Jid::parse("15555550199@s.whatsapp.net").unwrap();
        let source = Jid::parse("12345:2@lid").unwrap();
        store
            .write(|tx| {
                crate::session::AccountRecord {
                    own_jid: Some(own.clone()),
                    registration: crate::session::RegistrationStatus::Registered,
                    ..Default::default()
                }
                .save(tx)?;
                tx.put_json(
                    Table::Checkpoints,
                    b"login-identity",
                    1,
                    &serde_json::json!({"pn":own.to_string(),"lid":"12345@lid"}),
                )
            })
            .unwrap();
        let chat = Jid::parse("67890@lid").unwrap();
        let inner = Envelope {
            image: Some(Image {
                url: "https://mmg.whatsapp.net/fixture".into(),
                mime: "image/png".into(),
                hash: vec![1; 32],
                key: vec![2; 32],
                enc_hash: vec![3; 32],
                length: 42,
                once: false,
            }),
            ..Default::default()
        }
        .encode_to_vec();
        let wrapper = Wrapper {
            sent: Some(Sent {
                destination: chat.to_string(),
                message: inner.clone(),
            }),
        }
        .encode_to_vec();
        // Keep the seal on the synchronized checkpoint, including both
        // envelopes. Quote attribution must still use the recipient chat.
        for tag in [101, 106] {
            let mut image = Envelope::decode(inner.as_slice())
                .unwrap()
                .image
                .unwrap()
                .encode_to_vec();
            image.extend_from_slice(b"\x8a\x01\x03\x0a\x01Q");
            let wrapped = Wrapper {
                sent: Some(Sent {
                    destination: chat.to_string(),
                    message: nested(tag, &nested(1, &nested(3, &image))),
                }),
            }
            .encode_to_vec();
            let body = super::super::own_device::payload(&wrapped, &chat).unwrap();
            let key = b"received-own:67890@lid:WRAPPED";
            let node = Node::new("message")
                .attr("from", source.clone())
                .attr("recipient", chat.clone())
                .attr("id", "WRAPPED")
                .attr("type", "media");
            let event = store
                .write(|tx| {
                    let event = super::super::inbox_events::own_device_message(
                        tx,
                        key,
                        &chat,
                        &node,
                        &body,
                        &[],
                    )?
                    .unwrap();
                    tx.put_json(
                        Table::Checkpoints,
                        key,
                        1,
                        &serde_json::json!({"status":"decrypted","protobuf":wrapped}),
                    )?;
                    Ok(event)
                })
                .unwrap();
            let SyncEvent::NewMessage(message) = event else {
                panic!()
            };
            assert_eq!(
                message.key.direction,
                crate::model::message::Direction::Outgoing
            );
            let media = match (tag, message.content) {
                (101, crate::model::message::MessageContent::MediaQuestion(m))
                | (106, crate::model::message::MessageContent::MediaQuestionReply(m)) => m,
                _ => panic!(),
            };
            let quote = media.quoted.unwrap();
            assert_eq!(quote.key.chat.jid(), &chat);
            assert_eq!(quote.key.id.as_str(), "Q");
            assert_eq!(
                reference_selector(&store, &media.reference).unwrap(),
                hex::encode(Sha256::digest(key))
            );
            store
                .write(|tx| {
                    tx.delete(Table::Checkpoints, key)?;
                    Ok(())
                })
                .unwrap();
            assert!(reference_selector(&store, &media.reference).is_err());
        }
        let key = b"received-own:67890@lid:MEDIA";
        let node = Node::new("message")
            .attr("from", "12345:2@lid")
            .attr("recipient", chat.clone())
            .attr("id", "MEDIA")
            .attr("type", "media");
        let route = Encoder::new(TokenDictionary::comparison_2_26_37_71())
            .encode(&node)
            .unwrap();
        let event = store
            .write(|tx| {
                let event = super::super::inbox_events::own_device_message(
                    tx,
                    key,
                    &chat,
                    &node,
                    &inner,
                    &[],
                )?
                .unwrap();
                tx.put_json(
                    Table::Checkpoints,
                    key,
                    1,
                    &serde_json::json!({"status":"decrypted","source":source,"protobuf":wrapper,"route":route}),
                )?;
                Ok(event)
            })
            .unwrap();
        let SyncEvent::NewMessage(message) = event else {
            panic!("media event missing")
        };
        assert_eq!(
            message.key.direction,
            crate::model::message::Direction::Outgoing
        );
        assert_eq!(message.key.chat.jid(), &chat);
        assert!(message.key.sender.is_none());
        let crate::model::message::MessageContent::Media { reference, .. } = message.content else {
            panic!("media reference missing")
        };
        let id = hex::encode(Sha256::digest(key));
        assert_eq!(reference_selector(&store, &reference).unwrap(), id);
        assert_eq!(list(&store).unwrap()[0].id, id);
        assert!(
            store
                .read(|tx| tx.scan(Table::Outbox, 1, 10))
                .unwrap()
                .is_empty()
        );
        let parent = store
            .read(|tx| tx.get_json::<serde_json::Value>(Table::Checkpoints, key, 1))
            .unwrap();
        for (index, caption) in [(0, Some("new caption")), (1, None)] {
            let mut image = Vec::new();
            // Replacement attachment metadata must not select another attachment.
            prost::encoding::string::encode(
                1,
                &"https://mmg.whatsapp.net/different".to_owned(),
                &mut image,
            );
            prost::encoding::bytes::encode(8, &vec![99; 32], &mut image);
            if let Some(text) = caption {
                prost::encoding::string::encode(3, &text.to_owned(), &mut image);
            }
            let mut replacement = Vec::new();
            prost::encoding::bytes::encode(3, &image, &mut replacement);
            let mut protocol = b"\x0a\x07\x1a\x05MEDIA\x10\x0e".to_vec();
            prost::encoding::bytes::encode(14, &replacement, &mut protocol);
            prost::encoding::int64::encode(15, &(index + 1), &mut protocol);
            let mut body = Vec::new();
            prost::encoding::bytes::encode(12, &protocol, &mut body);
            let update_key = format!("received-own:67890@lid:IMAGE-EDIT-{index}");
            let update_node = Node::new("message")
                .attr("from", source.clone())
                .attr("recipient", chat.clone())
                .attr("id", format!("IMAGE-EDIT-{index}"))
                .attr("type", "media")
                .attr("edit", "1");
            let wrapped = Wrapper {
                sent: Some(Sent {
                    destination: chat.to_string(),
                    message: body.clone(),
                }),
            }
            .encode_to_vec();
            if caption.is_none() {
                let head = store.journal_head().unwrap();
                assert!(
                    store
                        .write(|tx| super::super::inbox_events::own_device_message(
                            tx,
                            update_key.as_bytes(),
                            &chat,
                            &update_node,
                            &body,
                            &[own.clone(), source.to_non_ad()]
                        ))
                        .unwrap()
                        .is_none()
                );
                assert_eq!(store.journal_head().unwrap(), head);
                continue;
            }
            let event = store.write(|tx| {
                let event = super::super::inbox_events::own_device_message(tx,update_key.as_bytes(),&chat,&update_node,&body,&[own.clone(),source.to_non_ad()])?.unwrap();
                tx.put_json(Table::Checkpoints,update_key.as_bytes(),1,&serde_json::json!({"status":"decrypted","source":source,"protobuf":wrapped}))?;
                tx.put_json(Table::Inbox,update_key.as_bytes(),1,&serde_json::json!({"kind":"message_updated"}))?;
                Ok(event)
            }).unwrap();
            let SyncEvent::MessageUpdated(update) = event else {
                panic!("image edit missing")
            };
            let crate::model::message::MessageChange::Edited(content) = update.change else {
                panic!("not edited")
            };
            let crate::model::message::MessageContent::Media {
                reference: edited,
                caption: actual,
                ..
            } = *content
            else {
                panic!("not media")
            };
            assert_eq!(actual.as_deref(), caption);
            assert_eq!(reference_selector(&store, &edited).unwrap(), id);
            assert_eq!(update.key.id.as_str(), "MEDIA");
            assert_eq!(
                update.key.direction,
                crate::model::message::Direction::Outgoing
            );
            assert_eq!(
                store
                    .read(|tx| tx.get_json::<serde_json::Value>(Table::Checkpoints, key, 1))
                    .unwrap(),
                parent
            );
            assert_eq!(list(&store).unwrap().len(), 1);
        }
        let cover = wrap_cover(&inner);
        let original = Wrapper {
            sent: Some(Sent {
                destination: chat.to_string(),
                message: cover,
            }),
        }
        .encode_to_vec();
        let body = super::super::own_device::payload(&original, &chat).unwrap();
        let event=store.write(|tx|{
            tx.put_json(Table::Checkpoints,key,1,&serde_json::json!({"status":"decrypted","source":source,"protobuf":original,"route":route}))?;
            super::super::inbox_events::own_device_message(tx,key,&chat,&node,&body,&[])
        }).unwrap().unwrap();
        let SyncEvent::NewMessage(m) = event else {
            panic!()
        };
        let crate::model::message::MessageContent::EventCover { cover, .. } = m.content else {
            panic!()
        };
        assert_eq!(reference_selector(&store, &cover.reference).unwrap(), id);
        super::super::chat_clear::clear_chat(&store, &chat).unwrap();
        assert!(list(&store).unwrap().is_empty());
        assert!(reference_selector(&store, &reference).is_err());
    }

    #[test]
    fn image_caption_edits_refuse_view_once_quotes_and_mixed_content() {
        assert_eq!(
            caption_fields(b"\x1a\x03\x1a\x01x")
                .unwrap()
                .unwrap()
                .caption,
            Some("x".into())
        );
        // The raw reader keeps presence; MESSAGE_EDIT admission enforces nonempty text.
        assert!(
            super::super::chat_settings::decode_edit(
                b"\x62\x0b\x0a\x03\x1a\x01P\x10\x0e\x72\x02\x1a\x00"
            )
            .is_none()
        );
        assert!(caption_fields(b"\x1a\x03\xc8\x01\x01").unwrap().is_none());
        assert!(
            caption_fields(b"\x1a\x06\x8a\x01\x03\x0a\x01P")
                .unwrap()
                .is_none()
        );
        assert!(caption_fields(b"\x1a\x00\x0a\x01x").unwrap().is_none());
        assert!(caption_fields(b"\x1a\x02\x1a\x01").is_err());
    }

    #[test]
    fn own_video_and_document_edits_use_native_kinds_and_keep_original_attachment_labels() {
        use crate::{binary::Node, model::jid::Jid, sync::SyncEvent};
        for (parent_kind, edit_kind, accepted) in [
            (1, 1, true),
            (3, 3, true),
            (13, 13, true),
            (13, 3, true),
            (3, 13, false),
            (9, 9, true),
            (1, 9, false),
            (9, 1, false),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let store = ProtocolStore::open(crate::store::OpenOptions {
                path: dir.path().join("caption.redb"),
                account_id: crate::model::ids::AccountId::new("fixture").unwrap(),
                create: true,
                key_source: std::sync::Arc::new(crate::store::StaticKeySource::new(
                    crate::store::MasterKey::from_bytes([9; 32]),
                )),
            })
            .unwrap();
            let own = Jid::parse("15555550199@s.whatsapp.net").unwrap();
            let source = own.with_device(4);
            let chat = Jid::parse("67890@lid").unwrap();
            let field = |kind| match kind {
                1 => 3,
                9 => 7,
                _ => 9,
            };
            let wrap = |body: &Vec<u8>| {
                let mut sent = Vec::new();
                prost::encoding::string::encode(1, &chat.to_string(), &mut sent);
                prost::encoding::bytes::encode(2, body, &mut sent);
                let mut wrapper = Vec::new();
                prost::encoding::bytes::encode(31, &sent, &mut wrapper);
                wrapper
            };
            let mut attachment = match parent_kind {
                1 => Image {
                    url: "https://mmg.whatsapp.net/original".into(),
                    mime: "image/png".into(),
                    hash: vec![1; 32],
                    key: vec![2; 32],
                    enc_hash: vec![3; 32],
                    length: 42,
                    once: false,
                }
                .encode_to_vec(),
                9 => Document {
                    url: "https://mmg.whatsapp.net/original".into(),
                    mime: "application/pdf".into(),
                    hash: vec![1; 32],
                    key: vec![2; 32],
                    enc_hash: vec![3; 32],
                    length: Some(42),
                }
                .encode_to_vec(),
                _ => Video {
                    url: "https://mmg.whatsapp.net/original".into(),
                    mime: "video/mp4".into(),
                    hash: vec![1; 32],
                    key: vec![2; 32],
                    enc_hash: vec![3; 32],
                    length: 42,
                    once: false,
                }
                .encode_to_vec(),
            };
            if parent_kind == 13 {
                prost::encoding::bool::encode(8, &true, &mut attachment);
            }
            if parent_kind == 9 {
                prost::encoding::string::encode(8, &"original.pdf".to_owned(), &mut attachment);
            }
            let mut original = Vec::new();
            prost::encoding::bytes::encode(field(parent_kind), &attachment, &mut original);
            let parent_key = b"received-own:67890@lid:P";
            store.write(|tx| {
                crate::session::AccountRecord {own_jid:Some(own.clone()),registration:crate::session::RegistrationStatus::Registered,..Default::default()}.save(tx)?;
                tx.put_json(Table::Checkpoints,parent_key,1,&serde_json::json!({"status":"decrypted","source":source,"protobuf":wrap(&original)}))
            }).unwrap();
            let mut labels = Vec::new();
            prost::encoding::string::encode(
                match edit_kind {
                    1 => 3,
                    9 => 20,
                    _ => 7,
                },
                &"edited".to_owned(),
                &mut labels,
            );
            if edit_kind == 13 {
                prost::encoding::bool::encode(8, &true, &mut labels);
            }
            if edit_kind == 9 {
                prost::encoding::string::encode(8, &"changed.pdf".to_owned(), &mut labels);
                prost::encoding::string::encode(3, &"changed title".to_owned(), &mut labels);
            }
            let mut replacement = Vec::new();
            prost::encoding::bytes::encode(field(edit_kind), &labels, &mut replacement);
            let mut protocol = b"\x0a\x03\x1a\x01P\x10\x0e".to_vec();
            prost::encoding::bytes::encode(14, &replacement, &mut protocol);
            let mut body = Vec::new();
            prost::encoding::bytes::encode(12, &protocol, &mut body);
            assert!(super::super::chat_settings::decode_edit(&body).is_some());
            let node = Node::new("message")
                .attr("from", source)
                .attr("recipient", chat.clone())
                .attr("id", "EDIT")
                .attr("type", "media")
                .attr("edit", "1");
            let snapshot = || {
                store
                    .read(|tx| {
                        Table::ALL
                            .iter()
                            .map(|t| tx.scan(*t, 1, 100))
                            .collect::<Result<Vec<_>>>()
                    })
                    .unwrap()
            };
            let before = snapshot();
            let event = store
                .write(|tx| {
                    super::super::inbox_events::own_device_message(
                        tx,
                        b"received-own:67890@lid:EDIT",
                        &chat,
                        &node,
                        &body,
                        std::slice::from_ref(&own),
                    )
                })
                .unwrap()
                .unwrap();
            if accepted {
                let SyncEvent::MessageUpdated(update) = event else {
                    panic!("missing {parent_kind}/{edit_kind} edit")
                };
                let crate::model::message::MessageChange::Edited(content) = update.change else {
                    panic!("wrong change")
                };
                let crate::model::message::MessageContent::Media {
                    reference,
                    caption,
                    file_name,
                    ..
                } = *content
                else {
                    panic!("wrong content")
                };
                assert_eq!(caption.as_deref(), Some("edited"));
                assert_eq!(
                    file_name.as_deref(),
                    if parent_kind == 9 {
                        Some("original.pdf")
                    } else {
                        None
                    }
                );
                assert_eq!(
                    reference_selector(&store, &reference).unwrap(),
                    hex::encode(Sha256::digest(parent_key))
                );
                assert_eq!(update.key.id.as_str(), "P");
            } else {
                assert!(matches!(event, SyncEvent::UnsupportedMessage(_)));
            }
            assert_eq!(snapshot(), before);
        }
    }

    #[test]
    fn media_edit_caption_presence_preserves_unicode_and_keeps_existing_inspection_bound() {
        for (field, caption_field) in [(3, 3), (7, 20), (9, 7)] {
            for text in [None, Some(""), Some(" "), Some("x")] {
                let mut nested = Vec::new();
                if let Some(text) = text {
                    prost::encoding::string::encode(caption_field, &text.to_owned(), &mut nested);
                }
                let mut replacement = Vec::new();
                prost::encoding::bytes::encode(field, &nested, &mut replacement);
                let mut protocol = b"\x0a\x03\x1a\x01P\x10\x0e".to_vec();
                prost::encoding::bytes::encode(14, &replacement, &mut protocol);
                let mut body = Vec::new();
                prost::encoding::bytes::encode(12, &protocol, &mut body);
                assert_eq!(
                    super::super::chat_settings::decode_edit(&body).is_some(),
                    text.is_some_and(|s| !s.is_empty())
                );
            }
            let mut nested = Vec::new();
            prost::encoding::string::encode(caption_field, &"😀".repeat(1000), &mut nested);
            let mut body = Vec::new();
            prost::encoding::bytes::encode(field, &nested, &mut body);
            let caption = caption_fields(&body).unwrap().unwrap().caption.unwrap();
            assert_eq!(caption.chars().count(), 1000);
            assert_eq!(caption.len(), 4000);
            let mut large = Vec::new();
            prost::encoding::string::encode(caption_field, &("😀".repeat(65536) + "x"), &mut large);
            let mut body = Vec::new();
            prost::encoding::bytes::encode(field, &large, &mut body);
            assert!(caption_fields(&body).is_err());
        }
    }

    #[test]
    fn ordinary_media_events_are_atomic_downloadable_and_exclude_context_and_view_once() {
        use super::*;
        use crate::{
            binary::Node,
            model::{
                ids::{AccountId, EventCursor},
                message::MessageContent,
            },
            store::{ConsumerId, MasterKey, OpenOptions, StaticKeySource},
            sync::SyncEvent,
        };
        let dir = tempfile::tempdir().unwrap();
        let options = || OpenOptions {
            path: dir.path().join("media-events.redb"),
            account_id: AccountId::new("test").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([3; 32]))),
            create: true,
        };
        let store = ProtocolStore::open(options()).unwrap();
        let image = Image {
            url: "https://mmg.whatsapp.net/fixture".into(),
            mime: "image/png".into(),
            hash: vec![1; 32],
            length: 42,
            key: vec![2; 32],
            enc_hash: vec![3; 32],
            once: false,
        };
        #[derive(Message)]
        struct RawImage {
            #[prost(bytes = "vec", tag = "3")]
            image: Vec<u8>,
        }
        let mut image_bytes = image.encode_to_vec();
        // Literal image caption tag 3, UTF-8 length 4.
        image_bytes.extend_from_slice(b"\x1a\x04test");
        let image_payload = RawImage {
            image: image_bytes.clone(),
        }
        .encode_to_vec();
        let audio_payload = Envelope {
            audio: Some(Audio {
                seconds: None,
                waveform: Vec::new(),
                background_argb: None,
                direct_path: String::new(),
                url: "https://mmg.whatsapp.net/fixture".into(),
                mime: "audio/ogg; codecs=opus".into(),
                hash: vec![1; 32],
                length: 42,
                ptt: true,
                key: vec![2; 32],
                enc_hash: vec![3; 32],
                once: false,
            }),
            ..Default::default()
        }
        .encode_to_vec();
        let node = Node::new("message")
            .attr("from", "15555550100@s.whatsapp.net")
            .attr("id", "media-fixture");
        let publish = |tx: &mut crate::store::WriteTx<'_>, key: &[u8], payload: &[u8]| {
            tx.put_json(
                Table::Checkpoints,
                key,
                1,
                &serde_json::json!({"status":"decrypted", "protobuf":payload}),
            )?;
            super::super::inbox_events::publish(tx, key, &node, payload)
        };
        let rollback: Result<()> = store.write(|tx| {
            publish(tx, b"received:image", &image_payload)?;
            Err(Error::Cancelled)
        });
        assert!(rollback.is_err());
        assert_eq!(store.journal_head().unwrap(), EventCursor::START);
        assert!(references(&store).unwrap().is_empty());
        assert!(
            store
                .write(|tx| publish(tx, b"received:image", &image_payload))
                .unwrap()
        );
        assert!(
            store
                .write(|tx| publish(tx, b"received:audio", &audio_payload))
                .unwrap()
        );
        drop(store);
        let store = ProtocolStore::open(options()).unwrap();
        assert!(
            !store
                .write(|tx| publish(tx, b"received:image", &image_payload))
                .unwrap()
        );
        let events = store
            .read_events(&ConsumerId::new("test").unwrap(), EventCursor::START, 10)
            .unwrap();
        assert_eq!(events.events.len(), 2);
        for (index, event) in events.events.iter().enumerate() {
            let SyncEvent::NewMessage(message) = &event.event else {
                panic!("media event missing")
            };
            let MessageContent::Media {
                reference, caption, ..
            } = &message.content
            else {
                panic!("reference missing")
            };
            assert_eq!(
                caption.as_deref(),
                if index == 0 { Some("test") } else { None }
            );
            assert_eq!(
                reference.kind,
                if index == 0 {
                    crate::model::message::MediaKind::Image
                } else {
                    crate::model::message::MediaKind::Audio
                }
            );
            assert!(reference_selector(&store, reference).is_ok());
            assert!(!message.ephemerality.view_once);
        }
        for suffix in [b"\xc8\x01\x01".as_slice(), b"\x8a\x01\x02\x1a\x00"] {
            let mut nested = image_bytes.clone();
            nested.extend_from_slice(suffix);
            let payload = RawImage { image: nested }.encode_to_vec();
            assert!(
                store
                    .write(|tx| event_content(tx, b"received:excluded", &payload, true))
                    .unwrap()
                    .is_none()
            );
        }
        // Literal BWx expiration=60 within contextInfo=17. Projecting context
        // must retain the timer, and retrieval independently enforces it.
        let mut nested = image_bytes.clone();
        nested.extend_from_slice(b"\x8a\x01\x03\xc8\x01\x3c");
        let expiring = RawImage { image: nested }.encode_to_vec();
        let now = (crate::model::time::Timestamp::now().0 / 1000).to_string();
        for (suffix, timestamp, expected) in [
            ("fresh", Some(now.as_str()), true),
            ("expired", Some("1"), false),
            ("unknown", None, false),
        ] {
            let key = format!("received:{suffix}");
            let mut route_node = node.clone();
            if let Some(timestamp) = timestamp {
                route_node = route_node.attr("t", timestamp);
            }
            let route = crate::binary::Encoder::new(
                crate::binary::TokenDictionary::comparison_2_26_37_71(),
            )
            .encode(&route_node)
            .unwrap();
            store.write(|tx| {
                tx.put_json(Table::Checkpoints, key.as_bytes(), 1, &serde_json::json!({"status":"decrypted", "protobuf":expiring, "route":route}))?;
                super::super::inbox_events::publish(tx, key.as_bytes(), &route_node, &expiring)
            }).unwrap();
            let id = hex::encode(Sha256::digest(key.as_bytes()));
            assert_eq!(list(&store).unwrap().iter().any(|v| v.id == id), expected);
        }
        let events = store
            .read_events(&ConsumerId::new("expiry").unwrap(), EventCursor::START, 20)
            .unwrap();
        let SyncEvent::NewMessage(fresh) = &events.events[2].event else {
            panic!("fresh media missing")
        };
        assert_eq!(fresh.ephemerality.expiration_seconds, Some(60));
        assert!(matches!(
            events.events[3].event,
            SyncEvent::UnsupportedMessage(_)
        ));
        assert!(matches!(
            events.events[4].event,
            SyncEvent::UnsupportedMessage(_)
        ));
        let MessageContent::Media { reference, .. } = &fresh.content else {
            panic!("media missing")
        };
        assert!(reference_selector(&store, reference).is_ok());
        // Replace only the synthetic saved timestamp with an expired one to
        // prove existing references recheck the current authenticated record.
        let old_route =
            crate::binary::Encoder::new(crate::binary::TokenDictionary::comparison_2_26_37_71())
                .encode(&node.clone().attr("t", "1"))
                .unwrap();
        store.write(|tx| tx.put_json(Table::Checkpoints, b"received:fresh", 1, &serde_json::json!({"status":"decrypted", "protobuf":expiring, "route":old_route}))).unwrap();
        assert!(reference_selector(&store, reference).is_err());
    }
    #[test]
    fn attachment_expiry_matches_explicit_java_time_for_route_and_capture() {
        use crate::{
            binary::{Encoder, Node, TokenDictionary},
            model::{ids::AccountId, time::Timestamp},
            store::{MasterKey, OpenOptions, StaticKeySource},
        };
        let dir = tempfile::tempdir().unwrap();
        let store = ProtocolStore::open(OpenOptions {
            path: dir.path().join("media-times.redb"),
            account_id: AccountId::new("test").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([3; 32]))),
            create: true,
        })
        .unwrap();
        let oracle: serde_json::Value = serde_json::from_str(include_str!(
            "../../fixtures/mex/2.26.37.71-numeric-reference.json"
        ))
        .unwrap();
        let now = Timestamp::now().0;
        let mut cases: Vec<(Option<String>, bool)> = oracle["cases"]
            .as_array()
            .unwrap()
            .iter()
            .map(|case| {
                let valid = case["valid"].as_bool().unwrap();
                let scaled = case["scaled"].as_str().unwrap().parse::<i64>().unwrap();
                (
                    Some(case["input"].as_str().unwrap().to_owned()),
                    valid && scaled.saturating_add(60000) > now,
                )
            })
            .collect();
        cases.push((None, false));
        let future = (now / 1000 + 3600).to_string();
        let future_bmp: String = future
            .chars()
            .map(|c| char::from_u32('٠' as u32 + c.to_digit(10).unwrap()).unwrap())
            .collect();
        cases.push((Some(future_bmp), true));
        for (time, expected) in cases {
            let mut node = Node::new("message")
                .attr("from", "15555550100@s.whatsapp.net")
                .attr("id", "fixture");
            if let Some(time) = &time {
                node = node.attr("t", time.clone());
            }
            let route = Encoder::new(TokenDictionary::comparison_2_26_37_71())
                .encode(&node)
                .unwrap();
            let direct = serde_json::json!({"route":route});
            assert_eq!(
                store.read(|tx| unexpired(tx, &direct, 60)).unwrap(),
                expected,
                "direct {time:?}"
            );
            let capture_key = b"capture:fixture";
            store
                .write(|tx| tx.put_json(Table::Checkpoints, capture_key, 1, &route))
                .unwrap();
            let historical = serde_json::json!({"capture":capture_key.to_vec()});
            assert_eq!(
                store.read(|tx| unexpired(tx, &historical, 60)).unwrap(),
                expected,
                "capture {time:?}"
            );
        }
        assert!(
            !store
                .read(|tx| unexpired(tx, &serde_json::json!({}), 60))
                .unwrap()
        );
    }
    use super::*;
    #[cfg(feature = "comparison-client")]
    #[tokio::test]
    async fn public_client_downloads_cached_media_without_connecting() {
        use crate::{
            WhatsAppClient,
            model::ids::AccountId,
            session::{AccountRecord, RegistrationStatus},
            store::{MasterKey, OpenOptions, StaticKeySource},
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("account.redb");
        let keys = std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([9; 32])));
        let store = ProtocolStore::open(OpenOptions {
            path: path.clone(),
            account_id: AccountId::new("test").unwrap(),
            key_source: keys.clone(),
            create: true,
        })
        .unwrap();
        let mut config: LabRegistrationConfig =
            serde_json::from_str(crate::registration::request::TEMPLATE_JSON).unwrap();
        config.token = Zeroizing::new("offline-fixture".into());
        let encrypted = crate::signal::image::encrypt(b"synthetic image fixture").unwrap();
        let protobuf = Envelope {
            image: Some(Image {
                url: "https://mmg.whatsapp.net/offline-fixture".into(),
                mime: "image/png".into(),
                hash: encrypted.plaintext_hash.to_vec(),
                length: encrypted.plaintext_len,
                key: encrypted.media_key.to_vec(),
                enc_hash: encrypted.encrypted_hash.to_vec(),
                once: false,
            }),
            document: None,
            audio: None,
            sticker: None,
            video: None,
            ptv: None,
            once: None,
            once_v2: None,
            once_ext: None,
        }
        .encode_to_vec();
        let audio = Envelope {
            audio: Some(Audio {
                url: "https://mmg.whatsapp.net/audio-fixture".into(),
                mime: "audio/ogg; codecs=opus".into(),
                ptt: true,
                waveform: vec![12, 34],
                length: 32,
                key: vec![1; 32],
                hash: vec![2; 32],
                enc_hash: vec![3; 32],
                ..Default::default()
            }),
            ..Default::default()
        }
        .encode_to_vec();
        let id = hex::encode(Sha256::digest(b"received:cached-fixture"));
        store
            .write(|tx| {
                AccountRecord {
                    phone: Some(config.phone.clone()),
                    registration: RegistrationStatus::Registered,
                    ..Default::default()
                }
                .save(tx)?;
                tx.put_json(
                    Table::Checkpoints,
                    b"received:waveform-fixture",
                    1,
                    &serde_json::json!({"status":"decrypted","protobuf":audio}),
                )?;
                tx.put_json(
                    Table::Checkpoints,
                    b"received:cached-fixture",
                    1,
                    &serde_json::json!({"status":"decrypted","protobuf":protobuf}),
                )?;
                tx.put_json(
                    Table::Checkpoints,
                    format!("media-download:{id}").as_bytes(),
                    1,
                    &serde_json::json!({"status":"downloaded","body":encrypted.body}),
                )
            })
            .unwrap();
        drop(store);
        let client = WhatsAppClient::builder()
            .store_path(path)
            .account_id(AccountId::new("test").unwrap())
            .key_source(keys)
            .create_store(false)
            .comparison_transport(config)
            .build()
            .await
            .unwrap();
        let refs = client.received_media().await.unwrap();
        let audio = refs
            .iter()
            .find(|r| r.kind == crate::model::message::MediaKind::Audio)
            .unwrap();
        assert_eq!(
            client
                .audio_waveform(audio)
                .await
                .unwrap()
                .unwrap()
                .as_slice(),
            &[12, 34]
        );
        let reference = refs
            .into_iter()
            .find(|r| r.kind == crate::model::message::MediaKind::Image)
            .unwrap();
        assert!(client.audio_waveform(&reference).await.is_err());
        let sink = dir.path().join("download.bin");
        assert_eq!(
            client
                .download_media(&reference, sink.clone())
                .await
                .unwrap(),
            encrypted.plaintext_len
        );
        assert_eq!(std::fs::read(&sink).unwrap(), b"synthetic image fixture");
        assert!(client.download_media(&reference, sink).await.is_err());
        assert!(matches!(
            client.connection_state().borrow().state,
            crate::runtime::ConnectionState::Stopped
        ));
        client.shutdown().await;
    }

    // Literal APK 2.26.37.71 BZC wire tags, independently of Sticker's encoder.
    fn sticker_fixture(encrypted: &crate::signal::image::EncryptedImage) -> Vec<u8> {
        let mut body = Vec::new();
        for (tag, value) in [
            (0x0a, b"https://mmg.whatsapp.net/sticker-fixture".as_slice()),
            (0x12, encrypted.plaintext_hash.as_slice()),
            (0x1a, encrypted.encrypted_hash.as_slice()),
            (0x22, encrypted.media_key.as_slice()),
            (0x2a, b"image/webp".as_slice()),
        ] {
            body.extend_from_slice(&[tag, value.len() as u8]);
            body.extend_from_slice(value);
        }
        assert!(encrypted.plaintext_len < 128);
        body.extend_from_slice(&[0x48, encrypted.plaintext_len as u8]);
        assert!(body.len() < 256);
        let mut payload = vec![0xd2, 0x01]; // Message.stickerMessage=26.
        prost::encoding::encode_varint(body.len() as u64, &mut payload);
        payload.extend(body);
        payload
    }

    #[test]
    fn sticker_audio_literal_dhn_is_nested_and_redacted() {
        // Literal Di4 field 26 containing Dhn, including directPath but no URL/PTT.
        let mut audio = vec![0x12, 9];
        audio.extend_from_slice(b"audio/mp4");
        audio.extend([0x20, 42, 0x28, 3, 0x3a, 32]);
        audio.extend([7; 32]);
        audio.extend([0x4a, 7]);
        audio.extend_from_slice(b"/secret");
        let mut body = vec![0xd2, 1, audio.len() as u8];
        body.extend(audio);
        let sticker = Sticker::decode(body.as_slice()).unwrap();
        let sound = sticker.audio.unwrap();
        assert_eq!(
            serde_json::to_value(sticker_audio(&sound)).unwrap(),
            serde_json::json!({"bytes":42,"seconds":3,"format":"m4a"})
        );
        let enc = crate::signal::image::encrypt(b"fixture").unwrap();
        let mut envelope = Envelope::decode(sticker_fixture(&enc).as_slice()).unwrap();
        envelope.sticker.as_mut().unwrap().audio = Some(sound);
        let d = descriptor(&envelope.encode_to_vec()).unwrap().unwrap();
        assert_eq!(d.kind, MediaKind::Sticker);
        assert_eq!(d.length, enc.plaintext_len);
        assert_eq!(d.sticker.unwrap().audio.unwrap().bytes, 42);
        assert_eq!(d.key, enc.media_key.as_slice());
        envelope
            .sticker
            .as_mut()
            .unwrap()
            .audio
            .as_mut()
            .unwrap()
            .once = true;
        assert!(
            descriptor(&envelope.encode_to_vec())
                .unwrap()
                .unwrap()
                .sticker
                .is_none()
        );
    }

    #[test]
    fn sticker_audio_fresh_metadata_boundaries() {
        let mut a = Audio {
            key: vec![1; 32],
            url: "https://example.invalid".into(),
            length: 1,
            ..Default::default()
        };
        for (mime, format) in [
            ("audio/mpeg", "mp3"),
            ("audio/amr", "amr"),
            ("audio/mp4", "m4a"),
            ("audio/aac", "aac"),
            ("audio/ogg; codecs=opus", "opus"),
        ] {
            a.mime = mime.into();
            assert_eq!(
                serde_json::to_value(sticker_audio(&a)).unwrap(),
                serde_json::json!({"bytes":1,"format":format})
            );
        }
        for mime in [
            "audio/ogg",
            "audio/ogg; codecs=OPUS",
            " audio/mp4",
            "audio/mpeg ",
        ] {
            a.mime = mime.into();
            assert!(sticker_audio(&a).is_none());
        }
        a.mime = "audio/aac".into();
        for length in [0, 1u64 << 63, u64::MAX] {
            a.length = length;
            assert!(sticker_audio(&a).is_none());
        }
        a.length = i64::MAX as u64;
        for n in [0, 1, 31, 32, 33] {
            a.key = vec![0; n];
            assert_eq!(sticker_audio(&a).is_some(), n == 32);
            a.key = vec![0; 32];
            a.hash = vec![0; n];
            assert_eq!(sticker_audio(&a).is_some(), n == 0 || n == 32);
            a.hash.clear();
            a.enc_hash = vec![0; n];
            assert_eq!(sticker_audio(&a).is_some(), n == 0 || n == 32);
            a.enc_hash.clear();
        }
        a.url.clear();
        assert!(sticker_audio(&a).is_none());
    }

    #[test]
    fn sticker_display_fields_preserve_presence() {
        let encrypted = crate::signal::image::encrypt(b"fixture").unwrap();
        let payload = sticker_fixture(&encrypted);
        let mut envelope = Envelope::decode(payload.as_slice()).unwrap();
        assert!(descriptor(&payload).unwrap().unwrap().sticker.is_none());
        let sticker = envelope.sticker.as_mut().unwrap();
        sticker.width = Some(u32::MAX);
        sticker.animated = Some(false);
        let d = descriptor(&envelope.encode_to_vec()).unwrap().unwrap();
        assert_eq!(
            serde_json::to_value(d.sticker).unwrap(),
            serde_json::json!({"width":u32::MAX,"animated":false})
        );
    }

    #[test]
    fn sticker_literal_schema_crypto_and_exclusion_guards() {
        // Synthetic crypto plaintext: this test does not claim renderer validity.
        let encrypted = crate::signal::image::encrypt(b"sticker crypto fixture").unwrap();
        let payload = sticker_fixture(&encrypted);
        let mut d = descriptor(&payload).unwrap().unwrap();
        assert_eq!(d.kind, MediaKind::Sticker);
        assert_eq!(
            &*decrypt(&d, &encrypted.body).unwrap(),
            b"sticker crypto fixture"
        );
        media_url(&d).unwrap();
        d.hash[0] ^= 1;
        assert!(decrypt(&d, &encrypted.body).is_err());
        d.hash[0] ^= 1;
        d.length += 1;
        assert!(decrypt(&d, &encrypted.body).is_err());
        d.length -= 1;
        let mut corrupted = encrypted.body.clone();
        corrupted[0] ^= 1;
        assert!(decrypt(&d, &corrupted).is_err());
        assert!(
            crate::signal::image::decrypt_audio(
                &encrypted.body,
                &encrypted.media_key,
                &encrypted.encrypted_hash,
                &encrypted.plaintext_hash,
                encrypted.plaintext_len
            )
            .is_err()
        );
        d.mime = "image/png".into();
        assert!(media_url(&d).is_err());
        let mut mixed = payload.clone();
        mixed.extend_from_slice(b"\x1a\x00"); // ImageMessage alongside sticker.
        assert!(descriptor(&mixed).is_err());
        let mut wrapped = payload.clone();
        wrapped.extend_from_slice(b"\xaa\x02\x00"); // viewOnceMessage=37.
        assert!(descriptor(&wrapped).unwrap().is_none());
        let mut envelope = Envelope::decode(payload.as_slice()).unwrap();
        envelope.sticker.as_mut().unwrap().lottie = true;
        assert!(descriptor(&envelope.encode_to_vec()).unwrap().is_none());
    }

    #[tokio::test]
    async fn sticker_projection_reference_and_cached_retrieval() {
        use crate::{
            model::ids::AccountId,
            store::{MasterKey, OpenOptions, StaticKeySource},
        };
        let dir = tempfile::tempdir().unwrap();
        let store = ProtocolStore::open(OpenOptions {
            path: dir.path().join("stickers.redb"),
            account_id: AccountId::new("test").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([7; 32]))),
            create: true,
        })
        .unwrap();
        let mut config: LabRegistrationConfig =
            serde_json::from_str(crate::registration::request::TEMPLATE_JSON).unwrap();
        config.token = Zeroizing::new("offline-fixture".into());
        let encrypted = crate::signal::image::encrypt(b"sticker crypto fixture").unwrap();
        let mut payload = sticker_fixture(&encrypted);
        // Di4 literal wire tags, independent of the Rust encoder. The label
        // and emoji are private, and explicit false differs from absence.
        let extra = [
            0x30, 0x80, 0x02, 0x38, 0x80, 0x04, 0x68, 1, 0x98, 1, 0, 0xa0, 1, 1, 0xb2, 1, 3, b'c',
            b'a', b't', 0xca, 1, 1, b'x', 0x90, 1, 0, 0xc0, 1, 2,
        ];
        let mut body = RawEnvelope::decode(payload.as_slice())
            .unwrap()
            .sticker
            .unwrap();
        body.extend(extra);
        payload = vec![0xd2, 1];
        prost::encoding::encode_varint(body.len() as u64, &mut payload);
        payload.extend(body);
        let key = b"received:sticker-fixture";
        let id = hex::encode(Sha256::digest(key));
        let content = store
            .write(|tx| {
                crate::session::AccountRecord {
                    phone: Some(config.phone.clone()),
                    registration: crate::session::RegistrationStatus::Registered,
                    ..Default::default()
                }
                .save(tx)?;
                tx.put_json(
                    Table::Checkpoints,
                    key,
                    1,
                    &serde_json::json!({"status":"decrypted","protobuf":payload}),
                )?;
                tx.put_json(
                    Table::Checkpoints,
                    format!("media-download:{id}").as_bytes(),
                    1,
                    &serde_json::json!({"status":"downloaded","body":encrypted.body}),
                )?;
                event_content(tx, key, &payload, true)
            })
            .unwrap()
            .unwrap()
            .0;
        let crate::model::message::MessageContent::Media {
            reference, caption, ..
        } = content
        else {
            panic!("missing sticker");
        };
        assert_eq!(reference.kind, crate::model::message::MediaKind::Sticker);
        assert!(caption.is_none());
        assert_eq!(reference_selector(&store, &reference).unwrap(), id);
        assert_eq!(references(&store).unwrap().len(), 1);
        let entries = list(&store).unwrap();
        assert_eq!(
            serde_json::to_value(entries).unwrap(),
            serde_json::json!([{
                "id": id, "kind":"sticker", "bytes": encrypted.plaintext_len,
                "sticker":{"width":512, "height":256, "animated":true, "avatar":false, "ai":true}
            }])
        );
        let serialized = serde_json::to_string(&reference).unwrap();
        assert!(!serialized.contains("whatsapp.net"));
        assert!(!serialized.contains(&hex::encode(encrypted.media_key)));
        let (kind, plain) = open(&store, &config, &id).await.unwrap();
        assert_eq!(kind, MediaKind::Sticker);
        assert_eq!(&*plain, b"sticker crypto fixture");
        // Keep private fields outside the download descriptor's reduced schema.
        let mut was = RawEnvelope::decode(payload.as_slice())
            .unwrap()
            .sticker
            .unwrap();
        let webp = nested(5, b"image/webp");
        let pos = was.windows(webp.len()).position(|s| s == webp).unwrap();
        was.splice(pos..pos + webp.len(), nested(5, b"application/was"));
        was.extend_from_slice(b"\xa8\x01\x01\x50\x2a");
        let wrapped = nested(74, &nested(1, &nested(26, &was)));
        let node = crate::binary::Node::new("message")
            .attr("from", "15555550100@s.whatsapp.net")
            .attr("id", "wrapped");
        store
            .write(|tx| {
                tx.put_json(
                    Table::Checkpoints,
                    key,
                    1,
                    &serde_json::json!({"status":"decrypted","protobuf":wrapped}),
                )?;
                assert!(super::super::inbox_events::publish(
                    tx, key, &node, &wrapped
                )?);
                assert!(!super::super::inbox_events::publish(
                    tx, key, &node, &wrapped
                )?);
                Ok(())
            })
            .unwrap();
        let batch = store
            .read_events(
                &crate::store::ConsumerId::new("was").unwrap(),
                crate::model::ids::EventCursor::START,
                10,
            )
            .unwrap();
        let crate::sync::SyncEvent::NewMessage(m) = &batch.events.last().unwrap().event else {
            panic!()
        };
        let crate::model::message::MessageContent::Media {
            reference: was_ref, ..
        } = &m.content
        else {
            panic!()
        };
        let display = m.sticker_display.as_ref().unwrap();
        assert_eq!(display.display_flags, Some(3));
        assert_eq!(display.animated, Some(true));
        assert_eq!(display.media_key_timestamp_ms, Some(42000));
        assert_eq!(display.accessibility_label.as_deref(), Some("cat"));
        assert_eq!(display.emojis.as_deref(), Some("x"));
        assert_eq!(display.premium, Some(2));
        assert_eq!(display.sent_timestamp, Some(0));
        assert_eq!(format!("{display:?}"), "StickerDisplay([redacted])");
        assert_eq!(was_ref.mime_type, "application/was");
        assert_eq!(reference_selector(&store, was_ref).unwrap(), id);
        assert!(reference_selector(&store, &reference).is_err());
        assert_eq!(list(&store).unwrap()[0].kind, MediaKind::LottieSticker);
        let path = dir.path().join("fixture.was");
        save(&store, &config, &id, &path).await.unwrap();
        assert_eq!(std::fs::read(path).unwrap(), b"sticker crypto fixture");
        assert!(
            ordinary_body(&nested(74, &nested(1, &payload)))
                .unwrap()
                .is_none()
        );
        // Valid cached ciphertext cannot override unsupported MIME/Lottie
        // metadata. ASCII case variants match the pinned native WebP rule.
        for (mime, lottie, accepted) in [
            ("IMAGE/WEBP", false, true),
            ("Image/WebP", false, true),
            ("image/webp; codec=other", false, false),
            (" image/webp", false, false),
            ("image/webp ", false, false),
            ("image/png", false, false),
            ("application/was", true, true),
            ("APPLICATION/WAS", true, true),
            ("application/was", false, false),
            (" application/was", true, false),
            ("application/was;test", true, false),
            ("image/webp", true, false),
        ] {
            let mut envelope = Envelope::decode(payload.as_slice()).unwrap();
            let sticker = envelope.sticker.as_mut().unwrap();
            sticker.mime = mime.into();
            sticker.lottie = lottie;
            store.write(|tx| {
                tx.put_json(Table::Checkpoints,key,1,&serde_json::json!({"status":"decrypted","protobuf":envelope.encode_to_vec()}))?;
                tx.put_json(Table::Checkpoints,format!("media-download:{id}").as_bytes(),1,
                    &serde_json::json!({"status":"downloaded","body":encrypted.body}))
            }).unwrap();
            let rows = store
                .read(|tx| tx.scan(Table::Checkpoints, 1, 100))
                .unwrap();
            let journal = store.journal_head().unwrap();
            assert_eq!(list(&store).unwrap().len(), usize::from(accepted), "{mime}");
            assert_eq!(
                references(&store).unwrap().len(),
                usize::from(accepted),
                "{mime}"
            );
            if accepted {
                assert_eq!(
                    &*open(&store, &config, &id).await.unwrap().1,
                    b"sticker crypto fixture"
                );
            } else {
                assert!(open(&store, &config, &id).await.is_err(), "{mime}");
            }
            assert_eq!(
                store
                    .read(|tx| tx.scan(Table::Checkpoints, 1, 100))
                    .unwrap(),
                rows
            );
            assert_eq!(store.journal_head().unwrap(), journal);
            if !accepted {
                // Refused host prevents a regression from issuing live traffic
                // after removing the cache; selector assertions prove MIME gating.
                envelope.sticker.as_mut().unwrap().url =
                    "https://not-a-media-host.invalid/fixture".into();
                store.write(|tx| {
                    tx.delete(Table::Checkpoints,format!("media-download:{id}").as_bytes())?;
                    tx.put_json(Table::Checkpoints,key,1,&serde_json::json!({"status":"decrypted","protobuf":envelope.encode_to_vec()}))
                }).unwrap();
                let rows = store
                    .read(|tx| tx.scan(Table::Checkpoints, 1, 100))
                    .unwrap();
                let journal = store.journal_head().unwrap();
                assert!(list(&store).unwrap().is_empty());
                assert!(open(&store, &config, &id).await.is_err());
                assert_eq!(
                    store
                        .read(|tx| tx.scan(Table::Checkpoints, 1, 100))
                        .unwrap(),
                    rows
                );
                assert_eq!(store.journal_head().unwrap(), journal);
            }
        }
        // Mixed messages must never publish a sticker event.
        let mut mixed = payload.clone();
        mixed.extend_from_slice(b"\x0a\x01x");
        assert!(
            store
                .write(|tx| event_content(tx, key, &mixed, true))
                .unwrap()
                .is_none()
        );
        // BZC contextInfo=17 quotedMessage without stanzaId names no target and
        // refuses even when quotes are allowed.
        let mut envelope = Envelope::decode(payload.as_slice()).unwrap();
        let mut nested = envelope.sticker.take().unwrap().encode_to_vec();
        nested.extend_from_slice(b"\x8a\x01\x02\x1a\x00");
        let mut quoted = vec![0xd2, 0x01];
        prost::encoding::encode_varint(nested.len() as u64, &mut quoted);
        quoted.extend(nested);
        assert!(
            store
                .write(|tx| event_content(tx, key, &quoted, true))
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn quoted_media_replies_project_with_text_reply_attribution() {
        use super::*;
        use crate::{
            binary::Node,
            model::{
                ids::{AccountId, EventCursor},
                message::{Direction, MessageContent},
            },
            store::{ConsumerId, MasterKey, OpenOptions, StaticKeySource},
            sync::SyncEvent,
        };
        let dir = tempfile::tempdir().unwrap();
        let store = ProtocolStore::open(OpenOptions {
            path: dir.path().join("quoted-media.redb"),
            account_id: AccountId::new("test").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([4; 32]))),
            create: true,
        })
        .unwrap();
        store
            .write(|tx| {
                tx.put_json(
                    Table::Checkpoints,
                    b"login-identity",
                    1,
                    &serde_json::json!({"pn":"15555550999@s.whatsapp.net","lid":"99999@lid"}),
                )
            })
            .unwrap();
        #[derive(Message)]
        struct RawImage {
            #[prost(bytes = "vec", tag = "3")]
            image: Vec<u8>,
        }
        // BWx contextInfo=17 with stanzaId=1, optional participant=2 and a
        // quotedMessage=3 conversation, appended to an ordinary image.
        let with_body = |stanza: Option<&str>, participant: Option<&str>, body: &[u8]| {
            let mut context = Vec::new();
            if let Some(stanza) = stanza {
                prost::encoding::string::encode(1, &stanza.to_owned(), &mut context);
            }
            if let Some(participant) = participant {
                prost::encoding::string::encode(2, &participant.to_owned(), &mut context);
            }
            prost::encoding::bytes::encode(3, &body.to_vec(), &mut context);
            let mut nested = Image {
                url: "https://mmg.whatsapp.net/fixture".into(),
                mime: "image/png".into(),
                hash: vec![1; 32],
                length: 42,
                key: vec![2; 32],
                enc_hash: vec![3; 32],
                once: false,
            }
            .encode_to_vec();
            prost::encoding::bytes::encode(17, &context, &mut nested);
            RawImage { image: nested }.encode_to_vec()
        };
        let image = |id, author| with_body(id, author, b"\x0a\x02hi");
        let call = b"\xaa\x04\x06\x08\x01\x10\x03\x20\x02";
        let direct = |id: &str| {
            Node::new("message")
                .attr("from", "15555550100@s.whatsapp.net")
                .attr("id", id.to_owned())
        };
        let group = |id: &str| {
            Node::new("message")
                .attr("from", "120363000000000001@g.us")
                .attr("participant", "15555550102@s.whatsapp.net")
                .attr("id", id.to_owned())
        };
        let cases = [
            // Direct, no participant: the quoted message is the sender's own.
            (
                direct("Q1"),
                image(Some("ORIG1"), None),
                Some((
                    Direction::Incoming,
                    Some("15555550100@s.whatsapp.net"),
                    "ORIG1",
                )),
            ),
            // Participant names this account: our outgoing message.
            (
                direct("Q2"),
                image(Some("ORIG2"), Some("15555550999@s.whatsapp.net")),
                Some((Direction::Outgoing, None, "ORIG2")),
            ),
            // Group: the quoted author is a third member, not the replier.
            (
                group("Q3"),
                image(Some("ORIG3"), Some("15555550103@s.whatsapp.net")),
                Some((
                    Direction::Incoming,
                    Some("15555550103@s.whatsapp.net"),
                    "ORIG3",
                )),
            ),
            (
                direct("Q6"),
                with_body(Some("CALL1"), Some("15555550999@s.whatsapp.net"), call),
                Some((Direction::Outgoing, None, "CALL1")),
            ),
            (
                group("Q7"),
                with_body(Some("CALL2"), Some("15555550103@s.whatsapp.net"), call),
                Some((
                    Direction::Incoming,
                    Some("15555550103@s.whatsapp.net"),
                    "CALL2",
                )),
            ),
            (
                direct("Q8"),
                with_body(Some("BAD"), None, &call[..5]),
                Some((
                    Direction::Incoming,
                    Some("15555550100@s.whatsapp.net"),
                    "BAD",
                )),
            ),
            (direct("Q9"), with_body(None, None, call), None),
            // quotedMessage without stanzaId names no target: opaque.
            (direct("Q4"), image(None, None), None),
            // An unrepresentable stanza ID stays opaque too.
            (direct("Q5"), image(Some(""), None), None),
        ];
        for (node, payload, _) in &cases {
            let id = node.get_attr("id").unwrap().as_text().unwrap();
            let key = format!("received:quoted:{id}");
            store
                .write(|tx| {
                    tx.put_json(
                        Table::Checkpoints,
                        key.as_bytes(),
                        1,
                        &serde_json::json!({"status":"decrypted", "protobuf":payload}),
                    )?;
                    super::super::inbox_events::publish(tx, key.as_bytes(), node, payload)
                })
                .unwrap();
        }
        let wrapped = [101, 106, 118];
        for tag in wrapped {
            let id = format!("WRAP{tag}");
            let node = direct(&id);
            let key = format!("received:quoted:{id}");
            let payload = nested(tag, &nested(1, &with_body(Some("CALL3"), None, call)));
            store
                .write(|tx| {
                    tx.put_json(
                        Table::Checkpoints,
                        key.as_bytes(),
                        1,
                        &serde_json::json!({"status":"decrypted", "protobuf":payload}),
                    )?;
                    super::super::inbox_events::publish(tx, key.as_bytes(), &node, &payload)
                })
                .unwrap();
        }
        drop(store);
        let store = ProtocolStore::open(OpenOptions {
            path: dir.path().join("quoted-media.redb"),
            account_id: AccountId::new("test").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([4; 32]))),
            create: false,
        })
        .unwrap();
        let events = store
            .read_events(&ConsumerId::new("test").unwrap(), EventCursor::START, 20)
            .unwrap();
        assert_eq!(events.events.len(), cases.len() + wrapped.len());
        for (tag, event) in wrapped.into_iter().zip(&events.events[cases.len()..]) {
            let SyncEvent::NewMessage(m) = &event.event else {
                panic!("missing wrapper {tag}")
            };
            let row = crate::model::call_log::CallHistoryRow::reconcile(m, None);
            if tag == 118 {
                assert!(matches!(m.content, MessageContent::Spoiler(_)));
                assert!(m.quoted_call.is_none() && row.is_none());
            } else {
                assert!(matches!(
                    m.content,
                    MessageContent::MediaQuestion(_) | MessageContent::MediaQuestionReply(_)
                ));
                assert_eq!(row.unwrap().key.call_id, "call:CALL3");
            }
        }
        for (event, (_, _, expected)) in events.events.iter().zip(&cases) {
            match expected {
                None => assert!(matches!(event.event, SyncEvent::UnsupportedMessage(_))),
                Some((direction, sender, id)) => {
                    let SyncEvent::NewMessage(message) = &event.event else {
                        panic!("quoted media event missing")
                    };
                    let MessageContent::Media {
                        quoted: Some(quoted),
                        ..
                    } = &message.content
                    else {
                        panic!("quote missing")
                    };
                    assert_eq!(quoted.key.direction, *direction);
                    assert_eq!(quoted.key.id.as_str(), *id);
                    assert_eq!(
                        quoted.key.sender.as_ref().map(|s| s.to_jid().to_string()),
                        sender.map(str::to_owned)
                    );
                    let snapshot = crate::model::call_log::CallHistoryRow::reconcile(message, None);
                    if id.starts_with("CALL") {
                        let row = snapshot.unwrap();
                        assert_eq!(row.key.call_id, format!("call:{id}"));
                        assert_eq!(row.key.from_me, *direction == Direction::Outgoing);
                        assert_eq!(row.key.user, sender.unwrap_or("15555550100@s.whatsapp.net"));
                        assert_eq!(
                            (row.result, row.video, row.timestamp_ms),
                            (4, true, Some(0))
                        );
                        assert_eq!(row.group.is_some(), *id == "CALL2");
                    } else {
                        assert!(snapshot.is_none() && message.quoted_call.is_none());
                    }
                    assert_eq!(quoted.key.chat, message.key.chat);
                }
            }
        }
    }

    fn document_fixture() -> crate::signal::image::EncryptedImage {
        read_document_fixture(include_str!("../../tests/fixtures/document-media.json"))
    }

    fn read_document_fixture(json: &str) -> crate::signal::image::EncryptedImage {
        let f: serde_json::Value = serde_json::from_str(json).unwrap();
        let bytes = |name: &str| hex::decode(f[name].as_str().unwrap()).unwrap();
        crate::signal::image::EncryptedImage {
            media_key: Zeroizing::new(bytes("media_key").try_into().unwrap()),
            body: bytes("body"),
            plaintext_hash: bytes("plaintext_hash").try_into().unwrap(),
            encrypted_hash: bytes("encrypted_hash").try_into().unwrap(),
            plaintext_len: f["plaintext"].as_str().unwrap().len() as u64,
        }
    }
    fn document_payload(f: &crate::signal::image::EncryptedImage, suffix: &[u8]) -> Vec<u8> {
        let mut body = Vec::new();
        // Literal BZB tags: hash=4, length=5, mediaKey=7, encHash=9.
        for (tag, value) in [
            (
                0x0a,
                b"https://mmg.whatsapp.net/document-fixture".as_slice(),
            ),
            (0x12, b"text/plain".as_slice()),
            (0x22, f.plaintext_hash.as_slice()),
            (0x3a, f.media_key.as_slice()),
            (0x4a, f.encrypted_hash.as_slice()),
        ] {
            body.extend_from_slice(&[tag, value.len() as u8]);
            body.extend_from_slice(value);
        }
        body.extend_from_slice(&[0x28, f.plaintext_len as u8]);
        body.extend_from_slice(suffix);
        let mut out = vec![0x3a]; // BZc.documentMessage=7.
        prost::encoding::encode_varint(body.len() as u64, &mut out);
        out.extend(body);
        out
    }
    #[test]
    fn document_literal_schema_distinct_crypto_domain_and_export_only_mime() {
        let fixture = document_fixture();
        let payload = document_payload(&fixture, b"");
        let mut d = descriptor(&payload).unwrap().unwrap();
        assert_eq!(d.kind, MediaKind::Document);
        assert_eq!(
            &*decrypt(&d, &fixture.body).unwrap(),
            b"synthetic document domain fixture"
        );
        media_url(&d).unwrap();
        for mime in [
            "application/pdf",
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            "application/octet-stream",
            "text/plain; charset=utf-8",
        ] {
            d.mime = mime.into();
            media_url(&d).unwrap();
        }
        for mime in [
            "",
            "text",
            "/plain",
            "text/",
            "text/plain/extra",
            "text/pla\nin",
        ] {
            d.mime = mime.into();
            assert!(media_url(&d).is_err());
        }
        for f in [
            crate::signal::image::decrypt,
            crate::signal::image::decrypt_audio,
            crate::signal::image::decrypt_video,
        ] {
            assert!(
                f(
                    &fixture.body,
                    &fixture.media_key,
                    &fixture.encrypted_hash,
                    &fixture.plaintext_hash,
                    fixture.plaintext_len
                )
                .is_err()
            );
        }
        for i in 0..fixture.body.len() {
            let mut corrupted = fixture.body.clone();
            corrupted[i] ^= 1;
            assert!(decrypt(&d, &corrupted).is_err());
        }
        d.hash[0] ^= 1;
        assert!(decrypt(&d, &fixture.body).is_err());
        for wrapper in [b"\xaa\x02\x00".as_slice(), b"\xba\x03\x00", b"\xda\x03\x00"] {
            let mut wrapped = payload.clone();
            wrapped.extend(wrapper);
            assert!(descriptor(&wrapped).unwrap().is_none());
        }
        let mut mixed = payload;
        mixed.extend_from_slice(b"\x1a\x00");
        assert!(descriptor(&mixed).is_err());
    }
    #[tokio::test]
    async fn document_journal_cached_save_restart_metadata_and_overwrite_guards() {
        for wrapped in [false, true] {
            check_cached_document(
                document_fixture(),
                b"synthetic document domain fixture",
                wrapped,
            )
            .await;
        }
    }

    #[tokio::test]
    async fn empty_document_requires_explicit_length_and_authenticated_body() {
        let fixture = read_document_fixture(include_str!(
            "../../tests/fixtures/empty-document-media.json"
        ));
        let wire = document_payload(&fixture, &[]);
        let mut envelope = Envelope::decode(wire.as_slice()).unwrap();
        let doc = envelope.document.as_mut().unwrap();
        doc.length = None;
        assert!(descriptor(&envelope.encode_to_vec()).is_err());
        let doc = envelope.document.as_mut().unwrap();
        doc.length = Some(0);
        doc.hash[0] ^= 1;
        assert!(descriptor(&envelope.encode_to_vec()).is_err());

        let mut d = descriptor(&wire).unwrap().unwrap();
        assert_eq!(fixture.body.len(), 26);
        assert!(decrypt(&d, &[]).is_err());
        let mut corrupt = fixture.body.clone();
        corrupt[25] ^= 1;
        d.enc_hash = Sha256::digest(&corrupt).to_vec();
        assert!(decrypt(&d, &corrupt).is_err());
        check_cached_document(fixture, b"", false).await;
    }

    async fn check_cached_document(
        fixture: crate::signal::image::EncryptedImage,
        expected: &[u8],
        wrapped: bool,
    ) {
        use crate::{
            model::ids::{AccountId, EventCursor},
            store::{ConsumerId, MasterKey, OpenOptions, StaticKeySource},
        };
        let dir = tempfile::tempdir().unwrap();
        let options = || OpenOptions {
            path: dir.path().join("document.redb"),
            account_id: AccountId::new("test").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([11; 32]))),
            create: true,
        };
        let store = ProtocolStore::open(options()).unwrap();
        let mut config: LabRegistrationConfig =
            serde_json::from_str(crate::registration::request::TEMPLATE_JSON).unwrap();
        config.token = Zeroizing::new("offline-fixture".into());
        // Sender filename is metadata only, even if it looks like a relative path.
        let payload = document_payload(
            &fixture,
            b"\x1a\x05title\x42\x0b../file.txt\xa2\x01\x07caption",
        );
        let payload = if wrapped {
            nested(53, &nested(1, &payload))
        } else {
            payload
        };
        let key = b"received:document";
        let id = hex::encode(Sha256::digest(key));
        let node = crate::binary::Node::new("message")
            .attr("from", "15555550100@s.whatsapp.net")
            .attr("id", "document");
        store
            .write(|tx| {
                crate::session::AccountRecord {
                    phone: Some(config.phone.clone()),
                    registration: crate::session::RegistrationStatus::Registered,
                    ..Default::default()
                }
                .save(tx)?;
                tx.put_json(
                    Table::Checkpoints,
                    key,
                    1,
                    &serde_json::json!({"status":"decrypted","protobuf":payload}),
                )?;
                tx.put_json(
                    Table::Checkpoints,
                    format!("media-download:{id}").as_bytes(),
                    1,
                    &serde_json::json!({"status":"downloaded","body":fixture.body}),
                )?;
                assert!(super::super::inbox_events::publish(
                    tx, key, &node, &payload
                )?);
                assert!(!super::super::inbox_events::publish(
                    tx, key, &node, &payload
                )?);
                Ok(())
            })
            .unwrap();
        drop(store);
        let store = ProtocolStore::open(options()).unwrap();
        let events = store
            .read_events(&ConsumerId::new("test").unwrap(), EventCursor::START, 10)
            .unwrap();
        assert_eq!(events.events.len(), 1);
        let crate::sync::SyncEvent::NewMessage(message) = &events.events[0].event else {
            panic!("missing document event")
        };
        let crate::model::message::MessageContent::Media {
            reference,
            caption,
            file_name,
            ..
        } = &message.content
        else {
            panic!("missing document reference")
        };
        assert_eq!(reference.length, Some(fixture.plaintext_len));
        assert_eq!(reference.kind, crate::model::message::MediaKind::Document);
        assert_eq!(caption.as_deref(), Some("caption"));
        assert_eq!(
            message.media_display.as_ref().unwrap().title.as_deref(),
            Some("title")
        );
        assert_eq!(file_name.as_deref(), Some("../file.txt"));
        assert_eq!(reference_selector(&store, reference).unwrap(), id);
        let output = dir.path().join("operator-choice.txt");
        assert_eq!(
            save(&store, &config, &id, &output).await.unwrap(),
            fixture.plaintext_len
        );
        assert_eq!(std::fs::read(&output).unwrap(), expected);
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&output).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(save(&store, &config, &id, &output).await.is_err());
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&output, &link).unwrap();
        assert!(save(&store, &config, &id, &link).await.is_err());
        assert_eq!(std::fs::read(&output).unwrap(), expected);
        let (kind, _) = open(&store, &config, &id).await.unwrap();
        assert_eq!(kind, MediaKind::Document);
        let quoted = document_payload(&fixture, b"\x8a\x01\x03\x0a\x01q");
        // Edit-parent resolution keeps refusing quotes; projection names the
        // stanza for the caller to attribute.
        assert!(
            store
                .write(|tx| event_content(tx, key, &quoted, false))
                .unwrap()
                .is_none()
        );
        assert!(
            store
                .write(|tx| event_content(tx, key, &quoted, true))
                .unwrap()
                .is_some()
        );
        assert_eq!(quote_context(&quoted).unwrap(), Some(("q".into(), None)));
    }

    #[test]
    fn album_link_requires_saved_same_sender_header_and_survives_reopen() {
        use super::*;
        use crate::{
            binary::{Encoder, Node, TokenDictionary},
            model::{
                ids::{AccountId, EventCursor},
                jid::Jid,
                message::MessageContent,
            },
            store::{ConsumerId, MasterKey, OpenOptions, StaticKeySource},
            sync::SyncEvent,
        };
        let peer = Jid::parse("15555550100@s.whatsapp.net").unwrap();
        let group = Jid::parse("120363000000000001@g.us").unwrap();
        for case in 0..14 {
            let dir = tempfile::tempdir().unwrap();
            let open = || {
                ProtocolStore::open(OpenOptions {
                    path: dir.path().join("album.redb"),
                    account_id: AccountId::new("album").unwrap(),
                    create: true,
                    key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                        [5; 32],
                    ))),
                })
                .unwrap()
            };
            let db = open();
            let group_chat = matches!(case, 1 | 2 | 13);
            let author = if case == 2 {
                Jid::parse("15555550101@s.whatsapp.net").unwrap()
            } else {
                peer.clone()
            };
            let mut node = Node::new("message")
                .attr(
                    "from",
                    if group_chat {
                        group.clone()
                    } else {
                        peer.clone()
                    },
                )
                .attr("id", "child")
                .attr("t", "123");
            if group_chat {
                node = node.attr("participant", peer.clone());
            }
            let mut original = node.clone().attr("id", "A");
            if group_chat {
                original = original.attr("participant", author.clone());
            }
            let key = if group_chat {
                super::super::group_inbox::key(&group, &author, "A").unwrap()
            } else {
                format!("received:{peer}:A")
            };
            let route = Encoder::new(TokenDictionary::comparison_2_26_37_71())
                .encode(&original)
                .unwrap();
            let mut header = b"\x9a\x05\x04\x10\x01\x18\x01".to_vec();
            if case == 3 {
                header = b"\x0a\x01x".to_vec();
            }
            if case == 4 {
                header = nested(83, &nested(17, b"\xc8\x01\x01"));
            }
            let mut target = vec![16, u8::from(case != 5), 26, 1, b'A'];
            if case == 6 {
                target.extend(nested(1, b"123@g.us"));
            }
            if case == 7 {
                target.extend(nested(4, b"15555550101@s.whatsapp.net"));
            }
            let mut assoc = vec![8, if case == 8 { 2 } else { 1 }];
            assoc.extend(nested(2, &target));
            if case != 1 {
                assoc.extend([24, 0]);
            }
            let mut payload = if case == 10 {
                video_payload(&video_fixture(), false, b"\x40\x01")
            } else if group_chat {
                video_payload(&video_fixture(), false, b"")
            } else {
                nested(
                    3,
                    &Image {
                        url: "https://mmg.whatsapp.net/fixture".into(),
                        mime: "image/png".into(),
                        hash: vec![1; 32],
                        length: 42,
                        key: vec![2; 32],
                        enc_hash: vec![3; 32],
                        once: false,
                    }
                    .encode_to_vec(),
                )
            };
            if case == 12 {
                assoc.extend(nested(2, &target));
            }
            let mut context = nested(10, &assoc);
            if case == 11 {
                context.extend(nested(10, &assoc));
            }
            payload.extend(nested(35, &context));
            let child = b"received:album-child";
            db.write(|tx| {
                if !matches!(case, 9 | 13) {
                    tx.put_json(
                        Table::Checkpoints,
                        key.as_bytes(),
                        1,
                        &serde_json::json!({"status":"decrypted","protobuf":header,"route":route}),
                    )?;
                }
                tx.put_json(
                    Table::Checkpoints,
                    child,
                    1,
                    &serde_json::json!({"status":"decrypted","protobuf":payload}),
                )?;
                assert!(super::super::inbox_events::publish(
                    tx, child, &node, &payload
                )?);
                Ok(())
            })
            .unwrap();
            drop(db);
            let db = open();
            assert!(
                !db.write(|tx| super::super::inbox_events::publish(tx, child, &node, &payload))
                    .unwrap()
            );
            let batch = db
                .read_events(&ConsumerId::new("album").unwrap(), EventCursor::START, 10)
                .unwrap();
            assert_eq!(batch.events.len(), 1);
            let SyncEvent::NewMessage(m) = &batch.events[0].event else {
                panic!("case {case}")
            };
            let MessageContent::Media { reference, .. } = &m.content else {
                panic!("case {case}")
            };
            assert!(reference_selector(&db, reference).is_ok());
            assert_eq!(reference.album.is_some(), case < 2, "case {case}");
            assert_eq!(
                m.pending_album.is_some(),
                // Case 2 has a saved header under a different participant.
                // No parent has been seen in this child's author scope.
                matches!(case, 2 | 9 | 13),
                "case {case}"
            );
            if let Some(pending) = &m.pending_album {
                assert_eq!(pending.parent_id.as_str(), "A");
                assert_eq!(pending.message_index, Some(0));
                assert_eq!(format!("{pending:?}"), "PendingAlbum([redacted])");
                db.write(|tx| {
                    tx.put_json(
                        Table::Checkpoints,
                        key.as_bytes(),
                        1,
                        &serde_json::json!({"status":"decrypted","protobuf":header,"route":route}),
                    )?;
                    assert!(super::super::inbox_events::publish(
                        tx,
                        key.as_bytes(),
                        &original,
                        &header
                    )?);
                    Ok(())
                })
                .unwrap();
                drop(db);
                let db = open();
                let history = db
                    .read_events(&ConsumerId::new("album").unwrap(), EventCursor::START, 10)
                    .unwrap();
                assert_eq!(history.events.len(), 2);
                assert_eq!(history.events[0], batch.events[0]);
                assert!(reference_selector(&db, reference).is_ok());
                if case == 2 {
                    let view = crate::model::album::AlbumView::from_journal(
                        &history.events[1],
                        &history.events,
                    )
                    .unwrap();
                    assert!(view.members.is_empty());
                } else {
                    check_late_header(&history.events[0], &history.events[1]);
                }
            }
            if let Some(a) = &reference.album {
                assert_eq!(a.parent_id.as_str(), "A");
                assert_eq!(a.message_index, (case == 0).then_some(0));
                assert_eq!(format!("{a:?}"), "AlbumLink([redacted])");
                check_loaded_album(m, case == 1);
                check_album_history(&batch.events[0], m);
            } else {
                assert!(
                    serde_json::to_value(reference)
                        .unwrap()
                        .get("album")
                        .is_none()
                );
            }
        }
    }
    fn attachment_edit(source: &crate::sync::EventEnvelope, at: u64) -> crate::sync::EventEnvelope {
        use crate::{
            model::{
                EventCursor,
                message::{MessageChange, MessageUpdate},
            },
            sync::SyncEvent,
        };
        let SyncEvent::NewMessage(message) = &source.event else {
            panic!()
        };
        let mut replacement = message.content.clone();
        if let crate::model::message::MessageContent::Media { caption, .. } = &mut replacement {
            *caption = Some("updated album caption".to_owned());
        }
        crate::sync::EventEnvelope {
            cursor: EventCursor(at),
            event: SyncEvent::MessageUpdated(MessageUpdate {
                key: message.key.clone(),
                change: MessageChange::Edited(Box::new(replacement)),
                server_timestamp: None,
            }),
            ..source.clone()
        }
    }

    fn check_late_image(child: &crate::sync::EventEnvelope, header: &crate::sync::EventEnvelope) {
        use crate::{
            model::{ids::EventCursor, message::MessageContent, poll_results::AndroidPoll},
            sync::SyncEvent,
        };
        let SyncEvent::NewMessage(m) = &child.event else {
            panic!()
        };
        let MessageContent::PollOptionImage { image, .. } = &m.content else {
            panic!()
        };
        assert!(image.parent_id.is_none() && image.option_name.is_none());
        assert_eq!(image.pending_parent_id.as_ref().unwrap().as_str(), "P");
        let SyncEvent::NewMessage(root) = &header.event else {
            panic!()
        };
        let mut linked = m.clone();
        let MessageContent::PollOptionImage { image, .. } = &mut linked.content else {
            panic!()
        };
        image.parent_id = image.pending_parent_id.take();
        let mut earlier = linked.clone();
        earlier.key.id = crate::model::MessageId::new("EARLIER").unwrap();
        let mut protected = linked.clone();
        protected.ephemerality.view_once = true;
        {
            use crate::model::poll_results::{
                PollImageCache, PollImageCallback::Refresh, PollImageLink,
            };
            assert_eq!(PollImageLink::associate(-1, 0), None);
            let link = PollImageLink::associate(0, 1 << 63).unwrap();
            assert_eq!(
                (link.parent_row, link.flags, link.status),
                (0, 0x8000000004000000, 100)
            );
            let mut cache = PollImageCache::new(root, None, false).unwrap();
            assert_eq!(cache.append(Some(&protected)), None);
            assert_eq!(cache.append(Some(&linked)), Some(true));
            assert!(cache.winners().is_none());
            cache.load([]);
            assert_eq!(cache.append(Some(&linked)), Some(false));
            assert_eq!(cache.winners().unwrap(), [None, Some(&linked)]);
            assert_eq!(cache.append(None), Some(true));
            assert_eq!(cache.append(None), Some(false));
            assert_eq!(cache.winners().unwrap(), [None, Some(&linked)]);
            assert!(!cache.apply(Refresh(&linked.key), true, Some(1)).invalidated);
            let mut other = linked.key.clone();
            use crate::model::message::Direction;
            other.direction = match other.direction {
                Direction::Incoming => Direction::Outgoing,
                Direction::Outgoing => Direction::Incoming,
            };
            let effects = cache.apply(Refresh(&other), true, Some(2));
            assert!(effects.invalidated && effects.update_parent);
            assert_eq!(cache.status(), Some(0));
            assert!(cache.winners().is_none());
            cache.load([(&linked, 7), (&earlier, 1)]);
            assert_eq!(cache.winners().unwrap(), [None, Some(&earlier)]);
        }
        // Deliberately reverse input order. The signed SQL order decides
        // a load, while a later callback cannot displace an existing match.
        assert_eq!(
            AndroidPoll::images_from_android_rows(
                root,
                [(&linked, i64::MAX), (&earlier, -1), (&protected, i64::MIN)],
                []
            )
            .unwrap(),
            [None, Some(&earlier)]
        );
        assert_eq!(
            AndroidPoll::images_from_android_rows(root, [(&linked, 7), (&earlier, 7)], []).unwrap(),
            [None, Some(&linked)]
        );
        assert_eq!(
            AndroidPoll::images_from_android_rows(root, [(&linked, 7)], [&earlier]).unwrap(),
            [None, Some(&linked)]
        );
        assert_eq!(
            AndroidPoll::images_from_android_rows(root, [], [m, &protected, &earlier, &linked])
                .unwrap(),
            [None, Some(&earlier)]
        );
        assert_eq!(
            AndroidPoll::images_from_android_rows(root, [], [m]).unwrap(),
            [None, None]
        );
        let view = AndroidPoll::images_from_journal;
        assert_eq!(
            view(header, [header, child, child]).unwrap(),
            [None, Some(m)]
        );
        let empty = |row: &crate::sync::EventEnvelope| {
            assert_eq!(
                AndroidPoll::images_from_journal(header, [row]).unwrap(),
                [None, None]
            )
        };
        let mut other = child.clone();
        other.account_generation.0 += 1;
        empty(&other);
        other = child.clone();
        other.cursor = header.cursor.next();
        empty(&other);
        let mut removed = child.clone();
        removed.cursor = header.cursor.next();
        removed.event = SyncEvent::MessageDeleted(m.key.clone());
        assert_eq!(
            AndroidPoll::images_from_journal(header, [child, &removed]).unwrap(),
            [None, None]
        );
        removed.event = SyncEvent::ChatCleared {
            chat: m.key.chat.clone(),
            cleared_at: child.committed_at,
        };
        assert!(AndroidPoll::images_from_journal(header, [child, &removed]).is_none());
        removed.cursor = child.cursor;
        assert_eq!(
            AndroidPoll::images_from_journal(header, [child, &removed]).unwrap(),
            [None, None]
        );
        let mut later = header.clone();
        later.cursor = EventCursor(20);
        let mut duplicate = child.clone();
        duplicate.cursor = EventCursor(10);
        let SyncEvent::NewMessage(d) = &mut duplicate.event else {
            panic!()
        };
        d.key.id = crate::model::MessageId::new("OTHER").unwrap();
        let SyncEvent::NewMessage(second) = &duplicate.event else {
            panic!()
        };
        assert_eq!(
            AndroidPoll::images_from_journal(&later, [&duplicate, child]).unwrap(),
            [None, Some(m)]
        );
        removed.event = SyncEvent::MessageDeleted(m.key.clone());
        removed.cursor = EventCursor(21);
        assert_eq!(
            AndroidPoll::images_from_journal(&later, [&duplicate, child, &removed]).unwrap(),
            [None, Some(second)]
        );
        let edit = attachment_edit(child, 21);
        assert_eq!(
            AndroidPoll::images_from_journal(&later, [&edit, &duplicate, child]).unwrap(),
            [None, Some(second)]
        );
        let parent_edit = attachment_edit(&later, 22);
        assert!(AndroidPoll::images_from_journal(&later, [&parent_edit, child]).is_none());
        let mut foreign = edit.clone();
        foreign.account_generation.0 += 1;
        assert_eq!(
            AndroidPoll::images_from_journal(&later, [&foreign, child]).unwrap(),
            [None, Some(m)]
        );
        let mut both = header.clone();
        let SyncEvent::NewMessage(h) = &mut both.event else {
            panic!()
        };
        let MessageContent::AndroidPoll { poll, .. } = &mut h.content else {
            panic!()
        };
        poll.options[0].hash =
            Some("13b7fdf5c51d781b63d2ea9c0d4fb010067651cb6b0c48874b9cf89f81d1bef8".into());
        // Before append the single-label row wins slot two. Rebinding
        // places the shared winner from slot one first in the input list.
        let label = poll.options[1].name.clone();
        let mut single = earlier.clone();
        let MessageContent::PollOptionImage { image, .. } = &mut single.content else {
            panic!()
        };
        image.file_sha256 = None;
        image.option_name = Some(label);
        let mut extra = single.clone();
        extra.key.id = crate::model::MessageId::new("EXTRA").unwrap();
        assert_eq!(
            AndroidPoll::images_from_android_rows(h, [(&single, 1), (&linked, 2)], []).unwrap(),
            [Some(&linked), Some(&single)]
        );
        assert_eq!(
            AndroidPoll::images_from_android_rows(h, [(&single, 1), (&linked, 2)], [&extra])
                .unwrap(),
            [Some(&linked), Some(&linked)]
        );
        both.cursor = EventCursor(20);
        assert_eq!(
            AndroidPoll::images_from_journal(&both, [child]).unwrap(),
            [Some(m), Some(m)]
        );
    }

    fn check_late_header(child: &crate::sync::EventEnvelope, header: &crate::sync::EventEnvelope) {
        use crate::{
            model::{
                album::AlbumView,
                ids::{AccountId, EventCursor},
                message::Direction,
            },
            sync::SyncEvent,
        };
        let SyncEvent::NewMessage(m) = &child.event else {
            panic!()
        };
        let SyncEvent::NewMessage(h) = &header.event else {
            panic!()
        };
        assert!(AlbumView::assemble(h, [(m, 0)]).unwrap().members.is_empty());
        let view = AlbumView::from_journal(header, [header, child, child]).unwrap();
        assert_eq!(view.members, vec![m]);
        let empty = |row: &crate::sync::EventEnvelope| {
            assert!(
                AlbumView::from_journal(header, [row])
                    .unwrap()
                    .members
                    .is_empty()
            )
        };
        let mut other = child.clone();
        other.account_id = AccountId::new("other").unwrap();
        empty(&other);
        other = child.clone();
        other.account_generation.0 += 1;
        empty(&other);
        other = child.clone();
        other.cursor = header.cursor.next();
        empty(&other);
        other = child.clone();
        let SyncEvent::NewMessage(x) = &mut other.event else {
            panic!()
        };
        x.key.direction = Direction::Outgoing;
        empty(&other);
        let mut expired = header.clone();
        let SyncEvent::NewMessage(x) = &mut expired.event else {
            panic!()
        };
        x.ephemerality.expiration_seconds = Some(60);
        assert!(AlbumView::from_journal(&expired, [child]).is_none());
        let mut cleared = child.clone();
        cleared.event = SyncEvent::ChatCleared {
            chat: m.key.chat.clone(),
            cleared_at: child.committed_at,
        };
        let mut later = header.clone();
        later.cursor = EventCursor(10);
        cleared.cursor = EventCursor(9);
        assert!(
            AlbumView::from_journal(&later, [child, &cleared])
                .unwrap()
                .members
                .is_empty()
        );
        cleared.event = SyncEvent::MessageDeleted(m.key.clone());
        assert!(
            AlbumView::from_journal(header, [child, &cleared])
                .unwrap()
                .members
                .is_empty()
        );
    }

    fn check_album_history(
        row: &crate::sync::EventEnvelope,
        child: &crate::model::message::Message,
    ) {
        use crate::{
            model::{
                album::AlbumView,
                ids::{EventCursor, MessageId},
                message::{Album, MessageChange, MessageContent, MessageUpdate},
            },
            sync::SyncEvent,
        };
        let mut header = child.clone();
        header.key.id = MessageId::new("A").unwrap();
        header.content = MessageContent::Album {
            album: Box::new(Album {
                caption: None,
                expected_images: None,
                expected_videos: None,
            }),
            quoted: None,
        };
        let event = |cursor, event| crate::sync::EventEnvelope {
            cursor: EventCursor(cursor),
            event,
            ..row.clone()
        };
        let root = event(2, SyncEvent::NewMessage(header.clone()));
        let first = event(3, SyncEvent::NewMessage(child.clone()));
        let mut other = child.clone();
        other.key.id = MessageId::new("second").unwrap();
        let second = event(u64::MAX, SyncEvent::NewMessage(other));
        let mut deletion = event(5, SyncEvent::MessageDeleted(child.key.clone()));
        let revoke = event(
            6,
            SyncEvent::MessageUpdated(MessageUpdate {
                key: child.key.clone(),
                change: MessageChange::Revoked {
                    by: child.key.sender.clone().unwrap(),
                },
                server_timestamp: None,
            }),
        );
        let clear = |n| {
            event(
                n,
                SyncEvent::ChatCleared {
                    chat: child.key.chat.clone(),
                    cleared_at: row.committed_at,
                },
            )
        };
        let view = AlbumView::from_journal(&root, [&second, &first, &first, &root]).unwrap();
        assert_eq!(
            view.members
                .iter()
                .map(|m| m.key.id.as_str())
                .collect::<Vec<_>>(),
            ["child", "second"]
        );
        let edit = attachment_edit(&first, 4);
        let earlier = attachment_edit(&first, 1);
        let mut latest = attachment_edit(&first, 5);
        let SyncEvent::MessageUpdated(MessageUpdate {
            change: MessageChange::Edited(content),
            ..
        }) = &mut latest.event
        else {
            panic!()
        };
        let MessageContent::Media {
            caption, file_name, ..
        } = content.as_mut()
        else {
            panic!()
        };
        *caption = Some("newest".into());
        *file_name = Some("ignore replacement filename".into());
        let mut expected = child.clone();
        let MessageContent::Media { caption, .. } = &mut expected.content else {
            panic!()
        };
        *caption = Some("newest".into());
        let current = AlbumView::current_members(&root, [&latest, &second, &edit, &first]).unwrap();
        assert_eq!(current.len(), 2);
        assert!(matches!(&current[0], std::borrow::Cow::Owned(_)));
        assert_eq!(current[0].as_ref(), &expected);
        assert!(matches!(&current[1], std::borrow::Cow::Borrowed(_)));
        assert!(
            AlbumView::current_members(&root, [&latest, &first, &revoke])
                .unwrap()
                .is_empty()
        );
        let SyncEvent::MessageUpdated(MessageUpdate {
            change: MessageChange::Edited(content),
            ..
        }) = &mut latest.event
        else {
            panic!()
        };
        let MessageContent::Media { caption, .. } = content.as_mut() else {
            panic!()
        };
        *caption = Some(String::new());
        assert!(
            AlbumView::current_members(&root, [&latest, &first, &edit])
                .unwrap()
                .is_empty()
        );
        let mut invalid = attachment_edit(&first, 7);
        let SyncEvent::MessageUpdated(MessageUpdate {
            change: MessageChange::Edited(content),
            ..
        }) = &mut invalid.event
        else {
            panic!()
        };
        let MessageContent::Media { reference, .. } = content.as_mut() else {
            panic!()
        };
        reference.kind = crate::model::message::MediaKind::Document;
        assert!(
            AlbumView::current_members(&root, [&first, &invalid, &edit])
                .unwrap()
                .is_empty()
        );
        let mut foreign_edit = edit.clone();
        foreign_edit.account_generation.0 += 1;
        let untouched = AlbumView::current_members(&root, [&foreign_edit, &first]).unwrap();
        assert_eq!(untouched[0].as_ref(), child);
        for once in [true, false] {
            let mut protected = first.clone();
            let SyncEvent::NewMessage(member) = &mut protected.event else {
                panic!()
            };
            member.ephemerality.view_once = once;
            member.ephemerality.expiration_seconds = (!once).then_some(60);
            assert!(
                AlbumView::assemble(&header, [(&*member, 0)])
                    .unwrap()
                    .members
                    .is_empty()
            );
            let mut protected_header = header.clone();
            protected_header.ephemerality = member.ephemerality;
            assert!(AlbumView::assemble(&protected_header, [(child, 0)]).is_none());
            assert!(
                AlbumView::from_journal(&root, [&protected])
                    .unwrap()
                    .members
                    .is_empty()
            );
            assert!(
                AlbumView::current_members(&root, [&protected, &edit])
                    .unwrap()
                    .is_empty()
            );
        }

        let view = AlbumView::from_journal(&root, [&edit, &second, &earlier, &first]).unwrap();
        assert_eq!(view.members.len(), 1);
        assert_eq!(view.members[0].key.id.as_str(), "second");
        assert_eq!(view.images + view.videos, 1);
        assert!(view.revoked.is_empty());
        let view = AlbumView::from_journal(&root, [&earlier, &first]).unwrap();
        assert_eq!(view.members.len(), 1);
        let view = AlbumView::from_journal(&root, [&revoke, &first, &edit]).unwrap();
        assert_eq!(view.revoked, [&child.key]);
        assert_eq!(view.images + view.videos, 0);
        assert!(view.members.is_empty());
        let parent_edit = attachment_edit(&root, u64::MAX);
        assert!(AlbumView::from_journal(&root, [&first, &parent_edit]).is_none());
        for cut in [&deletion, &revoke] {
            let view = AlbumView::from_journal(&root, [cut, &second, &first]).unwrap();
            assert_eq!(view.members.len(), 1);
            assert_eq!(view.members[0].key.id.as_str(), "second");
        }
        let view = AlbumView::from_journal(&root, [&revoke, &first, &revoke, &second]).unwrap();
        assert_eq!(view.revoked, [&child.key]);
        assert_eq!(view.images + view.videos, 1);
        for events in [
            vec![&revoke],
            vec![&first, &deletion, &revoke],
            vec![&first, &deletion],
        ] {
            let view = AlbumView::from_journal(&root, events).unwrap();
            assert!(view.revoked.is_empty() && view.members.is_empty());
        }
        let mut foreign = revoke.clone();
        foreign.account_generation.0 += 1;
        let view = AlbumView::from_journal(&root, [&first, &foreign]).unwrap();
        assert!(view.revoked.is_empty());
        assert_eq!(view.members.len(), 1);
        deletion.account_generation.0 += 1;
        assert_eq!(
            AlbumView::from_journal(&root, [&first, &deletion, &clear(1)])
                .unwrap()
                .members
                .len(),
            1
        );
        assert!(AlbumView::from_journal(&root, [&first, &clear(7)]).is_none());
        let gone = event(8, SyncEvent::MessageDeleted(header.key));
        assert!(AlbumView::from_journal(&root, [&first, &gone]).is_none());
    }

    fn check_loaded_album(child: &crate::model::message::Message, video: bool) {
        use crate::model::{
            album::AlbumView,
            ids::MessageId,
            message::{Album, Direction, MessageContent},
        };
        let mut header = child.clone();
        header.key.id = MessageId::new("A").unwrap();
        header.content = MessageContent::Album {
            album: Box::new(Album {
                caption: None,
                expected_images: Some(1),
                expected_videos: None,
            }),
            quoted: None,
        };
        let mut earlier = child.clone();
        earlier.key.id = MessageId::new("earlier").unwrap();
        let mut tied = child.clone();
        tied.key.id = MessageId::new("tied").unwrap();
        let mut wrong = child.clone();
        wrong.key.direction = Direction::Outgoing;
        let mut view = AlbumView::assemble(
            &header,
            [
                (&wrong, -99),
                (child, 5),
                (&earlier, -1),
                (&tied, 5),
                (child, -10),
            ],
        )
        .unwrap();
        assert_eq!(
            view.members
                .iter()
                .map(|m| m.key.id.as_str())
                .collect::<Vec<_>>(),
            ["earlier", "child", "tied"]
        );
        assert_eq!(
            (view.images, view.videos),
            if video { (0, 3) } else { (3, 0) }
        );
        assert_eq!(view.header.expected_images, Some(1));
        assert!(!view.remove_member(&wrong.key));
        assert!(view.remove_member(&child.key));
        assert!(!view.remove_member(&child.key));
        assert_eq!(view.members.len(), 2);
        assert_eq!(
            (view.images, view.videos),
            if video { (0, 2) } else { (2, 0) }
        );
        assert_eq!(view.header.expected_images, Some(1));
        header.key.id = MessageId::new("other").unwrap();
        assert!(
            AlbumView::assemble(&header, [(child, 0)])
                .unwrap()
                .members
                .is_empty()
        );
        assert!(AlbumView::assemble(child, []).is_none());
    }

    #[test]
    fn quoted_status_media_uses_outer_sender_and_checks_own_copy() {
        use super::*;
        use crate::{
            binary::Node,
            model::{
                ids::{AccountId, EventCursor},
                jid::Jid,
                message::MessageContent,
            },
            store::{ConsumerId, MasterKey, OpenOptions, StaticKeySource},
            sync::SyncEvent,
        };
        let dir = tempfile::tempdir().unwrap();
        let store = ProtocolStore::open(OpenOptions {
            path: dir.path().join("status-quote.redb"),
            account_id: AccountId::new("test").unwrap(),
            create: true,
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([7; 32]))),
        })
        .unwrap();
        let me = Jid::parse("15555550100@s.whatsapp.net").unwrap();
        let peer = Jid::parse("15555550101@s.whatsapp.net").unwrap();
        let outgoing = Node::new("message")
            .attr("from", me.with_device(2))
            .attr("recipient", peer.clone())
            .attr("id", "sent");
        let incoming = Node::new("message")
            .attr("from", "120363000000000001@g.us")
            .attr("participant", peer.clone());
        // DiW.109 -> Dee.4 -> DiT. Distinct original, target and enclosing users.
        let media = |from_me: bool, duplicate: bool| {
            let key = [
                nested(1, b"status@broadcast"),
                vec![16, u8::from(from_me)],
                nested(3, b"STATUS"),
                nested(4, b"3@lid"),
            ]
            .concat();
            let body = nested(109, &[nested(2, b"answer"), nested(4, &key)].concat());
            let mut ctx = [nested(1, b"TARGET"), nested(2, b"4@lid"), nested(3, &body)].concat();
            if duplicate {
                ctx.extend(nested(3, &body));
            }
            video_payload(&video_fixture(), false, &nested(17, &ctx))
        };
        store
            .write(|tx| {
                for (from_me, duplicate) in [(true, false), (false, false), (true, true)] {
                    let raw = media(from_me, duplicate);
                    let Some(SyncEvent::NewMessage(m)) =
                        super::super::inbox_events::own_device_message(
                            tx,
                            b"own",
                            &peer,
                            &outgoing,
                            &raw,
                            std::slice::from_ref(&me),
                        )?
                    else {
                        panic!()
                    };
                    assert!(matches!(
                        m.content,
                        MessageContent::Media {
                            quoted: Some(_),
                            ..
                        }
                    ));
                    if from_me && !duplicate {
                        let status = m.quoted_status.unwrap();
                        assert_eq!(status.original.from_account, Some(true));
                        assert!(status.original.participant.is_none());
                    } else {
                        assert!(m.quoted_status.is_none());
                    }
                }
                for (tag, id) in [(0, "normal"), (106, "question"), (118, "concealed")] {
                    let raw = media(false, false);
                    let payload = if tag == 0 {
                        raw
                    } else {
                        nested(tag, &nested(1, &raw))
                    };
                    let node = incoming.clone().attr("id", id);
                    let key = format!("received:status-quote:{id}");
                    tx.put_json(
                        Table::Checkpoints,
                        key.as_bytes(),
                        1,
                        &serde_json::json!({"status":"decrypted","protobuf":payload}),
                    )?;
                    super::super::inbox_events::publish(tx, key.as_bytes(), &node, &payload)?;
                }
                Ok(())
            })
            .unwrap();
        let events = store
            .read_events(&ConsumerId::new("test").unwrap(), EventCursor::START, 10)
            .unwrap();
        assert_eq!(events.events.len(), 3);
        for e in events.events {
            let SyncEvent::NewMessage(m) = e.event else {
                panic!()
            };
            if matches!(m.content, MessageContent::Spoiler(_)) {
                assert!(m.quoted_status.is_none());
                continue;
            }
            let target = m.content.snapshot_target().unwrap();
            assert_eq!(target.key.id.as_str(), "TARGET");
            assert_eq!(
                target
                    .key
                    .sender
                    .as_ref()
                    .unwrap()
                    .contact
                    .jid()
                    .to_string(),
                "4@lid"
            );
            let status = m.quoted_status.unwrap();
            assert_eq!(status.original.id.as_str(), "STATUS");
            assert_eq!(status.original.from_account, Some(false));
            assert_eq!(
                status.original.participant.as_deref(),
                Some("15555550101@s.whatsapp.net")
            );
            assert_eq!(status.text, "answer");
        }
    }

    #[test]
    fn album_link_own_copy_requires_matching_wrapper_and_saved_account() {
        use super::*;
        use crate::{
            binary::Node,
            model::{ids::AccountId, jid::Jid, message::MessageContent},
            store::{MasterKey, OpenOptions, StaticKeySource},
            sync::SyncEvent,
        };
        let dir = tempfile::tempdir().unwrap();
        let db = ProtocolStore::open(OpenOptions {
            path: dir.path().join("album.redb"),
            account_id: AccountId::new("album").unwrap(),
            create: true,
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([5; 32]))),
        })
        .unwrap();
        let me = Jid::parse("15555550100@s.whatsapp.net").unwrap();
        let peer = Jid::parse("15555550101@s.whatsapp.net").unwrap();
        let node = Node::new("message")
            .attr("from", me.with_device(2))
            .attr("recipient", peer.clone())
            .attr("id", "child");
        let mut media = video_payload(&video_fixture(), false, b"");
        media.extend(nested(
            35,
            &nested(10, b"\x08\x01\x12\x05\x10\x01\x1a\x01A"),
        ));
        db.write(|tx|{
            for case in 0..4{
                let dest=if case==1{&me}else{&peer};
                let sent=[nested(1,dest.to_string().as_bytes()),nested(2,&nested(83,b"\x18\x01"))].concat();
                let status=if case==2{"consumed"}else{"decrypted"};
                tx.put_json(Table::Checkpoints,format!("received-own:{peer}:A").as_bytes(),1,&serde_json::json!({"status":status,"protobuf":nested(31,&sent),"source":me.with_device(2)}))?;
                let own=if case==3{&[][..]}else{std::slice::from_ref(&me)};
                let Some(SyncEvent::NewMessage(m))=super::super::inbox_events::own_device_message(tx,b"own",&peer,&node,&media,own)? else {panic!()};
                let MessageContent::Media{reference,..}=m.content else {panic!()};
                assert_eq!(reference.album.is_some(),case==0,"case {case}");
            }
            Ok(())
        }).unwrap();
    }
    fn video_fixture() -> crate::signal::image::EncryptedImage {
        let f: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/fixtures/video-media.json")).unwrap();
        let bytes = |name: &str| hex::decode(f[name].as_str().unwrap()).unwrap();
        crate::signal::image::EncryptedImage {
            media_key: Zeroizing::new(bytes("media_key").try_into().unwrap()),
            body: bytes("body"),
            plaintext_hash: bytes("plaintext_hash").try_into().unwrap(),
            encrypted_hash: bytes("encrypted_hash").try_into().unwrap(),
            plaintext_len: f["plaintext"].as_str().unwrap().len() as u64,
        }
    }
    fn video_payload(
        encrypted: &crate::signal::image::EncryptedImage,
        ptv: bool,
        suffix: &[u8],
    ) -> Vec<u8> {
        // BZE descriptor literal plus Ayq.A12 establishes these wire tags.
        let mut body = Vec::new();
        for (tag, value) in [
            (0x0a, b"https://mmg.whatsapp.net/video-fixture".as_slice()),
            (0x12, b"video/mp4".as_slice()),
            (0x1a, encrypted.plaintext_hash.as_slice()),
            (0x32, encrypted.media_key.as_slice()),
            (0x5a, encrypted.encrypted_hash.as_slice()),
        ] {
            body.extend_from_slice(&[tag, value.len() as u8]);
            body.extend(value);
        }
        assert!(encrypted.plaintext_len < 128);
        body.extend_from_slice(&[0x20, encrypted.plaintext_len as u8]);
        body.extend(suffix);
        // Message videoMessage=9 or ptvMessage=66, both of type BZE.
        let mut payload = if ptv { vec![0x92, 0x04] } else { vec![0x4a] };
        prost::encoding::encode_varint(body.len() as u64, &mut payload);
        payload.extend(body);
        payload
    }
    #[test]
    fn video_and_ptv_literal_schema_independent_crypto_and_once_guards() {
        let fixture = video_fixture();
        for (ptv, kind) in [(false, MediaKind::Video), (true, MediaKind::VideoNote)] {
            let payload = video_payload(&fixture, ptv, b"");
            let mut d = descriptor(&payload).unwrap().unwrap();
            assert_eq!(d.kind, kind);
            assert_eq!(
                &*decrypt(&d, &fixture.body).unwrap(),
                b"synthetic video domain fixture"
            );
            assert!(
                crate::signal::image::decrypt(
                    &fixture.body,
                    &fixture.media_key,
                    &fixture.encrypted_hash,
                    &fixture.plaintext_hash,
                    fixture.plaintext_len
                )
                .is_err()
            );
            assert!(
                crate::signal::image::decrypt_audio(
                    &fixture.body,
                    &fixture.media_key,
                    &fixture.encrypted_hash,
                    &fixture.plaintext_hash,
                    fixture.plaintext_len
                )
                .is_err()
            );
            media_url(&d).unwrap();
            d.mime = "video/webm".into();
            assert!(media_url(&d).is_err());
            d.hash[0] ^= 1;
            assert!(decrypt(&d, &fixture.body).is_err());
            let once = video_payload(&fixture, ptv, b"\xa0\x01\x01"); // BZE.viewOnce=20.
            assert!(descriptor(&once).unwrap().is_none());
            for wrapper in [b"\xaa\x02\x00".as_slice(), b"\xba\x03\x00", b"\xda\x03\x00"] {
                let mut wrapped = payload.clone();
                wrapped.extend(wrapper);
                assert!(descriptor(&wrapped).unwrap().is_none());
            }
        }
        let mut mixed = video_payload(&fixture, false, b"");
        mixed.extend(video_payload(&fixture, true, b""));
        assert!(descriptor(&mixed).is_err());
    }
    #[test]
    fn question_context_media_roles() {
        let fixture = video_fixture();
        for ptv in [false, true] {
            let raw = video_payload(&fixture, ptv, b"\x8a\x01\x03\xf8\x03\x01");
            assert_eq!(
                ordinary_body(&raw).unwrap().unwrap().1,
                AttachmentRole::Question
            );
            let reply = nested(106, &nested(1, &raw));
            assert_eq!(
                ordinary_body(&reply).unwrap().unwrap().1,
                AttachmentRole::QuestionReply
            );
            let plain = video_payload(&fixture, ptv, b"\x8a\x01\x03\xf8\x03\x00");
            assert_eq!(
                ordinary_body(&plain).unwrap().unwrap().1,
                AttachmentRole::Ordinary
            );
        }
        let both = video_payload(&fixture, false, b"\x8a\x01\x06\xf8\x03\x01\xc8\x04\x01");
        assert_eq!(
            ordinary_body(&both).unwrap().unwrap().1,
            AttachmentRole::Spoiler
        );
    }

    #[test]
    fn question_media_video_and_video_note_boundaries() {
        let fixture = video_fixture();
        for (tag, expected) in [
            (101, AttachmentRole::Question),
            (106, AttachmentRole::QuestionReply),
        ] {
            for ptv in [false, true] {
                let video = video_payload(&fixture, ptv, b"");
                let wrap = |inner: &[u8]| nested(tag, &nested(1, inner));
                let wrapped = wrap(&video);
                let (body, role) = ordinary_body(&wrapped).unwrap().unwrap();
                assert_eq!(role, expected);
                let d = descriptor(body).unwrap().unwrap();
                assert_eq!(
                    d.kind,
                    if ptv {
                        MediaKind::VideoNote
                    } else {
                        MediaKind::Video
                    }
                );
                assert_eq!(
                    &**decrypt(&d, &fixture.body).unwrap(),
                    b"synthetic video domain fixture"
                );
                let once = wrap(&video_payload(&fixture, ptv, b"\xa0\x01\x01"));
                assert!(
                    descriptor(ordinary_body(&once).unwrap().unwrap().0)
                        .unwrap()
                        .is_none()
                );
                for bad in [
                    wrap(&wrapped),
                    wrap(&nested(55, &video)),
                    wrap(&nested(7, b"")),
                    wrap(&[video.clone(), video].concat()),
                    [wrapped, nested(1, b"X")].concat(),
                ] {
                    assert!(ordinary_body(&bad).unwrap().is_none());
                }
            }
        }
    }
    #[test]
    fn context_spoiler_video_routes_and_wrappers() {
        let fixture = video_fixture();
        let marker = b"\x8a\x01\x03\xc8\x04\x01";
        let raw = video_payload(&fixture, false, marker);
        let (inner, role) = ordinary_body(&raw).unwrap().unwrap();
        assert_eq!(role, AttachmentRole::Spoiler);
        assert_eq!(descriptor(inner).unwrap().unwrap().kind, MediaKind::Video);
        assert!(caption_fields(inner).unwrap().is_none());
        let clear = video_payload(&fixture, false, b"\x8a\x01\x03\xc8\x04\x00");
        assert_eq!(
            ordinary_body(&clear).unwrap().unwrap().1,
            AttachmentRole::Ordinary
        );
        for payload in [
            video_payload(&fixture, true, marker),
            nested(101, &nested(1, &raw)),
            [raw.clone(), clear].concat(),
        ] {
            assert!(ordinary_body(&payload).unwrap().is_none());
        }
        let once = video_payload(
            &fixture,
            false,
            &[marker.as_slice(), b"\xa0\x01\x01"].concat(),
        );
        assert!(
            descriptor(ordinary_body(&once).unwrap().unwrap().0)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn spoiler_video_requires_one_ordinary_video() {
        let fixture = video_fixture();
        let raw = video_payload(&fixture, false, b"");
        let wrapped = nested(118, &nested(1, &raw));
        let (inner, role) = ordinary_body(&wrapped).unwrap().unwrap();
        assert_eq!(role, AttachmentRole::Spoiler);
        assert_eq!(descriptor(inner).unwrap().unwrap().kind, MediaKind::Video);
        let once = nested(
            118,
            &nested(1, &video_payload(&fixture, false, b"\xa0\x01\x01")),
        );
        assert!(
            descriptor(ordinary_body(&once).unwrap().unwrap().0)
                .unwrap()
                .is_none()
        );
        for blocked in [
            nested(118, &nested(1, &wrapped)),
            nested(118, &nested(1, &[raw.clone(), raw].concat())),
            nested(118, &nested(1, &nested(55, b""))),
        ] {
            assert!(ordinary_body(&blocked).unwrap().is_none());
        }
    }

    #[tokio::test]
    async fn video_events_commit_once_and_cached_retrieval_preserves_kind() {
        use crate::{
            model::ids::{AccountId, EventCursor},
            store::{ConsumerId, MasterKey, OpenOptions, StaticKeySource},
        };
        let dir = tempfile::tempdir().unwrap();
        let options = || OpenOptions {
            path: dir.path().join("video.redb"),
            account_id: AccountId::new("test").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([9; 32]))),
            create: true,
        };
        let store = ProtocolStore::open(options()).unwrap();
        let mut config: LabRegistrationConfig =
            serde_json::from_str(crate::registration::request::TEMPLATE_JSON).unwrap();
        config.token = Zeroizing::new("offline-fixture".into());
        let fixture = video_fixture();
        for (ptv, kind) in [(false, MediaKind::Video), (true, MediaKind::VideoNote)] {
            // BZE caption=7; the encrypted hash at 11 must not be a caption.
            let payload = video_payload(&fixture, ptv, b"\x3a\x07caption");
            let key = if ptv {
                b"received:ptv".as_slice()
            } else {
                b"received:video".as_slice()
            };
            let id = hex::encode(Sha256::digest(key));
            let node = crate::binary::Node::new("message")
                .attr("from", "15555550100@s.whatsapp.net")
                .attr("id", if ptv { "ptv" } else { "video" });
            store
                .write(|tx| {
                    crate::session::AccountRecord {
                        phone: Some(config.phone.clone()),
                        registration: crate::session::RegistrationStatus::Registered,
                        ..Default::default()
                    }
                    .save(tx)?;
                    tx.put_json(
                        Table::Checkpoints,
                        key,
                        1,
                        &serde_json::json!({"status":"decrypted","protobuf":payload}),
                    )?;
                    tx.put_json(
                        Table::Checkpoints,
                        format!("media-download:{id}").as_bytes(),
                        1,
                        &serde_json::json!({"status":"downloaded","body":fixture.body}),
                    )?;
                    assert!(super::super::inbox_events::publish(
                        tx, key, &node, &payload
                    )?);
                    assert!(!super::super::inbox_events::publish(
                        tx, key, &node, &payload
                    )?);
                    Ok(())
                })
                .unwrap();
            let (actual, plain) = open(&store, &config, &id).await.unwrap();
            assert_eq!(actual, kind);
            assert_eq!(&*plain, b"synthetic video domain fixture");
        }
        drop(store);
        let store = ProtocolStore::open(options()).unwrap();
        let events = store
            .read_events(&ConsumerId::new("test").unwrap(), EventCursor::START, 10)
            .unwrap();
        assert_eq!(events.events.len(), 2);
        for event in events.events {
            let crate::sync::SyncEvent::NewMessage(message) = event.event else {
                panic!("missing video event")
            };
            let crate::model::message::MessageContent::Media {
                reference, caption, ..
            } = message.content
            else {
                panic!("missing video reference")
            };
            assert_eq!(reference.kind, crate::model::message::MediaKind::Video);
            assert_eq!(caption.as_deref(), Some("caption"));
            assert!(reference_selector(&store, &reference).is_ok());
            let json = serde_json::to_string(&reference).unwrap();
            assert!(!json.contains("whatsapp.net"));
        }
    }

    #[tokio::test]
    async fn cached_video_remains_available_beyond_ten_thousand_checkpoints() {
        use crate::{
            model::ids::AccountId,
            session::{AccountRecord, RegistrationStatus},
            store::{MasterKey, OpenOptions, StaticKeySource},
        };
        let dir = tempfile::tempdir().unwrap();
        let open_store = |create| {
            ProtocolStore::open(OpenOptions {
                path: dir.path().join("large-history.redb"),
                account_id: AccountId::new("test").unwrap(),
                key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                    [9; 32],
                ))),
                create,
            })
            .unwrap()
        };
        let store = open_store(true);
        let mut config: LabRegistrationConfig =
            serde_json::from_str(crate::registration::request::TEMPLATE_JSON).unwrap();
        config.token = Zeroizing::new("offline-fixture".into());
        let fixture = video_fixture();
        let key = b"received:video";
        let id = hex::encode(Sha256::digest(key));
        store
            .write(|tx| {
                AccountRecord {
                    phone: Some(config.phone.clone()),
                    registration: RegistrationStatus::Registered,
                    ..Default::default()
                }
                .save(tx)?;
                for index in 0..10_000 {
                    tx.put(
                        Table::Checkpoints,
                        format!("history:{index:05}").as_bytes(),
                        1,
                        b"fixture",
                    )?;
                }
                let payload = video_payload(&fixture, false, b"");
                tx.put_json(
                    Table::Checkpoints,
                    key,
                    1,
                    &serde_json::json!({"status":"decrypted","protobuf":payload}),
                )?;
                tx.put_json(
                    Table::Checkpoints,
                    format!("media-download:{id}").as_bytes(),
                    1,
                    &serde_json::json!({"status":"downloaded","body":fixture.body}),
                )
            })
            .unwrap();
        drop(store);
        let store = open_store(false);
        let entries = list(&store).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, id);
        let refs = references(&store).unwrap();
        assert_eq!(refs.len(), 1);
        assert_eq!(reference_selector(&store, &refs[0]).unwrap(), id);
        // A known selector reads only its own payload; a damaged sibling is
        // still reported when the caller asks to inspect the whole catalog.
        store
            .write(|tx| tx.put(Table::Checkpoints, b"received:unrelated", 1, b"invalid"))
            .unwrap();
        assert!(list(&store).is_err());
        let head = store.journal_head().unwrap();
        let (kind, bytes) = open(&store, &config, &id).await.unwrap();
        assert_eq!(kind, MediaKind::Video);
        assert_eq!(&*bytes, b"synthetic video domain fixture");
        assert_eq!(store.journal_head().unwrap(), head);
    }

    #[test]
    fn references_are_account_bound_and_view_once_cannot_be_exported() {
        use crate::{
            model::ids::AccountId,
            store::{MasterKey, OpenOptions, StaticKeySource},
        };
        let dir = tempfile::tempdir().unwrap();
        let open = |name: &str| {
            ProtocolStore::open(OpenOptions {
                path: dir.path().join(name),
                account_id: AccountId::new("test").unwrap(),
                create: true,
                key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                    [7; 32],
                ))),
            })
            .unwrap()
        };
        let store = open("one.redb");
        let payload = |once| {
            Envelope {
                image: Some(Image {
                    url: "https://mmg.whatsapp.net/test".into(),
                    mime: "image/png".into(),
                    hash: vec![1; 32],
                    length: 4,
                    key: vec![2; 32],
                    enc_hash: vec![3; 32],
                    once,
                }),
                document: None,
                audio: None,
                sticker: None,
                video: None,
                ptv: None,
                once: None,
                once_v2: None,
                once_ext: None,
            }
            .encode_to_vec()
        };
        let save = |once| {
            store
                .write(|tx| {
                    tx.put_json(
                        Table::Checkpoints,
                        b"received:fixture",
                        1,
                        &serde_json::json!({"status":"decrypted","protobuf":payload(once)}),
                    )
                })
                .unwrap()
        };
        save(false);
        // `media-list --json` and `GET /v1/media` serialize exactly the
        // selector, snake_case kind and advertised length: no URL, MIME,
        // key, hash or chat.
        assert_eq!(
            serde_json::to_value(list(&store).unwrap()).unwrap(),
            serde_json::json!([{
                "id": hex::encode(Sha256::digest(b"received:fixture")),
                "kind": "image",
                "bytes": 4,
            }])
        );
        let reference = references(&store).unwrap().pop().unwrap();
        let id = reference_selector(&store, &reference).unwrap();
        assert_eq!(id, hex::encode(Sha256::digest(b"received:fixture")));
        assert!(reference_selector(&open("other.redb"), &reference).is_err());
        let mut changed = reference.clone();
        changed.length = Some(5);
        assert!(reference_selector(&store, &changed).is_err());
        changed = reference.clone();
        changed.kind = crate::model::message::MediaKind::Audio;
        assert!(reference_selector(&store, &changed).is_err());
        changed = reference.clone();
        changed.mime_type = "image/jpeg".into();
        assert!(reference_selector(&store, &changed).is_err());
        save(true);
        assert!(references(&store).unwrap().is_empty());
        assert!(reference_selector(&store, &reference).is_err());
    }

    #[test]
    fn explicit_export_is_private_and_never_clobbers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ordinary.bin");
        assert_eq!(export_new(&path, b"test").unwrap(), 4);
        assert!(export_new(&path, b"replacement").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"test");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
            let link = dir.path().join("symlink");
            std::os::unix::fs::symlink(&path, &link).unwrap();
            assert!(export_new(&link, b"replacement").is_err());
            assert_eq!(std::fs::read(&path).unwrap(), b"test");
        }
    }

    #[test]
    fn ordinary_path_rejects_all_view_once_wrappers_and_flags() {
        for bytes in [
            &[0x1a, 3, 0xc8, 1, 1][..],
            &[0x42, 3, 0xa8, 1, 1],
            &[0xba, 3, 0],
            &[0xda, 3, 0],
            &[0xaa, 2, 0],
        ] {
            assert!(descriptor(bytes).unwrap().is_none());
        }
    }
}
