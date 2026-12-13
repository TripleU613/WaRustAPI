//! Reaction payloads, traced from comparison APK **2.26.37.71** protobuf-lite
//! descriptors: `LX/BWI.dynamicMethod` (ReactionMessage: key=1 message,
//! text=2 string, groupingKey=3 string, senderTimestampMs=4 int64) and
//! `LX/BZa.dynamicMethod` (MessageKey: remoteJid=1 string, fromMe=2 bool,
//! id=3 string, participant=4 string). The stanza `type` attribute value
//! `reaction` comes from the message-kind table in `LX/0zO.A01` (`2bec`) and
//! was observed on a live incoming reaction (`message type=reaction` with `enc`
//! and `meta` children). The top-level `Message.reactionMessage` field number
//! (46) was confirmed against that live authenticated payload.
//!
//! In direct chats, `fromMe` is relative to the reacting contact: a reaction to
//! their message uses true, to ours false. Groups also require the explicit
//! original participant because a different member may be the author.
//! An empty `text` removes a previous reaction.
use crate::{
    Error, Result,
    model::{
        ids::MessageId,
        jid::Jid,
        message::{Direction, MessageRef},
    },
};
use prost::Message as _;

pub(super) fn key_failure(key: &Key) -> Option<&'static str> {
    // APK 37.71 C7G.A00 requires present/nonempty id and remoteJid, then
    // 1xf.A0k -> 0D7.A02 requires a nullable ChatJid parse to succeed.
    // Our supported JID categories/bounds remain local, not full native parity.
    let Some(id) = key.id.as_deref() else {
        return Some("missing_id");
    };
    if MessageId::new(id).is_err() {
        return Some("invalid_id");
    }
    let Some(remote) = key.remote_jid.as_deref() else {
        return Some("missing_remote_jid");
    };
    let Ok(remote) = Jid::parse(remote) else {
        return Some("invalid_remote_jid");
    };
    if remote.user.is_empty() || matches!(remote.server, crate::model::jid::Server::Other(_)) {
        return Some("unsupported_remote_jid");
    }
    None
}

/// UTF-8 byte upper bound for the APK limit of 30 Unicode code points.
pub const MAX_TEXT_BYTES: usize = 30 * 4;

fn valid_text(text: &str) -> bool {
    text.len() <= MAX_TEXT_BYTES && text.chars().count() <= 30
}

#[derive(prost::Message)]
pub(crate) struct Envelope {
    #[prost(message, optional, tag = "46")]
    pub(crate) reaction: Option<ReactionMessage>,
}
#[derive(prost::Message)]
pub(crate) struct ReactionMessage {
    #[prost(message, optional, tag = "1")]
    pub(crate) key: Option<Key>,
    #[prost(string, optional, tag = "2")]
    pub(crate) text: Option<String>,
    #[prost(string, optional, tag = "3")]
    pub(crate) grouping_key: Option<String>,
    #[prost(int64, optional, tag = "4")]
    pub(crate) sender_timestamp_ms: Option<i64>,
}
#[derive(prost::Message)]
pub(crate) struct Key {
    #[prost(string, optional, tag = "1")]
    pub(crate) remote_jid: Option<String>,
    #[prost(bool, optional, tag = "2")]
    pub(crate) from_me: Option<bool>,
    #[prost(string, optional, tag = "3")]
    pub(crate) id: Option<String>,
    #[prost(string, optional, tag = "4")]
    pub(crate) participant: Option<String>,
}

fn invalid(reason: &'static str) -> Error {
    Error::invalid("reaction", reason)
}

fn resolved_key(
    target: &crate::model::message::MessageKey,
    participant: Option<&Jid>,
) -> Result<Key> {
    use crate::model::ids::ChatId;
    let remote = target.chat.jid();
    if remote.is_ad()
        || remote.user.is_empty()
        || ChatId::from_jid(remote).ok().as_ref() != Some(&target.chat)
    {
        return Err(invalid("invalid interaction target chat"));
    }
    if participant.is_some_and(|j| {
        !j.is_user_like() || j.is_ad() || Jid::parse(&j.to_string()).as_ref().ok() != Some(j)
    }) {
        return Err(invalid("invalid interaction target participant"));
    }
    // EfE.A01 0068..00c6, DWO setters and DiT.dynamicMethod.
    let key = Key {
        remote_jid: Some(remote.to_string()),
        from_me: Some(target.direction == Direction::Outgoing),
        id: Some(target.id.as_str().to_owned()),
        participant: participant.map(ToString::to_string),
    };
    if key_failure(&key).is_some() {
        return Err(invalid("invalid interaction target key"));
    }
    Ok(key)
}

fn invalid_status_builder() -> Error {
    invalid("invalid existing status builder")
}

// Retain bytes outside the setters, including unknown extensions.
// N counts consecutive singular fields starting at tag 1. Use zero
// for the envelope, whose two allowed tags existing_status checks.
// Reject duplicate singular fields instead of choosing a hidden value.
fn retain_status_fields<const N: usize>(
    mut raw: &[u8],
    replaced: &[u32],
    out: &mut Vec<u8>,
) -> Result<()> {
    use prost::encoding::{DecodeContext, decode_key, skip_field};
    let mut seen = [false; N];
    while !raw.is_empty() {
        let start = raw;
        let (tag, wire) = decode_key(&mut raw).map_err(|_| invalid_status_builder())?;
        skip_field(wire, tag, &mut raw, DecodeContext::default())
            .map_err(|_| invalid_status_builder())?;
        if let Some(flag) = seen.get_mut(tag as usize - 1)
            && std::mem::replace(flag, true)
        {
            return Err(invalid_status_builder());
        }
        if !replaced.contains(&tag) {
            out.extend_from_slice(&start[..start.len() - raw.len()]);
        }
    }
    Ok(())
}
// Both status messages admit one optional context alongside the payload.
fn existing_status(existing: &[u8], tag: u32) -> Result<&[u8]> {
    use super::quotes::{field, root};
    if root(existing) != Some(tag)
        || (crate::signal::payload_fields(existing)?.contains(&35) && field(existing, 35).is_none())
    {
        return Err(invalid_status_builder());
    }
    field(existing, tag).ok_or_else(invalid_status_builder)
}
// DiW.98 -> DiE.dynamicMethod. FOp.AET calls EfE.A01 with
// F1A.A00 for each participant and F1A.A01 for each key.
#[derive(prost::Message)]
struct StatusNotice {
    #[prost(message, optional, tag = "1")]
    response: Option<Key>,
    #[prost(message, optional, tag = "2")]
    original: Option<Key>,
    #[prost(int32, tag = "3")]
    kind: i32,
}
#[derive(prost::Message)]
struct StatusNoticeEnvelope {
    #[prost(message, optional, tag = "98")]
    notice: Option<StatusNotice>,
}
/// Encode a fresh Android status notification. Both keys are resolved
/// independently by the caller. This does not select a delivery chat.
pub fn status_notification_payload(
    response: &crate::model::message::MessageKey,
    response_participant: Option<&Jid>,
    original: &crate::model::message::MessageKey,
    original_participant: Option<&Jid>,
    kind: crate::model::status_notification::StatusNotificationKind,
) -> Result<Vec<u8>> {
    use crate::model::{ids::ChatId, status_notification::StatusNotificationKind as Kind};
    // FOp.CR7 resolves both keys relative to the status singleton.
    for target in [response, original] {
        if !matches!(&target.chat,ChatId::Broadcast(b) if b.is_status()) {
            return Err(invalid("status notification requires status keys"));
        }
    }
    // APK 2.26.43.72 FOp.AET 011c..019c and EBf.<clinit>.
    // UNKNOWN is a getter fallback. No writer branch emits it.
    let kind = match kind {
        Kind::AddYours => 1,
        Kind::Reshare => 2,
        Kind::QuestionAnswerReshare => 3,
        Kind::GroupStatusReply => 4,
        Kind::Unknown => return Err(invalid("unsupported status notification type")),
    };
    let envelope = StatusNoticeEnvelope {
        notice: Some(StatusNotice {
            response: Some(resolved_key(response, response_participant)?),
            original: Some(resolved_key(original, original_participant)?),
            kind,
        }),
    };
    if envelope.encoded_len() > 65536 {
        return Err(invalid("status notification exceeds local payload limit"));
    }
    Ok(envelope.encode_to_vec())
}

