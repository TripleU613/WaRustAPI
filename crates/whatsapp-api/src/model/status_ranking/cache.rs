//! Offline cached_engagement_data writer from Android 2.26.43.72.
//! Field numbers come from GCi, GCk, GCj and GCh.dynamicMethod.
//! See docs/protocol/status.md and the retained status-window-cache bundle.
use super::{Engagement, RefreshInput, Windows};
use crate::model::call_log::ranking::{
    CachedCalls, RankingCall, StatusCallCache, StatusCallCounts,
};
use prost::Message;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// GCj group features. HeT.A08 only sets non-null boxed integers.
#[derive(Clone, Copy, Message, Deserialize, Serialize)]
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

impl From<Daily> for Engagement {
    fn from(e: Daily) -> Self {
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

type GroupMatch = (Option<i32>, Option<i32>);

fn group_features((f, fp): GroupMatch, (r, rp): GroupMatch) -> GroupFeatures {
    // HeT.A06 and Hfj.A0A both count overlaps in each list.
    GroupFeatures {
        common_frequent_groups_number: f,
        common_recent_groups_number: r,
        frequents_most_common_group_position: fp,
        recents_most_common_group_position: rp,
        total_common_groups: Some(f.unwrap_or_default().wrapping_add(r.unwrap_or_default())),
    }
}

/// Resolved HeT.A02 preference lists in stored order, one set per group.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredParticipants {
    /// Frequent groups, with resolved numeric user keys.
    pub frequent: Vec<std::collections::HashSet<i64>>,
    /// Recent groups, with resolved numeric user keys.
    pub recent: Vec<std::collections::HashSet<i64>>,
}

// Hfj.A0E tests set membership per position. Invert the lists once so
// repeated requested users do not rescan all stored groups.
fn participant_index(groups: Vec<std::collections::HashSet<i64>>) -> HashMap<i64, GroupMatch> {
    let mut index = HashMap::new();
    for (position, group) in groups.into_iter().enumerate() {
        for user in group {
            let (count, _) = index
                .entry(user)
                .or_insert((None::<i32>, Some(position as i32)));
            *count = Some(count.unwrap_or_default().wrapping_add(1));
        }
    }
    index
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
                (user, group_features((f, fp), (r, rp)))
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
    call_log: Option<Vec<RankingCall>>,
}

impl TryFrom<Request> for CacheInput {
    type Error = &'static str;
    fn try_from(request: Request) -> Result<Self, Self::Error> {
        let Request {
            input,
            mut groups,
            common_groups,
            calls,
            call_log,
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
            call_log,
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
    /// Raw rows instead of historical pairs. An empty log is known empty.
    pub call_log: Option<Vec<RankingCall>>,
}

impl CacheInput {
    // HeT.A06 builds an HWh even for users with no qualifying calls.
    fn prepare_calls(&mut self) -> Result<Option<Vec<RankingCall>>, crate::Error> {
        let Some(rows) = self.call_log.take() else {
            return Ok(None);
        };
        if !self.calls.is_empty() {
            return Err(crate::Error::invalid(
                "status_window_cache",
                "choose either calls or call_log",
            ));
        }
        self.calls = StatusCallCache::default()
            .build(
                &rows,
                &self.input.users,
                self.input.thirty_days,
                self.input.today,
            )
            .cache_entries();
        Ok(Some(rows))
    }

    /// Project cache writes in request order. Current or unmatched keys yield None.
    pub fn writes(mut self) -> Result<Vec<Option<Vec<u8>>>, crate::Error> {
        self.prepare_calls()?;
        let today = self.input.today;
        Ok(self
            .project(|_, s| s.is_none_or(|s| s.cached_engagement_timestamp < today))?
            .into_iter()
            .map(|record| {
                record.map(|(windows, groups, calls)| cache_bytes(windows, groups, calls))
            })
            .collect())
    }

    fn project(
        self,
        needs_refresh: impl Fn(i64, Option<&super::Signals>) -> bool,
    ) -> Result<Vec<Option<Projection>>, crate::Error> {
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
        let results = self.input.preview_with(needs_refresh)?;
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
                Some((r.windows.unwrap_or_default(), group, call))
            })
            .collect())
    }
}

