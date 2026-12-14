//! Android 2.26.43.72 StickerPackFlow.A01 and A9U.A01 ready-row projection.
use super::{ProviderFlowEntry, ProviderFlowRow};
use std::collections::HashSet;

/// Borrowed inputs from one AHF record. Missing ABC gives two null labels and
/// no metadata flag. No path, identifier or digest is emitted in Debug.
#[derive(Clone, Copy, Default)]
pub struct PickerSticker<'a> {
    /// AHF.A0K, kept verbatim.
    pub a0k: Option<&'a str>,
    /// ABC.A01 and ABC.A03, in concatenation order.
    pub labels: [Option<&'a str>; 2],
    /// AHF.A0I, full file hash.
    pub file_hash: Option<&'a str>,
    /// ABC.A07.
    pub metadata_flag: Option<i32>,
    /// AHF.A04.
    pub record_flag: i32,
}

impl std::fmt::Debug for PickerSticker<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PickerSticker").finish_non_exhaustive()
    }
}

/// A9U.A02 facts for a ready row. Supply ABK.A02's resolved pack type.
#[derive(Clone, Copy)]
pub struct PickerVisibility<'a> {
    /// ABK.A0G, compared exactly to one.
    pub pack_flag: i32,
    /// Resolved type including any explicit override.
    pub pack_type: &'a str,
    /// Absent when there is no 0r3 instance, otherwise its BSy result.
    pub bsy: Option<bool>,
}

impl std::fmt::Debug for PickerVisibility<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PickerVisibility").finish_non_exhaustive()
    }
}

/// Positions in the original input, independent of the stored sticker bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickerContent {
    /// First occurrence of each key assigned to ABK.A0A before projection.
    pub retained: Vec<usize>,
    /// A9U.A01 positions for 9Tu. Provisional 9Tt has no ready list.
    pub visible: Option<Vec<usize>>,
}

impl PickerContent {
    /// Compute the initial pack content. Progress is read from the caller's
    /// original snapshot, where a zero value still means provisional.
    pub fn project(
        stickers: &[PickerSticker<'_>],
        visibility: PickerVisibility<'_>,
        progress: Option<i32>,
    ) -> Self {
        let mut seen = HashSet::with_capacity(stickers.len());
        let mut retained = Vec::new();
        for (i, s) in stickers.iter().enumerate() {
            // StickerPackFlow.A01 0126..015e uses Java append, including
            // literal nulls and unescaped separators. Tuple equality differs.
            let [a, b] = s.labels;
            let key = format!(
                "{}-{}-{}-{}",
                s.a0k.unwrap_or("null"),
                a.unwrap_or("null"),
                b.unwrap_or("null"),
                s.file_hash.unwrap_or("null")
            );
            if seen.insert(key) {
                retained.push(i);
            }
        }
        let visible = progress.is_none().then(|| {
            let filter = visibility.pack_flag != 1
                && visibility.pack_type != "user_created"
                && visibility.bsy == Some(false);
            retained
                .iter()
                .copied()
                .filter(|&i| {
                    let s = &stickers[i];
                    // AHF.A07 tests either field for exactly one.
                    !filter || (s.metadata_flag != Some(1) && s.record_flag != 1)
                })
                .collect()
        });
        Self { retained, visible }
    }
}

impl ProviderFlowEntry {
    /// Resolve the provisional/ready branch using the progress snapshot taken
    /// before loading the pack. Returned indices address the supplied slice.
    pub fn initial(
        row: ProviderFlowRow,
        progress: &std::collections::HashMap<String, i32>,
        stickers: &[PickerSticker<'_>],
        visibility: PickerVisibility<'_>,
    ) -> (Self, PickerContent) {
        let progress = progress.get(&row.id.encoded()).copied();
        (
            Self { row, progress },
            PickerContent::project(stickers, visibility, progress),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn policy() -> PickerVisibility<'static> {
        PickerVisibility {
            pack_flag: 0,
            pack_type: "third_party",
            bsy: Some(false),
        }
    }

    #[test]
    fn first_occurrence_precedes_filter_and_java_keys_are_literal() {
        let a = PickerSticker {
            record_flag: 1,
            ..Default::default()
        };
        let b = PickerSticker {
            a0k: Some("null"),
            ..Default::default()
        };
        let c = PickerSticker {
            a0k: Some("a-b"),
            labels: [Some("c"), None],
            metadata_flag: Some(1),
            ..Default::default()
        };
        let d = PickerSticker {
            a0k: Some("a"),
            labels: [Some("b-c"), None],
            ..Default::default()
        };
        let e = PickerSticker {
            file_hash: Some(""),
            metadata_flag: Some(2),
            record_flag: -1,
            ..Default::default()
        };
        let rows = [a, b, c, d, e];
        let result = PickerContent::project(&rows, policy(), None);
        assert_eq!(result.retained, [0, 2, 4]);
        assert_eq!(result.visible, Some(vec![4]));
        for p in [
            PickerVisibility {
                pack_flag: 1,
                ..policy()
            },
            PickerVisibility {
                pack_type: "user_created",
                ..policy()
            },
            PickerVisibility {
                bsy: None,
                ..policy()
            },
            PickerVisibility {
                bsy: Some(true),
                ..policy()
            },
        ] {
            assert_eq!(
                PickerContent::project(&rows, p, None).visible,
                Some(vec![0, 2, 4])
            );
        }
    }

    #[test]
    fn zero_progress_is_present_and_empty_ready_content_is_distinct() {
        let row = ProviderFlowRow {
            id: super::super::ProviderPackId::parse("host my pack").unwrap(),
            pack: Default::default(),
            a00: 2,
        };
        let progress = std::collections::HashMap::from([(row.id.encoded(), 0)]);
        let (entry, content) = ProviderFlowEntry::initial(
            row.clone(),
            &progress,
            &[PickerSticker::default(); 2],
            policy(),
        );
        assert_eq!(entry.progress, Some(0));
        assert_eq!(content.retained, [0]);
        assert_eq!(content.visible, None);
        let (ready, empty) = ProviderFlowEntry::initial(row, &Default::default(), &[], policy());
        assert_eq!(ready.progress, None);
        assert_eq!(empty.visible, Some(vec![]));
    }
}
