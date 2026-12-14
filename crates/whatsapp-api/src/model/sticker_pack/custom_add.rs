//! Local custom sticker editor callback and prepared pack merge, Android 2.26.43.72.
use super::{CustomPackPicker, ReactionSticker};
use std::collections::HashSet;

/// Alx.invoke case 10. An updated pack bypasses the background add operation.
pub enum CustomPackAdd<T> {
    /// Install the supplied pack and request a refresh.
    Replace(T),
    /// Snapshot of sticker keys for the media preparation worker.
    Prepare(Vec<usize>),
}

impl<T> std::fmt::Debug for CustomPackAdd<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Replace(_) => f.write_str("Replace([redacted])"),
            Self::Prepare(keys) => f
                .debug_struct("Prepare")
                .field("count", &keys.len())
                .finish_non_exhaustive(),
        }
    }
}

impl CustomPackPicker {
    /// Handle the sheet's A2b callback after dispatch. The Add button gate
    /// lives in toolbar(). A2b itself does not check the limit again.
    pub fn add_callback<T>(&self, updated: Option<T>) -> CustomPackAdd<T> {
        match updated {
            Some(pack) => CustomPackAdd::Replace(pack),
            None => CustomPackAdd::Prepare(self.selected().to_vec()),
        }
    }
}

/// Result of evaluating the pack and row writes inside ABH.A04.
/// A commit request still needs confirmation from the host transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackWrite {
    /// AEC.A08 returned false.
    PackRejected,
    /// A8a.A02 returned a nonpositive value for this merged list index.
    RowRejected(usize),
    /// Every row succeeded and the transaction can request commit.
    RequestCommit,
}

/// Prepared ABH.A04 state before the host database transaction.
#[derive(Debug)]
pub struct CustomPackMerge<'a> {
    rows: Vec<ReactionSticker<'a>>,
    original: usize,
}
impl<'a> CustomPackMerge<'a> {
    /// Accept the successful output of ABH.A00 in selection order. Existing
    /// entries keep their positions and duplicates. Missing A0F is a single
    /// nullable key distinct from the empty string.
    pub fn from_prepared(
        existing: &[ReactionSticker<'a>],
        prepared: &[ReactionSticker<'a>],
    ) -> Self {
        // 2LD.A1B keeps the first A0F. ABH.A04 0094..00e4 then checks
        // existing A0F values. Seeding membership implements both filters.
        let mut seen: HashSet<_> = existing.iter().map(|s| s.content_hash).collect();
        let mut rows = existing.to_vec();
        rows.extend(
            prepared
                .iter()
                .copied()
                .filter(|s| seen.insert(s.content_hash)),
        );
        Self {
            rows,
            original: existing.len(),
        }
    }
    /// ABK.A03 receives existing rows followed by the accepted additions.
    pub fn rows(&self) -> &[ReactionSticker<'a>] {
        &self.rows
    }
    /// Newly assigned AHF.A03 positions paired with prepared sticker records.
    pub fn additions(&self) -> impl ExactSizeIterator<Item = (usize, &ReactionSticker<'a>)> {
        self.rows.iter().enumerate().skip(self.original)
    }
    /// Evaluate writes inside a caller-managed transaction after the pack
    /// header write. Stop at the first failed insert, even on an existing row.
    #[must_use]
    pub fn write_rows(
        &self,
        pack_written: bool,
        mut insert: impl FnMut(&ReactionSticker<'a>) -> i64,
    ) -> PackWrite {
        if !pack_written {
            return PackWrite::PackRejected;
        }
        for (position, row) in self.rows.iter().enumerate() {
            if insert(row) <= 0 {
                return PackWrite::RowRejected(position);
            }
        }
        PackWrite::RequestCommit
    }
    /// ABH.A04 0260..02d8 filters 9zw records by A00 using only non-null
    /// A0I values of additions. Preserve order and repeated matches.
    pub fn follow_up_indices<'b>(&self, hashes: impl IntoIterator<Item = &'b str>) -> Vec<usize> {
        let accepted: HashSet<_> = self.additions().filter_map(|(_, r)| r.file_hash).collect();
        hashes
            .into_iter()
            .enumerate()
            .filter_map(|(i, h)| accepted.contains(h).then_some(i))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(
        index: usize,
        content_hash: Option<&'static str>,
        file_hash: Option<&'static str>,
    ) -> ReactionSticker<'static> {
        ReactionSticker {
            index,
            content_hash,
            file_hash,
            ..Default::default()
        }
    }
    #[test]
    fn callback_owns_the_ordered_selection_or_replaces_the_pack() {
        let mut p = CustomPackPicker::default();
        p.toggle(12345);
        p.toggle(2);
        let action = p.add_callback::<String>(None);
        p.toggle(12345);
        assert!(!format!("{action:?}").contains("12345"));
        assert!(matches!(action,CustomPackAdd::Prepare(v) if v==[12345,2]));
        let replaced = p.add_callback(Some("private"));
        assert!(!format!("{replaced:?}").contains("private"));
        assert!(matches!(replaced, CustomPackAdd::Replace("private")));
    }
    #[test]
    fn merge_preserves_existing_duplicates_and_first_new_content() {
        let old = row(9, Some("old"), Some("prior"));
        let prepared = [
            row(0, Some("old"), Some("skip")),
            row(1, None, Some("new")),
            row(2, None, Some("skip")),
            row(3, Some(""), None),
            row(4, Some("different"), Some("new")),
            row(5, Some("different"), Some("skip")),
        ];
        let m = CustomPackMerge::from_prepared(&[old, old], &prepared);
        assert_eq!(
            m.rows().iter().map(|r| r.index).collect::<Vec<_>>(),
            [9, 9, 1, 3, 4]
        );
        assert_eq!(
            m.additions().map(|(i, r)| (i, r.index)).collect::<Vec<_>>(),
            [(2, 1), (3, 3), (4, 4)]
        );
        assert_eq!(
            m.follow_up_indices(["skip", "new", "prior", "new", ""]),
            [1, 3]
        );
        assert!(!format!("{m:?}").contains("different"));
    }
    #[test]
    fn write_failure_does_not_change_the_planned_add_count() {
        let m = CustomPackMerge::from_prepared(
            &[row(0, None, None)],
            &[row(1, None, None), row(2, Some("b"), None)],
        );
        assert_eq!(
            m.write_rows(false, |_| unreachable!()),
            PackWrite::PackRejected
        );
        let mut seen = vec![];
        assert_eq!(
            m.write_rows(true, |r| {
                seen.push(r.index);
                0
            }),
            PackWrite::RowRejected(0)
        );
        assert_eq!(seen, [0]);
        assert_eq!(
            m.write_rows(true, |r| if r.index == 2 { -1 } else { 1 }),
            PackWrite::RowRejected(1)
        );
        assert_eq!(m.additions().len(), 1);
        assert_eq!(m.write_rows(true, |_| 1), PackWrite::RequestCommit);
    }
}
