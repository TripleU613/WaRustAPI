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
/// One 9EN sticker row in current adapter order. Skip non-sticker rows.
#[derive(Clone, Copy)]
pub struct PickerRow<'a> {
    /// Local A01 identity shared with StickerPicker::toggle.
    pub key: usize,
    /// Descriptor from A00.
    pub section: PickerSection<'a>,
    /// A02 string retained by the tray view model.
    pub id: &'a str,
}
impl std::fmt::Debug for PickerRow<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PickerRow").finish_non_exhaustive()
    }
}

/// StickerExpressionsFragment.A0A resource request for an attached toolbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerTitle {
    /// Zero selections, with an attached context.
    Prompt,
    /// Zero selections, missing fragment context clears the title.
    Clear,
    /// The same count selects the plural and fills its sole argument.
    Quantity(usize),
}
impl PickerTitle {
    /// Android 2.26.43.72 A0A at 002a and 0048.
    pub fn resource(self) -> Option<u32> {
        match self {
            Self::Clear => None,
            Self::Prompt => Some(0x7f12_57b9),
            Self::Quantity(_) => Some(0x7f10_01cd),
        }
    }
}

/// Af1.CJA fragment callback result. The toolbar count may differ from the
/// number of visible identifiers when rows are filtered or duplicated.
#[derive(PartialEq, Eq)]
pub struct PickerSelection<'a> {
    /// First occurrence of each matching row string in adapter order.
    pub ids: Vec<&'a str>,
    /// Size of A0L before projection.
    pub count: usize,
}
impl std::fmt::Debug for PickerSelection<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PickerSelection")
            .field("count", &self.count)
            .field("visible", &self.ids.len())
            .finish()
    }
}
impl PickerSelection<'_> {
    /// Resolve the title when a toolbar exists. The plural branch requires
    /// resources and does not use the nullable prompt context.
    pub fn title(&self, has_context: bool) -> PickerTitle {
        match self.count {
            0 if has_context => PickerTitle::Prompt,
            0 => PickerTitle::Clear,
            n => PickerTitle::Quantity(n),
        }
    }
}
impl StickerPicker {
    /// Project the current map over the attached grid for the fragment callback.
    /// The fallback is 91b.A06. Iterating rows preserves 2L6.A1G insertion order.
    pub fn selection<'a>(
        &self,
        rows: impl IntoIterator<Item = PickerRow<'a>>,
        fallback: i32,
    ) -> PickerSelection<'a> {
        let mut seen = std::collections::HashSet::new();
        let ids = rows
            .into_iter()
            .filter(|r| self.cell(r.key, r.section.code(fallback)).selected && seen.insert(r.id))
            .map(|r| r.id)
            .collect();
        PickerSelection {
            ids,
            count: self.selections.len(),
        }
    }
}

/// Android 2.26.43.72 custom pack sheet, with local identities for 91X.A07.
/// The selection may exceed the pack limit until the user removes items.
#[derive(Default)]
pub struct CustomPackPicker {
    keys: Vec<usize>,
}

impl std::fmt::Debug for CustomPackPicker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CustomPackPicker")
            .field("count", &self.keys.len())
            .finish_non_exhaustive()
    }
}

/// Resource requests and button state from EditCustomPackAddStickersBottomSheet.A03.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CustomPackToolbar {
    /// Title string when selected is zero, otherwise a plural using selected.
    pub title: u32,
    /// Number of newly selected stickers.
    pub selected: usize,
    /// Subtitle plural using total, formatted with total and LIMIT.
    pub subtitle: u32,
    /// Existing list size plus the current selection size.
    pub total: usize,
    /// Subtitle color resource before theme resolution.
    pub color: u32,
    /// Whether the sheet permits adding the selection.
    pub add_enabled: bool,
}

impl CustomPackToolbar {
    /// A03 at 0040 loads 0x3c before 2LD.A1K compares the total.
    pub const LIMIT: usize = 60;
}

impl CustomPackPicker {
    /// Return selection order. 91X initializes A07 with 2L6.A1G (LinkedHashSet).
    pub fn selected(&self) -> &[usize] {
        &self.keys
    }

    /// Af1.CJA at 0048 removes a member or appends a new one.
    /// Returns the updated count supplied to the sheet callback.
    pub fn toggle(&mut self, key: usize) -> usize {
        if let Some(i) = self.keys.iter().position(|&k| k == key) {
            self.keys.remove(i);
        } else {
            self.keys.push(key);
        }
        self.keys.len()
    }

    /// 91X.BlZ uses independent playback for every sticker in this sheet.
    pub fn cell(&self, key: usize) -> PickerCell {
        PickerCell::custom(self.keys.contains(&key))
    }

