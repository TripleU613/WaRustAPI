//! LX/0y2.A0Z for Android 2.26.43.72 after A0G expands and orders the models.

use super::{Key, Unit};
use std::collections::BTreeSet;

/// LX/8DN fields consumed by A0Z and LX/83B.A01.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomList {
    /// Local handle for A02.
    pub id: Option<u32>,
    /// A08 selection marker.
    pub selected: bool,
    /// Supplied result of reading A05. Null is treated as an empty list.
    pub members: Option<BTreeSet<u32>>,
}

/// One model in the output order of A0G.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Model {
    /// A07 in iteration order.
    pub modes: Vec<i32>,
    /// A04.
    pub allow: BTreeSet<u32>,
    /// A06.
    pub deny: BTreeSet<u32>,
    /// A05 in display order.
    pub lists: Vec<CustomList>,
}

impl From<Model> for Unit {
    fn from(model: Model) -> Self {
        // LX/8DO.A01 uses LX/07Z.A0n, falling back to 3 for an empty set.
        let mode = model.modes.first().copied().unwrap_or(3);
        let list = model.lists.into_iter().find(|item| item.selected);
        // LX/0y2.A0Z 004e..008a computes this independently of A0M.
        let custom_list = list.as_ref().and_then(|item| item.id);
        // A0M targets 0040 (allow), 003a (deny), 0024 (first selected list).
        let selected = match mode {
            1 => model.allow,
            2 => model.deny,
            4 => list.and_then(|item| item.members).unwrap_or_default(),
            _ => BTreeSet::new(),
        };
        Self {
            mode,
            custom_list,
            selected,
        }
    }
}

/// Effective LX/EMy predicates read in A0Z constructor order.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, serde::Deserialize)]
pub enum Switch {
    /// A00.
    #[serde(rename = "88d7")]
    BlocklistPnLookup,
    /// A01.
    #[serde(rename = "7da7")]
    AllowlistFixes,
    /// A03.
    #[serde(rename = "7d9c")]
    LidAndOrionInclusion,
}

/// Inputs already sampled at one validation-key read.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    /// Expanded and ordered LX/0y2.A0G output.
    pub models: Vec<Model>,
    /// Account identity handle.
    pub account: Option<u32>,
    /// Blocked identity handles.
    pub blocked: BTreeSet<u32>,
    /// True predicates at this read.
    pub enabled: BTreeSet<Switch>,
}

impl From<Snapshot> for Key {
    fn from(snapshot: Snapshot) -> Self {
        Self {
            audiences: snapshot.models.into_iter().map(Unit::from).collect(),
            account: snapshot.account,
            blocked: snapshot.blocked,
            blocklist_pn_lookup_enabled: snapshot.enabled.contains(&Switch::BlocklistPnLookup),
            allowlist_fixes_enabled: snapshot.enabled.contains(&Switch::AllowlistFixes),
            lid_and_orion_inclusion_enabled: snapshot
                .enabled
                .contains(&Switch::LidAndOrionInclusion),
        }
    }
}

#[derive(serde::Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub(super) enum Input {
    Derived(Snapshot),
    Single(super::expansion::Selection),
    Explicit {
        audiences: Vec<Unit>,
        account: Option<u32>,
        blocked: BTreeSet<u32>,
        blocklist_pn_lookup_enabled: bool,
        allowlist_fixes_enabled: bool,
        lid_and_orion_inclusion_enabled: bool,
    },
}

impl From<Input> for Key {
    fn from(input: Input) -> Self {
        match input {
            Input::Derived(snapshot) => snapshot.into(),
            Input::Single(selection) => selection.expand().into(),
            Input::Explicit {
                audiences,
                account,
                blocked,
                blocklist_pn_lookup_enabled,
                allowlist_fixes_enabled,
                lid_and_orion_inclusion_enabled,
            } => Self {
                audiences,
                account,
                blocked,
                blocklist_pn_lookup_enabled,
                allowlist_fixes_enabled,
                lid_and_orion_inclusion_enabled,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_selected_list_and_mode_are_independent() {
        for (mode, members) in [
            (0, vec![]),
            (1, vec![1]),
            (2, vec![2]),
            (3, vec![]),
            (4, vec![4]),
            (-1, vec![]),
        ] {
            let unit = Unit::from(Model {
                modes: vec![mode, 1],
                allow: [1].into(),
                deny: [2].into(),
                lists: [(3, false), (4, true), (5, true)]
                    .map(|(id, selected)| CustomList {
                        id: Some(id),
                        selected,
                        members: Some([id].into()),
                    })
                    .into(),
            });
            assert_eq!(unit.custom_list, Some(4));
            assert_eq!(unit.mode, mode);
            assert_eq!(unit.selected, members.into_iter().collect());
        }
    }

    #[test]
    fn absent_selection_and_empty_mode_set() {
        for modes in [vec![], vec![4]] {
            let unit = Unit::from(Model {
                modes: modes.clone(),
                allow: [1].into(),
                deny: [2].into(),
                lists: vec![],
            });
            assert_eq!(unit.mode, if modes.is_empty() { 3 } else { 4 });
            assert_eq!(unit.custom_list, None);
            assert!(unit.selected.is_empty());
        }
    }
}
