//! Offline status reply sticker cache from Android 2.26.43.72.
use super::ReactionGrid;

/// One of the six Android status reply cells. Keep caller indices stable
/// across refreshes for as long as the cache can be displayed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReactionCell {
    /// 9TK, initial loading drawable.
    Loading,
    /// 9TI, selected ReactionSticker.index.
    Sticker(usize),
    /// 9TJ, missing result hidden by the enabled status reply grid.
    Failed,
}

/// Snapshot of an attached StatusReplyActivity. None for either child count
/// indicates a missing grid. The paged grid also requires a mounted holder.
#[derive(Clone, Copy, Debug, Default)]
pub struct ReactionView {
    /// Activity field A0Y.
    pub a0y: bool,
    /// Activity field A0g.
    pub a0g: bool,
    /// Status reply setting 0x3ecd.
    pub enabled: bool,
    /// Direct GridLayout child count.
    pub direct_children: Option<usize>,
    /// Whether the page adapter A0N is present.
    pub adapter: bool,
    /// Whether the pager A0D is present.
    pub pager: bool,
    /// Mounted sticker page GridLayout child count.
    pub page_children: Option<usize>,
}

/// One local display operation. A direct update precedes a paged update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReactionUpdate {
    /// Bind cells in A4J.A01 order.
    Bind {
        /// True for the pager's sticker grid.
        paged: bool,
        /// Per-position display state.
        cells: [ReactionCell; 6],
    },
    /// All six cells failed. Hide the grid and reaction type controls.
    Fallback {
        /// Grid receiving the fallback.
        paged: bool,
        /// Switch to the emoji page when a pager is available.
        select_emoji: bool,
        /// The old adapter list still has a sticker page to notify.
        notify_stickers: bool,
    },
}

/// Cached six-slot status reaction presentation. No worker or UI is started.
#[derive(Clone, Debug)]
pub struct ReactionCache {
    cells: [ReactionCell; 6],
}

impl Default for ReactionCache {
    fn default() -> Self {
        // StickerReactionRepository.<clinit> builds A0F, <init> assigns A00.
        Self {
            cells: [ReactionCell::Loading; 6],
        }
    }
}

impl ReactionCache {
    /// `A4J.<clinit>` 0120..01c8 pairs each ImageView ID with a list offset.
    /// These resource IDs are specific to Android 2.26.43.72.
    pub const VIEW_IDS: [u32; 6] = [
        0x7f0b_3a51,
        0x7f0b_3ab0,
        0x7f0b_3aab,
        0x7f0b_3a41,
        0x7f0b_3a40,
        0x7f0b_3a75,
    ];

    /// 92L.A01 includes RECENT_STICKERS after EMOJI unless every cell failed.
    pub fn has_sticker_page(&self) -> bool {
        self.cells.iter().any(|cell| *cell != ReactionCell::Failed)
    }

    /// Present the existing cache, then return whether to request a refresh.
    /// Pass None for a cleared weak reference. Repeated opens can request
    /// separate loads even when a previous result is still outstanding.
    #[must_use]
    pub fn open(&self, view: Option<ReactionView>, emit: impl FnMut(ReactionUpdate)) -> bool {
        // StickerReactionRepository.A03 0000..007c.
        self.present(self.cells, view, emit);
        self.cells
            .iter()
            .any(|cell| !matches!(cell, ReactionCell::Sticker(_)))
    }

    /// Deliver one completed grid and replace the cache in completion order.
    /// False rejects a non-six-slot grid without changing the current display.
    #[must_use]
    pub fn complete(
        &mut self,
        grid: &ReactionGrid<'_>,
        view: Option<ReactionView>,
        emit: impl FnMut(ReactionUpdate),
    ) -> bool {
        let mut slots = grid.slots();
        if slots.len() != self.cells.len() {
            return false;
        }
        let cells = std::array::from_fn(|_| match slots.next().flatten() {
            Some(item) => ReactionCell::Sticker(item.index),
            None => ReactionCell::Failed,
        });
        // Ari.invokeSuspend case 27 calls APD.A00 before writing A00, even
        // when the new cells change the page count. A lost observer skips
        // only the callback.
        self.present(cells, view, emit);
        self.cells = cells;
        true
    }

