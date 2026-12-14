//! Local status reaction selection from Android 2.26.43.72
//! StickerReactionRepository.A00/A01 and the local and discovery branches of A02.

/// Candidate identity from a local sticker record. Fields are compared only
/// against the corresponding field. Missing inputs stay absent.
#[derive(Clone, Copy, Default)]
pub struct ReactionSticker<'a> {
    /// Caller reference for finding the selected record. Never a match key.
    pub index: usize,
    /// Opaque AHF fields A0L, A0J, A0G and A0D, respectively.
    pub labels: [Option<&'a str>; 4],
    /// Local file reference (AHF.A0E). Never opened.
    pub file: Option<&'a str>,
    /// Full-file digest (AHF.A0I).
    pub file_hash: Option<&'a str>,
    /// Metadata-independent digest (AHF.A0F).
    pub content_hash: Option<&'a str>,
    /// Borrow the same nonempty metadata emoji array for shared identity.
    pub emojis: Option<&'a [String]>,
}

impl std::fmt::Debug for ReactionSticker<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReactionSticker([redacted])")
    }
}

impl ReactionSticker<'_> {
    // StickerReactionRepository.A02 027c..02aa and 035c..038a. 3q0.A1b
    // builds [A0L, A0J ?: ""]. Arrays.hashCode and String.hashCode use
    // 32-bit wrapping arithmetic. A null element contributes zero.
    fn source_hash(&self) -> u32 {
        self.labels[..2].iter().fold(1_u32, |hash, label| {
            let part = label
                .unwrap_or_default()
                .encode_utf16()
                .fold(0_u32, |h, unit| {
                    h.wrapping_mul(31).wrapping_add(u32::from(unit))
                });
            hash.wrapping_mul(31).wrapping_add(part)
        })
    }

    // A8N.A00 uses nonblank Java strings and exact equality, without trimming.
    // A8N.equals 007a calls Object.equals on arrays, not Arrays.equals.
    fn overlaps(&self, other: &Self) -> bool {
        let same = |a: Option<&str>, b: Option<&str>| {
            a.is_some_and(|s| {
                Some(s) == b
                    && !s.chars().all(|c| {
                        (c.is_whitespace() && c != '\u{85}') || matches!(c, '\u{1c}'..='\u{1f}')
                    })
            })
        };
        self.labels
            .iter()
            .zip(other.labels)
            .any(|(&a, b)| same(a, b))
            || same(self.file, other.file)
            || same(self.file_hash, other.file_hash)
            || same(self.content_hash, other.content_hash)
            || matches!((self.emojis,other.emojis),(Some(a),Some(b)) if !a.is_empty() && std::ptr::eq(a,b))
    }
}

/// Ordered status sticker choices. Source lists are supplied locally.
#[derive(Debug)]
pub struct ReactionGrid<'a> {
    capacity: usize,
    selected: Vec<ReactionSticker<'a>>,
}

