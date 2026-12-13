//! Android 2.26.43.72 0w9.A09 group creation and deletion.
use super::{
    GroupSnapshot, Jid, Node, Result, Table, changes::version, key, parse_group, save_snapshot_in,
};
use crate::store::WriteTx;

fn creation(group: &Jid, notification: &Node, event: &Node) -> Option<GroupSnapshot> {
    group.require_group_id().ok()?;
    version(notification, "t")?;
    // 04f2..051c selects only child zero. 2966..298a and 0Dn.A05
    // construct a group JID from a bare id on the ordinary group path.
    let child = event.child_nodes().first()?;
    if child.description != "group" || child.get_attr("id")?.as_text()? != group.user {
        return None;
    }
    // 2aba..2ad8 is parseInt with an absent default of zero. In contrast,
    // 8B4.A0C on complete replies tolerates malformed size.
    let reported = match child.get_attr("size") {
        Some(value) => value.as_text()?.parse::<i32>().ok()?,
        None => 0,
    };
    let mut snapshot = parse_group(child)?;
    // 2b72..2b82 takes max(size, participant map size).
    snapshot.size = Some(reported.max(i32::try_from(snapshot.members.len()).ok()?));
    let settings = snapshot.settings.as_mut()?;
    // 2cd4..2cec tests presence, unlike the complete reply text check.
    settings.limit_companion_sharing_enabled =
        child.child("limit_companion_sharing_enabled").is_some();
    // The create constructor at 2d0a does not read auto_add_disabled.
    settings.auto_add_disabled = false;
    // 2990..29a0 casts creator to UserJid. The create path does not read
    // s_o as a subject owner (00c8 is a separate username lookup).
    snapshot.creator = super::super::receipts::jid(child, "creator")
        .filter(|jid| jid.is_user_like() && !jid.is_ad())
        .map(|jid| jid.to_string());
    snapshot.subject_owner = None;
    Some(snapshot)
}

pub(super) fn apply_create(
    tx: &mut WriteTx<'_>,
    group: &Jid,
    notification: &Node,
    event: &Node,
) -> Result<bool> {
    let Some(snapshot) = creation(group, notification, event) else {
        return Ok(false);
    };
    let Some(id) = notification.get_attr("id").and_then(|v| v.as_text()) else {
        return Ok(false);
    };
    let marker = format!("group-create:{}:{group}:{id}", tx.generation().0);
    if tx
        .get_json::<bool>(Table::Checkpoints, marker.as_bytes(), 1)?
        .is_some()
    {
        return Ok(false);
    }
    // Local admission: avoid rolling back later settings, joins or removals.
    // Only an empty invite stub can be filled in place.
    if let Some(old) =
        tx.get_json::<GroupSnapshot>(Table::Checkpoints, key(&snapshot.jid).as_bytes(), 1)?
    {
        if old.jid != snapshot.jid {
            return Err(super::invalid("invalid saved group identity"));
        }
        let mut stub = super::invite_stub(&old.jid, old.updated_at);
        stub.invite_code.clone_from(&old.invite_code);
        if old.invite_code.is_none() || old != stub {
            return Ok(false);
        }
    }
    save_snapshot_in(tx, snapshot)?;
    tx.put_json(Table::Checkpoints, marker.as_bytes(), 1, &true)?;
    Ok(true)
}

/// Saved consequence of a supported Android group delete notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupDeactivation {
    /// Android 0wE.A0B sets state 1.
    Deactivated,
    /// Local tombstone for the parent removed by 0jY.A0Q.
    ParentDeleted,
    /// Android 0w9.A09 2ddc and 2e08 write state 3.
    Integrity,
}

