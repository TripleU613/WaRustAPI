//! Local projection of Android group replies and supported parent events.
use super::{GroupSettings, GroupType, Jid, ProtocolStore, Result, invalid, key};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Parent snapshots and subgroup links observed in one local read.
#[derive(Serialize)]
pub struct CommunityIndex {
    /// Confirmed parents in JID order, including those without known children.
    pub parents: Vec<Community>,
    /// Subgroups without a matching confirmed parent.
    pub unresolved: Vec<UnresolvedLink>,
    /// Historical snapshots and stubs with no group classification.
    pub unclassified: usize,
}

/// One parent and its locally confirmed subgroup links.
#[derive(Serialize)]
pub struct Community {
    /// Parent group JID.
    pub jid: String,
    /// Saved settings when known.
    pub settings: Option<GroupSettings>,
    /// Subgroups in JID order, without member data or invite codes.
    pub children: Vec<CommunityChild>,
}

/// Subgroup identity and association type.
#[derive(Serialize)]
pub struct CommunityChild {
    /// Subgroup JID.
    pub jid: String,
    /// Saved settings when known.
    pub settings: Option<GroupSettings>,
    /// Linked, default or general chat.
    pub group_type: GroupType,
}

/// An observed subgroup whose parent cannot be confirmed from local rows.
#[derive(Serialize)]
pub struct UnresolvedLink {
    /// Subgroup identity and classification.
    pub child: CommunityChild,
    /// Supported parent address when present.
    pub linked_parent: Option<String>,
    /// Why the local join failed.
    pub reason: LinkIssue,
}

/// Local join outcomes, independent of server membership or authorization.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkIssue {
    /// No supported parent JID on the subgroup.
    MissingAddress,
    /// No saved snapshot for the referenced group.
    MissingSnapshot,
    /// The referenced row predates classification or is a stub.
    UnclassifiedParent,
    /// The referenced group has a different complete-reply class.
    NotParent,
    /// A subgroup refers to itself.
    SelfLink,
}

#[derive(Deserialize)]
struct Row {
    deactivation: Option<super::GroupDeactivation>,
    jid: String,
    group_type: Option<GroupType>,
    settings: Option<GroupSettings>,
    linked_parent: Option<String>,
}

pub(super) fn valid(value: &str) -> bool {
    Jid::parse(value).is_ok_and(|jid| jid.require_group_id().is_ok() && jid.to_string() == value)
}

/// Read saved groups and association-only sibling records. Does not ingest pending actions.
pub fn communities(store: &ProtocolStore) -> Result<CommunityIndex> {
    store.read(|tx| {
        let rows = tx.fold_checkpoints(b"group:", BTreeMap::new(), |mut rows, k, bytes| {
            let row: Row = serde_json::from_slice(bytes)
                .map_err(|_| invalid("invalid saved community row"))?;
            if k != key(&row.jid).as_bytes() || !valid(&row.jid) {
                return Err(invalid("invalid saved community identity"));
            }
            if row.deactivation != Some(super::GroupDeactivation::ParentDeleted) {
                rows.insert(row.jid.clone(), row);
            }
            Ok(rows)
        })?;
        // A sibling notification can precede a full snapshot. Project only
        // the type-2 association here, never a routing or membership record.
        let rows = tx.fold_checkpoints(
            super::links::PREFIX.as_bytes(),
            rows,
            |mut rows, k, bytes| {
                let jid = std::str::from_utf8(k)
                    .ok()
                    .and_then(|k| k.strip_prefix(super::links::PREFIX))
                    .filter(|id| valid(id))
                    .ok_or_else(|| invalid("invalid saved sibling key"))?;
                let parent: String = serde_json::from_slice(bytes)
                    .map_err(|_| invalid("invalid saved sibling parent"))?;
                if !valid(&parent) || jid == parent {
                    return Err(invalid("invalid saved sibling link"));
                }
                if rows.get(jid).is_none_or(|r| r.group_type.is_none()) {
                    rows.insert(
                        jid.to_owned(),
                        Row {
                            jid: jid.to_owned(),
                            deactivation: None,
                            group_type: Some(GroupType::LinkedSubgroup),
                            settings: None,
                            linked_parent: Some(parent),
                        },
                    );
                }
                Ok(rows)
            },
        )?;
        let mut parents = BTreeMap::new();
        let mut unresolved = Vec::new();
        let mut unclassified = 0;
        // APK 2.26.37.71 ADs.A01 classifies first. A03 extracts the link
        // independently. A parent with a stray linked_parent remains a root.
        for (jid, row) in &rows {
            match row.group_type {
                Some(GroupType::Parent) => {
                    parents.insert(
                        jid.clone(),
                        Community {
                            jid: jid.clone(),
                            settings: row.settings,
                            children: Vec::new(),
                        },
                    );
                }
                None => unclassified += 1,
                _ => {}
            }
        }
        for (jid, row) in &rows {
            let Some(
                group_type @ (GroupType::LinkedSubgroup
                | GroupType::DefaultSubgroup
                | GroupType::GeneralChat),
            ) = (match row.group_type {
                Some(GroupType::Ordinary) if row.linked_parent.is_some() => {
                    Some(GroupType::LinkedSubgroup)
                }
                other => other,
            })
            else {
                continue;
            };
            let child = CommunityChild {
                jid: jid.clone(),
                settings: row.settings,
                group_type,
            };
            let linked_parent = row.linked_parent.as_ref().filter(|s| valid(s));
            let reason = match linked_parent {
                None => LinkIssue::MissingAddress,
                Some(id) if id == jid => LinkIssue::SelfLink,
                Some(id) => {
                    if let Some(parent) = parents.get_mut(id) {
                        parent.children.push(child);
                        continue;
                    }
                    match rows.get(id) {
                        None => LinkIssue::MissingSnapshot,
                        Some(parent) if parent.group_type.is_none() => {
                            LinkIssue::UnclassifiedParent
                        }
                        Some(_) => LinkIssue::NotParent,
                    }
                }
            };
            unresolved.push(UnresolvedLink {
                child,
                linked_parent: linked_parent.cloned(),
                reason,
            });
        }
        Ok(CommunityIndex {
            parents: parents.into_values().collect(),
            unresolved,
            unclassified,
        })
    })
}

impl std::fmt::Debug for CommunityIndex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CommunityIndex([redacted])")
    }
}

impl std::fmt::Debug for Community {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Community([redacted])")
    }
}

impl std::fmt::Debug for CommunityChild {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CommunityChild([redacted])")
    }
}

impl std::fmt::Debug for UnresolvedLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("UnresolvedLink([redacted])")
    }
}
