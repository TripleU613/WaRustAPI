//! Quoted replies: `extendedTextMessage` with a `contextInfo` that names the
//! message being replied to (docs/protocol/messaging-transport.md, "Quoted replies").
//!
//! Field numbers are from the comparison build 2.26.37.71 protobuf-lite
//! descriptors: `Message.extendedTextMessage` = 6 (`LX/BVL`), `ExtendedTextMessage.text` = 1
//! and `.contextInfo` = 17, `ContextInfo.stanzaId` = 1, `.participant` = 2,
//! `.quotedMessage` = 3 (`LX/BVK`), `.expiration` = 25 (`LX/BWx`).

use prost::Message;

#[derive(Clone, PartialEq, prost::Message)]
struct Envelope {
    #[prost(string, optional, tag = "1")]
    conversation: Option<String>,
    #[prost(message, optional, tag = "6")]
    extended: Option<Extended>,
}

#[derive(Clone, PartialEq, prost::Message)]
struct Extended {
    #[prost(string, optional, tag = "1")]
    text: Option<String>,
    // Styling for a coloured full-screen text status. Field numbers and wire
    // types read from the `LX/BZF` descriptor in comparison 2.26.37.71, not
    // from the public schema: `textArgb` 7 and `backgroundArgb` 8 are
    // **FIXED32** (type char `\u{1006}`, `& 0xFF` = 6 = FIXED32), so they are
    // fixed 4-byte little-endian, *not* varint int32. Decoding them as int32
    // would misread the wire rather than merely confuse the sign of the alpha
    // channel.
    #[prost(fixed32, optional, tag = "7")]
    text_argb: Option<u32>,
    #[prost(fixed32, optional, tag = "8")]
    background_argb: Option<u32>,
    #[prost(int32, optional, tag = "9")]
    font: Option<i32>,
    #[prost(message, optional, tag = "17")]
    context: Option<Context>,
}

#[derive(Clone, PartialEq, prost::Message)]
struct Context {
    #[prost(string, optional, tag = "1")]
    stanza_id: Option<String>,
    #[prost(string, optional, tag = "2")]
    participant: Option<String>,
    #[prost(bytes = "vec", optional, tag = "3")]
    quoted: Option<Vec<u8>>,
    // Android 2.26.43.72 DiB.dynamicMethod field 63, F2g.A05 29ee.
    #[prost(bool, tag = "63")]
    is_question: bool,
    // Android 2.26.43.72 DiB.dynamicMethod field 73, presence bit 50.
    #[prost(bool, tag = "73")]
    is_spoiler: bool,
    #[prost(uint32, optional, tag = "25")]
    expiration: Option<u32>,
}

/// Font of a styled text status (`LX/C44`, **confirmed**: `forNumber`'s
/// packed switch covers exactly 0..=8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum StatusFont {
    /// 0
    SansSerif,
    /// 1
    Serif,
    /// 2
    FacebookScriptRegular,
    /// 3
    BebasNeueRegular,
    /// 4
    SystemBold,
    /// 5
    MorningBreezeRegular,
    /// 6
    CalistogaRegular,
    /// 7
    Exo2ExtraBold,
    /// 8
    CourierPrimeBold,
}

impl StatusFont {
    /// Map a wire value, refusing anything outside the enumerated range rather
    /// than inventing a font for it.
    pub fn from_wire(value: i32) -> Option<Self> {
        Some(match value {
            0 => Self::SansSerif,
            1 => Self::Serif,
            2 => Self::FacebookScriptRegular,
            3 => Self::BebasNeueRegular,
            4 => Self::SystemBold,
            5 => Self::MorningBreezeRegular,
            6 => Self::CalistogaRegular,
            7 => Self::Exo2ExtraBold,
            8 => Self::CourierPrimeBold,
            _ => return None,
        })
    }
}

/// Presentation of a coloured full-screen text status. Absent on an ordinary
/// chat message, which carries none of these fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct TextStyle {
    /// `backgroundArgb`, ARGB with the alpha byte most significant.
    pub background_argb: Option<u32>,
    /// `textArgb`, ARGB with the alpha byte most significant.
    pub text_argb: Option<u32>,
    /// Present font, including the Android status reader’s SansSerif fallback.
    pub font: Option<StatusFont>,
}

impl TextStyle {
    /// Whether any styling was present.
    pub fn is_styled(&self) -> bool {
        self.background_argb.is_some() || self.text_argb.is_some() || self.font.is_some()
    }
}

/// A decoded text message together with its optional quote context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuotedText {
    /// Message text.
    pub text: String,
    /// Colour and font of a styled text status.
    pub style: TextStyle,
    /// Disappearing-message expiration, when non-zero.
    pub expiration: Option<u32>,
    /// `contextInfo.stanzaId`: the wire id of the message replied to.
    pub stanza_id: Option<String>,
    /// `contextInfo.participant`: the JID of the quoted message's sender.
    pub participant: Option<String>,
    /// `contextInfo.quotedMessage`: the quoted `Message`, encoded.
    pub quoted: Option<Vec<u8>>,
}

impl QuotedText {
    /// Whether any quote field is present.
    pub fn is_reply(&self) -> bool {
        self.stanza_id.is_some() || self.quoted.is_some()
    }
}

/// Decode a `conversation` or `extendedTextMessage` payload. Other fields are
/// ignored. Callers gate on the top-level field set first. Returns None for
/// context-marked spoilers to avoid presenting concealed text as ordinary text.
pub fn decode(payload: &[u8]) -> Option<QuotedText> {
    let (text, role) = decode_with_role(payload, false)?;
    // Callers that can only represent ordinary text (including quote
    // builders) must not silently discard the status spoiler marker.
    (!matches!(role, TextRole::Spoiler)).then_some(text)
}

pub(super) enum TextRole {
    Ordinary,
    Question,
    Spoiler,
}

/// F2g.A05 29ee..2a40 applies both flags independently. A concealed
/// question must never fall through to the visible question renderer.
pub(super) fn decode_with_role(
    payload: &[u8],
    status_text: bool,
) -> Option<(QuotedText, TextRole)> {
    let envelope = Envelope::decode(payload).ok()?;
    let role = match envelope.extended.as_ref().and_then(|e| e.context.as_ref()) {
        Some(c) if c.is_spoiler => TextRole::Spoiler,
        Some(c) if c.is_question => TextRole::Question,
        _ => TextRole::Ordinary,
    };
    let decoded = match (envelope.conversation, envelope.extended) {
        // A bare `conversation` carries no styling; only extendedTextMessage does.
        (Some(text), None) => Some(QuotedText {
            text,
            style: TextStyle::default(),
            expiration: None,
            stanza_id: None,
            participant: None,
            quoted: None,
        }),
        (
            None,
            Some(Extended {
                text: Some(text),
                text_argb,
                background_argb,
                font,
                context,
            }),
        ) => {
            let context = context.unwrap_or_default();
            Some(QuotedText {
                text,
                style: TextStyle {
                    background_argb,
                    text_argb,
                    // Android 2.26.43.72 FWj.CR9 01ea..0212 checks presence
                    // before falling back to ECJ.A07 for an unknown integer.
                    font: font.and_then(|value| {
                        StatusFont::from_wire(value)
                            .or_else(|| status_text.then_some(StatusFont::SansSerif))
                    }),
                },
                expiration: context.expiration.filter(|v| *v != 0),
                stanza_id: context.stanza_id,
                participant: context.participant,
                quoted: context.quoted,
            })
        }
        _ => None,
    }?;
    Some((decoded, role))
}

/// Encode a quoted reply: `extendedTextMessage{text, contextInfo{stanzaId,
/// participant, quotedMessage}}`. `quoted` is the referenced `Message`, already
/// encoded (a `conversation` text when the original is not at hand).
pub fn reply_payload(text: &str, stanza_id: &str, participant: &str, quoted: Vec<u8>) -> Vec<u8> {
    Envelope {
        conversation: None,
        extended: Some(Extended {
            text: Some(text.to_owned()),
            // A quoted reply is an ordinary chat message, not a styled status.
            text_argb: None,
            background_argb: None,
            font: None,
            context: Some(Context {
                is_question: false,
                is_spoiler: false,
                stanza_id: Some(stanza_id.to_owned()),
                participant: Some(participant.to_owned()),
                quoted: Some(quoted),
                expiration: None,
            }),
        }),
    }
    .encode_to_vec()
}

/// Add a quote to an encoded media `Message`: `contextInfo` (17) on its
/// `imageMessage` (3) or `audioMessage` (8), the field the receive path already
/// reads (`transport::media`; 2.26.37.71 `BZD`/`BZ0` `contextInfo_`, type
/// `BZL`), with the same stanzaId/participant/quotedMessage as a text reply. Every other field is
/// copied byte for byte. Anything else refuses rather than guessing where the
/// quote belongs: the view-once wrapper (55, quote semantics untraced), not
/// exactly one media field, or a media message that already has a context.
pub fn media_reply_payload(
    payload: &[u8],
    stanza_id: &str,
    participant: &str,
    quoted: Vec<u8>,
) -> crate::Result<Vec<u8>> {
    let context = Context {
        is_question: false,
        is_spoiler: false,
        stanza_id: Some(stanza_id.to_owned()),
        participant: Some(participant.to_owned()),
        quoted: Some(quoted),
        expiration: None,
    }
    .encode_to_vec();
    append_media_context(payload, &context, false)
}

/// Android 2.26.43.72 DiW.3 -> DiL.17. Accept only the plain image
/// envelope produced by the upload path. Preserve unknown inner fields.
#[cfg(all(
    feature = "experimental-registration-https",
    feature = "experimental-signal-crypto",
    feature = "experimental-noise",
    feature = "experimental-transport"
))]
pub(super) fn status_image_context(payload: &[u8], context: &[u8]) -> crate::Result<Vec<u8>> {
    append_media_context(payload, context, true)
}

