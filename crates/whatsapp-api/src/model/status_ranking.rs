//! Status engagement inputs from Android 2.26.43.72 GPR.A06 and HeT.A06.
pub mod cache;
pub mod channels;
mod contact_cache;
pub mod features;
pub mod forest;
pub mod frequent;
pub mod lists;
pub mod membership;
pub mod order;
pub mod recent;
pub mod score_cache;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Resolved cursor values. Supply zero for absent daily counters.
#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Engagement {
    /// Impressions.
    pub impressions: i32,
    /// Clicks.
    pub clicks: i32,
    /// Views.
    pub views: i32,
    /// Likes.
    pub likes: i32,
    /// Reshares.
    pub reshares: i32,
    /// Text replies.
    pub text_replies: i32,
    /// Quick replies.
    pub quick_replies: i32,
    /// Dwell time ms.
    pub dwell_time_ms: i32,
    /// Incoming views.
    pub incoming_views: i32,
}

impl Engagement {
    fn add(&mut self, row: Self) {
        // HeT.A06 consumes signed int cursor values. Narrowing the sum is
        // equivalent to wrapping each addition for these i32 inputs.
        self.impressions = self.impressions.wrapping_add(row.impressions);
        self.clicks = self.clicks.wrapping_add(row.clicks);
        self.views = self.views.wrapping_add(row.views);
        self.likes = self.likes.wrapping_add(row.likes);
        self.reshares = self.reshares.wrapping_add(row.reshares);
        self.text_replies = self.text_replies.wrapping_add(row.text_replies);
        self.quick_replies = self.quick_replies.wrapping_add(row.quick_replies);
        self.dwell_time_ms = self.dwell_time_ms.wrapping_add(row.dwell_time_ms);
        self.incoming_views = self.incoming_views.wrapping_add(row.incoming_views);
    }
}

/// One status_ranking row after resolving the selected jid or lid_jid.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DailyRow {
    /// Caller-local identifier.
    pub user: i64,
    /// Local day start in milliseconds.
    pub date_time: i64,
    /// Counters for this day.
    pub counts: Engagement,
}

/// Three nested windows ending yesterday.
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct Windows {
    /// Yesterday.
    pub day: Engagement,
    /// Seven days.
    pub week: Engagement,
    /// Thirty days.
    pub thirty_days: Engagement,
}

/// Aggregate supplied rows by resolved key. Pass local midnights one,
/// seven and thirty calendar days ago. Missing groups remain absent.
pub fn engagement(
    rows: &[DailyRow],
    day: i64,
    week: i64,
    thirty_days: i64,
) -> Result<HashMap<i64, Windows>, crate::Error> {
    if !(thirty_days < week && week < day) {
        return Err(crate::Error::invalid(
            "status_engagement",
            "expected ordered calendar boundaries",
        ));
    }
    let mut groups = HashMap::new();
    for row in rows {
        // GPR.A06 binds BETWEEN inclusively. GPR.A08 adds >= for each SUM.
        if !(thirty_days..=day).contains(&row.date_time) {
            continue;
        }
        let w = groups.entry(row.user).or_insert_with(Windows::default);
        w.thirty_days.add(row.counts);
        if row.date_time >= week {
            w.week.add(row.counts);
        }
        if row.date_time == day {
            w.day.add(row.counts);
        }
    }
    Ok(groups)
}

/// Numeric status_info_ranking_signals columns from HeT.A05 (2.26.43.72).
/// Missing projected numbers default to zero. No cached blob is required.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Signals {
    /// Earliest status timestamp.
    pub first_status_timestamp: i64,
    /// Last expiry, resolved against the account minimum during refresh.
    pub last_expired_status_timestamp: i64,
    /// User mentions.
    pub user_mentioned_count: i32,
    /// Group mentions.
    pub group_mentioned_count: i32,
    /// Statuses with music.
    pub has_music_count: i32,
    /// Resharable statuses.
    pub resharable_status_count: i32,
    /// Close sharing statuses.
    pub close_sharing_status_count: i32,
    /// Facebook imports.
    pub cross_app_from_fb_count: i32,
    /// Instagram imports.
    pub cross_app_from_ig_count: i32,
    /// Local engagement cache timestamp.
    pub cached_engagement_timestamp: i64,
}

/// Recalculation decision at one requested position.
#[derive(Debug, Serialize)]
pub struct Refresh {
    /// Existing signal row after expiry fallback.
    pub signals: Option<Signals>,
    /// True when IBw.run includes this key in the refresh list.
    pub refresh: bool,
    /// Recomputed daily counters for stale groups with matching rows.
    pub windows: Option<Windows>,
}

