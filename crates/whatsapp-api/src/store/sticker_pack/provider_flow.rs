//! Android 2.26.43.72 APH selector zero and StickerPackFlow.A00.
use super::{ProviderFlowRow, ProviderPackId};
use std::collections::HashSet;

/// Provider portion of a published picker list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderFlowEntry {
    /// Header and sort key.
    pub row: ProviderFlowRow,
    /// Some for 9Tt only. The callback's signed value is stored verbatim.
    pub progress: Option<i32>,
}

/// Inputs to the provider picker. The host supplies the raw Android sort key.
#[derive(Debug)]
pub enum ProviderFlowEvent {
    /// CJ4 appends a provisional row at zero.
    Begin(ProviderFlowRow),
    /// CJ3 affects only an existing provisional row.
    Progress(ProviderPackId, i32),
    /// CJ1 replaces a provisional or existing row with a ready header.
    Installed(ProviderFlowRow),
    /// CJ2 and CJ5 filter by identity regardless of state.
    Remove(ProviderPackId),
    /// CJ7 replaces an existing row, inheriting its sort key when needed.
    Updated(ProviderFlowRow),
}

/// Current provider rows. Each event returns the newly published view, even
/// when an absent ID or a duplicate provisional row leaves it unchanged.
#[derive(Default, Debug)]
pub struct ProviderFlow {
    entries: Vec<ProviderFlowEntry>,
}

impl ProviderFlow {
    /// Publish an initial list using the same rules as callback updates.
    pub fn new(entries: Vec<ProviderFlowEntry>) -> Self {
        let mut flow = Self { entries };
        flow.publish();
        flow
    }

    /// Most recently published rows.
    pub fn entries(&self) -> &[ProviderFlowEntry] {
        &self.entries
    }

    /// Reduce one APH event before publishing the next snapshot.
    pub fn apply(&mut self, event: ProviderFlowEvent) -> &[ProviderFlowEntry] {
        use ProviderFlowEvent::*;
        match event {
            Begin(row) => self.entries.push(ProviderFlowEntry {
                row,
                progress: Some(0),
            }),
            Progress(id, value) => {
                if let Some(entry) = self
                    .entries
                    .iter_mut()
                    .find(|e| e.row.id == id && e.progress.is_some())
                {
                    entry.progress = Some(value);
                }
            }
            Installed(row) => {
                self.entries.retain(|e| e.row.id != row.id);
                self.entries.push(ProviderFlowEntry {
                    row,
                    progress: None,
                });
            }
            Remove(id) => self.entries.retain(|e| e.row.id != id),
            Updated(row) => {
                if let Some(entry) = self.entries.iter_mut().find(|e| e.row.id == row.id) {
                    ProviderFlowRow::apply_update(
                        std::slice::from_mut(&mut entry.row),
                        &row.id,
                        &row.pack,
                        row.a00,
                    );
                    entry.progress = None;
                }
            }
        }
        self.publish();
        self.entries()
    }

    fn publish(&mut self) {
        // 2LD.A1B keeps the first occurrence BEFORE Fez.compare variant 32.
        let mut seen = HashSet::with_capacity(self.entries.len());
        self.entries.retain(|e| seen.insert(e.row.id.encoded()));
        // Alq.invoke(49), AlA.invoke(0). Java String.compareTo orders UTF-16
        // units, which differs from Rust str ordering for supplementary text.
        self.entries.sort_by_cached_key(|e| {
            (
                e.row.a00,
                e.row.id.encoded().encode_utf16().collect::<Vec<_>>(),
            )
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{ProviderFlowEvent::*, *};
    fn row(name: &str, rank: i32) -> ProviderFlowRow {
        ProviderFlowRow {
            id: ProviderPackId {
                authority: "host".into(),
                identifier: name.into(),
            },
            pack: Default::default(),
            a00: rank,
        }
    }
    fn entry(name: &str, rank: i32) -> ProviderFlowEntry {
        ProviderFlowEntry {
            row: row(name, rank),
            progress: None,
        }
    }
    #[test]
    fn distinct_before_sort_with_signed_keys_and_java_ties() {
        let rows = vec![
            entry("z", i32::MAX),
            entry("\u{e000}", 0),
            entry("z", i32::MIN),
            entry("😀", 0),
            entry("a", i32::MIN),
        ];
        let flow = ProviderFlow::new(rows);
        assert_eq!(
            flow.entries(),
            [
                entry("a", i32::MIN),
                entry("😀", 0),
                entry("\u{e000}", 0),
                entry("z", i32::MAX)
            ]
        );
    }
    #[test]
    fn provisional_progress_and_ready_replacement() {
        let mut flow = ProviderFlow::default();
        let id = row("x", 0).id;
        assert!(flow.apply(Updated(row("x", 7))).is_empty());
        assert_eq!(flow.apply(Begin(row("x", 3)))[0].progress, Some(0));
        assert_eq!(flow.apply(Progress(id.clone(), -1))[0].progress, Some(-1));
        assert_eq!(flow.apply(Begin(row("x", 1)))[0].progress, Some(-1));
        assert_eq!(flow.apply(Updated(row("x", 0))), [entry("x", 3)]);
        assert_eq!(flow.apply(Progress(id.clone(), 89)), [entry("x", 3)]);
        flow.apply(Installed(row("y", 2)));
        assert_eq!(
            flow.apply(Updated(row("x", 1))),
            [entry("x", 1), entry("y", 2)]
        );
        assert_eq!(
            flow.apply(Installed(row("x", 0))),
            [entry("x", 0), entry("y", 2)]
        );
        assert_eq!(flow.apply(Remove(id)), [entry("y", 2)]);
        assert!(flow.apply(Remove(row("y", 0).id)).is_empty());
    }
}
