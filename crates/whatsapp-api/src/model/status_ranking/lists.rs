//! Android 2.26.43.72 Hfj.A0G and Hfj.A03 chat list projection.
use super::features::FeatureSelection;
use serde::Deserialize;
use serde_json::Number;
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    // Local key, Jid.getType(), resolved 0x9.A03.
    identities: Vec<(i64, i32, bool)>,
    frequent: Vec<i64>,
    frequent_v2: Vec<i64>,
    recent: Vec<i64>,
    pinned: HashSet<i64>,
    allow_list: Vec<i64>,
}

#[derive(Default)]
struct Ordered {
    positions: HashMap<i64, usize>,
    size: usize,
}

impl Ordered {
    fn push(&mut self, key: i64) {
        // Gq5.A00 uses the current zero-based index, then advances even on repeats.
        self.positions.insert(key, self.size);
        self.size += 1;
    }
}

#[derive(Default)]
struct Side {
    frequent: Ordered,
    frequent_v2: Ordered,
    recent: Ordered,
    pinned: HashSet<i64>,
}

/// Precomputed H0H list indexes for a resolved Hfj.A0G snapshot.
#[derive(Default, Deserialize)]
#[serde(try_from = "Snapshot")]
pub struct ChatLists {
    direct: Side,
    group: Side,
    allowed: Ordered,
}

impl std::fmt::Debug for ChatLists {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ChatLists([redacted])")
    }
}

impl TryFrom<Snapshot> for ChatLists {
    type Error = &'static str;
    fn try_from(snapshot: Snapshot) -> Result<Self, Self::Error> {
        let mut types = HashMap::new();
        for (key, kind, special) in snapshot.identities {
            // IDW.invoke cases 28/29, 0Dn.A0l and Gq3.A00. A0k includes
            // 7 and 11, but A0g and A0i remove them from the direct side.
            let side = match kind {
                1 | 2 => Some(true),
                0 | 18 | 22 | 26 if !special => Some(false),
                _ => None,
            };
            if types.insert(key, side).is_some() {
                return Err("duplicate chat list identity");
            }
        }
        let group = |key: &i64| types.get(key).copied().ok_or("missing chat list identity");
        let mut output = Self::default();
        // Hfj.A03 filters each collection independently and preserves traversal order.
        for (keys, direct, groups) in [
            (
                snapshot.frequent,
                &mut output.direct.frequent,
                &mut output.group.frequent,
            ),
            (
                snapshot.frequent_v2,
                &mut output.direct.frequent_v2,
                &mut output.group.frequent_v2,
            ),
            (
                snapshot.recent,
                &mut output.direct.recent,
                &mut output.group.recent,
            ),
        ] {
            for key in keys {
                match group(&key)? {
                    Some(true) => groups.push(key),
                    Some(false) => direct.push(key),
                    None => {}
                }
            }
        }
        for key in snapshot.pinned {
            if let Some(is_group) = group(&key)? {
                let side = if is_group {
                    &mut output.group
                } else {
                    &mut output.direct
                };
                side.pinned.insert(key);
            }
        }
        // Hfj.A0G 01ec passes an empty allow list to the group projection.
        for key in snapshot.allow_list {
            if group(&key)? == Some(false) {
                output.allowed.push(key);
            }
        }
        Ok(output)
    }
}

impl ChatLists {
    pub(super) fn insert(
        &self,
        values: &mut BTreeMap<String, Number>,
        selection: &FeatureSelection,
        user: i64,
        kind: i32,
    ) {
        // IDr.invoke 019c–0226 binds one side or neither for type 2.
        let direct = matches!(kind, 0 | 3);
        let group = kind == 1;
        let mut put = |key: &str, n: usize| {
            if selection.allows(key) {
                values.insert(key.to_owned(), n.into());
            }
        };
        // Hdu.A05 0276–04fe. An unbound membership check still emits zero.
        put(
            "is_pinned",
            usize::from(direct && self.direct.pinned.contains(&user)),
        );
        put(
            "groups_is_pinned",
            usize::from(group && self.group.pinned.contains(&user)),
        );
        put(
            "is_in_allow_list",
            usize::from(direct && self.allowed.positions.contains_key(&user)),
        );
        let (side, keys, pinned) = if direct {
            if self.allowed.size > 0 {
                put("status_allow_list_size", self.allowed.size);
            }
            (
                &self.direct,
                [
                    ("frequent_pos", "frequents_no"),
                    ("frequent_pos_v2", "frequents_no_v2"),
                    ("recents_pos", "recents_no"),
                ],
                "pinned_no",
            )
        } else if group {
            (
                &self.group,
                [
                    ("groups_frequents_pos", "groups_frequents_number"),
                    ("groups_frequent_pos_v2", "groups_frequents_no_v2"),
                    ("groups_recents_position", "groups_recents_number"),
                ],
                "groups_pinned_number",
            )
        } else {
            return;
        };
        // HYZ.A02 omits empty totals. DBc.A14 preserves a zero position.
        if !side.pinned.is_empty() {
            put(pinned, side.pinned.len());
        }
        for (list, (position, total)) in [&side.frequent, &side.frequent_v2, &side.recent]
            .into_iter()
            .zip(keys)
        {
            if list.size > 0 {
                put(total, list.size);
            }
            if let Some(&index) = list.positions.get(&user) {
                put(position, index);
            }
        }
    }
}
