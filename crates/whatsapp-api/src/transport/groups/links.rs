//! Android 2.26.43.72 0w9.A09 community notifications.
use super::super::receipts;
use super::{GroupSnapshot, GroupType, Jid, Node, changes::version};
use super::{Result, Timestamp, invalid, key};
use crate::store::{Table, WriteTx};
use std::collections::{BTreeMap, BTreeSet};

fn text<'a>(node: &'a Node, name: &str) -> Option<&'a str> {
    node.get_attr(name)?.as_text()
}

// 0w9.A03 collects non-null A02 results in a LinkedHashSet. For a fixed
// role, 89S.equals distinguishes JID, exact subject and subject timestamp.
// Stop at the second distinct record because both handlers require size 1.
fn single_parent(event: &Node) -> Option<Jid> {
    let mut records = entries(event).map(|(record, _)| record);
    let first = records.next()?;
    records.all(|r| r == first).then_some(first.0)
}

impl GroupSnapshot {
    pub(super) fn apply_parent_event(&mut self, notification: &Node, event: &Node) {
        if self.group_type.is_none() || version(notification, "t").is_none() {
            return;
        }
        let linking = match event.description.as_str() {
            "link" if text(event, "link_type") == Some("parent_group") => true,
            // 18ca..18ee excludes integrity_delete_parent (3) and general chat (6).
            "unlink"
                if text(event, "unlink_type") == Some("parent_group")
                    && text(event, "unlink_reason") != Some("integrity_delete_parent")
                    && self.group_type != Some(GroupType::GeneralChat) =>
            {
                false
            }
            _ => return,
        };
        let Some(parent) = single_parent(event) else {
            return;
        };
        let parent = parent.to_string();
        if parent == self.jid {
            return;
        }
        if linking {
            // 444a..4506 constructs the receiving group as type 2.
            self.group_type = Some(GroupType::LinkedSubgroup);
            self.linked_parent = Some(parent);
        } else {
            // 0jY.A0T schedules 8bk.run 085a..0870 keyed by subgroup.
            self.group_type = Some(GroupType::Ordinary);
            self.linked_parent = None;
        }
    }
}

// 0w9.A02 and A03 supply the same descriptor for both link directions.
fn entries(event: &Node) -> impl Iterator<Item = ((Jid, &str, i32), bool)> {
    event
        .child_nodes()
        .iter()
        .filter(|node| node.description == "group")
        .filter_map(|node| {
            let jid = receipts::jid(node, "jid")?;
            jid.require_group_id().ok()?;
            let subject = text(node, "subject").filter(|s| !s.is_empty())?;
            // 0w9.A02 0028..0058. Equality is unchanged by converting i32 seconds to i64 milliseconds.
            let seconds = text(node, "subject_ts")
                .and_then(|s| s.parse::<i32>().ok())
                .unwrap_or(0);
            Some((
                (jid, subject, seconds),
                node.child("hidden_group").is_some(),
            ))
        })
}

// An association alone cannot establish membership or create a group snapshot.
pub(super) const PREFIX: &str = "community-sibling:";
pub(super) fn sibling_key(jid: &str) -> String {
    format!("{PREFIX}{jid}")
}

impl GroupSnapshot {
    pub(super) fn apply_siblings(
        &self,
        tx: &mut WriteTx<'_>,
        notification: &Node,
        event: &Node,
    ) -> Result<bool> {
        let linking = match event.description.as_str() {
            "link" if text(event, "link_type") == Some("sibling_group") => true,
            "unlink" if text(event, "unlink_type") == Some("sibling_group") => false,
            _ => return Ok(false),
        };
        if self.group_type != Some(GroupType::DefaultSubgroup)
            || version(notification, "t").is_none()
        {
            return Ok(false);
        }
        let parent = self
            .linked_parent
            .as_deref()
            .filter(|p| *p != self.jid && super::community::valid(p));
        // 0w9.A09 158a..15f2 inserts 7y3 into a LinkedHashSet.
        // Retain the final distinct hidden flag per JID, in wire order.
        let mut seen = BTreeSet::new();
        let mut targets = BTreeMap::new();
        for ((jid, subject, seconds), hidden) in entries(event) {
            let id = jid.to_string();
            if id != self.jid
                && Some(id.as_str()) != parent
                && seen.insert((id.clone(), subject, seconds, hidden))
            {
                targets.insert(id, hidden);
            }
        }
        let mut changed = false;
        for (id, hidden) in targets {
            let row = key(&id);
            let saved: Option<GroupSnapshot> =
                tx.get_json(Table::Checkpoints, row.as_bytes(), 1)?;
            if saved.as_ref().is_some_and(|s| s.jid != id) {
                return Err(invalid("invalid saved sibling identity"));
            }
            let Some(mut sibling) = saved.filter(|s| s.group_type.is_some()) else {
                let edge = sibling_key(&id);
                if !linking {
                    changed |= tx.delete(Table::Checkpoints, edge.as_bytes())?;
                } else if let Some(parent) = parent {
                    let old: Option<String> =
                        tx.get_json(Table::Checkpoints, edge.as_bytes(), 1)?;
                    if old.as_deref() != Some(parent) {
                        tx.put_json(Table::Checkpoints, edge.as_bytes(), 1, &parent)?;
                        changed = true;
                    }
                }
                continue;
            };
            if sibling.group_type == Some(GroupType::Parent) {
                continue;
            }
            let before = (sibling.linked_parent.clone(), sibling.settings);
            if linking {
                // 0jY.A0S writes edges only when the source parent resolves.
                if let Some(parent) = parent {
                    sibling.linked_parent = Some(parent.to_owned());
                }
                // 0bC.A0k applies hidden state independently of the edge.
                if let Some(settings) = &mut sibling.settings {
                    settings.hidden_group = hidden;
                }
            } else {
                // 4522..456e removes the association without resetting group type.
                sibling.linked_parent = None;
            }
            if before != (sibling.linked_parent.clone(), sibling.settings) {
                sibling.updated_at = Timestamp::now();
                tx.put_json(Table::Checkpoints, row.as_bytes(), 1, &sibling)?;
                changed = true;
            }
        }
        Ok(changed)
    }
}

