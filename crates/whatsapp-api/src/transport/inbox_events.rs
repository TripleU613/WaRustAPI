//! Projection into the normal durable event journal, never a second ratchet.
//! Ordinary supported media projects an account-bound sealed selector. Unsupported
//! payloads keep opaque placeholders; no raw media/view-once keys enter the journal.
use crate::{
    Result,
    binary::Node,
    model::{
        ids::{ChatId, DeviceAddress, MessageId},
        message::{
            Direction, Ephemerality, Message, MessageContent, MessageKey, UnsupportedMessage,
        },
        time::Timestamp,
    },
    store::{Table, WriteTx},
    sync::SyncEvent,
};
use sha2::{Digest, Sha256};
#[cfg(feature = "experimental-registration-https")]
mod album;
mod annotation;
mod buttons;
mod calendar;
mod call_log;
mod channel;
mod collections;
mod contact_cards;
mod context;
mod forwarding;
mod interactive;
mod location;
mod location_request;
mod media_display;
#[cfg(feature = "experimental-registration-https")]
pub(super) use media_display::media_label;
mod group_vote;
mod menu;
mod order;
mod parent;
mod poll_add;
pub(super) mod poll_creation;
mod poll_results;
mod question;
mod rsvp;
mod selection;
mod spoiler;
mod status_attribution;
mod status_context;
mod status_notification;
pub(super) mod status_preview;
mod status_quote;
mod status_revoke;
mod sticker_display;
mod sticker_pack;
mod template;
pub(super) mod vote_target;

// APK 37.71 CnN.A02 root t -> CaF.A09 -> CgC.A01 00c2..00e0,
// 01c4..01d0 -> Cih.A0J: Java signed decimal and DEX wrapping ms.
// Preserve only explicit valid evidence here: native current-clock fallback
// must not make historical expiring content fresh. See message-timestamps.md.
pub(super) fn stanza_timestamp(node: &Node) -> Option<Timestamp> {
    node.get_attr("t")
        .and_then(|value| value.as_text())
        .and_then(super::mex::java_decimal_long)
        .map(|seconds| Timestamp(seconds.wrapping_mul(1000)))
}

#[cfg(test)]
fn event(key: &[u8], node: &Node, payload: &[u8]) -> SyncEvent {
    project(key, node, payload, None, None, None, &[])
}

fn poll_content(poll: super::polls::Poll) -> Option<MessageContent> {
    if poll.options.len() > super::polls::MAX_OPTIONS
        || poll
            .options
            .iter()
            .chain(std::iter::once(&poll.name))
            .any(|t| t.len() > super::polls::MAX_TEXT_BYTES || t.chars().any(char::is_control))
    {
        return None;
    }
    Some(MessageContent::Poll {
        name: poll.name,
        options: poll.options,
        selectable_count: poll.selectable_count,
    })
}

/// What the projection needs to decrypt a vote on one poll.
#[derive(Clone, Debug)]
pub(super) struct PollContext {
    pub(super) poll_id: String,
    selectable_count: u32,
    end_time_ms: Option<i64>,
    /// Original saved poll chat, including a retained legacy PN selector.
    pub(super) target_chat: Option<crate::model::jid::Jid>,
    pub(super) secret: [u8; 32],
    pub(super) options: Vec<String>,
    /// Candidate creator identities (phone-number and LID forms).
    pub(super) creators: Vec<crate::model::jid::Jid>,
}
/// Poll secret and options for the poll a vote refers to, from this store:
/// a poll we created (`poll-secret:<id>`) or one received from the sender.
pub(super) fn poll_context(
    tx: &WriteTx<'_>,
    node: &Node,
    payload: &[u8],
) -> Result<Option<PollContext>> {
    let Some(vote) = super::polls::decode_vote(payload) else {
        return Ok(None);
    };
    let Some(reference) = vote_target::parse(payload) else {
        return Ok(None);
    };
    poll_context_for(tx, node, &vote, &reference.revision)
}

fn poll_context_for(
    tx: &WriteTx<'_>,
    node: &Node,
    vote: &super::polls::EncryptedVote,
    reference: &vote_target::Revision,
) -> Result<Option<PollContext>> {
    if super::inbox::session_sender(node).is_none() {
        return Ok(None);
    }
    let poll_id = vote.poll_id.as_str().to_owned();
    if vote.poll_from_sender {
        // The sender's own poll: its authenticated plaintext holds the secret.
        let target = node.clone().attr("id", poll_id.as_str());
        let Some(record) =
            super::inbox::direct_record_in(&target, |key| tx.get_json(Table::Checkpoints, key, 1))?
        else {
            return Ok(None);
        };
        let Some(saved) = record.saved else {
            return Ok(None);
        };
        if saved["status"] != "decrypted" {
            return Ok(None);
        }
        let sender = record.chat;
        let Ok(plain) = serde_json::from_value::<Vec<u8>>(saved["protobuf"].clone())
            .map(zeroize::Zeroizing::new)
        else {
            return Ok(None);
        };
        let Some(poll_creation::VoteParent {
            name,
            secret,
            options,
            end: end_time_ms,
            selectable_count,
            ..
        }) = poll_creation::vote_parent(
            tx,
            &plain,
            &saved,
            &ChatId::from_jid(&sender)?,
            &sender,
            &vote.poll_id,
        )?
        else {
            return Ok(None);
        };
        if !reference.matches_saved(&saved, &name)? {
            return Ok(None);
        }
        let mut creators = vec![sender.to_non_ad()];
        if let Some(lid) = super::receipts::jid(node, "from")
            .filter(|j| j.server == crate::model::jid::Server::Lid)
        {
            creators.push(lid.to_non_ad());
        }
        if let Some(lid) = super::inbox::lid_for_in(tx, &sender)?
            && !creators.contains(&lid)
        {
            creators.push(lid);
        }
        return Ok(Some(PollContext {
            poll_id,
            target_chat: Some(sender),
            secret,
            options,
            selectable_count,
            end_time_ms,
            creators,
        }));
    }
    // Our poll: prefer its local reservation, otherwise an authenticated synchronized parent.
    let Some(from) = super::receipts::jid(node, "from") else {
        return Ok(None);
    };
    let Some(own) = super::polls::own_record_in(tx, &poll_id, &from)? else {
        return Ok(None);
    };
    // APK 37.71 Ban.A01 -> Clc.A02 -> BoQ.A00 attributes the parent to
    // the envelope chat. Our saved chat binds the secret locally; directory
    // aliases and raw metadata alone cannot select another chat's poll.
    let Some(original) = super::polls::saved_chat(&own)? else {
        return Ok(None); // Legacy missing binding is unknown, not invented.
    };
    if !authenticated_direct_chat(tx, &from, &original)?
        || !reference.matches_saved(&own, own["name"].as_str().unwrap_or_default())?
    {
        return Ok(None);
    }
    let Ok(secret) = serde_json::from_value::<Vec<u8>>(own["secret"].clone()) else {
        return Ok(None);
    };
    let Ok(secret) = <[u8; 32]>::try_from(secret) else {
        return Ok(None);
    };
    let options: Vec<String> = serde_json::from_value(own["options"].clone()).unwrap_or_default();
    let mut creators = Vec::new();
    for field in ["creator_pn", "creator_lid"] {
        if let Some(j) = own[field].as_str()
            && let Ok(j) = crate::model::jid::Jid::parse(j)
        {
            creators.push(j.to_non_ad());
        }
    }
    Ok(Some(PollContext {
        poll_id,
        target_chat: Some(original),
        selectable_count: match own.get("selectable_count") {
            None => 0, // Older reservations lacked a per-poll limit.
            Some(value) => match value.as_u64().and_then(|n| u32::try_from(n).ok()) {
                Some(count) => count,
                None => return Ok(None),
            },
        },
        end_time_ms: None,
        secret,
        options,
        creators,
    }))
}
// Android 2.26.43.72 FQZ.CxL and Dji.A01 reject strictly later times.
// Use the outer stanza clock locally. Never wrap an oversized second count.
fn within_poll_deadline(node: &Node, deadline: Option<i64>) -> bool {
    deadline.is_none_or(|end| {
        node.get_attr("t")
            .and_then(|v| v.as_text())
            .and_then(super::mex::java_decimal_long)
            .and_then(|s| s.checked_mul(1000))
            .is_some_and(|ms| ms >= 0 && ms <= end)
    })
}

fn poll_vote_event(
    key: &[u8],
    node: &Node,
    payload: &[u8],
    context: &PollContext,
) -> Option<SyncEvent> {
    // Android 2.26.43.72 Dji.A01 0092, 019c..01bc compares the message
    // time to the parent deadline, independently of Dea.senderTimestampMs.
    if !within_poll_deadline(node, context.end_time_ms) {
        return None;
    }
    let vote = super::polls::decode_vote(payload)?;
    let sender = super::inbox::sender_for_record(key, node)?;
    let (chat, by) = (
        ChatId::from_jid(context.target_chat.as_ref().unwrap_or(&sender)).ok()?,
        DeviceAddress::from_jid(&sender).ok()?,
    );
    // The voter is the sender, addressed by phone number or LID; try each
    // creator/voter pairing until the authenticated decryption succeeds.
    let mut voters = vec![sender.to_non_ad()];
    if let Some(legacy) = context.target_chat.as_ref() {
        voters.push(legacy.to_non_ad());
    }
    if let Some(phone) = super::receipts::jid(node, "sender_pn").filter(|phone| {
        phone.server == crate::model::jid::Server::User && phone.agent == 0 && phone.device == 0
    }) {
        voters.push(phone.to_non_ad());
    }
    if let Some(lid) =
        super::receipts::jid(node, "from").filter(|j| j.server == crate::model::jid::Server::Lid)
    {
        voters.push(lid.to_non_ad());
    }
    let hashes = context.creators.iter().find_map(|creator| {
        voters.iter().find_map(|voter| {
            super::polls::decrypt_vote(&context.secret, &context.poll_id, creator, voter, &vote)
                .ok()
        })
    })?;
    if !super::polls::valid_selection(&hashes, context.selectable_count) {
        return None;
    }
    let (selected, unresolved) = super::polls::resolve_options(&hashes, &context.options);
    let server_timestamp = stanza_timestamp(node);
    let (direction, target_sender) = if vote.poll_from_sender {
        (
            Direction::Incoming,
            Some(DeviceAddress::from_jid(context.target_chat.as_ref().unwrap_or(&sender)).ok()?),
        )
    } else {
        (Direction::Outgoing, None)
    };
    Some(SyncEvent::MessageUpdated(
        crate::model::message::MessageUpdate {
            key: MessageKey {
                chat,
                sender: target_sender,
                direction,
                id: vote.poll_id,
            },
            change: crate::model::message::MessageChange::PollVote {
                by,
                selected,
                unresolved,
            },
            server_timestamp,
        },
    ))
}

fn event_with_content(
    key: &[u8],
    node: &Node,
    payload: &[u8],
    content: Option<(MessageContent, Option<u32>)>,
    own: &[crate::model::jid::Jid],
) -> SyncEvent {
    project(key, node, payload, content, None, None, own)
}

// Same context subset as quotes::Context. Bodies are never projected.
#[derive(prost::Message)]
struct SharedContext {
    #[prost(string, optional, tag = "1")]
    stanza: Option<String>,
    #[prost(string, optional, tag = "2")]
    participant: Option<String>,
    #[prost(bytes = "vec", optional, tag = "3")]
    quoted: Option<Vec<u8>>,
    #[prost(uint32, optional, tag = "25")]
    expiration: Option<u32>,
}

impl SharedContext {
    fn resolve(
        self,
        key: &[u8],
        node: &Node,
        own: &[crate::model::jid::Jid],
    ) -> Option<(Option<crate::model::message::MessageRef>, Option<u32>)> {
        let quoted = match self.stanza {
            Some(id) => Some(quote_reference(
                key,
                node,
                &id,
                self.participant.as_deref(),
                own,
            )?),
            None if self.quoted.is_some() => return None,
            None => None,
        };
        Some((quoted, self.expiration.filter(|n| *n != 0)))
    }
}

/// Chat and authenticated sender for a projection. A direct message's `from` is
/// both the chat and the sender; a group or broadcast (status) message's `from`
/// is the chat and its `participant` is the sender.
fn chat_and_sender(key: &[u8], node: &Node) -> Option<(ChatId, DeviceAddress)> {
    let (chat_jid, sender_jid) = match super::inbox::sender_key_chat(node) {
        Some(pair) => pair,
        None => {
            let chat = super::inbox::sender_for_record(key, node)?;
            let sender = super::receipts::jid(node, "from")
                .filter(|peer| peer.device != 0 && peer.agent == 0)
                .unwrap_or_else(|| chat.clone());
            (chat, sender)
        }
    };
    Some((
        ChatId::from_jid(&chat_jid).ok()?,
        DeviceAddress::from_jid(&sender_jid).ok()?,
    ))
}

/// Missing quote metadata is valid. An embedded quote without an ID is opaque.
fn text_quote(
    key: &[u8],
    node: &Node,
    text: &super::quotes::QuotedText,
    own: &[crate::model::jid::Jid],
) -> Option<Option<crate::model::message::MessageRef>> {
    // Comparison 2.26.37.71: contextInfo stanzaId=1, participant=2, quotedMessage=3.
    match (&text.stanza_id, &text.quoted) {
        (None, None) => Some(None),
        (Some(id), _) => quote_reference(key, node, id, text.participant.as_deref(), own).map(Some),
        (None, Some(_)) => None,
    }
}

/// Reply target named by BWx stanzaId=1/participant=2, shared by text and media
/// replies. `participant` names the quoted message's sender: one of our
/// identities means it was ours; otherwise it names the author, who in a group
/// is often a third member rather than the replier. Fall back to the stanza
/// sender when it is absent or unparseable (in a direct chat the two agree).
/// `None` means the target cannot be represented and the event stays opaque.
fn quote_reference(
    key: &[u8],
    node: &Node,
    stanza_id: &str,
    participant: Option<&str>,
    own: &[crate::model::jid::Jid],
) -> Option<crate::model::message::MessageRef> {
    let id = MessageId::new(stanza_id.to_owned()).ok()?;
    let (chat, by) = chat_and_sender(key, node)?;
    let participant = participant
        .and_then(|p| crate::model::jid::Jid::parse(p).ok())
        .map(|p| p.to_non_ad());
    let ours = participant
        .as_ref()
        .is_some_and(|p| own.iter().any(|o| o.to_non_ad() == *p));
    let (direction, sender) = if ours {
        (Direction::Outgoing, None)
    } else {
        let author = participant
            .as_ref()
            .and_then(|p| DeviceAddress::from_jid(p).ok())
            .unwrap_or(by);
        (Direction::Incoming, Some(author))
    };
    Some(crate::model::message::MessageRef {
        key: MessageKey {
            chat,
            sender,
            direction,
            id,
        },
    })
}

/// Media projection with its BWx quote, if any, attributed like a text reply.
/// `seal_key` binds the media reference; `key`/`node` are the projection whose
/// chat and sender attribute the quote. An unrepresentable quote leaves the
/// event opaque (`Ok(None)`).
#[cfg(feature = "experimental-registration-https")]
fn quoted_media_content(
    tx: &WriteTx<'_>,
    seal_key: &[u8],
    (key, node): (&[u8], &Node),
    payload: &[u8],
    own: &[crate::model::jid::Jid],
) -> Result<Option<(MessageContent, Option<u32>)>> {
    let Some((payload, role)) = super::media::ordinary_body(payload)? else {
        return Ok(None);
    };
    let Some((mut content, expiration)) = super::media::event_content(tx, seal_key, payload, true)?
    else {
        return Ok(None);
    };
    if let Some((stanza, participant)) = super::media::quote_context(payload)? {
        let Some(reference) = quote_reference(key, node, &stanza, participant.as_deref(), own)
        else {
            return Ok(None);
        };
        if let MessageContent::Media { quoted, .. } = &mut content {
            *quoted = Some(reference);
        }
    }
    use super::media::AttachmentRole;
    if role != AttachmentRole::Ordinary {
        let MessageContent::Media {
            reference,
            caption,
            quoted,
            ..
        } = content
        else {
            return Ok(None);
        };
        content = if matches!(
            role,
            AttachmentRole::Question | AttachmentRole::QuestionReply
        ) {
            let media = Box::new(crate::model::message::QuestionMedia {
                reference,
                caption,
                quoted,
            });
            if role == AttachmentRole::Question {
                MessageContent::MediaQuestion(media)
            } else {
                MessageContent::MediaQuestionReply(media)
            }
        } else if role == AttachmentRole::Spoiler {
            let mut reference = reference;
            reference.spoiler = true;
            MessageContent::Spoiler(Box::new(crate::model::message::Spoiler::Media {
                reference,
                caption,
                quoted,
            }))
        } else if role == AttachmentRole::PollOption {
            MessageContent::PollOptionImage {
                image: Box::new(crate::model::poll_results::PollOptionImage {
                    reference,
                    caption,
                    option_name: None,
                    file_sha256: None,
                    pending_parent_id: None,
                    parent_id: None,
                }),
                quoted,
            }
        } else {
            MessageContent::EventCover {
                cover: Box::new(crate::model::calendar::EventCover { reference, caption }),
                quoted,
            }
        };
    }
    Ok(Some((content, expiration)))
}

fn direct_sender_revoke_route(node: &Node) -> bool {
    node.description == "message"
        && super::inbox::session_sender(node).is_some()
        && super::receipts::jid(node, "from").is_some_and(|j| j.agent == 0)
        && super::chat_settings::sender_revoke_edit(node)
}

struct DirectRevokeParent {
    key: MessageKey,
    server_timestamp: Option<Timestamp>,
}

fn sender_revoke_too_old(parent: Option<Timestamp>, update: Option<Timestamp>) -> bool {
    // APK 153.A00: signed sub-long, then strict > 0x0f731400 (three days).
    parent
        .zip(update)
        .is_some_and(|(parent, update)| update.0.wrapping_sub(parent.0) > 259_200_000)
}

fn unsupported_event(key: &[u8]) -> SyncEvent {
    SyncEvent::UnsupportedMessage(UnsupportedMessage {
        type_hint: format!("comparison-inbox:{}", hex::encode(Sha256::digest(key))),
        raw: bytes::Bytes::new(),
        truncated: true,
    })
}

struct DirectEditParent {
    parent: DirectRevokeParent,
    /// Decrypted original payload; used to reconstruct a media parent.
    plaintext: Option<Vec<u8>>,
    /// Inbox record key, the media-reference seal binding for that payload.
    record_key: String,
}

fn direct_parent(
    tx: &WriteTx<'_>,
    node: &Node,
    id: MessageId,
) -> Result<Option<DirectRevokeParent>> {
    Ok(direct_parent_edit(tx, node, id)?.map(|parent| parent.parent))
}

fn direct_parent_edit(
    tx: &WriteTx<'_>,
    node: &Node,
    id: MessageId,
) -> Result<Option<DirectEditParent>> {
    let target = node.clone().attr("id", id.as_str());
    let Some(record) =
        super::inbox::direct_record_in(&target, |k| tx.get_json(Table::Checkpoints, k, 1))?
    else {
        return Ok(None);
    };
    let Some(saved) = record
        .saved
        .filter(|s| matches!(s["status"].as_str(), Some("decrypted" | "consumed")))
    else {
        return Ok(None);
    };
    let wire = if !saved["route"].is_null() {
        Some(
            serde_json::from_value::<Vec<u8>>(saved["route"].clone())
                .map_err(|_| crate::Error::invalid("inbox", "invalid saved target route"))?,
        )
    } else if let Ok(capture) = serde_json::from_value::<Vec<u8>>(saved["capture"].clone()) {
        tx.get_json(Table::Checkpoints, &capture, 1)?
    } else {
        None
    };
    let (sender, server_timestamp) = if let Some(wire) = wire {
        let limits = crate::profile::Limits::default();
        let raw = crate::binary::unpack_frame_payload(&wire, &limits)?;
        let original = crate::binary::Decoder::new(
            &raw,
            crate::binary::TokenDictionary::comparison_2_26_37_71(),
            &limits,
        )
        .decode_node()?;
        if original.description != "message"
            || original.get_attr("id").and_then(|v| v.as_text()) != Some(id.as_str())
        {
            return Err(crate::Error::invalid(
                "inbox",
                "saved target route changed id",
            ));
        }
        let (chat, sender) = chat_and_sender(record.key.as_bytes(), &original)
            .ok_or_else(|| crate::Error::invalid("inbox", "invalid saved target sender"))?;
        if chat.jid() != &record.chat {
            return Err(crate::Error::invalid(
                "inbox",
                "saved target route changed chat",
            ));
        }
        (sender, stanza_timestamp(&original))
    } else {
        (DeviceAddress::from_jid(&record.chat)?, None)
    };
    Ok(Some(DirectEditParent {
        parent: DirectRevokeParent {
            server_timestamp,
            key: MessageKey {
                chat: ChatId::from_jid(&record.chat)?,
                sender: Some(sender),
                direction: Direction::Incoming,
                id,
            },
        },
        plaintext: serde_json::from_value::<Vec<u8>>(saved["protobuf"].clone()).ok(),
        record_key: record.key,
    }))
}

/// 43.72 `152.A00`: a peer MESSAGE_EDIT applies only inside the effective
/// integer property 2983 (seconds) window, measured as the signed
/// stanza-minus-parent server time. The property is read from a settled A/B
/// reply; no default is invented, so without it the edit is not applied.
/// Own-device edits (`recipient` set) go through `own_device_message`, and
/// group peer edits use the authenticated original participant.
fn peer_edit_event(
    tx: &WriteTx<'_>,
    key: &[u8],
    node: &Node,
    payload: &[u8],
    own: &[crate::model::jid::Jid],
    revision: &mut Option<vote_target::PendingEdit>,
) -> Result<Option<SyncEvent>> {
    let Some(edit) = super::chat_settings::decode_edit(payload) else {
        return Ok(None);
    };
    // The sender marks an edit with edit="1"; revoke/other versions are
    // different operations and stay unsupported here.
    if node.get_attr("edit").and_then(|v| v.as_text()) != Some("1") {
        return Ok(Some(unsupported_event(key)));
    }
    // The parent's key and server time come from the authenticated saved route;
    // direct and group records use different selectors.
    let (target, parent_time, parent_payload, parent_seal) =
        match super::inbox::group_sender(node) {
            Some((chat, actor)) => {
                if actor.agent != 0 {
                    return Ok(Some(unsupported_event(key)));
                }
                let parent_node = Node::new("message")
                    .attr("from", chat.clone())
                    .attr("participant", actor)
                    .attr("id", edit.target_id.as_str());
                let selected =
                    super::group_inbox::select(&parent_node, |k| tx.get(Table::Checkpoints, k, 1))?;
                let Some(saved) = selected.saved.as_ref().filter(|saved| {
                    matches!(saved["status"].as_str(), Some("decrypted" | "consumed"))
                }) else {
                    return Ok(Some(unsupported_event(key)));
                };
                let original = super::group_inbox::original_participant(saved, |k| {
                    tx.get(Table::Checkpoints, k, 1)
                })?;
                let parent_time = super::group_inbox::original_timestamp(saved, |k| {
                    tx.get(Table::Checkpoints, k, 1)
                })?;
                (
                    MessageKey {
                        chat: ChatId::from_jid(&chat)?,
                        sender: Some(DeviceAddress::from_jid(&original)?),
                        direction: Direction::Incoming,
                        id: edit.target_id.clone(),
                    },
                    parent_time,
                    serde_json::from_value::<Vec<u8>>(saved["protobuf"].clone()).ok(),
                    Some(selected.key.clone().into_bytes()),
                )
            }
            None => {
                let Some(parent) = direct_parent_edit(tx, node, edit.target_id.clone())? else {
                    return Ok(Some(unsupported_event(key)));
                };
                (
                    parent.parent.key,
                    parent.parent.server_timestamp,
                    parent.plaintext,
                    Some(parent.record_key.into_bytes()),
                )
            }
        };
    let Some(window) =
        super::abprops::property_value_in_write(tx, super::abprops::PEER_EDIT_WINDOW_PROPERTY)?
    else {
        return Ok(Some(unsupported_event(key)));
    };
    let (Some(stanza), Some(parent_time)) = (stanza_timestamp(node), parent_time) else {
        return Ok(Some(unsupported_event(key)));
    };
    // Signed sub-long like the APK: a stanza earlier than the parent passes.
    if stanza.0.wrapping_sub(parent_time.0) > i64::from(window).saturating_mul(1000) {
        return Ok(Some(unsupported_event(key)));
    }
    let mut projection = Node::new("message")
        .attr("from", target.chat.jid().clone())
        .attr("id", target.id.as_str());
    // A group/broadcast projection names the author as `participant`; a direct
    // projection must not carry it (session_sender rejects it there).
    if matches!(target.chat, ChatId::Group(_))
        && let Some(sender) = &target.sender
    {
        projection = projection.attr("participant", sender.to_jid());
    }
    // A media caption replacement edits the parent's existing attachment: the
    // replacement carries only the caption, and its kind must match the saved
    // parent (152.A00 0b76..0bd6). The reference is rebuilt under the parent's
    // own record key, so it still opens the original media.
    #[cfg(feature = "experimental-registration-https")]
    let media_caption = super::media::caption_fields(&edit.replacement)?;
    #[cfg(not(feature = "experimental-registration-https"))]
    let media_caption: Option<super::media::MediaCaption> = None;
    let poll_edit = matches!(
        context::root(&edit.replacement),
        Some(49 | 60 | 64 | 93 | 111 | 119)
    );
    if poll_edit {
        // 1xJ.A01 and 16C.A00 0470..04ae. Only the enabled branch is modeled.
        if super::abprops::property_value_in_write(tx, 0x6136)?.unwrap_or_default() < 2 {
            return Ok(Some(unsupported_event(key)));
        }
        let Some(change) = parent_payload
            .as_deref()
            .and_then(|plain| poll_creation::peer_edit(plain, &edit.replacement, stanza.0))
        else {
            return Ok(Some(unsupported_event(key)));
        };
        let Some(id) = node
            .get_attr("id")
            .and_then(|v| v.as_text())
            .and_then(|id| MessageId::new(id).ok())
            .filter(|id| id != &target.id)
        else {
            return Ok(Some(unsupported_event(key)));
        };
        let Some(parent) = parent_seal.clone() else {
            return Ok(Some(unsupported_event(key)));
        };
        *revision = Some(vote_target::PendingEdit {
            parent,
            id,
            change,
            time: stanza.0,
        });
    } else if parent_payload.as_deref().is_some_and(poll_creation::valid) {
        return Ok(Some(unsupported_event(key)));
    }
    let content = if let Some(labels) = media_caption {
        let (Some(parent_payload), Some(parent_seal)) = (&parent_payload, &parent_seal) else {
            return Ok(Some(unsupported_event(key)));
        };
        let Some((mut content, _expiration)) =
            super::media::event_content(tx, parent_seal, parent_payload, false)?
        else {
            return Ok(Some(unsupported_event(key)));
        };
        let parent_kind = match &content {
            MessageContent::Text { .. } => Some(0),
            MessageContent::Media { reference, .. } => match reference.kind {
                crate::model::message::MediaKind::Image => Some(1),
                crate::model::message::MediaKind::Video => Some(3),
                crate::model::message::MediaKind::Document => Some(9),
                _ => None,
            },
            _ => None,
        };
        if parent_kind != Some(labels.kind) {
            return Ok(Some(unsupported_event(key)));
        }
        let MessageContent::Media { caption, .. } = &mut content else {
            return Ok(Some(unsupported_event(key)));
        };
        *caption = labels.caption;
        content
    } else {
        let SyncEvent::NewMessage(message) =
            project(key, &projection, &edit.replacement, None, None, None, own)
        else {
            return Ok(Some(unsupported_event(key)));
        };
        message.content
    };
    Ok(Some(SyncEvent::MessageUpdated(
        crate::model::message::MessageUpdate {
            key: target,
            change: crate::model::message::MessageChange::Edited(Box::new(content)),
            server_timestamp: Some(stanza),
        },
    )))
}

