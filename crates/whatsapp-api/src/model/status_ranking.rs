//! Status engagement inputs from Android 2.26.43.72 GPR.A06 and HeT.A06.
pub mod cache;
pub mod frequent;
pub mod membership;
pub mod recent;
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
        // HeT.A05 01b6–0250 queries the whole table independently of the requested keys.
        let minimum = self.cached_minimum.unwrap_or_else(|| {
            self.signals
                .iter()
                .map(|(_, s)| s.last_expired_status_timestamp)
                .filter(|n| *n > 0)
                .min()
                .unwrap_or_default()
        });
        let by_user: HashMap<_, _> = self.signals.into_iter().collect();
        let mut plan = HashMap::new();
        for &id in &self.users {
            let signals = by_user.get(&id).copied().map(|mut s| {
                if s.last_expired_status_timestamp <= 0 {
                    s.last_expired_status_timestamp = minimum;
                }
                s
            });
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