/// None leaves non-notice branches to the ordinary group handler.
pub(super) fn record_notice(
    tx: &mut WriteTx<'_>,
    parent: &Jid,
    node: &Node,
    event: &Node,
) -> Result<Option<bool>> {
    use crate::{
        model::ids::GroupId,
        sync::{CommunityNotice, CommunityNoticeGroup, SyncEvent},
    };
    // 0w9.A09 12f4..137a and 180c..1898 dispatch 21H and 21K.
    let linked = match event.description.as_str() {
        "link" if text(event, "link_type") == Some("sub_group") => true,
        "unlink" if text(event, "unlink_type") == Some("sub_group") => false,
        "linked_group_promote" | "linked_group_demote" => {
            return admin_notice(tx, parent, node, event).map(Some);
        }
        _ => return Ok(None),
    };
    let (Some(id), Some(seconds)) = (text(node, "id"), version(node, "t")) else {
        return Ok(Some(false));
    };
    if parent.require_group_id().is_err() {
        return Ok(Some(false));
    }
    // Local exactly-once projection. The route is a canonical numeric group
    // JID, so it cannot contain the separator preceding the opaque ID.
    let marker = format!("community-notice:{}:{parent}:{id}", tx.generation().0);
    if tx
        .get_json::<bool>(Table::Checkpoints, marker.as_bytes(), 1)?
        .is_some()
    {
        return Ok(Some(false));
    }
    // 0w9.A03 deduplicates 89S before 21G.A14 drops subject timestamps
    // and copies the ordered list to 1z6.A12. Every entry has role 2.
    let mut seen = BTreeSet::new();
    let mut groups = Vec::new();
    for ((jid, subject, seconds), _) in entries(event) {
        if seen.insert((jid.clone(), subject, seconds)) {
            groups.push(CommunityNoticeGroup {
                id: GroupId::from_jid(&jid)?,
                subject: subject.to_owned(),
            });
        }
    }
    // 0w9.A09 03f0..041e. Use the same fallback as join approval.
    let timestamp = notice_time(tx, seconds)?;
    tx.append_event(SyncEvent::CommunityNotice(CommunityNotice {
        parent: GroupId::from_jid(parent)?,
        notification_id: id.to_owned(),
        linked,
        participant: receipts::jid(node, "participant").filter(|j| j.is_user_like() && !j.is_ad()),
        timestamp,
        groups,
    }))?;
    tx.put_json(Table::Checkpoints, marker.as_bytes(), 1, &true)?;
    Ok(Some(true))
}

fn notice_time(tx: &WriteTx<'_>, seconds: i64) -> Result<Timestamp> {
    let ms = seconds.wrapping_mul(1000);
    Ok(Timestamp(if ms == 0 {
        super::super::clock::a04_now_in_write(tx, Timestamp::now().as_millis())?
    } else {
        ms
    }))
}

