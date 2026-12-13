//! Offline numeric status inputs, Android 2.26.43.72 Hdu.A05.
//! See docs/protocol/status.md for the Ggz constructor mapping.
use super::{cache::RankingInputs, rate};
use serde::Deserialize;
use serde_json::Number;
use std::collections::{BTreeMap, HashSet};

/// Hdu.A0S and the properties enabled at construction. No defaults
/// for a live device are assumed.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FeatureSelection {
    /// True when Hdu.A00 must omit personalized values.
    pub omit_personalised: bool,
    /// Numeric property IDs enabled for the supplied snapshot.
    pub enabled_properties: HashSet<i32>,
}

impl FeatureSelection {
    /// Evaluate the constructor mask and Hdu.A00/A01 insertion rules.
    /// Unknown keys have no Ggz entry and cannot be selected.
    pub fn allows(&self, key: &str) -> bool {
        let Some((property, personalised)) = definition(key) else {
            return false;
        };
        !(self.omit_personalised && personalised)
            && property.is_none_or(|id| self.enabled_properties.contains(&id))
    }

    /// Project supported Hdu.A05 numeric keys. This is a partial feature
    /// map before model evaluation, with no categorical or external values.
    pub fn numeric(&self, row: &RankingInputs) -> BTreeMap<String, Number> {
        let mut out = BTreeMap::new();
        let mut put = |key: &str, value: Number| {
            if self.allows(key) {
                out.insert(key.to_owned(), value);
            }
        };
        // Hdu.A05 001c and 00f0–0178, HYZ.A01 stores true/false as 1/0.
        put("platform", 2.into());
        let signal = row.signal_counts;
        put(
            "is_user_mentioned",
            i32::from(signal.is_some_and(|s| s.user_mentioned_count > 0)).into(),
        );
        put(
            "is_group_mentioned",
            i32::from(signal.is_some_and(|s| s.group_mentioned_count > 0)).into(),
        );
        put(
            "is_close_sharing_status",
            i32::from(signal.is_some_and(|s| s.close_sharing_status_count > 0)).into(),
        );
        if let Some(flag) = row.is_business {
            put("is_business_account", i32::from(flag).into());
        }
        // Hdu.A05 04fe–057c preserves boxed zero positions. The total
        // has a separate positive-only check.
        if let Some(g) = row.groups {
            for (key, value) in [
                ("common_frequent_groups_no", g.common_frequent_groups_number),
                (
                    "most_frequent_groups_pos",
                    g.frequents_most_common_group_position,
                ),
                ("common_recent_groups_no", g.common_recent_groups_number),
                (
                    "most_recent_groups_pos",
                    g.recents_most_common_group_position,
                ),
                (
                    "total_common_groups",
                    g.total_common_groups.filter(|n| *n > 0),
                ),
            ] {
                if let Some(v) = value {
                    put(key, v.into());
                }
            }
        }
        if !self.omit_personalised {
            for (key, value) in row.windows.ranking_rates(row.my_posts) {
                if let Some(n) = Number::from_f64(value) {
                    put(&key, n);
                }
            }
            // Hdu.A05 0734–078e and 082a–0854.
            for (suffix, w, p) in [
                ("1d", row.windows.day, row.my_posts.map(|x| x.day)),
                ("7d", row.windows.week, row.my_posts.map(|x| x.week)),
                (
                    "30d",
                    row.windows.thirty_days,
                    row.my_posts.map(|x| x.thirty_days),
                ),
            ] {
                put(&format!("impressions_at_{suffix}"), w.impressions.into());
                if let Some(count) = p {
                    put(&format!("posted_statuses_{suffix}"), count.into());
                }
            }
            // Hdu.A05 08f0–09c0 pairs per-user counts with account totals.
            if let Some(calls) = row.ranked_calls {
                for (kind, count, total) in [
                    ("audio", calls.counts.audio, calls.total.audio),
                    ("video", calls.counts.video, calls.total.video),
                ] {
                    put(&format!("{kind}_calls_30d"), total.into());
                    if let Some(n) = Number::from_f64(f64::from(rate(count as f32, total as f32))) {
                        put(&format!("{kind}_call_rate_30d"), n);
                    }
                }
            }
        }
        out
    }
}

