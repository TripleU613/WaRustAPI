//! LX/0y2.A0Z for Android 2.26.43.72 after A0G expands and orders the models.

use super::super::{composer::history::Fields, preferences::space};
use super::{Key, Unit};
use std::collections::{BTreeMap, BTreeSet};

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

/// One posting snapshot plus synthetic conversion observations for a key read.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Structural {
    /// LX/8DO.A07 in iteration order.
    pub modes: Vec<i32>,
    /// Same non-mode fields as a posting history snapshot.
    pub fields: Fields,
    /// Stable list handles in Java string order.
    pub list_ids: BTreeMap<String, u32>,
    /// LX/0Di.A02 observations. Null means conversion failed.
    pub contacts: BTreeMap<String, Option<u32>>,
    /// Account handle at this read.
    pub account: Option<u32>,
    /// Blocked handles at this read.
    pub blocked: BTreeSet<u32>,
    /// True predicates.
    pub enabled: BTreeSet<Switch>,
}

impl Structural {
    /// Build the same key used for validation without treating missing conversions as empty.
    pub fn into_key(self) -> Result<Key, &'static str> {
        let mut ids: Vec<_> = self.list_ids.iter().collect();
        ids.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
        if ids.windows(2).any(|pair| pair[0].1 >= pair[1].1) {
            return Err("list handles must increase in Java string order");
        }
        let mut lists = Vec::new();
        // LX/8DO.A03 clears all lists for mode 5 and drops custom rows
        // on a split without mode 4. A single unsplit row still contributes A02.
        let custom = self.modes.contains(&4);
        let selected = self
            .fields
            .custom_lists
            .into_iter()
            .filter(|row| row.selected)
            .collect::<Vec<_>>();
        let split = !self.modes.is_empty()
            && (selected.len() > 1 || self.modes.iter().any(|m| *m != self.modes[0]));
        if !self.modes.contains(&5) && (custom || !split) {
            for row in selected {
                let id = row
                    .list_id
                    .as_ref()
                    .map(|name| {
                        self.list_ids
                            .get(name)
                            .copied()
                            .ok_or("missing selected list handle")
                    })
                    .transpose()?;
                let mut members = BTreeSet::new();
                if custom {
                    // LX/8DN.A01 -> LX/2LF.A0T and A0y split on commas
                    // and skip blanks. LX/8cl case 45 -> A0x skips null conversions.
                    for raw in row.member_jids.iter().flat_map(|s| s.split(',')) {
                        if !raw.chars().all(space)
                            && let Some(handle) = self
                                .contacts
                                .get(raw)
                                .ok_or("missing custom member conversion")?
                        {
                            members.insert(*handle);
                        }
                    }
                }
                lists.push(CustomList {
                    id,
                    selected: true,
                    members: Some(members),
                });
            }
        }
        Ok(super::expansion::Selection {
            selection: Model {
                modes: self.modes,
                allow: self.fields.allow.into_iter().collect(),
                deny: self.fields.deny.into_iter().collect(),
                lists,
            },
            account: self.account,
            blocked: self.blocked,
            enabled: self.enabled,
        }
        .expand()
        .into())
    }
}

#[derive(serde::Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub(super) enum Input {
    Derived(Snapshot),
    Structural(Box<Structural>),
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

impl TryFrom<Input> for Key {
    type Error = &'static str;
    fn try_from(input: Input) -> Result<Self, Self::Error> {
        Ok(match input {
            Input::Structural(snapshot) => snapshot.into_key()?,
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
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn structural_members_keep_nonblank_spelling_and_skip_failed_conversion()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut raw = serde_json::json!({"modes":[4,1],"fields":{
            "crosspost_fb":false,"crosspost_ig":false,"auto_fb":false,"auto_ig":false,
            "allow":[7,7],"deny":[],"can_have_mentions":true,"mention_count":0,"previous_mode":2,
            "org_default_suppressed":false,"custom_lists":[{"row_id":1,"selected":true,
            "list_id":"x","deleted":false,"close_friends_renamed":false,"member_jids":"a,, , b,a,bad,"}]},
            "list_ids":{"x":5},"contacts":{"a":1," b":2,"bad":null},"blocked":[],"enabled":[]});
        let key: Key = serde_json::from_value(raw.clone())?;
        assert_eq!(key.audiences[0].selected, BTreeSet::from([7]));
        assert_eq!(key.audiences[1].selected, BTreeSet::from([1, 2]));
        assert_eq!(key.audiences[1].custom_list, Some(5));
        raw["contacts"] = serde_json::json!({"a":1,"b":2,"bad":null});
        assert!(serde_json::from_value::<Key>(raw.clone()).is_err());
        raw["modes"] = serde_json::json!([4, 5]);
        let key: Key = serde_json::from_value(raw)?;
        assert_eq!(key.audiences.len(), 1);
        assert_eq!(key.audiences[0].mode, 5);
        Ok(())
    }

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
