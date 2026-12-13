//! Android 2.26.43.72 call inputs for status ranking. See docs/protocol/status.md.
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Raw call_log columns. SQL nulls are distinct from zero.
#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RankingCall {
    /// Local user row. Unresolved calls can still contribute to totals.
    pub user: Option<i64>,
    /// Android call timestamp in milliseconds.
    pub timestamp: Option<i64>,
    /// Raw duration, tested for positivity.
    pub duration: Option<i64>,
    /// Raw video_call. Only exact 0 and 1 contribute.
    pub video: Option<i64>,
    /// Raw group_jid_row_id.
    pub group: Option<i64>,
    /// Raw call_link_row_id.
    pub link: Option<i64>,
}

impl std::fmt::Debug for RankingCall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RankingCall([redacted])")
    }
}

/// H1H audio and video pair after cursor getInt.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CallCounts {
    /// Audio count.
    pub audio: i32,
    /// Video count.
    pub video: i32,
}
impl CallCounts {
    fn add(self, rhs: Self) -> Self {
        Self {
            audio: self.audio.wrapping_add(rhs.audio),
            video: self.video.wrapping_add(rhs.video),
        }
    }
}

/// HWh cached values for one requested user.
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CachedCalls {
    /// Counts for this user before today's local midnight.
    pub counts: CallCounts,
    /// Account totals for the cached days.
    pub total: CallCounts,
}

/// Status call inputs keyed by resolved local user row. No final score.
#[derive(Default, PartialEq, Eq)]
pub struct StatusCallCounts {
    /// Account-wide counts, including users outside the requested set.
    pub total: CallCounts,
    /// Sparse counts by resolved user row.
    pub users: HashMap<i64, CallCounts>,
}
impl std::fmt::Debug for StatusCallCounts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StatusCallCounts([redacted])")
    }
}

/// HeT.A00 holds the account totals for a single cutoff.
/// Keep one instance per account generation. No participant IDs are retained.
#[derive(Default, Debug)]
pub struct StatusCallCache {
    total: Option<(i64, CallCounts)>,
}

impl StatusCallCache {
    /// Rebuild individual counts and reuse the aggregate only at the same
    /// Android midnight. Supply the local 30-day boundary and cutoff in ms.
    pub fn build(
        &mut self,
        rows: &[RankingCall],
        users: &[i64],
        start: i64,
        today: i64,
    ) -> StatusCallCounts {
        // HeT.A06 04de..0548 compares only the end time before calling
        // 0kd.A04. The separate 0kd.A02 query runs for each nonempty list.
        let cached = self
            .total
            .filter(|(cutoff, _)| *cutoff == today)
            .map(|(_, total)| total);
        let mut out = StatusCallCounts::aggregate(rows, users, start, today, cached);
        self.total = Some((today, out.total));
        // HeT.A06 0574..05f0 creates an HWh even on a missing pair.
        for &id in users {
            out.users.entry(id).or_default();
        }
        out
    }
}

impl StatusCallCounts {
    /// Combine 0kd.A02 and A04 over one snapshot. The upper bound is
    /// exclusive except for i64::MAX, which omits the upper predicate.
    pub fn window(rows: &[RankingCall], users: &[i64], start: i64, end: i64) -> Self {
        Self::aggregate(rows, users, start, end, None)
    }

    fn aggregate(
        rows: &[RankingCall],
        users: &[i64],
        start: i64,
        end: i64,
        cached: Option<CallCounts>,
    ) -> Self {
        let mut out = Self {
            total: cached.unwrap_or_default(),
            ..Default::default()
        };
        if cached.is_some() && users.is_empty() {
            return out;
        }

        let requested: std::collections::HashSet<_> = users.iter().copied().collect();
        for row in rows {
            // 0kd.A02 0176..01a4 and A04 0070..008e use SQL equality.
            if row.group != Some(0)
                || row.link != Some(0)
                || row.duration.is_none_or(|n| n <= 0)
                || !row
                    .timestamp
                    .is_some_and(|t| t >= start && (end == i64::MAX || t < end))
            {
                continue;
            }
            let delta = CallCounts {
                audio: i32::from(row.video == Some(0)),
                video: i32::from(row.video == Some(1)),
            };
            if cached.is_none() {
                out.total = out.total.add(delta);
            }
            if let Some(id) = row.user
                && requested.contains(&id)
            {
                // GROUP BY still yields a pair when both CASE sums are zero.
                let entry = out.users.entry(id).or_default();
                *entry = entry.add(delta);
            }
        }
        out
    }

    /// Expand a built snapshot into HWh entries accepted by ranked.
    /// All entries carry the same account totals.
    pub fn cache_entries(&self) -> Vec<(i64, CachedCalls)> {
        self.users
            .iter()
            .map(|(&id, &counts)| {
                (
                    id,
                    CachedCalls {
                        counts,
                        total: self.total,
                    },
                )
            })
            .collect()
    }