fn append_media_context(
    payload: &[u8],
    context: &[u8],
    status_image: bool,
) -> crate::Result<Vec<u8>> {
    use prost::encoding::{WireType, decode_varint, encode_key, encode_varint};
    let invalid =
        |reason| crate::Error::invalid(if status_image { "status" } else { "reply" }, reason);
    let mut out = Vec::with_capacity(payload.len() + context.len() + 8);
    let mut media = 0;
    let mut buf = payload;
    while !buf.is_empty() {
        let start = buf;
        let (field, wire) = field_key(&mut buf).ok_or_else(|| invalid("invalid media payload"))?;
        if status_image && (field != 3 || wire != WireType::LengthDelimited) {
            return Err(invalid("status context requires a plain image"));
        }
        if field == 55 {
            return Err(invalid("a view-once message cannot carry a quote here"));
        }
        if matches!(field, 3 | 8) && wire == WireType::LengthDelimited {
            let length = decode_varint(&mut buf).map_err(|_| invalid("invalid media payload"))?;
            let length = usize::try_from(length)
                .ok()
                .filter(|length| *length <= buf.len())
                .ok_or_else(|| invalid("invalid media payload"))?;
            let (inner, rest) = buf.split_at(length);
            buf = rest;
            // DiL.25 is the view-once flag. The upload path omits false.
            if status_image && has_field(inner, 25) != Some(false) {
                return Err(invalid("invalid or view-once status image"));
            }
            if has_field(inner, 17).ok_or_else(|| invalid("invalid media payload"))? {
                return Err(invalid("media message already carries a context"));
            }
            let mut body = Vec::with_capacity(inner.len() + context.len() + 4);
            body.extend_from_slice(inner);
            encode_key(17, WireType::LengthDelimited, &mut body);
            encode_varint(context.len() as u64, &mut body);
            body.extend_from_slice(context);
            encode_key(field, WireType::LengthDelimited, &mut out);
            encode_varint(body.len() as u64, &mut out);
            out.extend_from_slice(&body);
            media += 1;
        } else {
            prost::encoding::skip_field(
                wire,
                field,
                &mut buf,
                prost::encoding::DecodeContext::default(),
            )
            .map_err(|_| invalid("invalid media payload"))?;
            out.extend_from_slice(&start[..start.len() - buf.len()]);
        }
    }
    if media != 1 {
        return Err(invalid("expected exactly one image or audio message"));
    }
    Ok(out)
}

/// Whether `media_reply_payload` can place a quote in this payload. Checked
/// at selection, before any network reservation, so an unsupported shape
/// fails locally instead of after a key query.
pub fn media_quote_supported(payload: &[u8]) -> bool {
    media_reply_payload(payload, "", "", Vec::new()).is_ok()
}

// Borrow only the requested submessage. Reject duplicate values rather
// than combining unrelated snapshots or copying embedded attachment keys.
pub(super) fn field(mut bytes: &[u8], wanted: u32) -> Option<&[u8]> {
    use prost::encoding::{DecodeContext, WireType, decode_key, decode_varint, skip_field};
    let mut found = None;
    while !bytes.is_empty() {
        let (tag, wire) = decode_key(&mut bytes).ok()?;
        if tag != wanted {
            skip_field(wire, tag, &mut bytes, DecodeContext::default()).ok()?;
            continue;
        }
        if found.is_some() || wire != WireType::LengthDelimited {
            return None;
        }
        let len = usize::try_from(decode_varint(&mut bytes).ok()?).ok()?;
        let (slice, rest) = bytes.split_at_checked(len)?;
        found = Some(slice);
        bytes = rest;
    }
    found
}

// DiW permits the message context alongside a single root.
pub(super) fn root(bytes: &[u8]) -> Option<u32> {
    match crate::signal::payload_fields(bytes).ok()?.as_slice() {
        [n] | [35, n] | [n, 35] => Some(*n),
        _ => None,
    }
}
pub(super) fn unwrap(bytes: &[u8]) -> Option<&[u8]> {
    let wrapper = field(bytes, root(bytes)?)?;
    if crate::signal::payload_fields(wrapper).ok()?.as_slice() != [1] {
        return None;
    }
    field(wrapper, 1)
}

fn field_key(buf: &mut &[u8]) -> Option<(u32, prost::encoding::WireType)> {
    let key = prost::encoding::decode_varint(buf).ok()?;
    let field = u32::try_from(key >> 3).ok().filter(|field| *field != 0)?;
    Some((field, prost::encoding::WireType::try_from(key & 7).ok()?))
}

/// Whether a well-formed encoded message carries `wanted`; `None` if malformed.
fn has_field(mut buf: &[u8], wanted: u32) -> Option<bool> {
    let mut found = false;
    while !buf.is_empty() {
        let (field, wire) = field_key(&mut buf)?;
        found |= field == wanted;
        prost::encoding::skip_field(
            wire,
            field,
            &mut buf,
            prost::encoding::DecodeContext::default(),
        )
        .ok()?;
    }
    Some(found)
}

/// Encode a plain `Message{conversation}` for use as a `quotedMessage`.
pub fn conversation(text: &str) -> Vec<u8> {
    Envelope {
        conversation: Some(text.to_owned()),
        extended: None,
    }
    .encode_to_vec()
}

/// Remove top-level message context (35) before quoting. Malformed outer
/// framing yields an empty conversation, never the original secret-bearing bytes.
pub fn strip_message_context(payload: &[u8]) -> Vec<u8> {
    without_field(payload, 35).unwrap_or_else(|| conversation(""))
}

fn without_field(mut buf: &[u8], omit: u32) -> Option<Vec<u8>> {
    use prost::encoding::{DecodeContext, decode_key, skip_field};
    let mut out = Vec::new();
    while !buf.is_empty() {
        let start = buf;
        let (tag, wire) = decode_key(&mut buf).ok()?;
        skip_field(wire, tag, &mut buf, DecodeContext::default()).ok()?;
        if tag != omit {
            out.extend_from_slice(&start[..start.len() - buf.len()]);
        }
    }
    Some(out)
}

#[cfg(any(
    test,
    all(
        feature = "experimental-signal-crypto",
        feature = "experimental-noise",
        feature = "experimental-transport"
    )
))]
pub(super) use saved::saved_quote;

#[cfg(any(
    test,
    all(
        feature = "experimental-signal-crypto",
        feature = "experimental-noise",
        feature = "experimental-transport"
    )
))]
mod saved {
    use super::{conversation, field, has_field, root, unwrap, without_field};
    // FQr.C9P (Android 2.26.43.72) builds fresh submessages for four
    // ordinary media roots. Apply locally regardless of the 0x63e4 rollout.
    pub(in crate::transport) fn saved_quote(payload: &[u8]) -> Vec<u8> {
        // Apply the same root checks at every level. An unknown DiW
        // may contain private fields even after stripping outer context 35.
        root(payload)
            .and_then(|kind| snapshot(payload, kind, 0))
            .unwrap_or_else(|| conversation(""))
    }

    // Android 2.26.43.72 F3d.A0B 0084..02d4 and F3d.A00.
    // Preserve plain hashes, dimensions, inline thumbnails and captions.
    // Follow only these fixed descriptor edges, never arbitrary field numbers.
    #[derive(Clone, Copy)]
    enum PreviewPart {
        Text,
        Icon,
        Link,
        Music,
    }

    fn clean_preview(mut raw: &[u8], part: PreviewPart) -> Option<Vec<u8>> {
        use PreviewPart::*;
        use prost::encoding::{DecodeContext, bytes::encode, decode_key, skip_field};
        let mut out = Vec::new();
        while !raw.is_empty() {
            let start = raw;
            let (n, w) = decode_key(&mut raw).ok()?;
            skip_field(w, n, &mut raw, DecodeContext::default()).ok()?;
            let child = match (part, n) {
                // Di6.17 is rebuilt separately by snapshot.
                (Text, 17 | 19 | 21..=23) | (Icon, 1 | 3..=5) | (Music, 5 | 7 | 11) => continue,
                // Local policy for marked view-once text.
                (Text, 30) => return None,
                (Text, 33) => Icon,
                (Text, 34) => Link,
                // F3d.A00 processes Dgy.8. Apply the same rule to
                // Di6.38 locally because it is also a 9AJ music record.
                (Link, 8) | (Text, 38) => Music,
                _ => {
                    out.extend_from_slice(&start[..start.len() - raw.len()]);
                    continue;
                }
            };
            let cleaned = clean_preview(field(start, n)?, child)?;
            encode(n, &cleaned, &mut out);
        }
        Some(out)
    }

    // DiW.dynamicMethod (2.26.43.72), including DhK versions
    // 1, 2, 3, 5 and 6. Version 4 uses the wrapper path below.
    fn attachment(tag: u32) -> bool {
        matches!(
            tag,
            4 | 5
                | 13
                | 25
                | 26
                | 30
                | 36
                | 38
                | 42
                | 45
                | 49
                | 60
                | 64
                | 75
                | 77
                | 86
                | 111
                | 119
                | 122
                | 129
        )
    }

    // Android 2.26.43.72 F3d.A0B 0526..09ee. Each DXv contains a
    // DiW in field 1. Do not pass an unsupported child through as raw bytes.
    fn quote_wrapper(tag: u32) -> bool {
        matches!(
            tag,
            37 | 40
                | 53
                | 55
                | 58
                | 59
                | 62
                | 67
                | 74
                | 85
                | 87
                | 90
                | 91
                | 93
                | 101
                | 103
                | 104
                | 106
                | 116
                | 118
                | 132
                | 134
                | 137
        )
    }

    fn wrapped_snapshot(payload: &[u8], kind: u32, depth: usize) -> Option<Vec<u8>> {
        use prost::encoding::bytes::encode;
        // Local privacy rule: no saved view-once, ephemeral or spoiler body
        // is re-embedded in a reply, including via a second wrapper.
        if matches!(kind, 37 | 40 | 55 | 59 | 118) {
            return None;
        }
        let inner = unwrap(payload)?;
        let tag = root(inner)?;
        match kind {
            // FOy.CR7 reads the V4 poll through DXv.message -> DiW.49.
            93 if tag != 49 => return None,
            53 if tag != 7 => return None,
            85 | 90 if tag != 3 => return None,
            101 | 106 if !matches!(tag, 1 | 3 | 6 | 8 | 9 | 66) => return None,
            74 | 134 if tag != 26 => return None,
            _ => {}
        }
        // F3d.A01 -> A02 copies DXv and replaces the message with
        // the result of processing its child. Bound both forms of recursion.
        let nested = snapshot(inner, tag, depth + 1)?;
        let mut wrapper = Vec::new();
        encode(1, &nested, &mut wrapper);
        let mut out = Vec::new();
        encode(kind, &wrapper, &mut out);
        Some(out)
    }

