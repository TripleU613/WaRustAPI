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
    pub(super) fn effective(&self, use_fallback: bool) -> i64 {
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
        order_counts(
            latest
                .into_iter()
                .map(|((group, _), (position, count))| (group, position, count)),
            self.chats,
            self.use_fallback,
            self.tie_order,
        )
    }
}

fn order_counts(
    counts: impl Iterator<Item = (i64, usize, i32)>,
    chats: Vec<(i64, ChatTime)>,
    use_fallback: bool,
    tie_order: Vec<i64>,
) -> Vec<i64> {
    let mut scores = HashMap::new();
    for (group, position, count) in counts {
        // 0xv.A01 skips individual zeros, retaining a sum that wraps to zero.
        if count == 0 {
            continue;
        }
        let entry = scores.entry(group).or_insert((position, 0_i32));
        entry.0 = entry.0.min(position);
        entry.1 = entry.1.wrapping_add(count);
    }
    let chats: HashMap<_, _> = chats.into_iter().collect();
    let mut ties = HashMap::new();
    for (i, key) in tie_order.into_iter().enumerate() {
        ties.entry(key).or_insert(i);
    }
    let mut groups: Vec<_> = scores
        .into_iter()
        .map(|(key, (position, count))| {
            let time = chats.get(&key).map_or(0, |t| t.effective(use_fallback));
            let rank = ties.get(&key).copied().unwrap_or(usize::MAX);
            // 3eW.compare case 30 and 3eX.compare case 17 reverse operands.
            ((Reverse(count), Reverse(time), rank, position), key)
        })
        .collect();
    groups.sort_unstable_by_key(|&(order, _)| order);
    groups.into_iter().map(|(_, key)| key).collect()
}

/// One available_message_view record. Include incoming and non-group rows
/// in the boundary sample even if they will never increase a group count.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HistoryRow {
    /// Database sort key.
    pub sort_id: i64,
    /// Received time in milliseconds.
    pub received_timestamp: Option<i64>,
    /// Raw database column. Only 1 is outgoing.
    pub from_me: Option<i64>,
    /// Raw status. SQL IS NOT includes null.
    pub status: Option<i64>,
    /// Resolved eligible group key, absent for other chats.
    pub group: Option<i64>,
    /// Full cursor type before any later cold load.
    pub message_type: Option<i32>,
    /// Raw origination flags, with missing values read as zero.
    pub origination_flags: Option<i64>,
}

/// Gl5 counters produced by a fresh Android frequency scan.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct TypeCounts {
    /// All eligible messages.
    pub messages: i32,
    /// Messages with the forward bit.
    pub forwards: i32,
    /// Non-forward shares.
    pub shares: i32,
    /// Cross-app shares when separately counted.
    pub cross_app_shares: i32,
}

impl TypeCounts {
    fn add(&mut self, flags: i64, include_cross: bool, count_cross: bool) {
        // 0xv.A04 0000–0076. Forward wins over share. Both paths
        // converge on the independent cross-app test at 0036.
        let cross = flags & 0x3000_0000_0000 != 0;
        self.messages = self.messages.wrapping_add(1);
        if flags & 1 != 0 {
            self.forwards = self.forwards.wrapping_add(1);
        } else if flags & 0x0400_0000_0000 != 0 || (include_cross && cross) {
            self.shares = self.shares.wrapping_add(1);
        }
        if count_cross && cross {
            self.cross_app_shares = self.cross_app_shares.wrapping_add(1);
        }
    }
}

/// Rebuild the fresh frequency map from supplied numeric history.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrequencyHistory {
    /// Wall clock in milliseconds at scan time.
    pub now: i64,
    /// Full account sample in local cursor order.
    pub history: Vec<HistoryRow>,
    /// 0xv.A00 property 0x3e44. Defaults to false for the preview.
    #[serde(default)]
    pub include_cross: bool,
    /// 0xv.A00 property 0x80f3. Defaults to false for the preview.
    #[serde(default)]
    pub count_cross: bool,
    /// Optional group times for equal message counts.
    #[serde(default)]
    pub chats: Vec<(i64, ChatTime)>,
    /// 0Fy.A0D time fallback gate.
    pub use_fallback: bool,
    /// Native map order for exact ties.
    #[serde(default)]
    pub tie_order: Vec<i64>,
}

impl FrequencyHistory {
    /// First sort ID included in the second query, or zero for an empty sample.
    pub fn start_sort_id(&self) -> i64 {
        // 0xv.A0C supplies 8. A00 0018–0088 samples 4096 positive
        // timestamps by descending sort ID and includes the crossing row.
        const LIMIT: usize = 4096;
        let cutoff = self.now.wrapping_sub(8 * 86_400_000);
        let mut sample = std::collections::BinaryHeap::new();
        for (i, row) in self.history.iter().enumerate() {
            if row.received_timestamp.is_some_and(|t| t > 0) {
                sample.push(Reverse((row.sort_id, Reverse(i))));
                if sample.len() > LIMIT {
                    sample.pop();
                }
            }
        }
        let mut start = 0;
        for Reverse((id, Reverse(i))) in sample.into_sorted_vec() {
            start = id;
            if self.history[i]
                .received_timestamp
                .is_some_and(|t| t <= cutoff)
            {
                break;
            }
        }
        start
    }

