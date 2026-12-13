//! Read-only checks for a direct vote between preparation and socket handoff.
use crate::{
    Error, Result,
    model::{
        message::{Direction, MessageContent, MessageRef},
        time::Timestamp,
    },
    store::{ReadTx, Table, poll::PollCheckpoint},
    transport::{
        clock,
        inbox_events::poll_creation::{VoteParent, decoded_parent, filter_originals},
    },
};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

/// Bind the exact creation bytes and selected addition IDs. Unrelated
/// additions and ballot changes need not invalidate a prepared vote.
pub(super) fn load(
    tx: &ReadTx<'_>,
    target: &MessageRef,
    selected: &[String],
) -> Result<(VoteParent, [u8; 32])> {
    let parent = &target.key;
    let peer = parent.chat.jid().to_non_ad();
    let key = format!("received:{peer}:{}", parent.id.as_str());
    let mut saved: serde_json::Value = tx
        .get_json(Table::Checkpoints, key.as_bytes(), 1)?
        .filter(|s: &serde_json::Value| s["status"] == "decrypted")
        .ok_or_else(|| Error::invalid("poll", "unknown incoming poll for this chat"))?;
    let plain = Zeroizing::new(
        serde_json::from_value::<Vec<u8>>(saved["protobuf"].take())
            .map_err(|_| Error::invalid("poll", "poll record has no authenticated payload"))?,
    );
    let mut poll = decoded_parent(&plain)
        .filter(|p| !p.quiz_or_image)
        .ok_or_else(|| Error::invalid("poll", "unsupported incoming poll"))?;
    let originals = poll.options.len();
    let additions = if poll.addable
        && let Some(saved) =
            PollCheckpoint::read_inbox(tx, &parent.chat, &peer.to_string(), &parent.id)?
    {
        saved.extend_resolved(&mut poll.options)
    } else {
        Vec::new()
    };
    let retained = filter_originals(&saved, originals, &mut poll.options)?;
    let mut digest = Sha256::new();
    digest.update(Sha256::digest(&*plain));
    // A later question edit invalidates a prepared revision stamp.
    if let Some(edit) = saved.get("poll_edit") {
        let id = edit["id"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| Error::invalid("poll", "missing poll edit ID"))?;
        let hash: [u8; 32] = serde_json::from_value(edit["hash"].clone())
            .map_err(|_| Error::invalid("poll", "invalid poll edit hash"))?;
        digest.update(hash);
        digest.update((id.len() as u64).to_be_bytes());
        digest.update(id.as_bytes());
        poll.edit = Some((id.to_owned(), hash));
    }
    for name in selected {
        let mut found = poll
            .options
            .iter()
            .enumerate()
            .filter(|(_, label)| *label == name);
        let Some((index, _)) = found.next() else {
            return Err(Error::invalid(
                "poll",
                "selected option is not part of the poll",
            ));
        };
        if found.next().is_some() {
            return Err(Error::invalid("poll", "ambiguous selected option"));
        }
        let id = if index < retained.len() {
            retained[index] as i64 + 1
        } else {
            additions[index - retained.len()]
        };
        digest.update(id.to_be_bytes());
    }
    Ok((poll, digest.finalize().into()))
}

// Local guard for 16C.A00 0b12..0c16. A synchronized edit can remove
// a choice after encryption. Keep only the digest in the answered query.
pub(super) fn own(
    tx: &ReadTx<'_>,
    target: &MessageRef,
    selected: &[String],
) -> Result<(serde_json::Value, [u8; 32])> {
    use super::super::{own_device::ParentView, polls};
    let view = ParentView::Read(tx);
    let peer = target.key.chat.jid();
    let record = polls::own_record(&view, target.key.id.as_str(), peer)?
        .ok_or_else(|| Error::invalid("poll", "unknown own poll"))?;
    let chat = polls::saved_chat(&record)?
        .ok_or_else(|| Error::invalid("poll", "saved poll has no chat binding"))?;
    if !view.matches(peer, &chat)? {
        return Err(Error::invalid("poll", "saved poll belongs to another chat"));
    }
    let bytes = Zeroizing::new(
        serde_json::to_vec(&("own-vote-v1", &target.key, selected, &record))
            .map_err(|_| Error::invalid("poll", "invalid own vote state"))?,
    );
    Ok((record, Sha256::digest(&*bytes).into()))
}

pub(in crate::transport) fn check(
    tx: &ReadTx<'_>,
    content: &MessageContent,
    binding: Option<[u8; 32]>,
) -> Result<()> {
    if let MessageContent::PollVote { target, selected } = content {
        if target.key.direction == Direction::Outgoing {
            let (_, current) = own(tx, target, selected)?;
            if binding != Some(current) {
                return Err(Error::invalid("poll", "own poll changed before write"));
            }
            return Ok(());
        }
        let (poll, current) = load(tx, target, selected)?;
        if binding != Some(current) {
            return Err(Error::invalid("poll", "poll changed before write"));
        }
        // F3D.A04 closes at equality. Recheck locally, leaving frozen bytes intact.
        let now = clock::receipt_now(tx, Timestamp::now().as_millis())?;
        if poll.end.is_some_and(|end| end <= now) {
            return Err(Error::invalid("poll", "poll deadline reached before write"));
        }
    } else if binding.is_some() {
        return Err(Error::invalid("poll", "unexpected vote binding"));
    }
    Ok(())
}
