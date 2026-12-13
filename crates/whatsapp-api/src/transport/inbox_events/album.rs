//! Android 2.26.43.72 media albums and image polls. See docs/protocol/album-links.md and docs/protocol/android-polls.md.
use super::{MessageContent, Node, WriteTx, collections, parent, poll_creation};
use crate::{
    Result,
    model::{
        ids::MessageId,
        jid::Jid,
        message::{AlbumLink, MediaKind, Message},
    },
};
use prost::Message as _;

// DiW.messageContextInfo -> DiV.messageAssociation -> DiF.dynamicMethod 0046.
#[derive(prost::Message)]
struct Playback {
    // Android DiM.8 drives FOu.CR7 001e..003a and 9JT type 13.
    #[prost(bool, tag = "8")]
    gif: bool,
}
#[derive(prost::Message)]
struct Association {
    #[prost(int32, tag = "1")]
    kind: i32,
    #[prost(message, optional, tag = "2")]
    target: Option<parent::Target>,
    #[prost(int32, optional, tag = "3")]
    index: Option<i32>,
}

fn association(payload: &[u8]) -> Option<Association> {
    let fields = crate::signal::direct::payload_fields(payload).ok()?;
    if !matches!(fields.as_slice(), [3 | 9 | 90, 35] | [35, 3 | 9 | 90]) {
        return None;
    }
    // FZm.CxT accepts images or videos. F3O.A00 maps 13 to gif,
    // which fails F3O.A04. Do not rely on optional display projection.
    if fields.contains(&9)
        && Playback::decode(super::context::field(payload, 9)?)
            .ok()?
            .gif
    {
        return None;
    }
    // Never merge two separate DiF declarations into a synthetic link.
    let outer = super::context::field(payload, 35)?;
    let raw = super::context::field(outer, 10)?;
    super::context::field(raw, 2)?;
    let a = Association::decode(raw).ok()?;
    // 18l.<clinit> 0018 and Ey1.<clinit> 0024 map MEDIA_ALBUM to 1wm.A09.
    // 18l 0092 and Ey1 0078 map MEDIA_POLL (7) to 1wm.A0A.
    (a.kind == if fields.contains(&90) { 7 } else { 1 }).then_some(a)
}

pub(super) fn attach(
    tx: &WriteTx<'_>,
    chat: &Jid,
    actor: &Jid,
    message: &mut Message,
    payload: &[u8],
    own: &[Jid],
    ours: bool,
) -> Result<()> {
    match &message.content {
        MessageContent::Media { reference, .. }
            if matches!(reference.kind, MediaKind::Image | MediaKind::Video) => {}
        MessageContent::PollOptionImage { .. } => {}
        _ => return Ok(()),
    }
    let Some(a) = association(payload) else {
        return Ok(());
    };
    let Some(t) = a.target else { return Ok(()) };
    // Only a sender's own parent in this chat can be associated. Embedded
    // addresses are checks, never selectors for another chat or participant.
    if !t.from_me || t.id.is_empty() || t.id.len() > 128 || t.id == message.key.id.as_str() {
        return Ok(());
    }
    let Ok(parent_id) = MessageId::new(t.id) else {
        return Ok(());
    };
    if let Some(raw) = t.participant.filter(|v| !v.is_empty())
        && Jid::parse(&raw).ok().as_ref() != Some(actor)
    {
        return Ok(());
    }
    if let Some(raw) = t.remote.filter(|v| !v.is_empty()) {
        let Ok(remote) = Jid::parse(&raw) else {
            return Ok(());
        };
        if remote != *chat
            && (ours || chat.is_group() || !own.iter().any(|j| j.to_non_ad() == remote))
        {
            return Ok(());
        }
    }
    let Some(raw) = parent::load(tx, chat, actor, parent_id.as_str(), ours)? else {
        // FZm.ACi requires a saved parent. Keep only the scoped DiF claim
        // for a possible later journal match, never a verified reference.
        if a.kind == 1
            && matches!(message.content, MessageContent::Media { .. })
            && !message.ephemerality.view_once
            && message.ephemerality.expiration_seconds.is_none()
        {
            message.pending_album = Some(Box::new(crate::model::album::PendingAlbum {
                parent_id,
                message_index: a.index,
            }));
        }
        return Ok(());
    };
    let Ok(fields) = crate::signal::direct::payload_fields(&raw) else {
        return Ok(());
    };
    let mut n = Node::new("message")
        .attr("from", chat.clone())
        .attr("id", parent_id.as_str());
    if chat.is_group() {
        n = n.attr("participant", actor.clone())
    }
    match &mut message.content {
        // FZn.ACi requires a saved parent. Do not guess the option from
        // messageIndex, or expose expired or timed parents without a deadline.
        MessageContent::PollOptionImage { image, .. } if a.kind == 7 => {
            if let Some((MessageContent::AndroidPoll { poll, .. }, None)) =
                poll_creation::decode(b"poll", &n, &raw, own)
                && poll.images
                && poll.end_time_ms.is_none_or(|time| time == 0)
            {
                image.parent_id = Some(parent_id);
            }
        }
        // FZm.ACi requires a saved header. FZm.Bfn's index is not a child count.
        MessageContent::Media { reference, .. }
            if a.kind == 1 && matches!(fields.as_slice(), [83] | [83, 35] | [35, 83]) =>
        {
            if matches!(
                collections::decode(b"album", &n, &raw, &fields, own),
                Some((MessageContent::Album { .. }, None))
            ) {
                reference.album = Some(Box::new(AlbumLink {
                    parent_id,
                    message_index: a.index,
                }));
            }
        }
        _ => {}
    }
    Ok(())
}