/// `own` lists this account's identities (phone-number and LID) so a quoted
/// reply's `contextInfo.participant` can be attributed to us or to the sender.
fn project(
    key: &[u8],
    node: &Node,
    payload: &[u8],
    content: Option<(MessageContent, Option<u32>)>,
    poll: Option<&PollContext>,
    reference_target: Option<&MessageKey>,
    own: &[crate::model::jid::Jid],
) -> SyncEvent {
    let unsupported = || unsupported_event(key);
    let mut styled_status = false;
    let mut status_preview = None;
    let (content, expiration_seconds) = if let Some(content) = content {
        content
    } else {
        let Ok(fields) = crate::signal::direct::payload_fields(payload) else {
            return unsupported();
        };
        if fields.contains(&98) {
            let Some(content) =
                status_notification::decode(payload, &fields, Direction::Incoming, own)
            else {
                return unsupported();
            };
            return event_with_content(key, node, payload, Some((content, None)), own);
        }
        if fields.contains(&118) {
            let Some(content) = spoiler::text(key, node, payload, &fields, own) else {
                return unsupported();
            };
            return event_with_content(key, node, payload, Some(content), own);
        }
        if fields.iter().any(|n| matches!(n, 101 | 105..=107 | 110)) {
            let Some(content) =
                question::decode(key, node, payload, &fields, own, Direction::Incoming)
            else {
                return unsupported();
            };
            return event_with_content(key, node, payload, Some(content), own);
        }
        if fields.iter().any(|f| matches!(f, 49 | 60 | 93 | 111 | 119))
            || (fields.contains(&64) && !super::polls::ordinary_creation_fields(payload))
        {
            let Some(content) = poll_creation::decode(key, node, payload, own) else {
                return unsupported();
            };
            return event_with_content(key, node, payload, Some(content), own);
        }
        if fields.contains(&88) || fields.contains(&115) {
            let Some(content) = poll_results::decode(key, node, payload, &fields, own) else {
                return unsupported();
            };
            return event_with_content(key, node, payload, Some(content), own);
        }
        if fields.contains(&86) {
            let Some(content) = sticker_pack::decode(key, node, payload, &fields, own) else {
                return unsupported();
            };
            return event_with_content(key, node, payload, Some(content), own);
        }
        if fields.contains(&78) || fields.contains(&113) {
            let Some(content) = channel::decode(key, node, payload, &fields, own) else {
                return unsupported();
            };
            return event_with_content(key, node, payload, Some(content), own);
        }
        if fields.contains(&28) || fields.contains(&83) {
            let Some(content) = collections::decode(key, node, payload, &fields, own) else {
                return unsupported();
            };
            return event_with_content(key, node, payload, Some(content), own);
        }
        if fields.contains(&75) || fields.contains(&122) {
            let Some(content) = calendar::decode(key, node, payload, &fields, own) else {
                return unsupported();
            };
            return event_with_content(key, node, payload, Some(content), own);
        }
        if fields.contains(&38) {
            let Some(content) = order::decode(key, node, payload, &fields, own) else {
                return unsupported();
            };
            return event_with_content(key, node, payload, Some(content), own);
        }
        if fields.contains(&45) || fields.contains(&30) {
            let Some(content) = interactive::decode(key, node, payload, &fields, own) else {
                return unsupported();
            };
            return event_with_content(key, node, payload, Some(content), own);
        }
        if fields.contains(&25) {
            let Some(content) = template::decode(key, node, payload, &fields, own) else {
                return unsupported();
            };
            return event_with_content(key, node, payload, Some(content), own);
        }
        if fields.contains(&42) {
            let Some(content) = buttons::decode(key, node, payload, &fields, own) else {
                return unsupported();
            };
            return event_with_content(key, node, payload, Some(content), own);
        }
        if fields.contains(&36) {
            let Some(content) = menu::decode(key, node, payload, &fields, own) else {
                return unsupported();
            };
            return event_with_content(key, node, payload, Some(content), own);
        }
        if fields.iter().any(|n| matches!(n, 29 | 39 | 43 | 48)) {
            let Some(content) =
                selection::decode(key, node, payload, &fields, own, Direction::Incoming)
            else {
                return unsupported();
            };
            return event_with_content(key, node, payload, Some(content), own);
        }
        if fields.contains(&69) {
            let Some(log) = call_log::decode(payload, &fields) else {
                return unsupported();
            };
            return event_with_content(key, node, payload, Some((log, None)), own);
        }
        if fields.iter().any(|f| matches!(f, 54 | 136 | 138)) {
            let Some(content) = location_request::decode(key, node, payload, &fields, own) else {
                return unsupported();
            };
            return event_with_content(key, node, payload, Some(content), own);
        }
        if fields.contains(&5) || fields.contains(&18) {
            let Some(content) = location::decode(key, node, payload, &fields, own) else {
                return unsupported();
            };
            return event_with_content(key, node, payload, Some(content), own);
        }
        if fields.contains(&4) || fields.contains(&13) {
            let Some(content) = contact_cards::decode(key, node, payload, &fields, own) else {
                return unsupported();
            };
            return event_with_content(key, node, payload, Some(content), own);
        }
        if fields.contains(&102) {
            // APK 2.26.37.71 DA8.CF4: an ordinary group-history notice needs
            // group context and meta/appdata=group_history, plus valid BX5
            // metadata. This event never substitutes notice text/history data.
            let Ok(Some(metadata)) = super::history_notice::decode_for_stanza(node, payload) else {
                return unsupported();
            };
            let Some((chat @ ChatId::Group(_), sender)) = chat_and_sender(key, node) else {
                return unsupported();
            };
            let Some(id) = node
                .get_attr("id")
                .and_then(|v| v.as_text())
                .and_then(|v| MessageId::new(v).ok())
            else {
                return unsupported();
            };
            return SyncEvent::GroupHistoryNotice {
                key: MessageKey {
                    chat,
                    sender: Some(sender),
                    direction: Direction::Incoming,
                    id,
                },
                metadata,
                server_timestamp: stanza_timestamp(node),
                observed_at: Timestamp::now(),
            };
        }
        // Chat-setting protocol message (comparison 2.26.37.71
        // `Message.protocolMessage` field 12; docs/protocol/chat-actions.md §3,
        // §5): a disappearing-timer change, its peer echo, or advanced chat
        // privacy. Never a reply/media wrapper, so this must be the only field
        // besides the optional `messageContextInfo`.
        if fields.contains(&12) {
            if fields.iter().any(|v| !matches!(v, 12 | 35)) {
                return unsupported();
            }
            if let Some(id) = super::chat_settings::decode_sender_revoke(payload) {
                if !direct_sender_revoke_route(node) {
                    return unsupported();
                }
                let Some((chat, by)) = chat_and_sender(key, node) else {
                    return unsupported();
                };
                return SyncEvent::MessageUpdated(crate::model::message::MessageUpdate {
                    key: reference_target.cloned().unwrap_or(MessageKey {
                        chat,
                        sender: Some(by.clone()),
                        direction: Direction::Incoming,
                        id,
                    }),
                    change: crate::model::message::MessageChange::Revoked { by },
                    server_timestamp: stanza_timestamp(node),
                });
            }
            let Some(setting) = super::chat_settings::decode_protocol(payload) else {
                return unsupported();
            };
            // `EPHEMERAL_SETTING` and `EPHEMERAL_SYNC_RESPONSE` both carry the
            // `ephemeralExpiration` field per the `LX/BZb` descriptor, so both
            // project as the same disappearing-timer content (chat-actions.md
            // §3 "Implementation").
            let content = match setting {
                super::chat_settings::Setting::DisappearingTimer { seconds }
                | super::chat_settings::Setting::EphemeralSyncResponse { seconds } => {
                    MessageContent::DisappearingTimer { seconds }
                }
                super::chat_settings::Setting::LimitSharing { enabled }
                | super::chat_settings::Setting::Acp2 { enabled } => {
                    MessageContent::ChatPrivacy { limited: enabled }
                }
            };
            return event_with_content(key, node, payload, Some((content, None)), own);
        }
        // Reaction (comparison 2.26.37.71 `Message.reactionMessage` 46): a change
        // to an existing message, never a new message event.
        if fields.contains(&46) {
            if fields.iter().any(|v| !matches!(v, 46 | 35)) {
                return unsupported();
            }
            let Some(reaction) = super::reactions::decode(payload) else {
                return unsupported();
            };
            // DeviceAddress cannot retain an agent component. Do not fold an
            // unsupported reactor into another user's/agent's reaction fact.
            if super::inbox::group_sender(node).is_some_and(|(_, p)| p.agent != 0) {
                return unsupported();
            }
            let Some((chat, by)) = chat_and_sender(key, node) else {
                return unsupported();
            };
            let server_timestamp = stanza_timestamp(node);
            // In a direct chat, fromMe distinguishes their message from ours.
            // Group authors are resolved separately using BZa.participant_.
            let (direction, target_sender) = if reaction.target_from_sender {
                (Direction::Incoming, Some(by.clone()))
            } else {
                (Direction::Outgoing, None)
            };
            let target = if chat.jid().server == crate::model::jid::Server::Group {
                let Ok(target) = super::reactions::group_target_for_sender(
                    chat.jid(),
                    &by.to_jid(),
                    payload,
                    own,
                ) else {
                    return unsupported();
                };
                target
            } else {
                MessageKey {
                    chat,
                    sender: target_sender,
                    direction,
                    id: reaction.target_id,
                }
            };
            return SyncEvent::MessageUpdated(crate::model::message::MessageUpdate {
                key: reference_target.cloned().unwrap_or(target),
                change: crate::model::message::MessageChange::Reaction {
                    by,
                    emoji: reaction.emoji,
                },
                server_timestamp,
            });
        }
        // Poll creation (2.26.37.71 `pollCreationMessageV3` 64 with `messageContextInfo` 35).
        if fields.contains(&64) {
            if fields.iter().any(|v| !matches!(v, 64 | 35)) {
                return unsupported();
            }
            let Some(poll) = super::polls::decode_poll(payload) else {
                return unsupported();
            };
            let Some(content) = poll_content(poll) else {
                return unsupported();
            };
            return event_with_content(key, node, payload, Some((content, None)), own);
        }
        // Poll vote (`pollUpdateMessage` 50): a change to the poll, decrypted with
        // the poll's message secret when this store holds it.
        if fields.contains(&50) {
            return poll
                .and_then(|context| poll_vote_event(key, node, payload, context))
                .unwrap_or_else(unsupported);
        }
        // Keep in chat (comparison `Message.keepInChatMessage` field 51;
        // docs/protocol/chat-actions.md §4): a change to an existing message,
        // never a new message event.
        if fields.contains(&51) {
            if super::inbox::group_sender(node).is_some_and(|(_, actor)| actor.agent != 0) {
                return unsupported();
            }
            if fields.iter().any(|v| !matches!(v, 51 | 35)) {
                return unsupported();
            }
            let Some(keep) = super::chat_settings::decode_keep(payload) else {
                return unsupported();
            };
            let source = if super::inbox::group_sender(node).is_some() {
                chat_and_sender(key, node)
            } else {
                super::inbox::sender_for_record(key, node).and_then(|sender| {
                    Some((
                        ChatId::from_jid(&sender).ok()?,
                        DeviceAddress::from_jid(&sender).ok()?,
                    ))
                })
            };
            let Some((chat, by)) = source else {
                return unsupported();
            };
            let server_timestamp = stanza_timestamp(node);
            // `fromMe` is the keeping sender's perspective, same as reactions:
            // true means the target was their own (incoming to us), false
            // means the target was ours.
            let (direction, target_sender) = if keep.target_from_sender {
                (Direction::Incoming, Some(by.clone()))
            } else {
                (Direction::Outgoing, None)
            };
            let target = if chat.jid().server == crate::model::jid::Server::Group {
                let Ok(target) =
                    super::chat_settings::group_keep_target(chat.jid(), &by.to_jid(), payload, own)
                else {
                    return unsupported();
                };
                target
            } else {
                MessageKey {
                    chat,
                    sender: target_sender,
                    direction,
                    id: keep.target_id,
                }
            };
            return SyncEvent::MessageUpdated(crate::model::message::MessageUpdate {
                key: reference_target.cloned().unwrap_or(target),
                change: crate::model::message::MessageChange::KeepInChat {
                    by,
                    kept: keep.keep,
                    sender_timestamp: keep.sender_timestamp,
                    update_id: node
                        .get_attr("id")
                        .and_then(|v| v.as_text())
                        .and_then(|id| MessageId::new(id).ok()),
                },
                server_timestamp,
            });
        }
        // Only known top-level text and metadata fields. Wrappers, protocol messages
        // and mixed media must never become an ordinary text event accidentally.
        let status_text = fields.contains(&6)
            && match chat_and_sender(key, node) {
                Some((ChatId::Broadcast(b), _)) => b.is_status(),
                Some((ChatId::Group(_), _)) => context::field(payload, 6)
                    .and_then(|text| context::field(text, 17))
                    .is_some_and(status_context::group_marker),
                _ => false,
            };
        if fields
            .iter()
            .any(|v| !(matches!(v, 1 | 6 | 35) || (status_text && *v == 130)))
            || fields.iter().filter(|v| **v == 130).count() > 1
            || fields.iter().filter(|v| matches!(v, 1 | 6)).count() != 1
        {
            return unsupported();
        }
        let Some((text, role)) = super::quotes::decode_with_role(payload, status_text) else {
            return unsupported();
        };
        let Some(quoted) = text_quote(key, node, &text, own) else {
            return unsupported();
        };
        // F2g.A05 2a1a and FWj.CR9 0050: the marker is independent of the
        // DiW.118 wrapper. Keep derived previews out of ordinary metadata.
        if matches!(role, super::quotes::TextRole::Spoiler) {
            let content = MessageContent::Spoiler(Box::new(crate::model::message::Spoiler::Text {
                body: text.text,
                quoted,
                style: text.style,
            }));
            return event_with_content(key, node, payload, Some((content, text.expiration)), own);
        }
        if status_text {
            styled_status = fields.contains(&130);
            status_preview = status_preview::decode(payload, &text.text);
        }
        (
            if matches!(role, super::quotes::TextRole::Question) {
                MessageContent::Question(Box::new(crate::model::message::TextQuestion {
                    body: text.text,
                    quoted,
                    style: text.style,
                }))
            } else {
                MessageContent::Text {
                    body: text.text,
                    quoted,
                    style: text.style,
                }
            },
            text.expiration,
        )
    };
    let Some((chat, sender)) = chat_and_sender(key, node) else {
        return unsupported();
    };
    let Some(id) = node
        .get_attr("id")
        .and_then(|v| v.as_text())
        .and_then(|v| MessageId::new(v).ok())
    else {
        return unsupported();
    };
    let server_timestamp = stanza_timestamp(node);
    if let Some(duration) = expiration_seconds {
        // Never expose an already-expired historical message as fresh text.
        let Some(sent) = server_timestamp else {
            return unsupported();
        };
        if sent.0.saturating_add(i64::from(duration) * 1000) <= Timestamp::now().0 {
            return unsupported();
        }
    }
    let outer = if styled_status {
        // Only the validated status text branch above accepts DiW.130
        // alongside DiW.6. Concealed events return before setting this flag.
        context::field(payload, 6).and_then(|body| context::field(body, 17))
    } else {
        context::outer(payload, &content)
    };
    let snapshot = outer.and_then(|ctx| context::snapshot(ctx, &content));
    let quoted_status =
        snapshot.and_then(|raw| status_quote::decode(raw, Some(sender.contact.jid())));
    let quoted_call = snapshot.and_then(|raw| {
        let fields = crate::signal::direct::payload_fields(raw).ok()?;
        match call_log::decode(raw, &fields)? {
            MessageContent::CallLog(log) => Some(log),
            _ => None,
        }
    });
    let status_context = match &chat {
        ChatId::Broadcast(b) if b.is_status() => outer.and_then(status_context::decode),
        ChatId::Group(_) => outer.and_then(status_context::decode_group),
        _ => None,
    };
    let media_display = media_display::decode(payload, &content);
    let sticker_display = sticker_display::decode(payload, &content);
    let selected_text = outer.and_then(context::selection);
    let (forwarding, feature_eligibilities) = outer.map(forwarding::labels).unwrap_or_default();
    let quoted_question = if styled_status && matches!(content, MessageContent::Text { .. }) {
        outer.and_then(question::quote::pair)
    } else {
        question::quote::decode(payload, &content)
    };
    SyncEvent::NewMessage(Message {
        key: MessageKey {
            chat,
            sender: Some(sender),
            direction: Direction::Incoming,
            id,
        },
        server_timestamp,
        observed_at: Timestamp::now(),
        content,
        status_context,
        status_preview,
        media_display,
        pending_album: None,
        sticker_display,
        selected_text,
        feature_eligibilities,
        forwarding,
        quoted_question,
        quoted_call,
        quoted_status,
        ephemerality: Ephemerality {
            expiration_seconds,
            view_once: false,
        },
    })
}

/// Retain direct target keys using original authenticated incoming routes or
/// attributed outgoing intents. This is local layout compatibility, not an APK migration.
fn direct_reaction_target(
    tx: &WriteTx<'_>,
    node: &Node,
    payload: &[u8],
) -> Result<Option<MessageKey>> {
    let Some(reaction) = super::reactions::decode(payload) else {
        return Ok(None);
    };
    let Some(from) = super::receipts::jid(node, "from").filter(|from| {
        from.device == 0
            && from.agent == 0
            && matches!(
                from.server,
                crate::model::jid::Server::User | crate::model::jid::Server::Lid
            )
    }) else {
        return Ok(None);
    };
    // Status reactions have a separate parent namespace (37.71 BoQ.A00).
    if super::reactions::key_fields(payload)
        .and_then(|(remote, _)| remote)
        .and_then(|remote| crate::model::jid::Jid::parse(&remote).ok())
        .is_some_and(|remote| {
            remote.server == crate::model::jid::Server::Broadcast && remote.user == "status"
        })
    {
        return Ok(None);
    }
    if !reaction.target_from_sender {
        return outgoing_reaction_target(tx, &from, reaction.target_id);
    }
    let target = node.clone().attr("id", reaction.target_id.as_str());
    let Some(record) =
        super::inbox::direct_record_in(&target, |key| tx.get_json(Table::Checkpoints, key, 1))?
    else {
        return Ok(None);
    };
    if !record
        .saved
        .as_ref()
        .is_some_and(|saved| matches!(saved["status"].as_str(), Some("decrypted" | "consumed")))
    {
        return Ok(None);
    }
    Ok(Some(MessageKey {
        chat: ChatId::from_jid(&record.chat)?,
        sender: Some(DeviceAddress::from_jid(&record.chat)?),
        direction: Direction::Incoming,
        id: reaction.target_id,
    }))
}

/// Group reaction/keep parent attribution retains the original device from a matching saved
/// route. This binds our existing event-key layout; no raw PN/LID alias is
/// adopted and no parent body is copied or view-once content opened.
fn group_update_target(
    tx: &WriteTx<'_>,
    node: &Node,
    payload: &[u8],
    own: &[crate::model::jid::Jid],
) -> Result<Option<MessageKey>> {
    let Some((chat, actor)) = super::inbox::group_sender(node) else {
        return Ok(None);
    };
    let fields = crate::signal::direct::payload_fields(payload).unwrap_or_default();
    if actor.agent != 0 {
        return Ok(None);
    }
    // APK 37.71 Bal.A01 and D9L.A01 both use BoQ for group references.
    // Mixed top-level updates stay opaque rather than picking one by order.
    let target = if fields.contains(&46)
        && fields.iter().all(|f| matches!(f, 46 | 35))
        && super::reactions::decode(payload).is_some()
    {
        super::reactions::group_target_for_sender(&chat, &actor, payload, own)
    } else if fields.contains(&51)
        && fields.iter().all(|f| matches!(f, 51 | 35))
        && super::chat_settings::decode_keep(payload).is_some()
    {
        super::chat_settings::group_keep_target(&chat, &actor, payload, own)
    } else {
        return Ok(None);
    };
    let Ok(mut target) = target else {
        return Ok(None);
    };
    if target.direction == Direction::Outgoing {
        let outbox =
            crate::outbox::Outbox::new("comparison-driver", crate::profile::Limits::default());
        if let Some(entry) = outbox.by_wire_id_in_write(tx, &target.id)? {
            if entry.intent.chat != target.chat {
                return Err(crate::Error::invalid(
                    "group_reaction",
                    "saved outgoing target chat differs",
                ));
            }
            target.chat = entry.intent.chat;
        }
        return Ok(Some(target));
    }
    let participant = target.sender.as_ref().unwrap().to_jid();
    let parent = Node::new("message")
        .attr("from", chat)
        .attr("participant", participant)
        .attr("id", target.id.as_str());
    let selected = super::group_inbox::select(&parent, |k| tx.get(Table::Checkpoints, k, 1))?;
    if let Some(saved) = selected
        .saved
        .as_ref()
        .filter(|s| matches!(s["status"].as_str(), Some("decrypted" | "consumed")))
    {
        let original =
            super::group_inbox::original_participant(saved, |k| tx.get(Table::Checkpoints, k, 1))?;
        target.sender = Some(DeviceAddress::from_jid(&original)?);
    }
    Ok(Some(target))
}

/// Bind a reaction to an original outgoing intent without changing its facts.
/// A directory/contact alias alone is not an authenticated chat association.
fn outgoing_reaction_target(
    tx: &WriteTx<'_>,
    from: &crate::model::jid::Jid,
    id: MessageId,
) -> Result<Option<MessageKey>> {
    let outbox = crate::outbox::Outbox::new("comparison-driver", crate::profile::Limits::default());
    let Some(entry) = outbox.by_wire_id_in_write(tx, &id)? else {
        return Ok(None);
    };
    let original = entry.intent.chat.jid();
    if !authenticated_direct_chat(tx, from, original)? {
        return Ok(None);
    }
    Ok(Some(MessageKey {
        chat: entry.intent.chat,
        sender: None,
        direction: Direction::Outgoing,
        id,
    }))
}

pub(super) use super::jid_map::authenticated_direct_chat;

fn own_direct_update_target(
    tx: &WriteTx<'_>,
    chat: &crate::model::jid::Jid,
    node: &Node,
    key: &super::reactions::Key,
) -> Result<Option<(MessageKey, DeviceAddress)>> {
    let Some(id) = key.id.as_deref().and_then(|id| MessageId::new(id).ok()) else {
        return Ok(None);
    };
    if key.participant.as_ref().is_some_and(|p| !p.is_empty())
        || !key
            .remote_jid
            .as_deref()
            .and_then(|s| crate::model::jid::Jid::parse(s).ok())
            .is_some_and(|j| {
                j.agent == 0
                    && j.device == 0
                    && j.kind == crate::model::jid::JidKind::Plain
                    && matches!(
                        j.server,
                        crate::model::jid::Server::User | crate::model::jid::Server::Lid
                    )
            })
    {
        return Ok(None);
    }
    let Some(account) = crate::session::AccountRecord::load_in_write(tx)? else {
        return Ok(None);
    };
    let lid = if super::receipts::jid(node, "from")
        .is_some_and(|j| j.server == crate::model::jid::Server::Lid)
    {
        super::group_send::own_lid_in(tx)?
    } else {
        None
    };
    let Some((source, recipient, _)) = super::own_device::route(&account, node, lid.as_ref())
    else {
        return Ok(None);
    };
    if recipient != *chat {
        return Ok(None);
    }
    let owns_parent = key.from_me.unwrap_or(false);
    let parent = if owns_parent {
        if let Some(target) = outgoing_reaction_target(tx, chat, id.clone())? {
            Some(target)
        } else {
            super::own_device::record_in(tx, chat, id.as_str())?
                .map(|record| -> Result<MessageKey> {
                    Ok(MessageKey {
                        chat: ChatId::from_jid(&record.chat)?,
                        sender: None,
                        direction: Direction::Outgoing,
                        id: id.clone(),
                    })
                })
                .transpose()?
        }
    } else {
        let target = Node::new("message")
            .attr("from", chat.clone())
            .attr("id", id.as_str());
        super::inbox::direct_record_in(&target, |k| tx.get_json(Table::Checkpoints, k, 1))?
            .filter(|r| {
                r.saved
                    .as_ref()
                    .is_some_and(|s| matches!(s["status"].as_str(), Some("decrypted" | "consumed")))
            })
            .map(|record| -> Result<MessageKey> {
                Ok(MessageKey {
                    chat: ChatId::from_jid(&record.chat)?,
                    sender: Some(DeviceAddress::from_jid(&record.chat)?),
                    direction: Direction::Incoming,
                    id: id.clone(),
                })
            })
            .transpose()?
    };
    // Bal.A01/BoQ.A00 retain a typed reference even when the parent is not loaded.
    let target = parent.unwrap_or(MessageKey {
        chat: ChatId::from_jid(chat)?,
        sender: if owns_parent {
            None
        } else {
            Some(DeviceAddress::from_jid(chat)?)
        },
        direction: if owns_parent {
            Direction::Outgoing
        } else {
            Direction::Incoming
        },
        id: id.clone(),
    });
    Ok(Some((
        target,
        DeviceAddress::from_jid(&source.to_non_ad())?,
    )))
}

