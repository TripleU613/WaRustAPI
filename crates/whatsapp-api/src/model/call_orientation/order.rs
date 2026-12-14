//! Android 2.26.43.72 DmR.A0D, branch 0138 through 0262.
use serde::{Deserialize, Serialize};

/// Current tile. Use anonymous keys ordered like Jid.compareTo for ties.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Tile {
    /// Unique participant ordinal.
    pub key: u32,
    /// Eob.A06.
    pub score: i32,
    /// Eob.A0C.second.
    pub rank: i32,
}

/// Inputs at the A0I call, after any earlier reinsertion.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Input {
    /// Working list in insertion order.
    pub tiles: Vec<Tile>,
    /// Previous BGT values, null for missing entries.
    pub previous: Vec<Option<Tile>>,
    /// Resolved A0w participant.
    pub focus: Option<u32>,
    /// DmR.A0T.
    pub exclusive: bool,
    /// Auj participant.
    pub local: Option<u32>,
    /// Local Eob.A0V.
    pub duplicate: bool,
    /// F0D.A0r enables A0F.
    pub promote: bool,
    /// Eob.A0K keys at A0F.
    pub marked: std::collections::BTreeSet<u32>,
    /// A1H enables the unfocused split.
    pub split: bool,
    /// Resolve the publication stage when supplied.
    pub publish: Option<super::publish::Snapshot>,
}

/// Intermediate membership at the A0j/A0G boundary.
#[derive(Debug, Serialize)]
pub struct Lists {
    /// A0j members when resolved.
    pub primary: Vec<Tile>,
    /// A0G input or the unsplit list at 0262.
    pub remaining: Vec<Tile>,
    /// Whether the later 0262 branch must still determine placement.
    pub deferred: bool,
    /// Optional publication effects.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub publication: Option<super::publish::Effects>,
}

impl Input {
    pub(super) fn rank(&mut self, preserve: bool) -> Result<(), &'static str> {
        let tiles = &mut self.tiles;
        if !self.previous.is_empty() {
            if tiles.iter().skip(1).any(|t| t.score == i32::MAX) {
                return Err("rank exceeds supported comparator range");
            }
            let Some((first, others)) = tiles.split_first_mut() else {
                return Err("previous tiles require a current tile");
            };
            // DmR.A0I 0040 and 0074. The first A06 changes, others retain their raw scores.
            first.score = i32::MAX - 1;
            first.rank = first.score;
            for tile in others {
                tile.rank = if tile.score > 0 { tile.score } else { -1 };
            }
            // Few.compare selector 7 and DBb.A01 use descending pair.second then ascending JID.
            tiles.sort_by_key(|tile| (std::cmp::Reverse(tile.rank), tile.key));
            let limit = if preserve {
                4.min(tiles.len()).min(self.previous.len())
            } else {
                0
            };
            for slot in 1..limit {
                let Some(old) = &self.previous[slot] else {
                    continue;
                };
                let Some(found) = tiles
                    .iter()
                    .take(4)
                    .position(|t| t.key == old.key && t.score > 0)
                else {
                    continue;
                };
                // A0I 0144..0172 writes the displaced rank first and previous rank last.
                let displaced = tiles[slot].rank;
                tiles.swap(slot, found);
                tiles[slot].rank = displaced;
                tiles[found].rank = old.rank;
            }
        }
        Ok(())
    }
    /// Apply A0I with preservation enabled, then the focused or overflow branch.
    pub fn project(mut self) -> Result<Lists, &'static str> {
        self.rank(true)?;
        self.partition()
    }

    pub(super) fn partition(mut self) -> Result<Lists, &'static str> {
        let tiles = &mut self.tiles;
        let mut primary = Vec::new();
        let mut deferred = false;
        let mut secondary = false;
        let mut promoted_local = None;
        if let Some(pos) = tiles.iter().position(|t| Some(t.key) == self.focus) {
            primary.push(tiles.remove(pos));
            if self.exclusive {
                tiles.clear();
            } else {
                secondary = true;
                // A0H promotes self and optionally retains a second representation in A0j.
                if let Some(i) = tiles.iter().position(|t| Some(t.key) == self.local) {
                    let tile = tiles.remove(i);

                    if self.duplicate {
                        promoted_local = Some(tile.key);
                        primary.push(tile.clone());
                    }
                    tiles.insert(0, tile);
                }
                if self.promote
                    && let Some(i) = tiles.iter().position(|t| self.marked.contains(&t.key))
                {
                    let tile = tiles.remove(i);
                    tiles.insert(0, tile);
                }
            }
        } else if self.split && tiles.len() > 8 {
            // A0D 021c..025a sends the first six to A0j.
            secondary = true;
            primary.extend(tiles.drain(..6));
        } else {
            deferred = true;
        }
        let publication = self.publish.map(|snapshot| {
            if deferred {
                primary.append(tiles);
                deferred = false;
                return snapshot.unsplit(primary.len());
            }
            snapshot.finish(tiles, secondary, promoted_local)
        });
        Ok(Lists {
            primary,
            remaining: self.tiles,
            deferred,
            publication,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tile(key: u32, score: i32) -> Tile {
        Tile {
            key,
            score,
            rank: score,
        }
    }
    #[test]
    fn previous_slot_and_promotion() {
        let input = Input {
            tiles: vec![tile(4, 0), tile(3, 5), tile(2, 5), tile(1, 2)],
            previous: vec![None, Some(tile(1, 9))],
            focus: Some(4),
            local: Some(3),
            duplicate: true,
            promote: true,
            marked: [2].into(),
            ..Input::default()
        };
        let lists = input.project().unwrap();
        assert_eq!(lists.primary, [tile(4, i32::MAX - 1), tile(3, 5)]);
        assert_eq!(
            lists
                .remaining
                .iter()
                .map(|t| (t.key, t.rank))
                .collect::<Vec<_>>(),
            [(2, 9), (3, 5), (1, 5)]
        );
    }
    #[test]
    fn split_threshold() {
        for n in [8, 9] {
            let lists = Input {
                tiles: (0..n).map(|i| tile(i, 1)).collect(),
                split: true,
                ..Input::default()
            }
            .project()
            .unwrap();
            assert_eq!(lists.deferred, n == 8);
            assert_eq!(lists.primary.len(), if n == 8 { 0 } else { 6 });
        }
    }
}
