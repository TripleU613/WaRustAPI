//! Shared lookup for references to authenticated messages.
use super::{
    super::{group_inbox, own_device},
    Node, Table, WriteTx,
};
use crate::{Result, model::jid::Jid};
use prost::Message;
use zeroize::Zeroizing;
// Android 2.26.43.72 DiT.dynamicMethod 005c.
#[derive(Message)]
pub(super) struct Target {
    #[prost(string, optional, tag = "1")]
    pub(super) remote: Option<String>,
    #[prost(bool, tag = "2")]
    pub(super) from_me: bool,
    #[prost(string, tag = "3")]
    pub(super) id: String,
    #[prost(string, optional, tag = "4")]
    pub(super) participant: Option<String>,
}

fn user(j: &Jid) -> bool {
    matches!(
        j.server,
        crate::model::jid::Server::User | crate::model::jid::Server::Lid
    ) && !j.is_ad()
        && !j.user.is_empty()
        && j.user.bytes().all(|b| b.is_ascii_digit())
}

pub(super) fn creator(
    target: &Target,
    chat: &Jid,
    actor: &Jid,
    own: &[Jid],
) -> Option<(Jid, bool)> {
    if !user(actor) || (!chat.is_group() && !user(chat)) {
        return None;
    }
    let ours = |j: &Jid| own.iter().any(|a| a.to_non_ad() == *j);
    let participant = match target.participant.as_deref() {
        None | Some("") => None,
        Some(raw) => {
            let j = Jid::parse(raw).ok().filter(user)?;
            Some(j)
        }
    };
    // DiT.fromMe is relative to the response sender. Scope every lookup by
    // the authenticated chat; the embedded remote never selects another chat.
    if let Some(remote) = target.remote.as_deref().filter(|s| !s.is_empty()) {
        let Ok(r) = Jid::parse(remote) else {
            return None;
        };
        if r != *chat && (chat.is_group() || !ours(&r)) {
            return None;
        }
    }
    let creator = if target.from_me {
        actor.clone()
    } else if chat.is_group() {
        let j = participant.clone()?;
        if j == *actor {
            return None;
        }
        j
    } else if ours(actor) {
        chat.clone()
    } else {
        let j = own.iter().find(|j| j.server == actor.server)?;
        j.to_non_ad()
    };
    if !user(&creator) || participant.is_some_and(|j| j != creator) {
        return None;
    }
    let own_parent = ours(&creator);
    Some((creator, own_parent))
}

pub(super) fn load(
    tx: &WriteTx<'_>,
    chat: &Jid,
    creator: &Jid,
    id: &str,
    own_parent: bool,
) -> Result<Option<Zeroizing<Vec<u8>>>> {
    Ok(load_record(tx, chat, creator, id, own_parent)?.map(|r| r.raw))
}

pub(super) struct Loaded {
    pub raw: Zeroizing<Vec<u8>>,
    pub saved: serde_json::Value,
}

pub(super) fn load_record(
    tx: &WriteTx<'_>,
    chat: &Jid,
    creator: &Jid,
    id: &str,
    own_parent: bool,
) -> Result<Option<Loaded>> {
    let saved = if own_parent {
        tx.get_json(
            Table::Checkpoints,
            format!("received-own:{chat}:{id}").as_bytes(),
            1,
        )?
    } else if chat.is_group() {
        let parent = Node::new("message")
            .attr("from", chat.clone())
            .attr("participant", creator.clone())
            .attr("id", id);
        group_inbox::select(&parent, |k| tx.get(Table::Checkpoints, k, 1))?.saved
    } else {
        if creator != chat {
            return Ok(None);
        }
        tx.get_json(
            Table::Checkpoints,
            format!("received:{chat}:{id}").as_bytes(),
            1,
        )?
    };
    let Some(mut row) = saved.filter(|v| v["status"] == "decrypted") else {
        return Ok(None);
    };
    let raw: Zeroizing<Vec<u8>> = serde_json::from_value(row["protobuf"].take())
        .map_err(|_| crate::Error::invalid("message", "invalid stored parent"))?;
    let raw = if own_parent {
        let Some(inner) = own_device::payload(&raw, chat) else {
            return Ok(None);
        };
        inner
    } else {
        raw
    };
    Ok(Some(Loaded { raw, saved: row }))
}