pub(super) fn apply_delete(
    tx: &mut WriteTx<'_>,
    group: &mut GroupSnapshot,
    note: &Node,
    event: &Node,
) -> Result<bool> {
    use super::GroupType;
    let (Some(kind), Some(id), Some(_)) = (
        group.group_type,
        note.get_attr("id").and_then(|v| v.as_text()),
        version(note, "t"),
    ) else {
        return Ok(false);
    };
    // 0w9.A09 0520..0592 and 0650..074e. Integrity has its own
    // participant and relationship transitions, never the default branch.
    let reason = event.get_attr("reason").map(|v| v.as_text());
    let state = match reason {
        Some(None) => return Ok(false),
        Some(Some("integrity_delete_parent")) => match kind {
            GroupType::Parent => GroupDeactivation::Integrity,
            GroupType::DefaultSubgroup => return Ok(false),
            // 066e..0686 resets the reason to zero before falling through
            // to 0776..0784, which dispatches ordinary deactivation.
            _ => GroupDeactivation::Deactivated,
        },
        Some(Some("delete_parent")) => match kind {
            GroupType::Parent => GroupDeactivation::ParentDeleted,
            GroupType::DefaultSubgroup | GroupType::GeneralChat => GroupDeactivation::Deactivated,
            _ => return Ok(false),
        },
        _ => GroupDeactivation::Deactivated,
    };
    let marker = format!("group-delete:{}:{}:{id}", tx.generation().0, group.jid);
    if tx
        .get_json::<bool>(Table::Checkpoints, marker.as_bytes(), 1)?
        .is_some()
    {
        return Ok(false);
    }
    group.suggested_groups_hint = None;
    let mut changed = false;
    if state == GroupDeactivation::ParentDeleted {
        changed = detach_children(tx, &group.jid, None)?;
        group.members.clear();
        group.participation = Participation::NotParticipant;
    }
    if reason == Some(Some("integrity_delete_parent")) {
        let own = OwnIds::load(tx, true)?;
        if kind == GroupType::Parent {
            changed = detach_children(tx, &group.jid, Some(&own))?;
        }
        own.leave(group);
    }
    if group.deactivation != Some(GroupDeactivation::ParentDeleted) {
        group.deactivation = Some(state);
    }
    tx.put_json(Table::Checkpoints, marker.as_bytes(), 1, &true)?;
    Ok(changed)
}

/// Android 2.26.43.72 `0i5.<clinit>` and 0iB.A01 participation_status.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Participation {
    /// No supported evidence for the local account.
    #[default]
    Unset,
    /// Local account absent from the resolved roster or explicitly removed.
    NotParticipant,
    /// Membership without an administrator rank.
    Participant,
    /// Administrator rank.
    Admin,
    /// Super administrator rank.
    SuperAdmin,
}

impl Participation {
    // 0iB.A06/A07: only UNSET falls back to the participant map.
    fn present(self) -> Option<bool> {
        match self {
            Self::Unset => None,
            Self::NotParticipant => Some(false),
            Self::Participant | Self::Admin | Self::SuperAdmin => Some(true),
        }
    }
}

pub(super) fn refresh_participation(
    tx: &WriteTx<'_>,
    row: &mut GroupSnapshot,
    previous: Option<&GroupSnapshot>,
) -> Result<()> {
    if row.deactivation == Some(GroupDeactivation::ParentDeleted) {
        row.participation = Participation::NotParticipant;
        return Ok(());
    }
    // Phone-only snapshots do not depend on unrelated LID authority.
    let roster: &GroupSnapshot = if row.members.is_empty() {
        previous.unwrap_or(row)
    } else {
        row
    };
    let needs_lid = roster
        .members
        .iter()
        .any(|m| Jid::parse(&m.jid).is_ok_and(|j| j.server == super::Server::Lid));
    let own = OwnIds::load(tx, needs_lid)?;
    row.participation = own.rank(row);
    if row.members.is_empty() && previous.is_some_and(|old| own.matches(old)) {
        row.participation = Participation::NotParticipant;
    }
    Ok(())
}

// 0w9.A09 0d1c..0d44: administrators and affected accounts see demotions.
// 0i9.A0m checks the cached rank before consulting the roster.
pub(super) fn sees_demotion(tx: &WriteTx<'_>, row: &GroupSnapshot, users: &[Jid]) -> Result<bool> {
    let admin = |role| matches!(role, Participation::Admin | Participation::SuperAdmin);
    if admin(row.participation) {
        return Ok(true);
    }
    let needs_lid = users.iter().any(|jid| jid.server == super::Server::Lid)
        || (row.participation == Participation::Unset
            && row
                .members
                .iter()
                .any(|m| Jid::parse(&m.jid).is_ok_and(|j| j.server == super::Server::Lid)));
    let own = OwnIds::load(tx, needs_lid)?;
    Ok(users.iter().any(|jid| own.0.contains(jid))
        || (row.participation == Participation::Unset && admin(own.rank(row))))
}

pub(super) fn affects_self(tx: &WriteTx<'_>, users: &[Jid]) -> Result<bool> {
    let own = OwnIds::load(tx, users.iter().any(|jid| jid.server == super::Server::Lid))?;
    Ok(users.iter().any(|jid| own.0.contains(jid)))
}

pub(super) struct OwnIds(Vec<Jid>);

impl OwnIds {
    pub(super) fn read(tx: &crate::store::ReadTx<'_>) -> Result<Self> {
        let phone = crate::session::AccountRecord::load(tx)?
            .and_then(|a| a.own_jid)
            .map(|j| j.to_non_ad());
        let lid = super::super::group_send::own_lid_read(tx)?;
        Ok(Self([phone, lid].into_iter().flatten().collect()))
    }

