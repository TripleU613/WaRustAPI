//! Local status reaction selection from Android 2.26.43.72
//! StickerReactionRepository.A00/A01 and the discovery branch of A02.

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
}
