//! Status engagement inputs from Android 2.26.43.72 GPR.A06 and HeT.A06.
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
#[derive(Debug, Default, Serialize)]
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