    /// Counters per resolved group and full message type in first-seen order.
    pub fn counts(&self) -> Vec<((i64, i32), TypeCounts)> {
        let start = self.start_sort_id();
        let mut positions = HashMap::new();
        let mut result = Vec::new();
        for row in &self.history {
            // 0xv.A00 00c0–01b8 binds "6" to status IS NOT ?.
            if row.sort_id < start || row.from_me != Some(1) || row.status == Some(6) {
                continue;
            }
            let Some(group) = row.group else { continue };
            let key = (group, row.message_type.unwrap_or_default());
            let pos = *positions.entry(key).or_insert_with(|| {
                result.push((key, TypeCounts::default()));
                result.len() - 1
            });
            result[pos].1.add(
                row.origination_flags.unwrap_or_default(),
                self.include_cross,
                self.count_cross,
            );
        }
        result
    }

    /// Order the freshly rebuilt map without the cold cursor's byte narrowing.
    pub fn ordered(self) -> Vec<i64> {
        // 0xv.A0C 00d2–00dc installs the scan map directly.
        let counts = self
            .counts()
            .into_iter()
            .enumerate()
            .map(|(position, ((group, _), c))| (group, position, c.messages));
        order_counts(counts, self.chats, self.use_fallback, self.tie_order)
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
        History(FrequencyHistory),
    }
    Ok(match Source::deserialize(deserializer)? {
        Source::Ordered(keys) => keys,
        Source::Rows(input) => input.ordered(),
        Source::History(input) => input.ordered(),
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

#[cfg(test)]
mod history_tests {
    use super::*;
    const NOW: i64 = 900_000_000;
    fn row(id: i64) -> HistoryRow {
        HistoryRow {
            sort_id: id,
            received_timestamp: Some(NOW),
            from_me: Some(1),
            status: None,
            group: Some(1),
            message_type: Some(1),
            origination_flags: None,
        }
    }
    fn scan(history: Vec<HistoryRow>) -> FrequencyHistory {
        FrequencyHistory {
            history,
            now: NOW,
            chats: vec![],
            use_fallback: false,
            tie_order: vec![],
            include_cross: false,
            count_cross: false,
        }
    }
    #[test]
    fn global_boundary_before_group_and_outgoing_filters() {
        let s = scan(vec![
            row(1),
            HistoryRow {
                received_timestamp: Some(NOW - 8 * 86_400_000),
                group: None,
                from_me: Some(0),
                ..row(2)
            },
            row(2),
            HistoryRow {
                received_timestamp: None,
                ..row(3)
            },
            HistoryRow {
                status: Some(6),
                ..row(4)
            },
            HistoryRow {
                from_me: None,
                ..row(5)
            },
        ]);
        assert_eq!(s.start_sort_id(), 2);
        assert_eq!(s.counts()[0].1.messages, 2);
    }
    #[test]
    fn bounded_sample_and_empty_sample_have_distinct_start_keys() {
        let s = scan((1..=4097).map(row).collect());
        assert_eq!(s.start_sort_id(), 2);
        assert_eq!(s.counts()[0].1.messages, 4096);
        let empty = scan(vec![
            HistoryRow {
                received_timestamp: Some(0),
                ..row(-1)
            },
            HistoryRow {
                received_timestamp: None,
                ..row(0)
            },
        ]);
        assert_eq!(empty.start_sort_id(), 0);
        assert_eq!(empty.counts()[0].1.messages, 1);
    }
    #[test]
    fn full_type_survives_rebuild_and_flags_have_independent_gates() {
        let mut s = scan(vec![
            HistoryRow {
                origination_flags: Some(0x1400_0000_0001),
                ..row(1)
            },
            HistoryRow {
                origination_flags: Some(0x2000_0000_0000),
                ..row(2)
            },
            HistoryRow {
                origination_flags: Some(0x0400_0000_0000),
                ..row(3)
            },
            HistoryRow {
                message_type: Some(257),
                ..row(4)
            },
        ]);
        assert_eq!(
            s.counts()[0].1,
            TypeCounts {
                messages: 3,
                forwards: 1,
                shares: 1,
                cross_app_shares: 0
            }
        );
        s.include_cross = true;
        s.count_cross = true;
        assert_eq!(
            s.counts()[0].1,
            TypeCounts {
                messages: 3,
                forwards: 1,
                shares: 2,
                cross_app_shares: 2
            }
        );
        assert_eq!(s.counts()[1].0, (1, 257));
    }
}