/// Project the requested rows in order. Supply the full account signal table
/// for a cold minimum lookup, or the prior Hzj.A00 value (including zero).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RefreshInput {
    /// Current local midnight in milliseconds.
    pub today: i64,
    /// Yesterday's local midnight.
    pub day: i64,
    /// Local midnight seven days ago.
    pub week: i64,
    /// Local midnight thirty days ago.
    pub thirty_days: i64,
    /// Resolved local keys to inspect.
    pub users: Vec<i64>,
    /// Signal records in cursor order, keyed by resolved local ID.
    pub signals: Vec<(i64, Signals)>,
    /// Previously memoized minimum expiry if present.
    pub cached_minimum: Option<i64>,
    /// Daily engagement rows.
    pub rows: Vec<DailyRow>,
}

impl RefreshInput {
    /// Apply HeT.A05 and IBw.run without loading or rewriting private blobs.
    pub fn preview(self) -> Result<Vec<Refresh>, crate::Error> {
        let today = self.today;
        // IBw.run 071c–0736 checks the timestamp alone.
        self.preview_with(|_, s| s.is_none_or(|s| s.cached_engagement_timestamp < today))
    }

    fn resolved_signals(&self) -> HashMap<i64, Signals> {
        // HeT.A05 01b6–0250 queries the whole table independently of the requested keys.
        let minimum = self.cached_minimum.unwrap_or_else(|| {
            self.signals
                .iter()
                .map(|(_, s)| s.last_expired_status_timestamp)
                .filter(|n| *n > 0)
                .min()
                .unwrap_or_default()
        });

        self.signals
            .iter()
            .copied()
            .map(|(key, mut s)| {
                if s.last_expired_status_timestamp <= 0 {
                    s.last_expired_status_timestamp = minimum;
                }
                (key, s)
            })
            .collect()
    }

    fn preview_with(
        self,
        needs_refresh: impl Fn(i64, Option<&Signals>) -> bool,
    ) -> Result<Vec<Refresh>, crate::Error> {
        if self.today <= self.day || self.cached_minimum.is_some_and(|n| n < 0) {
            return Err(crate::Error::invalid(
                "status_refresh",
                "expected today after yesterday and a nonnegative cached minimum",
            ));
        }
        let by_user = self.resolved_signals();
        let mut plan = HashMap::new();
        for &id in &self.users {
            let signals = by_user.get(&id).copied();
            let refresh = needs_refresh(id, signals.as_ref());
            plan.insert(id, (signals, refresh));
        }
        let mut rows = self.rows;
        rows.retain(|r| plan.get(&r.user).is_some_and(|(_, refresh)| *refresh));
        let windows = engagement(&rows, self.day, self.week, self.thirty_days)?;
        Ok(self
            .users
            .into_iter()
            .map(|id| {
                let (signals, refresh) = plan[&id];
                Refresh {
                    signals,
                    refresh,
                    windows: windows.get(&id).copied(),
                }
            })
            .collect())
    }
}

/// Hfj.A0A 0624–06f2 copies H6W's seven counters into H5c (2.26.43.72).
#[derive(Debug, Clone, Copy, Serialize)]
pub struct SignalCounts {
    /// User mentions.
    pub user_mentioned_count: i32,
    /// Group mentions.
    pub group_mentioned_count: i32,
    /// Statuses with music.
    pub has_music_count: i32,
    /// Resharable statuses.
    pub resharable_status_count: i32,
    /// Close sharing statuses.
    pub close_sharing_status_count: i32,
    /// Facebook imports.
    pub cross_app_from_fb_count: i32,
    /// Instagram imports.
    pub cross_app_from_ig_count: i32,
}

impl From<Signals> for SignalCounts {
    fn from(s: Signals) -> Self {
        Self {
            user_mentioned_count: s.user_mentioned_count,
            group_mentioned_count: s.group_mentioned_count,
            has_music_count: s.has_music_count,
            resharable_status_count: s.resharable_status_count,
            close_sharing_status_count: s.close_sharing_status_count,
            cross_app_from_fb_count: s.cross_app_from_fb_count,
            cross_app_from_ig_count: s.cross_app_from_ig_count,
        }
    }
}

/// Nullable status_ranking_global columns read by 7PA.A0O.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PostRow {
    /// Local calendar time, in milliseconds.
    pub date_time: Option<i64>,
    /// Account posts recorded on this day.
    pub my_posts_count_per_day: Option<i64>,
}

