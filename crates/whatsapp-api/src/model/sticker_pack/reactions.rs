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

/// One row from the recent sticker list, in repository order.
#[derive(Clone, Copy)]
pub struct RecentReaction<'a> {
    /// Resolved record, including any file path recovered locally.
    pub sticker: ReactionSticker<'a>,
    /// Recent table hash used only if AHF.A0I is absent.
    pub stored_hash: Option<&'a str>,
    /// AHF.A07 after the metadata read, independent of emoji count.
    pub has_metadata: bool,
}

impl std::fmt::Debug for RecentReaction<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RecentReaction([redacted])")
    }
}

/// One starred row before the SQL limit. Supply the resolved absolute path
/// in sticker.file only when the first existence check succeeded.
#[derive(Clone, Copy)]
pub struct StarredReaction<'a> {
    /// Local starred record. file_hash represents plaintext_hash.
    pub sticker: ReactionSticker<'a>,
    /// Stored timestamp. Equal timestamps retain the supplied row order.
    pub timestamp: i64,
    /// Result of the second file existence check after metadata loading.
    pub still_present: bool,
}

impl std::fmt::Debug for StarredReaction<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StarredReaction([redacted])")
    }
}

/// One installed row in database order, with already resolved local content.
/// Include only enabled sources. Third-party packs are processed first.
#[derive(Clone, Copy)]
pub enum InstalledReactionPack<'rows, 'a> {
    /// Provider pair from 0gb.A0E. An unavailable pack still gets a rank.
    ThirdParty {
        /// First element of the Android pair, encoded for the order table.
        first: &'a str,
        /// Second element of the pair, appended unchanged.
        second: &'a str,
        /// None for an unsuccessful provider lookup.
        stickers: Option<&'rows [Option<ReactionSticker<'a>>]>,
    },
    /// Installed pack from 0gb.A0G before weak-cache population.
    FirstParty {
        /// Installed identifier used directly in the order table.
        id: &'a str,
        /// AEC.A05 installed_is_avatar_pack via 9vQ.A0V and ABK.A0T.
        avatar: bool,
        /// Locally resolved contents of the installed row.
        stickers: &'rows [Option<ReactionSticker<'a>>],
    },
}

impl std::fmt::Debug for InstalledReactionPack<'_, '_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("InstalledReactionPack([redacted])")
    }
}

