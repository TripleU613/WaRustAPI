//! Offline Android question and quoted reply writers (APK 2.26.43.72).
use super::{
    quotes::{field, root, unwrap},
    reactions::{AnswerTarget, answer_payload},
};
use crate::{
    Error, Result,
    model::{
        jid::Jid,
        message::{MediaKind, MessageKey},
    },
    signal::payload_fields,
};
use prost::{
    Message,
    encoding::{DecodeContext, WireType, decode_key, encode_key, encode_varint, skip_field},
};

// DiB.dynamicMethod: expiration, isQuestion, isSpoiler.
#[derive(Message)]
struct Flags {
    #[prost(uint32, tag = "25")]
    expiration: u32,
    #[prost(bool, tag = "63")]
    question: bool,
    #[prost(bool, tag = "73")]
    spoiler: bool,
}
pub(super) fn prompt(raw: &[u8]) -> Option<(Option<&str>, Option<MediaKind>)> {
    let wrapped = root(raw)? == 101;
    let raw = if wrapped { unwrap(raw)? } else { raw };
    inspect(raw, wrapped)
}

fn inspect(raw: &[u8], wrapped: bool) -> Option<(Option<&str>, Option<MediaKind>)> {
    let kind = root(raw)?;
    let body = field(raw, kind)?;
    if kind == 1 && wrapped {
        return Some((Some(std::str::from_utf8(body).ok()?), None));
    }
    if !matches!(kind, 3 | 6 | 8 | 9 | 66) {
        return None;
    }
    let tags = payload_fields(body).ok()?;
    let flags = if tags.contains(&17) {
        let context = field(body, 17)?;
        let fields = payload_fields(context).ok()?;
        // Never let a later zero override concealment or expiry, or
        // recursively carry a second question pair as a prompt.
        if fields.contains(&68)
            || [25, 63, 73]
                .iter()
                .any(|tag| fields.iter().filter(|t| *t == tag).count() > 1)
        {
            return None;
        }
        Flags::decode(context).ok()?
    } else {
        Flags::default()
    };
    if flags.spoiler || flags.expiration != 0 || !(wrapped || flags.question) {
        return None;
    }
    // Same caption and view-once tags as transport/media.rs. Never
    // follow a quoted media URL. Ignore even explicit view-once markers.
    let (caption, media) = match kind {
        6 if !tags.contains(&30) => (Some(1), None),
        3 if !tags.contains(&25) => (Some(3), Some(MediaKind::Image)),
        8 if !tags.contains(&21) => (None, Some(MediaKind::Audio)),
        9 | 66 if !tags.contains(&20) => (Some(7), Some(MediaKind::Video)),
        _ => return None,
    };
    let text = match caption {
        Some(n) if tags.contains(&n) => Some(std::str::from_utf8(field(body, n)?).ok()?),
        _ if media.is_some() => None,
        _ => return None,
    };
    Some((text, media))
}

fn invalid() -> Error {
    Error::invalid("question", "invalid or oversized question content")
}

// Local payload bound shared with the inbox. Write one length-delimited
// field without decoding or rebuilding any unrelated media or style data.
fn nested(tag: u32, bytes: &[u8]) -> Result<Vec<u8>> {
    if bytes.len() > 65536 {
        return Err(invalid());
    }
    let mut result = Vec::new();
    encode_key(tag, WireType::LengthDelimited, &mut result);
    encode_varint(bytes.len() as u64, &mut result);
    result.extend_from_slice(bytes);
    bounded(result)
}
fn bounded(bytes: Vec<u8>) -> Result<Vec<u8>> {
    if bytes.len() > 65536 {
        Err(invalid())
    } else {
        Ok(bytes)
    }
}

// FQp.C9P and FQq.C9P save the current DiW under DXv.1, then
// replace the outer builder with DiW.101 or DiW.106 respectively.
fn wrap(tag: u32, bytes: &[u8]) -> Result<Vec<u8>> {
    nested(tag, &nested(1, bytes)?)
}

/// Wrap a single encoded conversation, extended text, image, audio, video
/// or video note as a private question. Does not upload or transmit.
pub fn question_payload(content: &[u8]) -> Result<Vec<u8>> {
    inspect(content, true).ok_or_else(invalid)?;
    wrap(101, content)
}