    pub(super) fn owns(&self, jid: &str) -> bool {
        self.0.iter().any(|own| own.to_string() == jid)
    }

    fn load(tx: &WriteTx<'_>, needs_lid: bool) -> Result<Self> {
        let phone = crate::session::AccountRecord::load_in_write(tx)?
            .and_then(|a| a.own_jid)
            .map(|jid| jid.to_non_ad());
        let lid = if needs_lid {
            super::super::group_send::own_lid_in(tx)?
        } else {
            None
        };
        Ok(Self([phone, lid].into_iter().flatten().collect()))
    }

    fn matches(&self, row: &GroupSnapshot) -> bool {
        row.members.iter().any(|m| self.owns(&m.jid))
    }

    // 0iB.A05 scans for self, then A03 maps ranks 0, 1, 2.
    // Without a local identity for each namespace, absence is ambiguous.
    pub(super) fn rank(&self, row: &GroupSnapshot) -> Participation {
        let mut known = !row.members.is_empty();
        for member in &row.members {
            let Ok(jid) = Jid::parse(&member.jid) else {
                return Participation::Unset;
            };
            if self.0.contains(&jid) {
                return match member.role.as_deref() {
                    None => Participation::Participant,
                    Some("admin") => Participation::Admin,
                    Some("superadmin") => Participation::SuperAdmin,
                    Some(_) => Participation::Unset,
                };
            }
            known &= self.0.iter().any(|own| own.server == jid.server);
        }
        if known {
            Participation::NotParticipant
        } else {
            Participation::Unset
        }
    }

    fn participates(&self, row: &GroupSnapshot) -> Option<bool> {
        row.participation.present().or_else(|| {
            if self.matches(row) {
                Some(true)
            } else {
                self.rank(row).present()
            }
        })
    }

    // 0wE.A0C 002a..00a0 removes both local addresses and zeros roles.
    fn leave(&self, row: &mut GroupSnapshot) {
        row.participation = Participation::NotParticipant;
        row.members.retain_mut(|member| {
            member.role = None;
            !self.0.iter().any(|own| own.to_string() == member.jid)
        });
    }
}

// 0jY.A0Q -> A0R -> 0jM.A04 clears parent associations. Keep the
// child's own classification and history until a separate update arrives.
fn detach_children(tx: &mut WriteTx<'_>, parent: &str, integrity: Option<&OwnIds>) -> Result<bool> {
    let children = tx.fold_checkpoints(b"group:", Vec::new(), |mut rows, k, bytes| {
        let row: GroupSnapshot =
            serde_json::from_slice(bytes).map_err(|_| super::invalid("invalid saved group"))?;
        if row.linked_parent.as_deref() == Some(parent) && row.jid != parent {
            if k != key(&row.jid).as_bytes() || !super::community::valid(&row.jid) {
                return Err(super::invalid("invalid subgroup identity"));
            }
            rows.push(row);
        }
        Ok(rows)
    })?;
    let edges = tx.fold_checkpoints(
        super::links::PREFIX.as_bytes(),
        Vec::new(),
        |mut keys, k, bytes| {
            let value: String = serde_json::from_slice(bytes)
                .map_err(|_| super::invalid("invalid saved sibling parent"))?;
            if value == parent {
                keys.push(k.to_vec());
            }
            Ok(keys)
        },
    )?;
    let mut changed = !edges.is_empty();
    for mut row in children {
        if let Some(own) = integrity {
            // 0w9.A09 2d8a..2e0e takes the participating default group
            // out of the unlink set. 8bk.run 085a..0870 resets the rest.
            match row.group_type {
                Some(super::GroupType::DefaultSubgroup) => match own.participates(&row) {
                    Some(true) => {
                        own.leave(&mut row);
                        row.deactivation = Some(GroupDeactivation::Integrity);
                    }
                    Some(false) => unlink(&mut row),
                    None => continue,
                },
                Some(super::GroupType::LinkedSubgroup | super::GroupType::GeneralChat) => {
                    unlink(&mut row)
                }
                _ => continue,
            }
        } else {
            row.linked_parent = None;
        }
        changed = true;
        row.updated_at = super::Timestamp::now();
        tx.put_json(Table::Checkpoints, key(&row.jid).as_bytes(), 1, &row)?;
    }
    for edge in edges {
        tx.delete(Table::Checkpoints, &edge)?;
    }
    Ok(changed)
}

fn unlink(row: &mut GroupSnapshot) {
    row.linked_parent = None;
    row.group_type = Some(super::GroupType::Ordinary);
}
