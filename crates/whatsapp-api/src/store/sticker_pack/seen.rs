//! Android 2.26.43.72 sticker tray navigation and unseen markers.
use super::{InstalledPack, Result, WriteTx};

/// Section identity from 9d9.A00. Keys can contain private pack data.
#[derive(Clone, Copy)]
pub enum TraySection<'a> {
    /// 9EX keeps the header lookup key separate from the installed pack.
    Pack {
        /// Adapter header key.
        key: &'a str,
        /// Snapshot selected by the user.
        pack: &'a InstalledPack,
    },
    /// Other string-backed sections (9EV, 9EY, 9EU and 9EW).
    Named(&'a str),
    /// Content stickers.
    Content,
    /// Trending stickers.
    Trending,
    /// Browse additional packs.
    BrowseMore,
    /// Create stickers.
    Maker,
    /// Send music.
    Music,
    /// Dynamic sticker section.
    Dynamic,
}

impl std::fmt::Debug for TraySection<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TraySection(..)")
    }
}

/// Callers of StickerExpressionsFragment.A0B.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SectionSource {
    /// AI1.onClick passes true.
    Tap,
    /// Ajs.run passes false.
    Deferred,
}

/// Result of applying the picker marker to an installed snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeenChange {
    /// No marker operation was requested.
    Unchanged,
    /// The marker is clear, including repeated taps.
    Seen,
    /// The pack changed or disappeared before the write.
    Stale,
}

impl<'a> TraySection<'a> {
    /// Android 9d9.A00 adapter identity.
    pub fn key(self) -> &'a str {
        match self {
            Self::Pack { key, .. } | Self::Named(key) => key,
            Self::Content => "content_stickers",
            Self::Trending => "trending_stickers",
            Self::BrowseMore => "sticker_pack_browse_more",
            Self::Maker => "sticker_maker",
            Self::Music => "send_music",
            Self::Dynamic => "DynamicStickerSectionId",
        }
    }

    /// StickerExpressionsFragment.A0B counts all rows. Supply None for each
    /// non-header row and an empty slice when there is no adapter.
    pub fn scroll_position(self, rows: &[Option<&str>]) -> usize {
        rows.iter()
            .position(|row| *row == Some(self.key()))
            .unwrap_or(0)
    }

    /// Apply As4.invokeSuspend variant 3 for a ready 9Di picker. Its section
    /// list (9vq.A01) is independent of the adapter rows used for scrolling.
    pub fn select_ready(
        self,
        tx: &mut WriteTx<'_>,
        source: SectionSource,
        section_count: usize,
    ) -> Result<SeenChange> {
        let Self::Pack { pack, .. } = self else {
            return Ok(SeenChange::Unchanged);
        };
        if section_count == 0 || source == SectionSource::Deferred {
            return Ok(SeenChange::Unchanged);
        }
        // As4 0692 uses 9EX.A00.A0P for 9ww.A01, even on a header miss.
        Ok(if pack.set_unseen(tx, false)? {
            SeenChange::Seen
        } else {
            SeenChange::Stale
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn header_search_counts_cells_and_uses_first_match() {
        let rows = [None, Some("send_music"), None, Some("send_music")];
        assert_eq!(TraySection::Music.scroll_position(&rows), 1);
        assert_eq!(TraySection::Named("send_music").scroll_position(&rows), 1);
        assert_eq!(TraySection::Dynamic.scroll_position(&rows), 0);
        assert_eq!(TraySection::Trending.scroll_position(&[]), 0);
        assert!(!format!("{:?}", TraySection::Named("private")).contains("private"));
    }
}
