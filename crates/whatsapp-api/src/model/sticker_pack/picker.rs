//! Offline sticker picker state for Android 2.26.43.72.
use super::{PlaybackChange, StickerDrawable, StickerPlayback, StickerTray, TrayBinding};
use std::collections::HashMap;

/// Section discriminator read by 9eB.A00.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerSection<'a> {
    /// 9EY with its literal section name.
    Named(&'a str),
    /// 9EW.
    Group14,
    /// 9ER.
    Group18,
    /// Any remaining descriptor.
    Other,
}
impl PickerSection<'_> {
    /// Resolve the selection value with the adapter's A06 fallback.
    pub fn code(self, fallback: i32) -> i32 {
        match self {
            Self::Named("recent") => 3,
            Self::Named("starred") => 4,
            Self::Group14 => 14,
            Self::Group18 => 18,
            _ => fallback,
        }
    }
}

/// Inputs to StickerViewHolder.A0P after adapter selection lookup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PickerCell {
    /// A06 routes eligible frames to the drawable directly.
    pub individual: bool,
    /// A08 drives selection presentation independently of playback.
    pub selected: bool,
}
impl PickerCell {
    /// 91X.BlZ uses membership in the custom pack selection set.
    pub fn custom(selected: bool) -> Self {
        Self {
            individual: true,
            selected,
        }
    }
    /// 91a.BlZ supplies two false flags.
    pub fn plain() -> Self {
        Self {
            individual: false,
            selected: false,
        }
    }
    /// Recycle a holder, then route the incoming frame drawable through
    /// StickerView.A04. The caller must detach the returned old drawable.
    /// Running describes the incoming drawable after prior cleanup.
    #[must_use]
    pub fn rebind(
        self,
        tray: &mut StickerTray,
        binding: TrayBinding,
        playback: StickerPlayback,
        previous_limit: i32,
        running: bool,
    ) -> (Option<TrayBinding>, PlaybackChange) {
        // Holder.A0P calls Cr0 even when the new drawable will stay idle.
        let old = tray.unbind(binding.holder);
        let change = if self.individual {
            playback.play(StickerDrawable::Frames(previous_limit), running)
        } else {
            tray.bind(binding, playback, previous_limit, running).1
        };
        (old, change)
    }
}

/// One attached 91b adapter. Supply equal local keys for equal sticker
/// objects even when displayed in different sections.
#[derive(Default)]
pub struct StickerPicker {
    individual: bool,
    selections: HashMap<usize, i32>,
}
impl std::fmt::Debug for StickerPicker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StickerPicker")
            .field("individual", &self.individual)
            .field("count", &self.selections.len())
            .finish_non_exhaustive()
    }
}
impl StickerPicker {
    /// Apply StickerExpressionsFragment.A0G. Pass toolbar inflation state
    /// after the visibility request. Returns whether to refresh the grid.
    pub fn set_mode(&mut self, selecting: bool, toolbar_inflated: bool) -> bool {
        if self.individual == selecting {
            return false;
        }
        if toolbar_inflated {
            if !selecting {
                self.selections.clear();
            }
            self.individual = selecting;
        }
        true
    }
    /// Af1.CJA ordinary toggle branch. Removal uses only the object key.
    /// The returned count is the toolbar callback argument.
    pub fn toggle(&mut self, key: usize, section_code: i32) -> usize {
        if self.selections.remove(&key).is_none() {
            self.selections.insert(key, section_code);
        }
        self.selections.len()
    }
    /// 91b.A0x enables toolbar items when at least one sticker is selected.
    pub fn actions_enabled(&self) -> bool {
        !self.selections.is_empty()
    }
    /// 91b.BlZ checks the stored value as well as the sticker key.
    pub fn cell(&self, key: usize, section_code: i32) -> PickerCell {
        PickerCell {
            individual: self.individual,
            selected: self.selections.get(&key) == Some(&section_code),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn section_matching_and_toggle_have_different_keys() {
        let mut p = StickerPicker::default();
        let recent = PickerSection::Named("recent").code(-1);
        let star = PickerSection::Named("starred").code(-1);
        assert_eq!(
            [
                recent,
                star,
                PickerSection::Group14.code(0),
                PickerSection::Group18.code(0),
                PickerSection::Named("Recent").code(-1),
                PickerSection::Other.code(23)
            ],
            [3, 4, 14, 18, -1, 23]
        );
        assert!(p.set_mode(true, true));
        assert_eq!(p.toggle(12345, recent), 1);
        assert_eq!(p.cell(12345, recent), PickerCell::custom(true));
        assert!(!p.cell(12345, star).selected);
        assert!(!format!("{p:?}").contains("12345"));
        assert_eq!(p.toggle(12345, star), 0);
        assert!(!p.actions_enabled());
    }
    #[test]
    fn missing_toolbar_refreshes_without_committing_mode() {
        let mut p = StickerPicker::default();
        assert!(p.set_mode(true, false));
        assert_eq!(p.cell(0, 0), PickerCell::plain());
        assert!(p.set_mode(true, true));
        p.toggle(0, 0);
        assert!(!p.set_mode(true, true));
        assert!(p.set_mode(false, false));
        assert!(p.actions_enabled());
        assert!(p.set_mode(false, true));
        assert!(!p.actions_enabled());
        assert_eq!(p.cell(0, 0), PickerCell::plain());
    }
    #[test]
    fn recycled_holder_leaves_shared_tray_even_when_disabled() {
        let mut tray = StickerTray::default();
        let a = TrayBinding {
            holder: 1,
            drawable: 2,
        };
        let b = TrayBinding {
            holder: 1,
            drawable: 3,
        };
        let play = StickerPlayback {
            enabled: true,
            disabled: false,
            auto_start: true,
            indefinite: false,
            max_loops: 2,
        };
        let shared = PickerCell::plain();
        let direct = PickerCell::custom(false);
        let first = shared.rebind(&mut tray, a, play, 0, false);
        assert_eq!(first.0, None);
        assert_eq!(
            direct.rebind(&mut tray, b, play, 0, false),
            (Some(a), first.1)
        );
        assert!(!tray.frame_ready(a));
        assert!(!tray.frame_ready(b));
        assert_eq!(shared.rebind(&mut tray, b, play, 0, false), first);
        assert!(tray.frame_ready(b));
        assert_eq!(
            shared.rebind(
                &mut tray,
                a,
                StickerPlayback {
                    disabled: true,
                    ..play
                },
                0,
                false
            ),
            (Some(b), PlaybackChange::Keep)
        );
        assert_eq!(tray.unbind(1), None);
    }
}