// Android 2.26.43.72 Ggz.<clinit>, in ordinal order. Each constructor
// receives the nullable property ID, enum name, key, ordinal, personalized
// flag and categorical flag. The two gates below use arguments one and five.
fn definition(key: &str) -> Option<(Option<i32>, bool)> {
    match key {
        "platform" => Some((None, false)),                 // 0020
        "frequent_pos" => Some((None, true)),              // 004a
        "frequents_no" => Some((None, true)),              // 0070
        "recents_pos" => Some((None, true)),               // 008a
        "recents_no" => Some((None, true)),                // 00a6
        "is_pinned" => Some((None, true)),                 // 00c2
        "pinned_no" => Some((None, true)),                 // 00de
        "is_in_allow_list" => Some((None, true)),          // 00fa
        "status_allow_list_size" => Some((None, true)),    // 0120
        "latest_post_elapsed_time" => Some((None, false)), // 0140
        "oldest_post_elapsed_time" => Some((None, false)), // 015e
        "posts_no" => Some((None, true)),                  // 0180
        "common_frequent_groups_no" => Some((None, true)), // 019e
        "most_frequent_groups_pos" => Some((None, true)),  // 01bc
        "common_recent_groups_no" => Some((None, true)),   // 01da
        "most_recent_groups_pos" => Some((None, true)),    // 01f8
        "total_common_groups" => Some((None, true)),       // 0216
        "ctr_at_30d" => Some((None, true)),                // 0234
        "ctr_at_7d" => Some((None, true)),                 // 0252
        "ctr_at_1d" => Some((None, true)),                 // 0270
        "view_rate_at_30d" => Some((None, true)),          // 0296
        "view_rate_at_7d" => Some((None, true)),           // 02b4
        "view_rate_at_1d" => Some((None, true)),           // 02d2
        "like_rate_at_30d" => Some((None, true)),          // 02f0
        "like_rate_at_7d" => Some((None, true)),           // 030e
        "like_rate_at_1d" => Some((None, true)),           // 032c
        "text_reply_rate_at_30d" => Some((None, true)),    // 034a
        "text_reply_rate_at_7d" => Some((None, true)),     // 0368
        "text_reply_rate_at_1d" => Some((None, true)),     // 0386
        "quick_reply_rate_at_30d" => Some((None, true)),   // 03a4
        "quick_reply_rate_at_7d" => Some((None, true)),    // 03c2
        "quick_reply_rate_at_1d" => Some((None, true)),    // 03e0
        "impressions_at_30d" => Some((None, true)),        // 03fe
        "impressions_at_7d" => Some((None, true)),         // 041c
        "impressions_at_1d" => Some((None, true)),         // 0442
        "is_user_mentioned" => Some((None, false)),        // 0462
        "is_group_mentioned" => Some((None, false)),       // 0480
        "total_stories" => Some((None, false)),            // 049e
        "viewed_stories_rate" => Some((None, true)),       // 04c0
        "is_group" => Some((None, false)),                 // 04e0
        "groups_frequents_pos" => Some((None, true)),      // 0502
        "groups_frequents_number" => Some((None, true)),   // 0520
        "groups_frequent_pos_v2" => Some((None, true)),    // 053e
        "groups_frequents_no_v2" => Some((None, true)),    // 055c
        "groups_recents_position" => Some((None, true)),   // 057a
        "groups_recents_number" => Some((None, true)),     // 0598
        "groups_is_pinned" => Some((None, true)),          // 05b6
        "groups_pinned_number" => Some((None, true)),      // 05d4
        "is_new_poster" => Some((None, false)),            // 05f4
        "music_presence_bucket_" => Some((None, false)),   // 0612
        "is_reshareable" => Some((None, false)),           // 0630
        "reshare_at_30d" => Some((None, true)),            // 0652
        "reshare_at_7d" => Some((None, true)),             // 0674
        "reshare_at_1d" => Some((None, true)),             // 0690
        "audio_call_rate_30d" => Some((None, true)),       // 06ac
        "video_call_rate_30d" => Some((None, true)),       // 06c8
        "audio_calls_30d" => Some((None, true)),           // 06e4
        "video_calls_30d" => Some((None, true)),           // 0700
        "is_favorite" => Some((None, true)),               // 072a
        "is_close_sharing_status" => Some((None, false)),  // 074c
        "status_type" => Some((None, false)),              // 076a
        "wach_channel_num_guest_opens_28d" => Some((Some(25155), true)), // 079c
        "wach_channel_num_follow_1d" => Some((Some(25155), true)), // 07ba
        "wach_user_follow_num_1d" => Some((Some(25155), true)), // 07d8
        "wach_channel_num_guest_opens_7d" => Some((Some(25155), true)), // 07f2
        "wach_channel_num_follower_opens_7d" => Some((Some(25155), true)), // 0818
        "last_activity_elapsed_time" => Some((None, true)), // 083e
        "mutual_contact_rank" => Some((Some(27345), true)), // 086c
        "profile_pic_rank" => Some((Some(27346), false)),  // 089a
        "avg_dwell_time_at_1d" => Some((Some(28045), true)), // 08c8
        "avg_dwell_time_at_7d" => Some((Some(28045), true)), // 08ee
        "avg_dwell_time_at_30d" => Some((Some(28045), true)), // 0914
        "posted_statuses_1d" => Some((None, true)),        // 093a
        "posted_statuses_7d" => Some((None, true)),        // 0960
        "posted_statuses_30d" => Some((None, true)),       // 0986
        "reverse_view_rate_at_1d" => Some((None, true)),   // 09ac
        "reverse_view_rate_at_7d" => Some((None, true)),   // 09d2
        "reverse_view_rate_at_30d" => Some((None, true)),  // 09f8
        "reciprocal_view_score_at_1d" => Some((None, true)), // 0a1e
        "reciprocal_view_score_at_7d" => Some((None, true)), // 0a44
        "reciprocal_view_score_at_30d" => Some((None, true)), // 0a6a
        "is_status_notification_enabled" => Some((None, true)), // 0a90
        "is_business_account" => Some((None, false)),      // 0ab2
        "frequent_pos_v2" => Some((None, true)),           // 0ad8
        "frequents_no_v2" => Some((None, true)),           // 0afe
        "cross_post_source" => Some((Some(31125), false)), // 0b2c
        "cross_post_source_ig" => Some((Some(35348), false)), // 0b58
        "platform_v2" => Some((None, false)),              // 0b7e
        "status_type_v2" => Some((None, false)),           // 0ba4
        "music_presence_bucket" => Some((None, false)),    // 0bca
        "country_code_v2" => Some((None, false)),          // 0bf0
        "locale" => Some((Some(39845), false)),            // 0c20
        _ => None,
    }
}