/// Hfj.A0A 0972–09be queries these three calendar offsets.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct PostCounts {
    /// From yesterday's midnight onward.
    pub day: i64,
    /// From seven days ago onward.
    pub week: i64,
    /// From thirty days ago onward.
    pub thirty_days: i64,
}

/// Android 7yr stores both the start time and the sum.
#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PostEntry {
    /// GPR.A0O boundary for this offset.
    pub start: i64,
    /// Cached SQLite sum.
    pub count: i64,
}

/// One account's cached entries, indexed by calendar offset.
#[derive(Debug, Default, Clone, Copy, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct PostCache {
    /// One day.
    pub day: Option<PostEntry>,
    /// Seven days.
    pub week: Option<PostEntry>,
    /// Thirty days.
    pub thirty_days: Option<PostEntry>,
}

impl PostCache {
    /// Reuse a sum only while its matching calendar boundary is unchanged.
    pub fn counts(
        &mut self,
        rows: &[PostRow],
        day: i64,
        week: i64,
        thirty_days: i64,
    ) -> Result<PostCounts, crate::Error> {
        fn query(
            slot: &mut Option<PostEntry>,
            start: i64,
            rows: &[PostRow],
        ) -> Result<i64, crate::Error> {
            // 7PA.A0O 0022–004c compares the cached boundary, not row contents.
            if let Some(entry) = slot
                && entry.start == start
            {
                return Ok(entry.count);
            }
            // 0050–00ba uses an exclusive Long.MAX_VALUE upper bound and
            // COALESCE(SUM(...), 0). SQLite integer overflow fails the query.
            let count = rows
                .iter()
                .filter(|row| {
                    row.date_time
                        .is_some_and(|t| (start..i64::MAX).contains(&t))
                })
                .filter_map(|row| row.my_posts_count_per_day)
                .try_fold(0_i64, i64::checked_add)
                .ok_or_else(|| {
                    crate::Error::invalid("status_post_counts", "integer sum overflow")
                })?;
            *slot = Some(PostEntry { start, count });
            Ok(count)
        }
        Ok(PostCounts {
            day: query(&mut self.day, day, rows)?,
            week: query(&mut self.week, week, rows)?,
            thirty_days: query(&mut self.thirty_days, thirty_days, rows)?,
        })
    }
}

/// GoI.A00 (Android 2.26.43.72) uses floatValue on both operands.
/// Preserve signed zero and finite values above one.
fn rate(numerator: f32, denominator: f32) -> f32 {
    let value = numerator / denominator;
    if value.is_finite() && value >= 0.0 {
        value
    } else {
        0.0
    }
}

impl Windows {
    /// Project the HfB engagement ratios before Hdu.A00 filters feature keys.
    /// Call on the reader's merged windows. Absent post totals follow
    /// HfB.A08's null denominator branch.
    pub fn ranking_rates(
        &self,
        posts: Option<PostCounts>,
    ) -> std::collections::BTreeMap<String, f64> {
        let mut rates = std::collections::BTreeMap::new();
        // Hdu.A05 05ea–08ee pairs each HMX with the corresponding global
        // post count. Ggz.<clinit> supplies the output key spellings.
        for (suffix, counts, total) in [
            ("1d", self.day, posts.map(|p| p.day)),
            ("7d", self.week, posts.map(|p| p.week)),
            ("30d", self.thirty_days, posts.map(|p| p.thirty_days)),
        ] {
            let impressions = counts.impressions as f32;
            let views = counts.views as f32;
            let view_rate = rate(views, impressions);
            let reverse = rate(
                counts.incoming_views as f32,
                total.unwrap_or_default() as f32,
            );
            // HfB.A07 multiplies left to right before dividing by the sum.
            let reciprocal = rate(2.0 * view_rate * reverse, view_rate + reverse);
            for (key, number) in [
                ("ctr", rate(counts.clicks as f32, impressions)),
                ("view_rate", view_rate),
                ("like_rate", rate(counts.likes as f32, impressions)),
                (
                    "text_reply_rate",
                    rate(counts.text_replies as f32, impressions),
                ),
                (
                    "quick_reply_rate",
                    rate(counts.quick_replies as f32, impressions),
                ),
                ("reshare", rate(counts.reshares as f32, impressions)),
                // HfB.A00 divides by 1000 as a float before widening to double.
                (
                    "avg_dwell_time",
                    rate(counts.dwell_time_ms as f32, views) / 1000.0,
                ),
                ("reverse_view_rate", reverse),
                ("reciprocal_view_score", reciprocal),
            ] {
                rates.insert(format!("{key}_at_{suffix}"), f64::from(number));
            }
        }
        rates
    }
}