    // F3w.A0A 0118..017c follows nested quotedMessage values. Limit
    // untrusted history to eight nested levels locally.
    fn snapshot(payload: &[u8], kind: u32, depth: usize) -> Option<Vec<u8>> {
        use prost::encoding::bytes::encode;
        if depth > 8 {
            return None;
        }
        match kind {
            1 => Some(conversation(std::str::from_utf8(field(payload, 1)?).ok()?)),
            6 => {
                let body = field(payload, 6)?;
                let mut text = clean_preview(body, PreviewPart::Text)?;
                if has_field(body, 17)? {
                    let ctx = clean_context(field(body, 17)?, depth)?;
                    encode(17, &ctx, &mut text);
                }
                let mut result = Vec::new();
                encode(6, &text, &mut result);
                Some(result)
            }
            3 | 7 | 8 | 9 | 66 => media_snapshot(payload, kind, depth),
            69 => call_snapshot(field(payload, 69)?),
            29 | 39 | 43 | 48 => selection_snapshot(payload, kind, depth),
            _ if attachment(kind) => attachment_snapshot(payload, kind, depth),
            _ if quote_wrapper(kind) => wrapped_snapshot(payload, kind, depth),
            _ => None,
        }
    }

    // DfP.dynamicMethod 006e, FPs.CR7 0030..0064 (2.26.43.72).
    // Keep scalar presence, without redistributing DiX participant claims.
    fn call_snapshot(mut raw: &[u8]) -> Option<Vec<u8>> {
        use prost::encoding::{DecodeContext, WireType, decode_key, decode_varint, skip_field};
        let mut seen = 0u8;
        let mut kept = Vec::new();
        while !raw.is_empty() {
            let start = raw;
            let (tag, wire) = decode_key(&mut raw).ok()?;
            if !(1..=4).contains(&tag) {
                skip_field(wire, tag, &mut raw, DecodeContext::default()).ok()?;
                continue;
            }
            let bit = 1 << (tag - 1);
            if wire != WireType::Varint || seen & bit != 0 {
                return None;
            }
            let value = decode_varint(&mut raw).ok()?;
            // Do not turn an unknown outcome into a connected call.
            if tag == 1 && value > 1 || tag == 2 && value > 7 || tag == 4 && value > 2 {
                return None;
            }
            seen |= bit;
            kept.extend_from_slice(&start[..start.len() - raw.len()]);
        }
        // Explicit false and zero are meaningful for video, outcome and type.
        if seen & 0b1011 != 0b1011 {
            return None;
        }
        let mut result = Vec::new();
        prost::encoding::bytes::encode(69, &kept, &mut result);
        Some(result)
    }

    // Android 2.26.43.72 BOV, BOU, Df1 and BOa. A saved preview
    // retains display text and cleaned context, never the action or IDs.
    fn selection_snapshot(payload: &[u8], kind: u32, depth: usize) -> Option<Vec<u8>> {
        use prost::encoding::bytes::encode;
        let raw = field(payload, kind)?;
        let (labels, ctx): (&[u32], u32) = match kind {
            29 | 43 => (&[2], 3),
            39 => (&[1, 5], 4),
            48 => (&[1], 15),
            _ => return None,
        };
        let mut kept = Vec::new();
        for &n in labels {
            if !has_field(raw, n)? {
                continue;
            }
            let value = field(raw, n)?;
            let text = if kind == 48 { field(value, 1)? } else { value };
            std::str::from_utf8(text).ok()?;
            if kind == 48 {
                // BOa.body is a BO6 with text at 1.
                let mut body = Vec::new();
                encode(1, &text.to_vec(), &mut body);
                encode(n, &body, &mut kept);
            } else {
                encode(n, &text.to_vec(), &mut kept);
            }
        }
        if kept.is_empty() {
            return None;
        }
        if has_field(raw, ctx)? {
            encode(ctx, &clean_context(field(raw, ctx)?, depth)?, &mut kept);
        }
        let mut out = Vec::new();
        encode(kind, &kept, &mut out);
        Some(out)
    }

    // Android 2.26.43.72 DiB.dynamicMethod. DWL.A01 clears 74.
    // Locally omit ephemeralSharedSecret (27) and partnerDeepLinkToken (83).
    // Inspect every expiration (25) and spoiler (73), including duplicates.
    fn context_snapshot(mut buf: &[u8]) -> Option<Vec<u8>> {
        use prost::encoding::{DecodeContext, WireType, decode_key, decode_varint, skip_field};
        let mut kept = Vec::new();
        while !buf.is_empty() {
            let start = buf;
            let (tag, wire) = decode_key(&mut buf).ok()?;
            if matches!(tag, 25 | 73) {
                if wire != WireType::Varint || decode_varint(&mut buf).ok()? != 0 {
                    return None;
                }
            } else {
                skip_field(wire, tag, &mut buf, DecodeContext::default()).ok()?;
            }
            if !matches!(tag, 27 | 74 | 83) {
                kept.extend_from_slice(&start[..start.len() - buf.len()]);
            }
        }
        Some(kept)
    }

    fn clean_context(ctx: &[u8], depth: usize) -> Option<Vec<u8>> {
        // DWL.A00 -> A01 removes mediaDomainInfo (74). F3w.A03
        // independently clears the embedded e2EeMediaKey.
        let mut cleaned = context_snapshot(ctx)?;
        // F2d.A05 11c2..125e (2.26.43.72): DiB.68 carries two
        // independent DiW children, even without an ordinary quote.
        if has_field(&cleaned, 68)? {
            let pair = field(&cleaned, 68).and_then(|raw| {
                crate::transport::questions::snapshot_pair(raw, |msg| {
                    snapshot(msg, root(msg)?, depth + 1)
                })
            });
            cleaned = without_field(&cleaned, 68)?;
            if let Some(pair) = pair {
                prost::encoding::bytes::encode(68, &pair, &mut cleaned);
            }
        }
        if !has_field(&cleaned, 3)? {
            return Some(cleaned);
        }
        let nested = field(&cleaned, 3).and_then(|msg| snapshot(msg, root(msg)?, depth + 1));
        let mut kept = without_field(&cleaned, 3)?;
        if let Some(nested) = nested {
            prost::encoding::bytes::encode(3, &nested, &mut kept);
        } else {
            // F3w.A08 0094..00de, DWL.A02 and A03. Never orphan an
            // older author or stanza ID when dropping an unsafe quote.
            for n in [1, 2, 4] {
                kept = without_field(&kept, n)?;
            }
        }
        Some(kept)
    }

    // F3d.A04 (Android 2.26.43.72): BOZ.1 and BOL.1 both hold
    // a DiL. Locally omit the signed URL (BOZ.13) from saved replies.
    fn product_part(raw: &[u8], product: bool, depth: usize) -> Option<Vec<u8>> {
        let mut kept = without_field(raw, 1)?;
        if product {
            kept = without_field(&kept, 13)?;
        }
        if has_field(raw, 1)? {
            let image = media_body(field(raw, 1)?, 3, depth)?;
            prost::encoding::bytes::encode(1, &image, &mut kept);
        }
        Some(kept)
    }

    // Android 2.26.43.72 F3d.A0A (Di4), F3d.A0B (Di2, Dg1).
    // Copy repeated manifest entries in order and clean each context at
    // its own field number. The same tag can hold unrelated data elsewhere.
    fn attachment_snapshot(payload: &[u8], kind: u32, depth: usize) -> Option<Vec<u8>> {
        let kept = attachment_body(field(payload, kind)?, kind, depth)?;
        let mut result = Vec::new();
        prost::encoding::bytes::encode(kind, &kept, &mut result);
        Some(result)
    }

    #[derive(Clone, Copy)]
    enum CardPart {
        Message,
        Body,
        Header,
        Footer,
        Carousel,
        Template,
        Title,
        Buttons,
        OptionLabel,
        Hydrated,
        TemplateChoice,
        List,
        Section,
        Row,
        CatalogSections,
    }

