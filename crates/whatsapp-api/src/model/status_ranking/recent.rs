//! Recent ordinary group snapshot for Android 2.26.43.72 status ranking.
use super::frequent::ChatTime;
use serde::{Deserialize, Deserializer};

/// Android 0Fy.A0d cursor values from an existing 0i4 chat record.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChatState {
    /// 0i4.A0J.
    pub j: i64,
    /// 0i4.A0K.
    pub k: i64,
    /// 0i4.A0S.
    pub s: i64,
}

impl ChatState {
    fn matches(&self) -> bool {
        // 0Fy.A0d 0018–0056, including the uninitialized marker.
        !(self.s == 0 && self.j == i64::MIN) && self.j == self.k && self.j >= self.s
    }
}

/// One ordinary group with a locally resolved chat record.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecentGroup {
    /// Local numeric key used by the membership projection.
    pub group: i64,
    /// Raw-string ordering key or a synthetic equivalent for tied times.
    pub sort_key: String,
    /// Inputs to 0Fy.A0D.
    pub time: ChatTime,
    /// Inputs to the 0Fy.A0W existence check.
    pub state: ChatState,
    /// 0i4.A04, tested against one by 0Fy.A0g.
    pub group_state: i32,
    /// 0i4.A06, positive for the secondary list in 0Fy.A0e.
    pub secondary_value: i32,
    /// Nullable 0i4.A0r visibility decision.
    pub visibility: Option<bool>,
    /// Resolved 6pq.A09 result for the extra 0cV.A09 check.
    pub marked: bool,
}

impl std::fmt::Debug for RecentGroup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RecentGroup([redacted])")
    }
}

/// Resolved outcomes of the two 0No gates used in 0cV.A0I.
#[derive(Debug, Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    /// 0No.A06 is false.
    Disabled,
    /// 0No.A06 alone is true.
    Standard,
    /// Both 0No.A06 and 0No.A00 are true.
    Marked,
}

/// Inputs for rebuilding the main recent list from ordinary groups.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecentGroups {
    /// Present chat records in snapshot order, before filtering.
    pub rows: Vec<RecentGroup>,
    /// 0nQ.COMBINED is 1. Other values keep secondary records separate.
    pub unified_inbox_option: i32,
    /// 0Fy.A0D property 0x27bc.
    pub use_fallback: bool,
    /// 0Fy.A0W property 0x480b permits a present A16 on a matched state.
    pub allow_fallback_state: bool,
    /// Resolved visibility mode for the current account.
    pub visibility: Visibility,
}

impl RecentGroups {
    fn includes(&self, row: &RecentGroup) -> bool {
        // 0Go.A02 00ae–010e, 0Fy.A0W, A0g and A0e on ordinary groups.
        if row.state.matches() && !(self.allow_fallback_state && row.time.fallback.is_some()) {
            return false;
        }
        if row.group_state == 1 || (row.secondary_value > 0 && self.unified_inbox_option != 1) {
            return false;
        }
        // 0cV.A0I 0080–009e skips records when A09 returns true.
        match self.visibility {
            Visibility::Disabled => true,
            Visibility::Marked if row.marked => row.visibility == Some(true),
            _ => row.visibility != Some(false),
        }
    }

    /// Apply snapshot filters and 0nS.compareTo with ascending Jid.compareTo ties.
    pub fn ordered(self) -> Vec<i64> {
        let mut selected: Vec<_> = self
            .rows
            .iter()
            .filter(|row| self.includes(row))
            .map(|row| (row.time.effective(self.use_fallback), row))
            .collect();
        // Jid.compareTo calls String.compareTo on the raw UTF-16 strings.
        selected.sort_by(|(a, left), (b, right)| {
            b.cmp(a).then_with(|| {
                left.sort_key
                    .encode_utf16()
                    .cmp(right.sort_key.encode_utf16())
            })
        });
        selected.into_iter().map(|(_, row)| row.group).collect()
    }
}

pub(super) fn deserialize_groups<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<i64>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Source {
        Ordered(Vec<i64>),
        Snapshot(RecentGroups),
    }
    Ok(match Source::deserialize(d)? {
        Source::Ordered(keys) => keys,
        Source::Snapshot(snapshot) => snapshot.ordered(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matched_state_requires_both_gate_and_present_fallback() {
        let mut input = RecentGroups {
            rows: vec![RecentGroup {
                group: 7,
                sort_key: "secret".into(),
                time: ChatTime {
                    primary: 1,
                    comparison: 0,
                    fallback: None,
                },
                state: ChatState { j: 2, k: 2, s: 2 },
                group_state: 0,
                secondary_value: 0,
                visibility: None,
                marked: false,
            }],
            unified_inbox_option: 0,
            use_fallback: false,
            allow_fallback_state: false,
            visibility: Visibility::Standard,
        };
        assert!(!format!("{input:?}").contains("secret"));
        assert!(!input.includes(&input.rows[0]));
        input.allow_fallback_state = true;
        assert!(!input.includes(&input.rows[0]));
        input.rows[0].time.fallback = Some(0);
        assert!(input.includes(&input.rows[0]));
        input.allow_fallback_state = false;
        assert!(!input.includes(&input.rows[0]));
        input.rows[0].state.s = 3;
        assert!(input.includes(&input.rows[0]));
        input.rows[0].visibility = Some(false);
        assert!(!input.includes(&input.rows[0]));
    }
}
