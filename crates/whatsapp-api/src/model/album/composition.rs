//! Local classification of Ezn.A04's TeeAlbumSendClaim branches only.
use super::{Album, AlbumRow, AlbumState};

/// Branch reached for an Android album with a TEE chat request.
/// No request is issued and no persistent flag is changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TeeAlbumComposition {
    /// The expected total is nonpositive.
    NoDeclaration,
    /// Fewer loaded and revoked rows than declared, within the time limit.
    Incomplete,
    /// A shortfall persisted beyond the time limit.
    TimedOut,
    /// Android attempts to persist closure before checking remaining media.
    MarkClosed,
    /// No media remain after closure.
    NoSurvivors,
    /// At least one surviving member failed the readiness check.
    MediaPending,
    /// Every surviving member passed the check.
    MediaReady,
}

/// Base 1eQ.BVL result from AtH() and optional MediaDataV2 A0V and A0S.
/// Only field presence matters. Pass None for absent media data fields.
pub fn tee_member_ready(at_h: Option<&str>, a0v: Option<&str>, a0s: Option<&str>) -> bool {
    at_h.is_some() || a0v.is_some() || a0s.is_some()
}

impl AlbumState {
    /// Evaluate one phase with DbW.albumCompositionClosed_, wall time and
    /// parent 18U.A0F in milliseconds. Supply the virtual BVL result per row.
    /// After MarkClosed, only pass closed=true if closure actually persisted.
    pub fn tee_composition(
        &self,
        header: &Album,
        closed: bool,
        now_ms: i64,
        parent_ms: i64,
        ready: impl FnMut(&AlbumRow) -> bool,
    ) -> TeeAlbumComposition {
        use TeeAlbumComposition::*;
        let live = self.loaded.as_deref().unwrap_or_default();
        if closed {
            // Ezn.A04 1426..1468 and 1852..187e.
            return if live.is_empty() {
                NoSurvivors
            } else if live.iter().all(ready) {
                MediaReady
            } else {
                MediaPending
            };
        }
        // 1468..14b4: nullable Integer values default to zero, Java add-int.
        let expected = header
            .expected_images
            .unwrap_or_default()
            .wrapping_add(header.expected_videos.unwrap_or_default())
            .cast_signed();
        if expected <= 0 {
            return NoDeclaration;
        }
        // 14b4..14da counts list entries, including revoked rows, not counters.
        let total = (live.len() as i32).wrapping_add(self.revoked.len() as i32);
        if total >= expected {
            return MarkClosed;
        }
        // 2LC.A09 uses currentTimeMillis. 14ee compares strictly to 0x493e0.
        if now_ms.wrapping_sub(parent_ms) > 300_000 {
            TimedOut
        } else {
            Incomplete
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{TeeAlbumComposition::*, *};
    fn header(images: Option<u32>, videos: Option<u32>) -> Album {
        Album {
            caption: None,
            expected_images: images,
            expected_videos: videos,
        }
    }
    #[test]
    fn closure_counts_loaded_and_revoked_entries_even_after_timeout() {
        let mut state = AlbumState {
            images: 9,
            ..Default::default()
        };
        let row = AlbumRow {
            row_id: 1,
            sort_id: 1,
        };
        let phase = |s: &AlbumState, h: &Album, t| {
            s.tee_composition(h, false, t, 10, |_| panic!("premature readiness check"))
        };
        for h in [
            header(None, None),
            header(Some(0), None),
            header(Some(i32::MAX as u32), Some(1)),
        ] {
            assert_eq!(phase(&state, &h, 400_000), NoDeclaration);
        }
        let h = header(None, Some(2));
        assert_eq!(phase(&state, &h, 0), Incomplete);
        assert_eq!(phase(&state, &h, 300_010), Incomplete);
        assert_eq!(phase(&state, &h, 300_011), TimedOut);
        state.insert(row, 1, true);
        assert_eq!(phase(&state, &h, 300_010), Incomplete);
        state.append_revoked(row);
        assert_eq!(phase(&state, &h, 300_011), MarkClosed);
        state.append_revoked(row);
        assert_eq!(phase(&state, &h, 0), MarkClosed);
    }
    #[test]
    fn closed_composition_checks_only_survivors_and_stops_at_first_failure() {
        let mut state = AlbumState::default();
        let h = header(None, None);
        let row = AlbumRow {
            row_id: 1,
            sort_id: 1,
        };
        state.append_revoked(row);
        assert_eq!(
            state.tee_composition(&h, true, 0, 0, |_| panic!()),
            NoSurvivors
        );
        state.insert(row, 1, true);
        state.insert(
            AlbumRow {
                row_id: 2,
                sort_id: 2,
            },
            3,
            false,
        );
        assert_eq!(
            state.tee_composition(&h, true, 0, 0, |r| {
                assert_eq!(r.row_id, 1);
                false
            }),
            MediaPending
        );
        assert_eq!(state.tee_composition(&h, true, 0, 0, |_| true), MediaReady);
        assert!(!tee_member_ready(None, None, None));
        assert!(tee_member_ready(Some(""), None, None));
        assert!(tee_member_ready(None, Some(""), None));
        assert!(tee_member_ready(None, None, Some("")));
    }
}