fn own_device_reaction(
    tx: &WriteTx<'_>,
    chat: &crate::model::jid::Jid,
    node: &Node,
    payload: &[u8],
) -> Result<Option<SyncEvent>> {
    use prost::Message as _;
    let Ok(fields) = crate::signal::direct::payload_fields(payload) else {
        return Ok(None);
    };
    if fields.iter().any(|f| !matches!(f, 46 | 35))
        || fields.iter().filter(|&&f| f == 46).count() != 1
    {
        return Ok(None);
    }
    let Some(reaction) = super::reactions::decode(payload) else {
        return Ok(None);
    };
    let Ok(envelope) = super::reactions::Envelope::decode(payload) else {
        return Ok(None);
    };
    let Some(key) = envelope.reaction.and_then(|r| r.key) else {
        return Ok(None);
    };
    let Some((target, by)) = own_direct_update_target(tx, chat, node, &key)? else {
        return Ok(None);
    };
    Ok(Some(SyncEvent::MessageUpdated(
        crate::model::message::MessageUpdate {
            key: target,
            change: crate::model::message::MessageChange::Reaction {
                by,
                emoji: reaction.emoji,
            },
            server_timestamp: stanza_timestamp(node),
        },
    )))
}

fn own_device_revoke(
    tx: &WriteTx<'_>,
    chat: &crate::model::jid::Jid,
    node: &Node,
    id: MessageId,
) -> Result<Option<SyncEvent>> {
    // 153.A00 builds the parent with envelope ownership, not BZb.key.fromMe.
    let key = super::reactions::Key {
        id: Some(id.as_str().to_owned()),
        remote_jid: Some(chat.to_string()),
        from_me: Some(true),
        participant: None,
    };
    let Some((target, by)) = own_direct_update_target(tx, chat, node, &key)? else {
        return Ok(None);
    };
    Ok(Some(SyncEvent::MessageUpdated(
        crate::model::message::MessageUpdate {
            key: target,
            change: crate::model::message::MessageChange::Revoked { by },
            server_timestamp: stanza_timestamp(node),
        },
    )))
}

fn own_device_edit(
    tx: &WriteTx<'_>,
    update_key: &[u8],
    chat: &crate::model::jid::Jid,
    node: &Node,
    edit: super::chat_settings::IncomingEdit,
    own: &[crate::model::jid::Jid],
) -> Result<Option<SyncEvent>> {
    let key = super::reactions::Key {
        id: Some(edit.target_id.as_str().to_owned()),
        remote_jid: Some(chat.to_string()),
        from_me: Some(true),
        participant: None,
    };
    let Some((target, _)) = own_direct_update_target(tx, chat, node, &key)? else {
        return Ok(None);
    };
    let poll_edit = poll_creation::valid(&edit.replacement);
    let mut checked_poll_parent = false;
    if poll_edit
        && (node.get_attr("edit").and_then(|v| v.as_text()) != Some("1")
            || node
                .get_attr("id")
                .and_then(|v| v.as_text())
                .is_none_or(|id| id == target.id.as_str() || MessageId::new(id).is_err())
            || super::abprops::property_value_in_write(tx, 0x6136)?.unwrap_or_default() < 2)
    {
        return Ok(Some(unsupported_event(update_key)));
    }
    let outbox = crate::outbox::Outbox::new("comparison-driver", crate::profile::Limits::default());
    let parent = if let Some(entry) = outbox.by_wire_id_in_write(tx, &target.id)? {
        if !authenticated_direct_chat(tx, chat, entry.intent.chat.jid())? {
            return Ok(None);
        }
        let kind = match &entry.intent.content {
            MessageContent::Text { .. } => Some(0),
            MessageContent::Media { reference, .. } => match reference.kind {
                crate::model::message::MediaKind::Image => Some(1),
                crate::model::message::MediaKind::Document => Some(9),
                // shortcut: video references collapse GIF/PTV types; resolve saved wire kind before using them.
                _ => None,
            },
            _ => None,
        };
        Some((entry.intent.content, kind))
    } else if let Some(record) = super::own_device::record_in(tx, chat, target.id.as_str())? {
        if let Some(saved) = record.saved {
            let wrapped = zeroize::Zeroizing::new(
                serde_json::from_value::<Vec<u8>>(saved["protobuf"].clone())
                    .map_err(|_| crate::Error::invalid("inbox", "invalid saved edit parent"))?,
            );
            let Some(plain) = super::own_device::payload(&wrapped, &record.chat) else {
                return Ok(None);
            };
            if poll_edit {
                let Some(time) = stanza_timestamp(node) else {
                    return Ok(Some(unsupported_event(update_key)));
                };
                if poll_creation::synchronized_edit(
                    &saved,
                    &record.chat,
                    &edit.replacement,
                    time.0,
                )?
                .is_none()
                {
                    return Ok(Some(unsupported_event(update_key)));
                }
                checked_poll_parent = true;
            }
            let parent_node = Node::new("message")
                .attr("from", record.chat.clone())
                .attr("id", target.id.as_str());
            let projected = project(
                record.key.as_bytes(),
                &parent_node,
                &plain,
                None,
                None,
                None,
                own,
            );
            match projected {
                SyncEvent::NewMessage(message) => {
                    let kind = matches!(message.content, MessageContent::Text { .. }).then_some(0);
                    Some((message.content, kind))
                }
                _ => {
                    #[cfg(feature = "experimental-registration-https")]
                    {
                        let kind = super::media::caption_fields(&plain)?.map(|labels| labels.kind);
                        super::media::event_content(tx, record.key.as_bytes(), &plain, false)?
                            .filter(|(_, expiration)| expiration.is_none())
                            .map(|(content, _)| (content, kind))
                    }
                    #[cfg(not(feature = "experimental-registration-https"))]
                    {
                        None
                    }
                }
            }
        } else {
            None
        }
    } else {
        // shortcut: unloaded edits require 153's orphan lifecycle before projection.
        return Ok(None);
    };
    let Some((mut parent, parent_kind)) = parent else {
        return Ok(None);
    };
    #[cfg(feature = "experimental-registration-https")]
    let media_caption = super::media::caption_fields(&edit.replacement)?
        .map(|labels| (labels.kind, labels.caption));
    #[cfg(not(feature = "experimental-registration-https"))]
    let media_caption: Option<(i32, Option<String>)> = None;
    let edited_media = if poll_edit {
        // 16C.A00 0b12..0b1c. Own edits bypass the ordinary peer edit window.
        if stanza_timestamp(node).is_none()
            || (!checked_poll_parent
                && !poll_creation::local_question_edit(&parent, &edit.replacement))
        {
            return Ok(Some(unsupported_event(update_key)));
        }
        None
    } else if let Some((edit_kind, new_caption)) = media_caption {
        let Some(parent_kind) = parent_kind else {
            return Ok(None);
        };
        if parent_kind != edit_kind && !(edit_kind == 3 && parent_kind == 13) {
            return Ok(Some(unsupported_event(update_key)));
        }
        if let MessageContent::Media { caption, .. } = &mut parent {
            *caption = new_caption;
            Some(parent)
        } else {
            return Ok(Some(unsupported_event(update_key)));
        }
    } else if matches!(parent, MessageContent::Text { .. }) {
        None
    } else {
        return Ok(Some(unsupported_event(update_key)));
    };
    let mut latest = None;
    // shortcut: scan committed own controls; index when large histories need faster edit ordering.
    let mut cursor = Some(b"received-own:".to_vec());
    'history: loop {
        let rows = tx.scan_after(Table::Checkpoints, 1, cursor.as_deref(), 256)?;
        let done = rows.len() < 256;
        cursor = rows.last().map(|(key, _)| key.clone());
        for (key, _) in rows {
            if !key.starts_with(b"received-own:") {
                break 'history;
            }
            let Some((saved_chat, _)) = std::str::from_utf8(&key)
                .ok()
                .and_then(|k| k.strip_prefix("received-own:"))
                .and_then(|k| k.rsplit_once(':'))
            else {
                continue;
            };
            let Ok(saved_chat) = crate::model::jid::Jid::parse(saved_chat) else {
                continue;
            };
            if !authenticated_direct_chat(tx, target.chat.jid(), &saved_chat)?
                || !tx
                    .get_json::<serde_json::Value>(Table::Inbox, &key, 1)?
                    .is_some_and(|marker| marker["kind"] == "message_updated")
            {
                continue;
            }
            let Some(saved) = tx.get_json::<serde_json::Value>(Table::Checkpoints, &key, 1)? else {
                continue;
            };
            let Ok(source) =
                serde_json::from_value::<crate::model::jid::Jid>(saved["source"].clone())
            else {
                continue;
            };
            if saved["status"] != "decrypted"
                || source.agent != 0
                || source.device == 0
                || !own.contains(&source.to_non_ad())
            {
                continue;
            }
            let Ok(wrapped) = serde_json::from_value::<Vec<u8>>(saved["protobuf"].clone()) else {
                continue;
            };
            let wrapped = zeroize::Zeroizing::new(wrapped);
            let Some(plain) = super::own_device::payload(&wrapped, &saved_chat) else {
                continue;
            };
            // 152.A00 rejects editing terminal/revoked parents before ordering.
            if super::chat_settings::decode_sender_revoke(&plain).as_ref() == Some(&target.id) {
                return Ok(Some(unsupported_event(update_key)));
            }
            if let Some(previous) = super::chat_settings::decode_edit(&plain)
                && previous.target_id == target.id
            {
                latest = Some(latest.map_or(previous.sender_timestamp, |old: i64| {
                    old.max(previous.sender_timestamp)
                }));
            }
        }
        if done {
            break;
        }
    }
    if latest.is_some_and(|previous| edit.sender_timestamp < previous) {
        return Ok(Some(unsupported_event(update_key)));
    }
    let content = if let Some(content) = edited_media {
        content
    } else {
        let projection = Node::new("message")
            .attr("from", chat.clone())
            .attr("id", target.id.as_str());
        let SyncEvent::NewMessage(message) = project(
            update_key,
            &projection,
            &edit.replacement,
            None,
            None,
            None,
            own,
        ) else {
            return Ok(None);
        };
        message.content
    };
    // 152.A00 bypasses peer property 2983 for authenticated fromMe edits.
    Ok(Some(SyncEvent::MessageUpdated(
        crate::model::message::MessageUpdate {
            key: target,
            change: crate::model::message::MessageChange::Edited(Box::new(content)),
            server_timestamp: stanza_timestamp(node),
        },
    )))
}

fn own_device_keep(
    tx: &WriteTx<'_>,
    chat: &crate::model::jid::Jid,
    node: &Node,
    payload: &[u8],
) -> Result<Option<SyncEvent>> {
    use prost::Message as _;
    let Ok(fields) = crate::signal::direct::payload_fields(payload) else {
        return Ok(None);
    };
    if fields.iter().any(|f| !matches!(f, 51 | 35))
        || fields.iter().filter(|&&f| f == 51).count() != 1
    {
        return Ok(None);
    }
    let Some(keep) = super::chat_settings::decode_keep(payload) else {
        return Ok(None);
    };
    let Ok(envelope) = super::chat_settings::Envelope::decode(payload) else {
        return Ok(None);
    };
    let Some(key) = envelope.keep_in_chat.and_then(|k| k.key) else {
        return Ok(None);
    };
    let Some((target, by)) = own_direct_update_target(tx, chat, node, &key)? else {
        return Ok(None);
    };
    Ok(Some(SyncEvent::MessageUpdated(
        crate::model::message::MessageUpdate {
            key: target,
            change: crate::model::message::MessageChange::KeepInChat {
                by,
                kept: keep.keep,
                sender_timestamp: keep.sender_timestamp,
                update_id: node
                    .get_attr("id")
                    .and_then(|v| v.as_text())
                    .and_then(|id| MessageId::new(id).ok()),
            },
            server_timestamp: stanza_timestamp(node),
        },
    )))
}

fn own_device_vote(
    tx: &WriteTx<'_>,
    chat: &crate::model::jid::Jid,
    node: &Node,
    payload: &[u8],
) -> Result<Option<SyncEvent>> {
    let Ok(fields) = crate::signal::direct::payload_fields(payload) else {
        return Ok(None);
    };
    if fields.iter().any(|f| !matches!(f, 50 | 35))
        || fields.iter().filter(|&&f| f == 50).count() != 1
    {
        return Ok(None);
    }
    let Some(mut vote) = super::polls::decode_vote(payload) else {
        return Ok(None);
    };
    let Some(reference) = vote_target::parse(payload) else {
        return Ok(None);
    };
    let key = &reference.key;
    if key.participant.as_ref().is_some_and(|p| !p.is_empty()) {
        return Ok(None);
    }
    // BoQ.A00 uses the envelope chat for ordinary direct keys.
    if !key
        .remote_jid
        .as_deref()
        .and_then(|s| crate::model::jid::Jid::parse(s).ok())
        .is_some_and(|j| {
            j.agent == 0
                && j.device == 0
                && j.kind == crate::model::jid::JidKind::Plain
                && matches!(
                    j.server,
                    crate::model::jid::Server::User | crate::model::jid::Server::Lid
                )
        })
    {
        return Ok(None);
    }
    let owns_parent = vote.poll_from_sender;
    // Clc.A02/BoQ.A00 retain fromMe for an own envelope; peer projection uses the opposite perspective.
    vote.poll_from_sender = !owns_parent;
    let parent = Node::new("message")
        .attr("from", chat.clone())
        .attr("id", vote.poll_id.as_str());
    let Some(context) = poll_context_for(tx, &parent, &vote, &reference.revision)? else {
        return Ok(None);
    };
    // Use the actual synchronized stanza clock, never the synthetic parent node.
    if !within_poll_deadline(node, context.end_time_ms) {
        return Ok(None);
    }
    let Some(account) =
        crate::session::AccountRecord::load_in_write(tx)?.filter(|a| a.is_registered())
    else {
        return Ok(None);
    };
    let Some(pn) = account
        .own_jid
        .filter(|j| j.agent == 0 && j.device == 0 && j.server == crate::model::jid::Server::User)
    else {
        return Ok(None);
    };
    let mut voters = vec![pn.to_non_ad()];
    if let Some(lid) = super::group_send::own_lid_in(tx)? {
        voters.push(lid);
    }
    let Some((voter, hashes)) = context.creators.iter().find_map(|creator| {
        voters.iter().find_map(|voter| {
            super::polls::decrypt_vote(&context.secret, &context.poll_id, creator, voter, &vote)
                .ok()
                .map(|hashes| (voter, hashes))
        })
    }) else {
        return Ok(None);
    };
    let target_chat = context.target_chat.as_ref().unwrap_or(chat);
    if !super::polls::valid_selection(&hashes, context.selectable_count) {
        return Ok(None);
    }
    let (selected, unresolved) = super::polls::resolve_options(&hashes, &context.options);
    Ok(Some(SyncEvent::MessageUpdated(
        crate::model::message::MessageUpdate {
            key: MessageKey {
                chat: ChatId::from_jid(target_chat)?,
                sender: if owns_parent {
                    None
                } else {
                    Some(DeviceAddress::from_jid(target_chat)?)
                },
                direction: if owns_parent {
                    Direction::Outgoing
                } else {
                    Direction::Incoming
                },
                id: vote.poll_id,
            },
            change: crate::model::message::MessageChange::PollVote {
                by: DeviceAddress::from_jid(voter)?,
                selected,
                unresolved,
            },
            server_timestamp: stanza_timestamp(node),
        },
    )))
}

pub(super) fn own_device_message(
    tx: &WriteTx<'_>,
    key: &[u8],
    chat: &crate::model::jid::Jid,
    node: &Node,
    payload: &[u8],
    own: &[crate::model::jid::Jid],
) -> Result<Option<SyncEvent>> {
    let Some(id) = node.get_attr("id").and_then(|v| v.as_text()) else {
        return Ok(None);
    };
    if let Some(id) = super::chat_settings::decode_sender_revoke(payload) {
        return own_device_revoke(tx, chat, node, id);
    }
    if let Some(edit) = super::chat_settings::decode_edit(payload) {
        return own_device_edit(tx, key, chat, node, edit, own);
    }
    if node.get_attr("edit").is_some() {
        return Ok(None);
    }
    let Ok(fields) = crate::signal::direct::payload_fields(payload) else {
        return Ok(None);
    };
    if fields.contains(&51) {
        return own_device_keep(tx, chat, node, payload);
    }
    if fields.contains(&46) {
        return own_device_reaction(tx, chat, node, payload);
    }
    if fields.contains(&50) {
        return own_device_vote(tx, chat, node, payload);
    }
    let mut projection = Node::new("message")
        .attr("from", chat.clone())
        .attr("id", id);
    if let Some(t) = node.get_attr("t") {
        projection = projection.attr("t", t.clone());
    }
    let projection_key = format!("received:{chat}:{id}");
    // Cf2.CR7 checks the authenticated envelope's direction for legacy flow versions.
    let content = if fields.contains(&98) {
        let Some(notice) = status_notification::decode(payload, &fields, Direction::Outgoing, own)
        else {
            return Ok(None);
        };
        Some((notice, None))
    } else if fields.contains(&105) || fields.contains(&107) || fields.contains(&110) {
        let Some(answer) = question::decode(
            projection_key.as_bytes(),
            &projection,
            payload,
            &fields,
            own,
            Direction::Outgoing,
        ) else {
            return Ok(None);
        };
        Some(answer)
    } else if fields.contains(&76) || fields.contains(&121) {
        let Some(actor) = super::receipts::jid(node, "from").map(|j| j.to_non_ad()) else {
            return Ok(None);
        };
        if !own.iter().any(|j| j.to_non_ad() == actor) {
            return Ok(None);
        }
        let Some((response, _)) = linked_content(tx, node, chat, &actor, payload, own)? else {
            return Ok(None);
        };
        Some((response, None))
    } else if fields.contains(&48) {
        let Some(reply) = selection::decode(
            projection_key.as_bytes(),
            &projection,
            payload,
            &fields,
            own,
            Direction::Outgoing,
        ) else {
            return Ok(None);
        };
        Some(reply)
    } else {
        None
    };
    let projected = project(
        projection_key.as_bytes(),
        &projection,
        payload,
        content,
        None,
        None,
        own,
    );
    #[cfg(feature = "experimental-registration-https")]
    let projected = if matches!(projected, SyncEvent::UnsupportedMessage(_)) {
        match quoted_media_content(
            tx,
            key,
            (projection_key.as_bytes(), &projection),
            payload,
            own,
        ) {
            Ok(Some(content)) => event_with_content(
                projection_key.as_bytes(),
                &projection,
                payload,
                Some(content),
                own,
            ),
            Ok(None) | Err(crate::Error::InvalidInput { .. }) => projected,
            Err(error) => return Err(error),
        }
    } else {
        projected
    };
    #[cfg(not(feature = "experimental-registration-https"))]
    let _ = (tx, key);
    let SyncEvent::NewMessage(mut message) = projected else {
        return Ok(None);
    };
    #[cfg(feature = "experimental-registration-https")]
    if let Some(actor) = super::receipts::jid(node, "from").map(|j| j.to_non_ad())
        && own.iter().any(|j| j.to_non_ad() == actor)
    {
        album::attach(tx, chat, &actor, &mut message, payload, own, true)?;
    }
    message.key.direction = Direction::Outgoing;
    message.key.sender = None;
    status_quote::apply_policy(tx, &mut message, payload, own)?;
    status_notification::enrich(tx, &mut message.content)?;
    status_context::apply_audience(tx, message.status_context.as_deref_mut())?;
    if let MessageContent::LocationRequestCancelled(c) = &mut message.content {
        location_request::resolve(c, &message.key.chat, message.key.direction);
        location_request::link(tx, &mut message)?;
    }
    Ok(Some(SyncEvent::NewMessage(message)))
}

/// Must be called in the ratchet/inbox write transaction, or on an already
/// authenticated historical record using its original saved route. Marker and
/// event commit together, so crashes cannot lose the event or emit it twice.
pub(super) fn publish(
    tx: &mut WriteTx<'_>,
    key: &[u8],
    node: &Node,
    payload: &[u8],
) -> Result<bool> {
    if tx
        .get_json::<serde_json::Value>(Table::Inbox, key, 1)?
        .is_some_and(|marker| {
            matches!(
                marker["rejection"].as_str(),
                Some("sender_revoke_too_old" | "status_revoked_before_arrival")
            )
        })
    {
        return Ok(false);
    }
    let poll = poll_context(tx, node, payload)?;
    let own = super::inbox::own_identities_in(tx)?;
    let mut revoke_too_old = false;
    let reference_target = if super::inbox::group_sender(node).is_some() {
        // An already-published update remains historical evidence. A later
        // uncertain parent must not make its authenticated redelivery fail.
        let projected = tx
            .get_json::<serde_json::Value>(Table::Inbox, key, 1)?
            .is_some_and(|marker| marker["kind"] == "message_updated");
        if projected {
            None
        } else {
            group_update_target(tx, node, payload, &own)?
        }
    } else if direct_sender_revoke_route(node)
        && let Some(id) = super::chat_settings::decode_sender_revoke(payload)
    {
        let already_updated = tx
            .get_json::<serde_json::Value>(Table::Inbox, key, 1)?
            .is_some_and(|marker| marker["kind"] == "message_updated");
        if already_updated {
            None
        } else {
            let parent = direct_parent(tx, node, id)?;
            if let Some(parent) = &parent {
                revoke_too_old =
                    sender_revoke_too_old(parent.server_timestamp, stanza_timestamp(node));
            }
            parent.map(|parent| parent.key)
        }
    } else {
        direct_reaction_target(tx, node, payload)?
    };
    // A reaction whose key names `status@broadcast` is a like on a status,
    // which belongs with the viewer records rather than only in the event
    // journal. Recording it writes nothing outward.
    if let Some(like) = super::status_receipts::like_from_payload(payload, node) {
        super::status_receipts::record_like_in(tx, &like)?;
    }
    let mut poll_revision = None;
    let peer_edit = if revoke_too_old {
        None
    } else {
        peer_edit_event(tx, key, node, payload, &own, &mut poll_revision)?
    };
    let response = if crate::signal::direct::payload_fields(payload)
        .is_ok_and(|f| f.contains(&76) || f.contains(&121))
        && node.get_attr("edit").is_none()
    {
        let route = super::inbox::group_sender(node)
            .or_else(|| super::inbox::session_sender(node).map(|j| (j.clone(), j)));
        if let Some((chat, actor)) = route {
            linked_content(tx, node, &chat, &actor.to_non_ad(), payload, &own)?
        } else {
            None
        }
    } else {
        None
    };
    let (response, proposal_parent) = response.unzip();
    let (revocation, revoked_id) = status_revoke::project(tx, node, payload)?.unzip();
    let projected = if let Some(event) = revocation.or(peer_edit) {
        event
    } else if revoke_too_old {
        unsupported_event(key)
    } else if let Some((chat, actor)) = super::inbox::group_sender(node)
        && context::root(payload) == Some(50)
    {
        group_vote::project(tx, node, payload, &chat, &actor, &own)?
            .unwrap_or_else(|| unsupported_event(key))
    } else {
        project(
            key,
            node,
            payload,
            response.map(|c| (c, None)),
            poll.as_ref(),
            reference_target.as_ref(),
            &own,
        )
    };
    #[cfg(feature = "experimental-registration-https")]
    let projected = if !revoke_too_old && matches!(projected, SyncEvent::UnsupportedMessage(_)) {
        match quoted_media_content(tx, key, (key, node), payload, &own) {
            Ok(Some(content)) => event_with_content(key, node, payload, Some(content), &own),
            // Invalid/unsupported media stays an opaque event; it must not block
            // durable storage and acknowledgement of an authenticated message.
            Ok(None) | Err(crate::Error::InvalidInput { .. }) => projected,
            Err(error) => return Err(error),
        }
    } else {
        projected
    };
    #[cfg(feature = "experimental-registration-https")]
    let projected = {
        let mut event = projected;
        if let SyncEvent::NewMessage(m) = &mut event
            && let Some((chat, actor)) = super::inbox::group_sender(node)
                .or_else(|| super::inbox::session_sender(node).map(|j| (j.clone(), j)))
        {
            album::attach(tx, &chat, &actor.to_non_ad(), m, payload, &own, false)?;
        }
        event
    };
    if let Some(marker) = tx.get_json::<serde_json::Value>(Table::Inbox, key, 1)? {
        if !matches!(
            projected,
            SyncEvent::NewMessage(_)
                | SyncEvent::MessageUpdated(_)
                | SyncEvent::GroupHistoryNotice { .. }
        ) {
            return Ok(false);
        }
        let was_unsupported = if let Some(kind) = marker["kind"].as_str() {
            kind == "unsupported_message"
        } else {
            // Older projection markers did not retain kind. Only upgrade when
            // the actual journal proves this was an unsupported placeholder.
            let batch = tx.read_events(
                &crate::store::ConsumerId::new("projection-migration")?,
                crate::model::ids::EventCursor::START,
                4096,
            )?;
            batch.events.iter().any(|e| {
                serde_json::to_value(e.event_id).ok().as_ref() == Some(&marker["event_id"])
                    && matches!(e.event, SyncEvent::UnsupportedMessage(_))
            })
        };
        if !was_unsupported {
            return Ok(false);
        }
    }
    let revoked_before_arrival = match &projected {
        SyncEvent::NewMessage(message) if matches!(&message.key.chat,ChatId::Broadcast(b) if b.is_status()) => {
            status_revoke::precedes(tx, node, &message.key.id)?
        }
        SyncEvent::UnsupportedMessage(_) => {
            status_revoke::remember_missing(tx, node, payload)?;
            false
        }
        _ => false,
    };
    let mut projected = if revoked_before_arrival {
        unsupported_event(key)
    } else {
        projected
    };
    if let SyncEvent::NewMessage(message) = &mut projected {
        location_request::link(tx, message)?;
        vote_target::remember_original(tx, key, message, payload)?;
        status_quote::apply_policy(tx, message, payload, &own)?;
        status_notification::enrich(tx, &mut message.content)?;
        status_context::apply_audience(tx, message.status_context.as_deref_mut())?;
    }
    if let Some(edit) = poll_revision
        && matches!(&projected, SyncEvent::MessageUpdated(update) if matches!(&update.change,crate::model::message::MessageChange::Edited(content) if matches!(content.as_ref(),MessageContent::Poll{..}|MessageContent::AndroidPoll{..})))
        && !edit.apply(tx)?
    {
        projected = unsupported_event(key);
    }
    crate::store::poll::record_ballot(tx, &projected, payload, false)?;
    let envelope = tx.append_event(projected)?;
    if let Some(id) = revoked_id {
        tx.put_json(
            Table::Checkpoints,
            &super::status_receipts::revoked_key(id),
            1,
            &true,
        )?;
    }
    if let Some(parent) = proposal_parent.flatten() {
        crate::store::poll::PollCheckpoint::accept_inbox(
            tx,
            &envelope,
            &parent.poll,
            &parent.removed,
        )?;
    }
    let mut marker = serde_json::json!({"event_id":envelope.event_id,"kind":envelope.event.kind()});
    if revoked_before_arrival {
        marker["rejection"] = "status_revoked_before_arrival".into();
    }
    if revoke_too_old {
        marker["rejection"] = "sender_revoke_too_old".into();
    }
    tx.put_json(Table::Inbox, key, 1, &marker)?;
    Ok(true)
}

