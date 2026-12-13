//! Incoming group polls. See docs/protocol/poll-votes.md.
use super::{
    super::{group_inbox, polls, reactions},
    DeviceAddress, Direction, Node, SyncEvent, Table, WriteTx, context, poll_creation,
    stanza_timestamp, within_poll_deadline,
};
use crate::{
    Result,
    model::{
        jid::Jid,
        message::{MessageChange, MessageUpdate},
    },
};
use prost::Message;

fn unique(raw: &[u8], allowed: &[u32]) -> bool {
    crate::signal::direct::payload_fields(raw).is_ok_and(|fields| {
        fields
            .iter()
            .enumerate()
            .all(|(i, n)| allowed.contains(n) && !fields[..i].contains(n))
    })
}

// 2.26.37.71 BWH, BZa and BSp.dynamicMethod. Reject merged keys and edits.
fn key(payload: &[u8]) -> Option<reactions::Key> {
    let raw = context::field(payload, 50)?;
    if !unique(raw, &[1, 2, 3, 4])
        || !unique(context::field(raw, 1)?, &[1, 2, 3, 4])
        || !unique(context::field(raw, 2)?, &[1, 2])
    {
        return None;
    }
    let update = polls::Envelope::decode(payload).ok()?.update?;
    if update.metadata.is_some_and(|m| !m.is_empty()) {
        return None;
    }
    update.poll_creation_message_key
}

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
    let Some(key) = key(payload) else {
        return Ok(None);
    };
    let Some(vote) = polls::decode_vote(payload) else {
        return Ok(None);
    };
    // Ban.A01 00b8..00d0 -> Clc.A02 -> BoQ.A00, also used by group reactions.
    let Ok(mut target) = reactions::group_key_for_sender(chat, actor, key, own) else {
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
    let Some(parent) = poll_creation::vote_parent(tx, &raw, &target.chat, &creator, &target.id)?
    else {
        return Ok(None);
    };
    if !within_poll_deadline(node, parent.end) {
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