impl<'a> ReactionGrid<'a> {
    /// Start an empty grid of the requested size.
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            selected: Vec::new(),
        }
    }

    /// Merge one already ordered source into the retained prefix.
    pub fn append(&mut self, source: &[ReactionSticker<'a>]) {
        // A01 -> 07Z.A15 appends incoming to existing. A00 checks only
        // retained items, so a discarded match cannot suppress a later item.
        for &item in source {
            if self.selected.len() == self.capacity {
                break;
            }
            if !self.selected.iter().any(|prior| item.overlaps(prior)) {
                self.selected.push(item);
            }
        }
    }

    /// Merge the two ordered local pack sources before discovery.
    /// For Android setting 0x52e7 enabled, skip this call. Supply None
    /// for the first source when 0x52e5 is disabled. Each pack may contain
    /// missing records. The source limit applies before grid matching.
    pub fn append_local_packs(
        &mut self,
        first: Option<&[&[Option<ReactionSticker<'a>>]]>,
        second: &[&[Option<ReactionSticker<'a>>]],
    ) {
        // A02 01ca..03bc. 07W.A0M concatenates packs, 07Z.A1D removes
        // nulls and 2LD.A1B keeps the first record per integer in each
        // source. 07Z.A1L takes the full target count before A01 merges.
        for packs in first.into_iter().chain(std::iter::once(second)) {
            if self.selected.len() == self.capacity {
                break;
            }
            let mut seen = std::collections::HashSet::new();
            for item in packs
                .iter()
                .flat_map(|pack| pack.iter().flatten())
                .filter(|item| seen.insert(item.source_hash()))
                .take(self.capacity)
            {
                self.append(std::slice::from_ref(item));
                if self.selected.len() == self.capacity {
                    return;
                }
            }
        }
    }

    /// Apply the discovery stage to prepared local pack lists. The preferred
    /// zero-based pack number is setting 0x51aa. Invalid values skip that pass.
    pub fn discover(&mut self, packs: &[&[ReactionSticker<'a>]], preferred: i32) {
        if self.selected.len() == self.capacity {
            return;
        }
        if let Some(pack) = usize::try_from(preferred).ok().and_then(|i| packs.get(i)) {
            self.append(pack);
        }
        // A02 04ec..056a. Each fallback starts with v10. A short trial
        // branches straight to 04f8, bypassing the assignment at 0568.
        if self.selected.len() < self.capacity {
            let base = self.selected.len();
            for pack in packs {
                self.append(pack);
                if self.selected.len() == self.capacity {
                    break;
                }
                self.selected.truncate(base);
            }
        }
    }

    /// Yield selected records followed by Android's empty grid cells.
    pub fn slots(&self) -> impl ExactSizeIterator<Item = Option<&ReactionSticker<'a>>> {
        // 05d6..05fa uses 8t2.A05 to append 9TJ placeholders.
        (0..self.capacity).map(|i| self.selected.get(i))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn item(index: usize, key: &str) -> ReactionSticker<'_> {
        ReactionSticker {
            index,
            file_hash: Some(key),
            ..Default::default()
        }
    }
    fn ids(g: &ReactionGrid<'_>) -> Vec<Option<usize>> {
        g.slots().map(|s| s.map(|i| i.index)).collect()
    }

    #[test]
    fn stable_nontransitive_matching_and_padding() {
        let a = item(1, "file");
        let b = ReactionSticker {
            content_hash: Some("other"),
            ..item(2, "file")
        };
        let c = ReactionSticker {
            content_hash: Some("other"),
            ..item(3, "third")
        };
        let mut g = ReactionGrid::new(3);
        g.append(&[a, b, c]);
        assert_eq!(ids(&g), [Some(1), Some(3), None]);
        assert_eq!(format!("{a:?}"), "ReactionSticker([redacted])");
    }
    #[test]
    fn blank_and_cross_field_values_do_not_collide() {
        let mut g = ReactionGrid::new(6);
        let mut a = item(1, " \u{a0}");
        a.file = Some("x");
        g.append(&[
            a,
            item(2, " \u{a0}"),
            item(3, "x"),
            item(4, " x"),
            item(5, "x"),
        ]);
        assert_eq!(ids(&g), [Some(1), Some(2), Some(3), Some(4), None, None]);
    }
    #[test]
    fn emoji_instances_are_compared_by_reference() {
        let a = vec!["emoji".to_owned()];
        let b = a.clone();
        let mut g = ReactionGrid::new(3);
        for (index, emojis) in [&a, &b, &a].into_iter().enumerate() {
            g.append(&[ReactionSticker {
                index,
                emojis: Some(emojis),
                ..Default::default()
            }]);
        }
        assert_eq!(ids(&g), [Some(0), Some(1), None]);
    }
    #[test]
    fn discovery_keeps_preferred_then_first_complete_fallback() {
        let packs: &[&[_]] = &[
            &[item(1, "a")],
            &[item(2, "b")],
            &[item(3, "c"), item(4, "d")],
        ];
        let mut g = ReactionGrid::new(4);
        g.append(&[item(0, "seed")]);
        g.discover(packs, 1);
        assert_eq!(ids(&g), [Some(0), Some(2), Some(3), Some(4)]);
        for invalid in [-1, 3] {
            let mut g = ReactionGrid::new(3);
            g.discover(packs, invalid);
            assert_eq!(ids(&g), [None, None, None]);
        }
        let mut g = ReactionGrid::new(0);
        g.discover(packs, 0);
        assert_eq!(g.slots().len(), 0);
    }

    fn local(index: usize, label: &'static str) -> Option<ReactionSticker<'static>> {
        Some(ReactionSticker {
            index,
            labels: [Some(label), None, None, None],
            ..Default::default()
        })
    }

    #[test]
    fn source_collisions_span_packs_and_reset_between_sources() {
        // Java strings Aa and BB collide. Only the second source can restore BB.
        let first: &[&[_]] = &[&[None, local(1, "Aa")], &[local(2, "BB"), local(3, "c")]];
        let second: &[&[_]] = &[&[local(4, "BB")]];
        let mut grid = ReactionGrid::new(3);
        grid.append_local_packs(Some(first), second);
        assert_eq!(ids(&grid), [Some(1), Some(3), Some(4)]);
        let mut grid = ReactionGrid::new(2);
        grid.append_local_packs(None, second);
        assert_eq!(ids(&grid), [Some(4), None]);
    }

    #[test]
    fn source_cap_precedes_merge_and_uses_full_grid_size() {
        let mut grid = ReactionGrid::new(3);
        grid.append(&[item(0, "seed")]);
        let mut conflict = local(1, "a").unwrap();
        conflict.file_hash = Some("seed");
        let mut another = local(2, "b").unwrap();
        another.file_hash = Some("seed");
        grid.append_local_packs(
            None,
            &[&[Some(conflict), Some(another), local(3, "c"), local(4, "d")]],
        );
        assert_eq!(ids(&grid), [Some(0), Some(3), None]);
        grid.discover(&[&[item(5, "fallback")]], 0);
        assert_eq!(ids(&grid), [Some(0), Some(3), Some(5)]);
    }

    #[test]
    fn blank_source_labels_collide_even_with_distinct_files() {
        let mut empty = item(2, "two");
        empty.labels[1] = Some("");
        let mut grid = ReactionGrid::new(2);
        grid.append_local_packs(None, &[&[Some(item(1, "one")), None, Some(empty)]]);
        assert_eq!(ids(&grid), [Some(1), None]);
    }

    #[test]
    fn source_hash_uses_java_utf16_and_wrapping() {
        let mut sticker = local(0, "🎉abcde").unwrap();
        sticker.labels[1] = Some("🙂pack");
        // OpenJDK Arrays.hashCode(new Object[]{"🎉abcde", "🙂pack"})
        assert_eq!(sticker.source_hash(), 430_289_417);
    }
}
