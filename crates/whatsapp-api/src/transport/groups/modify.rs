//! Android 2.26.43.72 0w9.A09 participant number changes.
use super::{
    GroupSnapshot, Jid, Node, Participation, Result, Table, changes::version, info_request, key,
    lifecycle,
};
use crate::store::WriteTx;

fn user(node: &Node, name: &str) -> Option<Jid> {
    super::super::receipts::jid(node, name).filter(|jid| jid.is_user_like() && !jid.is_ad())
}

pub(super) fn apply(tx: &mut WriteTx<'_>, group: &Jid, note: &Node, event: &Node) -> Result<bool> {
    // 0v6.A01 014e and 0w9.A09 0014 read the old participant from
    // the stanza key. 0844..08b4 takes the first value in 8B4.A05's
    // ordered map, skipping children without a UserJid.
    let (Some(old), Some(new), Some(id)) = (
        user(note, "participant"),
        event
            .child_nodes()
            .iter()
            .filter(|n| n.description == "participant")
            .find_map(|n| user(n, "jid")),
        note.get_attr("id").and_then(|v| v.as_text()),
    ) else {
        return Ok(false);
    };
    if group.require_group_id().is_err() || version(note, "t").is_none() || old == new {
        return Ok(false);
    }
    let marker = format!("group-modify:{}:{group}:{id}", tx.generation().0);
    if tx
        .get_json::<bool>(Table::Checkpoints, marker.as_bytes(), 1)?
        .is_some()
    {
        return Ok(false);
    }
    let name = group.to_string();
    let k = key(&name);
    let saved = tx.get_json::<GroupSnapshot>(Table::Checkpoints, k.as_bytes(), 1)?;
    let mut recover = true;
    if let Some(mut row) = saved {
        if row.jid != name {
            return Err(super::invalid("invalid saved group identity"));
        }
        if row.deactivation.is_some() {
            return Ok(false);
        }
        let old = old.to_string();
        let new = new.to_string();
        if let Some(pos) = row.members.iter().position(|m| m.jid == old) {
            // 4694..46f2 removes the old entry and feeds its rank to
            // 1fm.A0S. 1fm.A00 0022..002a updates an existing target.
            let mut member = row.members.remove(pos);
            if let Some(target) = row.members.iter_mut().find(|m| m.jid == new) {
                target.role = member.role;
            } else {
                member.jid = new;
                row.members.push(member);
            }
            lifecycle::refresh_participation(tx, &mut row, None)?;
            recover = row.participation == Participation::NotParticipant;
            row.updated_at = super::Timestamp::now();
            tx.put_json(Table::Checkpoints, k.as_bytes(), 1, &row)?;
        }
    }
    // 4706..47a8 recovers when chat metadata, old membership or local
    // participation is missing. Use the existing durable single-group IQ.
    if recover {
        super::super::actions::queue_in(tx, "group-info", "recover group number change", |id| {
            info_request(group, id)
        })?;
    }
    tx.put_json(Table::Checkpoints, marker.as_bytes(), 1, &true)?;
    Ok(true)
}