    /// Replay Hfj.A01 with caller-resolved GPR local calendar boundaries.
    /// Pass the 30-day start and today's midnight in milliseconds. Cache
    /// entries follow Android map iteration order for the shared total.
    pub fn ranked(
        rows: &[RankingCall],
        users: &[i64],
        start: i64,
        today: i64,
        cache: &[(i64, CachedCalls)],
    ) -> Self {
        // 0kd.A05 0000..002c skips even the total query for an empty list.
        if users.is_empty() {
            return Self::default();
        }
        if cache.is_empty() {
            return Self::window(rows, users, start, i64::MAX);
        }
        let recent = Self::window(rows, users, today, i64::MAX);
        let requested: std::collections::HashSet<_> = users.iter().copied().collect();
        let mut seen = std::collections::HashSet::new();
        let mut out = Self::default();
        for &(id, prior) in cache {
            if !requested.contains(&id) || !seen.insert(id) {
                continue;
            }
            // Hfj.A01 017e..0184 and 0264..0286 use one cached total.
            if seen.len() == 1 {
                out.total = prior.total;
            }
            let pair = prior
                .counts
                .add(recent.users.get(&id).copied().unwrap_or_default());
            if pair.audio > 0 || pair.video > 0 {
                out.users.insert(id, pair);
            }
        }
        out.total = out.total.add(recent.total);
        // Hfj.A01 013c, 0206..0262 fetches the full window only for misses.
        let missing: Vec<_> = requested.difference(&seen).copied().collect();
        if !missing.is_empty() {
            out.users.extend(
                Self::window(rows, &missing, start, i64::MAX)
                    .users
                    .into_iter()
                    .filter(|(_, p)| p.audio > 0 || p.video > 0),
            );
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(user: i64, t: i64, v: i64) -> RankingCall {
        RankingCall {
            user: Some(user),
            timestamp: Some(t),
            duration: Some(1),
            video: Some(v),
            group: Some(0),
            link: Some(0),
        }
    }
    fn pair(audio: i32, video: i32) -> CallCounts {
        CallCounts { audio, video }
    }
    #[test]
    fn midnight_cache_reuses_only_totals_and_supplies_explicit_zeroes() {
        let mut cache = StatusCallCache::default();
        let calls = [row(1, 0, 0), row(9, 9, 1), row(2, 10, 1), row(1, -1, 0)];
        let snapshot = cache.build(&calls, &[1, 2, 2], 0, 10);
        assert_eq!(snapshot.total, pair(1, 1));
        assert_eq!(
            snapshot.users,
            HashMap::from([(1, pair(1, 0)), (2, pair(0, 0))])
        );
        let merged = StatusCallCounts::ranked(&calls, &[1, 2], 0, 10, &snapshot.cache_entries());
        assert_eq!(
            merged,
            StatusCallCounts::ranked(&calls, &[1, 2], 0, 10, &[])
        );
        let changed = cache.build(&[row(2, 5, 1)], &[1, 2], 0, 10);
        assert_eq!(changed.total, pair(1, 1));
        assert_eq!(changed.users[&1], pair(0, 0));
        assert_eq!(changed.users[&2], pair(0, 1));
        let rolled = cache.build(&calls, &[], 0, 11);
        assert_eq!(rolled.total, pair(1, 2));
        assert!(rolled.users.is_empty());
        assert_eq!(cache.build(&[], &[1], 0, 11).total, rolled.total);
        assert_eq!(cache.build(&[], &[1], 0, 10).total, pair(0, 0));
    }

    #[test]
    fn ranking_window_keeps_exact_sql_nulls_and_bounds() {
        let r = row(1, 10, 0);
        let rows = [
            r,
            row(2, 11, 2),
            row(3, 12, 1),
            row(1, 9, 1),
            row(1, 13, 0),
            row(1, i64::MAX, 1),
            RankingCall { group: None, ..r },
            RankingCall { link: None, ..r },
            RankingCall {
                group: Some(1),
                ..r
            },
            RankingCall {
                link: Some(-1),
                ..r
            },
            RankingCall {
                duration: Some(0),
                ..r
            },
            RankingCall {
                timestamp: None,
                ..r
            },
            RankingCall { user: None, ..r },
        ];
        let result = StatusCallCounts::window(&rows, &[1, 1, 2, 4], 10, 13);
        assert_eq!(result.total, pair(2, 1));
        assert_eq!(
            result.users,
            HashMap::from([(1, pair(1, 0)), (2, pair(0, 0))])
        );
        assert_eq!(
            StatusCallCounts::window(&rows, &[], i64::MAX, i64::MAX).total,
            pair(0, 1)
        );
        assert_eq!(
            StatusCallCounts::ranked(&rows, &[], 10, 12, &[]),
            StatusCallCounts::default()
        );
        assert_eq!(
            StatusCallCounts::ranked(&rows, &[2], 10, 12, &[]).users[&2],
            pair(0, 0)
        );
    }
    #[test]
    fn ranking_cache_uses_one_total_and_backfills_only_missing_contacts() {
        let rows = [
            row(1, 3, 1),
            row(1, 10, 0),
            row(2, 5, 1),
            row(3, 12, 0),
            row(4, 10, 2),
            row(9, 11, 1),
        ];
        let cache = [
            (
                1,
                CachedCalls {
                    counts: pair(2, 1),
                    total: pair(7, 8),
                },
            ),
            (
                3,
                CachedCalls {
                    counts: pair(i32::MAX, 0),
                    total: pair(8, 9),
                },
            ),
        ];
        let result = StatusCallCounts::ranked(&rows, &[1, 2, 3, 4], 0, 10, &cache);
        assert_eq!(result.total, pair(9, 9));
        assert_eq!(
            result.users,
            HashMap::from([(1, pair(3, 1)), (2, pair(0, 1))])
        );
    }
}
