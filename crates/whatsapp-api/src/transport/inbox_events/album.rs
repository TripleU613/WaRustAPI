//! Android 2.26.43.72 media albums. See docs/protocol/album-links.md.
use super::{MessageContent, Node, WriteTx, collections, parent};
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
struct Envelope {
    #[prost(message, optional, tag = "35")]
    context: Option<Context>,
}
#[derive(prost::Message)]
struct Context {
    #[prost(message, optional, tag = "10")]
    association: Option<Association>,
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
    if !matches!(fields.as_slice(), [3 | 9, 35] | [35, 3 | 9]) {
        return None;
    }
    let a = Envelope::decode(payload).ok()?.context?.association?;
    // 18l.<clinit> 0018 and Ey1.<clinit> 0024 map MEDIA_ALBUM to 1wm.A09.
    (a.kind == 1).then_some(a)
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
    let MessageContent::Media { reference, .. } = &mut message.content else {
        return Ok(());
    };
    if !matches!(reference.kind, MediaKind::Image | MediaKind::Video) {
        return Ok(());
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
        return Ok(());
    };
    let Ok(fields) = crate::signal::direct::payload_fields(&raw) else {
        return Ok(());
    };
    if !matches!(fields.as_slice(), [83] | [83, 35] | [35, 83]) {
        return Ok(());
    }
    let mut n = Node::new("message")
        .attr("from", chat.clone())
        .attr("id", parent_id.as_str());
    if chat.is_group() {
        n = n.attr("participant", actor.clone())
    }
    // FZm.ACi requires a saved parent. Without its original deadline, never
    // project a disappearing parent. FZm.Bfn's index is not a child count.
    if matches!(
        collections::decode(b"album", &n, &raw, &fields, own),
        Some((MessageContent::Album { .. }, None))
    ) {
        reference.album = Some(Box::new(AlbumLink {
            parent_id,
            message_index: a.index,
        }));
    }
    Ok(())
}
