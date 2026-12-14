//! Validation-key projection of Android 2.26.43.72 LX/8DO.A03 and LX/0y2.A0G.
//! Assign list and contact handles in ascending Java string order (no embedded NUL).

use super::key::{Model, Snapshot, Switch};
use std::collections::BTreeSet;

/// One raw selection before audience expansion.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    /// Model with modes in iteration order.
    pub selection: Model,
    /// Account handle.
    pub account: Option<u32>,
    /// Blocked contact handles.
    pub blocked: BTreeSet<u32>,
    /// Effective switches.
    pub enabled: BTreeSet<Switch>,
}

impl Selection {
    /// Expand the key-relevant fields, preserving the context for LX/0y2.A0Z.
    pub fn expand(self) -> Snapshot {
        Snapshot {
            models: expand(self.selection),
            account: self.account,
            blocked: self.blocked,
            enabled: self.enabled,
        }
    }
}

fn singleton(mode: i32) -> Model {
    Model {
        modes: vec![mode],
        allow: BTreeSet::new(),
        deny: BTreeSet::new(),
        lists: vec![],
    }
}

// LX/8de.invoke case 49. At 0208 mode 1 returns v0 (2), while mode 2
// jumps to 0218 and returns v1 (1). Mode 4 falls through to rank 3.
fn rank(mode: i32) -> u8 {
    match mode {
        0 => 0,
        2 => 1,
        1 => 2,
        4 => 3,
        _ => 4,
    }
}

fn expand(mut model: Model) -> Vec<Model> {
    // LX/8DO.A03 0008..0088, LX/2L7.A17 boxes 5.
    if model.modes.contains(&5) {
        return vec![singleton(5)];
    }
    let mut seen = BTreeSet::new();
    model.modes.retain(|mode| seen.insert(*mode));
    if model.modes.len() <= 1
        && model
            .lists
            .iter()
            .filter(|row| row.selected)
            .take(2)
            .count()
            <= 1
    {
        return vec![model];
    }
    // Mode 4 contributes one copy per selected row. If nothing would be
    // emitted A03 02a8..02bc returns the original model instead.
    if model.modes.is_empty() {
        return vec![model];
    }
    let mut output = Vec::new();
    for mode in model.modes {
        if mode == 4 {
            for row in std::mem::take(&mut model.lists)
                .into_iter()
                .filter(|row| row.selected)
            {
                output.push(Model {
                    lists: vec![row],
                    ..singleton(4)
                });
            }
        } else {
            let mut part = singleton(mode);
            // Only the list consumed by A0M is needed for the key.
            match mode {
                1 => part.allow = std::mem::take(&mut model.allow),
                2 => part.deny = std::mem::take(&mut model.deny),
                _ => {}
            }
            output.push(part);
        }
    }
    // LX/Fez.compare case 32 uses mode rank, first selected ID (8dU case 0),
    // then sorted raw JIDs joined by NUL (Fge case 23). Distinct non-custom
    // modes with equal rank have empty keys and retain iteration order.
    output.sort_by(|a, b| {
        rank(a.modes[0]).cmp(&rank(b.modes[0])).then_with(|| {
            match (a.lists.first(), b.lists.first()) {
                (Some(x), Some(y)) => {
                    x.id.cmp(&y.id)
                        .then_with(|| x.members.iter().flatten().cmp(y.members.iter().flatten()))
                }
                _ => std::cmp::Ordering::Equal,
            }
        })
    });
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::status_privacy::reuse::{Unit, key::CustomList};

    fn units(modes: Vec<i32>, rows: &[(u32, u32, bool)]) -> Vec<Unit> {
        expand(Model {
            modes,
            allow: [7].into(),
            deny: [8].into(),
            lists: rows
                .iter()
                .map(|&(id, jid, selected)| CustomList {
                    id: Some(id),
                    members: Some([jid].into()),
                    selected,
                })
                .collect(),
        })
        .into_iter()
        .map(Unit::from)
        .collect()
    }

    #[test]
    fn sorts_modes_then_list_and_member_handles() {
        let result = units(
            vec![4, 3, 1, 2, 4, 0],
            &[(9, 5, true), (7, 6, true), (7, 4, true), (1, 1, false)],
        );
        assert_eq!(
            result.iter().map(|u| u.mode).collect::<Vec<_>>(),
            [0, 2, 1, 4, 4, 4, 3]
        );
        assert_eq!(
            result
                .iter()
                .flat_map(|u| u.selected.iter().copied())
                .collect::<Vec<_>>(),
            [8, 7, 4, 6, 5]
        );
        assert!(result[2].custom_list.is_none());
    }

    #[test]
    fn singleton_and_override_paths() {
        let rows = [(9, 1, true)];
        assert_eq!(units(vec![1, 1], &rows)[0].custom_list, Some(9));
        assert_eq!(
            units(vec![4, 5, 1], &rows),
            [Unit {
                mode: 5,
                custom_list: None,
                selected: BTreeSet::new()
            }]
        );
        assert_eq!(units(vec![4, 2], &[]).len(), 1);
        assert_eq!(units(vec![4], &[])[0].mode, 4);
        assert_eq!(units(vec![], &[(1, 2, true), (2, 3, true)])[0].mode, 3);
    }
}
