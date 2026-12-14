//! DvR.A0i/A0k completion and the first DmR.A0D list operation, Android 2.26.43.72.
use super::frames::{ResultKind, Slot};
use serde::{Deserialize, Serialize};

/// Completion-time snapshot. Indices identify participants across the two snapshots.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Snapshot {
    /// DmR.A1d keys in current insertion order.
    pub order: Vec<usize>,
    /// Keys whose existing Eob.A09 is non-null.
    pub existing: std::collections::BTreeSet<usize>,
    /// Optional replacement ETD state at callback time, indexed by participant.
    pub current: Option<Vec<Slot>>,
    /// Worker cancelled before A0k.
    pub cancelled: bool,
    /// DmR.A0K participant index at refresh.
    pub focus: Option<usize>,
}

/// Bitmap presence and intermediate list state, without pixel data.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Update {
    /// Whether DvR.A0k rebuilt the tile map and called DmR.A0D.
    pub refresh: bool,
    /// Bitmap presence aligned with the input order.
    pub bitmaps: Vec<bool>,
    /// Index extracted from the working list by DmR.A00, if found.
    pub position: Option<usize>,
    /// Working list after extraction, absent without a refresh.
    pub rest: Option<Vec<usize>>,
}

impl Snapshot {
    pub(super) fn apply(&self, queued: &[usize], results: &[ResultKind], cache: &[Slot]) -> Update {
        // DvR.A0i 00a6 sets the batch result. Empty/removed entries preserve it.
        // A pending result means the batch has not reached A0k.
        let refresh = !self.cancelled
            && queued
                .iter()
                .all(|&i| !matches!(results.get(i), None | Some(ResultKind::Pending)))
            && queued
                .iter()
                .any(|&i| matches!(results.get(i), Some(ResultKind::Bitmap)));
        let current = self.current.as_deref().unwrap_or(cache);
        // A0k 0086..009a overwrites the copied bitmap even on a cache miss.
        let bitmaps = self
            .order
            .iter()
            .map(|i| {
                if refresh {
                    current.get(*i) == Some(&Slot::Bitmap)
                } else {
                    self.existing.contains(i)
                }
            })
            .collect();
        let mut position = None;
        let rest = refresh.then(|| {
            let mut list = self.order.clone();
            // DmR.A0D 00aa invokes A00 on a copy of the linked map values.
            if let Some(key) = self.focus
                && let Some(index) = list.iter().position(|&i| i == key)
            {
                position = Some(index);
                list.remove(index);
            }
            list
        });
        Update {
            refresh,
            bitmaps,
            position,
            rest,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn successful_batch_rechecks_current_tiles() {
        let mut t = Snapshot {
            order: vec![2, 0, 3],
            existing: [0].into(),
            current: Some(vec![Slot::Absent, Slot::Empty, Slot::Bitmap]),
            focus: Some(0),
            ..Snapshot::default()
        };
        let results = [ResultKind::Bitmap, ResultKind::Empty];
        let u = t.apply(&[0, 1], &results, &[Slot::Bitmap]);
        assert_eq!(u.bitmaps, [true, false, false]);
        assert_eq!(u.position, Some(1));
        assert_eq!(u.rest, Some(vec![2, 3]));
        t.cancelled = true;
        assert_eq!(
            t.apply(&[0, 1], &results, &[]).bitmaps,
            [false, true, false]
        );
    }
    #[test]
    fn incomplete_or_empty_batch_preserves_previous_tiles() {
        let t = Snapshot {
            order: vec![0],
            existing: [0].into(),
            ..Snapshot::default()
        };
        for results in [
            [ResultKind::Empty, ResultKind::Removed],
            [ResultKind::Bitmap, ResultKind::Pending],
        ] {
            let u = t.apply(&[0, 1], &results, &[]);
            assert!(!u.refresh);
            assert_eq!(u.bitmaps, [true]);
            assert_eq!(u.rest, None);
        }
    }
}
