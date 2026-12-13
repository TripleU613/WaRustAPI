//! Offline cached_engagement_data writer from Android 2.26.43.72.
//! Field numbers come from GCi, GCk, GCj and GCh.dynamicMethod.
//! See docs/protocol/status.md and the retained status-window-cache bundle.
use super::{Engagement, RefreshInput, Windows};
use crate::model::call_log::ranking::CachedCalls;
use prost::Message;
use serde::Deserialize;
use std::collections::HashMap;

/// GCj group features. HeT.A08 only sets non-null boxed integers.
#[derive(Clone, Copy, Message, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroupFeatures {
    /// Common frequent groups.
    #[prost(int32, optional, tag = "1")]
    pub common_frequent_groups_number: Option<i32>,
    /// Common recent groups.
    #[prost(int32, optional, tag = "2")]
    pub common_recent_groups_number: Option<i32>,
    /// Position among frequent groups.
    #[prost(int32, optional, tag = "3")]
    pub frequents_most_common_group_position: Option<i32>,
    /// Position among recent groups.
    #[prost(int32, optional, tag = "4")]
    pub recents_most_common_group_position: Option<i32>,
    /// Total shared groups.
    #[prost(int32, optional, tag = "5")]
    pub total_common_groups: Option<i32>,
}

// Hd1.A00 and HeT.A08 always set the nine GCk and four GCh scalars,
// including zero. Required here models writer presence only.
#[derive(Clone, Copy, Message)]
struct Daily {
    #[prost(int32, required, tag = "1")]
    impressions: i32,
    #[prost(int32, required, tag = "2")]
    clicks: i32,
    #[prost(int32, required, tag = "3")]
    views: i32,
    #[prost(int32, required, tag = "4")]
    likes: i32,
    #[prost(int32, required, tag = "5")]
    text_replies: i32,
    #[prost(int32, required, tag = "6")]
    quick_replies: i32,
    #[prost(int32, required, tag = "7")]
    reshares: i32,
    #[prost(int32, required, tag = "8")]
    dwell_time_ms: i32,
    #[prost(int32, required, tag = "9")]
    incoming_views: i32,
}
impl From<Engagement> for Daily {
    fn from(e: Engagement) -> Self {
        Self {
            impressions: e.impressions,
            clicks: e.clicks,
            views: e.views,
            likes: e.likes,
            text_replies: e.text_replies,
            quick_replies: e.quick_replies,
            reshares: e.reshares,
            dwell_time_ms: e.dwell_time_ms,
            incoming_views: e.incoming_views,
        }
    }
}

#[derive(Clone, Copy, Message)]
struct Calls {
    #[prost(int32, required, tag = "1")]
    audio: i32,
    #[prost(int32, required, tag = "2")]
    video: i32,
    #[prost(int32, required, tag = "3")]
    total_audio: i32,
    #[prost(int32, required, tag = "4")]
    total_video: i32,
}

// GCi.dynamicMethod field sequence and HeT.A08 0040–02be.
#[derive(Clone, Copy, Message)]
struct Blob {
    #[prost(message, required, tag = "1")]
    day: Daily,
    #[prost(message, required, tag = "2")]
    week: Daily,
    #[prost(message, required, tag = "3")]
    thirty_days: Daily,
    #[prost(message, optional, tag = "4")]
    groups: Option<GroupFeatures>,
    #[prost(message, optional, tag = "5")]
    calls: Option<Calls>,
}

/// Encode one HeT.A08 cache value with optional group and call data.
pub fn cache_bytes(
    windows: Windows,
    groups: Option<GroupFeatures>,
    calls: Option<CachedCalls>,
) -> Vec<u8> {
    Blob {
        day: windows.day.into(),
        week: windows.week.into(),
        thirty_days: windows.thirty_days.into(),
        groups,
        calls: calls.map(|c| Calls {
            audio: c.counts.audio,
            video: c.counts.video,
            total_audio: c.total.audio,
            total_video: c.total.video,
        }),
    }
    .encode_to_vec()
}

/// Caller-resolved ordered GroupJid lists and user membership sets.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommonGroups<M = Vec<(i64, Vec<i64>)>> {
    /// Frequent groups in Android order, after filtering non-groups.
    #[serde(deserialize_with = "super::frequent::deserialize_groups")]
    pub frequent: Vec<i64>,
    /// Recent groups in Android order, after filtering non-groups.
    #[serde(deserialize_with = "super::recent::deserialize_groups")]
    pub recent: Vec<i64>,
    /// Per-user memberships. Include an empty set for a known user with no groups.
    pub memberships: M,
}