fn admin_notice(tx: &mut WriteTx<'_>, group: &Jid, node: &Node, event: &Node) -> Result<bool> {
    use crate::{
        model::ids::GroupId,
        sync::{CommunityAdminNotice, SyncEvent},
    };
    let (Some(id), Some(seconds)) = (text(node, "id"), version(node, "t")) else {
        return Ok(false);
    };
    if group.require_group_id().is_err() {
        return Ok(false);
    }
    let marker = format!("community-admin-notice:{}:{group}:{id}", tx.generation().0);
    if tx
        .get_json::<bool>(Table::Checkpoints, marker.as_bytes(), 1)?
        .is_some()
    {
        return Ok(false);
    }
    let name = group.to_string();
    let Some(row) = tx.get_json::<GroupSnapshot>(Table::Checkpoints, key(&name).as_bytes(), 1)?
    else {
        return Ok(false);
    };
    // 0w9.A09 0c70..0c7e and 0dae..0dc0 require announcement group type 3.
    if row.jid != name
        || row.group_type != Some(GroupType::DefaultSubgroup)
        || row.deactivation.is_some()
    {
        return Ok(false);
    }
    // 838.A01 -> 8B4.A05, then ArrayList(map.keySet()) in both branches.
    let mut seen = BTreeSet::new();
    let users: Vec<_> = event
        .child_nodes()
        .iter()
        .filter(|child| child.description == "participant")
        .filter_map(|child| receipts::jid(child, "jid"))
        .filter(|jid| jid.is_user_like() && !jid.is_ad() && seen.insert(jid.to_string()))
        .collect();
    if users.is_empty() {
        return Ok(false);
    }
    let promoted = event.description == "linked_group_promote";
    let visible = promoted || super::lifecycle::sees_demotion(tx, &row, &users)?;
    // Keep the original visibility decision even if the account is promoted later.
    tx.put_json(Table::Checkpoints, marker.as_bytes(), 1, &visible)?;
    if !visible {
        return Ok(false);
    }
    if let Some(parent) = row.linked_parent.as_deref()
        && super::community::valid(parent)
        && parent != name
        && super::lifecycle::affects_self(tx, &users)?
    {
        update_parent_admin_state(tx, parent, &name, promoted)?;
    }
    let timestamp = notice_time(tx, seconds)?;
    tx.append_event(SyncEvent::CommunityAdminNotice(CommunityAdminNotice {
        group: GroupId::from_jid(group)?,
        notification_id: id.to_owned(),
        promoted,
        participant: receipts::jid(node, "participant").filter(|j| j.is_user_like() && !j.is_ad()),
        timestamp,
        users,
    }))?;
    Ok(true)
}

fn update_parent_admin_state(
    tx: &mut WriteTx<'_>,
    parent: &str,
    child: &str,
    promoted: bool,
) -> Result<()> {
    let k = key(parent);
    let Some(mut row) = tx.get_json::<GroupSnapshot>(Table::Checkpoints, k.as_bytes(), 1)? else {
        return Ok(());
    };
    if row.jid != parent || row.group_type != Some(GroupType::Parent) || row.deactivation.is_some()
    {
        return Ok(());
    }
    if promoted {
        // 0w9.A09 0cd8 passes false to 0jY.A0U. 3eO.run case 28
        // persists has_new_community_admin_dialog_been_acknowledged.
        if row.admin_dialog_acknowledged == Some(false) && row.suggested_groups_hint.is_none() {
            return Ok(());
        }
        row.admin_dialog_acknowledged = Some(false);
        row.suggested_groups_hint = None;
    } else {
        // 8bR.run case 18 skips when 11T.A0u (0wE.A0o) is true.
        if row
            .settings
            .is_none_or(|s| s.allow_non_admin_sub_group_creation)
            || row.suggested_groups_hint.as_deref() == Some(child)
        {
            return Ok(());
        }
        row.suggested_groups_hint = Some(child.to_owned());
    }
    row.updated_at = Timestamp::now();
    tx.put_json(Table::Checkpoints, k.as_bytes(), 1, &row)
}

/// Build the offline JSON MEX query for a still-linked self-demotion hint.
/// Does not send, queue, consume the hint or change account state.
pub fn suggested_groups_request(
    store: &super::ProtocolStore,
    parent: &Jid,
    iq_id: &str,
) -> Result<Option<Node>> {
    parent.require_group_id()?;
    store.read(|tx| {
        let Some((row, child)) = suggestion_context(parent, |jid| {
            tx.get_json(Table::Checkpoints, key(jid).as_bytes(), 1)
        })?
        else {
            return Ok(None);
        };
        suggestion_query(&row, &child, iq_id).map(Some)
    })
}

pub(super) fn suggestion_context(
    parent: &Jid,
    lookup: impl Fn(&str) -> Result<Option<GroupSnapshot>>,
) -> Result<Option<(GroupSnapshot, GroupSnapshot)>> {
    let Some(row) = lookup(&parent.to_string())? else {
        return Ok(None);
    };
    let Some(hint) = row.suggested_groups_hint.as_deref() else {
        return Ok(None);
    };
    if row.jid != parent.to_string()
        || row.group_type != Some(GroupType::Parent)
        || row.deactivation.is_some()
        || row
            .settings
            .is_none_or(|s| s.allow_non_admin_sub_group_creation)
        || !super::community::valid(hint)
        || hint == row.jid
    {
        return Ok(None);
    }
    let Some(child) = lookup(hint)? else {
        return Ok(None);
    };
    if child.jid != hint
        || child.group_type != Some(GroupType::DefaultSubgroup)
        || child.deactivation.is_some()
        || child.linked_parent.as_deref() != Some(&row.jid)
    {
        return Ok(None);
    }
    Ok(Some((row, child)))
}

pub(super) fn suggestion_query(
    row: &GroupSnapshot,
    child: &GroupSnapshot,
    iq_id: &str,
) -> Result<Node> {
    // 2.26.43.72 GetSuggestedGroupsGraphQlHandler.A00 00a8..00f4
    // and QuerySuggestedGroups.doc_id in persisted-ids.json.
    super::super::mex::group_query(
        iq_id,
        "26012055225051917",
        serde_json::json!({
            "group_input":{"group_id":row.jid,"sub_group_hint":child.jid,"query_context":"INTERACTIVE"}
        }),
    )
}