// F2d.A05 11c2..1262 and 13ba..13de, Dd6.dynamicMethod. The two
// encoded DiW messages are independent. Number.intValue keeps low bits.
#[derive(Message)]
struct Pair {
    #[prost(int32, optional, tag = "1")]
    server_id: Option<i32>,
    #[prost(bytes = "vec", tag = "2")]
    question: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    response: Vec<u8>,
}

// Dd6.dynamicMethod (2.26.43.72). Rebuild only complete pairs,
// preserving the distinction between absent and explicit zero IDs.
#[cfg(any(
    test,
    all(
        feature = "experimental-signal-crypto",
        feature = "experimental-noise",
        feature = "experimental-transport"
    )
))]
pub(super) fn snapshot_pair(
    raw: &[u8],
    clean: impl Fn(&[u8]) -> Option<Vec<u8>>,
) -> Option<Vec<u8>> {
    let mut tags = payload_fields(raw).ok()?;
    tags.sort_unstable();
    if !matches!(tags.as_slice(), [2, 3] | [1, 2, 3]) {
        return None;
    }
    let mut pair = Pair::decode(raw).ok()?;
    pair.question = clean(&pair.question)?;
    pair.response = clean(&pair.response)?;
    Some(pair.encode_to_vec())
}

// Replace a unique field after the caller checked its type and contents.
// Preserve all unrelated bytes, including an ordinary reply stanza ID.
fn replace(mut bytes: &[u8], tag: u32, value: &[u8]) -> Result<Vec<u8>> {
    let replacement = nested(tag, value)?;
    let mut out = Vec::new();
    let mut written = false;
    while !bytes.is_empty() {
        let start = bytes;
        let (n, w) = decode_key(&mut bytes).map_err(|_| invalid())?;
        skip_field(w, n, &mut bytes, DecodeContext::default()).map_err(|_| invalid())?;
        if n == tag {
            if written || w != WireType::LengthDelimited {
                return Err(invalid());
            }
            out.extend_from_slice(&replacement);
            written = true;
        } else {
            out.extend_from_slice(&start[..start.len() - bytes.len()]);
        }
    }
    if !written {
        out.extend_from_slice(&replacement);
    }
    bounded(out)
}

/// Build a private question reply from a plain encoded carrier and an
/// encoded question. Supply the question's own key for the nested answer.
/// This key is independent of any ordinary reply target on the carrier.
/// The result contains the supplied question bytes, including media data.
/// No network access or automatic recovery of a stored message.
pub fn reply_payload(
    carrier: &[u8],
    question: &[u8],
    target: &MessageKey,
    participant: Option<&Jid>,
    response: &str,
    server_id: Option<i64>,
) -> Result<Vec<u8>> {
    prompt(question).ok_or_else(invalid)?;
    let pair = Pair {
        server_id: server_id.map(|v| v as i32),
        question: question.into(),
        response: answer_payload(AnswerTarget::Question(target, participant), response)?,
    };
    if pair.encoded_len() > 65536 {
        return Err(invalid());
    }
    let tag = root(carrier).ok_or_else(invalid)?;
    let body = field(carrier, tag).ok_or_else(invalid)?;
    // Conversation has no context slot. Promote text to Di6.1.
    let promoted;
    let inner = if tag == 1 {
        std::str::from_utf8(body).map_err(|_| invalid())?;
        promoted = nested(1, body)?;
        promoted.as_slice()
    } else {
        body
    };
    // Use the same media, spoiler, expiry and view-once checks as prompts.
    inspect(carrier, true).ok_or_else(invalid)?;
    let tags = payload_fields(inner)?;
    let context = if tags.contains(&17) {
        field(inner, 17).ok_or_else(invalid)?
    } else {
        &[]
    };
    // DiB.68 is distinct from the ordinary DiB.3 quoted message.
    let ctx = replace(context, 68, &pair.encode_to_vec())?;
    let updated = replace(inner, 17, &ctx)?;
    let message = if tag == 1 {
        let mut msg = nested(6, &updated)?;
        if payload_fields(carrier)?.contains(&35) {
            msg.extend(nested(35, field(carrier, 35).ok_or_else(invalid)?)?);
        }
        msg
    } else {
        replace(carrier, tag, &updated)?
    };
    wrap(106, &message)
}