// HeT.A04 scans in list order. Index multiplicity and first position once
// so each user's set can be evaluated without scanning the whole list.
fn positions(list: Vec<i64>) -> HashMap<i64, (i32, i32)> {
    let mut index = HashMap::new();
    for (i, key) in list.into_iter().enumerate() {
        let entry = index.entry(key).or_insert((0_i32, i as i32));
        entry.0 = entry.0.wrapping_add(1);
    }
    index
}

fn matches(
    index: &HashMap<i64, (i32, i32)>,
    members: &std::collections::HashSet<i64>,
) -> (Option<i32>, Option<i32>) {
    let mut count = 0_i32;
    let mut first = None;
    for &(n, i) in members.iter().filter_map(|key| index.get(key)) {
        count = count.wrapping_add(n);
        first = Some(first.map_or(i, |p: i32| p.min(i)));
    }
    (first.map(|_| count), first)
}

impl CommonGroups {
    pub(super) fn project(self) -> HashMap<i64, GroupFeatures> {
        let frequent = positions(self.frequent);
        let recent = positions(self.recent);
        self.memberships
            .into_iter()
            .map(|(user, keys)| {
                let members = keys.into_iter().collect();
                let (f, fp) = matches(&frequent, &members);
                let (r, rp) = matches(&recent, &members);
                // HeT.A06 0486–04be adds both counts, even for overlapping lists.
                (
                    user,
                    GroupFeatures {
                        common_frequent_groups_number: f,
                        common_recent_groups_number: r,
                        frequents_most_common_group_position: fp,
                        recents_most_common_group_position: rp,
                        total_common_groups: Some(
                            f.unwrap_or_default().wrapping_add(r.unwrap_or_default()),
                        ),
                    },
                )
            })
            .collect()
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Memberships {
    Lists(Vec<(i64, Vec<i64>)>),
    Rows(super::membership::ParticipantRows),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    input: RefreshInput,
    #[serde(default)]
    groups: Vec<(i64, GroupFeatures)>,
    common_groups: Option<CommonGroups<Memberships>>,
    #[serde(default)]
    calls: Vec<(i64, CachedCalls)>,
}

impl TryFrom<Request> for CacheInput {
    type Error = &'static str;
    fn try_from(request: Request) -> Result<Self, Self::Error> {
        let Request {
            input,
            mut groups,
            common_groups,
            calls,
        } = request;
        let mut raw = None;
        if let Some(CommonGroups {
            frequent,
            recent,
            memberships,
        }) = common_groups
        {
            if !groups.is_empty() {
                return Err("choose either groups or common_groups");
            }
            match memberships {
                Memberships::Lists(memberships) => {
                    raw = Some(CommonGroups {
                        frequent,
                        recent,
                        memberships,
                    })
                }
                Memberships::Rows(rows) => groups.extend(rows.features(frequent, recent)),
            }
        }
        Ok(Self {
            input,
            groups,
            common_groups: raw,
            calls,
        })
    }
}

/// Resolved numeric sources for a single local refresh.
#[derive(Debug, Deserialize)]
#[serde(try_from = "Request")]
pub struct CacheInput {
    /// Daily rows, signal table and local boundaries.
    pub input: RefreshInput,
    /// Previously computed group features per resolved user.
    #[serde(default)]
    pub groups: Vec<(i64, GroupFeatures)>,
    /// Ordered sources in place of precomputed groups.
    pub common_groups: Option<CommonGroups>,
    /// Per-user and account call counts for the same cutoff.
    #[serde(default)]
    pub calls: Vec<(i64, CachedCalls)>,
}

impl CacheInput {
    /// Project cache writes in request order. Current or unmatched keys yield None.
    pub fn writes(self) -> Result<Vec<Option<Vec<u8>>>, crate::Error> {
        let groups = match self.common_groups {
            Some(raw) if self.groups.is_empty() => raw.project(),
            Some(_) => {
                return Err(crate::Error::invalid(
                    "status_window_cache",
                    "choose either groups or common_groups",
                ));
            }
            None => self.groups.into_iter().collect(),
        };
        let calls: HashMap<_, _> = self.calls.into_iter().collect();
        let users = self.input.users.clone();
        let results = self.input.preview()?;
        Ok(users
            .into_iter()
            .zip(results)
            .map(|(id, r)| {
                let group = groups.get(&id).copied();
                let call = calls.get(&id).copied();
                // HeT.A06 060a–06ac unions all three maps. Hd1's synthetic
                // constructor supplies zero windows for group-only or call-only keys.
                if !r.refresh || (r.windows.is_none() && group.is_none() && call.is_none()) {
                    return None;
                }
                Some(cache_bytes(r.windows.unwrap_or_default(), group, call))
            })
            .collect())
    }
}