/// Resolved snapshots for IDr.invoke's per-user status inputs. Membership
/// is checked with the supplied local numeric keys.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Activity {
    /// FavoriteManager.A0G must be true before the set can match.
    pub favorites_ready: bool,
    /// Resolved FavoriteManager.A0H entries.
    pub favorites: HashSet<i64>,
    /// Missing means unavailable. An empty set is a known non-match.
    pub subscriptions: Option<HashSet<i64>>,
    /// Wall clock for Hfj.A08, in milliseconds.
    pub now_ms: i64,
    /// 16V.A01 selects zero for invalid times and clips negative elapsed time.
    pub clamp_elapsed: bool,
}

impl std::fmt::Debug for Activity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Activity([redacted])")
    }
}

impl Activity {
    fn elapsed(&self, timestamp: i64) -> Option<i64> {
        // IDr.invoke 0352 passes false, so Hfj.A08 uses 2LC.A09's
        // wall clock. TimeUnit.MILLISECONDS.toSeconds truncates toward zero.
        if timestamp <= 0 {
            return self.clamp_elapsed.then_some(0);
        }
        let delta = self.now_ms.wrapping_sub(timestamp);
        Some(
            if self.clamp_elapsed {
                delta.max(0)
            } else {
                delta
            } / 1000,
        )
    }

    /// Extend the numeric map with eligible activity inputs for one key.
    pub fn numeric_for(
        &self,
        selection: &FeatureSelection,
        user: i64,
        row: &RankingInputs,
    ) -> BTreeMap<String, Number> {
        let mut map = selection.numeric(row);
        // IDr.invoke 02e6–031a, 034e–0360 and Hdu.A05 018e–01e4.
        for (key, value) in [
            (
                "is_favorite",
                Some(i64::from(
                    self.favorites_ready && self.favorites.contains(&user),
                )),
            ),
            (
                "is_status_notification_enabled",
                self.subscriptions
                    .as_ref()
                    .map(|set| i64::from(set.contains(&user))),
            ),
            (
                "last_activity_elapsed_time",
                row.chat_timestamp.and_then(|t| self.elapsed(t)),
            ),
        ] {
            if let Some(n) = value
                && selection.allows(key)
            {
                map.insert(key.to_owned(), n.into());
            }
        }
        map
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feature_selection_requires_both_gates_and_known_keys() {
        let mut selection = FeatureSelection {
            omit_personalised: true,
            enabled_properties: HashSet::from([28045, 39845]),
        };
        assert!(selection.allows("locale"));
        assert!(selection.allows("is_business_account"));
        assert!(!selection.allows("unknown"));
        assert!(!selection.allows("avg_dwell_time_at_30d"));
        assert!(!selection.allows("ctr_at_7d"));
        selection.omit_personalised = false;
        assert!(selection.allows("ctr_at_7d"));
        assert!(selection.allows("avg_dwell_time_at_30d"));
        selection.enabled_properties.clear();
        assert!(!selection.allows("locale"));
        assert!(!selection.allows("avg_dwell_time_at_30d"));
        assert!(selection.allows("ctr_at_7d"));
    }
}
