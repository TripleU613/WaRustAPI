//! Android 2.26.43.72 FZm.Cw7 and Cw8. See docs/protocol/album-links.md.

/// Android local row identity and order. Neither is a transmitted index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AlbumRow {
    /// 18U.A0k, message table row ID.
    pub row_id: i64,
    /// 18U.A0l, message table sort ID.
    pub sort_id: i64,
}

/// Decoded associated row from the Android album cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlbumMember {
    /// DEN.A00 first checks for 1eQ.
    Media(AlbumRow),
    /// Non-media 1f0 row.
    Revoked(AlbumRow),
    /// Null or unrecognized decoded message.
    Other,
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
    /// J3t.getRevokedAlbumMessages, in callback order.
    pub revoked: Vec<AlbumRow>,
    /// Loaded children in ascending sort order, or None when not loaded.
    pub loaded: Option<Vec<AlbumRow>>,
}

// FZm.Cw8 002a and Cw7 00d4. 18U.A0K sets and A0M clears.
const HAS_MEDIA: i64 = 0x800;

impl AlbumState {
    /// Replay DEN.BM8 and BbA for this album. Supply Android property
    /// 0x2150 and decoded A09 associations for this parent only. A skipped
    /// load returns false without consuming rows. A failed read preserves
    /// both lists. Equal sort IDs preserve the supplied order.
    pub fn reload_members<E>(
        &mut self,
        enabled: bool,
        rows: impl IntoIterator<Item = Result<AlbumMember, E>>,
    ) -> Result<bool, E> {
        // 2.26.43.72 DEN.BM8 calls 18U.A0g(0x800). BbA calls A00
        // in both synchronization branches of property 0x3a2a.
        if self.flags & HAS_MEDIA == 0 || !enabled {
            return Ok(false);
        }
        let mut media = Vec::new();
        let mut revoked = Vec::new();
        for row in rows {
            match row? {
                AlbumMember::Media(row) => media.push(row),
                AlbumMember::Revoked(row) => revoked.push(row),
                AlbumMember::Other => {}
            }
        }
        // 0y7.AW6 orders by sort_id ASC. Stable sorting each partition
        // gives the same subsequences as DEN.A00's single ordered cursor.
        media.sort_by_key(|row| row.sort_id);
        revoked.sort_by_key(|row| row.sort_id);
        // DEN.A00 0082..0094 publishes the pair only after both closes.
        self.loaded = Some(media);
        self.revoked = revoked;
        Ok(true)
    }

    fn counter(&mut self, kind: i32) -> Option<&mut i64> {
        // F3O.A02 and A04 via A00. Type 13 is GIF and 82 is PTV.
        match kind {
            1 | 25 | 42 | 57 => Some(&mut self.images),
            3 | 28 | 43 => Some(&mut self.videos),
            _ => None,
        }
    }

    /// Append one native 1f0 callback. FZm.Cw8 012c..0158 copies the
    /// second list without sorting, deduplicating or touching counters.
    pub fn append_revoked(&mut self, row: AlbumRow) {
        self.loaded.get_or_insert_with(Vec::new);
        self.revoked.push(row);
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

/// Android message_album columns, distinct from individual child rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoredAlbum {
    /// Parent 18U.A0k.
    pub message_row_id: i64,
    /// 18i.A00.
    pub image_count: i64,
    /// 18i.A01.
    pub video_count: i64,
    /// 18i.A02.
    pub expected_image_count: Option<i32>,
    /// 18i.A03.
    pub expected_video_count: Option<i32>,
}

impl AlbumState {
    /// Project 1fu.A00 ContentValues. Keep the wire uint32 bits in Java Integer.
    pub fn stored_row(&self, message_row_id: i64, header: &super::Album) -> StoredAlbum {
        StoredAlbum {
            message_row_id,
            image_count: self.images,
            video_count: self.videos,
            expected_image_count: header.expected_images.map(u32::cast_signed),
            expected_video_count: header.expected_videos.map(u32::cast_signed),
        }
    }