type Projection = (Windows, Option<GroupFeatures>, Option<CachedCalls>);

/// Local classification of the Hfj.A0A lookup.
#[derive(Debug, Copy, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Lookup {
    /// Fresh, decodable GCi.
    Hit,
    /// Signal or blob absent.
    Missing,
    /// Blob predates the local midnight.
    Stale,
    /// Fresh blob could not be decoded.
    Malformed,
}

/// Per-position ranking inputs after merging today's counters.
#[derive(Debug, Serialize)]
pub struct RankingInputs {
    /// Reason the reader used or rebuilt the historical record.
    pub lookup: Lookup,
    /// All three windows including today's activity.
    pub windows: Windows,
    /// Group field presence is preserved independently.
    pub groups: Option<GroupFeatures>,
    /// Historical per-user and account call counts.
    pub calls: Option<CachedCalls>,
    /// Account-wide post counts when supplied through the reader.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub my_posts: Option<super::PostCounts>,
    /// Effective 0Fy.A0D timestamp when a chat snapshot is supplied.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chat_timestamp: Option<i64>,
    /// Hfj.A0C result for a resolved contact.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_business: Option<bool>,
    /// Seven H5c counters when a signal row exists, independent of cache age.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signal_counts: Option<super::SignalCounts>,
    // IDr.invoke reads H6W.A08 and the account-resolved A09.
    #[serde(skip)]
    pub(super) story_times: Option<(i64, i64)>,
    /// Current call counts when a raw call log is supplied.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ranked_calls: Option<CachedCalls>,
}

impl From<Blob> for RankingInputs {
    fn from(blob: Blob) -> Self {
        use crate::model::call_log::ranking::CallCounts;
        Self {
            lookup: Lookup::Hit,
            my_posts: None,
            chat_timestamp: None,
            is_business: None,
            signal_counts: None,
            story_times: None,
            ranked_calls: None,
            windows: Windows {
                day: blob.day.into(),
                week: blob.week.into(),
                thirty_days: blob.thirty_days.into(),
            },
            groups: blob.groups,
            calls: blob.calls.map(|c| CachedCalls {
                counts: CallCounts {
                    audio: c.audio,
                    video: c.video,
                },
                total: CallCounts {
                    audio: c.total_audio,
                    video: c.total_video,
                },
            }),
        }
    }
}

impl CacheInput {
    /// Read supplied binary GCi values. A miss uses the same historical
    /// sources as the writer. Today is merged after historical selection.
    pub fn read(self, blobs: HashMap<i64, Vec<u8>>) -> Result<Vec<RankingInputs>, crate::Error> {
        self.read_with_participants(blobs, None)
    }