    /// A03 leaves the view unchanged until the pack is attached. Use a
    /// default picker when the adapter is absent (zero selected).
    pub fn toolbar(&self, existing: Option<usize>) -> Option<CustomPackToolbar> {
        let selected = self.keys.len();
        let total = existing?.saturating_add(selected);
        let over = total > CustomPackToolbar::LIMIT;
        Some(CustomPackToolbar {
            // A03 0052 and 00e6 use selection size for the title.
            title: if selected == 0 {
                0x7f12_175f
            } else {
                0x7f10_01cd
            },
            selected,
            // A03 006e and 2L9.A1b use total and limit in that order.
            subtitle: 0x7f10_01cb,
            total,
            // A03 00a2..00b2 selects the color before resolving the theme.
            color: if over { 0x7f06_01b4 } else { 0x7f06_085e },
            add_enabled: !over && selected != 0,
        })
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
    #[test]
    fn projection_filters_before_deduplication_and_keeps_adapter_order() {
        let mut p = StickerPicker::default();
        for (key, code) in [(1, 3), (2, 4), (3, 77), (4, 18)] {
            p.toggle(key, code);
        }
        let rows = [
            PickerRow {
                key: 1,
                section: PickerSection::Named("starred"),
                id: "private-a",
            },
            PickerRow {
                key: 3,
                section: PickerSection::Other,
                id: "private-b",
            },
            PickerRow {
                key: 1,
                section: PickerSection::Named("recent"),
                id: "private-a",
            },
            PickerRow {
                key: 2,
                section: PickerSection::Named("starred"),
                id: "private-b",
            },
        ];
        let snapshot = p.selection(rows, 77);
        assert_eq!(snapshot.ids, ["private-b", "private-a"]);
        assert_eq!(snapshot.title(true), PickerTitle::Quantity(4));
        assert_eq!(snapshot.title(true).resource(), Some(0x7f10_01cd));
        assert_eq!(p.selection(rows, 78).ids, ["private-a", "private-b"]);
        assert!(!format!("{rows:?}{snapshot:?}").contains("private-"));
    }
    #[test]
    fn filtered_grid_and_empty_map_have_different_titles() {
        let mut p = StickerPicker::default();
        p.toggle(6, 3);
        let hidden = p.selection([], 0);
        assert!(hidden.ids.is_empty());
        assert_eq!(hidden.title(true), PickerTitle::Quantity(1));
        p.toggle(6, 4);
        let empty = p.selection([], 0);
        assert_eq!(empty.title(true).resource(), Some(0x7f12_57b9));
        assert_eq!(empty.title(false), PickerTitle::Clear);
        assert_eq!(empty.title(false).resource(), None);
    }
    #[test]
    fn custom_pack_reselection_moves_to_end_and_redacts_keys() {
        let mut p = CustomPackPicker::default();
        assert_eq!(p.toggle(12345), 1);
        assert_eq!(p.toggle(98), 2);
        assert_eq!(p.toggle(12345), 1);
        assert_eq!(p.cell(12345), PickerCell::custom(false));
        p.toggle(12345);
        assert_eq!(p.selected(), [98, 12345]);
        assert_eq!(p.cell(12345), PickerCell::custom(true));
        assert!(!format!("{p:?}").contains("12345"));
    }
    #[test]
    fn custom_pack_title_counts_new_items_and_subtitle_counts_both() {
        let mut p = CustomPackPicker::default();
        assert_eq!(p.toolbar(None), None);
        assert_eq!(
            p.toolbar(Some(59)),
            Some(CustomPackToolbar {
                title: 0x7f12_175f,
                selected: 0,
                subtitle: 0x7f10_01cb,
                total: 59,
                color: 0x7f06_085e,
                add_enabled: false
            })
        );
        p.toggle(7);
        let full = p.toolbar(Some(59)).unwrap();
        assert_eq!(
            (
                full.title,
                full.selected,
                full.total,
                full.color,
                full.add_enabled
            ),
            (0x7f10_01cd, 1, 60, 0x7f06_085e, true)
        );
        p.toggle(8);
        let over = p.toolbar(Some(59)).unwrap();
        assert_eq!(
            (over.selected, over.total, over.color, over.add_enabled),
            (2, 61, 0x7f06_01b4, false)
        );
        assert!(p.cell(8).selected);
        p.toggle(7);
        assert_eq!(p.toolbar(Some(59)), Some(full));
        assert!(!p.toolbar(Some(usize::MAX)).unwrap().add_enabled);
    }
}