    // Android 2.26.43.72 F3d.A03. BOE.1 repeats BOb messages,
    // DiR.9 is BOW (not DiW), and De0.2 is a bare Dhn audio body.
    fn card_body(mut raw: &[u8], part: CardPart, depth: usize) -> Option<Vec<u8>> {
        use CardPart::*;
        use prost::encoding::{DecodeContext, bytes::encode, decode_key, skip_field};
        if depth > 8 {
            return None;
        }
        let mut kept = Vec::new();
        let mut seen = 0u32;
        while !raw.is_empty() {
            let start = raw;
            let (n, w) = decode_key(&mut raw).ok()?;
            skip_field(w, n, &mut raw, DecodeContext::default()).ok()?;
            let item = &start[..start.len() - raw.len()];
            // Treat conflicting oneof cases as ambiguous. BOE cards, BOY sections, BO9 rows and BOX
            // options repeat in their original order.
            let bit = match (part, n) {
                (Template, 1 | 2 | 5) | (Title | Hydrated | Buttons, 1..=5) => 1,
                (Buttons, 6..=8 | 10) | (OptionLabel, 2) => 1 << n,
                (Template, 3 | 4) | (Hydrated, 6 | 7) => 1 << n,
                (TemplateChoice, 1..=3) => 1,
                (List, 1..=4 | 6..=8) | (Section, 1) | (Row, 1 | 2) => 1 << n,
                (Message, 1..=3 | 15) | (Body | Footer, 1) => 1 << n,
                (Message, 4..=7) | (Header, 3 | 4 | 6..=9) | (Footer, 2) => 1,
                _ => 0,
            };
            if seen & bit != 0 {
                return None;
            }
            seen |= bit;
            let child = || field(item, n);
            let clean = match (part, n) {
                // Android 2.26.43.72 BOY.5 repeats BO9, BO9.2 repeats
                // BOK. Keep headings and display text without BOK.3 row IDs.
                (List, 5) => card_body(child()?, Section, depth)?,
                (Section, 2) => card_body(child()?, Row, depth)?,
                (List, 8) => clean_context(child()?, depth)?,
                // BOY.6 is BOJ. Only its repeated BO8 titles are display
                // text. Exclude products, header image and business owner.
                (List, 6) | (CatalogSections, 1) => {
                    let next = if matches!(part, List) {
                        CatalogSections
                    } else {
                        Body
                    };
                    let headings = card_body(child()?, next, depth)?;
                    if headings.is_empty() {
                        continue;
                    }
                    headings
                }
                // DiS.format and DiS.hydratedTemplate may coexist.
                // F3d.A05 and A0B use the same media cases for DgY and Dfi.
                (Template, 1) => card_body(child()?, Title, depth)?,
                (Template, 2 | 4) => card_body(child()?, Hydrated, depth)?,
                // DiS.2 and .4 carry DgY. Its repeated DiG actions use
                // Dau, DfO or Dat. All three store displayText at 1.
                // Android 2.26.43.72 BOX.9 repeats BOO. Only BOO.2
                // contains BNt displayText (1). Omit empty projections.
                (Hydrated, 8) | (Buttons, 9) | (OptionLabel, 2) | (TemplateChoice, 1..=3) => {
                    let next = match part {
                        Hydrated => TemplateChoice,
                        Buttons => OptionLabel,
                        _ => Body,
                    };
                    let display = card_body(child()?, next, depth)?;
                    if display.is_empty() {
                        continue;
                    }
                    display
                }
                // Dfi.8 carries Ddv, whose labels are not DiG strings.
                (Title, 8) => continue,
                (Template, 3) => clean_context(child()?, depth)?,
                (Template, 5) => card_body(child()?, Message, depth)?,
                // BOX.2 is a document, unlike DgY.2 (text).
                (Buttons, 8) => clean_context(child()?, depth)?,
                (Buttons, 2) | (Title | Hydrated, 1) => media_body(child()?, 7, depth)?,
                (Title | Hydrated | Buttons, 3) => media_body(child()?, 3, depth)?,
                (Title | Hydrated | Buttons, 4) => media_body(child()?, 9, depth)?,
                (Message, 1) => card_body(child()?, Header, depth)?,
                // Android 2.26.43.72 BOb.dynamicMethod, BNu.1, De0.1.
                // Quotes are display-only. Omit action cases 4-6 (including
                // BOG and BO5 parameters), widgets, URL tracking and unknowns.
                (Message, 2) => card_body(child()?, Body, depth)?,
                (List, 1..=3 | 7)
                | (Section, 1)
                | (Row, 1 | 2)
                | (Body | Footer, 1)
                | (Header, 1 | 2)
                | (Buttons, 1 | 6 | 7)
                | (Hydrated, 2 | 6 | 7) => {
                    std::str::from_utf8(child()?).ok()?;
                    kept.extend_from_slice(item);
                    continue;
                }
                (Message, 3) => card_body(child()?, Footer, depth)?,
                (Message, 7) => card_body(child()?, Carousel, depth)?,
                (Message, 15) => clean_context(child()?, depth)?,
                (Carousel, 1) => card_body(child()?, Message, depth + 1)?,
                (Header, 3) => media_body(child()?, 7, depth)?,
                (Header, 4) => media_body(child()?, 3, depth)?,
                (Header, 7) => media_body(child()?, 9, depth)?,
                (Header, 8) | (Title | Hydrated | Buttons, 5) => {
                    attachment_body(child()?, 5, depth)?
                }
                (Header, 9) => attachment_body(child()?, 30, depth)?,
                (Footer, 2) => media_body(child()?, 8, depth)?,
                // DiR.5 is the attachment flag. BOX.10 and BOY.4 are types.
                (Header, 5) | (Buttons, 10) | (List, 4)
                    if w == prost::encoding::WireType::Varint =>
                {
                    kept.extend_from_slice(item);
                    continue;
                }
                (
                    Message | Header | Body | Footer | Buttons | OptionLabel | Hydrated
                    | TemplateChoice | List | Section | Row | CatalogSections,
                    _,
                ) => continue,
                _ => {
                    kept.extend_from_slice(item);
                    continue;
                }
            };
            encode(n, &clean, &mut kept);
        }
        Some(kept)
    }

    fn attachment_body(mut body: &[u8], kind: u32, depth: usize) -> Option<Vec<u8>> {
        use prost::encoding::{DecodeContext, bytes::encode, decode_key, skip_field};
        if kind == 36 {
            return card_body(body, CardPart::List, depth);
        }
        if kind == 42 {
            return card_body(body, CardPart::Buttons, depth);
        }
        // F3d.A0B 0a4e..0a8a. Db1.1 carries a DiW, while Db1.2
        // retains the original comment target. Do not copy unknown bodies.
        if kind == 77 {
            let msg = field(body, 1)?;
            let nested = snapshot(msg, root(msg)?, depth + 1)?;
            let mut out = Vec::new();
            encode(1, &nested, &mut out);
            if has_field(body, 2)? {
                encode(2, &field(body, 2)?.to_vec(), &mut out);
            }
            return Some(out);
        }
        if kind == 25 {
            return card_body(body, CardPart::Template, depth);
        }
        if kind == 45 {
            return card_body(body, CardPart::Message, depth);
        }
        let mut kept = Vec::new();
        while !body.is_empty() {
            let start = body;
            let (n, w) = decode_key(&mut body).ok()?;
            skip_field(w, n, &mut body, DecodeContext::default()).ok()?;
            let child = match (kind, n) {
                // DhQ.6 isLive. Reject a true marker even if later overwritten.
                (5, 6) => {
                    let mut value = start;
                    decode_key(&mut value).ok()?;
                    if w != prost::encoding::WireType::Varint
                        || prost::encoding::decode_varint(&mut value).ok()? != 0
                    {
                        return None;
                    }
                    kept.extend_from_slice(&start[..start.len() - body.len()]);
                    continue;
                }
                // DhK.dynamicMethod (2.26.43.72) encKey and correctAnswer.
                // Never propagate either into a saved poll preview.
                (49 | 60 | 64 | 111 | 119, 1 | 8) => continue,
                (49 | 60 | 64 | 111 | 119, 5) => clean_context(field(start, n)?, depth)?,
                // Dd9.2 repeats DeT. Process just this occurrence.
                (13, 2) => {
                    attachment_body(field(&start[..start.len() - body.len()], n)?, 4, depth)?
                }
                // Dhg.token, DhP.joinLink and DhX call link/cover handle.
                (38, 9) | (75, 6) | (122, 9 | 10) => continue,
                // FOx.CR7 01a8 reads a nested DhQ, including its own context.
                (75, 5) => attachment_body(field(start, n)?, 5, depth)?,
                // DeT, DhQ, Dd9, Dhg, DhP and DhX descriptors (2.26.43.72).
                (4 | 5 | 13 | 38, 17) | (75 | 122, 1) => clean_context(field(start, n)?, depth)?,
                // Sticker and archive transport fields. Drop every occurrence.
                (26, 1 | 3 | 4 | 8 | 10) | (86, 7 | 8 | 9 | 13 | 15 | 17) => continue,
                // BOW.product, catalog and context (F3d.A04).
                (30, 1 | 4) => product_part(field(start, n)?, n == 1, depth)?,
                (26, 17) | (30, 17) | (86, 11) | (129, 5) => {
                    clean_context(field(start, n)?, depth)?
                }
                // Di4.audio is Dhn itself. Locally apply the same limits
                // and display projection as an ordinary audio quote.
                (26, 26) => media_body(field(start, n)?, 8, depth)?,
                // Dg1.embeddedMusic -> 9AJ. F3d.A00 clears artwork secrets.
                (129, 1) => clean_preview(field(start, n)?, PreviewPart::Music)?,
                _ => {
                    kept.extend_from_slice(&start[..start.len() - body.len()]);
                    continue;
                }
            };
            encode(n, &child, &mut kept);
        }
        Some(kept)
    }

    fn media_snapshot(payload: &[u8], kind: u32, depth: usize) -> Option<Vec<u8>> {
        let mut result = Vec::new();
        prost::encoding::bytes::encode(
            kind,
            &media_body(field(payload, kind)?, kind, depth)?,
            &mut result,
        );
        Some(result)
    }

    fn media_body(mut body: &[u8], kind: u32, depth: usize) -> Option<Vec<u8>> {
        use prost::encoding::{DecodeContext, WireType, bytes::encode, decode_key, skip_field};
        let mut kept = Vec::new();
        let mut seen = [false; 35];
        while !body.is_empty() {
            let start = body;
            let (n, w) = decode_key(&mut body).ok()?;
            skip_field(w, n, &mut body, DecodeContext::default()).ok()?;
            // FQr.C9P 00f2..01f2 (DiL), 0220..0376 (DiM),
            // 038c..0556 (Di0), 056a..0692 (Dhn). Preserve explicit defaults.
            let expected = match (kind, n) {
            (_, 2 | 17)
            | (3, 3 | 16 | 32)
            | (7, 3 | 8 | 16 | 20 | 21)
            | (8, 19 | 22)
            | (9 | 66, 7 | 16 | 26)
            // F3d.A09 clears encrypted hashes on PTV. Preserve the
            // plaintext file and thumbnail hashes, length and sidecar.
            | (66,3|18|22) => WireType::LengthDelimited,
            (3, 6 | 7) | (7, 6 | 12 | 18 | 19) | (8, 5 | 6) | (9 | 66, 5 | 8 | 9 | 10 | 19) | (66,4|28|29|31|34) => {
                WireType::Varint
            }
            (8, 20) => WireType::ThirtyTwoBit,
            // Locally withhold any view-once marker, even explicit false.
            (3, 25) | (8, 21) | (9 | 66, 20) => return None,
            _ => continue,
        };
            if w != expected || std::mem::replace(seen.get_mut(n as usize)?, true) {
                return None;
            }
            if n == 17 {
                // DWL.A00 -> A01 clears DiB.mediaDomainInfo (74).
                let ctx = field(start, 17)?;
                encode(17, &clean_context(ctx, depth)?, &mut kept);
            } else if (kind, n) == (9, 19) {
                // FQr.C9P 02ea..0304: EBG.forNumber falls back to A03 (NONE).
                let mut value = start;
                decode_key(&mut value).ok()?;
                let raw = prost::encoding::decode_varint(&mut value).ok()? as i32;
                prost::encoding::int32::encode(
                    19,
                    &if (0..=3).contains(&raw) { raw } else { 0 },
                    &mut kept,
                );
            } else {
                kept.extend_from_slice(&start[..start.len() - body.len()]);
            }
        }
        Some(kept)
    }
}

