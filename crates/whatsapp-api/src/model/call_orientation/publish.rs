//! Android 2.26.43.72 DmR.A0D and A0G list publication.
use super::order::Tile;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Optional publication-time inputs.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Snapshot {
    /// Present only for Dl4 with an available A09 snapshot.
    pub wave: Option<Wave>,
    /// El0.A01 key if present.
    pub target: Option<u32>,
    /// Existing Eob.A0Q keys.
    pub flagged: BTreeSet<u32>,
    /// Eob.A0a keys excluded from a new flag.
    pub excluded: BTreeSet<u32>,
    /// Previous A0L represented as ordered key and score pairs.
    pub previous: Option<Vec<(u32, i32)>>,
}

/// Dl4 and F0D observations. All predicates default to false.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Wave {
    /// Dl4.A01 before publication.
    pub visible: bool,
    /// F0D.A0Y.
    pub y: bool,
    /// F0D.A05.
    pub kind: i32,
    /// F0D.A08.
    pub button: i32,
    /// F0D.A0G present.
    pub group: bool,
    /// F0D.A0T.
    pub t: bool,
    /// F0D.A0e.
    pub e: bool,
    /// F0D.A0S.
    pub s: bool,
    /// 1Cp.A03 accepts ACTIVE and CONNECTED_LONELY.
    pub active_or_lonely: bool,
}

/// Side effects beyond the two participant lists.
#[derive(Debug, Default, Serialize, PartialEq, Eq)]
pub struct Effects {
    /// Resource appended after the primary tiles, if any.
    pub wave_resource: Option<u32>,
    /// Dl4.A1M receives true on either visibility transition.
    pub wave_changed: bool,
    /// A0Q keys in secondary list order.
    pub flagged: Vec<u32>,
    /// A0L write, absent when A0G is bypassed.
    pub signature_changed: Option<bool>,
}

impl Snapshot {
    pub(super) fn unsplit(self, count: usize) -> Effects {
        let Some(w) = self.wave else {
            return Effects::default();
        };
        // A0D 0284..02f0, F0D.A02 narrows the count limit without A0G.
        let limit = if !w.group && (w.t || w.e) { 1 } else { 2 };
        let show = !w.y && w.kind == 0 && w.button != 0 && count <= limit && w.active_or_lonely;
        // A0D 030c..036c selects the label before 07Z.A17 appends the button.
        let wave_resource = show.then_some(if w.button == 1 {
            0x7f125585
        } else if w.s {
            0x7f125587
        } else if w.group {
            0x7f12558a
        } else {
            0x7f12558b
        });
        Effects {
            wave_resource,
            wave_changed: w.visible != show,
            ..Effects::default()
        }
    }

    pub(super) fn finish(
        mut self,
        tiles: &[Tile],
        secondary: bool,
        promoted: Option<u32>,
    ) -> Effects {
        if !secondary {
            return Effects::default();
        }
        // A0H sets Ez9.A0R on the duplicated local tile. A01 maps it to Eob.A0Q.
        if let Some(key) = promoted {
            self.flagged.insert(key);
        }
        let mut flagged = Vec::new();
        let mut matched = false;
        for tile in tiles {
            // A0G clears all flags without a target, otherwise sets only the first eligible match.
            if let Some(target) = self.target {
                if !matched && tile.key == target && !self.excluded.contains(&target) {
                    matched = true;
                    flagged.push(target);
                } else if self.flagged.contains(&tile.key) {
                    flagged.push(tile.key);
                }
            }
        }
        // A0G 00ec..0114 compares key#score pairs but publishes even on equality.
        let unchanged = self
            .previous
            .is_some_and(|old| old.into_iter().eq(tiles.iter().map(|t| (t.key, t.score))));
        Effects {
            flagged,
            signature_changed: Some(!unchanged),
            ..Effects::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wave_limit_and_toggle() {
        let make = |group| Snapshot {
            wave: Some(Wave {
                visible: true,
                button: 2,
                t: true,
                active_or_lonely: true,
                group,
                ..Wave::default()
            }),
            ..Snapshot::default()
        };
        let hidden = make(false).unsplit(2);
        assert!(hidden.wave_changed && hidden.wave_resource.is_none());
        let shown = make(true).unsplit(2);
        assert!(!shown.wave_changed);
        assert_eq!(shown.wave_resource, Some(0x7f12558a));
    }
    #[test]
    fn same_signature_still_updates_flags() {
        let t = [Tile {
            key: 3,
            score: 4,
            rank: 8,
        }];
        let s = Snapshot {
            target: Some(3),
            previous: Some(vec![(3, 4)]),
            ..Snapshot::default()
        };
        let result = s.finish(&t, true, None);
        assert_eq!(result.flagged, [3]);
        assert_eq!(result.signature_changed, Some(false));
        assert!(
            Snapshot::default()
                .finish(&t, true, Some(3))
                .flagged
                .is_empty()
        );
    }
}
