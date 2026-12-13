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

// Android 2.26.43.72 Dea.3 -> DbC.dynamicMethod 0048.
#[derive(Message)]
struct Metadata {
    #[prost(bytes = "vec", optional, tag = "1")]
    name_hash: Option<Vec<u8>>,
    #[prost(string, optional, tag = "2")]
    edit_id: Option<String>,
}

struct VoteTarget {
    key: reactions::Key,
    original_hash: Option<[u8; 32]>,
}

// 2.26.37.71 BWH, BZa and BSp.dynamicMethod. Reject merged keys and edits.
fn key(payload: &[u8]) -> Option<VoteTarget> {
    let raw = context::field(payload, 50)?;
    if !unique(raw, &[1, 2, 3, 4])
        || !unique(context::field(raw, 1)?, &[1, 2, 3, 4])
        || !unique(context::field(raw, 2)?, &[1, 2])
    {
        return None;
    }
    let update = polls::Envelope::decode(payload).ok()?.update?;
    // Dji.A01 033e..038a defaults the edit ID to "" for the original.
    // An edited revision needs its own saved name history (Etc.A01).
    let original_hash = match update.metadata.as_deref() {
        None | Some([]) => None,
        Some(bytes) => {
            if !unique(bytes, &[1, 2]) {
                return None;
            }
            let metadata = Metadata::decode(bytes).ok()?;
            if metadata.edit_id.is_some_and(|id| !id.is_empty()) {
                return None;
            }
            Some(metadata.name_hash?.try_into().ok()?)
        }
    };
    Some(VoteTarget {
        key: update.poll_creation_message_key?,
        original_hash,
    })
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
    let Some(VoteTarget { key, original_hash }) = key(payload) else {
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
    // Dji.AET 01d6..021a hashes UTF-8 question bytes, the same SHA-256
    // primitive as option_hash. A name match never replaces vote authentication.
    if original_hash
        .is_some_and(|hash| parent.name.is_empty() || hash != polls::option_hash(&parent.name))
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