    fn present(
        &self,
        cells: [ReactionCell; 6],
        view: Option<ReactionView>,
        mut emit: impl FnMut(ReactionUpdate),
    ) {
        // APD.A00 0010..00b6. 92L.A01 reads the previous repository list.
        let Some(view) = view else { return };
        if !view.enabled || (view.a0y && !view.a0g) {
            return;
        }
        let page = self.has_sticker_page();
        for (paged, children) in [(false, view.direct_children), (true, view.page_children)] {
            if paged && !(page && view.adapter && view.pager) {
                continue;
            }
            // StatusReplyActivity.A5i 0000..0150 ignores mismatched grids.
            if children != Some(cells.len()) {
                continue;
            }
            if cells == [ReactionCell::Failed; 6] {
                if view.adapter {
                    emit(ReactionUpdate::Fallback {
                        paged,
                        select_emoji: view.pager,
                        notify_stickers: page,
                    });
                }
            } else {
                emit(ReactionUpdate::Bind { paged, cells });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::sticker_pack::ReactionSticker;

    fn view() -> ReactionView {
        ReactionView {
            enabled: true,
            direct_children: Some(6),
            page_children: Some(6),
            adapter: true,
            pager: true,
            ..Default::default()
        }
    }

    fn grid(count: usize) -> ReactionGrid<'static> {
        let mut grid = ReactionGrid::new(6);
        for index in 0..count {
            grid.append(&[ReactionSticker {
                index,
                ..Default::default()
            }]);
        }
        grid
    }

    #[test]
    fn loading_partial_full_and_late_completion() {
        let mut cache = ReactionCache::default();
        let mut updates = Vec::new();
        assert!(cache.open(Some(view()), |u| updates.push(u)));
        assert_eq!(
            updates,
            [false, true].map(|paged| ReactionUpdate::Bind {
                paged,
                cells: [ReactionCell::Loading; 6]
            })
        );
        assert!(cache.open(None, |_| unreachable!()));
        assert!(cache.complete(&grid(6), None, |_| unreachable!()));
        assert!(!cache.open(None, |_| unreachable!()));
        updates.clear();
        assert!(cache.complete(&grid(1), Some(view()), |u| updates.push(u)));
        let mut cells = [ReactionCell::Failed; 6];
        cells[0] = ReactionCell::Sticker(0);
        assert_eq!(
            updates,
            [false, true].map(|paged| ReactionUpdate::Bind { paged, cells })
        );
        assert!(cache.open(None, |_| unreachable!()));
    }

    #[test]
    fn empty_fallback_and_recovery_use_previous_page_list() {
        let mut cache = ReactionCache::default();
        let mut out = Vec::new();
        assert!(cache.complete(&grid(0), Some(view()), |u| out.push(u)));
        assert_eq!(
            out,
            [false, true].map(|paged| ReactionUpdate::Fallback {
                paged,
                select_emoji: true,
                notify_stickers: true
            })
        );
        assert!(!cache.has_sticker_page());
        out.clear();
        assert!(cache.open(Some(view()), |u| out.push(u)));
        assert_eq!(
            out,
            [ReactionUpdate::Fallback {
                paged: false,
                select_emoji: true,
                notify_stickers: false
            }]
        );
        out.clear();
        assert!(cache.complete(&grid(6), Some(view()), |u| out.push(u)));
        assert!(matches!(
            out.as_slice(),
            [ReactionUpdate::Bind { paged: false, .. }]
        ));
        assert!(cache.has_sticker_page());
        out.clear();
        assert!(!cache.open(Some(view()), |u| out.push(u)));
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn view_gates_do_not_block_cache_and_bad_capacity_is_rejected() {
        let mut cache = ReactionCache::default();
        for v in [
            ReactionView {
                enabled: false,
                ..view()
            },
            ReactionView {
                a0y: true,
                ..view()
            },
            ReactionView {
                direct_children: Some(5),
                page_children: None,
                ..view()
            },
        ] {
            assert!(cache.open(Some(v), |_| unreachable!()));
        }
        let v = ReactionView {
            a0y: true,
            a0g: true,
            adapter: false,
            ..view()
        };
        let mut out = Vec::new();
        assert!(cache.complete(&grid(6), Some(v), |u| out.push(u)));
        assert!(matches!(
            out.as_slice(),
            [ReactionUpdate::Bind { paged: false, .. }]
        ));
        for size in [0, 5, 7] {
            assert!(!cache.complete(&ReactionGrid::new(size), Some(view()), |_| unreachable!()));
        }
        assert!(!cache.open(None, |_| unreachable!()));
    }
}
