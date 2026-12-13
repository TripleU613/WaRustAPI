//! Numeric projection of Android 2.26.43.72 0j7.A0L participant lookups.
use super::cache::{CommonGroups, GroupFeatures};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

/// Account-local keys and the resolved rows used by the participant query.
/// These keys are numeric stand-ins for identities. No chat content is needed.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParticipantRows {
    /// (requested local user, ordinary user_jid_row_id).
    pub users: Vec<(i64, i64)>,
    /// (group_jid_row_id, resolved group key). Null means unresolved.
    pub groups: Vec<(i64, Option<i64>)>,
    /// (user_jid_row_id, group_jid_row_id) from group_participant_user.
    pub participants: Vec<(i64, i64)>,
    /// (local account phone key, MeJid row) when available.
    pub self_phone: Option<(i64, i64)>,
    /// (local account LID key, LidMeJid row) when available.
    pub self_lid: Option<(i64, i64)>,
}

impl std::fmt::Debug for ParticipantRows {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ParticipantRows([redacted])")
    }
}

impl ParticipantRows {
    /// Compute group features once per lookup row, including empty matches.
    /// Aliases reuse the result without duplicating their membership sets.
    pub fn features(self, frequent: Vec<i64>, recent: Vec<i64>) -> HashMap<i64, GroupFeatures> {
        let mut users: HashMap<_, _> = self.users.into_iter().collect();
        // 0j7.A0D 0022–007a tests the phone before the LID.
        for (key, row) in self.self_lid.into_iter().chain(self.self_phone) {
            if let Some(original) = users.get_mut(&key) {
                *original = row;
            }
        }
        let groups: HashMap<_, _> = self.groups.into_iter().collect();
        let mut rows: HashMap<i64, HashSet<i64>> =
            users.values().map(|&id| (id, HashSet::new())).collect();
        // 0j7.A0L 001a–007e selects by user and deduplicates raw row IDs.
        for (user, group) in self.participants {
            if let Some(ids) = rows.get_mut(&user) {
                ids.insert(group);
            }
        }
        // 0Wv.A0E and 0j7.A0L 0080–00c4 discard missing values.
        // CommonGroups::project makes a second set of resolved keys.
        let memberships = rows
            .into_iter()
            .map(|(user, ids)| {
                let keys = ids
                    .into_iter()
                    .filter_map(|id| groups.get(&id).copied().flatten())
                    .collect();
                (user, keys)
            })
            .collect();
        let by_row = CommonGroups {
            frequent,
            recent,
            memberships,
        }
        .project();
        users
            .into_iter()
            .map(|(key, row)| (key, by_row[&row]))
            .collect()
    }
}