/// Backfill only from a previously authenticated record's original capture.
/// Never trust a redelivery's replacement sender mapping or copy consumed media.
pub(super) fn restore(
    store: &crate::store::ProtocolStore,
    key: &[u8],
    saved: &serde_json::Value,
) -> Result<bool> {
    if saved["status"] != "decrypted" {
        return Ok(false);
    }
    let owner = store.read(|tx| {
        let account = crate::session::AccountRecord::load(tx)?;
        super::account_authority::fingerprint(tx.generation(), account.as_ref())
    })?;
    restore_for_owner(store, key, saved, owner)
}

// Preserve this invocation's account context; historical record ownership is
// separate and must never be invented from whichever account is current now.
struct BackfillCapture {
    key: Vec<u8>,
    wire: Vec<u8>,
}
impl BackfillCapture {
    fn check_in(&self, tx: &WriteTx<'_>) -> Result<()> {
        let current: Option<Vec<u8>> = tx.get_json(Table::Checkpoints, &self.key, 1)?;
        if current.as_deref() != Some(self.wire.as_slice()) {
            return Err(crate::Error::invalid(
                "inbox",
                "capture changed during event backfill",
            ));
        }
        Ok(())
    }
}

fn restore_for_owner(
    store: &crate::store::ProtocolStore,
    key: &[u8],
    saved: &serde_json::Value,
    owner: [u8; 32],
) -> Result<bool> {
    let mut capture_source = None;
    let wire: Option<Vec<u8>> = if !saved["route"].is_null() {
        serde_json::from_value(saved["route"].clone()).ok()
    } else if let Ok(capture) = serde_json::from_value::<Vec<u8>>(saved["capture"].clone()) {
        let wire: Option<Vec<u8>> =
            store.read(|tx| tx.get_json(Table::Checkpoints, &capture, 1))?;
        if let Some(wire) = &wire {
            capture_source = Some(BackfillCapture {
                key: capture,
                wire: wire.clone(),
            });
        }
        wire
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
    // Group/broadcast rows are keyed by their chat, not the participant's
    // direct-session selector. The direct-only check silently skipped their
    // authenticated historical captures, including field-102 history notices.
    let Some(sender) = super::inbox::sender_key_chat(&node)
        .map(|(chat, _)| chat)
        .or_else(|| super::inbox::sender_for_record(key, &node))
    else {
        return Ok(false);
    };
    let Some(id) = node.get_attr("id").and_then(|v| v.as_text()) else {
        return Ok(false);
    };
    let matches = if sender.server == crate::model::jid::Server::Group {
        super::group_inbox::matches(key, &node)
    } else {
        format!("received:{sender}:{id}").as_bytes() == key
    };
    if node.description != "message" || !matches {
        return Err(crate::Error::invalid(
            "inbox",
            "saved capture does not match authenticated record",
        ));
    }
    let payload: zeroize::Zeroizing<Vec<u8>> = serde_json::from_value(saved["protobuf"].clone())
        .map_err(|_| crate::Error::invalid("inbox", "invalid saved authenticated payload"))?;
    store.write(|tx| {
        BackfillProjection {
            key,
            saved,
            node: &node,
            sender: &sender,
            payload: &payload,
            owner,
            capture: capture_source.as_ref(),
        }
        .commit(tx)
    })
}

struct BackfillProjection<'a> {
    key: &'a [u8],
    saved: &'a serde_json::Value,
    node: &'a Node,
    sender: &'a crate::model::jid::Jid,
    payload: &'a [u8],
    owner: [u8; 32],
    capture: Option<&'a BackfillCapture>,
}
impl BackfillProjection<'_> {
    fn commit(self, tx: &mut WriteTx<'_>) -> Result<bool> {
        let Self {
            key,
            saved,
            node,
            sender,
            payload,
            owner,
            capture,
        } = self;
        let account = crate::session::AccountRecord::load_in_write(tx)?;
        if super::account_authority::fingerprint(tx.generation(), account.as_ref())? != owner {
            return Err(crate::Error::invalid(
                "inbox",
                "account changed during event backfill",
            ));
        }
        let current: Option<serde_json::Value> = tx.get_json(Table::Checkpoints, key, 1)?;
        if current.as_ref() != Some(saved) {
            return Err(crate::Error::invalid(
                "inbox",
                "record changed during event backfill",
            ));
        }
        if let Some(capture) = capture {
            capture.check_in(tx)?;
        }
        if let Some(from) = super::receipts::jid(node, "from")
            && from.server == crate::model::jid::Server::Lid
            && let Some(phone) = super::inbox::authenticated_phone_alias(node, sender)
        {
            let mapping = format!("authenticated-lid:{}", from.to_non_ad());
            let old: Option<crate::model::jid::Jid> =
                tx.get_json(Table::Checkpoints, mapping.as_bytes(), 1)?;
            if old.as_ref().is_some_and(|v| v != &phone) {
                return Err(crate::Error::invalid(
                    "inbox",
                    "authenticated LID mapping changed",
                ));
            }
            tx.put_json(Table::Checkpoints, mapping.as_bytes(), 1, &phone)?;
        }
        publish(tx, key, node, payload)
    }
}

type LinkedContent = (MessageContent, Option<poll_add::ProposalParent>);