/// Update a previous notification from the same local builder. Each
/// participant is retained unless a replacement is supplied for its key.
/// Existing fields are claims and do not establish sender identity.
pub fn update_status_notification_payload(
    existing: &[u8],
    response: &crate::model::message::MessageKey,
    response_participant: Option<&Jid>,
    original: &crate::model::message::MessageKey,
    original_participant: Option<&Jid>,
    kind: crate::model::status_notification::StatusNotificationKind,
) -> Result<Vec<u8>> {
    use super::quotes::field;
    use prost::encoding::bytes::encode;
    let old = existing_status(existing, 98)?;
    StatusNoticeEnvelope::decode(existing).map_err(|_| invalid_status_builder())?;
    let fresh = status_notification_payload(
        response,
        response_participant,
        original,
        original_participant,
        kind,
    )?;
    let new = field(&fresh, 98).ok_or_else(invalid_status_builder)?;
    // FOp.AET 0042..011c starts from separate DiT builders. EfE.A01
    // sets field 4 only for a resolved participant on this status path.
    let mut notice = Vec::new();
    for tag in [1, 2] {
        let mut key = field(new, tag).ok_or_else(invalid_status_builder)?.to_vec();
        let setters = crate::signal::payload_fields(&key)?;
        retain_status_fields::<4>(field(old, tag).unwrap_or_default(), &setters, &mut key)?;
        encode(tag, &key, &mut notice);
    }
    // FOp.AET 0142..017c always replaces the category and DiW.98.
    retain_status_fields::<3>(new, &[1, 2], &mut notice)?;
    retain_status_fields::<3>(old, &[1, 2, 3], &mut notice)?;
    let mut result = Vec::new();
    retain_status_fields::<0>(existing, &[98], &mut result)?;
    encode(98, &notice, &mut result);
    if result.len() > 65536 {
        return Err(invalid("status notification exceeds local payload limit"));
    }
    Ok(result)
}

// Android 2.26.43.72 DiW.109, Dee.dynamicMethod and FPo.AET
// 00bc..0162. Preserve present empty text and optional E9N type.
#[derive(prost::Message)]
struct StatusQuote {
    #[prost(int32, optional, tag = "1")]
    kind: Option<i32>,
    #[prost(string, optional, tag = "2")]
    text: Option<String>,
    #[prost(bytes = "vec", optional, tag = "3")]
    thumbnail: Option<Vec<u8>>,
    #[prost(message, optional, tag = "4")]
    original: Option<Key>,
}
#[derive(prost::Message)]
struct StatusQuoteEnvelope {
    #[prost(message, optional, tag = "109")]
    quote: Option<StatusQuote>,
}

/// Encode the quoted message nested inside a reply to a status answer.
/// A fresh status key omits the participant. Set `explicit_type` for
/// QUESTION_ANSWER, or clear it when the source carries no recognized type.
/// This returns the inner message only, without a reply target or transmission.
pub fn quoted_status_payload(
    original: &crate::model::message::MessageKey,
    text: &str,
    thumbnail: Option<&crate::model::message::LocationThumbnail>,
    explicit_type: bool,
) -> Result<Vec<u8>> {
    use crate::model::ids::ChatId;
    // FPo.AET 0014..0024 checks presence, not length. Restrict this
    // local writer to status originals accepted by FPo.CR7.
    if !matches!(&original.chat,ChatId::Broadcast(b) if b.is_status()) || text.len() > 65536 {
        return Err(invalid("invalid quoted status content"));
    }
    let message = StatusQuoteEnvelope {
        quote: Some(StatusQuote {
            kind: explicit_type.then_some(1),
            text: Some(text.into()),
            thumbnail: thumbnail.map(|t| t.as_bytes().to_vec()),
            // FPo.AET passes null. Status type 5 fails 0Dn.A0m,
            // so EfE.A01 never substitutes a participant for a fresh key.
            original: Some(resolved_key(original, None)?),
        }),
    };
    if message.encoded_len() > 65536 {
        return Err(invalid("quoted status exceeds local payload limit"));
    }
    Ok(message.encode_to_vec())
}

/// Update an existing nested status answer as Android FPo.AET does.
/// Text and the three core status key fields are replaced. An absent
/// thumbnail or implicit type leaves the corresponding old value intact.
/// Use only for the same local builder. Existing participant and extension
/// fields are retained and do not establish ownership.
pub fn update_quoted_status_payload(
    existing: &[u8],
    original: &crate::model::message::MessageKey,
    text: &str,
    thumbnail: Option<&crate::model::message::LocationThumbnail>,
    explicit_type: bool,
) -> Result<Vec<u8>> {
    use super::quotes::field;
    use prost::encoding::bytes::encode;

    let old = existing_status(existing, 109)?;
    StatusQuoteEnvelope::decode(existing).map_err(|_| invalid_status_builder())?;
    let old_key = field(old, 4).unwrap_or_default();
    let fresh = quoted_status_payload(original, text, thumbnail, explicit_type)?;
    let new = field(&fresh, 109).ok_or_else(invalid_status_builder)?;
    // DBc.A0y copies the DiT builder. EfE.A01 sets fields 1..3
    // and skips 4 for status. DBe.A0v builds the result.
    let mut key = field(new, 4).ok_or_else(invalid_status_builder)?.to_vec();
    retain_status_fields::<4>(old_key, &[1, 2, 3], &mut key)?;
    // FPo.AET 00bc..0162 always sets text and key, conditionally
    // sets thumbnail and type, then replaces DiW.109.
    let mut answer = Vec::new();
    retain_status_fields::<4>(new, &[4], &mut answer)?;
    let changed = crate::signal::payload_fields(new)?;
    retain_status_fields::<4>(old, &changed, &mut answer)?;
    encode(4, &key, &mut answer);
    let mut result = Vec::new();
    retain_status_fields::<0>(existing, &[109], &mut result)?;
    encode(109, &answer, &mut result);
    if result.len() > 65536 {
        return Err(invalid("quoted status exceeds local payload limit"));
    }
    Ok(result)
}

