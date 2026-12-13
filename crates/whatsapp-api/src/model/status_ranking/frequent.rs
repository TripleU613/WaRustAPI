//! Android 2.26.43.72 frequent group ordering from resolved local rows.
use serde::{Deserialize, Deserializer};
use std::{cmp::Reverse, collections::HashMap};

/// Group row after Android identity resolution and eligibility filtering.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrequentRow {
    /// Caller-local group key.
    pub group: i64,
    /// Raw type, narrowed to a signed byte by 0xv.A0B.
    pub message_type: i32,
    /// The message_count column, independent of forward and share counts.
    pub message_count: i32,
}

/// Numeric chat inputs for 0Fy.A0D.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChatTime {
    /// 0i4.A0e, checked first for a nonzero time.
    pub primary: i64,
    /// 0i4.A0c, the comparison time.
    pub comparison: i64,
    /// Optional 0i4.A16 value read via 1fL.A02.
    pub fallback: Option<i64>,
}
impl ChatTime {
    fn effective(&self, use_fallback: bool) -> i64 {
        if self.primary != 0 {
            self.primary.max(self.comparison)
        } else if use_fallback {
            self.fallback.unwrap_or_default().max(self.comparison)
        } else {
            self.comparison
        }
    }
}

/// Numeric inputs for the unweighted HeT.A07 path.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrequentGroups {
    /// Eligible resolved group rows in cursor order.
    pub rows: Vec<FrequentRow>,
    /// Optional group key and chat time pairs. Missing chats contribute zero.
    #[serde(default)]
    pub chats: Vec<(i64, ChatTime)>,
    /// 0Fy.A0D property 0x27bc for a zero primary time.
    pub use_fallback: bool,
    /// Group keys in Android score-map iteration order for exact ties.
    /// Unlisted keys use the earliest contributing type position.
    #[serde(default)]
    pub tie_order: Vec<i64>,
}

impl FrequentGroups {
    /// Apply Android's last-row replacement, wrapping sum and descending comparators.
    pub fn ordered(self) -> Vec<i64> {
        let mut latest = HashMap::new();
        for (position, row) in self.rows.into_iter().enumerate() {
            // 0xv.A0B 0136–018a and HFl.equals use (resolved jid, byte type).
            let entry = latest
                .entry((row.group, row.message_type as i8))
                .or_insert((position, 0));
            entry.1 = row.message_count;
        }
        let mut scores = HashMap::new();
        for ((group, _), (position, count)) in latest {
            // 0xv.A01 skips individual zeros, retaining a sum that wraps to zero.
            if count == 0 {
                continue;
            }
            let entry = scores.entry(group).or_insert((position, 0_i32));
            entry.0 = entry.0.min(position);
            entry.1 = entry.1.wrapping_add(count);
        }
        let chats: HashMap<_, _> = self.chats.into_iter().collect();
        let mut ties = HashMap::new();
        for (i, key) in self.tie_order.into_iter().enumerate() {
            ties.entry(key).or_insert(i);
        }
        let mut groups: Vec<_> = scores
            .into_iter()
            .map(|(key, (position, count))| {
                let time = chats
                    .get(&key)
                    .map_or(0, |t| t.effective(self.use_fallback));
                let rank = ties.get(&key).copied().unwrap_or(usize::MAX);
                // 3eW.compare case 30 and 3eX.compare case 17 reverse operands.
                ((Reverse(count), Reverse(time), rank, position), key)
            })
            .collect();
        groups.sort_unstable_by_key(|&(order, _)| order);
        groups.into_iter().map(|(_, key)| key).collect()
    }
}

pub(super) fn deserialize_groups<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<i64>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Source {
        Ordered(Vec<i64>),
        Rows(FrequentGroups),
    }
    Ok(match Source::deserialize(deserializer)? {
        Source::Ordered(keys) => keys,
        Source::Rows(input) => input.ordered(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(group: i64, message_type: i32, message_count: i32) -> FrequentRow {
        FrequentRow {
            group,
            message_type,
            message_count,
        }
    }
    #[test]
    fn narrow_before_replacing_and_keep_wraparound() {
        let input = FrequentGroups {
            rows: vec![
                row(1, 255, 100),
                row(1, -1, 2),
                row(1, 2, 3),
                row(2, 0, 6),
                row(3, 0, 0),
                row(4, 0, i32::MAX),
                row(4, 1, 1),
                row(5, 0, 3),
                row(5, 1, -3),
                row(6, 0, -1),
            ],
            chats: vec![],
            use_fallback: false,
            tie_order: vec![],
        };
        assert_eq!(input.ordered(), [2, 1, 5, 6, 4]);
    }
    #[test]
    fn compare_time_only_after_count_then_keep_supplied_ties() {
        let order = |use_fallback| {
            FrequentGroups {
                rows: (1..=6)
                    .map(|key| row(key, 0, if key == 6 { 2 } else { 1 }))
                    .collect(),
                chats: vec![
                    (
                        1,
                        ChatTime {
                            primary: 0,
                            comparison: 1,
                            fallback: Some(10),
                        },
                    ),
                    (
                        2,
                        ChatTime {
                            primary: 3,
                            comparison: 7,
                            fallback: Some(20),
                        },
                    ),
                    (
                        3,
                        ChatTime {
                            primary: 4,
                            comparison: 1,
                            fallback: None,
                        },
                    ),
                ],
                use_fallback,
                tie_order: vec![5, 4],
            }
            .ordered()
        };
        assert_eq!(order(true), [6, 1, 2, 3, 5, 4]);
        assert_eq!(order(false), [6, 2, 3, 1, 5, 4]);
    }
}