    /// Apply 1fu.A01 for the requested parent. A missed lookup is a no-op.
    pub fn restore_row(
        &mut self,
        message_row_id: i64,
        header: &mut super::Album,
        row: Option<StoredAlbum>,
    ) -> bool {
        let Some(row) = row.filter(|r| r.message_row_id == message_row_id) else {
            return false;
        };
        self.images = row.image_count;
        self.videos = row.video_count;
        // 0MQ.A03 preserves NULL. Java getInt returns the signed word.
        header.expected_images = row.expected_image_count.map(i32::cast_unsigned);
        header.expected_videos = row.expected_video_count.map(i32::cast_unsigned);
        true
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn store_round_trip_changes_only_matching_count_columns() {
        let mut header = super::super::Album {
            caption: Some("caption".into()),
            expected_images: Some(u32::MAX),
            expected_videos: None,
        };
        let mut s = AlbumState {
            images: i64::MAX,
            videos: -1,
            revoked: vec![row(3, 1)],
            flags: 15,
            loaded: Some(vec![row(2, 4)]),
        };
        let saved = s.stored_row(7, &header);
        assert_eq!(saved.expected_image_count, Some(-1));
        assert_eq!(saved.expected_video_count, None);
        let original = s.clone();
        s.images = 0;
        s.videos = 1;
        header.expected_images = None;
        header.expected_videos = Some(0);
        let before = s.stored_row(8, &header);
        assert_eq!(before.expected_video_count, Some(0));
        assert!(!s.restore_row(8, &mut header, Some(saved)));
        assert!(!s.restore_row(7, &mut header, None));
        assert_eq!(s.stored_row(8, &header), before);
        assert!(s.restore_row(7, &mut header, Some(saved)));
        assert_eq!(s, original);
        assert_eq!(header.caption.as_deref(), Some("caption"));
        assert_eq!(s.stored_row(7, &header), saved);
    }

    use super::*;
    fn row(row_id: i64, sort_id: i64) -> AlbumRow {
        AlbumRow { row_id, sort_id }
    }
    #[test]
    fn reload_replaces_both_lists_only_after_a_complete_read() {
        use AlbumMember::{Media, Other, Revoked};
        let mut state = AlbumState {
            images: 12,
            videos: 3,
            flags: 4,
            loaded: Some(vec![row(10, 5)]),
            revoked: vec![row(11, 6)],
        };
        let unread = || {
            std::iter::from_fn(|| -> Option<Result<AlbumMember, ()>> {
                panic!("skipped cursor read")
            })
        };
        assert_eq!(state.reload_members(true, unread()), Ok(false));
        state.flags |= HAS_MEDIA;
        assert_eq!(state.reload_members(false, unread()), Ok(false));
        let before = state.clone();
        let a = row(1, i64::MAX);
        let b = row(2, i64::MIN);
        let c = row(3, i64::MIN);
        assert_eq!(
            state.reload_members(true, [Ok(Media(a)), Ok(Revoked(b)), Err("read")]),
            Err("read")
        );
        assert_eq!(state, before);
        let input = [
            Media(a),
            Revoked(a),
            Media(c),
            Other,
            Revoked(b),
            Media(b),
            Revoked(b),
        ];
        assert_eq!(state.reload_members(true, input.map(Ok::<_, ()>)), Ok(true));
        assert_eq!(state.loaded, Some(vec![c, b, a]));
        assert_eq!(state.revoked, [b, b, a]);
        assert_eq!(
            (state.images, state.videos, state.flags),
            (12, 3, 4 | HAS_MEDIA)
        );
        assert!(state.insert(row(4, 0), 1, false));
        assert_eq!(state.loaded, Some(vec![c, b, row(4, 0), a]));
        assert_eq!(state.reload_members::<()>(true, []), Ok(true));
        assert_eq!(state.loaded, Some(vec![]));
        assert!(state.revoked.is_empty());
        assert_eq!(state.images, 13);
    }

    #[test]
    fn revoked_callbacks_preserve_order_and_survive_removal() {
        let mut state = AlbumState::default();
        for r in [row(2, 9), row(1, 3), row(2, 9)] {
            state.append_revoked(r);
        }
        assert_eq!(state.loaded, Some(vec![]));
        assert_eq!((state.images, state.videos, state.flags), (0, 0, 0));
        assert!(state.insert(row(4, 1), 1, true));
        state.append_revoked(row(4, 1));
        assert_eq!(state.loaded, Some(vec![row(4, 1)]));
        assert!(state.remove(4, Some(1)));
        assert_eq!(state.revoked, [row(2, 9), row(1, 3), row(2, 9), row(4, 1)]);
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