/// Android 2.26.43.72 writer selection. The caller resolves the chat and
/// optional participant before encoding, as for status sticker interactions.
pub enum AnswerTarget<'a> {
    /// FWq.AEW and Dje.AET, keyed status answer.
    Status(&'a crate::model::message::MessageKey, Option<&'a Jid>),
    /// Djd.AET, ordinary keyed response.
    Question(&'a crate::model::message::MessageKey, Option<&'a Jid>),
    /// Djd.AET with DwZ.A01 set. Parent comes from the newsletter job.
    Newsletter,
}

impl std::fmt::Debug for AnswerTarget<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AnswerTarget([redacted])")
    }
}

// DiW.dynamicMethod and DbH/DbD.dynamicMethod. Both use the same two
// fields, but Djd.AET 003a..0068 deliberately omits the newsletter key.
#[derive(prost::Message)]
struct AnswerEnvelope {
    #[prost(message, optional, tag = "105")]
    status: Option<AnswerBody>,
    #[prost(message, optional, tag = "107")]
    response: Option<AnswerBody>,
}
#[derive(prost::Message)]
struct AnswerBody {
    #[prost(message, optional, tag = "1")]
    key: Option<Key>,
    #[prost(string, tag = "2")]
    text: String,
}

/// Encode private answer bytes offline without fetching a parent or sending.
/// Whitespace counts as text. Empty text and oversized envelopes fail.
pub fn answer_payload(target: AnswerTarget<'_>, text: &str) -> Result<Vec<u8>> {
    // FWq.AEW 0010..001c and Djd.AET 0018..003a test Java length.
    if text.is_empty() || text.len() > 65536 {
        return Err(invalid("invalid question answer length"));
    }
    let key = match target {
        AnswerTarget::Status(t, p) | AnswerTarget::Question(t, p) => Some(resolved_key(t, p)?),
        AnswerTarget::Newsletter => None,
    };
    let body = AnswerBody {
        key,
        text: text.into(),
    };
    let mut env = AnswerEnvelope::default();
    if matches!(target, AnswerTarget::Question(..)) {
        env.response = Some(body);
    } else {
        env.status = Some(body);
    }
    if env.encoded_len() > 65536 {
        return Err(invalid("question answer exceeds journal limit"));
    }
    Ok(env.encode_to_vec())
}

/// Extract private response text from a newsletter job's message bytes.
/// No claim about the parent, author or authenticity. Do not use this to
/// admit ordinary inbox messages, which require a valid embedded key.
pub fn newsletter_answer_text(payload: &[u8]) -> Option<String> {
    // 7Og.A00 00b2..00e6 checks DiW.105 presence and Java text length.
    // Reject repeated/mixed roots locally. Field 35 is message context.
    if !matches!(
        crate::signal::payload_fields(payload).ok()?.as_slice(),
        [105] | [35, 105] | [105, 35]
    ) {
        return None;
    }
    let text = AnswerEnvelope::decode(payload).ok()?.status?.text;
    (!text.is_empty()).then_some(text)
}

/// Encode an Android sticker interaction offline, using an already resolved
/// target chat, direction and optional participant. The participant is a
/// user JID selected by the caller, independent of the target's device.
/// Does not select recipients, transmit, or mutate the original status.
pub fn status_sticker_payload(
    target: &crate::model::message::MessageKey,
    participant: Option<&Jid>,
    sticker_key: &str,
    kind: crate::model::status_notification::StickerInteractionKind,
) -> Result<Vec<u8>> {
    use crate::model::status_notification::StickerInteractionKind;
    // Android 2.26.43.72 FWs.AEW 000c..0020 checks String.length.
    // Bound the input before copying, then check the entire journal payload.
    if sticker_key.is_empty() || sticker_key.len() > 65536 {
        return Err(invalid("invalid status sticker identifier length"));
    }
    // DiW.110 -> DdS.dynamicMethod fields 1..3. Both false and UNKNOWN
    // are written explicitly by DWO.A07 and FWs.AEW 00c6..00fa.
    #[derive(prost::Message)]
    struct Interaction {
        #[prost(message, optional, tag = "1")]
        target: Option<Key>,
        #[prost(string, tag = "2")]
        sticker_key: String,
        #[prost(int32, optional, tag = "3")]
        kind: Option<i32>,
    }
    #[derive(prost::Message)]
    struct Status {
        #[prost(message, optional, tag = "110")]
        interaction: Option<Interaction>,
    }
    let key = resolved_key(target, participant)?;
    let status = Status {
        interaction: Some(Interaction {
            target: Some(key),
            sticker_key: sticker_key.into(),
            kind: Some(match kind {
                StickerInteractionKind::Unknown => 0,
                StickerInteractionKind::Reaction => 1,
            }),
        }),
    };
    if status.encoded_len() > 65536 {
        return Err(invalid("status sticker interaction exceeds journal limit"));
    }
    Ok(status.encode_to_vec())
}

/// Validate a reaction intent for a primary direct chat.
pub fn validate(chat: &Jid, target: &MessageRef, emoji: Option<&str>) -> Result<()> {
    if target.key.chat.jid().to_non_ad() != chat.to_non_ad() {
        return Err(invalid("target message belongs to another chat"));
    }
    if let Some(text) = emoji
        && (text.is_empty() || !valid_text(text))
    {
        return Err(invalid("reaction text must be 1..=30 Unicode code points"));
    }
    Ok(())
}

/// Encode the E2E payload for reacting to `target` in `chat`. `remote` is the
/// identity to place in `key.remoteJid`: the contact's LID when their messages
/// arrive LID-addressed (observed: the official client's reaction key used a
/// `@lid` remoteJid), otherwise the phone-number chat JID.
pub fn payload(
    chat: &Jid,
    remote: &Jid,
    target: &MessageRef,
    emoji: Option<&str>,
    sender_timestamp_ms: i64,
) -> Result<Vec<u8>> {
    validate(chat, target, emoji)?;
    let envelope = Envelope {
        reaction: Some(ReactionMessage {
            key: Some(Key {
                remote_jid: Some(remote.to_non_ad().to_string()),
                from_me: Some(target.key.direction == Direction::Outgoing),
                id: Some(target.key.id.as_str().to_owned()),
                participant: None,
            }),
            text: Some(emoji.unwrap_or("").to_owned()),
            grouping_key: None,
            sender_timestamp_ms: Some(sender_timestamp_ms),
        }),
    };
    Ok(envelope.encode_to_vec())
}

