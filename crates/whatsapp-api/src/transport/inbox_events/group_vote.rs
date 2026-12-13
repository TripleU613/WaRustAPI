//! Incoming group polls. See docs/protocol/poll-votes.md.
use super::{
    super::{group_inbox, polls, reactions},
    DeviceAddress, Direction, Node, SyncEvent, Table, WriteTx, poll_creation, stanza_timestamp,
    vote_target, within_poll_deadline,
};
use crate::{
    Result,
    model::{
        jid::Jid,
        message::{MessageChange, MessageUpdate},
    },
};
pub(super) fn project(
    tx: &WriteTx<'_>,
    node: &Node,
    payload: &[u8],
    chat: &Jid,
    actor: &Jid,
    own: &[Jid],
) -> Result<Option<SyncEvent>> {
    if actor.agent != 0 || node.get_attr("edit").is_some() {
        return Ok(None);
    }
    let Some(reference) = vote_target::parse(payload) else {
        return Ok(None);
    };
    let Some(vote) = polls::decode_vote(payload) else {
        return Ok(None);
    };
    // Ban.A01 00b8..00d0 -> Clc.A02 -> BoQ.A00, also used by group reactions.
    let Ok(mut target) = reactions::group_key_for_sender(chat, actor, reference.key, own) else {
        return Ok(None);
    };
    if target.direction != Direction::Incoming {
        return Ok(None);
    }
    let Some(author) = target.sender.as_ref() else {
        return Ok(None);
    };
    let creator = author.to_jid().to_non_ad();
    let selector = Node::new("message")
        .attr("from", chat.clone())
        .attr("participant", creator.clone())
        .attr("id", target.id.as_str());
    let selected = group_inbox::select(&selector, |k| tx.get(Table::Checkpoints, k, 1))?;
    let Some(mut saved) = selected.saved.filter(|s| s["status"] == "decrypted") else {
        return Ok(None);
    };
    let original = group_inbox::original_participant(&saved, |k| tx.get(Table::Checkpoints, k, 1))?;
    target.sender = Some(DeviceAddress::from_jid(&original)?);
    let raw: zeroize::Zeroizing<Vec<u8>> = serde_json::from_value(saved["protobuf"].take())
        .map_err(|_| crate::Error::invalid("poll", "invalid stored group parent"))?;
    let Some(parent) =
        poll_creation::vote_parent(tx, &raw, &saved, &target.chat, &creator, &target.id)?
    else {
        return Ok(None);
    };
    if !reference.revision.matches_saved(&saved, &parent.name)?
        || !within_poll_deadline(node, parent.end)
    {
        return Ok(None);
    }
    let Ok(hashes) = polls::decrypt_vote(
        &parent.secret,
        target.id.as_str(),
        &creator,
        &actor.to_non_ad(),
        &vote,
    ) else {
        return Ok(None);
    };
    if !polls::valid_selection(&hashes, parent.selectable_count) {
        return Ok(None);
    }
    let (selected, unresolved) = polls::resolve_options(&hashes, &parent.options);
    Ok(Some(SyncEvent::MessageUpdated(MessageUpdate {
        key: target,
        change: MessageChange::PollVote {
            by: DeviceAddress::from_jid(actor)?,
            selected,
            unresolved,
        },
        server_timestamp: stanza_timestamp(node),
    })))
}
