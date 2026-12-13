//! Android 2.26.43.72 DxN participant map and group predicates.
use super::CallHistoryRow;
use std::collections::HashMap;

/// Local group predicates. No participant identities are exposed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct CallGroupChecks {
    /// Number of keys after replacing duplicate normalized users.
    pub distinct_participants: usize,
    /// DxN.A0V, two users, a saved link or a group JID.
    pub group_call: bool,
    /// DxN.A0U uses the raw type even for video calls.
    pub group_without_jid_except_types_2_3: bool,
    /// DxN.A0T, raw type 3 with no group JID and at most two users.
    pub small_type_3_without_jid: bool,
}

impl CallHistoryRow {
    // DxN.<init> 006c..0098 puts by UserJid. Preserve the first index and
    // last value to reproduce iteration over the LinkedHashMap snapshot.
    fn participant_map(&self) -> HashMap<&str, (usize, i32)> {
        let mut map = HashMap::new();
        for (index, (id, result)) in self.participants.iter().enumerate() {
            map.entry(id.as_str()).or_insert((index, *result)).1 = *result;
        }
        map
    }

    /// Compare the participant map portion of Android 2.26.43.72 DxN.equals.
    /// Caller supplies two local rows from one account. Missing source IDs
    /// leave equality unknown unless another participant difference settles it.
    pub fn same_participant_map(&self, other: &Self) -> Option<bool> {
        // Wire candidates are not Android database snapshots.
        let left_ids = self.local.as_ref()?.participant_row_ids.as_ref();
        let right_ids = other.local.as_ref()?.participant_row_ids.as_ref();
        let left = self.participant_map();
        let right = other.participant_map();
        // DxN.equals 00ec..00fa uses Map.equals, ignoring insertion order.
        if left.len() != right.len() {
            return Some(false);
        }
        let mut known = true;
        for (user, (_, result)) in left {
            // DxM.equals 0024..005c checks user, Fbk.A05 and local result.
            if right.get(user).map(|v| v.1) != Some(result) {
                return Some(false);
            }
            match (
                left_ids.and_then(|ids| ids.get(user)),
                right_ids.and_then(|ids| ids.get(user)),
            ) {
                (Some(a), Some(b)) if a != b => return Some(false),
                (Some(_), Some(_)) => {}
                _ => known = false,
            }
        }
        known.then_some(true)
    }

    // DxN.A0V. Existing callers can supply a separate link hint.
    pub(super) fn group_context(&self, multiple: bool) -> bool {
        multiple
            || self.group.is_some()
            || self.local.as_ref().is_some_and(|l| l.call_link.is_some())
    }

    /// Project group checks and the A08 and A0A result counts together.
    /// Participant IDs must already be normalized.
    pub fn participant_summary(&self) -> (CallGroupChecks, usize, usize) {
        let map = self.participant_map();
        let distinct_participants = map.len();
        let group_call = self.group_context(distinct_participants >= 2);
        let no_group = self.group.is_none();
        let checks = CallGroupChecks {
            distinct_participants,
            group_call,
            // A0U calls A0d. A0T and A0e compare A08 directly to 3.
            group_without_jid_except_types_2_3: no_group
                && group_call
                && !matches!(self.call_type, 2 | 3),
            small_type_3_without_jid: no_group && self.call_type == 3 && distinct_participants <= 2,
        };
        let mut connected = 0;
        let mut extra = 0;
        for (_, result) in map.into_values() {
            // DxM.A01 is callResult. A08 accepts 5, A0A adds 0x64.
            match result {
                5 => connected += 1,
                100 => extra += 1,
                _ => {}
            }
        }
        (checks, connected, connected + extra)
    }

    /// DxN.A0B returns result 2 for an absent normalized participant.
    pub fn participant_result(&self, user: &str) -> i32 {
        self.participants
            .iter()
            .rev()
            .find(|(id, _)| id == user)
            .map_or(2, |(_, result)| *result)
    }

    /// DxN.A0g checks the supplied account predicate for outgoing calls
    /// and compares the key user directly for incoming calls.
    pub fn matches_call_user(&self, user: &str, is_account: impl FnOnce(&str) -> bool) -> bool {
        if self.key.from_me {
            is_account(user)
        } else {
            user == self.key.user
        }
    }