/// Encode a reaction to a message in a **group or status**, where the key must
/// name the original sender.
///
/// A direct reaction's key identifies the message by chat and id alone, because
/// there is only one other party. In a group the same id is ambiguous without
/// `participant`, which is exactly the field the receive path reads to attribute
/// a reaction — and the one the direct builder deliberately leaves unset.
///
/// `from_me` is the *reacting* side's view of the target: true when we are
/// reacting to our own message.
pub fn group_payload(
    chat: &Jid,
    participant: &Jid,
    target_id: &str,
    from_me: bool,
    emoji: Option<&str>,
    sender_timestamp_ms: i64,
) -> Result<Vec<u8>> {
    if !matches!(
        chat.server,
        crate::model::jid::Server::Group | crate::model::jid::Server::Broadcast
    ) {
        return Err(invalid("a group reaction targets a group or broadcast"));
    }
    if target_id.is_empty() || target_id.len() > 128 {
        return Err(invalid("invalid target message id"));
    }
    if let Some(text) = emoji
        && (text.is_empty() || !valid_text(text))
    {
        return Err(invalid("reaction text must be 1..=30 Unicode code points"));
    }
    Ok(Envelope {
        reaction: Some(ReactionMessage {
            key: Some(Key {
                remote_jid: Some(chat.to_non_ad().to_string()),
                from_me: Some(from_me),
                id: Some(target_id.to_owned()),
                participant: Some(participant.to_non_ad().to_string()),
            }),
            text: Some(emoji.unwrap_or("").to_owned()),
            grouping_key: None,
            sender_timestamp_ms: Some(sender_timestamp_ms),
        }),
    }
    .encode_to_vec())
}

/// A decoded incoming reaction, before mapping into the event model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Incoming {
    /// Wire id of the reacted-to message.
    pub target_id: MessageId,
    /// Whether the reacted-to message was sent by the reacting party.
    pub target_from_sender: bool,
    /// Reaction text; `None` removes a reaction.
    pub emoji: Option<String>,
}

/// Diagnostic: every field number present in a reaction payload, at the
/// `Message`, `ReactionMessage` and `MessageKey` levels, plus the participant's
/// server and whether it carries a device suffix. No identities or text.
pub fn shape(payload: &[u8]) -> Option<String> {
    /// A field number and, for length-delimited fields, its body.
    type Field<'a> = (u32, Option<&'a [u8]>);
    fn fields(bytes: &[u8]) -> Option<Vec<Field<'_>>> {
        let mut out = Vec::new();
        let mut buf = bytes;
        while !buf.is_empty() {
            let tag = prost::encoding::decode_varint(&mut buf).ok()?;
            let number = (tag >> 3) as u32;
            match tag & 7 {
                0 => {
                    prost::encoding::decode_varint(&mut buf).ok()?;
                    out.push((number, None));
                }
                1 => {
                    buf = buf.get(8..)?;
                    out.push((number, None));
                }
                2 => {
                    let len = prost::encoding::decode_varint(&mut buf).ok()? as usize;
                    let (body, rest) = (buf.get(..len)?, buf.get(len..)?);
                    out.push((number, Some(body)));
                    buf = rest;
                }
                5 => {
                    buf = buf.get(4..)?;
                    out.push((number, None));
                }
                _ => return None,
            }
        }
        Some(out)
    }
    let top = fields(payload)?;
    let reaction = top.iter().find(|(n, _)| *n == 46)?.1?;
    let inner = fields(reaction)?;
    let key = inner.iter().find(|(n, _)| *n == 1).and_then(|(_, b)| *b);
    let key_fields = key.and_then(fields).unwrap_or_default();
    let participant = key_fields
        .iter()
        .find(|(n, _)| *n == 4)
        .and_then(|(_, b)| std::str::from_utf8((*b)?).ok())
        .map(|p| {
            let server = p.rsplit_once('@').map_or("", |(_, s)| s);
            format!("{server}{}", if p.contains(':') { "+device" } else { "" })
        });
    let nums = |v: &[Field<'_>]| v.iter().map(|(n, _)| *n).collect::<Vec<_>>();
    Some(format!(
        "message={:?} reaction={:?} key={:?} participant={:?} key_validation={}",
        nums(&top),
        nums(&inner),
        nums(&key_fields),
        participant,
        Envelope::decode(payload)
            .ok()
            .and_then(|envelope| envelope.reaction)
            .map_or("malformed_reaction", |reaction| reaction
                .key
                .as_ref()
                .map_or("missing_key", |key| key_failure(key)
                    .unwrap_or("valid")))
    ))
}

/// Diagnostic: the key's `remoteJid` string and whether `participant` is set.
pub fn key_fields(payload: &[u8]) -> Option<(Option<String>, bool)> {
    let key = Envelope::decode(payload).ok()?.reaction?.key?;
    Some((key.remote_jid, key.participant.is_some()))
}

/// Resolve a group reaction's explicit original author. APK 37.71
/// Bal.A00 reads BZa.participant_ (003a..0046); fromMe alone cannot identify
/// a third member. Ordinary group BoQ.A00 only consults 08Z.BO0 on the
/// fromMe-false branch (00dc..00e8). 08i.BO0 compares own PN/LID exactly;
/// This entry point assumes an ordinary remote envelope. Receive projections
/// use [`group_target_for_sender`] with their authenticated sender instead.
pub fn group_target(
    chat: &Jid,
    payload: &[u8],
    own: &[Jid],
) -> Result<crate::model::message::MessageKey> {
    group_target_context(chat, payload, own, None)
}

/// Resolve a group reaction using its already authenticated envelope sender.
/// APK 37.71 CgC.A01/CnN.A04 derive the envelope own flag from the selected
/// participant's UserJid; no payload flag or caller-provided boolean proves it.
/// This function parses references only and does not authenticate a sender.
pub fn group_target_for_sender(
    chat: &Jid,
    sender: &Jid,
    payload: &[u8],
    own: &[Jid],
) -> Result<crate::model::message::MessageKey> {
    group_target_context(chat, payload, own, Some(sender))
}

fn group_target_context(
    chat: &Jid,
    payload: &[u8],
    own: &[Jid],
    sender: Option<&Jid>,
) -> Result<crate::model::message::MessageKey> {
    if !chat.is_group() {
        return Err(invalid("not_group_chat"));
    }
    let reaction = Envelope::decode(payload)
        .map_err(|_| invalid("malformed_reaction"))?
        .reaction
        .ok_or_else(|| invalid("missing_reaction"))?;
    let key = reaction.key.ok_or_else(|| invalid("missing_key"))?;
    group_key_context(chat, key, own, sender)
}