// A3b.A01, 08u.<clinit> and 3q7.A0O. Java URLEncoder uses UTF-8,
// leaves '*' literal, escapes '~' and turns a space into '+'.
fn provider_key(first: &str, second: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut key = String::new();
    for b in first.bytes() {
        match b {
            b' ' => key.push('+'),
            b'*' | b'-' | b'.' | b'_' | b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' => {
                key.push(char::from(b))
            }
            _ => {
                key.push('%');
                key.push(char::from(HEX[usize::from(b >> 4)]));
                key.push(char::from(HEX[usize::from(b & 15)]));
            }
        }
    }
    key.push(' ');
    key.push_str(second);
    key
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

    /// Start with recent and starred choices before adding installed packs.
    /// Returns the source indices (ReactionSticker.index) of stale starred
    /// entries in cleanup order. Does not read files or delete rows.
    pub fn from_history(
        capacity: usize,
        recent_limit: usize,
        recent: &[RecentReaction<'a>],
        starred: &[StarredReaction<'a>],
    ) -> (Self, Vec<usize>) {
        let mut grid = Self::new(capacity);
        // 8tK.A05/A06 cap the recent list before 8up.A0E(true) checks
        // A07. AHF.A00 copies the shared metadata but omits A0J.
        for row in recent.iter().take(recent_limit).filter(|r| r.has_metadata) {
            let mut item = row.sticker;
            item.file_hash = item.file_hash.or(row.stored_hash);
            item.labels[1] = None;
            grid.append(&[item]);
        }

        // A2A.A00 orders and limits before skipping null plaintext_hash.
        // 9hY.A00 drops missing paths before 9ev.A00 checks existence again.
        // A02 performs the cleanup pass even when recents filled the grid.
        let mut stale = Vec::new();
        if capacity == 0 {
            return (grid, stale);
        }
        let mut rows: Vec<_> = starred.iter().collect();
        rows.sort_by_key(|row| std::cmp::Reverse(row.timestamp));
        for row in rows.into_iter().take(capacity) {
            let mut item = row.sticker;
            if item.file_hash.is_none() || item.file.is_none() {
                continue;
            }
            if !row.still_present {
                stale.push(item.index);
                continue;
            }
            // 9hY.A00 starts a fresh record and never assigns AHF.A0J.
            item.labels[1] = None;
            grid.append(&[item]);
        }
        (grid, stale)
    }

    /// Apply enabled, uncached installed sources in Android order. The caller's
    /// local order table receives missing ranks even for unavailable providers.
    /// Pass all known ranks, including packs outside this selection.
    pub fn append_installed(
        &mut self,
        packs: &[InstalledReactionPack<'_, 'a>],
        orders: &mut std::collections::BTreeMap<String, i32>,
    ) {
        if self.selected.len() == self.capacity {
            return;
        }
        // ABM.A02 -> 9sb.A00 reads MAX(pack_order) for each new ID.
        // Model a successful empty aggregate as Cursor.getInt(NULL) == 0.
        let mut max = orders.values().copied().max().unwrap_or_default();
        let mut rank = |key: String| {
            *orders.entry(key).or_insert_with(|| {
                let next = max.wrapping_add(1);
                max = max.max(next);
                next
            })
        };
        let mut seen = std::collections::HashSet::new();
        for third in [true, false] {
            let mut rows = Vec::new();
            for &pack in packs {
                match pack {
                    InstalledReactionPack::ThirdParty {
                        first,
                        second,
                        stickers,
                    } if third => {
                        // 0gb.A0E ranks pairs before attempting to load each pack.
                        let position = rank(provider_key(first, second));
                        if let Some(items) = stickers {
                            rows.push((false, position, items));
                        }
                    }
                    InstalledReactionPack::FirstParty {
                        id,
                        avatar,
                        stickers,
                    } if !third => {
                        // 0gb.A0G skips sticker hydration for repeated pack IDs.
                        let position = rank(id.to_owned());
                        if seen.insert(id) {
                            rows.push((avatar, position, stickers));
                        }
                    }
                    _ => {}
                }
            }
            // Ak5.compare and Ak6.compare case 10 -> Alx.invoke case 43.
            // Preserve source order on ties. Use a total order at i32 extremes.
            rows.sort_by_key(|&(avatar, position, _)| std::cmp::Reverse((avatar, position)));
            let ordered: Vec<_> = rows.into_iter().map(|(_, _, items)| items).collect();
            self.append_local_packs(None, &ordered);
            if self.selected.len() == self.capacity {
                break;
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
    #[test]
    fn installed_avatar_priority_stable_ties_and_duplicate_ids() {
        use InstalledReactionPack::FirstParty;
        let mut orders = [("a".into(), 5), ("b".into(), 5), ("c".into(), 1)].into();
        let mut grid = ReactionGrid::new(4);
        grid.append_installed(
            &[
                FirstParty {
                    id: "b",
                    avatar: false,
                    stickers: &[local(1, "one")],
                },
                FirstParty {
                    id: "a",
                    avatar: false,
                    stickers: &[local(2, "two")],
                },
                FirstParty {
                    id: "c",
                    avatar: true,
                    stickers: &[local(3, "three")],
                },
                FirstParty {
                    id: "a",
                    avatar: false,
                    stickers: &[local(4, "four")],
                },
            ],
            &mut orders,
        );
        assert_eq!(ids(&grid), [Some(3), Some(1), Some(2), None]);
    }

    #[test]
    fn provider_order_allocates_before_fetch_and_stops_when_full() {
        use InstalledReactionPack::{FirstParty, ThirdParty};
        let mut orders = [("unrelated".into(), 51)].into();
        let mut grid = ReactionGrid::new(2);
        let packs = [
            FirstParty {
                id: "later",
                avatar: true,
                stickers: &[local(3, "three")],
            },
            ThirdParty {
                first: "a +~*é",
                second: "x /",
                stickers: Some(&[local(1, "one")]),
            },
            ThirdParty {
                first: "missing",
                second: "p",
                stickers: None,
            },
            ThirdParty {
                first: "last",
                second: "p",
                stickers: Some(&[local(2, "two")]),
            },
        ];
        grid.append_installed(&packs, &mut orders);
        assert_eq!(ids(&grid), [Some(2), Some(1)]);
        assert_eq!(orders["a+%2B%7E*%C3%A9 x /"], 52);
        assert_eq!(orders["missing p"], 53);
        assert_eq!(orders["last p"], 54);
        assert!(!orders.contains_key("later"));
        assert_eq!(
            format!("{:?}", packs[1]),
            "InstalledReactionPack([redacted])"
        );
    }

    #[test]
    fn shared_order_persists_and_sources_keep_separate_hash_sets() {
        use InstalledReactionPack::{FirstParty, ThirdParty};
        let mut orders = std::collections::BTreeMap::new();
        for _ in 0..2 {
            let mut grid = ReactionGrid::new(3);
            grid.append_installed(
                &[
                    ThirdParty {
                        first: "a",
                        second: "p",
                        stickers: Some(&[local(1, "Aa")]),
                    },
                    FirstParty {
                        id: "b",
                        avatar: false,
                        stickers: &[local(2, "BB")],
                    },
                ],
                &mut orders,
            );
            assert_eq!(ids(&grid), [Some(1), Some(2), None]);
            assert_eq!(orders["a p"], 1);
            assert_eq!(orders["b"], 2);
        }
    }
    fn recent(index: usize, hash: &'static str) -> RecentReaction<'static> {
        RecentReaction {
            sticker: ReactionSticker {
                index,
                labels: [None, Some("discarded"), None, None],
                ..Default::default()
            },
            stored_hash: Some(hash),
            has_metadata: true,
        }
    }

    fn star(index: usize, hash: &'static str, timestamp: i64) -> StarredReaction<'static> {
        StarredReaction {
            sticker: ReactionSticker {
                file: Some(hash),
                ..item(index, hash)
            },
            timestamp,
            still_present: true,
        }
    }

    #[test]
    fn recent_limit_before_metadata_and_stars_after_recents() {
        let mut missing = recent(1, "one");
        missing.has_metadata = false;
        let mut loaded = recent(2, "fallback");
        loaded.sticker.file_hash = Some("two");
        let (grid, stale) = ReactionGrid::from_history(
            5,
            3,
            &[missing, loaded, recent(3, "three"), recent(4, "four")],
            &[
                star(5, "fallback", 1),
                star(6, "two", 4),
                star(7, "three", 3),
                star(8, "eight", 2),
            ],
        );
        assert_eq!(ids(&grid), [Some(2), Some(3), Some(8), Some(5), None]);
        assert!(stale.is_empty());
        assert_eq!(format!("{loaded:?}"), "RecentReaction([redacted])");
    }

    #[test]
    fn sql_limit_precedes_null_hash_and_both_path_checks() {
        let mut absent = star(1, "a", i64::MAX);
        assert_eq!(format!("{absent:?}"), "StarredReaction([redacted])");
        absent.sticker.file = None;
        let mut stale = star(2, "b", 12);
        stale.still_present = false;
        let mut no_hash = star(3, "c", 15);
        no_hash.sticker.file_hash = None;
        let (grid, cleanup) = ReactionGrid::from_history(
            4,
            0,
            &[],
            &[
                star(4, "d", i64::MIN),
                stale,
                no_hash,
                star(5, "e", 1),
                absent,
            ],
        );
        assert_eq!(ids(&grid), [Some(5), None, None, None]);
        assert_eq!(cleanup, [2]);
    }

    #[test]
    fn stale_cleanup_runs_with_a_full_grid_in_stable_timestamp_order() {
        let rows = [star(9, "a", 1), star(6, "b", 2), star(7, "c", 2)].map(|row| StarredReaction {
            still_present: false,
            ..row
        });
        let (grid, cleanup) =
            ReactionGrid::from_history(2, 2, &[recent(1, "x"), recent(2, "y")], &rows);
        assert_eq!(ids(&grid), [Some(1), Some(2)]);
        assert_eq!(cleanup, [6, 7]);
        let (empty, cleanup) = ReactionGrid::from_history(0, 0, &[], &rows);
        assert!(ids(&empty).is_empty() && cleanup.is_empty());
    }

    #[test]
    fn history_flows_into_installed_packs_and_discovery() {
        let (mut grid, _) =
            ReactionGrid::from_history(4, 1, &[recent(1, "one")], &[star(2, "two", 1)]);
        grid.append_installed(
            &[InstalledReactionPack::FirstParty {
                id: "p",
                avatar: false,
                stickers: &[local(3, "third")],
            }],
            &mut Default::default(),
        );
        grid.discover(&[&[item(4, "four")]], 0);
        assert_eq!(ids(&grid), [Some(1), Some(2), Some(3), Some(4)]);
    }
}