    /// DxN.A0C and A0h stop at the first user accepted by 09F.BVC.
    /// Supply the account-local identity predicate. The second value
    /// reports A0f membership in the set of results 5 and 100.
    pub fn selected_participant_result(
        &self,
        mut accepts: impl FnMut(&str) -> bool,
    ) -> (i32, bool) {
        if self.local.as_ref().and_then(|l| l.extra.as_ref()).is_none() {
            return (-1, false);
        }
        let map = self.participant_map();
        if !self.group_context(map.len() >= 2) {
            return (-1, false);
        }
        for (index, (id, _)) in self.participants.iter().enumerate() {
            let (first, result) = map[id.as_str()];
            if index == first && accepts(id) {
                return (result, matches!(result, 5 | 100));
            }
        }
        (-1, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::call_log::{CallExtraColumns, CallHistoryColumns, CallHistoryKey};
    fn fixture() -> CallHistoryRow {
        CallHistoryColumns::default().project(
            CallHistoryKey {
                call_id: "fixture".into(),
                user: "a".into(),
                from_me: false,
                transaction_id: 0,
            },
            None,
            &[],
            |_| None,
        )
    }
    #[test]
    fn group_checks_use_raw_types_distinct_users_and_links() {
        let mut row = fixture();
        row.video = true;
        row.call_type = 3;
        row.participants = vec![("a".into(), 2), ("a".into(), 5)];
        assert_eq!(row.display_call_type(), 0);
        let (one, connected, inclusive) = row.participant_summary();
        assert_eq!((one.distinct_participants, connected, inclusive), (1, 1, 1));
        assert!(!one.group_call && one.small_type_3_without_jid);
        row.local
            .as_mut()
            .unwrap()
            .apply_link_columns(Some(1), true, 0, |_| None);
        let linked = row.participant_summary().0;
        assert!(linked.group_call && !linked.group_without_jid_except_types_2_3);
        row.local.as_mut().unwrap().call_link = None;
        row.participants.push(("b".into(), 100));
        let two = row.participant_summary().0;
        assert!(two.group_call && two.small_type_3_without_jid);
        row.participants.push(("c".into(), 4));
        assert!(!row.participant_summary().0.small_type_3_without_jid);
        row.call_type = 2;
        assert!(
            !row.participant_summary()
                .0
                .group_without_jid_except_types_2_3
        );
        row.call_type = 0;
        assert!(
            row.participant_summary()
                .0
                .group_without_jid_except_types_2_3
        );
        row.participants.clear();
        row.group = Some("12345@g.us".into());
        let group = row.participant_summary().0;
        assert!(group.group_call && !group.group_without_jid_except_types_2_3);
    }

    #[test]
    fn joined_participant_selection_stops_at_first_matching_identity() {
        let mut row = fixture();
        assert!(row.matches_call_user("a", |_| panic!()));
        row.key.from_me = true;
        assert!(!row.matches_call_user("a", |_| false));
        assert!(row.matches_call_user("b", |id| id == "b"));
        row.participants = vec![("a".into(), 5), ("b".into(), 100), ("a".into(), 4)];
        assert_eq!(row.participant_result("missing"), 2);
        assert_eq!(row.participant_result("a"), 4);
        assert_eq!(row.selected_participant_result(|_| panic!()), (-1, false));
        row.local
            .as_mut()
            .unwrap()
            .apply_extra_columns(
                CallExtraColumns {
                    call_log_row_id: Some(0),
                    call_id: Some("fixture"),
                    ..Default::default()
                },
                |_| Ok(None),
            )
            .unwrap();
        assert_eq!(row.selected_participant_result(|_| true), (4, false));
        assert_eq!(row.selected_participant_result(|id| id == "b"), (100, true));
        let mut seen = Vec::new();
        assert_eq!(
            row.selected_participant_result(|id| {
                seen.push(id.to_owned());
                false
            }),
            (-1, false)
        );
        assert_eq!(seen, ["a", "b"]);
        row.participants.truncate(1);
        assert_eq!(row.selected_participant_result(|_| panic!()), (-1, false));
        row.group = Some("12345@g.us".into());
        assert_eq!(row.selected_participant_result(|_| true), (5, true));
    }
}