fn linked_content(
    tx: &WriteTx<'_>,
    node: &Node,
    chat: &crate::model::jid::Jid,
    actor: &crate::model::jid::Jid,
    payload: &[u8],
    own: &[crate::model::jid::Jid],
) -> Result<Option<LinkedContent>> {
    if crate::signal::direct::payload_fields(payload).is_ok_and(|f| f.contains(&121)) {
        Ok(poll_add::resolve(tx, node, chat, actor, payload, own)?.map(|(c, p)| (c, Some(p))))
    } else {
        Ok(rsvp::resolve(tx, chat, actor, payload, own)?.map(|c| (c, None)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Error,
        model::ids::{AccountId, EventCursor},
        store::{ConsumerId, MasterKey, OpenOptions, ProtocolStore, StaticKeySource},
    };
    #[test]
    fn peer_edit_applies_only_inside_the_settled_window() {
        use crate::transport::{abprops, actions};
        let peer = crate::model::jid::Jid::parse("15551234567@s.whatsapp.net").unwrap();
        let parent = Node::new("message")
            .attr("from", peer.clone())
            .attr("id", "PEER-PARENT")
            .attr("t", "1000");
        let encode = |node: &Node| {
            crate::binary::Encoder::new(crate::binary::TokenDictionary::comparison_2_26_37_71())
                .encode(node)
                .unwrap()
        };
        // Independent ProtocolMessage bytes: key.id=3, type=14, editedMessage=14.
        let mut target = Vec::new();
        prost::encoding::string::encode(3, &"PEER-PARENT".to_owned(), &mut target);
        let mut protocol = Vec::new();
        prost::encoding::bytes::encode(1, &target, &mut protocol);
        protocol.extend_from_slice(b"\x10\x0e");
        prost::encoding::bytes::encode(14, &b"\x0a\x06edited".to_vec(), &mut protocol);
        let mut payload = Vec::new();
        prost::encoding::bytes::encode(12, &protocol, &mut payload);
        let edit = |t: &str| {
            Node::new("message")
                .attr("from", peer.clone())
                .attr("id", "PEER-EDIT")
                .attr("t", t)
                .attr("edit", "1")
        };
        let dir = tempfile::tempdir().unwrap();
        let store = ProtocolStore::open(OpenOptions {
            path: dir.path().join("peer-edit.redb"),
            account_id: AccountId::new("peer-edit").unwrap(),
            create: true,
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([5; 32]))),
        })
        .unwrap();
        let key = b"received:15551234567@s.whatsapp.net:PEER-EDIT";
        store
            .write(|tx| {
                tx.put_json(
                    Table::Checkpoints,
                    b"received:15551234567@s.whatsapp.net:PEER-PARENT",
                    1,
                    &serde_json::json!({
                        "status": "decrypted",
                        "route": encode(&parent),
                        "protobuf": [1, 2, 3]
                    }),
                )
            })
            .unwrap();
        let publish_edit =
            |node: &Node| store.write(|tx| publish(tx, key, node, &payload)).unwrap();
        // No settled property 2983: no invented default, the edit is not applied.
        assert!(publish_edit(&edit("1060")));
        let events = store
            .read(|tx| {
                tx.read_events(
                    &ConsumerId::new("peer-edit").unwrap(),
                    EventCursor::START,
                    10,
                )
            })
            .unwrap();
        assert!(matches!(
            events.events.last().unwrap().event,
            SyncEvent::UnsupportedMessage(_)
        ));
        // The server returns the window in seconds.
        let action = abprops::queue(&store).unwrap();
        actions::reserve_pending(&store).unwrap();
        actions::record_reply(
            &store,
            &Node::new("iq")
                .attr("id", action.as_str())
                .attr("type", "result")
                .children(vec![Node::new("props").attr("hash", "h").children(vec![
                        Node::new("prop")
                            .attr("config_code", "2983")
                            .attr("config_value", "60"),
                    ])]),
        )
        .unwrap();
        let republished = |node: &Node| {
            store
                .write(|tx| {
                    tx.delete(Table::Inbox, key)?;
                    tx.delete(Table::Checkpoints, key)?;
                    publish(tx, key, node, &payload)
                })
                .unwrap()
        };
        // Exactly the window boundary applies.
        assert!(republished(&edit("1060")));
        let events = store
            .read(|tx| {
                tx.read_events(
                    &ConsumerId::new("peer-edit").unwrap(),
                    EventCursor::START,
                    10,
                )
            })
            .unwrap();
        let SyncEvent::MessageUpdated(update) = &events.events.last().unwrap().event else {
            panic!("peer edit not applied inside the window")
        };
        assert_eq!(update.key.id.as_str(), "PEER-PARENT");
        assert_eq!(update.key.chat.jid(), &peer);
        assert_eq!(update.key.direction, Direction::Incoming);
        assert!(matches!(
            &update.change,
            crate::model::message::MessageChange::Edited(content)
                if matches!(&**content, MessageContent::Text { body, .. } if body == "edited")
        ));
        // One second past the window is refused like 152.A00.
        assert!(republished(&edit("1061")));
        let events = store
            .read(|tx| {
                tx.read_events(
                    &ConsumerId::new("peer-edit").unwrap(),
                    EventCursor::START,
                    20,
                )
            })
            .unwrap();
        assert!(matches!(
            events.events.last().unwrap().event,
            SyncEvent::UnsupportedMessage(_)
        ));
        // A missing parent is never applied even inside the window.
        store
            .write(|tx| {
                tx.delete(
                    Table::Checkpoints,
                    b"received:15551234567@s.whatsapp.net:PEER-PARENT",
                )?;
                tx.delete(Table::Inbox, key)?;
                tx.delete(Table::Checkpoints, key)
            })
            .unwrap();
        assert!(publish_edit(&edit("1060")));
        let events = store
            .read(|tx| {
                tx.read_events(
                    &ConsumerId::new("peer-edit").unwrap(),
                    EventCursor::START,
                    30,
                )
            })
            .unwrap();
        assert!(matches!(
            events.events.last().unwrap().event,
            SyncEvent::UnsupportedMessage(_)
        ));
    }

    #[test]
    fn backfill_capture_replacement_rolls_back_actual_publication_after_reopen() {
        for change in ["same", "replaced", "removed", "corrupt"] {
            let dir = tempfile::tempdir().unwrap();
            let options = || OpenOptions {
                path: dir.path().join("backfill-capture.redb"),
                account_id: AccountId::new("test").unwrap(),
                create: true,
                key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                    [3; 32],
                ))),
            };
            let store = ProtocolStore::open(options()).unwrap();
            let node =
                group_node().children(vec![Node::new("meta").attr("appdata", "group_history")]);
            let encode = |node: &Node| {
                crate::binary::Encoder::new(crate::binary::TokenDictionary::comparison_2_26_37_71())
                    .encode(node)
                    .unwrap()
            };
            let wire = encode(&node);
            let capture = BackfillCapture {
                key: b"capture-fixture".to_vec(),
                wire: wire.clone(),
            };
            let payload = b"\xb2\x06\x0d\x12\x0b\x0a\x051@lid\x10\x0a\x18\x02";
            let key = b"received:120363000000000001@g.us:fixture";
            let sender = crate::model::jid::Jid::parse("120363000000000001@g.us").unwrap();
            let saved =
                serde_json::json!({"status":"decrypted","capture":capture.key,"protobuf":payload});
            store
                .write(|tx| {
                    tx.put_json(Table::Checkpoints, key, 1, &saved)?;
                    tx.put_json(Table::Checkpoints, &capture.key, 1, &wire)
                })
                .unwrap();
            let owner =
                super::super::account_authority::fingerprint(store.generation(), None).unwrap();
            store
                .write(|tx| match change {
                    "replaced" => tx.put_json(
                        Table::Checkpoints,
                        &capture.key,
                        1,
                        &encode(&node.clone().attr("t", "456")),
                    ),
                    "removed" => tx.delete(Table::Checkpoints, &capture.key).map(|_| ()),
                    "corrupt" => tx.put(Table::Checkpoints, &capture.key, 1, b"not-json"),
                    _ => Ok(()),
                })
                .unwrap();
            drop(store);
            let store = ProtocolStore::open(options()).unwrap();
            let before = store
                .read(|tx| {
                    Ok((
                        tx.scan(Table::Checkpoints, 1, 100)?,
                        tx.scan(Table::Inbox, 1, 100)?,
                        tx.journal_head()?,
                    ))
                })
                .unwrap();
            let result = store.write(|tx| {
                BackfillProjection {
                    key,
                    saved: &saved,
                    node: &node,
                    sender: &sender,
                    payload,
                    owner,
                    capture: Some(&capture),
                }
                .commit(tx)
            });
            if change == "same" {
                assert!(result.unwrap());
                assert!(!restore(&store, key, &saved).unwrap());
                let events = store
                    .read_events(&ConsumerId::new("capture").unwrap(), EventCursor::START, 10)
                    .unwrap();
                assert_eq!(events.events.len(), 1);
                assert_eq!(events.events[0].event.kind(), "group_history_notice");
            } else {
                assert!(result.is_err());
                assert_eq!(
                    store
                        .read(|tx| Ok((
                            tx.scan(Table::Checkpoints, 1, 100)?,
                            tx.scan(Table::Inbox, 1, 100)?,
                            tx.journal_head()?
                        )))
                        .unwrap(),
                    before
                );
            }
        }
    }
    #[test]
    fn historical_projection_refuses_account_change_without_touching_events_after_reopen() {
        use crate::session::{AccountRecord, RegistrationStatus};
        for change in ["same", "observation", "jid", "logout", "registration-id"] {
            let dir = tempfile::tempdir().unwrap();
            let options = || OpenOptions {
                path: dir.path().join("backfill-owner.redb"),
                account_id: AccountId::new("test").unwrap(),
                create: true,
                key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                    [3; 32],
                ))),
            };
            let store = ProtocolStore::open(options()).unwrap();
            let original = AccountRecord {
                generation: store.generation(),
                registration: RegistrationStatus::Registered,
                own_jid: Some(crate::model::jid::Jid::parse("100@s.whatsapp.net").unwrap()),
                ..Default::default()
            };
            let payload = b"\xb2\x06\x0d\x12\x0b\x0a\x051@lid\x10\x0a\x18\x02".to_vec();
            let node =
                group_node().children(vec![Node::new("meta").attr("appdata", "group_history")]);
            let route = crate::binary::Encoder::new(
                crate::binary::TokenDictionary::comparison_2_26_37_71(),
            )
            .encode(&node)
            .unwrap();
            let key = b"received:120363000000000001@g.us:fixture";
            let saved = serde_json::json!({"status":"decrypted","route":route,"protobuf":payload});
            store
                .write(|tx| {
                    original.save(tx)?;
                    tx.put_json(Table::Checkpoints, key, 1, &saved)
                })
                .unwrap();
            let owner =
                super::super::account_authority::fingerprint(store.generation(), Some(&original))
                    .unwrap();
            let mut replacement = original.clone();
            match change {
                "observation" => replacement.last_authenticated_at = Some(Timestamp(123)),
                "jid" => {
                    replacement.own_jid =
                        Some(crate::model::jid::Jid::parse("200@s.whatsapp.net").unwrap())
                }
                "logout" => replacement.registration = RegistrationStatus::Unregistered,
                "registration-id" => replacement.signal_registration_id = Some(42),
                _ => {}
            }
            store.write(|tx| replacement.save(tx)).unwrap();
            drop(store);
            let store = ProtocolStore::open(options()).unwrap();
            let snapshot = |store: &ProtocolStore| {
                store
                    .read(|tx| {
                        Ok((
                            [
                                Table::Checkpoints,
                                Table::Inbox,
                                Table::SignalSessions,
                                Table::PeerIdentities,
                            ]
                            .iter()
                            .map(|table| tx.scan(*table, 1, 100))
                            .collect::<Result<Vec<_>>>()?,
                            tx.journal_head()?,
                        ))
                    })
                    .unwrap()
            };
            let before = snapshot(&store);
            let result = restore_for_owner(&store, key, &saved, owner);
            if matches!(change, "same" | "observation") {
                assert!(result.unwrap());
                assert!(!restore_for_owner(&store, key, &saved, owner).unwrap());
                let events = store
                    .read_events(
                        &ConsumerId::new("backfill").unwrap(),
                        EventCursor::START,
                        10,
                    )
                    .unwrap();
                assert_eq!(events.events.len(), 1);
                assert_eq!(events.events[0].event.kind(), "group_history_notice");
            } else {
                assert!(
                    matches!(result,Err(Error::InvalidInput { field:"inbox",reason }) if reason == "account changed during event backfill")
                );
                assert_eq!(snapshot(&store), before);
            }
        }
    }
    pub(super) fn node() -> Node {
        Node::new("message")
            .attr("from", "15555550100@s.whatsapp.net")
            .attr("id", "fixture")
            .attr("t", "123")
    }
    pub(super) fn group_node() -> Node {
        Node::new("message")
            .attr("from", "120363000000000001@g.us")
            .attr("participant", "15555550100@s.whatsapp.net")
            .attr("id", "fixture")
            .attr("t", "123")
    }
    #[test]
    fn ordinary_sender_revoke_uses_envelope_ownership_not_embedded_flag_or_remote() {
        // BZc.12 -> BZb {key: {id: abc}, type: REVOKE (present zero)}.
        let literal = hex::decode("62090a051a036162631000").unwrap();
        for embedded_flag in [None, Some(false), Some(true)] {
            let mut envelope = <super::super::chat_settings::Envelope as prost::Message>::decode(
                literal.as_slice(),
            )
            .unwrap();
            let parent = envelope.protocol.as_mut().unwrap().key.as_mut().unwrap();
            parent.from_me = embedded_flag;
            parent.remote_jid = Some("status@broadcast".into());
            let payload = prost::Message::encode_to_vec(&envelope);
            let input = node().attr("edit", "7");
            let SyncEvent::MessageUpdated(update) = event(b"fixture", &input, &payload) else {
                panic!("ordinary sender revoke missing")
            };
            assert_eq!(update.key.id.as_str(), "abc");
            assert_eq!(update.key.direction, Direction::Incoming);
            assert_eq!(
                update.key.sender.as_ref().unwrap().to_jid(),
                super::super::receipts::jid(&input, "from").unwrap()
            );
            assert_eq!(update.server_timestamp, Some(Timestamp(123000)));
            assert!(
                matches!(update.change, crate::model::message::MessageChange::Revoked {by} if by.to_jid()==super::super::receipts::jid(&input,"from").unwrap())
            );
            for unsupported in [
                input.clone().attr("edit", "8"),
                input.clone().attr("edit", "4"),
                input.clone().attr("edit", "0"),
                group_node(),
                input.clone().attr("recipient", "12345@lid"),
            ] {
                assert!(matches!(
                    event(b"fixture", &unsupported, &payload),
                    SyncEvent::UnsupportedMessage(_)
                ));
            }
            envelope
                .protocol
                .as_mut()
                .unwrap()
                .key
                .as_mut()
                .unwrap()
                .participant = Some("12345@lid".into());
            assert!(matches!(
                event(
                    b"fixture",
                    &input,
                    &prost::Message::encode_to_vec(&envelope)
                ),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
        for hex in [
            "62070a051a03616263",
            "620b0a051a036162631000100e",
            "62090a051a036162631020",
        ] {
            // Missing type, unknown/last type and unschedule must not become revokes.
            assert!(matches!(
                event(b"fixture", &node(), &hex::decode(hex).unwrap()),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
    }

    #[test]
    fn sender_revoke_edit_parser_matches_native_non_admin_values() {
        for edit in [
            None,
            Some(""),
            Some("7"),
            Some("+007"),
            Some("٧"),
            Some("1"),
            Some("2"),
            Some("3"),
            Some("8"),
            Some("0"),
            Some("4"),
            Some(" 7"),
            Some("2147483655"),
            Some("-7"),
        ] {
            let mut input = node();
            if let Some(edit) = edit {
                input = input.attr("edit", edit);
            }
            assert_eq!(
                super::super::chat_settings::sender_revoke_edit(&input),
                matches!(edit, None | Some("" | "7" | "+007" | "٧" | "1" | "2" | "3")),
                "{edit:?}"
            );
        }
    }

    #[test]
    fn sender_revoke_window_matches_java_signed_long_boundaries_without_guessing_missing_time() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../fixtures/prekeys/2.26.37.71-sender-revoke-window-oracle.json"
        ))
        .unwrap();
        for case in fixture["cases"].as_array().unwrap() {
            assert_eq!(
                sender_revoke_too_old(
                    Some(Timestamp(case["parent_ms"].as_i64().unwrap())),
                    Some(Timestamp(case["update_ms"].as_i64().unwrap()))
                ),
                case["too_old"].as_bool().unwrap(),
                "{case}"
            );
        }
        assert!(!sender_revoke_too_old(None, Some(Timestamp(i64::MAX))));
        assert!(!sender_revoke_too_old(Some(Timestamp(i64::MIN)), None));
        assert!(!sender_revoke_too_old(None, None));
    }

    #[test]
    fn peer_sender_revoke_ignores_native_expired_window_without_rewriting_parent_or_history() {
        use crate::model::jid::Jid;
        for saved_status in ["decrypted", "consumed"] {
            for legacy in [false, true] {
                for (parent_t, update_t, rejected) in [
                    (Some("1"), Some("259201"), false),
                    (Some("1"), Some("259202"), true),
                    (Some("1"), Some("٢٥٩٢٠٢"), true),
                    (Some("1"), Some("0"), false),
                    (Some("1"), None, false),
                    (None, Some("259202"), false),
                    (Some("invalid"), Some("259202"), false),
                    (Some("1"), Some("259202 "), false),
                    (Some("9223372036854776"), Some("9223372036854775"), false),
                ] {
                    let dir = tempfile::tempdir().unwrap();
                    let store = ProtocolStore::open(OpenOptions {
                        path: dir.path().join("age.redb"),
                        account_id: AccountId::new("age").unwrap(),
                        key_source: std::sync::Arc::new(StaticKeySource::new(
                            MasterKey::from_bytes([7; 32]),
                        )),
                        create: true,
                    })
                    .unwrap();
                    let lid = Jid::parse("12345@lid").unwrap();
                    let pn = Jid::parse("15555550100@s.whatsapp.net").unwrap();
                    let mut original = Node::new("message")
                        .attr("from", lid.clone())
                        .attr("id", "abc");
                    if legacy {
                        original = original.attr("sender_pn", pn.clone());
                    }
                    if let Some(t) = parent_t {
                        original = original.attr("t", t);
                    }
                    let wire = crate::binary::Encoder::new(
                        crate::binary::TokenDictionary::comparison_2_26_37_71(),
                    )
                    .encode(&original)
                    .unwrap();
                    let parent_key = format!("received:{}:abc", if legacy { &pn } else { &lid });
                    let parent = serde_json::json!({"status":saved_status,"route":wire,"protobuf":if saved_status=="consumed" {serde_json::Value::Null} else {serde_json::json!([10,5,104,101,108,108,111])},"received_at":9223372036854775807i64});
                    store
                        .write(|tx| {
                            tx.put_json(Table::Checkpoints, parent_key.as_bytes(), 1, &parent)?;
                            if legacy {
                                tx.put_json(
                                    Table::Checkpoints,
                                    b"authenticated-lid:12345@lid",
                                    1,
                                    &pn,
                                )?;
                            }
                            Ok(())
                        })
                        .unwrap();
                    let mut input = Node::new("message")
                        .attr("from", lid.clone())
                        .attr("id", "revoke")
                        .attr("edit", "7");
                    if let Some(t) = update_t {
                        input = input.attr("t", t);
                    }
                    let payload = hex::decode("62090a051a036162631000").unwrap();
                    assert!(
                        store
                            .write(|tx| publish(tx, b"received:12345@lid:revoke", &input, &payload))
                            .unwrap()
                    );
                    let events = store
                        .read(|tx| tx.read_events(&ConsumerId::new("age")?, EventCursor::START, 10))
                        .unwrap();
                    assert_eq!(
                        matches!(events.events[0].event, SyncEvent::UnsupportedMessage(_)),
                        rejected,
                        "{saved_status}/{legacy}/{parent_t:?}/{update_t:?}"
                    );
                    if !rejected {
                        assert!(
                            matches!(&events.events[0].event,SyncEvent::MessageUpdated(u) if matches!(u.change,crate::model::message::MessageChange::Revoked {..}))
                        );
                    }
                    assert_eq!(
                        store
                            .read(|tx| tx.get_json::<serde_json::Value>(
                                Table::Checkpoints,
                                parent_key.as_bytes(),
                                1
                            ))
                            .unwrap()
                            .unwrap(),
                        parent
                    );
                    let head = store.journal_head().unwrap();
                    assert!(
                        !store
                            .write(|tx| publish(tx, b"received:12345@lid:revoke", &input, &payload))
                            .unwrap()
                    );
                    assert_eq!(store.journal_head().unwrap(), head);
                    if rejected {
                        let changed = original.clone().attr("t", update_t.unwrap());
                        let wire = crate::binary::Encoder::new(
                            crate::binary::TokenDictionary::comparison_2_26_37_71(),
                        )
                        .encode(&changed)
                        .unwrap();
                        store
                            .write(|tx| {
                                tx.put_json(
                                    Table::Checkpoints,
                                    parent_key.as_bytes(),
                                    1,
                                    &serde_json::json!({"status":saved_status,"route":wire}),
                                )
                            })
                            .unwrap();
                        assert!(
                            !store
                                .write(|tx| publish(
                                    tx,
                                    b"received:12345@lid:revoke",
                                    &input,
                                    &payload
                                ))
                                .unwrap()
                        );
                        assert_eq!(store.journal_head().unwrap(), head);
                        assert_eq!(
                            store
                                .read(|tx| tx.get_json::<serde_json::Value>(
                                    Table::Inbox,
                                    b"received:12345@lid:revoke",
                                    1
                                ))
                                .unwrap()
                                .unwrap()["rejection"],
                            "sender_revoke_too_old"
                        );
                        let fresh = input.clone().attr("id", "new-revoke");
                        assert!(
                            store
                                .write(|tx| publish(
                                    tx,
                                    b"received:12345@lid:new-revoke",
                                    &fresh,
                                    &payload
                                ))
                                .unwrap()
                        );
                        let events = store
                            .read(|tx| {
                                tx.read_events(&ConsumerId::new("fresh")?, EventCursor::START, 10)
                            })
                            .unwrap();
                        assert!(
                            matches!(&events.events.last().unwrap().event,SyncEvent::MessageUpdated(u) if matches!(u.change,crate::model::message::MessageChange::Revoked {..}))
                        );
                    }
                    // A later-loaded old timestamp does not retract already-published history.
                    if !rejected {
                        let changed = original.clone().attr("t", "-999999");
                        let wire = crate::binary::Encoder::new(
                            crate::binary::TokenDictionary::comparison_2_26_37_71(),
                        )
                        .encode(&changed)
                        .unwrap();
                        store
                            .write(|tx| {
                                tx.put_json(
                                    Table::Checkpoints,
                                    parent_key.as_bytes(),
                                    1,
                                    &serde_json::json!({"status":saved_status,"route":wire}),
                                )
                            })
                            .unwrap();
                        assert!(
                            !store
                                .write(|tx| publish(
                                    tx,
                                    b"received:12345@lid:revoke",
                                    &input,
                                    &payload
                                ))
                                .unwrap()
                        );
                        assert_eq!(store.journal_head().unwrap(), head);
                    }
                }
            }
        }
    }

    #[test]
    fn direct_sender_revoke_preserves_saved_route_device_and_alias_namespace_without_deleting_parent()
     {
        use crate::model::jid::Jid;
        let dir = tempfile::tempdir().unwrap();
        let store = ProtocolStore::open(OpenOptions {
            path: dir.path().join("revoke.redb"),
            account_id: AccountId::new("revoke").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([7; 32]))),
            create: true,
        })
        .unwrap();
        let pn = Jid::parse("15555550100@s.whatsapp.net").unwrap();
        let lid = Jid::parse("12345@lid").unwrap();
        let original = Node::new("message")
            .attr("from", lid.clone())
            .attr("sender_pn", pn.clone())
            .attr("id", "abc");
        let wire =
            crate::binary::Encoder::new(crate::binary::TokenDictionary::comparison_2_26_37_71())
                .encode(&original)
                .unwrap();
        let row = format!("received:{pn}:abc");
        let saved = serde_json::json!({"status":"consumed","route":wire});
        store
            .write(|tx| {
                tx.put_json(Table::Checkpoints, row.as_bytes(), 1, &saved)?;
                tx.put_json(Table::Checkpoints, b"authenticated-lid:12345@lid", 1, &pn)
            })
            .unwrap();
        let input = Node::new("message")
            .attr("from", lid.clone())
            .attr("id", "revoke")
            .attr("edit", "7");
        let payload = hex::decode("62090a051a036162631000").unwrap();
        assert!(
            store
                .write(|tx| publish(tx, b"received:12345@lid:revoke", &input, &payload))
                .unwrap()
        );
        let events = store
            .read(|tx| tx.read_events(&ConsumerId::new("revoke")?, EventCursor::START, 10))
            .unwrap();
        let SyncEvent::MessageUpdated(update) = &events.events[0].event else {
            panic!("revoke missing")
        };
        assert_eq!(update.key.chat.jid(), &pn);
        assert_eq!(update.key.sender.as_ref().unwrap().to_jid(), pn);
        assert!(
            matches!(&update.change,crate::model::message::MessageChange::Revoked {by} if by.to_jid()==lid)
        );
        assert_eq!(
            store
                .read(|tx| tx.get_json::<serde_json::Value>(Table::Checkpoints, row.as_bytes(), 1))
                .unwrap()
                .unwrap(),
            saved
        );
        assert!(
            !store
                .write(|tx| publish(tx, b"received:12345@lid:revoke", &input, &payload))
                .unwrap()
        );
        let device = lid.with_device(4);
        let original = Node::new("message")
            .attr("from", device.clone())
            .attr("id", "abc");
        let wire =
            crate::binary::Encoder::new(crate::binary::TokenDictionary::comparison_2_26_37_71())
                .encode(&original)
                .unwrap();
        store
            .write(|tx| {
                tx.delete(Table::Checkpoints, row.as_bytes())?;
                tx.put_json(
                    Table::Checkpoints,
                    b"received:12345@lid:abc",
                    1,
                    &serde_json::json!({"status":"decrypted","route":wire}),
                )
            })
            .unwrap();
        let target = store
            .write(|tx| direct_parent(tx, &input, MessageId::new("abc")?))
            .unwrap()
            .unwrap();
        assert_eq!(target.key.sender.unwrap().to_jid(), device);
        assert_eq!(target.key.chat.jid(), &lid);
    }

    #[test]
    fn own_direct_updates_keep_parent_perspective_original_keys_and_saved_state() {
        use crate::model::{jid::Jid, message::MessageRef};
        for action in ["reaction", "keep", "revoke"] {
            for peer in ["15555550100@s.whatsapp.net", "12345@lid"] {
                for ours in [false, true] {
                    let target_from_own = ours || action == "revoke";
                    for case in [
                        "normal",
                        "remove",
                        "unloaded",
                        "outbox",
                        "mapped",
                        "alias_only",
                        "remote_other",
                        "own_lid",
                        "foreign_actor",
                        "unregistered",
                        "participant",
                        "status",
                        "long",
                        "mixed",
                        "ambiguous",
                    ] {
                        if (!target_from_own && matches!(case, "outbox" | "ambiguous"))
                            || (peer.ends_with("whatsapp.net")
                                && matches!(case, "mapped" | "alias_only" | "ambiguous"))
                        {
                            continue;
                        }
                        let dir = tempfile::tempdir().unwrap();
                        let store = ProtocolStore::open(OpenOptions {
                            path: dir.path().join("own-react.redb"),
                            account_id: AccountId::new("fixture").unwrap(),
                            key_source: std::sync::Arc::new(StaticKeySource::new(
                                MasterKey::from_bytes([23; 32]),
                            )),
                            create: true,
                        })
                        .unwrap();
                        let chat = Jid::parse(peer).unwrap();
                        let pn = Jid::parse("15555550100@s.whatsapp.net").unwrap();
                        let own = Jid::parse("15555550199@s.whatsapp.net").unwrap();
                        let own_lid = Jid::parse("99999@lid").unwrap();
                        let actor = if case == "own_lid" {
                            own_lid.clone()
                        } else if case == "foreign_actor" {
                            chat.clone()
                        } else {
                            own.clone()
                        };
                        let original = if matches!(case, "mapped" | "alias_only" | "ambiguous") {
                            pn.clone()
                        } else {
                            chat.clone()
                        };
                        let target = MessageRef {
                            key: MessageKey {
                                chat: ChatId::from_jid(&chat).unwrap(),
                                sender: if target_from_own {
                                    None
                                } else {
                                    Some(DeviceAddress::from_jid(&chat).unwrap())
                                },
                                direction: if target_from_own {
                                    Direction::Outgoing
                                } else {
                                    Direction::Incoming
                                },
                                id: MessageId::new("TARGET").unwrap(),
                            },
                        };
                        let wrap = |destination: &Jid| {
                            let mut sent = Vec::new();
                            prost::encoding::string::encode(1, &destination.to_string(), &mut sent);
                            prost::encoding::bytes::encode(
                                2,
                                &b"\x0a\x05hello".to_vec(),
                                &mut sent,
                            );
                            let mut out = Vec::new();
                            prost::encoding::bytes::encode(31, &sent, &mut out);
                            out
                        };
                        store.write(|tx|{
                        crate::session::AccountRecord {own_jid:Some(own.clone()),registration:if case=="unregistered" {crate::session::RegistrationStatus::Unregistered} else {crate::session::RegistrationStatus::Registered},..Default::default()}.save(tx)?;
                        tx.put_json(Table::Checkpoints,b"login-identity",1,&serde_json::json!({"pn":own.to_string(),"lid":own_lid.to_string()}))?;
                        if matches!(case,"mapped"|"ambiguous") {tx.put_json(Table::Checkpoints,b"authenticated-lid:12345@lid",1,&pn)?;}
                        if case=="alias_only" {tx.put_json(Table::Checkpoints,format!("lid-for:{pn}").as_bytes(),1,&chat)?;}
                        if case=="outbox" {
                            let ob=crate::outbox::Outbox::new("fixture",crate::profile::Limits::default());
                            let req=crate::model::send::SendRequest {client_request_id:crate::model::ids::ClientRequestId::new("PARENT")?,chat:ChatId::from_jid(&original)?,content:MessageContent::Text {body:"unchanged".into(),quoted:None,style:Default::default()}};
                            let ticket=ob.enqueue(tx,&req)?.0; let mut entry=ob.get_mut(tx,ticket.local_id)?.unwrap(); entry.wire_id=Some(MessageId::new("TARGET")?); tx.put_json(Table::Outbox,&entry.local_id.0,1,&entry)?;
                        } else if case!="unloaded" {
                            if target_from_own {tx.put_json(Table::Checkpoints,format!("received-own:{original}:TARGET").as_bytes(),1,&serde_json::json!({"status":"decrypted","source":own.with_device(4),"protobuf":wrap(&original)}))?;}
                            else {
                                let route=crate::binary::Encoder::new(crate::binary::TokenDictionary::comparison_2_26_37_71()).encode(&Node::new("message").attr("from",chat.clone()).attr("sender_pn",pn.clone()).attr("id","TARGET"))?;
                                tx.put_json(Table::Checkpoints,format!("received:{original}:TARGET").as_bytes(),1,&serde_json::json!({"status":"decrypted","route":route}))?;
                            }
                        }
                        if case=="ambiguous" {tx.put_json(Table::Checkpoints,format!("received-own:{chat}:TARGET").as_bytes(),1,&serde_json::json!({"status":"decrypted","source":own.with_device(4),"protobuf":wrap(&chat)}))?;}
                        Ok(())
                    }).unwrap();
                        let emoji = if case == "remove" { None } else { Some("👍") };
                        let mut envelope =
                            <super::super::reactions::Envelope as prost::Message>::decode(
                                super::super::reactions::payload(&chat, &chat, &target, emoji, 7)
                                    .unwrap()
                                    .as_slice(),
                            )
                            .unwrap();
                        let reaction = envelope.reaction.as_mut().unwrap();
                        if case == "long" {
                            reaction.text = Some("a".repeat(31));
                        }
                        let key = reaction.key.as_mut().unwrap();
                        if action == "revoke" {
                            key.from_me = Some(ours);
                        }
                        if case == "participant" {
                            key.participant = Some(own.to_string());
                        }
                        if matches!(case, "remote_other" | "status") {
                            key.remote_jid = Some(
                                if case == "status" {
                                    "status@broadcast"
                                } else {
                                    "15555550999@s.whatsapp.net"
                                }
                                .into(),
                            );
                        }
                        let mut payload = if action == "reaction" {
                            prost::Message::encode_to_vec(&envelope)
                        } else if action == "revoke" {
                            let key = <super::super::reactions::Key as prost::Message>::decode(
                                prost::Message::encode_to_vec(key).as_slice(),
                            )
                            .unwrap();
                            prost::Message::encode_to_vec(&super::super::chat_settings::Envelope {
                                protocol: Some(super::super::chat_settings::ProtocolMessage {
                                    key: Some(key),
                                    type_: Some(if case == "long" { 32 } else { 0 }),
                                    ..Default::default()
                                }),
                                ..Default::default()
                            })
                        } else {
                            let mut keep =
                                <super::super::chat_settings::Envelope as prost::Message>::decode(
                                    super::super::chat_settings::keep_payload(
                                        &chat,
                                        &target,
                                        case != "remove",
                                        7,
                                    )
                                    .as_slice(),
                                )
                                .unwrap();
                            keep.keep_in_chat.as_mut().unwrap().key = Some(
                                <super::super::reactions::Key as prost::Message>::decode(
                                    prost::Message::encode_to_vec(key).as_slice(),
                                )
                                .unwrap(),
                            );
                            if case == "long" {
                                keep.keep_in_chat.as_mut().unwrap().keep_type = Some(0);
                            }
                            prost::Message::encode_to_vec(&keep)
                        };

                        if case == "mixed" {
                            payload.extend(b"\x0a\x01X");
                        }
                        let node = Node::new("message")
                            .attr("from", actor.with_device(4))
                            .attr("recipient", peer)
                            .attr("id", "UPDATE")
                            .attr(
                                "type",
                                if action == "reaction" {
                                    "reaction"
                                } else {
                                    "text"
                                },
                            )
                            .attr("t", "123");
                        let node = if action == "revoke" {
                            node.attr("edit", "7")
                        } else {
                            node
                        };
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
                        let head = store.journal_head().unwrap();
                        let event = store.write(|tx| {
                            own_device_message(
                                tx,
                                b"received-own:fixture:UPDATE",
                                &chat,
                                &node,
                                &payload,
                                &[],
                            )
                        });
                        if case == "ambiguous" {
                            assert!(
                                event
                                    .unwrap_err()
                                    .to_string()
                                    .contains("ambiguous synchronized parent")
                            );
                        } else if matches!(
                            case,
                            "foreign_actor" | "unregistered" | "participant" | "long" | "mixed"
                        ) || (case == "status" && action != "revoke")
                        {
                            assert!(event.unwrap().is_none(), "{peer}/{ours}/{case}");
                        } else {
                            let Some(SyncEvent::MessageUpdated(update)) = event.unwrap() else {
                                panic!("{peer}/{ours}/{case}: missing reaction")
                            };
                            let expected = if case == "mapped" { &original } else { &chat };
                            assert_eq!(update.key.chat.jid(), expected, "{peer}/{ours}/{case}");
                            assert_eq!(update.key.direction, target.key.direction);
                            assert_eq!(
                                update.key.sender,
                                if target_from_own {
                                    None
                                } else {
                                    Some(DeviceAddress::from_jid(expected).unwrap())
                                }
                            );
                            assert_eq!(update.key.id, target.key.id);
                            if action == "reaction" {
                                assert!(
                                    matches!(update.change,crate::model::message::MessageChange::Reaction{by,emoji:actual} if by.to_jid()==actor && actual.as_deref()==emoji)
                                );
                            } else if action == "revoke" {
                                assert!(
                                    matches!(update.change,crate::model::message::MessageChange::Revoked {by} if by.to_jid()==actor)
                                );
                            } else {
                                assert!(
                                    matches!(update.change,crate::model::message::MessageChange::KeepInChat{by,kept,sender_timestamp,update_id} if by.to_jid()==actor && kept==(case!="remove") && sender_timestamp==Some(Timestamp(7)) && update_id.as_ref().is_some_and(|id|id.as_str()=="UPDATE"))
                                );
                            }
                        }
                        assert_eq!(snapshot(), before);
                        assert_eq!(store.journal_head().unwrap(), head);
                    }
                }
            }
        }
    }

    #[test]
    fn own_edits_bind_saved_outbox_chat_and_kind_without_rewriting_send_state() {
        use crate::model::jid::Jid;
        for case in [
            "same",
            "mapped",
            "alias_only",
            "foreign",
            "poll",
            "poll_edit",
            "unloaded",
        ] {
            let dir = tempfile::tempdir().unwrap();
            let store = ProtocolStore::open(OpenOptions {
                path: dir.path().join("edit.redb"),
                account_id: AccountId::new("fixture").unwrap(),
                key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                    [23; 32],
                ))),
                create: true,
            })
            .unwrap();
            let own = Jid::parse("15555550199@s.whatsapp.net").unwrap();
            let chat = Jid::parse("12345@lid").unwrap();
            let original = Jid::parse(if matches!(case, "mapped" | "alias_only") {
                "15555550100@s.whatsapp.net"
            } else if case == "foreign" {
                "99999@lid"
            } else {
                "12345@lid"
            })
            .unwrap();
            store
                .write(|tx| {
                    crate::session::AccountRecord {
                        own_jid: Some(own.clone()),
                        registration: crate::session::RegistrationStatus::Registered,
                        ..Default::default()
                    }
                    .save(tx)?;
                    if case == "mapped" {
                        tx.put_json(
                            Table::Checkpoints,
                            b"authenticated-lid:12345@lid",
                            1,
                            &original,
                        )?;
                    }
                    if case == "alias_only" {
                        tx.put_json(
                            Table::Checkpoints,
                            format!("lid-for:{original}").as_bytes(),
                            1,
                            &chat,
                        )?;
                    }
                    if case != "unloaded" {
                        let outbox = crate::outbox::Outbox::new(
                            "fixture",
                            crate::profile::Limits::default(),
                        );
                        let content = if matches!(case, "poll" | "poll_edit") {
                            MessageContent::Poll {
                                name: "poll".into(),
                                options: vec!["a".into(), "b".into()],
                                selectable_count: 1,
                            }
                        } else {
                            MessageContent::Text {
                                body: "original".into(),
                                quoted: None,
                                style: Default::default(),
                            }
                        };
                        let request = crate::model::send::SendRequest {
                            client_request_id: crate::model::ids::ClientRequestId::new("PARENT")?,
                            chat: ChatId::from_jid(&original)?,
                            content,
                        };
                        let ticket = outbox.enqueue(tx, &request)?.0;
                        let mut entry = outbox.get_mut(tx, ticket.local_id)?.unwrap();
                        entry.wire_id = Some(MessageId::new("P")?);
                        tx.put_json(Table::Outbox, &entry.local_id.0, 1, &entry)?;
                    }
                    Ok(())
                })
                .unwrap();
            // Protocol key P; its embedded fromMe=false cannot reclassify an own-device edit.
            let payload = b"\x62\x0e\x0a\x05\x10\x00\x1a\x01P\x10\x0e\x72\x03\x0a\x01x";
            let mut poll_edit = Vec::new();
            let payload: &[u8] = if case == "poll_edit" {
                use crate::transport::{abprops, actions, polls};
                let action = abprops::queue(&store).unwrap();
                actions::reserve_pending(&store).unwrap();
                let prop = Node::new("prop")
                    .attr("config_code", "24886")
                    .attr("config_value", "2");
                let props = Node::new("props").attr("hash", "h").children(vec![prop]);
                assert!(
                    actions::record_reply(
                        &store,
                        &Node::new("iq")
                            .attr("id", action)
                            .attr("type", "result")
                            .children(vec![props])
                    )
                    .unwrap()
                );
                let replacement =
                    polls::creation_payload("Updated", &["a".into(), "b".into()], 1, [8; 32])
                        .unwrap();
                let mut protocol = payload[2..11].to_vec();
                prost::encoding::bytes::encode(14, &replacement, &mut protocol);
                prost::encoding::bytes::encode(12, &protocol, &mut poll_edit);
                &poll_edit
            } else {
                payload
            };
            let node = Node::new("message")
                .attr("t", "123")
                .attr("from", own.with_device(4))
                .attr("recipient", chat.clone())
                .attr("id", "EDIT")
                .attr("type", "text")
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
            let head = store.journal_head().unwrap();
            let event = store
                .write(|tx| {
                    own_device_message(
                        tx,
                        b"edit",
                        &chat,
                        &node,
                        payload,
                        std::slice::from_ref(&own),
                    )
                })
                .unwrap();
            match (case, event) {
                ("same" | "mapped" | "poll_edit", Some(SyncEvent::MessageUpdated(update))) => {
                    assert_eq!(update.key.chat.jid(), &original);
                    assert_eq!(update.key.direction, Direction::Outgoing);
                    assert!(update.key.sender.is_none());
                    assert!(matches!(
                        update.change,
                        crate::model::message::MessageChange::Edited(_)
                    ));
                }
                ("poll", Some(SyncEvent::UnsupportedMessage(_))) => {}
                ("alias_only" | "foreign" | "unloaded", None) => {}
                (_, other) => panic!("{case}: {other:?}"),
            }
            assert_eq!(snapshot(), before);
            assert_eq!(store.journal_head().unwrap(), head);
        }
    }

    #[test]
    fn own_device_votes_preserve_parent_ownership_and_authenticate_only_saved_own_voters() {
        use crate::model::{jid::Jid, message::MessageRef};
        for peer in ["15555550100@s.whatsapp.net", "12345@lid"] {
            for owns_parent in [false, true] {
                for case in [
                    "good",
                    "empty",
                    "remote_other",
                    "missing_parent",
                    "wrong_voter",
                    "wrong_creator",
                    "metadata",
                    "original_hash",
                    "wrong_hash",
                    "unknown_edit",
                    "legacy_hash",
                    "participant",
                    "status",
                    "group",
                    "mixed",
                    "unregistered",
                    "late",
                    "deadline",
                    "early",
                    "no_clock",
                    "unverified",
                    "quiz_parent",
                    "valid_quiz",
                ] {
                    if !owns_parent && case == "legacy_hash" {
                        continue;
                    }
                    if owns_parent
                        && matches!(
                            case,
                            "late"
                                | "deadline"
                                | "early"
                                | "no_clock"
                                | "unverified"
                                | "quiz_parent"
                                | "valid_quiz"
                        )
                    {
                        continue;
                    }
                    let dir = tempfile::tempdir().unwrap();
                    let store = ProtocolStore::open(OpenOptions {
                        path: dir.path().join("own-vote.redb"),
                        account_id: AccountId::new("fixture").unwrap(),
                        key_source: std::sync::Arc::new(StaticKeySource::new(
                            MasterKey::from_bytes([18; 32]),
                        )),
                        create: true,
                    })
                    .unwrap();
                    let chat = Jid::parse(peer).unwrap();
                    let own = Jid::parse("15555550199@s.whatsapp.net").unwrap();
                    let account = crate::session::AccountRecord {
                        own_jid: Some(own.clone()),
                        registration: if case == "unregistered" {
                            crate::session::RegistrationStatus::Unregistered
                        } else {
                            crate::session::RegistrationStatus::Registered
                        },
                        ..Default::default()
                    };
                    let options = vec!["a".to_owned(), "b".to_owned()];
                    let mut plain =
                        super::super::polls::creation_payload("Q", &options, 1, [7; 32]).unwrap();
                    if matches!(
                        case,
                        "late"
                            | "deadline"
                            | "early"
                            | "no_clock"
                            | "unverified"
                            | "quiz_parent"
                            | "valid_quiz"
                    ) {
                        let parent = <super::super::polls::Envelope as prost::Message>::decode(
                            plain.as_slice(),
                        )
                        .unwrap();
                        let mut body = prost::Message::encode_to_vec(&parent.creation_v3.unwrap());
                        let end = match case {
                            "late" => 122999,
                            "early" => 123001,
                            _ => 123000,
                        };
                        prost::encoding::int64::encode(9, &end, &mut body);
                        if matches!(case, "quiz_parent" | "valid_quiz") {
                            prost::encoding::uint32::encode(7, &1, &mut body);
                        }
                        if case == "valid_quiz" {
                            body.extend_from_slice(b"\x42\x03\x0a\x01b");
                        }
                        plain.clear();
                        prost::encoding::bytes::encode(64, &body, &mut plain);
                        prost::encoding::bytes::encode(
                            35,
                            &prost::Message::encode_to_vec(&parent.context.unwrap()),
                            &mut plain,
                        );
                    }
                    store.write(|tx|{
                        account.save(tx)?;
                        if case!="missing_parent" {
                            if owns_parent {
                                let mut row = serde_json::json!({"chat":peer,"secret":vec![7;32],"options":options,"creator_pn":own.to_string()});
                                if matches!(case,"original_hash"|"wrong_hash"|"unknown_edit") {
                                    row["name"] = serde_json::json!("Q");
                                }
                                tx.put_json(Table::Checkpoints,b"poll-secret:POLL",1,&row)?;
                            }
                            else {tx.put_json(Table::Checkpoints,format!("received:{chat}:POLL").as_bytes(),1,&serde_json::json!({"status":if case=="unverified"{"pending"}else{"decrypted"},"protobuf":plain}))?;}
                        }
                        Ok(())
                    }).unwrap();
                    let direction = if owns_parent {
                        Direction::Outgoing
                    } else {
                        Direction::Incoming
                    };
                    let target = MessageRef {
                        key: MessageKey {
                            chat: ChatId::from_jid(&chat).unwrap(),
                            sender: if owns_parent {
                                None
                            } else {
                                Some(DeviceAddress::from_jid(&chat).unwrap())
                            },
                            direction,
                            id: MessageId::new("POLL").unwrap(),
                        },
                    };
                    let creator = if owns_parent { &own } else { &chat };
                    let selected = if case == "empty" {
                        vec![]
                    } else {
                        vec!["a".to_owned()]
                    };
                    let foreign_creator = Jid::parse("99999@lid").unwrap();
                    let encrypted = super::super::polls::encrypt_vote(
                        &[7; 32],
                        "POLL",
                        if case == "wrong_creator" {
                            &foreign_creator
                        } else {
                            creator
                        },
                        if case == "wrong_voter" { &chat } else { &own },
                        &selected,
                        [6; 12],
                    )
                    .unwrap();
                    let mut envelope = <super::super::polls::Envelope as prost::Message>::decode(
                        super::super::polls::vote_payload(&chat, &target, encrypted, 1).as_slice(),
                    )
                    .unwrap();
                    let update = envelope.update.as_mut().unwrap();
                    if matches!(
                        case,
                        "original_hash" | "wrong_hash" | "unknown_edit" | "legacy_hash"
                    ) {
                        let mut bytes = vec![10, 32];
                        bytes.extend(super::super::polls::option_hash(if case == "wrong_hash" {
                            "q"
                        } else {
                            "Q"
                        }));
                        if case == "unknown_edit" {
                            bytes.extend([18, 1, b'E']);
                        }
                        update.metadata = Some(bytes);
                    }
                    if case == "metadata" {
                        update.metadata = Some(vec![8, 1]);
                    }
                    let key = update.poll_creation_message_key.as_mut().unwrap();
                    if case == "participant" {
                        key.participant = Some(own.to_string());
                    }
                    if matches!(case, "remote_other" | "status" | "group") {
                        key.remote_jid = Some(
                            match case {
                                "status" => "status@broadcast",
                                "group" => "120363000000001@g.us",
                                _ => "15555550999@s.whatsapp.net",
                            }
                            .into(),
                        );
                    }
                    let mut payload = prost::Message::encode_to_vec(&envelope);
                    if case == "mixed" {
                        payload.extend(b"\x0a\x01X");
                    }
                    let node = Node::new("message")
                        .attr("from", own.with_device(4))
                        .attr("recipient", peer)
                        .attr("id", "UPDATE")
                        .attr("type", "poll");
                    let node = if case == "no_clock" {
                        node
                    } else {
                        node.attr("t", "123")
                    };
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
                    let head = store.journal_head().unwrap();
                    let event = store
                        .write(|tx| {
                            own_device_message(
                                tx,
                                b"received-own:fixture:UPDATE",
                                &chat,
                                &node,
                                &payload,
                                &[],
                            )
                        })
                        .unwrap();
                    let own_vote = event.clone();
                    if matches!(
                        case,
                        "good"
                            | "original_hash"
                            | "empty"
                            | "remote_other"
                            | "early"
                            | "deadline"
                            | "valid_quiz"
                    ) {
                        let Some(SyncEvent::MessageUpdated(update)) = event else {
                            panic!("{peer}/{owns_parent}/{case}: update missing")
                        };
                        assert_eq!(update.key, target.key);
                        assert_eq!(update.server_timestamp, Some(Timestamp(123000)));
                        assert!(
                            matches!(update.change,crate::model::message::MessageChange::PollVote{by,selected:actual,unresolved} if by.to_jid().to_non_ad()==own && actual==selected && unresolved.is_empty())
                        );
                    } else {
                        assert!(event.is_none(), "{peer}/{owns_parent}/{case}");
                    }
                    assert_eq!(snapshot(), before);
                    assert_eq!(store.journal_head().unwrap(), head);
                    if let Some(event) = own_vote {
                        use crate::store::poll::DirectPollTally;
                        store
                            .write(|tx| {
                                crate::store::poll::record_ballot(tx, &event, &payload, true)
                            })
                            .unwrap();
                        let tally = store
                            .read(|tx| {
                                DirectPollTally::read(
                                    tx,
                                    &target.key.chat,
                                    direction,
                                    &target.key.id,
                                )
                            })
                            .unwrap()
                            .unwrap();
                        assert_eq!(tally.voters, usize::from(case != "empty"));
                        assert_eq!(tally.counts.get("a").copied().unwrap_or(0), tally.voters);
                    }
                }
            }
        }
    }

    #[test]
    fn explicit_message_timestamps_match_java_oracle_across_event_kinds() {
        use crate::model::{ids::ChatId, jid::Jid, message::MessageRef};
        let oracle: serde_json::Value = serde_json::from_str(include_str!(
            "../../fixtures/mex/2.26.37.71-numeric-reference.json"
        ))
        .unwrap();
        let sender = Jid::parse("15555550100@s.whatsapp.net").unwrap();
        let target = MessageRef {
            key: MessageKey {
                chat: ChatId::from_jid(&sender).unwrap(),
                sender: None,
                direction: Direction::Incoming,
                id: MessageId::new("original").unwrap(),
            },
        };
        let reaction =
            super::super::reactions::payload(&sender, &sender, &target, Some("👍"), 5).unwrap();
        let keep = super::super::chat_settings::keep_payload(&sender, &target, true, 5);
        let timer = super::super::chat_settings::disappearing_payload(60);
        for case in oracle["cases"].as_array().unwrap() {
            let text = case["input"].as_str().unwrap();
            let expected = case["valid"]
                .as_bool()
                .unwrap()
                .then(|| Timestamp(case["scaled"].as_str().unwrap().parse().unwrap()));
            let direct = node().attr("t", text);
            for payload in [
                b"\x0a\x04test".as_slice(),
                timer.as_slice(),
                reaction.as_slice(),
                keep.as_slice(),
            ] {
                let received = event(b"fixture", &direct, payload);
                let actual = match received {
                    SyncEvent::NewMessage(message) => message.server_timestamp,
                    SyncEvent::MessageUpdated(update) => update.server_timestamp,
                    _ => panic!("supported timestamp fixture became opaque"),
                };
                assert_eq!(actual, expected, "{text:?}");
            }
            let SyncEvent::NewMessage(message) =
                event(b"fixture", &group_node().attr("t", text), b"\x0a\x04test")
            else {
                panic!("group text became opaque");
            };
            assert_eq!(message.server_timestamp, expected, "{text:?}");
            let history = group_node()
                .attr("t", text)
                .children(vec![Node::new("meta").attr("appdata", "group_history")]);
            let SyncEvent::GroupHistoryNotice {
                server_timestamp, ..
            } = event(
                b"fixture",
                &history,
                b"\xb2\x06\x0d\x12\x0b\x0a\x051@lid\x10\x0a\x18\x02",
            )
            else {
                panic!("history notice became opaque");
            };
            assert_eq!(server_timestamp, expected, "{text:?}");
        }
        let missing = Node::new("message")
            .attr("from", "15555550100@s.whatsapp.net")
            .attr("id", "fixture");
        assert_eq!(stanza_timestamp(&missing), None);
    }

    #[test]
    fn historical_expiring_text_keeps_unknown_or_expired_time_opaque() {
        // APK ContextInfo.expiration=25, ExtendedTextMessage.contextInfo=17;
        // one-second expiration, matching the existing literal fixture below.
        let payload = b"\x32\x0c\x0a\x04test\x8a\x01\x03\xc8\x01\x01";
        for time in [
            None,
            Some(""),
            Some("invalid"),
            Some("-1"),
            Some("9223372036854775807"),
            Some("-9223372036854775808"),
            Some("١٢٣"),
        ] {
            let mut incoming = Node::new("message")
                .attr("from", "15555550100@s.whatsapp.net")
                .attr("id", "fixture");
            if let Some(time) = time {
                incoming = incoming.attr("t", time);
            }
            assert!(matches!(
                event(b"fixture", &incoming, payload),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
        let future = (Timestamp::now().0 / 1000 + 60).to_string();
        let future_bmp: String = future
            .chars()
            .map(|c| char::from_u32('٠' as u32 + c.to_digit(10).unwrap()).unwrap())
            .collect();
        assert!(matches!(
            event(b"fixture", &node().attr("t", future_bmp), payload),
            SyncEvent::NewMessage(_)
        ));
    }

    #[test]
    fn explicit_message_time_survives_atomic_journal_reopen_without_reprojection() {
        let dir = tempfile::tempdir().unwrap();
        let options = || OpenOptions {
            path: dir.path().join("message-times.redb"),
            account_id: AccountId::new("test").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([3; 32]))),
            create: true,
        };
        let store = ProtocolStore::open(options()).unwrap();
        let expected = [123000, -42000, -1000];
        for (index, time) in ["١٢٣", "-42", "9223372036854775807"]
            .into_iter()
            .enumerate()
        {
            let wire_id = format!("fixture{index}");
            let incoming = node().attr("id", wire_id.clone()).attr("t", time);
            let key = format!("received:15555550100@s.whatsapp.net:{wire_id}");
            let route = crate::binary::Encoder::new(
                crate::binary::TokenDictionary::comparison_2_26_37_71(),
            )
            .encode(&incoming)
            .unwrap();
            let saved = serde_json::json!({"status":"decrypted", "route":route, "protobuf":b"\x0a\x04test".to_vec()});
            store
                .write(|tx| {
                    tx.put_json(Table::Checkpoints, key.as_bytes(), 1, &saved)?;
                    publish(tx, key.as_bytes(), &incoming, b"\x0a\x04test")
                })
                .unwrap();
            assert!(!restore(&store, key.as_bytes(), &saved).unwrap());
        }
        let head = store.journal_head().unwrap();
        drop(store);
        let store = ProtocolStore::open(options()).unwrap();
        let events = store
            .read_events(
                &ConsumerId::new("message-time-check").unwrap(),
                EventCursor::START,
                10,
            )
            .unwrap()
            .events;
        assert_eq!(events.len(), 3);
        for (saved, expected) in events.iter().zip(expected) {
            let SyncEvent::NewMessage(message) = &saved.event else {
                panic!("text event missing");
            };
            assert_eq!(message.server_timestamp, Some(Timestamp(expected)));
        }
        assert_eq!(store.journal_head().unwrap(), head);
        for index in 0..3 {
            let key = format!("received:15555550100@s.whatsapp.net:fixture{index}");
            let saved: serde_json::Value = store
                .read(|tx| tx.get_json(Table::Checkpoints, key.as_bytes(), 1))
                .unwrap()
                .unwrap();
            assert!(!restore(&store, key.as_bytes(), &saved).unwrap());
        }
        assert_eq!(store.journal_head().unwrap(), head);
    }

    #[test]
    fn group_reactions_bind_original_authors_devices_and_preserve_parent_records() {
        use crate::binary::{Encoder, TokenDictionary};
        use crate::model::{
            jid::Jid,
            send::{AttemptProgress, SendRequest},
        };
        use crate::store::Table;
        use prost::Message as _;
        let dir = tempfile::tempdir().unwrap();
        let options = || OpenOptions {
            path: dir.path().join("group-reactions.redb"),
            account_id: AccountId::new("test").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([3; 32]))),
            create: true,
        };
        let store = ProtocolStore::open(options()).unwrap();
        let chat = Jid::parse("120363000000000001@g.us").unwrap();
        let actor = Jid::parse("15555550100:3@s.whatsapp.net").unwrap();
        let authors = [
            Jid::parse("15555550101:3@s.whatsapp.net").unwrap(),
            Jid::parse("15555550101:3@lid").unwrap(),
        ];
        let own = Jid::parse("15555550199@s.whatsapp.net").unwrap();
        let own_lid = Jid::parse("222222222222222@lid").unwrap();
        store
            .write(|tx| {
                tx.put_json(
                    Table::Checkpoints,
                    b"login-identity",
                    1,
                    &serde_json::json!({"pn":own.to_string(),"lid":own_lid.to_string()}),
                )
            })
            .unwrap();
        // Trusted stored-route fixtures test attribution only. They do not
        // authenticate a peer; real sender-key inbox crypto has separate tests.
        for (n, author) in authors.iter().enumerate() {
            let parent = group_node()
                .attr("participant", author.clone())
                .attr("id", "ORIGINAL");
            let route = Encoder::new(TokenDictionary::comparison_2_26_37_71())
                .encode(&parent)
                .unwrap();
            let key = if n == 0 {
                format!("received:{chat}:ORIGINAL")
            } else {
                super::super::group_inbox::key(&chat, author, "ORIGINAL").unwrap()
            };
            let saved =
                serde_json::json!({"status":"consumed", "route":route, "wire_id":"ORIGINAL"});
            store
                .write(|tx| tx.put_json(Table::Checkpoints, key.as_bytes(), 1, &saved))
                .unwrap();
        }
        let outbox =
            crate::outbox::Outbox::new("original-own-group", crate::profile::Limits::default());
        store
            .write(|tx| {
                let ticket = outbox
                    .enqueue(
                        tx,
                        &SendRequest {
                            client_request_id: crate::model::ids::ClientRequestId::new(
                                "original-own",
                            )?,
                            chat: ChatId::from_jid(&chat)?,
                            content: MessageContent::Text {
                                body: "saved own text".into(),
                                quoted: None,
                                style: Default::default(),
                            },
                        },
                    )?
                    .0;
                let mut entry = outbox.get_mut(tx, ticket.local_id)?.unwrap();
                entry.wire_id = Some(MessageId::new("OWN")?);
                outbox.set_progress(tx, &mut entry, AttemptProgress::InFlight)
            })
            .unwrap();
        let original_outbox = store.read(|tx| tx.scan(Table::Outbox, 1, 100)).unwrap();
        let parents = store
            .read(|tx| tx.scan(Table::Checkpoints, 1, 100))
            .unwrap();
        let mut keys = Vec::new();
        let own_actor = Jid::parse("222222222222222:3@lid").unwrap();
        for (n, author) in authors
            .iter()
            .chain([&own, &own_lid, &own, &own_lid])
            .cycle()
            .take(24)
            .enumerate()
        {
            let case = n % 6;
            let reactor = if n % 12 < 6 { &actor } else { &own_actor };
            let id = if case < 2 { "ORIGINAL" } else { "OWN" };
            let mut payload = super::super::reactions::group_payload(
                &chat,
                &author.to_non_ad(),
                id,
                case >= 4,
                if n % 2 == 0 { Some("👍") } else { None },
                42,
            )
            .unwrap();
            if case == 0 {
                let mut envelope =
                    super::super::reactions::Envelope::decode(payload.as_slice()).unwrap();
                envelope
                    .reaction
                    .as_mut()
                    .unwrap()
                    .key
                    .as_mut()
                    .unwrap()
                    .remote_jid = Some("120363000000000002@g.us".into());
                payload = envelope.encode_to_vec();
            }
            if n >= 12 {
                let reaction =
                    super::super::reactions::Envelope::decode(payload.as_slice()).unwrap();
                payload = super::super::chat_settings::Envelope {
                    protocol: None,
                    keep_in_chat: Some(super::super::chat_settings::KeepInChatMessage {
                        key: reaction.reaction.unwrap().key,
                        keep_type: Some(if n % 2 == 0 { 1 } else { 2 }),
                        timestamp_ms: Some(42),
                    }),
                }
                .encode_to_vec();
            }
            let node = group_node()
                .attr("participant", reactor.clone())
                .attr("id", format!("REACTION-{n}"));
            let selector =
                super::super::group_inbox::key(&chat, reactor, &format!("REACTION-{n}")).unwrap();
            assert!(
                store
                    .write(|tx| publish(tx, selector.as_bytes(), &node, &payload))
                    .unwrap()
            );
            keys.push((selector, node, payload));
        }
        let batch = store
            .read_events(
                &ConsumerId::new("reaction-check").unwrap(),
                EventCursor::START,
                100,
            )
            .unwrap();
        let events: Vec<_> = batch
            .events
            .iter()
            .filter(|e| matches!(e.event, SyncEvent::MessageUpdated(_)))
            .collect();
        assert_eq!(events.len(), 24);
        for (n, event) in events.iter().enumerate() {
            let case = n % 6;
            let incoming = if n % 12 < 6 {
                !(2..4).contains(&case)
            } else {
                case < 4
            };
            let SyncEvent::MessageUpdated(update) = &event.event else {
                panic!("not a reaction");
            };
            assert_eq!(update.key.chat, ChatId::from_jid(&chat).unwrap());
            assert_eq!(
                update.key.id.as_str(),
                if case < 2 { "ORIGINAL" } else { "OWN" }
            );
            assert_eq!(
                update.key.direction,
                if incoming {
                    Direction::Incoming
                } else {
                    Direction::Outgoing
                }
            );
            assert_eq!(
                update.key.sender,
                if incoming && case < 2 {
                    Some(DeviceAddress::from_jid(&authors[case]).unwrap())
                } else if incoming {
                    Some(
                        DeviceAddress::from_jid(if case % 2 == 0 { &own } else { &own_lid })
                            .unwrap(),
                    )
                } else {
                    None
                }
            );
            let by = if n < 12 {
                let crate::model::message::MessageChange::Reaction { by, emoji } = &update.change
                else {
                    panic!("wrong reaction change");
                };
                assert_eq!(emoji.as_deref(), if n % 2 == 0 { Some("👍") } else { None });
                by
            } else {
                let crate::model::message::MessageChange::KeepInChat {
                    by,
                    kept,
                    sender_timestamp,
                    update_id,
                } = &update.change
                else {
                    panic!("wrong keep change");
                };
                assert_eq!(*kept, n % 2 == 0);
                assert_eq!(*sender_timestamp, Some(Timestamp(42)));
                assert_eq!(
                    update_id.as_ref().unwrap().as_str(),
                    format!("REACTION-{n}")
                );
                by
            };
            assert_eq!(
                *by,
                DeviceAddress::from_jid(if n % 12 < 6 { &actor } else { &own_actor }).unwrap()
            );
        }
        for (key, raw) in &parents {
            assert_eq!(
                store
                    .read(|tx| tx.get(Table::Checkpoints, key, 1))
                    .unwrap()
                    .as_ref(),
                Some(raw)
            );
        }
        assert_eq!(
            store.read(|tx| tx.scan(Table::Outbox, 1, 100)).unwrap(),
            original_outbox
        );
        let head = store.journal_head().unwrap();
        drop(store);
        let mut reopen = options();
        reopen.create = false;
        let store = ProtocolStore::open(reopen).unwrap();
        for (key, node, payload) in &keys {
            assert!(
                !store
                    .write(|tx| publish(tx, key.as_bytes(), node, payload))
                    .unwrap()
            );
        }
        assert_eq!(store.journal_head().unwrap(), head);
        let retained = store
            .read_events(
                &ConsumerId::new("reaction-reopen-check").unwrap(),
                EventCursor::START,
                100,
            )
            .unwrap();
        assert_eq!(retained.events, batch.events);
        // Two stored claims for the same original member are ambiguous.
        let legacy: serde_json::Value = store
            .read(|tx| {
                tx.get_json(
                    Table::Checkpoints,
                    format!("received:{chat}:ORIGINAL").as_bytes(),
                    1,
                )
            })
            .unwrap()
            .unwrap();
        store
            .write(|tx| {
                tx.put_json(
                    Table::Checkpoints,
                    super::super::group_inbox::key(&chat, &authors[0], "ORIGINAL")?.as_bytes(),
                    1,
                    &legacy,
                )
            })
            .unwrap();
        let (key, node, payload) = &keys[0];
        assert!(
            !store
                .write(|tx| publish(tx, key.as_bytes(), node, payload))
                .unwrap()
        );
        assert_eq!(store.journal_head().unwrap(), head);
        let before = store
            .read(|tx| tx.scan(Table::Checkpoints, 1, 100))
            .unwrap();
        let payload = super::super::reactions::group_payload(
            &chat,
            &authors[0],
            "ORIGINAL",
            false,
            Some("👍"),
            43,
        )
        .unwrap();
        assert!(matches!(store.write(|tx| {
            tx.put_json(Table::Checkpoints,b"rollback-marker",1,&true)?;
            publish(tx,b"new-ambiguous-reaction",&group_node(),&payload)
        }),Err(Error::InvalidInput{reason,..}) if reason=="multiple records for the same group participant and id"));
        assert_eq!(
            store
                .read(|tx| tx.scan(Table::Checkpoints, 1, 100))
                .unwrap(),
            before
        );
        assert_eq!(store.journal_head().unwrap(), head);
    }

    #[test]
    fn malformed_group_reaction_keys_remain_opaque_without_an_update() {
        use crate::model::jid::Jid;
        use prost::Message as _;
        let chat = Jid::parse("120363000000000001@g.us").unwrap();
        let author = Jid::parse("15555550101@lid").unwrap();
        let own = [Jid::parse("15555550199@s.whatsapp.net").unwrap()];
        let base =
            super::super::reactions::group_payload(&chat, &author, "TARGET", false, Some("👍"), 42)
                .unwrap();
        for (participant, remote) in [
            (None, chat.to_string()),
            (Some("".to_owned()), chat.to_string()),
            (Some("status@broadcast".to_owned()), chat.to_string()),
            (Some(author.to_string()), "status@broadcast".to_owned()),
        ] {
            let mut envelope = super::super::reactions::Envelope::decode(base.as_slice()).unwrap();
            let key = envelope.reaction.as_mut().unwrap().key.as_mut().unwrap();
            key.participant = participant;
            key.remote_jid = Some(remote);
            assert!(matches!(
                project(
                    b"malformed",
                    &group_node(),
                    &envelope.encode_to_vec(),
                    None,
                    None,
                    None,
                    &own
                ),
                SyncEvent::UnsupportedMessage(_)
            ));
        }
        assert!(matches!(
            project(b"unknown-own", &group_node(), &base, None, None, None, &[]),
            SyncEvent::UnsupportedMessage(_)
        ));
        let agent = Jid::new_ad("15555550100", 2, 3, crate::model::jid::Server::User).unwrap();
        assert!(matches!(
            project(
                b"agent-reactor",
                &group_node().attr("participant", agent),
                &base,
                None,
                None,
                None,
                &own
            ),
            SyncEvent::UnsupportedMessage(_)
        ));
    }

    #[test]
    fn history_notice_is_a_control_event_not_a_reply_or_send_form() {
        let payload = b"\xb2\x06\x0d\x12\x0b\x0a\x051@lid\x10\x0a\x18\x02";
        let node = group_node().children(vec![Node::new("meta").attr("appdata", "group_history")]);
        let projected = event(b"notice", &node, payload);
        assert_eq!(projected.kind(), "group_history_notice");
        let SyncEvent::GroupHistoryNotice {
            key,
            metadata,
            server_timestamp,
            ..
        } = &projected
        else {
            panic!("notice did not project");
        };
        assert!(matches!(key.chat, ChatId::Group(_)));
        assert_eq!(key.id.as_str(), "fixture");
        assert_eq!(key.direction, Direction::Incoming);
        assert_eq!(metadata.message_count, 2);
        assert_eq!(*server_timestamp, Some(Timestamp(123000)));
        let encoded = serde_json::to_value(&projected).unwrap();
        assert!(!encoded.to_string().contains("1@lid"));
        assert!(serde_json::from_value::<MessageContent>(encoded).is_err());
        assert!(matches!(
            event(b"notice", &group_node(), payload),
            SyncEvent::UnsupportedMessage(_)
        ));
        assert!(matches!(
            event(b"notice", &node.clone().attr("category", "peer"), payload),
            SyncEvent::UnsupportedMessage(_)
        ));
    }

    #[test]
    fn group_notice_backfill_is_atomic_once_only_and_preserves_protocol_rows() {
        let dir = tempfile::tempdir().unwrap();
        let options = || OpenOptions {
            path: dir.path().join("notice.redb"),
            account_id: AccountId::new("test").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([3; 32]))),
            create: true,
        };
        let store = ProtocolStore::open(options()).unwrap();
        let payload = b"\xb2\x06\x0d\x12\x0b\x0a\x051@lid\x10\x0a\x18\x02".to_vec();
        let node = group_node().children(vec![Node::new("meta").attr("appdata", "group_history")]);
        let key = b"received:120363000000000001@g.us:fixture";
        let route =
            crate::binary::Encoder::new(crate::binary::TokenDictionary::comparison_2_26_37_71())
                .encode(&node)
                .unwrap();
        let saved = serde_json::json!({"status":"decrypted", "route":route, "protobuf":payload});
        store
            .write(|tx| {
                tx.put_json(Table::Checkpoints, key, 1, &saved)?;
                tx.put_json(Table::PeerIdentities, b"baseline", 1, &vec![1u8, 2, 3])?;
                tx.put_json(Table::SignalSessions, b"baseline", 1, &vec![4u8, 5, 6])?;
                // Simulate the old unimplemented content projection while retaining
                // the original authenticated route/body for its subsequent upgrade.
                let old = tx.append_event(SyncEvent::UnsupportedMessage(UnsupportedMessage {
                    type_hint: "fixture".into(),
                    raw: bytes::Bytes::new(),
                    truncated: true,
                }))?;
                tx.put_json(
                    Table::Inbox,
                    key,
                    1,
                    &serde_json::json!({"event_id":old.event_id, "kind":"unsupported_message"}),
                )
            })
            .unwrap();
        let cancelled: Result<()> = store.write(|tx| {
            assert!(publish(tx, key, &node, &payload)?);
            Err(Error::Cancelled)
        });
        assert!(cancelled.is_err());
        let kind = |store: &ProtocolStore| {
            store
                .read(|tx| tx.get_json::<serde_json::Value>(Table::Inbox, key, 1))
                .unwrap()
                .unwrap()["kind"]
                .clone()
        };
        assert_eq!(kind(&store), "unsupported_message");
        assert!(restore(&store, key, &saved).unwrap());
        assert_eq!(kind(&store), "group_history_notice");
        drop(store);
        let store = ProtocolStore::open(options()).unwrap();
        assert!(!restore(&store, key, &saved).unwrap());
        let events = store
            .read_events(&ConsumerId::new("notice").unwrap(), EventCursor::START, 10)
            .unwrap()
            .events;
        assert_eq!(events.len(), 2);
        assert_eq!(events[1].event.kind(), "group_history_notice");
        assert_eq!(
            store
                .read(|tx| tx.get_json::<Vec<u8>>(Table::PeerIdentities, b"baseline", 1))
                .unwrap(),
            Some(vec![1, 2, 3])
        );
        assert_eq!(
            store
                .read(|tx| tx.get_json::<Vec<u8>>(Table::SignalSessions, b"baseline", 1))
                .unwrap(),
            Some(vec![4, 5, 6])
        );
        assert!(restore(&store, b"received:other@g.us:fixture", &saved).is_err());
        let mut consumed = saved.clone();
        consumed["status"] = "consumed".into();
        assert!(!restore(&store, key, &consumed).unwrap());
    }

    #[test]
    fn authenticated_broadcast_backfill_uses_original_chat_route() {
        let dir = tempfile::tempdir().unwrap();
        let store = ProtocolStore::open(OpenOptions {
            path: dir.path().join("broadcast.redb"),
            account_id: AccountId::new("test").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([3; 32]))),
            create: true,
        })
        .unwrap();
        let node = group_node().attr("from", "status@broadcast");
        let key = b"received:status@broadcast:fixture";
        let route =
            crate::binary::Encoder::new(crate::binary::TokenDictionary::comparison_2_26_37_71())
                .encode(&node)
                .unwrap();
        let saved = serde_json::json!({"status":"decrypted", "route":route, "protobuf":b"\x0a\x04test".to_vec()});
        store
            .write(|tx| tx.put_json(Table::Checkpoints, key, 1, &saved))
            .unwrap();
        assert!(restore(&store, key, &saved).unwrap());
        assert!(!restore(&store, key, &saved).unwrap());
    }
    #[test]
    fn group_text_projects_with_group_chat_and_participant_sender() {
        use crate::model::{ids::ChatId, jid::Jid};
        let SyncEvent::NewMessage(message) = event(b"fixture", &group_node(), b"\x0a\x04test")
        else {
            panic!("group text did not project as a new message");
        };
        assert_eq!(
            message.content,
            MessageContent::Text {
                body: "test".into(),
                quoted: None,
                style: Default::default(),
            }
        );
        // The chat is the group, not the sender.
        let group = Jid::parse("120363000000000001@g.us").unwrap();
        assert_eq!(message.key.chat, ChatId::from_jid(&group).unwrap());
        assert!(matches!(message.key.chat, ChatId::Group(_)));
        // The sender is the participant, not the group.
        let sender = Jid::parse("15555550100@s.whatsapp.net").unwrap();
        assert_eq!(
            message.key.sender,
            Some(DeviceAddress::from_jid(&sender).unwrap())
        );
    }
    #[test]
    fn recent_status_window_uses_server_time_and_excludes_group_statuses() {
        let now = Timestamp(86_523_000);
        let status = group_node().attr("from", "status@broadcast");
        let SyncEvent::NewMessage(mut message) = event(b"fixture", &status, b"\x0a\x04test") else {
            panic!()
        };
        assert!(message.is_recent_status(now));
        assert!(!message.is_recent_status(Timestamp(now.0 + 1)));
        assert!(!message.is_recent_status(Timestamp(122_999)));
        message.ephemerality.expiration_seconds = Some(1);
        assert!(message.is_recent_status(Timestamp(123_999)));
        assert!(!message.is_recent_status(Timestamp(124_000)));
        message.ephemerality.expiration_seconds = None;
        message.ephemerality.view_once = true;
        assert!(!message.is_recent_status(now));
        message.ephemerality.view_once = false;
        message.server_timestamp = None;
        message.observed_at = now;
        assert!(!message.is_recent_status(now));
        let SyncEvent::NewMessage(group) = event(
            b"fixture",
            &group_node(),
            b"\x32\x09\x0a\x01X\x8a\x01\x03\x90\x04\x01",
        ) else {
            panic!()
        };
        assert!(group.status_context.as_ref().unwrap().is_group_status);
        assert!(!group.is_recent_status(now));
    }
    #[test]
    fn status_update_projects_into_the_broadcast_chat_with_the_poster_as_sender() {
        use crate::model::{ids::ChatId, jid::Jid};
        let status = Node::new("message")
            .attr("from", "status@broadcast")
            .attr("participant", "15555550100@s.whatsapp.net")
            .attr("id", "fixture")
            .attr("t", "123");
        let SyncEvent::NewMessage(message) = event(b"fixture", &status, b"\x0a\x04test") else {
            panic!("status did not project as a new message");
        };
        let broadcast = Jid::parse("status@broadcast").unwrap();
        assert_eq!(message.key.chat, ChatId::from_jid(&broadcast).unwrap());
        let ChatId::Broadcast(ref b) = message.key.chat else {
            panic!("status must project into the broadcast chat");
        };
        assert!(b.is_status());
        // The poster is the participant, carried in `sender` as for a group.
        let poster = Jid::parse("15555550100@s.whatsapp.net").unwrap();
        assert_eq!(
            message.key.sender,
            Some(DeviceAddress::from_jid(&poster).unwrap())
        );
    }
    #[test]
    fn group_stanza_without_participant_or_with_non_group_from_stays_opaque() {
        // `from` is a group but no `participant`: not a well-formed group stanza.
        let no_participant = Node::new("message")
            .attr("from", "120363000000000001@g.us")
            .attr("id", "fixture")
            .attr("t", "123");
        assert!(matches!(
            event(b"fixture", &no_participant, b"\x0a\x04test"),
            SyncEvent::UnsupportedMessage(_)
        ));
        // `participant` present but `from` is not a group: direct routing refuses
        // it (session_sender returns None when participant is set).
        let not_a_group = Node::new("message")
            .attr("from", "15555550100@s.whatsapp.net")
            .attr("participant", "15555550101@s.whatsapp.net")
            .attr("id", "fixture")
            .attr("t", "123");
        assert!(matches!(
            event(b"fixture", &not_a_group, b"\x0a\x04test"),
            SyncEvent::UnsupportedMessage(_)
        ));
    }
    #[test]
    fn text_projection_and_media_never_leak_raw_payloads() {
        let event = event(b"fixture", &node(), b"\x0a\x04test");
        let SyncEvent::NewMessage(message) = event else {
            panic!("text missing");
        };
        assert_eq!(
            message.content,
            MessageContent::Text {
                body: "test".into(),
                quoted: None,
                style: Default::default(),
            }
        );
        assert_eq!(message.server_timestamp, Some(Timestamp(123000)));
        assert!(matches!(
            super::event(
                b"fixture",
                &node(),
                b"\x32\x0c\x0a\x04test\x8a\x01\x03\xc8\x01\x00"
            ),
            SyncEvent::NewMessage(_)
        ));
        assert!(matches!(
            super::event(
                b"fixture",
                &node(),
                b"\x32\x0c\x0a\x04test\x8a\x01\x03\xc8\x01\x01"
            ),
            SyncEvent::UnsupportedMessage(_)
        ));
        // Message.image (3), viewOnce wrapper (37), mixed text.
        for payload in [
            b"\x1a\x04keys".as_slice(),
            b"\xaa\x02\x04keys",
            b"\x0a\x04test\x1a\x04keys",
        ] {
            let SyncEvent::UnsupportedMessage(value) = super::event(b"fixture", &node(), payload)
            else {
                panic!("unsupported became user text");
            };
            assert!(value.raw.is_empty());
            assert!(!value.type_hint.contains("keys"));
        }
        // protocolMessage{type=4 (EPHEMERAL_SYNC_RESPONSE)} carries the same
        // `ephemeralExpiration` field as type=3, so it now projects as a
        // disappearing-timer update instead of staying opaque (chat-actions.md
        // §3 "Implementation").
        let SyncEvent::NewMessage(message) = super::event(b"fixture", &node(), b"\x62\x02\x10\x04")
        else {
            panic!("ephemeral sync response did not project");
        };
        assert_eq!(
            message.content,
            MessageContent::DisappearingTimer { seconds: 0 }
        );
    }
    #[test]
    fn reactions_project_as_message_updates_relative_to_the_reacting_sender() {
        use crate::model::{
            ids::{ChatId, DeviceAddress, MessageId},
            jid::Jid,
            message::{Direction, MessageChange, MessageKey, MessageRef},
        };
        let sender = Jid::parse("15555550100@s.whatsapp.net").unwrap();
        let target = |direction| MessageRef {
            key: MessageKey {
                chat: ChatId::from_jid(&sender).unwrap(),
                sender: None,
                direction,
                id: MessageId::new("71C7E1A34E0332A8821B812F2E028952").unwrap(),
            },
        };
        // The sender reacts to a message that was ours (their fromMe=false).
        let theirs_on_ours = super::super::reactions::payload(
            &sender,
            &sender,
            &target(Direction::Incoming),
            Some("👍"),
            5,
        )
        .unwrap();
        let SyncEvent::MessageUpdated(update) = event(b"fixture", &node(), &theirs_on_ours) else {
            panic!("reaction did not project");
        };
        assert_eq!(update.key.direction, Direction::Outgoing);
        assert_eq!(update.key.sender, None);
        assert_eq!(update.key.id.as_str(), "71C7E1A34E0332A8821B812F2E028952");
        assert_eq!(update.server_timestamp, Some(Timestamp(123000)));
        assert_eq!(
            update.change,
            MessageChange::Reaction {
                by: DeviceAddress::from_jid(&sender).unwrap(),
                emoji: Some("👍".into())
            }
        );
        // Removing a reaction on their own message (their fromMe=true).
        let removal = super::super::reactions::payload(
            &sender,
            &sender,
            &target(Direction::Outgoing),
            None,
            5,
        )
        .unwrap();
        let SyncEvent::MessageUpdated(update) = event(b"fixture", &node(), &removal) else {
            panic!("removal did not project");
        };
        assert_eq!(update.key.direction, Direction::Incoming);
        assert_eq!(
            update.key.sender,
            Some(DeviceAddress::from_jid(&sender).unwrap())
        );
        assert!(matches!(
            update.change,
            MessageChange::Reaction { emoji: None, .. }
        ));
        // A reaction mixed with text stays opaque.
        let mut mixed = theirs_on_ours.clone();
        mixed.extend_from_slice(b"\x0a\x04test");
        assert!(matches!(
            event(b"fixture", &node(), &mixed),
            SyncEvent::UnsupportedMessage(_)
        ));
    }
    #[test]
    fn disappearing_timer_and_chat_privacy_protocol_messages_project_as_new_messages() {
        let disappearing = super::super::chat_settings::disappearing_payload(604_800);
        let SyncEvent::NewMessage(message) = event(b"fixture", &node(), &disappearing) else {
            panic!("disappearing timer did not project");
        };
        assert_eq!(
            message.content,
            MessageContent::DisappearingTimer { seconds: 604_800 }
        );
        assert_eq!(message.server_timestamp, Some(Timestamp(123000)));
        let limit_on = super::super::chat_settings::limit_sharing_payload(true, 1_700_000_000_000);
        let SyncEvent::NewMessage(message) = event(b"fixture", &node(), &limit_on) else {
            panic!("limit sharing did not project");
        };
        assert_eq!(
            message.content,
            MessageContent::ChatPrivacy { limited: true }
        );
        // A chat-setting protocol message mixed with text stays opaque.
        let mut mixed = disappearing.clone();
        mixed.extend_from_slice(b"\x0a\x04test");
        assert!(matches!(
            event(b"fixture", &node(), &mixed),
            SyncEvent::UnsupportedMessage(_)
        ));
    }
    #[test]
    fn keep_in_chat_projects_as_message_updates_relative_to_the_acting_sender() {
        use crate::model::{
            ids::{ChatId, DeviceAddress, MessageId},
            jid::Jid,
            message::{Direction, MessageChange, MessageKey, MessageRef},
        };
        let sender = Jid::parse("15555550100@s.whatsapp.net").unwrap();
        let target = |direction| MessageRef {
            key: MessageKey {
                chat: ChatId::from_jid(&sender).unwrap(),
                sender: None,
                direction,
                id: MessageId::new("71C7E1A34E0332A8821B812F2E028952").unwrap(),
            },
        };
        // The sender keeps a message that was ours (their fromMe=false).
        let theirs_on_ours = super::super::chat_settings::keep_payload(
            &sender,
            &target(Direction::Incoming),
            true,
            5,
        );
        let SyncEvent::MessageUpdated(update) = event(b"fixture", &node(), &theirs_on_ours) else {
            panic!("keep did not project");
        };
        assert_eq!(update.key.direction, Direction::Outgoing);
        assert_eq!(update.key.sender, None);
        assert_eq!(update.key.id.as_str(), "71C7E1A34E0332A8821B812F2E028952");
        assert_eq!(update.server_timestamp, Some(Timestamp(123000)));
        assert_eq!(
            update.change,
            MessageChange::KeepInChat {
                by: DeviceAddress::from_jid(&sender).unwrap(),
                kept: true,
                sender_timestamp: Some(Timestamp(5)),
                update_id: Some(MessageId::new("fixture").unwrap()),
            }
        );
        // Literal BV3 timestamp omission/zero are distinct received facts.
        // The action ID never replaces the original target's ID.
        for (hex, expected) in [
            ("9a03120a0e0a07323232406c69641a036162631001", None),
            (
                "9a03140a0e0a07323232406c69641a0361626310011800",
                Some(Timestamp(0)),
            ),
        ] {
            let payload = hex::decode(hex).unwrap();
            let SyncEvent::MessageUpdated(update) = event(b"fixture", &node(), &payload) else {
                panic!("literal keep did not project");
            };
            assert_eq!(update.key.id.as_str(), "abc");
            assert_eq!(update.server_timestamp, Some(Timestamp(123000)));
            assert!(matches!(update.change, MessageChange::KeepInChat {
                sender_timestamp, update_id: Some(ref id), ..
            } if sender_timestamp == expected && id.as_str() == "fixture"));
        }
        // Undoing a keep on their own message (their fromMe=true).
        let undo = super::super::chat_settings::keep_payload(
            &sender,
            &target(Direction::Outgoing),
            false,
            5,
        );
        let SyncEvent::MessageUpdated(update) = event(b"fixture", &node(), &undo) else {
            panic!("undo did not project");
        };
        assert_eq!(update.key.direction, Direction::Incoming);
        assert_eq!(
            update.key.sender,
            Some(DeviceAddress::from_jid(&sender).unwrap())
        );
        assert!(matches!(
            update.change,
            MessageChange::KeepInChat { kept: false, .. }
        ));
        // A keep-in-chat message mixed with text stays opaque.
        let mut mixed = theirs_on_ours.clone();
        mixed.extend_from_slice(b"\x0a\x04test");
        assert!(matches!(
            event(b"fixture", &node(), &mixed),
            SyncEvent::UnsupportedMessage(_)
        ));
    }

    #[test]
    fn aliasless_lid_vote_finds_legacy_poll_without_changing_its_message_key() {
        use crate::model::{
            jid::Jid,
            message::{MessageChange, MessageRef},
        };
        let dir = tempfile::tempdir().unwrap();
        let store = ProtocolStore::open(OpenOptions {
            path: dir.path().join("legacy-poll.redb"),
            account_id: AccountId::new("legacy-poll").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([21; 32]))),
            create: true,
        })
        .unwrap();
        let phone = Jid::parse("15555550101@s.whatsapp.net").unwrap();
        let lid = Jid::parse("123456789@lid").unwrap();
        let options = vec!["Yes".into(), "No".into()];
        let creation =
            super::super::polls::creation_payload("Lunch?", &options, 0, [5; 32]).unwrap();
        let original = Node::new("message")
            .attr("from", lid.clone())
            .attr("sender_pn", phone.clone())
            .attr("id", "LEGACYPOLL");
        let route =
            crate::binary::Encoder::new(crate::binary::TokenDictionary::comparison_2_26_37_71())
                .encode(&original)
                .unwrap();
        let original_key = format!("received:{phone}:LEGACYPOLL");
        store
            .write(|tx| {
                tx.put_json(
                    Table::Checkpoints,
                    original_key.as_bytes(),
                    1,
                    &serde_json::json!({"status":"decrypted","protobuf":creation,"route":route}),
                )?;
                tx.put_json(
                    Table::Checkpoints,
                    format!("authenticated-lid:{lid}").as_bytes(),
                    1,
                    &phone,
                )?;
                publish(tx, original_key.as_bytes(), &original, &creation)?;
                Ok(())
            })
            .unwrap();
        let encrypted = super::super::polls::encrypt_vote(
            &[5; 32],
            "LEGACYPOLL",
            &phone,
            &lid,
            &options[..1],
            [8; 12],
        )
        .unwrap();
        let target = MessageRef {
            key: MessageKey {
                chat: ChatId::from_jid(&phone).unwrap(),
                sender: None,
                direction: Direction::Outgoing,
                id: MessageId::new("LEGACYPOLL").unwrap(),
            },
        };
        let payload = super::super::polls::vote_payload(&phone, &target, encrypted, 7);
        let vote = Node::new("message")
            .attr("from", lid.clone())
            .attr("id", "LIDVOTE");
        store
            .write(|tx| {
                publish(
                    tx,
                    format!("received:{lid}:LIDVOTE").as_bytes(),
                    &vote,
                    &payload,
                )
            })
            .unwrap();
        let events = store
            .read_events(
                &ConsumerId::new("legacy-poll-check").unwrap(),
                EventCursor::START,
                10,
            )
            .unwrap()
            .events;
        let SyncEvent::MessageUpdated(update) = &events.last().unwrap().event else {
            panic!("legacy poll vote not projected")
        };
        assert_eq!(update.key.chat, ChatId::from_jid(&phone).unwrap());
        assert_eq!(
            update.key.sender,
            Some(DeviceAddress::from_jid(&phone).unwrap())
        );
        assert_eq!(update.key.id.as_str(), "LEGACYPOLL");
        assert_eq!(
            update.change,
            MessageChange::PollVote {
                by: DeviceAddress::from_jid(&lid).unwrap(),
                selected: vec!["Yes".into()],
                unresolved: vec![]
            }
        );
        assert_eq!(events.len(), 2);
    }

    #[test]
    fn timed_direct_vote_checks_stanza_time_before_projecting() {
        for tag in [49, 60, 64, 93, 111, 119] {
            for answer in [None, Some("Yes"), Some("No")] {
                for image in [false, true] {
                    check_timed_direct_vote(tag, answer, image);
                }
            }
        }
    }

    fn check_timed_direct_vote(tag: u32, answer: Option<&str>, image: bool) {
        use super::super::polls;
        use crate::model::{jid::Jid, message::MessageRef};
        let dir = tempfile::tempdir().unwrap();
        let store = ProtocolStore::open(OpenOptions {
            path: dir.path().join("timed.redb"),
            account_id: AccountId::new("timed").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([3; 32]))),
            create: true,
        })
        .unwrap();
        let peer = Jid::parse("15555550101@s.whatsapp.net").unwrap();
        let options = vec!["Yes".to_owned(), "No".to_owned()];
        let ordinary = polls::creation_payload("Lunch?", &options, 1, [5; 32]).unwrap();
        let mut body = context::field(&ordinary, 64).unwrap().to_vec();
        if image {
            body.clear();
            prost::encoding::string::encode(2, &"Lunch?".into(), &mut body);
            // Independent Android NO_WRAP SHA-256 fixtures for No, then Yes.
            let swapped = [
                "HqRCoTSyoYS9XUAQRAHyo3+8Cczz9LydoWHGCZvjaR0=",
                "haOas0XWcv+MqbnGh2863Kz0XufB4tvSQI/TOL1V4H4=",
            ];
            for (name, other) in options.iter().zip(swapped) {
                let mut choice = Vec::new();
                prost::encoding::string::encode(1, name, &mut choice);
                prost::encoding::string::encode(2, &other.to_owned(), &mut choice);
                prost::encoding::bytes::encode(3, &choice, &mut body);
            }
            prost::encoding::uint32::encode(4, &1, &mut body);
            prost::encoding::int32::encode(6, &2, &mut body);
        }
        prost::encoding::int64::encode(9, &2000, &mut body);
        if let Some(answer) = answer {
            let mut choice = Vec::new();
            prost::encoding::string::encode(1, &answer.to_owned(), &mut choice);
            if image {
                prost::encoding::string::encode(2, &"opaque".into(), &mut choice);
            } else {
                prost::encoding::int32::encode(6, &1, &mut body);
            }
            prost::encoding::int32::encode(7, &1, &mut body);
            prost::encoding::bytes::encode(8, &choice, &mut body);
        }
        let mut timed = Vec::new();
        prost::encoding::bytes::encode(
            35,
            &context::field(&ordinary, 35).unwrap().to_vec(),
            &mut timed,
        );
        if tag == 93 {
            let mut inner = Vec::new();
            prost::encoding::bytes::encode(49, &body, &mut inner);
            body.clear();
            prost::encoding::bytes::encode(1, &inner, &mut body);
        }
        prost::encoding::bytes::encode(tag, &body, &mut timed);
        assert!(polls::decode_poll(&timed).is_none());
        let target = MessageRef {
            key: MessageKey {
                chat: ChatId::from_jid(&peer).unwrap(),
                sender: None,
                direction: Direction::Outgoing,
                id: MessageId::new("TIMED").unwrap(),
            },
        };
        let key = format!("received:{peer}:VOTE");
        store
            .write(|tx| {
                tx.put_json(
                    Table::Checkpoints,
                    format!("received:{peer}:TIMED").as_bytes(),
                    1,
                    &serde_json::json!({"status":"decrypted","protobuf":timed}),
                )?;
                let over_limit =
                    polls::encrypt_vote(&[5; 32], "TIMED", &peer, &peer, &options, [7; 12])?;
                let body = polls::vote_payload(&peer, &target, over_limit, 1);
                let n = Node::new("message")
                    .attr("from", peer.clone())
                    .attr("id", "MULTI")
                    .attr("t", "1");
                let ctx = poll_context(tx, &n, &body)?.unwrap();
                assert!(poll_vote_event(key.as_bytes(), &n, &body, &ctx).is_none());
                for (time, embedded, accepted) in [
                    (Some("1"), 9000, true),
                    (Some("2"), 9000, true),
                    (Some("3"), 1, false),
                    (None, 1, false),
                    (Some("bad"), 1, false),
                    (Some("2305843009213693952"), 1, false),
                    (Some("-2305843009213693952"), 1, false),
                    (Some("-1"), 1, false),
                ] {
                    let vote = polls::encrypt_vote(
                        &[5; 32],
                        "TIMED",
                        &peer,
                        &peer,
                        &options[..1],
                        [8; 12],
                    )
                    .unwrap();
                    let payload = polls::vote_payload(&peer, &target, vote, embedded);
                    let mut n = Node::new("message")
                        .attr("from", peer.clone())
                        .attr("id", "VOTE");
                    if let Some(t) = time {
                        n = n.attr("t", t);
                    }
                    let ctx = poll_context(tx, &n, &payload)?.unwrap();
                    let result = poll_vote_event(key.as_bytes(), &n, &payload, &ctx);
                    assert_eq!(
                        matches!(result, Some(SyncEvent::MessageUpdated(update))
                            if matches!(&update.change, crate::model::message::MessageChange::PollVote {
                                selected, unresolved, ..
                            } if selected.as_slice() == ["Yes"] && unresolved.is_empty())),
                        accepted,
                        "{time:?}"
                    );
                }
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn polls_project_as_new_messages_and_votes_decrypt_with_the_saved_secret() {
        use crate::model::{jid::Jid, message::MessageChange};
        let dir = tempfile::tempdir().unwrap();
        let store = ProtocolStore::open(OpenOptions {
            path: dir.path().join("polls.redb"),
            account_id: AccountId::new("test").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([3; 32]))),
            create: true,
        })
        .unwrap();
        // Their poll creation projects as a new message with poll content.
        let options = vec!["Yes".to_owned(), "No".to_owned()];
        let creation =
            super::super::polls::creation_payload("Lunch?", &options, 0, [5; 32]).unwrap();
        let SyncEvent::NewMessage(message) = event(b"fixture", &node(), &creation) else {
            panic!("poll did not project");
        };
        assert_eq!(
            message.content,
            MessageContent::Poll {
                name: "Lunch?".into(),
                options: options.clone(),
                selectable_count: 0
            }
        );
        // A vote on our own poll decrypts with the persisted secret and creator ids.
        let our_pn = Jid::parse("15555550100@s.whatsapp.net").unwrap();
        let voter = Jid::parse("15555550101@s.whatsapp.net").unwrap();
        let secret_bytes = vec![9u8; 32];
        store
            .write(|tx| {
                tx.put_json(
                    Table::Checkpoints,
                    b"poll-secret:OURPOLL",
                    1,
                    &serde_json::json!({
                        "secret": secret_bytes,
                        "options": options,
                        "name": "Lunch?",
                        "chat": voter.to_string(),
                        "creator_pn": our_pn.to_string(),
                    }),
                )
            })
            .unwrap();
        let enc = super::super::polls::encrypt_vote(
            &[9; 32],
            "OURPOLL",
            &our_pn,
            &voter,
            &options[1..],
            [1; 12],
        )
        .unwrap();
        let target = crate::model::message::MessageRef {
            key: MessageKey {
                chat: ChatId::from_jid(&voter).unwrap(),
                sender: None,
                direction: Direction::Incoming,
                id: MessageId::new("OURPOLL").unwrap(),
            },
        };
        // From the voter's perspective our poll is not theirs: fromMe=false.
        let payload = super::super::polls::vote_payload(&our_pn, &target, enc, 7);
        let vote_node = Node::new("message")
            .attr("from", voter.clone())
            .attr("id", "VOTE1")
            .attr("t", "123");
        let mut update =
            <super::super::polls::Envelope as prost::Message>::decode(payload.as_slice()).unwrap();
        for (name, accepted) in [("Lunch", false), ("Lunch?", true)] {
            let mut bytes = vec![10, 32];
            bytes.extend(super::super::polls::option_hash(name));
            update.update.as_mut().unwrap().metadata = Some(bytes);
            let wire = prost::Message::encode_to_vec(&update);
            assert_eq!(
                store
                    .write(|tx| Ok(poll_context(tx, &vote_node, &wire)?.is_some()))
                    .unwrap(),
                accepted
            );
        }
        let payload = prost::Message::encode_to_vec(&update);
        assert!(
            store
                .write(|tx| publish(
                    tx,
                    b"received:15555550101@s.whatsapp.net:VOTE1",
                    &vote_node,
                    &payload
                ))
                .unwrap()
        );
        let consumer = ConsumerId::new("polls").unwrap();
        let events = store
            .read_events(&consumer, EventCursor::START, 10)
            .unwrap()
            .events;
        let SyncEvent::MessageUpdated(update) = &events.last().unwrap().event else {
            panic!(
                "vote did not project: {:?}",
                events.last().map(|e| e.event.kind())
            );
        };
        assert_eq!(update.key.id.as_str(), "OURPOLL");
        assert_eq!(update.key.direction, Direction::Outgoing);
        assert_eq!(
            update.change,
            MessageChange::PollVote {
                by: DeviceAddress::from_jid(&voter).unwrap(),
                selected: vec!["No".into()],
                unresolved: vec![]
            }
        );
        // A vote we cannot decrypt stays opaque rather than guessing.
        let enc = super::super::polls::encrypt_vote(
            &[8; 32],
            "OURPOLL",
            &our_pn,
            &voter,
            &options[..1],
            [2; 12],
        )
        .unwrap();
        let payload = super::super::polls::vote_payload(&our_pn, &target, enc, 8);
        let node2 = Node::new("message")
            .attr("from", voter.clone())
            .attr("id", "VOTE2");
        store
            .write(|tx| {
                publish(
                    tx,
                    b"received:15555550101@s.whatsapp.net:VOTE2",
                    &node2,
                    &payload,
                )
            })
            .unwrap();
        let events = store
            .read_events(&consumer, EventCursor::START, 10)
            .unwrap()
            .events;
        assert!(matches!(
            events.last().unwrap().event,
            SyncEvent::UnsupportedMessage(_)
        ));
        use crate::store::poll::DirectPollTally;
        let id = MessageId::new("OURPOLL").unwrap();
        let tally = |db: &ProtocolStore| {
            db.read(|tx| DirectPollTally::read(tx, &target.key.chat, Direction::Outgoing, &id))
                .unwrap()
                .unwrap()
        };
        assert_eq!(tally(&store).counts["No"], 1);
        let cast = |tx: &mut WriteTx<'_>, n: u8, ms: i64, names: &[String]| -> Result<bool> {
            let encrypted = super::super::polls::encrypt_vote(
                &[9; 32], "OURPOLL", &our_pn, &voter, names, [n; 12],
            )?;
            let body = super::super::polls::vote_payload(&our_pn, &target, encrypted, ms);
            let node = Node::new("message")
                .attr("from", voter.clone())
                .attr("id", format!("VOTE{n}"))
                .attr("t", "456");
            publish(
                tx,
                format!("received:{voter}:VOTE{n}").as_bytes(),
                &node,
                &body,
            )
        };
        let aborted: Result<()> = store.write(|tx| {
            assert!(cast(tx, 3, 8, &options[..1])?);
            Err(Error::Cancelled)
        });
        assert!(aborted.is_err());
        assert_eq!(tally(&store).counts["No"], 1);
        store.write(|tx| cast(tx, 3, 8, &options[..1])).unwrap();
        store.write(|tx| cast(tx, 4, 7, &[])).unwrap();
        store
            .write(|tx| cast(tx, 5, 9, &["unknown".into()]))
            .unwrap();
        let latest = tally(&store);
        assert_eq!(latest.voters, 1);
        assert_eq!(latest.counts.len(), 1);
        assert_eq!(latest.counts["Yes"], 1);
        assert_eq!(format!("{latest:?}"), "DirectPollTally([redacted])");
        store
            .write(|tx| cast(tx, 6, 8, &["No".into(), "No".into()]))
            .unwrap();
        assert_eq!(tally(&store).counts["Yes"], 1);
        store.write(|tx| cast(tx, 9, 8, &["No".into()])).unwrap();
        assert_eq!(tally(&store).counts["No"], 1);
        assert!(
            store
                .read(|tx| DirectPollTally::read(tx, &target.key.chat, Direction::Incoming, &id))
                .unwrap()
                .is_none()
        );
        drop(store);
        let store = ProtocolStore::open(OpenOptions {
            path: dir.path().join("polls.redb"),
            account_id: AccountId::new("test").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([3; 32]))),
            create: false,
        })
        .unwrap();
        assert_eq!(tally(&store).counts["No"], 1);
        store.write(|tx| cast(tx, 7, 10, &[])).unwrap();
        assert_eq!(tally(&store).voters, 0);
        assert!(tally(&store).counts.is_empty());
        store.write(|tx| cast(tx, 8, 9, &options)).unwrap();
        assert_eq!(tally(&store).voters, 0);
    }
    #[test]
    fn event_and_marker_rollback_together_and_survive_restart_once() {
        let dir = tempfile::tempdir().unwrap();
        let options = || OpenOptions {
            path: dir.path().join("events.redb"),
            account_id: AccountId::new("test").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([3; 32]))),
            create: true,
        };
        let store = ProtocolStore::open(options()).unwrap();
        let result: Result<()> = store.write(|tx| {
            publish(tx, b"fixture", &node(), b"\x0a\x04test")?;
            Err(Error::Cancelled)
        });
        assert!(result.is_err());
        let consumer = ConsumerId::new("test").unwrap();
        assert!(
            store
                .read_events(&consumer, EventCursor::START, 10)
                .unwrap()
                .events
                .is_empty()
        );
        assert!(
            store
                .write(|tx| publish(tx, b"fixture", &node(), b"\x0a\x04test"))
                .unwrap()
        );
        drop(store);
        let store = ProtocolStore::open(options()).unwrap();
        assert!(
            !store
                .write(|tx| publish(tx, b"fixture", &node(), b"\x0a\x04test"))
                .unwrap()
        );
        assert_eq!(
            store
                .read_events(&consumer, EventCursor::START, 10)
                .unwrap()
                .events
                .len(),
            1
        );
        store
            .write(|tx| {
                // Message.image (3) raw bytes: an opaque placeholder, used only
                // to exercise the marker-upgrade path below.
                publish(tx, b"upgrade", &node(), b"\x1a\x04keys")?;
                let mut marker: serde_json::Value =
                    tx.get_json(Table::Inbox, b"upgrade", 1)?.unwrap();
                marker.as_object_mut().unwrap().remove("kind");
                tx.put_json(Table::Inbox, b"upgrade", 1, &marker)
            })
            .unwrap();
        assert!(
            store
                .write(|tx| publish(tx, b"upgrade", &node(), b"\x0a\x04test"))
                .unwrap()
        );
        assert!(
            !store
                .write(|tx| publish(tx, b"upgrade", &node(), b"\x0a\x04test"))
                .unwrap()
        );
    }
    #[test]
    fn historical_backfill_uses_original_route_and_never_consumed_payloads() {
        let dir = tempfile::tempdir().unwrap();
        let store = ProtocolStore::open(OpenOptions {
            path: dir.path().join("history.redb"),
            account_id: AccountId::new("test").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([8; 32]))),
            create: true,
        })
        .unwrap();
        let key = b"received:15555550100@s.whatsapp.net:fixture";
        let original = Node::new("message")
            .attr("from", "12345@lid")
            .attr("sender_pn", "15555550100@s.whatsapp.net")
            .attr("id", "fixture");
        let route =
            crate::binary::Encoder::new(crate::binary::TokenDictionary::comparison_2_26_37_71())
                .encode(&original)
                .unwrap();
        let saved = serde_json::json!({"status":"decrypted","route":route,"protobuf":b"\x0a\x04test".to_vec()});
        store
            .write(|tx| tx.put_json(Table::Checkpoints, key, 1, &saved))
            .unwrap();
        assert!(restore(&store, key, &saved).unwrap());
        assert!(!restore(&store, key, &saved).unwrap());
        assert!(
            restore(
                &store,
                b"received:15555550101@s.whatsapp.net:fixture",
                &saved
            )
            .is_err()
        );
        let mapping: crate::model::jid::Jid = store
            .read(|tx| tx.get_json(Table::Checkpoints, b"authenticated-lid:12345@lid", 1))
            .unwrap()
            .unwrap();
        assert_eq!(mapping.to_string(), "15555550100@s.whatsapp.net");
        let consumed = serde_json::json!({"status":"consumed","route":route});
        assert!(!restore(&store, key, &consumed).unwrap());
        let consumer = ConsumerId::new("test").unwrap();
        assert_eq!(
            store
                .read_events(&consumer, EventCursor::START, 10)
                .unwrap()
                .events
                .len(),
            1
        );
    }

    #[test]
    fn group_quoted_reply_attributes_the_quote_to_its_author_not_the_replier() {
        use crate::model::{
            ids::{ChatId, DeviceAddress},
            jid::Jid,
            message::Direction,
        };
        // In a group, member A replies quoting member B. The quote must be keyed
        // to B (contextInfo.participant), not to A (the stanza sender).
        let own = Jid::parse("77700000001@lid").unwrap();
        let author = Jid::parse("15555550102@s.whatsapp.net").unwrap();
        let payload = super::super::quotes::reply_payload(
            "agreed",
            "ABCDEF",
            "15555550102@s.whatsapp.net",
            super::super::quotes::conversation("original"),
        );
        let SyncEvent::NewMessage(message) = project(
            b"fixture",
            &group_node(),
            &payload,
            None,
            None,
            None,
            std::slice::from_ref(&own),
        ) else {
            panic!("expected a group message")
        };
        let MessageContent::Text { body, quoted, .. } = message.content else {
            panic!("expected text")
        };
        assert_eq!(body, "agreed");
        // The reply itself is from the stanza participant.
        assert_eq!(
            message.key.sender,
            Some(
                DeviceAddress::from_jid(&Jid::parse("15555550100@s.whatsapp.net").unwrap())
                    .unwrap()
            )
        );
        let quoted = quoted.expect("quoted reference");
        assert_eq!(quoted.key.direction, Direction::Incoming);
        // The quoted message belongs to its author, a third member.
        assert_eq!(
            quoted.key.sender,
            Some(DeviceAddress::from_jid(&author).unwrap())
        );
        // Both live in the group chat.
        let group = Jid::parse("120363000000000001@g.us").unwrap();
        assert_eq!(quoted.key.chat, ChatId::from_jid(&group).unwrap());
    }
    #[test]
    fn quoted_reply_projects_text_with_the_quoted_reference() {
        use crate::model::{
            ids::{ChatId, DeviceAddress},
            message::Direction,
        };
        let own = crate::model::jid::Jid::parse("77700000001@lid").unwrap();
        let sender = crate::model::jid::Jid::parse("15555550100@s.whatsapp.net").unwrap();
        let reply = |participant: &str| {
            super::super::quotes::reply_payload(
                "ok",
                "ABCDEF",
                participant,
                super::super::quotes::conversation("hi"),
            )
        };
        // Their reply to our message: participant is our LID.
        let SyncEvent::NewMessage(message) = project(
            b"fixture",
            &node(),
            &reply("77700000001@lid"),
            None,
            None,
            None,
            std::slice::from_ref(&own),
        ) else {
            panic!("expected message")
        };
        let MessageContent::Text { body, quoted, .. } = message.content else {
            panic!("expected text")
        };
        assert_eq!(body, "ok");
        let quoted = quoted.expect("quoted reference");
        assert_eq!(quoted.key.direction, Direction::Outgoing);
        assert_eq!(quoted.key.sender, None);
        assert_eq!(quoted.key.id.as_str(), "ABCDEF");
        assert_eq!(quoted.key.chat, ChatId::from_jid(&sender).unwrap());
        // Their reply to their own message: participant is the sender.
        let SyncEvent::NewMessage(message) = project(
            b"fixture",
            &node(),
            &reply("15555550100@s.whatsapp.net"),
            None,
            None,
            None,
            &[own],
        ) else {
            panic!("expected message")
        };
        let MessageContent::Text { quoted, .. } = message.content else {
            panic!("expected text")
        };
        let quoted = quoted.expect("quoted reference");
        assert_eq!(quoted.key.direction, Direction::Incoming);
        assert_eq!(
            quoted.key.sender,
            Some(DeviceAddress::from_jid(&sender).unwrap())
        );
        // Plain text keeps no quote.
        let SyncEvent::NewMessage(message) = event(
            b"fixture",
            &node(),
            &super::super::quotes::conversation("plain"),
        ) else {
            panic!("expected message")
        };
        assert!(matches!(
            message.content,
            MessageContent::Text { quoted: None, .. }
        ));
    }
}