    /// Hfj.A0A 0418–061a fills absent group records after cache selection.
    /// Omit the lists to leave unavailable group inputs unknown.
    pub fn read_with_participants(
        mut self,
        blobs: HashMap<i64, Vec<u8>>,
        participants: Option<StoredParticipants>,
    ) -> Result<Vec<RankingInputs>, crate::Error> {
        let rows = self.prepare_calls()?;
        let start = self.input.thirty_days;
        let indexes = std::cell::LazyCell::new(move || {
            participants.map(|p| (participant_index(p.frequent), participant_index(p.recent)))
        });
        let midnight = self.input.today;
        let users = self.input.users.clone();
        let signals = self.input.resolved_signals();
        // Hfj.A0A 0300–0362 indexes GPR.A0P's equality query in cursor order.
        let today: HashMap<_, _> = self
            .input
            .rows
            .iter()
            .filter(|row| row.date_time == midnight)
            .map(|row| (row.user, row.counts))
            .collect();
        // Hfj.A0A 0094–0238 parses only fresh records. Cache each outcome
        // once even if the same requested key appears many times.
        let mut selected = HashMap::new();
        for &id in &users {
            selected.entry(id).or_insert_with(|| {
                let (Some(signal), Some(bytes)) = (signals.get(&id), blobs.get(&id)) else {
                    return Err(Lookup::Missing);
                };
                if signal.cached_engagement_timestamp < midnight {
                    return Err(Lookup::Stale);
                }
                Blob::decode(bytes.as_slice()).map_err(|_| Lookup::Malformed)
            });
        }
        let fallback = self.project(|id, _| selected[&id].is_err())?;
        let mut result: Vec<_> = users
            .iter()
            .copied()
            .zip(fallback)
            .map(|(id, rebuilt)| {
                let mut result = match selected[&id] {
                    Ok(blob) => RankingInputs::from(blob),
                    Err(lookup) => {
                        let (windows, groups, calls) = rebuilt.unwrap_or_default();
                        RankingInputs {
                            lookup,
                            my_posts: None,
                            chat_timestamp: None,
                            is_business: None,
                            signal_counts: None,
                            story_times: None,
                            ranked_calls: None,
                            windows,
                            groups,
                            calls,
                        }
                    }
                };
                // Hfj.A06 adds the same HMX to each HXZ with signed int arithmetic.
                if let Some(&counts) = today.get(&id) {
                    result.windows.day.add(counts);
                    result.windows.week.add(counts);
                    result.windows.thirty_days.add(counts);
                }
                if result.groups.is_none()
                    && let Some((frequent, recent)) = &*indexes
                {
                    result.groups = Some(group_features(
                        frequent.get(&id).copied().unwrap_or_default(),
                        recent.get(&id).copied().unwrap_or_default(),
                    ));
                }
                result.story_times = signals
                    .get(&id)
                    .map(|s| (s.first_status_timestamp, s.last_expired_status_timestamp));
                result.signal_counts = signals.get(&id).copied().map(Into::into);
                result
            })
            .collect();
        // Hfj.A0A 06fc calls Hfj.A01 after historical selection.
        if let Some(rows) = rows {
            let historical: Vec<_> = users
                .iter()
                .zip(&result)
                .filter_map(|(&user, item)| item.calls.map(|call| (user, call)))
                .collect();
            let ranked = StatusCallCounts::ranked(&rows, &users, start, midnight, &historical);
            for (user, item) in users.into_iter().zip(&mut result) {
                item.ranked_calls = Some(CachedCalls {
                    counts: ranked.users.get(&user).copied().unwrap_or_default(),
                    total: ranked.total,
                });
            }
        }
        Ok(result)
    }
}

/// Numeric chat snapshots and resolved contacts for Hfj.A0B and Hfj.A0C.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChatContext {
    /// Ordered pairs of local key and 0Fy.A0D inputs.
    pub chats: Vec<(i64, super::frequent::ChatTime)>,
    /// 0Fy.A0D property 0x27bc.
    pub use_fallback: bool,
    /// Resolved contact rows returned by 0bD.A0G.
    pub contacts: Vec<(i64, BusinessFields)>,
}

/// Minimal 11T inputs for 11m.A00. No field contents or identifiers.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BusinessFields {
    /// 11T.A0n is non-null, including when empty.
    pub has_a0n: bool,
    /// Signed 11T.A0E.
    pub a0e: i32,
}

impl CacheInput {
    /// Join Hfj.A0B chat times and Hfj.A0C business flags in requested order.
    pub fn read_with_context(
        self,
        blobs: HashMap<i64, Vec<u8>>,
        participants: Option<StoredParticipants>,
        context: ChatContext,
    ) -> Result<Vec<RankingInputs>, crate::Error> {
        let users = self.input.users.clone();
        let mut results = self.read_with_participants(blobs, participants)?;
        let chats: HashMap<_, _> = context.chats.into_iter().collect();
        let contacts: HashMap<_, _> = context.contacts.into_iter().collect();
        for (id, item) in users.into_iter().zip(&mut results) {
            // 0Fy.A0D 0014–001c returns zero for a missing chat.
            item.chat_timestamp = Some(
                chats
                    .get(&id)
                    .map_or(0, |time| time.effective(context.use_fallback)),
            );
            // Hfj.A0C only walks contact results. 11m.A00 rejects 0 and -1.
            item.is_business = contacts
                .get(&id)
                .map(|row| row.has_a0n && !matches!(row.a0e, 0 | -1));
        }
        Ok(results)
    }
}
