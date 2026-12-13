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

pub(super) fn load(
    tx: &WriteTx<'_>,
    chat: &Jid,
    creator: &Jid,
    id: &str,
    own_parent: bool,
) -> Result<Option<Zeroizing<Vec<u8>>>> {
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
    Ok(Some(raw))
}
