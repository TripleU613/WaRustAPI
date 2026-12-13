//! Android 2.26.43.72 FZm.Cw7 and Cw8. See docs/protocol/album-links.md.

/// Android local row identity and order. Neither is a transmitted index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AlbumRow {
    /// 18U.A0k, message table row ID.
    pub row_id: i64,
    /// 18U.A0l, message table sort ID.
    pub sort_id: i64,
}

/// Observed Android album counters and optional loaded media list.
/// Invoke once per native callback. Use AlbumView for deduplicated journal input.
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct AlbumState {
    /// 1fu.A01 image_count, independent of expected_image_count.
    pub images: i64,
    /// 1fu.A01 video_count, independent of expected_video_count.
    pub videos: i64,
    /// Parent 18U.A0o bits. Only the media membership bit is changed.
    pub flags: i64,
    /// Loaded children in ascending sort order, or None when not loaded.
    pub loaded: Option<Vec<AlbumRow>>,
}

// FZm.Cw8 002a and Cw7 00d4. 18U.A0K sets and A0M clears.
const HAS_MEDIA: i64 = 0x800;

impl AlbumState {
    fn counter(&mut self, kind: i32) -> Option<&mut i64> {
        // F3O.A02 and A04 via A00. Type 13 is GIF and 82 is PTV.
        match kind {
            1 | 25 | 42 | 57 => Some(&mut self.images),
            3 | 28 | 43 => Some(&mut self.videos),
            _ => None,
        }
    }

    /// Apply an eligible media insertion. The flag argument supplies Android
    /// property 0x3a29 controlling initialization of the first loaded list.
    /// Returns false for types rejected by FZm.CxT.
    pub fn insert(&mut self, row: AlbumRow, kind: i32, initialize_list: bool) -> bool {
        let Some(count) = self.counter(kind) else {
            return false;
        };
        *count = count.wrapping_add(1);
        if self.flags & HAS_MEDIA == 0 {
            self.flags |= HAS_MEDIA;
            if initialize_list {
                self.loaded = Some(vec![row]);
            }
        } else if let Some(rows) = &mut self.loaded {
            // Cw8 00ce..010e inserts before the first strictly greater key.
            let at = rows
                .iter()
                .position(|r| r.sort_id > row.sort_id)
                .unwrap_or(rows.len());
            rows.insert(at, row);
        }
        true
    }

    /// Apply one Android deletion callback. Return the Cw7 result, which
    /// indicates a supplied type or empty counters, not a row match.
    /// A supplied type can decrement an unloaded or missing child.
    pub fn remove(&mut self, row_id: i64, kind: Option<i32>) -> bool {
        // Cw7 0020..0066, FgF.invoke case zero compares A0k, not A0l.
        if let Some(rows) = &mut self.loaded {
            rows.retain(|r| r.row_id != row_id);
        }
        if let Some(count) = kind.and_then(|k| self.counter(k)) {
            *count = count.wrapping_sub(1).max(0);
        }
        if self.images == 0 && self.videos == 0 {
            self.flags &= !HAS_MEDIA;
            true
        } else {
            kind.is_some()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(row_id: i64, sort_id: i64) -> AlbumRow {
        AlbumRow { row_id, sort_id }
    }
    #[test]
    fn loaded_order_and_removal_use_different_keys() {
        let mut s = AlbumState {
            flags: 4,
            ..Default::default()
        };
        assert!(s.insert(row(6, 2), 1, true));
        assert!(s.insert(row(2, 2), 3, false));
        assert!(s.insert(row(8, -1), 25, false));
        assert_eq!(
            s.loaded.as_deref().unwrap(),
            [row(8, -1), row(6, 2), row(2, 2)]
        );
        assert!(s.remove(2, Some(3)));
        assert_eq!(s.loaded.as_deref().unwrap(), [row(8, -1), row(6, 2)]);
        assert_eq!((s.images, s.videos, s.flags), (2, 0, 0x804));
        assert!(s.remove(6, Some(1)));
        assert!(s.remove(8, Some(25)));
        assert_eq!((s.images, s.videos, s.flags), (0, 0, 4));
        assert!(s.remove(8, Some(25)));
        assert_eq!(s.images, 0);
    }
    #[test]
    fn unloaded_and_untyped_deletion_follow_callback_result() {
        let mut s = AlbumState::default();
        for kind in [1, 25, 42, 57, 3, 28, 43] {
            assert!(s.insert(row(kind.into(), 0), kind, false));
        }
        for kind in [13, 29, 82, 111] {
            assert!(!s.insert(row(kind.into(), 0), kind, true));
        }
        assert_eq!((s.images, s.videos), (4, 3));
        assert!(s.loaded.is_none());
        assert!(!s.remove(1, None));
        assert!(s.remove(1, Some(13)));
        assert_eq!((s.images, s.videos), (4, 3));
        assert!(s.remove(999, Some(28)));
        assert_eq!((s.images, s.videos), (4, 2));
        s.loaded = Some(vec![row(1, 0)]);
        assert!(!s.remove(1, None));
        assert_eq!(s.loaded, Some(vec![]));
        assert_eq!(s.images, 4);
        assert!(AlbumState::default().remove(1, None));
    }
}