#[cfg(test)]
mod tests {
    /// Payload assembled by hand from the `LX/BZF` descriptor, not by running
    /// the encoder: `extendedTextMessage{ text="Hi", textArgb=0xFFFFFFFF,
    /// backgroundArgb=0xFF25D366, font=3 }`. The two colours are written as
    /// FIXED32 (wire type 5, little-endian); reading them as varint int32 would
    /// fail to parse this at all, which is the point of pinning it.
    #[test]
    fn styled_status_text_decodes_colours_and_font() {
        let payload: &[u8] = &[
            0x32, 0x10, 0x0a, 0x02, 0x48, 0x69, 0x3d, 0xff, 0xff, 0xff, 0xff, 0x45, 0x66, 0xd3,
            0x25, 0xff, 0x48, 0x03,
        ];
        let decoded = decode(payload).expect("styled status must decode");
        assert_eq!(decoded.text, "Hi");
        assert_eq!(decoded.style.text_argb, Some(0xFFFF_FFFF));
        assert_eq!(decoded.style.background_argb, Some(0xFF25_D366));
        assert_eq!(decoded.style.font, Some(StatusFont::BebasNeueRegular));
        assert!(decoded.style.is_styled());
        // Alpha survives: a FIXED32 read keeps the top byte.
        assert_eq!(decoded.style.background_argb.unwrap() >> 24, 0xFF);
    }

    /// imageMessage{url="a"} and audioMessage{ptt=true}; the image fixture
    /// also has an unrelated outer field 35 that must survive byte for byte.
    const IMAGE: &[u8] = &[0x1a, 0x03, 0x0a, 0x01, 0x61, 0x9a, 0x02, 0x00];
    const AUDIO: &[u8] = &[0x42, 0x02, 0x30, 0x01];