#[cfg(test)]
mod direct_reaction_target_tests {
    use super::*;
    use crate::{
        model::{
            ids::{AccountId, EventCursor},
            jid::Jid,
            message::{MessageChange, MessageRef},
        },
        store::{ConsumerId, MasterKey, OpenOptions, ProtocolStore, StaticKeySource},
    };

    #[test]
    fn direct_reaction_keeps_original_target_and_actual_reactor_without_rewriting_history() {
        for case in [
            "legacy",
            "consumed",
            "canonical",
            "absent",
            "foreign",
            "ambiguous",
            "missing_route",
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("reaction.redb");
            let open = |create| {
                ProtocolStore::open(OpenOptions {
                    path: path.clone(),
                    account_id: AccountId::new("fixture").unwrap(),
                    key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                        [17; 32],
                    ))),
                    create,
                })
                .unwrap()
            };
            let store = open(true);
            let lid = Jid::parse("12345@lid").unwrap();
            let phone = Jid::parse("15555550101@s.whatsapp.net").unwrap();
            let target_id = MessageId::new("ORIGINAL").unwrap();
            let legacy_key = format!("received:{phone}:{target_id}");
            let canonical_key = format!("received:{lid}:{target_id}");
            let original = Node::new("message")
                .attr("id", target_id.as_str())
                .attr(
                    "from",
                    if case == "foreign" {
                        Jid::parse("54321@lid").unwrap()
                    } else {
                        lid.clone()
                    },
                )
                .attr("sender_pn", phone.clone());
            let route = crate::binary::Encoder::new(
                crate::binary::TokenDictionary::comparison_2_26_37_71(),
            )
            .encode(&original)
            .unwrap();
            // Trusted historical-record fixture, not an unauthenticated capture
            // promoted by the receive path. No ratchet is advanced by publish.
            store.write(|tx| {
                tx.put_json(Table::Checkpoints, format!("authenticated-lid:{lid}").as_bytes(), 1, &phone)?;
                if matches!(case, "legacy"|"consumed"|"foreign"|"ambiguous"|"missing_route") {
                    let mut saved = serde_json::json!({"status":"decrypted", "route":route, "protobuf":b"\x0a\x04test".to_vec()});
                    if case=="consumed" { saved["status"]="consumed".into();saved.as_object_mut().unwrap().remove("protobuf"); }
                    if case=="missing_route" { saved.as_object_mut().unwrap().remove("route"); }
                    tx.put_json(Table::Checkpoints, legacy_key.as_bytes(), 1, &saved)?;
                }
                if matches!(case,"canonical"|"ambiguous") {
                    tx.put_json(Table::Checkpoints, canonical_key.as_bytes(), 1, &serde_json::json!({"status":"decrypted"}))?;
                }
                Ok(())
            }).unwrap();
            let before = store.read(|tx| tx.scan(Table::Checkpoints, 1, 20)).unwrap();
            let node = Node::new("message")
                .attr("from", lid.clone())
                .attr("id", "REACTION");
            let key = format!("received:{lid}:REACTION");
            // fromMe=true is the remote sender's own incoming target. The
            // payload builder's local Outgoing direction produces that bit.
            let target = MessageRef {
                key: MessageKey {
                    chat: ChatId::from_jid(&lid).unwrap(),
                    sender: None,
                    direction: Direction::Outgoing,
                    id: target_id.clone(),
                },
            };
            let payload =
                super::super::reactions::payload(&lid, &lid, &target, Some("👍"), 7).unwrap();
            let result = store.write(|tx| publish(tx, key.as_bytes(), &node, &payload));
            if matches!(case, "ambiguous" | "missing_route") {
                let reason = result.unwrap_err().to_string();
                assert!(reason.contains(if case == "ambiguous" {
                    "multiple authenticated direct inbox records"
                } else {
                    "legacy direct inbox route unavailable"
                }));
                assert_eq!(
                    store.read(|tx| tx.journal_head()).unwrap(),
                    EventCursor::START
                );
                assert!(
                    store
                        .read(|tx| tx.get(Table::Inbox, key.as_bytes(), 1))
                        .unwrap()
                        .is_none()
                );
                continue;
            }
            assert!(result.unwrap());
            assert_eq!(
                store.read(|tx| tx.scan(Table::Checkpoints, 1, 20)).unwrap(),
                before
            );
            drop(store);
            let store = open(false);
            assert!(
                !store
                    .write(|tx| publish(tx, key.as_bytes(), &node, &payload))
                    .unwrap()
            );
            let events = store
                .read_events(&ConsumerId::new("fixture").unwrap(), EventCursor::START, 10)
                .unwrap()
                .events;
            assert_eq!(events.len(), 1);
            let SyncEvent::MessageUpdated(update) = &events[0].event else {
                panic!("expected reaction")
            };
            let expected = if matches!(case, "legacy" | "consumed") {
                &phone
            } else {
                &lid
            };
            assert_eq!(update.key.chat, ChatId::from_jid(expected).unwrap());
            assert_eq!(
                update.key.sender,
                Some(DeviceAddress::from_jid(expected).unwrap())
            );
            assert_eq!(update.key.direction, Direction::Incoming);
            assert_eq!(update.key.id, target_id);
            assert_eq!(
                update.change,
                MessageChange::Reaction {
                    by: DeviceAddress::from_jid(&lid).unwrap(),
                    emoji: Some("👍".into())
                }
            );
            assert_eq!(
                store.read(|tx| tx.scan(Table::Checkpoints, 1, 20)).unwrap(),
                before
            );
            // Without a saved outgoing intent, outgoing targets do not acquire
            // this selector. Status, group and companion actors remain separate.
            let ours = MessageRef {
                key: MessageKey {
                    direction: Direction::Incoming,
                    ..target.key.clone()
                },
            };
            let ours = super::super::reactions::payload(&lid, &lid, &ours, None, 7).unwrap();
            store
                .write(|tx| {
                    assert!(direct_reaction_target(tx, &node, &ours)?.is_none());
                    assert!(
                        direct_reaction_target(
                            tx,
                            &node.clone().attr("from", "12345:3@lid"),
                            &payload
                        )?
                        .is_none()
                    );
                    assert!(
                        direct_reaction_target(
                            tx,
                            &node
                                .clone()
                                .attr("from", "120363000000000001@g.us")
                                .attr("participant", lid.clone()),
                            &payload
                        )?
                        .is_none()
                    );
                    let status = super::super::reactions::payload(
                        &lid,
                        &Jid::parse("status@broadcast")?,
                        &target,
                        None,
                        7,
                    )?;
                    assert!(direct_reaction_target(tx, &node, &status)?.is_none());
                    Ok(())
                })
                .unwrap();
        }
    }
}