// APK 37.71 D9L.A01 0682..06b6 also maps BV3.key through BoQ.A00.
// Keep its authenticated sender context without serializing a fake reaction.
pub(crate) fn group_key_for_sender(
    chat: &Jid,
    sender: &Jid,
    key: Key,
    own: &[Jid],
) -> Result<crate::model::message::MessageKey> {
    group_key_context(chat, key, own, Some(sender))
}

fn group_key_context(
    chat: &Jid,
    key: Key,
    own: &[Jid],
    sender: Option<&Jid>,
) -> Result<crate::model::message::MessageKey> {
    use crate::model::{
        ids::{ChatId, DeviceAddress},
        jid::Server,
        message::MessageKey,
    };
    if chat.server != Server::Group {
        return Err(invalid("not_group_chat"));
    }
    if let Some(reason) = key_failure(&key) {
        return Err(invalid(reason));
    }
    let remote = Jid::parse(key.remote_jid.as_deref().unwrap())?;
    // BoQ.A00 00fe..0106 selects the authenticated envelope chat for
    // ordinary targets; a different ordinary remoteJid does not retarget it.
    // Native status and other unported ChatJid subtypes stay separate.
    if remote.is_ad() || !matches!(remote.server, Server::User | Server::Lid | Server::Group) {
        return Err(invalid("unsupported_group_remote_jid"));
    }
    let from_me = key.from_me.unwrap_or(false);
    let valid_own = |o: &Jid| {
        o.agent == 0 && !o.user.is_empty() && matches!(o.server, Server::User | Server::Lid)
    };
    if (sender.is_some() || !from_me) && !own.iter().any(valid_own) {
        return Err(invalid("own_identity_missing"));
    }
    let own_sender = if let Some(sender) = sender {
        if !valid_own(sender) {
            return Err(invalid("unsupported_group_sender"));
        }
        own.iter()
            .filter(|o| valid_own(o))
            .any(|o| o.to_non_ad() == sender.to_non_ad())
    } else {
        false
    };
    // BoQ.A00 0076..007e/00f6..00fe preserves payload fromMe for an own
    // envelope. On a remote true/null-author branch 00d6 jumps to 00b6 and
    // selects CoT.A06; Cna.A01 0040..0050 derives it from the selected sender.
    let fallback = if !own_sender && from_me {
        sender.map(Jid::to_non_ad)
    } else {
        None
    };
    let participant = match key.participant.as_deref() {
        None | Some("") if sender.is_some() && own_sender && from_me => None,
        None | Some("") if fallback.is_some() => fallback,
        None => return Err(invalid("missing_participant")),
        Some(p) => Some(Jid::parse(p).map_err(|_| invalid("invalid_participant"))?),
    };
    if let Some(participant) = &participant {
        if participant.user.is_empty() {
            return Err(invalid("invalid_participant"));
        }
        if !matches!(participant.server, Server::User | Server::Lid) {
            return Err(invalid("unsupported_participant"));
        }
        if participant.agent != 0 {
            return Err(invalid("unsupported_participant_agent"));
        }
        if participant.is_ad() {
            return Err(invalid("unsupported_participant_device"));
        }
    }
    // 0D8.A01 requires a UserJid, not a DeviceJid. Do not normalize a device
    // key into native own-user equality (Jid.equals also compares getType).
    let ours = if own_sender {
        from_me
    } else {
        !from_me
            && own
                .iter()
                .filter(|o| valid_own(o))
                .any(|o| Some(o.to_non_ad()) == participant.as_ref().map(Jid::to_non_ad))
    };
    Ok(MessageKey {
        chat: ChatId::from_jid(chat)?,
        sender: if ours {
            None
        } else {
            Some(DeviceAddress::from_jid(&participant.unwrap().to_non_ad())?)
        },
        direction: if ours {
            Direction::Outgoing
        } else {
            Direction::Incoming
        },
        id: MessageId::new(key.id.unwrap())?,
    })
}

/// Decode a reaction payload whose top-level fields are already known to be
/// `46` (plus optional metadata `35`). Returns `None` for malformed content.
pub fn decode(payload: &[u8]) -> Option<Incoming> {
    let envelope = Envelope::decode(payload).ok()?;
    let reaction = envelope.reaction?;
    let key = reaction.key?;
    if key_failure(&key).is_some() {
        return None;
    }
    let target_id = MessageId::new(key.id?).ok()?;
    let text = reaction.text.unwrap_or_default();
    if !valid_text(&text) {
        return None;
    }
    Some(Incoming {
        target_id,
        target_from_sender: key.from_me.unwrap_or(false),
        emoji: (!text.is_empty()).then_some(text),
    })
}

#[cfg(test)]
mod group_tests {
    use super::*;
    #[test]
    fn authenticated_group_sender_selects_own_envelope_and_nullable_author_paths() {
        let chat = Jid::parse("120363000000000001@g.us").unwrap();
        let own = [
            Jid::parse("15555550199@s.whatsapp.net").unwrap(),
            Jid::parse("222222222222222@lid").unwrap(),
        ];
        let other = Jid::parse("15555550101:3@lid").unwrap();
        for actor in [
            "15555550199@s.whatsapp.net",
            "15555550199:3@s.whatsapp.net",
            "222222222222222@lid",
            "222222222222222:3@lid",
        ] {
            let actor = Jid::parse(actor).unwrap();
            for p in [
                own[0].to_string(),
                own[1].to_string(),
                other.to_non_ad().to_string(),
            ] {
                for flag in [None, Some(false), Some(true)] {
                    let target = group_target_for_sender(
                        &chat,
                        &actor,
                        &fixture(&chat.to_string(), Some(&p), flag),
                        &own,
                    )
                    .unwrap();
                    assert_eq!(
                        target.direction,
                        if flag == Some(true) {
                            Direction::Outgoing
                        } else {
                            Direction::Incoming
                        }
                    );
                    assert_eq!(
                        target.sender.map(|s| s.to_jid()),
                        if flag == Some(true) {
                            None
                        } else {
                            Some(Jid::parse(&p).unwrap())
                        }
                    );
                }
            }
            for p in [None, Some("")] {
                let target = group_target_for_sender(
                    &chat,
                    &actor,
                    &fixture(&chat.to_string(), p, Some(true)),
                    &own,
                )
                .unwrap();
                assert_eq!(target.direction, Direction::Outgoing);
                assert!(target.sender.is_none());
            }
        }
        for source in [
            other.clone(),
            Jid::parse("15555550199:3@lid").unwrap(),
            Jid::parse("222222222222222:3@s.whatsapp.net").unwrap(),
        ] {
            for p in [None, Some("")] {
                let target = group_target_for_sender(
                    &chat,
                    &source,
                    &fixture(&chat.to_string(), p, Some(true)),
                    &own,
                )
                .unwrap();
                assert_eq!(target.direction, Direction::Incoming);
                assert_eq!(target.sender.unwrap().to_jid(), source.to_non_ad());
            }
        }
        assert!(
            matches!(group_target_for_sender(&chat,&other,&fixture(&chat.to_string(),None,Some(false)),&own),Err(Error::InvalidInput{reason,..}) if reason=="missing_participant")
        );
        assert!(
            matches!(group_target_for_sender(&chat,&other,&fixture(&chat.to_string(),Some(&own[0].to_string()),Some(true)),&[]),Err(Error::InvalidInput{reason,..}) if reason=="own_identity_missing")
        );
        for actor in ["status@broadcast", "15555550101.1:3@lid"] {
            assert!(
                matches!(group_target_for_sender(&chat,&Jid::parse(actor).unwrap(),&fixture(&chat.to_string(),Some(&own[0].to_string()),None),&own),Err(Error::InvalidInput{reason,..}) if reason=="unsupported_group_sender")
            );
        }
    }