    /// A media quote lands where the receive path (written from the APK
    /// descriptors) reads it, for image and audio. The parser exists only in
    /// the full comparison build.
    #[cfg(all(
        feature = "experimental-registration-https",
        feature = "experimental-signal-crypto",
        feature = "experimental-noise",
        feature = "experimental-transport"
    ))]
    #[test]
    fn media_reply_context_round_trips_through_the_receive_parser() {
        use super::super::media::quote_context;
        for payload in [IMAGE, AUDIO] {
            let out = media_reply_payload(payload, "ABC", "1@lid", conversation("parent")).unwrap();
            assert_eq!(
                quote_context(&out).unwrap(),
                Some(("ABC".to_owned(), Some("1@lid".to_owned())))
            );
        }
    }

    /// The original media fields stay a prefix of the rewritten body, other
    /// outer fields survive, and shapes with no single home for the quote refuse.
    #[test]
    fn media_reply_payload_keeps_fields_and_refuses_ambiguous_shapes() {
        for payload in [IMAGE, AUDIO] {
            let out = media_reply_payload(payload, "ABC", "1@lid", conversation("")).unwrap();
            let inner = payload[1] as usize;
            assert_eq!(out[0], payload[0]);
            assert_eq!(&out[2..2 + inner], &payload[2..2 + inner]);
            // contextInfo (17, length-delimited) follows the original fields.
            assert_eq!(&out[2 + inner..4 + inner], &[0x8a, 0x01]);
        }
        let out = media_reply_payload(IMAGE, "ABC", "1@lid", conversation("")).unwrap();
        assert!(out.ends_with(&[0x9a, 0x02, 0x00]));

        // Refusals: view-once wrapper, no or two media fields, existing
        // context, malformed bytes.
        let view_once: &[u8] = &[0xba, 0x03, 0x00];
        let two: &[u8] = &[0x1a, 0x00, 0x42, 0x00];
        let none: &[u8] = &[0x0a, 0x01, 0x61];
        let existing: &[u8] = &[0x1a, 0x03, 0x8a, 0x01, 0x00];
        let malformed: &[u8] = &[0x1a, 0x05, 0x0a];
        for (payload, reason) in [
            (view_once, "view-once"),
            (two, "exactly one"),
            (none, "exactly one"),
            (existing, "already carries"),
            (malformed, "invalid media payload"),
        ] {
            let error = media_reply_payload(payload, "ABC", "1@lid", conversation(""))
                .unwrap_err()
                .to_string();
            assert!(error.contains(reason), "{error}");
        }
    }

    /// An ordinary chat message carries none of the styling fields, and a plain
    /// `conversation` cannot carry them at all.
    #[test]
    fn unstyled_text_reports_no_style() {
        let plain = decode(b"\x0a\x05hello").expect("conversation decodes");
        assert_eq!(plain.text, "hello");
        assert!(!plain.style.is_styled());
        assert_eq!(plain.style, TextStyle::default());

        let reply = reply_payload("ok", "ABC", "1@s.whatsapp.net", conversation("hi"));
        let decoded = decode(&reply).expect("reply decodes");
        assert!(!decoded.style.is_styled());
    }

    /// The enum covers exactly 0..=8 in this build; anything else is dropped
    /// rather than mapped to a font we would be inventing.
    #[test]
    fn unknown_font_values_are_dropped() {
        for v in 0..=8 {
            assert!(StatusFont::from_wire(v).is_some(), "{v} should map");
        }
        for v in [-1, 9, 99] {
            assert!(StatusFont::from_wire(v).is_none(), "{v} must not map");
        }
    }

    use super::*;

    #[test]
    fn round_trips_a_reply() {
        let payload = reply_payload("yes", "ABC", "1@lid", conversation("hi"));
        assert_eq!(payload[0], 0x32, "extendedTextMessage is field 6");
        let decoded = decode(&payload).unwrap();
        assert_eq!(decoded.text, "yes");
        assert_eq!(decoded.stanza_id.as_deref(), Some("ABC"));
        assert_eq!(decoded.participant.as_deref(), Some("1@lid"));
        assert_eq!(
            decoded.quoted.as_deref(),
            Some(conversation("hi").as_slice())
        );
        assert!(decoded.is_reply());
        assert!(!decode(&conversation("plain")).unwrap().is_reply());
    }

    #[test]
    fn malformed_quote_never_returns_context_secret() {
        let secret = b"\x9a\x02\x08\x1a\x06SECRET";
        for tail in [&b"\x80"[..], b"\x0a\x02x", b"\x00\x00", b"\x0f", b"\x0c"] {
            let bad = [&secret[..], tail].concat();
            assert_eq!(strip_message_context(&bad), conversation(""));
            assert_eq!(saved_quote(&bad), conversation(""));
        }
    }

    #[test]
    fn call_preview_keeps_explicit_defaults_but_not_participant_claims() {
        fn call(body: &[u8]) -> Vec<u8> {
            let mut out = Vec::new();
            prost::encoding::bytes::encode(69, &body.to_vec(), &mut out);
            out
        }
        let display = b"\x08\x00\x10\x00\x18\x07\x20\x00";
        let mut raw = display.to_vec();
        raw.extend_from_slice(b"\x2a\x08\x0a\x06SECRET\x32\x03NEW");
        assert_eq!(saved_quote(&call(&raw)), call(display));
        let reply = reply_payload("ok", "ID", "1@lid", call(&raw));
        assert_eq!(
            decode(&saved_quote(&reply)).unwrap().quoted,
            Some(call(display))
        );
        for bad in [
            &display[2..],
            b"\x08\x00\x10\x08\x20\x00",
            b"\x08\x00\x10\x01\x20\x03",
            b"\x08\x00\x10\x01\x20\x00\x20\x01",
        ] {
            assert_eq!(saved_quote(&call(bad)), conversation(""));
        }
    }

    #[test]
    fn selection_snapshots_keep_labels_without_actions_or_context_secrets() {
        fn pack(tag: u32, b: &[u8]) -> Vec<u8> {
            let mut out = Vec::new();
            prost::encoding::bytes::encode(tag, &b.to_vec(), &mut out);
            out
        }
        for (kind, label, context, action) in
            [(29, 2, 3, 1), (39, 1, 4, 3), (43, 2, 3, 1), (48, 1, 15, 2)]
        {
            let value = if kind == 48 {
                pack(1, b"label")
            } else {
                b"label".to_vec()
            };
            let visible = pack(label, &value);
            let secret = pack(action, b"SECRET");
            let raw = pack(
                kind,
                &[
                    secret.clone(),
                    visible.clone(),
                    pack(context, &pack(74, b"SECRET")),
                ]
                .concat(),
            );
            let expected = pack(kind, &[visible.clone(), pack(context, b"")].concat());
            assert_eq!(saved_quote(&raw), expected);
            assert_eq!(saved_quote(&expected), expected);
            assert_eq!(saved_quote(&pack(kind, &secret)), conversation(""));
            assert_eq!(
                saved_quote(&pack(kind, &[visible.clone(), visible].concat())),
                conversation("")
            );
        }
        assert_eq!(
            saved_quote(&pack(39, &pack(5, b"desc"))),
            pack(39, &pack(5, b"desc"))
        );
    }

    #[test]
    fn unknown_saved_roots_never_reembed_opaque_fields() {
        let mut opaque = Vec::new();
        prost::encoding::bytes::encode(5000, &b"SECRET".to_vec(), &mut opaque);
        let text = conversation("visible");
        let context = b"\x9a\x02\x02\x1a\x00".to_vec();
        for msg in [
            opaque.clone(),
            [opaque.clone(), text.clone()].concat(),
            [text.clone(), opaque].concat(),
            [text.clone(), text.clone()].concat(),
            [text.clone(), context.clone(), context.clone()].concat(),
            vec![0x0a, 1, 0xff],
            vec![0x08, 1],
            context.clone(),
        ] {
            assert_eq!(saved_quote(&msg), conversation(""));
            let reply = reply_payload("ok", "OLD", "1@lid", msg);
            let projected = decode(&saved_quote(&reply)).unwrap();
            assert_eq!(projected.text, "ok");
            assert!(!projected.is_reply());
        }
        assert_eq!(saved_quote(&[context.clone(), text.clone()].concat()), text);
        assert_eq!(saved_quote(&[text.clone(), context].concat()), text);
    }

    #[test]
    fn saved_list_previews_keep_sections_but_drop_identifiers_and_catalog_links() {
        fn pack(tag: u32, b: &[u8]) -> Vec<u8> {
            let mut out = Vec::new();
            prost::encoding::bytes::encode(tag, &b.to_vec(), &mut out);
            out
        }
        let build = |catalog: bool, private: bool| {
            let mut menu = pack(2, b"description");
            menu.extend([0x20, if catalog { 2 } else { 1 }]);
            let mut groups = Vec::new();
            for heading in ["second", "first"] {
                let mut section = pack(1, heading.as_bytes());
                if catalog {
                    if private {
                        section.extend(pack(2, &pack(1, b"product-id")));
                    }
                    groups.extend(pack(1, &section));
                } else {
                    for name in ["two", "one", "one"] {
                        let mut row = [pack(1, name.as_bytes()), pack(2, b"detail")].concat();
                        if private {
                            row.extend(pack(3, b"row-id"));
                            row.extend(pack(77, b"future"));
                        }
                        section.extend(pack(2, &row));
                    }
                    menu.extend(pack(5, &section));
                }
            }
            if catalog {
                if private {
                    groups.extend(pack(2, b"header"));
                    groups.extend(pack(3, b"owner"));
                }
                menu.extend(pack(6, &groups));
            }
            pack(36, &menu)
        };
        for catalog in [false, true] {
            let expected = build(catalog, false);
            assert_eq!(saved_quote(&build(catalog, true)), expected);
            assert_eq!(saved_quote(&expected), expected);
        }
        let row = [pack(1, b"a"), pack(1, b"b")].concat();
        assert_eq!(
            saved_quote(&pack(36, &pack(5, &pack(2, &row)))),
            conversation("")
        );
    }

    #[test]
    fn order_and_calendar_snapshots_preserve_display_fields_by_descriptor() {
        fn pack(tag: u32, b: &[u8]) -> Vec<u8> {
            let mut out = Vec::new();
            prost::encoding::bytes::encode(tag, &b.to_vec(), &mut out);
            out
        }
        for (tag, context, title, hidden) in [
            (36, 8, 1, &[][..]),
            (38, 17, 7, &[9]),
            (75, 1, 3, &[6]),
            (122, 1, 3, &[9, 10]),
        ] {
            let label = pack(title, b"label");
            let mut raw = label.clone();
            for &n in hidden {
                raw.extend(pack(n, b"SECRET"));
            }
            raw.extend(pack(context, &pack(74, b"SECRET")));
            let expected = pack(tag, &[label, pack(context, b"")].concat());
            assert_eq!(saved_quote(&pack(tag, &raw)), expected);
            assert_eq!(saved_quote(&expected), expected);
        }
        let event = |ctx: &[u8]| pack(75, &pack(5, &pack(17, ctx)));
        assert_eq!(saved_quote(&event(&pack(27, b"SECRET"))), event(b""));
        assert_eq!(
            saved_quote(&pack(75, &pack(5, b"\x30\x01"))),
            conversation("")
        );
    }

    #[test]
    fn contact_and_location_quotes_preserve_order_and_drop_unsafe_contexts() {
        fn pack(tag: u32, b: &[u8]) -> Vec<u8> {
            let mut out = Vec::new();
            prost::encoding::bytes::encode(tag, &b.to_vec(), &mut out);
            out
        }
        let card = |name: &[u8], secret: bool| {
            let ctx = if secret {
                pack(27, b"SECRET")
            } else {
                Vec::new()
            };
            [pack(16, name), pack(17, &ctx)].concat()
        };
        let bundle = |secret: bool| {
            pack(
                13,
                &[pack(2, &card(b"A", secret)), pack(2, &card(b"B", secret))].concat(),
            )
        };
        assert_eq!(saved_quote(&bundle(true)), bundle(false));
        assert_eq!(
            saved_quote(&pack(4, &card(b"A", true))),
            pack(4, &card(b"A", false))
        );
        let point = |ctx: &[u8]| pack(5, &[pack(3, b"place"), pack(17, ctx)].concat());
        assert_eq!(saved_quote(&point(&pack(74, b"SECRET"))), point(b""));
        let live = b"\x30\x01\x30\x00";
        for msg in [
            pack(5, live),
            pack(18, b"live"),
            pack(42, &pack(5, live)),
            pack(45, &pack(1, &pack(8, live))),
            pack(25, &pack(4, &pack(5, live))),
        ] {
            assert_eq!(saved_quote(&msg), conversation(""));
        }
    }

    #[test]
    fn poll_snapshots_remove_both_secret_locations_and_quiz_answers() {
        fn pack(tag: u32, b: &[u8]) -> Vec<u8> {
            let mut out = Vec::new();
            prost::encoding::bytes::encode(tag, &b.to_vec(), &mut out);
            out
        }
        let title = pack(2, b"vote");
        let option = pack(3, &pack(1, b"choice"));
        let key = pack(1, b"SECRET");
        let raw = [
            key.clone(),
            title.clone(),
            option.clone(),
            key,
            pack(5, &pack(27, b"SECRET")),
            pack(8, &pack(1, b"choice")),
        ]
        .concat();
        let display = [title, option, pack(5, b"")].concat();
        for version in [49, 60, 64, 93, 111, 119] {
            let envelope = |body: &[u8]| {
                if version == 93 {
                    pack(93, &pack(1, &pack(49, body)))
                } else {
                    pack(version, body)
                }
            };
            let msg = [envelope(&raw), pack(35, &pack(3, b"SECRET"))].concat();
            assert_eq!(saved_quote(&msg), envelope(&display));
            let reply = reply_payload("ok", "ID", "1@lid", msg);
            assert_eq!(
                decode(&saved_quote(&reply)).unwrap().quoted,
                Some(envelope(&display))
            );
        }
        assert_eq!(
            saved_quote(&pack(93, &pack(1, &conversation("wrong")))),
            conversation("")
        );
        assert_eq!(saved_quote(&pack(49, b"\x0a\x06x")), conversation(""));
    }

    #[test]
    fn hydrated_quotes_reduce_all_action_cases_to_display_text() {
        fn pack(n: u32, bytes: &[u8]) -> Vec<u8> {
            let mut out = Vec::new();
            prost::encoding::bytes::encode(n, &bytes.to_vec(), &mut out);
            out
        }
        let mut source = pack(6, b"menu");
        let mut display = source.clone();
        for case in [3, 2, 1] {
            let text = pack(1, format!("label {case}").as_bytes());
            let action = [text.clone(), pack(2, b"target"), pack(3, b"alternate")].concat();
            source.extend(pack(8, &pack(case, &action)));
            display.extend(pack(8, &pack(case, &text)));
        }
        source.extend(pack(9, b"id"));
        let wrap = |body: &[u8]| pack(25, &[pack(2, body), pack(4, body)].concat());
        assert_eq!(saved_quote(&wrap(&source)), wrap(&display));
        assert_eq!(saved_quote(&wrap(&display)), wrap(&display));
        let mixed = [pack(1, b""), pack(2, b"")].concat();
        assert_eq!(saved_quote(&wrap(&pack(8, &mixed))), conversation(""));
        assert_eq!(
            saved_quote(&pack(25, &pack(1, &pack(8, b"opaque")))),
            pack(25, &pack(1, b""))
        );
    }

    #[test]
    fn saved_button_options_keep_ordered_labels_without_action_data() {
        fn pack(n: u32, bytes: &[u8]) -> Vec<u8> {
            let mut out = Vec::new();
            prost::encoding::bytes::encode(n, &bytes.to_vec(), &mut out);
            out
        }
        let mut original = pack(6, b"choose");
        let mut expected = original.clone();
        for name in ["B", "A", "B"] {
            let label = pack(1, name.as_bytes());
            let nested = [label.clone(), pack(3, b"private")].concat();
            let option = [pack(1, b"id"), pack(2, &nested), pack(4, b"flow")].concat();
            original.extend(pack(9, &option));
            original.extend(pack(9, &pack(4, b"flow-only")));
            expected.extend(pack(9, &pack(2, &label)));
        }
        let clean = pack(42, &expected);
        assert_eq!(saved_quote(&pack(42, &original)), clean);
        assert_eq!(saved_quote(&clean), clean);
        let label = pack(2, &pack(1, b"name"));
        let duplicate = [label.clone(), label].concat();
        assert_eq!(
            saved_quote(&pack(42, &pack(9, &duplicate))),
            conversation("")
        );
    }

    #[test]
    fn comment_snapshot_preserves_target_and_cleans_menu_media() {
        fn pack(n: u32, b: &[u8]) -> Vec<u8> {
            let mut out = Vec::new();
            prost::encoding::bytes::encode(n, &b.to_vec(), &mut out);
            out
        }
        let target = pack(2, &pack(3, b"ID"));
        let comment = |m: &[u8]| pack(77, &[pack(1, m), target.clone()].concat());
        for tag in 2..=4 {
            let menu = |raw: bool| {
                let mut display = pack(2, b"mime");
                if raw {
                    display.extend(pack(1, b"SECRET"));
                }
                let ctx = if raw { pack(74, b"SECRET") } else { vec![] };
                pack(
                    42,
                    &[
                        pack(tag, &display),
                        pack(6, b"choose"),
                        pack(8, &ctx),
                        pack(9, &pack(2, &pack(1, b"a"))),
                        pack(9, &pack(2, &pack(1, b"b"))),
                    ]
                    .concat(),
                )
            };
            assert_eq!(saved_quote(&menu(true)), menu(false));
            assert_eq!(saved_quote(&comment(&menu(true))), comment(&menu(false)));
        }
        let text = pack(42, &pack(1, b"header"));
        assert_eq!(saved_quote(&text), text);
        let mixed = pack(42, &[pack(1, b"header"), pack(2, b"")].concat());
        assert_eq!(saved_quote(&comment(&mixed)), conversation(""));
        let concealed = pack(37, &pack(1, &text));
        assert_eq!(saved_quote(&comment(&concealed)), conversation(""));
        let dup = pack(77, &[pack(1, &text), pack(1, &text)].concat());
        assert_eq!(saved_quote(&dup), conversation(""));
    }

    #[test]
    fn interactive_quotes_keep_display_text_without_actions_or_tracking() {
        fn pack(n: u32, b: &[u8]) -> Vec<u8> {
            let mut out = Vec::new();
            prost::encoding::bytes::encode(n, &b.to_vec(), &mut out);
            out
        }
        let display = |raw: bool| {
            let mut card = Vec::new();
            for n in 1..=3 {
                let mut text = pack(1, "Café".as_bytes());
                if raw {
                    text.extend(pack(10, b"widget"));
                }
                card.extend(pack(n, &text));
            }
            card
        };
        let button = [pack(1, b"open_webview"), pack(2, b"private")].concat();
        let flow = [pack(1, &button), pack(2, b"parameters")].concat();
        let raw = [
            display(true),
            pack(6, &flow),
            pack(8, b"widget"),
            pack(16, b"tracking"),
            pack(99, b"future"),
        ]
        .concat();
        for wrap in [0, 1, 2] {
            let outer = |card: &[u8]| match wrap {
                0 => pack(45, card),
                1 => pack(25, &pack(5, card)),
                _ => pack(45, &pack(7, &pack(1, card))),
            };
            let expected = outer(&display(false));
            assert_eq!(saved_quote(&outer(&raw)), expected);
            assert_eq!(saved_quote(&expected), expected);
        }
        for bad in [pack(1, &[0xff]), [pack(1, b"a"), pack(1, b"b")].concat()] {
            assert_eq!(saved_quote(&pack(45, &pack(2, &bad))), conversation(""));
        }
    }

    #[test]
    fn carousel_snapshot_cleans_media_recursively_without_reordering_cards() {
        fn pack(n: u32, b: &[u8]) -> Vec<u8> {
            let mut out = Vec::new();
            prost::encoding::bytes::encode(n, &b.to_vec(), &mut out);
            out
        }
        let make = |secret: bool| {
            let mut carousel = Vec::new();
            for n in [3, 4, 7, 9] {
                let mut media = pack(2, b"mime");
                if secret {
                    media.extend(pack(1, b"SECRET"));
                }
                let body = if n == 9 {
                    pack(1, &pack(1, &media))
                } else {
                    media.clone()
                };
                let header = [pack(1, &[n as u8]), pack(n, &body)].concat();
                let footer = [pack(1, b"footer"), pack(2, &media)].concat();
                let ctx = if secret {
                    pack(74, b"SECRET")
                } else {
                    Vec::new()
                };
                let card = [pack(1, &header), pack(3, &footer), pack(15, &ctx)].concat();
                carousel.extend(pack(1, &card));
            }
            pack(45, &pack(7, &carousel))
        };
        assert_eq!(saved_quote(&make(true)), make(false));
        assert_eq!(saved_quote(&make(false)), make(false));
        let mixed = [pack(4, b""), pack(9, b"")].concat();
        assert_eq!(saved_quote(&pack(45, &pack(1, &mixed))), conversation(""));
        let mut deep = pack(2, b"");
        for _ in 0..8 {
            deep = pack(7, &pack(1, &deep));
        }
        assert_eq!(saved_quote(&pack(45, &deep)), pack(45, &deep));
        assert_eq!(
            saved_quote(&pack(45, &pack(7, &pack(1, &deep)))),
            conversation("")
        );
    }

    #[test]
    fn template_snapshot_cleans_both_hydrated_slots_and_alternate_formats() {
        fn pack(n: u32, b: &[u8]) -> Vec<u8> {
            let mut out = Vec::new();
            prost::encoding::bytes::encode(n, &b.to_vec(), &mut out);
            out
        }
        let display = pack(2, b"mime");
        let raw = [display.clone(), pack(1, b"SECRET")].concat();
        for n in [1, 3, 4] {
            for format in [1, 2, 5] {
                let make = |body: &[u8]| {
                    let title = [pack(n, body), pack(6, b"body")].concat();
                    let first = if format == 5 {
                        pack(1, &pack(4, body))
                    } else {
                        title.clone()
                    };
                    pack(25, &[pack(format, &first), pack(4, &title)].concat())
                };
                assert_eq!(saved_quote(&make(&raw)), make(&display));
            }
        }
        assert_eq!(
            saved_quote(&pack(25, &[pack(1, b""), pack(2, b"")].concat())),
            conversation("")
        );
        assert_eq!(
            saved_quote(&pack(25, &pack(3, &pack(74, b"SECRET")))),
            pack(25, &pack(3, b""))
        );
    }

    #[test]
    fn product_quote_cleans_both_image_slots_and_the_outer_context() {
        fn pack(tag: u32, bytes: &[u8]) -> Vec<u8> {
            let mut out = Vec::new();
            prost::encoding::bytes::encode(tag, &bytes.to_vec(), &mut out);
            out
        }
        let title = pack(2, b"title");
        let thumb = pack(16, b"thumb");
        let image = pack(
            1,
            &[pack(1, b"SECRET"), pack(8, b"SECRET"), thumb.clone()].concat(),
        );
        let product = [image.clone(), title.clone(), pack(13, b"SECRET")].concat();
        let catalog = [title.clone(), image.clone()].concat();
        let card = pack(
            30,
            &[
                pack(1, &product),
                pack(4, &catalog),
                pack(17, &pack(74, b"SECRET")),
            ]
            .concat(),
        );
        let part = [title, pack(1, &thumb)].concat();
        let clean = pack(
            30,
            &[pack(1, &part), pack(4, &part), pack(17, b"")].concat(),
        );
        assert_eq!(saved_quote(&card), clean);
        assert_eq!(saved_quote(&clean), clean);
        let reply = reply_payload("ok", "ID", "1@lid", card);
        assert_eq!(decode(&saved_quote(&reply)).unwrap().quoted, Some(clean));
        for slot in [1, 4] {
            let dup = pack(slot, &[image.clone(), image.clone()].concat());
            assert_eq!(saved_quote(&pack(30, &dup)), conversation(""));
            let concealed = pack(slot, &pack(1, b"\xc8\x01\x01"));
            assert_eq!(saved_quote(&pack(30, &concealed)), conversation(""));
        }
    }

    #[test]
    fn saved_context_drops_ephemeral_secrets_and_partner_tokens_at_every_depth() {
        fn pack(tag: u32, bytes: &[u8]) -> Vec<u8> {
            let mut out = Vec::new();
            prost::encoding::bytes::encode(tag, &bytes.to_vec(), &mut out);
            out
        }
        let carrier = |ctx: &[u8]| pack(6, &pack(17, ctx));
        let kept = pack(1, b"ID");
        let raw = [
            pack(27, b"SECRET"),
            kept.clone(),
            pack(83, b"TOKEN"),
            pack(27, b"SECOND"),
        ]
        .concat();
        let clean = carrier(&kept);
        assert_eq!(saved_quote(&carrier(&raw)), clean);
        let nested = [raw.clone(), pack(3, &carrier(&raw))].concat();
        assert_eq!(
            saved_quote(&carrier(&nested)),
            carrier(&[kept, pack(3, &clean)].concat())
        );
    }

    #[test]
    fn saved_context_rejects_concealed_content_even_before_an_explicit_zero() {
        use prost::encoding::{bytes::encode, uint32};
        for tag in [25, 73] {
            for kind in [3, 6, 7, 8, 9, 26, 66] {
                let carrier = |ctx: Vec<u8>| {
                    let mut body = Vec::new();
                    encode(17, &ctx, &mut body);
                    let mut msg = Vec::new();
                    encode(kind, &body, &mut msg);
                    msg
                };
                let mut off = Vec::new();
                uint32::encode(tag, &0, &mut off);
                let visible = carrier(off.clone());
                assert_eq!(saved_quote(&visible), visible);
                let mut on = Vec::new();
                uint32::encode(tag, &1, &mut on);
                on.extend(off);
                let concealed = carrier(on);
                assert_eq!(saved_quote(&concealed), conversation(""));
                let outer = reply_payload("ok", "ID", "1@lid", concealed);
                assert!(!decode(&saved_quote(&outer)).unwrap().is_reply());
                let mut bad = Vec::new();
                encode(tag, &vec![1u8], &mut bad);
                assert_eq!(saved_quote(&carrier(bad)), conversation(""));
            }
        }
    }

    #[test]
    fn saved_question_pair_cleans_both_messages_and_preserves_optional_zero() {
        fn pack(tag: u32, bytes: &[u8]) -> Vec<u8> {
            let mut out = Vec::new();
            prost::encoding::bytes::encode(tag, &bytes.to_vec(), &mut out);
            out
        }
        let carrier = |pair: &[u8]| pack(6, &pack(17, &pack(68, pair)));
        let image = pack(3, &[pack(1, b"SECRET"), pack(2, b"jpeg")].concat());
        let clean = pack(3, &pack(2, b"jpeg"));
        for id in [&b""[..], b"\x08\x00"] {
            let pair = |msg: &[u8]| [id.to_vec(), pack(2, msg), pack(3, msg)].concat();
            let original = pair(&image);
            let expected = carrier(&pair(&clean));
            assert_eq!(saved_quote(&carrier(&original)), expected);
            assert_eq!(saved_quote(&expected), expected);
            let duplicate = [original, pack(3, &image)].concat();
            assert_eq!(saved_quote(&carrier(&duplicate)), pack(6, &pack(17, b"")));
        }
    }

    #[test]
    fn sticker_and_music_snapshots_keep_their_own_fields() {
        use prost::encoding::bytes::encode;
        fn pack(tag: u32, bytes: &[u8]) -> Vec<u8> {
            let mut out = Vec::new();
            encode(tag, &bytes.to_vec(), &mut out);
            out
        }
        let mut context = b"\x0a\x01X".to_vec();
        context.extend(pack(74, b"SECRET"));
        for (kind, tag, display, hidden) in [
            (
                26,
                17,
                &b"\x2a\x04webp\x68\x01"[..],
                &[1, 3, 4, 8, 10, 4][..],
            ),
            (
                86,
                11,
                b"\x12\x01P\x22\x03\x0a\x01a\x22\x03\x0a\x01b",
                &[7, 8, 9, 13, 15, 17, 8],
            ),
            (129, 5, b"\x12\x01U", &[]),
        ] {
            let mut body = display.to_vec();
            for &n in hidden {
                body.extend(pack(n, b"SECRET"));
            }
            body.extend(pack(tag, &context));
            let mut expected = display.to_vec();
            expected.extend(pack(tag, b"\x0a\x01X"));
            if kind != 86 {
                let (n, mut child, private) = if kind == 26 {
                    (26, b"\x30\x01".to_vec(), &[1, 7, 8, 9][..])
                } else {
                    (1, b"\x22\x01T".to_vec(), &[5, 7, 11][..])
                };
                expected.extend(pack(n, &child));
                for &tag in private {
                    child.extend(pack(tag, b"SECRET"));
                }
                body.extend(pack(n, &child));
            }
            let msg = pack(kind, &body);
            let projected = pack(kind, &expected);
            assert_eq!(saved_quote(&msg), projected);
            assert_eq!(saved_quote(&projected), projected);
            if kind == 26 {
                for wrapper in [74, 134] {
                    assert_eq!(
                        saved_quote(&pack(wrapper, &pack(1, &msg))),
                        pack(wrapper, &pack(1, &projected))
                    );
                }
            }
        }
        let duplicate = [pack(26, b""), pack(26, b"")].concat();
        assert_eq!(saved_quote(&pack(26, &duplicate)), conversation(""));
        assert_eq!(
            saved_quote(&pack(26, &pack(26, b"\xa8\x01\x01"))),
            conversation("")
        );
    }

    #[test]
    fn wrapped_quotes_preserve_supported_shapes_without_media_secrets() {
        use prost::encoding::bytes::encode;
        fn pack(tag: u32, bytes: &[u8]) -> Vec<u8> {
            let mut out = Vec::new();
            encode(tag, &bytes.to_vec(), &mut out);
            out
        }
        let wrap = |tag, body: &[u8]| pack(tag, &pack(1, body));
        for (wrapper, kind, key, display) in [
            (53, 7, 7, &b"\x42\x03doc"[..]),
            (85, 3, 8, b"\x1a\x03pic"),
            (90, 3, 8, b"\x1a\x03pic"),
            (101, 8, 7, b"\x30\x01"),
            (106, 66, 6, b"\x28\x05"),
            (91, 9, 6, b"\x3a\x03vid"),
        ] {
            let mut media = display.to_vec();
            encode(key, &b"SECRET".to_vec(), &mut media);
            let mut msg = pack(kind, &media);
            encode(35, &b"SECRET".to_vec(), &mut msg);
            let quote = saved_quote(&wrap(wrapper, &msg));
            assert_eq!(quote, wrap(wrapper, &pack(kind, display)));
            assert_eq!(saved_quote(&quote), quote);
            let reply = reply_payload("ok", "OLD", "1@lid", wrap(wrapper, &msg));
            assert_eq!(decode(&saved_quote(&reply)).unwrap().quoted, Some(quote));
        }
        let mut video = b"\x1a\x01H\x28\x01\xb2\x01\x01T".to_vec();
        prost::encoding::int32::encode(34, &1, &mut video);
        let expected = pack(66, &video);
        for tag in [1, 6, 11, 13, 21, 23] {
            encode(tag, &b"SECRET".to_vec(), &mut video);
        }
        prost::encoding::int64::encode(14, &1, &mut video);
        assert_eq!(saved_quote(&pack(66, &video)), expected);
        prost::encoding::int32::encode(34, &0, &mut video);
        assert_eq!(saved_quote(&pack(66, &video)), conversation(""));
        for tag in [37, 40, 55, 59, 118] {
            let concealed = wrap(tag, &conversation("SECRET"));
            assert_eq!(saved_quote(&concealed), conversation(""));
            assert_eq!(saved_quote(&wrap(58, &concealed)), conversation(""));
        }
        let msg = pack(3, b"\x1a\x03pic");
        let duplicate = [pack(1, &msg), pack(1, &msg)].concat();
        for bad in [
            pack(85, &duplicate),
            wrap(53, &msg),
            wrap(85, &conversation("SECRET")),
            pack(66, b"\xa0\x01\x01"),
        ] {
            assert_eq!(saved_quote(&bad), conversation(""));
        }
        let mut deep = msg;
        for _ in 0..9 {
            deep = wrap(91, &deep);
        }
        assert_eq!(saved_quote(&deep), conversation(""));
    }

    #[test]
    fn quoted_previews_clear_remote_credentials_at_each_level() {
        use prost::encoding::bytes::encode;
        fn marked(keep: &[u8], remove: &[u32]) -> Vec<u8> {
            let mut body = keep.to_vec();
            for &n in remove {
                encode(n, &b"SECRET".to_vec(), &mut body);
            }
            body
        }
        let mut music = marked(b"\x22\x04Song\x32\x01H", &[5, 7, 11]);
        let mut link = Vec::new();
        encode(8, &music, &mut link);
        let mut text = marked(b"\x0a\x02Hi\xa2\x01\x01H", &[19, 21, 22, 22]);
        prost::encoding::int64::encode(23, &77, &mut text);
        let mut icon = marked(b"\x12\x01H\x30\x05", &[1, 3, 4]);
        prost::encoding::int64::encode(5, &88, &mut icon);
        encode(33, &icon, &mut text);
        encode(34, &link, &mut text);
        music.extend_from_slice(b"\x1a\x01A");
        encode(38, &music, &mut text);
        let mut msg = Vec::new();
        encode(6, &text, &mut msg);
        let reply = saved_quote(&reply_payload("reply", "OLD", "1@lid", msg));
        assert!(!reply.windows(6).any(|w| w == b"SECRET"));
        let quoted = decode(&reply).unwrap().quoted.unwrap();
        let text = field(&quoted, 6).unwrap();
        assert_eq!(
            crate::signal::payload_fields(text).unwrap(),
            [1, 20, 33, 34, 38]
        );
        assert_eq!(field(text, 33).unwrap(), b"\x12\x01H\x30\x05");
        assert_eq!(
            field(field(text, 34).unwrap(), 8).unwrap(),
            b"\x22\x04Song\x32\x01H"
        );
        assert_eq!(field(text, 38).unwrap(), b"\x22\x04Song\x32\x01H\x1a\x01A");
        assert_eq!(saved_quote(&quoted), quoted);
        for bad in [
            &b"\x32\x04\x8a\x02\x01\x80"[..],
            b"\x32\x03\xf0\x01\x01",
            b"\x32\x06\x8a\x02\x00\x8a\x02\x00",
        ] {
            assert_eq!(saved_quote(bad), conversation(""));
        }
    }

    #[test]
    fn saved_quotes_clean_media_through_text_and_media_parents() {
        use prost::encoding::bytes::encode;
        let mut inner = b"\x1a\x03pic".to_vec();
        encode(8, &b"SECRET".to_vec(), &mut inner);
        let mut raw = Vec::new();
        encode(3, &inner, &mut raw);
        let reply = reply_payload("body", "OLDER", "1@lid", raw);
        let mut context = b"\x0a\x01X".to_vec();
        encode(3, &reply, &mut context);
        encode(74, &b"SECRET".to_vec(), &mut context);
        let mut media = vec![0x30, 1];
        encode(17, &context, &mut media);
        let mut msg = Vec::new();
        encode(8, &media, &mut msg);
        let safe = saved_quote(&msg);
        assert_eq!(saved_quote(&safe), safe);
        assert!(!safe.windows(6).any(|w| w == b"SECRET"));
        let context = field(field(&safe, 8).unwrap(), 17).unwrap();
        assert_eq!(field(context, 1).unwrap(), b"X");
        let previous = decode(field(context, 3).unwrap()).unwrap();
        assert_eq!(previous.stanza_id.as_deref(), Some("OLDER"));
        assert_eq!(previous.quoted.unwrap(), b"\x1a\x05\x1a\x03pic");
    }

    #[test]
    fn saved_quotes_bound_depth_and_clear_unusable_targets() {
        let mut msg = conversation("SECRET");
        for _ in 0..10 {
            msg = reply_payload("body", "OLD", "2@lid", msg);
        }
        let safe = saved_quote(&msg);
        assert!(!safe.windows(6).any(|w| w == b"SECRET"));
        let mut node = decode(&safe).unwrap();
        for _ in 0..8 {
            node = decode(&node.quoted.unwrap()).unwrap();
        }
        assert_eq!(node.text, "body");
        assert!(!node.is_reply());
        for inner in [&b"\x42\x03\xa8\x01\x01"[..], b"\x80", b"\x42\x00\x42\x00"] {
            let outer = reply_payload("ok", "STALE", "3@lid", inner.to_vec());
            let clean = decode(&saved_quote(&outer)).unwrap();
            assert_eq!(clean.text, "ok");
            assert!(!clean.is_reply());
        }
    }

    #[test]
    fn media_quote_handles_gif_fallback_and_concealed_roots() {
        for value in [0, 1, 2, 3, 4, 127] {
            let quote = saved_quote(&[0x4a, 3, 0x98, 1, value]);
            assert_eq!(
                quote,
                [0x4a, 3, 0x98, 1, if value <= 3 { value } else { 0 }]
            );
        }
        for bad in [
            &b"\x1a\x03\xc8\x01\x01"[..],
            b"\x4a\x03\xa0\x01\x01",
            b"\x1a\x00\x4a\x00",
            b"\x3a\x04\x42\x00\x42\x00",
        ] {
            assert_eq!(saved_quote(bad), conversation(""));
        }
    }

    #[test]
    fn audio_quote_keeps_present_defaults_without_media_credentials() {
        use prost::encoding::bytes::encode;
        let mut audio = Vec::new();
        for tag in [1, 3, 7, 8, 9, 18, 45] {
            encode(tag, &b"SECRET".to_vec(), &mut audio);
        }
        // Dhn: MIME, zero seconds, false PTT, empty waveform, zero ARGB, label.
        let safe = b"\x12\x03ogg\x28\x00\x30\x00\x9a\x01\x00\xa5\x01\x00\x00\x00\x00\xb2\x01\x01x";
        audio.extend(safe);
        let mut ctx = b"\x0a\x01X".to_vec();
        encode(74, &b"SECRET".to_vec(), &mut ctx);
        encode(17, &ctx, &mut audio);
        let mut raw = Vec::new();
        encode(8, &audio, &mut raw);
        encode(35, &b"SECRET".to_vec(), &mut raw);
        let result = saved_quote(&raw);
        let expected = [&safe[..], b"\x8a\x01\x03\x0a\x01X"].concat();
        assert_eq!(field(&result, 8).unwrap(), expected);
        assert_eq!(crate::signal::payload_fields(&result).unwrap(), [8]);
        assert_eq!(saved_quote(&result), result);
        assert!(
            !reply_payload("body", "id", "1@lid", result)
                .windows(6)
                .any(|w| w == b"SECRET")
        );
        for bad in [
            &b"\x42\x03\xa8\x01\x01"[..],
            b"\x42\x00\x42\x00",
            b"\x42\x04\x30\x01\x30\x00",
            b"\x42\x04\x8a\x01\x01\x80",
            b"\x42\x00\x0a\x00",
        ] {
            assert_eq!(saved_quote(bad), conversation(""));
        }
    }

    #[test]
    fn strips_message_context_only() {
        let mut poll = vec![0x9a, 0x02, 0x02, 0x1a, 0x00]; // field 35 {field 3 empty}
        poll.extend_from_slice(&conversation("x"));
        assert_eq!(strip_message_context(&poll), conversation("x"));
        assert_eq!(strip_message_context(&conversation("x")), conversation("x"));
    }
}