#[cfg(test)]
mod outgoing_reaction_tests {
    use super::*;
    use crate::{
        model::{
            ids::{AccountId, ClientRequestId},
            jid::Jid,
            message::{MessageChange, MessageRef},
            send::{AttemptProgress, DeliveryFact, DeliveryFactKind, SendRequest},
        },
        outbox::Outbox,
        profile::Limits,
        store::{ConsumerId, MasterKey, OpenOptions, ProtocolStore, StaticKeySource},
    };
    #[test]
    fn outgoing_reactions_use_original_intents_and_only_authenticated_namespace_pairs() {
        for case in [
            "mapped",
            "reverse",
            "same_pn",
            "same_lid",
            "unattributed",
            "alias_only",
            "foreign_pn",
            "foreign_lid",
            "invalid_map",
            "duplicate",
            "absent",
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("outgoing.redb");
            let open = |create| {
                ProtocolStore::open(OpenOptions {
                    path: path.clone(),
                    account_id: AccountId::new("fixture").unwrap(),
                    key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                        [19; 32],
                    ))),
                    create,
                })
                .unwrap()
            };
            let store = open(true);
            let ob = Outbox::new("saved-namespace", Limits::default());
            let phone = Jid::parse("15555550101@s.whatsapp.net").unwrap();
            let lid = Jid::parse("12345@lid").unwrap();
            let actor = if matches!(case, "reverse" | "same_pn") {
                phone.clone()
            } else {
                lid.clone()
            };
            let original = match case {
                "reverse" | "same_lid" => lid.clone(),
                "foreign_lid" => Jid::parse("54321@lid").unwrap(),
                "foreign_pn" => Jid::parse("15555550102@s.whatsapp.net").unwrap(),
                _ => phone.clone(),
            };
            let wire = MessageId::new("ORIGINAL-OWN").unwrap();
            let request = SendRequest {
                client_request_id: ClientRequestId::new("original-request").unwrap(),
                chat: ChatId::from_jid(&original).unwrap(),
                content: MessageContent::Text {
                    body: "private original body".into(),
                    quoted: None,
                    style: Default::default(),
                },
            };
            let ticket = store.write(|tx| ob.enqueue(tx, &request)).unwrap().0;
            store
                .write(|tx| {
                    let mut entry = ob.get_mut(tx, ticket.local_id)?.unwrap();
                    entry.wire_id = Some(wire.clone());
                    entry.progress = AttemptProgress::InFlight;
                    entry.facts.push(DeliveryFact {
                        kind: DeliveryFactKind::DeliveryUnknown,
                        device: None,
                        observed_at: Timestamp(7),
                        server_timestamp: None,
                        code: None,
                    });
                    tx.put_json(Table::Outbox, &entry.local_id.0, 1, &entry)?;
                    if case == "duplicate" {
                        entry.local_id = crate::model::ids::LocalMessageId([42; 16]);
                        tx.put_json(Table::Outbox, &entry.local_id.0, 1, &entry)?;
                    }
                    if matches!(case, "mapped" | "reverse" | "foreign_pn" | "foreign_lid") {
                        tx.put_json(
                            Table::Checkpoints,
                            format!("authenticated-lid:{lid}").as_bytes(),
                            1,
                            &phone,
                        )?;
                    }
                    if case == "invalid_map" {
                        tx.put_json(
                            Table::Checkpoints,
                            format!("authenticated-lid:{lid}").as_bytes(),
                            1,
                            &serde_json::json!({"private":"never echo"}),
                        )?;
                    }
                    Ok(())
                })
                .unwrap();
            let before = store.read(|tx| tx.scan(Table::Outbox, 1, 10)).unwrap();
            let before_head = store.read(|tx| tx.journal_head()).unwrap();
            let target_id = if case == "absent" {
                MessageId::new("UNKNOWN").unwrap()
            } else {
                wire.clone()
            };
            // Local fixture: the remote sender's Incoming perspective yields fromMe=false.
            let target = MessageRef {
                key: MessageKey {
                    chat: ChatId::from_jid(&actor).unwrap(),
                    sender: None,
                    direction: Direction::Incoming,
                    id: target_id.clone(),
                },
            };
            let payload =
                super::super::reactions::payload(&actor, &actor, &target, Some("👍"), 7).unwrap();
            let mut node = Node::new("message")
                .attr("id", "NEW-REACTION")
                .attr("from", actor.clone());
            if case == "alias_only" {
                node = node.attr("sender_pn", phone.clone());
            }
            let key = format!("received:{actor}:NEW-REACTION");
            let result = store.write(|tx| publish(tx, key.as_bytes(), &node, &payload));
            if matches!(case, "invalid_map" | "duplicate") {
                let error = result.unwrap_err().to_string();
                assert!(error.contains(if case == "duplicate" {
                    "duplicate outbox wire id"
                } else {
                    "invalid authenticated LID mapping"
                }));
                assert!(!error.contains("never echo"));
                assert_eq!(store.read(|tx| tx.journal_head()).unwrap(), before_head);
                assert!(
                    store
                        .read(|tx| tx.get(Table::Inbox, key.as_bytes(), 1))
                        .unwrap()
                        .is_none()
                );
            } else {
                assert!(result.unwrap());
                drop(store);
                let store = open(false);
                assert!(
                    !store
                        .write(|tx| publish(tx, key.as_bytes(), &node, &payload))
                        .unwrap()
                );
                let events = store
                    .read_events(&ConsumerId::new("fixture").unwrap(), before_head, 10)
                    .unwrap()
                    .events;
                assert_eq!(events.len(), 1);
                let SyncEvent::MessageUpdated(update) = &events[0].event else {
                    panic!("expected reaction")
                };
                let expected = if matches!(case, "mapped" | "reverse" | "same_pn" | "same_lid") {
                    &original
                } else {
                    &actor
                };
                assert_eq!(update.key.chat, ChatId::from_jid(expected).unwrap());
                assert_eq!(update.key.direction, Direction::Outgoing);
                assert_eq!(update.key.sender, None);
                assert_eq!(update.key.id, target_id);
                assert_eq!(
                    update.change,
                    MessageChange::Reaction {
                        by: DeviceAddress::from_jid(&actor).unwrap(),
                        emoji: Some("👍".into())
                    }
                );
                assert_eq!(
                    store.read(|tx| tx.scan(Table::Outbox, 1, 10)).unwrap(),
                    before
                );
                continue;
            }
            assert_eq!(
                store.read(|tx| tx.scan(Table::Outbox, 1, 10)).unwrap(),
                before
            );
        }
    }
}