    fn fixture(remote: &str, participant: Option<&str>, from_me: Option<bool>) -> Vec<u8> {
        let mut key = vec![0x0a, remote.len() as u8];
        key.extend_from_slice(remote.as_bytes());
        if let Some(v) = from_me {
            key.extend_from_slice(&[0x10, u8::from(v)]);
        }
        key.extend_from_slice(b"\x1a\x06TARGET");
        if let Some(p) = participant {
            key.extend_from_slice(&[0x22, p.len() as u8]);
            key.extend_from_slice(p.as_bytes());
        }
        let mut reaction = vec![0x0a, key.len() as u8];
        reaction.extend(key);
        reaction.extend_from_slice(b"\x12\x00");
        let mut message = vec![0xf2, 0x02, reaction.len() as u8];
        message.extend(reaction);
        message
    }

    #[test]
    fn group_target_reads_literal_participant_fields_and_refuses_unknown_scope() {
        // Independent descriptor-grounded bytes: BZa 1/2/3/4 inside BWI.key=1,
        // Message.reactionMessage=46. This does not call our payload builder.
        let chat = Jid::parse("120363000000000001@g.us").unwrap();
        let own = [
            Jid::parse("15555550199@s.whatsapp.net").unwrap(),
            Jid::parse("222222222222222@lid").unwrap(),
        ];
        let author = Jid::parse("15555550101@lid").unwrap();
        assert!(
            matches!(group_target(&author, b"", &own), Err(Error::InvalidInput { reason, .. }) if reason == "not_group_chat")
        );
        for flag in [None, Some(false), Some(true)] {
            let bytes = fixture(&chat.to_string(), Some(&author.to_string()), flag);
            let key = group_target(&chat, &bytes, &own).unwrap();
            assert_eq!(key.direction, Direction::Incoming);
            assert_eq!(key.sender.unwrap().to_jid(), author);
            assert_eq!(key.id.as_str(), "TARGET");
            assert!(decode(&bytes).unwrap().emoji.is_none());
        }
        // Native Jid.equals compares server/type after user: equal numeric
        // PN/LID users do not make another namespace one of our own identities.
        for author in ["15555550199@lid", "222222222222222@s.whatsapp.net"] {
            let key = group_target(
                &chat,
                &fixture(&chat.to_string(), Some(author), Some(false)),
                &own,
            )
            .unwrap();
            assert_eq!(key.direction, Direction::Incoming);
            assert_eq!(key.sender.unwrap().to_jid(), Jid::parse(author).unwrap());
        }
        for author in &own {
            let key = group_target(
                &chat,
                &fixture(&chat.to_string(), Some(&author.to_string()), Some(false)),
                &own,
            )
            .unwrap();
            assert_eq!(key.direction, Direction::Outgoing);
            assert!(key.sender.is_none());
        }
        for author in &own {
            let bytes = fixture(&chat.to_string(), Some(&author.to_string()), Some(true));
            // BoQ group branch fromMe=true selects the explicit author and
            // clears the native key boolean without calling BO0, even when
            // that contradictory author happens to name our own identity.
            let key = group_target(&chat, &bytes, &own).unwrap();
            assert_eq!(key.direction, Direction::Incoming);
            assert_eq!(key.sender.unwrap().to_jid(), *author);
            assert!(group_target(&chat, &bytes, &[]).is_ok());
        }
        for author in ["15555550101:3@s.whatsapp.net", "15555550101:3@lid"] {
            assert!(
                matches!(group_target(&chat,&fixture(&chat.to_string(),Some(author),None),&own),Err(Error::InvalidInput{reason,..}) if reason=="unsupported_participant_device")
            );
        }
        for (p, reason) in [
            (None, "missing_participant"),
            (Some(""), "invalid_participant"),
            (Some("not-a-jid"), "invalid_participant"),
            (Some("s.whatsapp.net"), "invalid_participant"),
            (Some("status@broadcast"), "unsupported_participant"),
            (Some("123@g.us"), "unsupported_participant"),
        ] {
            assert!(
                matches!(group_target(&chat,&fixture(&chat.to_string(),p,Some(false)),&own),Err(Error::InvalidInput {reason:r,..}) if r==reason)
            );
        }
        let agent = Jid::new_ad("15555550101", 2, 3, crate::model::jid::Server::User).unwrap();
        assert!(
            matches!(group_target(&chat,&fixture(&chat.to_string(),Some(&agent.to_string()),None),&own),Err(Error::InvalidInput {reason,..}) if reason=="unsupported_participant_agent")
        );
        for remote in [
            "120363000000000002@g.us",
            "15555550102@s.whatsapp.net",
            "123456789@lid",
        ] {
            let key = group_target(
                &chat,
                &fixture(remote, Some(&author.to_string()), None),
                &own,
            )
            .unwrap();
            assert_eq!(key.chat.jid(), &chat);
            assert_eq!(key.sender.unwrap().to_jid(), author);
        }
        assert!(
            matches!(group_target(&chat,&fixture("status@broadcast",Some(&author.to_string()),None),&own),Err(Error::InvalidInput{reason,..}) if reason=="unsupported_group_remote_jid")
        );
        assert!(
            matches!(group_target(&chat,&fixture(&chat.to_string(),Some(&author.to_string()),None),&[]),Err(Error::InvalidInput {reason,..}) if reason=="own_identity_missing")
        );
    }

    /// The participant is what makes a group reaction attributable: the same
    /// message id in a group means nothing without knowing whose message it was,
    /// and the direct builder deliberately leaves that field unset.
    #[test]
    fn a_group_reaction_names_the_original_sender() {
        let chat = Jid::parse("120363000000000001@g.us").unwrap();
        let participant = Jid::parse("222222222222222@lid").unwrap();
        let bytes =
            group_payload(&chat, &participant, "TARGET1", false, Some("\u{1f44d}"), 42).unwrap();
        let (remote, has_participant) = key_fields(&bytes).unwrap();
        assert_eq!(remote.as_deref(), Some("120363000000000001@g.us"));
        assert!(has_participant, "a group reaction must carry participant");
        let decoded = decode(&bytes).unwrap();
        assert_eq!(decoded.target_id.as_str(), "TARGET1");
        assert_eq!(decoded.emoji.as_deref(), Some("\u{1f44d}"));
        assert!(!decoded.target_from_sender);

        // Removing a reaction is an empty text, which decodes to no emoji.
        let cleared = group_payload(&chat, &participant, "TARGET1", false, None, 42).unwrap();
        assert!(decode(&cleared).unwrap().emoji.is_none());
    }