#[cfg(test)]
mod own_poll_chat_tests {
    use super::*;
    use crate::{
        model::{
            ids::{AccountId, EventCursor},
            jid::{Jid, JidKind},
            message::{MessageChange, MessageRef},
        },
        store::{ConsumerId, MasterKey, OpenOptions, ProtocolStore, StaticKeySource},
    };
    #[test]
    fn own_poll_votes_keep_original_chat_actual_voter_and_durable_markers() {
        for case in [
            "same_pn",
            "same_lid",
            "mapped",
            "reverse",
            "zero_ad",
            "unattributed",
            "alias_only",
            "foreign",
            "missing_chat",
            "invalid_chat",
            "invalid_map",
            "companion",
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("poll.redb");
            let open = |create| {
                ProtocolStore::open(OpenOptions {
                    path: path.clone(),
                    account_id: AccountId::new("fixture").unwrap(),
                    key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                        [21; 32],
                    ))),
                    create,
                })
                .unwrap()
            };
            let store = open(true);
            let pn = Jid::parse("15555550101@s.whatsapp.net").unwrap();
            let lid = Jid::parse("12345@lid").unwrap();
            let creator = Jid::parse("15555550199@s.whatsapp.net").unwrap();
            let original = if matches!(case, "same_lid" | "reverse") {
                lid.clone()
            } else {
                pn.clone()
            };
            let mut voter = match case {
                "same_pn" | "reverse" => pn.clone(),
                "foreign" => Jid::parse("15555550102@s.whatsapp.net").unwrap(),
                _ => lid.clone(),
            };
            if case == "zero_ad" {
                voter.kind = JidKind::AgentDevice;
            }
            if case == "companion" {
                voter.device = 3;
                voter.kind = JidKind::AgentDevice;
            }
            let mut own = serde_json::json!({"chat":original.to_string(),"secret":vec![9u8;32],"options":["Yes","No"],"creator_pn":creator.to_string()});
            if case == "missing_chat" {
                own.as_object_mut().unwrap().remove("chat");
            }
            if case == "invalid_chat" {
                own["chat"] = serde_json::json!("private invalid chat");
            }
            store
                .write(|tx| {
                    tx.put_json(Table::Checkpoints, b"poll-secret:ORIGINAL", 1, &own)?;
                    if matches!(case, "mapped" | "reverse" | "zero_ad" | "invalid_map") {
                        let value = if case == "invalid_map" {
                            serde_json::json!({"private":"invalid"})
                        } else {
                            serde_json::to_value(&pn).unwrap()
                        };
                        tx.put_json(
                            Table::Checkpoints,
                            b"authenticated-lid:12345@lid",
                            1,
                            &value,
                        )?;
                    }
                    if case == "alias_only" {
                        tx.put_json(
                            Table::Checkpoints,
                            b"lid:15555550101@s.whatsapp.net",
                            1,
                            &lid,
                        )?;
                    }
                    Ok(())
                })
                .unwrap();
            let before = store.read(|tx| tx.scan(Table::Checkpoints, 1, 50)).unwrap();
            let enc = super::super::polls::encrypt_vote(
                &[9; 32],
                "ORIGINAL",
                &creator,
                &voter,
                &["No".into()],
                [3; 12],
            )
            .unwrap();
            let target = MessageRef {
                key: MessageKey {
                    chat: ChatId::from_jid(&original).unwrap(),
                    sender: None,
                    direction: Direction::Incoming,
                    id: MessageId::new("ORIGINAL").unwrap(),
                },
            };
            let payload = super::super::polls::vote_payload(&creator, &target, enc, 7);
            let node = Node::new("message")
                .attr("from", voter.clone())
                .attr("id", "VOTE")
                .attr("t", "123");
            let key = format!("received:{}:VOTE", voter.to_non_ad());
            let result = store.write(|tx| publish(tx, key.as_bytes(), &node, &payload));
            let consumer = ConsumerId::new("fixture").unwrap();
            if matches!(case, "invalid_chat" | "invalid_map") {
                assert!(result.is_err(), "{case}");
                let error = result.unwrap_err().to_string();
                assert!(!error.contains("private"), "{case}");
                assert!(
                    store
                        .read_events(&consumer, EventCursor::START, 10)
                        .unwrap()
                        .events
                        .is_empty()
                );
            } else {
                assert!(result.unwrap(), "{case}");
                let events = store
                    .read_events(&consumer, EventCursor::START, 10)
                    .unwrap()
                    .events;
                let event = &events[0].event;
                if matches!(
                    case,
                    "same_pn" | "same_lid" | "mapped" | "reverse" | "zero_ad"
                ) {
                    let SyncEvent::MessageUpdated(update) = event else {
                        panic!("{case}: missing vote")
                    };
                    assert_eq!(update.key.chat.jid(), &original, "{case}");
                    assert_eq!(update.key.direction, Direction::Outgoing);
                    assert_eq!(update.key.id.as_str(), "ORIGINAL");
                    assert_eq!(update.key.sender, None);
                    assert_eq!(
                        update.change,
                        MessageChange::PollVote {
                            by: DeviceAddress::from_jid(&voter).unwrap(),
                            selected: vec!["No".into()],
                            unresolved: vec![]
                        }
                    );
                } else {
                    assert!(!matches!(event, SyncEvent::MessageUpdated(_)), "{case}");
                }
                drop(store);
                let reopened = open(false);
                assert!(
                    !reopened
                        .write(|tx| publish(tx, key.as_bytes(), &node, &payload))
                        .unwrap(),
                    "{case}"
                );
                assert_eq!(
                    reopened
                        .read_events(&consumer, EventCursor::START, 10)
                        .unwrap()
                        .events
                        .len(),
                    1
                );
                assert_eq!(
                    reopened
                        .read(|tx| tx.scan(Table::Checkpoints, 1, 50))
                        .unwrap(),
                    before,
                    "{case}"
                );
                continue;
            }
            assert_eq!(
                store.read(|tx| tx.scan(Table::Checkpoints, 1, 50)).unwrap(),
                before,
                "{case}"
            );
        }
    }
}