    /// A direct chat is not a group: the key shape differs and using the group
    /// builder there would put a participant where none belongs.
    #[test]
    fn group_payload_refuses_a_direct_chat_and_bad_input() {
        let direct = Jid::parse("15551234567@s.whatsapp.net").unwrap();
        let participant = Jid::parse("222222222222222@lid").unwrap();
        assert!(group_payload(&direct, &participant, "T", false, None, 1).is_err());
        let chat = Jid::parse("120363000000000001@g.us").unwrap();
        assert!(group_payload(&chat, &participant, "", false, None, 1).is_err());
        assert!(group_payload(&chat, &participant, "T", false, Some(""), 1).is_err());
        assert!(
            group_payload(&chat, &participant, "T", false, Some("a\u{7}b"), 1).is_ok(),
            "CB2.A00 counts code points without a control-character filter"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        ids::{ChatId, DeviceAddress},
        message::MessageKey,
    };
    #[test]
    fn status_builder_keeps_unset_fields_and_extensions() {
        use super::super::quotes::field;
        use prost::encoding::bytes::encode;
        let mut key = target(Direction::Incoming).key;
        key.chat = ChatId::from_jid(&Jid::parse("status@broadcast").unwrap()).unwrap();
        // DiT with old ID, outgoing direction, participant and unknown field 5.
        let old_key = b"\x10\x01\x1a\x03OLD\x22\x053@lid\x28\x07".to_vec();
        // Dee with type, text, thumbnail and an unrelated field 6.
        let mut old = b"\x08\x63\x12\x03old\x1a\x03\xff\xd8\xff\x30\x09".to_vec();
        encode(4, &old_key, &mut old);
        let mut existing = b"\x9a\x02\x02\x08\x01".to_vec(); // DiW.35
        encode(109, &old, &mut existing);
        let updated = update_quoted_status_payload(&existing, &key, "", None, false).unwrap();
        assert_eq!(field(&updated, 35).unwrap(), b"\x08\x01");
        let inner = field(&updated, 109).unwrap();
        assert!(inner.windows(2).any(|w| w == b"\x30\x09"));
        assert!(field(inner, 4).unwrap().ends_with(b"\x28\x07"));
        let quote = StatusQuoteEnvelope::decode(updated.as_slice())
            .unwrap()
            .quote
            .unwrap();
        assert_eq!(quote.text.as_deref(), Some(""));
        assert_eq!(quote.kind, Some(99));
        assert_eq!(quote.thumbnail.as_deref(), Some(&b"\xff\xd8\xff"[..]));
        let original = quote.original.unwrap();
        assert_eq!(original.id.as_deref(), Some(key.id.as_str()));
        assert_eq!(original.remote_jid.as_deref(), Some("status@broadcast"));
        assert_eq!(original.from_me, Some(false));
        assert_eq!(original.participant.as_deref(), Some("3@lid"));
        assert_eq!(
            update_quoted_status_payload(&updated, &key, "", None, false).unwrap(),
            updated
        );
        let new_thumb = crate::model::message::LocationThumbnail::try_from(
            bytes::Bytes::from_static(b"\xff\xd8\xffnew"),
        )
        .unwrap();
        let replaced =
            update_quoted_status_payload(&updated, &key, "new", Some(&new_thumb), true).unwrap();
        let quote = StatusQuoteEnvelope::decode(replaced.as_slice())
            .unwrap()
            .quote
            .unwrap();
        assert_eq!(quote.thumbnail.as_deref(), Some(new_thumb.as_bytes()));
        assert_eq!(quote.text.as_deref(), Some("new"));
        assert_eq!(quote.kind, Some(1));
    }

    #[test]
    fn status_builder_rejects_ambiguous_or_oversized_quotes() {
        let mut key = target(Direction::Outgoing).key;
        key.chat = ChatId::from_jid(&Jid::parse("status@broadcast").unwrap()).unwrap();
        let update =
            |old: &[u8], text: &str| update_quoted_status_payload(old, &key, text, None, false);
        let empty = b"\xea\x06\x00";
        assert_eq!(
            update(empty, "ok").unwrap(),
            quoted_status_payload(&key, "ok", None, false).unwrap()
        );
        for bad in [
            &b""[..],
            b"\xea\x06\x00\xea\x06\x00",
            b"\x0a\x00\xea\x06\x00",
            b"\xea\x06\x04\x12\x00\x12\x00",
            b"\xea\x06\x06\x22\x04\x10\x00\x10\x01",
            b"\xea\x06\x02\x20\x00",
            b"\x98\x02\x01\xea\x06\x00",
        ] {
            assert!(update(bad, "").is_err());
        }
        let mut old = Vec::new();
        prost::encoding::bytes::encode(35, &vec![0u8; 65000], &mut old);
        old.extend_from_slice(empty);
        assert!(update(&old, &"x".repeat(600)).is_err());
    }

    fn target(direction: Direction) -> MessageRef {
        let peer = Jid::parse("15555550101@s.whatsapp.net").unwrap();
        MessageRef {
            key: MessageKey {
                chat: ChatId::from_jid(&peer).unwrap(),
                sender: (direction == Direction::Incoming)
                    .then(|| DeviceAddress::from_jid(&peer).unwrap()),
                direction,
                id: MessageId::new("ABCDEF0123456789ABCDEF0123456789").unwrap(),
            },
        }
    }
    #[test]
    fn text_matches_apk_thirty_code_points_across_decode_and_send_builders() {
        let peer = Jid::parse("15555550101@s.whatsapp.net").unwrap();
        let group = Jid::parse("120363000000000001@g.us").unwrap();
        for (text, allowed) in [
            ("a".repeat(30), true),
            ("a".repeat(31), false),
            ("💡".repeat(30), true),
            ("💡".repeat(31), false),
            ("👩‍💻".repeat(10), true),
            ("👩‍💻".repeat(11), false),
            ("a\u{301}".repeat(15), true),
            ("a\u{301}".repeat(16), false),
            ("\0\n".to_owned(), true),
            ("".to_owned(), true),
        ] {
            let bytes = Envelope {
                reaction: Some(ReactionMessage {
                    key: Some(Key {
                        remote_jid: Some(peer.to_string()),
                        from_me: Some(false),
                        id: Some("TARGET".into()),
                        participant: None,
                    }),
                    text: Some(text.clone()),
                    grouping_key: None,
                    sender_timestamp_ms: Some(1),
                }),
            }
            .encode_to_vec();
            assert_eq!(decode(&bytes).is_some(), allowed, "receive: {text:?}");
            if allowed {
                assert_eq!(
                    decode(&bytes).unwrap().emoji,
                    (!text.is_empty()).then_some(text.clone())
                );
            }
            let mut status = Envelope::decode(bytes.as_slice()).unwrap();
            status
                .reaction
                .as_mut()
                .unwrap()
                .key
                .as_mut()
                .unwrap()
                .remote_jid = Some("status@broadcast".into());
            assert_eq!(
                super::super::status_receipts::like_from_payload(
                    &status.encode_to_vec(),
                    &crate::binary::Node::new("message").attr("from", peer.clone())
                )
                .is_some(),
                allowed,
                "status: {text:?}"
            );
            let emoji = (!text.is_empty()).then_some(text.as_str());
            assert_eq!(
                validate(&peer, &target(Direction::Incoming), emoji).is_ok(),
                allowed,
                "validate: {text:?}"
            );
            assert_eq!(
                payload(&peer, &peer, &target(Direction::Incoming), emoji, 1).is_ok(),
                allowed,
                "direct: {text:?}"
            );
            assert_eq!(
                group_payload(&group, &peer, "TARGET", false, emoji, 1).is_ok(),
                allowed,
                "group: {text:?}"
            );
        }
        assert!(validate(&peer, &target(Direction::Incoming), Some("")).is_err());
    }

    #[test]
    fn payload_roundtrips_with_apk_field_numbers_and_sender_relative_from_me() {
        let peer = Jid::parse("15555550101@s.whatsapp.net").unwrap();
        let bytes = payload(
            &peer,
            &peer,
            &target(Direction::Incoming),
            Some("👍"),
            1_700_000_000_000,
        )
        .unwrap();
        // Field 46, wire type 2: key (46 << 3) | 2 = 370 = varint F2 02.
        assert_eq!(&bytes[..2], &[0xF2, 0x02]);
        let envelope = Envelope::decode(bytes.as_slice()).unwrap();
        let reaction = envelope.reaction.unwrap();
        let key = reaction.key.as_ref().unwrap();
        assert_eq!(
            key.remote_jid.as_deref(),
            Some("15555550101@s.whatsapp.net")
        );
        assert_eq!(key.from_me, Some(false), "reacting to their message");
        assert_eq!(key.id.as_deref(), Some("ABCDEF0123456789ABCDEF0123456789"));
        assert_eq!(reaction.text.as_deref(), Some("👍"));
        assert_eq!(reaction.sender_timestamp_ms, Some(1_700_000_000_000));
        let lid = Jid::parse("123456789012345@lid").unwrap();
        let ours = payload(&peer, &lid, &target(Direction::Outgoing), None, 1).unwrap();
        assert_eq!(
            Envelope::decode(ours.as_slice())
                .unwrap()
                .reaction
                .unwrap()
                .key
                .unwrap()
                .remote_jid
                .as_deref(),
            Some("123456789012345@lid")
        );
        let reaction = Envelope::decode(ours.as_slice()).unwrap().reaction.unwrap();
        assert_eq!(
            reaction.key.unwrap().from_me,
            Some(true),
            "reacting to our own message"
        );
        assert_eq!(
            reaction.text.as_deref(),
            Some(""),
            "removal is an empty text"
        );
        // Decoding mirrors the sender-relative flag.
        let decoded = decode(&bytes).unwrap();
        assert_eq!(decoded.emoji.as_deref(), Some("👍"));
        assert!(!decoded.target_from_sender);
        let removed = decode(&ours).unwrap();
        assert_eq!(removed.emoji, None);
        assert!(removed.target_from_sender);
        assert!(decode(&[0x08, 0x01]).is_none());
    }
    #[test]
    fn validation_rejects_other_chats_and_bad_text() {
        let peer = Jid::parse("15555550101@s.whatsapp.net").unwrap();
        let other = Jid::parse("15555550102@s.whatsapp.net").unwrap();
        assert!(validate(&other, &target(Direction::Incoming), Some("x")).is_err());
        assert!(validate(&peer, &target(Direction::Incoming), Some("")).is_err());
        assert!(validate(&peer, &target(Direction::Incoming), Some(&"x".repeat(31))).is_err());
        assert!(validate(&peer, &target(Direction::Incoming), Some("a\nb")).is_ok());
        assert!(validate(&peer, &target(Direction::Incoming), Some("❤️")).is_ok());
        assert!(validate(&peer, &target(Direction::Incoming), None).is_ok());
    }
}

#[cfg(test)]
mod key_validation_tests {
    use super::*;
    fn literal(remote: Option<&str>, id: Option<&str>) -> Vec<u8> {
        // Independent field layout from BWI/BZa.dynamicMethod in APK 37.71.
        let mut key = Vec::new();
        for (tag, value) in [(0x0a, remote), (0x1a, id)] {
            if let Some(value) = value {
                key.push(tag);
                prost::encoding::encode_varint(value.len() as u64, &mut key);
                key.extend_from_slice(value.as_bytes());
            }
        }
        let mut reaction = vec![0x0a];
        prost::encoding::encode_varint(key.len() as u64, &mut reaction);
        reaction.extend(key);
        let mut payload = vec![0xf2, 0x02];
        prost::encoding::encode_varint(reaction.len() as u64, &mut payload);
        payload.extend(reaction);
        payload
    }
    #[test]
    fn apk_reaction_key_requires_id_and_supported_parseable_remote_without_echoing_it() {
        for (remote, id, failure) in [
            (None, Some("TARGET"), "missing_remote_jid"),
            (Some(""), Some("TARGET"), "invalid_remote_jid"),
            (
                Some("private invalid address"),
                Some("TARGET"),
                "invalid_remote_jid",
            ),
            (
                Some("private@unknown.example"),
                Some("TARGET"),
                "unsupported_remote_jid",
            ),
            (
                Some("s.whatsapp.net"),
                Some("TARGET"),
                "unsupported_remote_jid",
            ),
            (Some("12345@lid"), None, "missing_id"),
            (Some("12345@lid"), Some(""), "invalid_id"),
        ] {
            let payload = literal(remote, id);
            assert!(decode(&payload).is_none());
            let diagnostic = shape(&payload).unwrap();
            assert!(diagnostic.ends_with(&format!("key_validation={failure}")));
            assert!(!diagnostic.contains("private"));
            assert!(!diagnostic.contains("TARGET"));
        }
        for remote in [
            "12345@lid",
            "15555550101@s.whatsapp.net",
            "12345:3@lid",
            "120363000000000001@g.us",
            "status@broadcast",
        ] {
            let payload = literal(Some(remote), Some("TARGET"));
            let decoded = decode(&payload).unwrap();
            assert_eq!(decoded.target_id.as_str(), "TARGET");
            assert!(!decoded.target_from_sender); // APK boolean getter defaults false.
            assert_eq!(decoded.emoji, None); // A missing/empty text is removal.
            assert!(shape(&payload).unwrap().ends_with("key_validation=valid"));
        }
    }
}
