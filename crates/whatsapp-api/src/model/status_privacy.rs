//! Offline initial layout selection for the Android status privacy screen.

/// Offline status composer audience decisions.
pub mod composer;
/// Offline status audience job sequencing.
pub mod coordinator;
/// Local status distribution preference decoding and update previews.
pub mod preferences;
/// Offline validation of cached audience evidence.
pub mod reuse;

/// Manifest activity used to select the parent theme.
pub const ACTIVITY: &str = "com.whatsapp.status.audienceselector.StatusPrivacyActivity";

/// Observed branch inputs to StatusPrivacyActivity.onCreate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Branch {
    /// LX/0c7.A0I returned true. The integer is not read on this branch.
    Dynamic,
    /// A0I returned false. The value is LX/00E.A0a(0x5c75).
    Configured(i32),
}

/// Compiled controls in the selected options layout, before dynamic inflation.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Controls {
    /// Empty group that will receive children later.
    Group(u32),
    /// Three direct RadioButton IDs.
    Radios([u32; 3]),
    /// Three deferred ViewStub IDs.
    Stubs([u32; 3]),
}

/// Initial static resources. No audience or account state is changed.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct Preview {
    /// Activity content layout.
    pub root: u32,
    /// Localized action bar title.
    pub title: String,
    /// Options ViewStub.
    pub stub: u32,
    /// Layout inflated into the options stub.
    pub layout: u32,
    /// Initial child IDs in document order.
    pub controls: Controls,
}

impl Branch {
    /// Select the initial layout and resolve its title.
    pub fn preview(self, text: impl FnOnce(u32) -> Option<String>) -> Option<Preview> {
        // Android 2.26.43.72 StatusPrivacyActivity.onCreate 013a..016c,
        // 01f6..021c. Child IDs from res/j4a.xml, j4b.xml and j4c.xml.
        let (layout, controls) = match self {
            Self::Dynamic => (0x7f0e14a3, Controls::Group(0x7f0b0c57)),
            Self::Configured(n) if n > 0 => (
                0x7f0e14a5,
                Controls::Stubs([0x7f0b2625, 0x7f0b15e4, 0x7f0b1cff]),
            ),
            Self::Configured(_) => (
                0x7f0e14a4,
                Controls::Radios([0x7f0b2620, 0x7f0b2621, 0x7f0b2898]),
            ),
        };
        // StatusPrivacyActivity.onCreate 002e..0054 and 013a..014c.
        Some(Preview {
            root: 0x7f0e149d,
            title: text(0x7f12479c)?,
            stub: 0x7f0b350b,
            layout,
            controls,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_branch_and_separate_dynamic_path() {
        for (branch, id) in [
            (Branch::Dynamic, 0x7f0e14a3),
            (Branch::Configured(-1), 0x7f0e14a4),
            (Branch::Configured(0), 0x7f0e14a4),
            (Branch::Configured(1), 0x7f0e14a5),
        ] {
            let preview = branch
                .preview(|key| (key == 0x7f12479c).then(String::new))
                .unwrap();
            assert_eq!(preview.layout, id);
            assert!(branch.preview(|_| None).is_none());
        }
    }
}

/// Explicit true predicates for a fresh dynamic group. The numeric keys
/// identify Android 2.26.43.72 configuration reads, not default settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flag {
    /// LX/8Za.A0C inverts 0x6901 when LX/0c7.A0I is true.
    Single,
    /// StatusPrivacyActivity.onCreate reads 0x62f2 for both secondary rows.
    AlternatePair,
    /// LX/8Za.A0B delegates to LX/0c7.A0G (0x6c7d).
    AlternateSingle,
    /// StatusPrivacyActivity.onCreate 050c reads 0x8956.
    Footer,
    /// LX/0c7.A0C reads LX/1Z5.A0D and suppresses the footer.
    SuppressFooter,
    /// LX/1Z5.A0E selects the replacement label at 0560.
    AlternateFooter,
    /// LX/0c7.A0D requires 0x3685.
    Extra,
    /// LX/0c7.A0D requires 0x5c75 equal to four.
    ModeFour,
    /// LX/0c7.A0D requires 0x7f88.
    ExtraEnabled,
    /// LX/0bd.A0F also enables the saved mode set with 0x703b.
    StoredModes,
    /// LX/7mX.A00 in StatusEmptyAudienceGuard.A02 and A03.
    AudienceValidation,
    /// LX/7mX.A01 in StatusEmptyAudienceGuard.A02.
    EarlyValidation,
    /// StatusEmptyAudienceGuard.A00 tests 0xa33 for resolved empty results.
    BlockEmpty,
}

impl std::str::FromStr for Flag {
    type Err = &'static str;
    fn from_str(key: &str) -> Result<Self, Self::Err> {
        Ok(match key {
            "6901" => Self::Single,
            "62f2" => Self::AlternatePair,
            "6c7d" => Self::AlternateSingle,
            "8956" => Self::Footer,
            "A0D" => Self::SuppressFooter,
            "A0E" => Self::AlternateFooter,
            "3685" => Self::Extra,
            "5c75=4" => Self::ModeFour,
            "7f88" => Self::ExtraEnabled,
            "703b" => Self::StoredModes,
            "878b" => Self::AudienceValidation,
            "8ef4" => Self::EarlyValidation,
            "a33" => Self::BlockEmpty,
            _ => return Err("unknown status privacy predicate"),
        })
    }
}

/// One inflation in final visual order, with static labels only.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct Row {
    /// Compiled layout ID.
    pub layout: u32,
    /// Initial text resource IDs in XML order after explicit replacements.
    pub labels: Vec<u32>,
    /// Resolved strings in the same order.
    pub text: Vec<String>,
}

/// Preview a newly created dynamic group using a stable configuration snapshot.
/// Missing translations fail the entire preview with the first missing ID.
pub fn dynamic_rows(
    flags: &[Flag],
    mut get: impl FnMut(u32) -> Option<String>,
) -> Result<Vec<Row>, u32> {
    let mut rows = Vec::new();
    let mut add = |layout, labels: &[u32]| -> Result<(), u32> {
        let text = labels
            .iter()
            .map(|&key| get(key).ok_or(key))
            .collect::<Result<_, _>>()?;
        rows.push(Row {
            layout,
            labels: labels.to_vec(),
            text,
        });
        Ok(())
    };
    // 2.26.43.72 StatusPrivacyActivity.onCreate 02e6..035c and
    // 08b4..08e6. android:text from res/jkm,jkn,jk7,jkz,jk0,jk3,jk4.xml.
    if flags.contains(&Flag::Single) {
        add(
            if flags.contains(&Flag::AlternateSingle) {
                0x7f0e11b1
            } else {
                0x7f0e11b2
            },
            &[0x7f1241a0],
        )?;
    } else {
        let alt = flags.contains(&Flag::AlternatePair);
        add(0x7f0e11c6, &[0x7f1241a0])?;
        add(if alt { 0x7f0e11bf } else { 0x7f0e11be }, &[0x7f12419b])?;
        add(if alt { 0x7f0e11c3 } else { 0x7f0e11c2 }, &[0x7f124199])?;
    }
    // 05d2..0712 and 0896: insert res/jk1.xml before A07 when present.
    if [Flag::Extra, Flag::ModeFour, Flag::ExtraEnabled]
        .iter()
        .all(|f| flags.contains(f))
    {
        add(0x7f0e11c0, &[0x7f12419e, 0x7f12419f])?;
    }
    // 04f8..05b8: res/jk8.xml, with a possible replacement at view 0x7f0b2e36.
    if flags.contains(&Flag::Footer) && !flags.contains(&Flag::SuppressFooter) {
        add(
            0x7f0e11c7,
            &[if flags.contains(&Flag::AlternateFooter) {
                0x7f1247a8
            } else {
                0x7f1247a7
            }],
        )?;
    }
    Ok(rows)
}

/// Apply saved-list callbacks in arrival order to a fresh dynamic group.
/// Numeric handles stand in for opaque list keys. None denotes a built-in row.
/// Only layout and position are modeled. No audience content is read.
pub fn audience_rows(
    flags: &[Flag],
    updates: &[u32],
    get: impl FnMut(u32) -> Option<String>,
) -> Result<Vec<(Option<u32>, Row)>, u32> {
    let mut rows: Vec<_> = dynamic_rows(flags, get)?
        .into_iter()
        .map(|row| (None, row))
        .collect();
    // Android 2.26.43.72 LX/8Za.A0G 00fe..013e: A0C selects A06
    // (11c0) or A07 (11c7). A missing anchor means append.
    let anchor = if flags.contains(&Flag::SuppressFooter) {
        0x7f0e11c0
    } else {
        0x7f0e11c7
    };
    let at = rows
        .iter()
        .position(|(_, row)| row.layout == anchor)
        .unwrap_or(rows.len());
    // A0G 0058..0082 uses A0B for the check-view vs radio layout.
    let layout = if flags.contains(&Flag::AlternateSingle) {
        0x7f0e11ba
    } else {
        0x7f0e11bb
    };
    // A0G 001a..0038 removes the old child by A02 before insertion.
    // Last occurrences in forward order give exactly that final order.
    let mut seen = std::collections::HashSet::new();
    let mut saved: Vec<_> = updates
        .iter()
        .rev()
        .copied()
        .filter(|id| seen.insert(*id))
        .map(|id| {
            (
                Some(id),
                Row {
                    layout,
                    labels: vec![],
                    text: vec![],
                },
            )
        })
        .collect();
    saved.reverse();
    rows.splice(at..at, saved);
    Ok(rows)
}

#[cfg(test)]
mod row_tests {
    use super::*;
    #[test]
    fn saved_list_replacements_follow_the_selected_anchor() {
        use Flag::*;
        for mask in 0..16 {
            let mut flags = vec![Single];
            for (bit, options) in [
                (1, &[Footer][..]),
                (2, &[SuppressFooter]),
                (4, &[Extra, ModeFour, ExtraEnabled]),
                (8, &[AlternateSingle]),
            ] {
                if mask & bit != 0 {
                    flags.extend_from_slice(options);
                }
            }
            let mut expected = vec![(
                None,
                if mask & 8 != 0 {
                    0x7f0e11b1
                } else {
                    0x7f0e11b2
                },
            )];
            let extra = (None, 0x7f0e11c0);
            if mask & 4 != 0 && mask & 2 == 0 {
                expected.push(extra);
            }
            for id in [2, 1] {
                expected.push((
                    Some(id),
                    if mask & 8 != 0 {
                        0x7f0e11ba
                    } else {
                        0x7f0e11bb
                    },
                ));
            }
            if mask & 4 != 0 && mask & 2 != 0 {
                expected.push(extra);
            }
            if mask & 3 == 1 {
                expected.push((None, 0x7f0e11c7));
            }
            let rows = audience_rows(&flags, &[1, 2, 1], |_| Some(String::new())).unwrap();
            assert_eq!(
                rows.into_iter()
                    .map(|(id, row)| (id, row.layout))
                    .collect::<Vec<_>>(),
                expected
            );
        }
        assert_eq!(audience_rows(&[], &[1], |_| None), Err(0x7f1241a0));
    }
    #[test]
    fn complete_predicate_matrix() {
        let keys = [
            "6901", "62f2", "6c7d", "8956", "A0D", "A0E", "3685", "5c75=4", "7f88",
        ];
        for mask in 0..512 {
            let flags = keys
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, k)| k.parse().unwrap())
                .collect::<Vec<_>>();
            let rows = dynamic_rows(&flags, |k| Some(k.to_string())).unwrap();
            let extra = mask & 448 == 448;
            let footer = mask & 24 == 8;
            let count = if mask & 1 == 1 { 1 } else { 3 };
            assert_eq!(rows.len(), count + usize::from(extra) + usize::from(footer));
            if count == 1 {
                assert_eq!(
                    rows[0].layout,
                    if mask & 4 == 0 {
                        0x7f0e11b2
                    } else {
                        0x7f0e11b1
                    }
                );
            } else {
                assert_eq!(rows[1].layout, 0x7f0e11be + ((mask >> 1) & 1));
                assert_eq!(rows[2].layout, 0x7f0e11c2 + ((mask >> 1) & 1));
            }
            if extra {
                assert_eq!(rows[count].layout, 0x7f0e11c0);
            }
            if footer {
                assert_eq!(
                    rows.last().unwrap().labels,
                    [0x7f1247a7 + ((mask >> 5) & 1)]
                );
            }
        }
        assert_eq!(dynamic_rows(&[], |_| None), Err(0x7f1241a0));
        assert!("unknown".parse::<Flag>().is_err());
    }
}

/// Synthetic list fields read by Android 2.26.43.72 LX/8Za.A0G and A05.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedList {
    /// LX/8DN.A04, the stored title.
    pub title: String,
    /// LX/8DN.A01, the emoji label and its accessibility description.
    pub emoji: String,
    /// Whether LX/8DN.A02 equals close_friends.
    pub close_friends: bool,
    /// LX/8DN.A06, which bypasses the default title.
    pub use_stored_title: bool,
    /// LX/8DN.A08 before the screen's selection checks.
    pub selected: bool,
    /// Size of LX/8DN.A01() in the Java signed integer range.
    pub members: u32,
}

/// Snapshot at the point the row is bound.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BindingState {
    /// LX/8Za.A00, separate from the configuration predicate 5c75.
    pub mode: i32,
    /// LX/8Za.A09.isChecked(), false for an absent control.
    pub other_checked: bool,
    /// LX/82M.A0C, controls the nonempty count suffix.
    pub suffix: bool,
}

/// Initial values supplied to the saved list controls.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct Binding {
    /// Checked state of the radio button or selection check view.
    pub checked: bool,
    /// Display name.
    pub title: String,
    /// Emoji text also used as the content description.
    pub emoji: String,
    /// Localized count or empty prompt.
    pub detail: String,
}

impl SavedList {
    /// Bind one row. The quantity callback returns a formatted plural.
    /// Errors identify the unavailable resource, including invalid count inputs.
    pub fn bind(
        &self,
        state: &BindingState,
        flags: &[Flag],
        mut get: impl FnMut(u32) -> Option<String>,
        mut quantity: impl FnMut(u32, i32) -> Option<String>,
    ) -> Result<Binding, u32> {
        // LX/8Za.A0G 0084..00a4,015c..0174 and LX/1Xl.A1Y (returns true).
        let checked = self.selected
            && !state.other_checked
            && (flags.contains(&Flag::AlternateSingle) || state.mode == 4);
        // LX/8Za.A05 delegates title selection to LX/88F.A01 and LX/6oe.A1Z.
        let title = if self.close_friends && !self.use_stored_title {
            get(0x7f1246da).ok_or(0x7f1246da_u32)?
        } else {
            self.title.clone()
        };
        // LX/82M.A00 returns early for zero. LX/1Xl.A0x appends separator then suffix.
        let detail = if self.members == 0 {
            get(0x7f124735).ok_or(0x7f124735_u32)?
        } else {
            let id = 0x7f1002d5;
            let n = i32::try_from(self.members).map_err(|_| id)?;
            let mut text = quantity(id, n).ok_or(id)?;
            if state.suffix {
                text.push_str(" • ");
                text.push_str(&get(0x7f1257b9).ok_or(0x7f1257b9_u32)?);
            }
            text
        };
        Ok(Binding {
            checked,
            title,
            emoji: self.emoji.clone(),
            detail,
        })
    }
}

#[cfg(test)]
mod binding_tests {
    use super::*;
    #[test]
    fn saved_selection_and_labels() {
        for mask in 0..128 {
            let bit = |n: i32| mask & n != 0;
            let state = BindingState {
                mode: if bit(1) { 4 } else { 3 },
                other_checked: bit(2),
                suffix: bit(4),
            };
            let mut list = SavedList {
                title: "Friends".into(),
                emoji: "🫶".into(),
                close_friends: bit(8),
                use_stored_title: bit(16),
                selected: bit(32),
                members: 2,
            };
            let flags = if bit(64) {
                &[Flag::AlternateSingle][..]
            } else {
                &[]
            };
            let get = |key| {
                Some(
                    match key {
                        0x7f1246da => "default",
                        0x7f124735 => "empty",
                        0x7f1257b9 => "extra",
                        _ => panic!(),
                    }
                    .to_owned(),
                )
            };
            let b = list
                .bind(&state, flags, get, |key, n| {
                    assert_eq!((key, n), (0x7f1002d5, 2));
                    Some("two".into())
                })
                .unwrap();
            assert_eq!(b.checked, matches!(mask & 99, 33 | 96 | 97));
            assert_eq!(b.title, if mask & 24 == 8 { "default" } else { "Friends" });
            assert_eq!(b.detail, if bit(4) { "two • extra" } else { "two" });
            assert_eq!(b.emoji, "🫶");
            list.members = 0;
            assert_eq!(
                list.bind(&state, flags, get, |_, _| panic!())
                    .unwrap()
                    .detail,
                "empty"
            );
            list.members = u32::MAX;
            assert_eq!(
                list.bind(&state, flags, get, |_, _| panic!()),
                Err(0x7f1002d5)
            );
        }
    }
}

/// Ordered callbacks for a present dynamic group, Android 2.26.43.72 LX/8Za.
/// Refresh supplies a non-null LX/8DO, independent of the initial row values.
#[derive(Debug, serde::Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum SelectionStep {
    /// A09 clears all controls and the A0J latch.
    Clear,
    /// A0D restores the main option after clearing.
    Restore,
    /// Cci selects A09 when present and sets A0J.
    Extra,
    /// A0F with a null model reads the cached distribution and clears saved rows.
    Load {
        /// LX/0bd.A04 reads status_distribution with default zero.
        #[serde(default)]
        status_distribution: i32,
        /// Optional later A0A result for the three-row layout only.
        counts: Option<LoadedCounts>,
    },
    /// A0F projects a fresh model onto the controls.
    Refresh {
        /// A07 set in iteration order.
        modes: Vec<i32>,
        /// A05 list keys with A08 true in model order, including unmounted keys.
        selected: Vec<u32>,
    },
}

/// Checked built-in control, named by its LX/8Za field to avoid guessing labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum CheckedControl {
    /// Main radio in the three-row group.
    A0c,
    /// Mode one in the three-row group.
    A0S,
    /// Mode two in the three-row group.
    A0V,
    /// Single radio.
    A08,
    /// Single selection check view.
    A0F,
    /// Extra radio.
    A09,
}

/// Checked controls after one callback. A0J and the visible radio can differ.
#[derive(Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct Selection {
    /// Checked built-in if present.
    pub builtin: Option<CheckedControl>,
    /// Checked mounted list handles in selection order.
    pub saved: Vec<u32>,
    /// LX/8Za.A0J, preserved across A0F refreshes.
    pub extra_latched: bool,
}

/// Replay dynamic callbacks after inflation. Initial A09 checked state does
/// not imply A0J. Supply the latch explicitly. The result excludes submissions.
pub fn selection_history(
    flags: &[Flag],
    mounted: &[u32],
    initial_latch: bool,
    steps: &[SelectionStep],
) -> Vec<Selection> {
    use CheckedControl::*;
    use std::collections::HashSet;
    let mounted: HashSet<_> = mounted.iter().copied().collect();
    let single = flags.contains(&Flag::Single);
    let check = flags.contains(&Flag::AlternateSingle);
    let main = match (single, check) {
        (false, _) => A0c,
        (true, true) => A0F,
        (true, false) => A08,
    };
    let extra = [Flag::Extra, Flag::ModeFour, Flag::ExtraEnabled]
        .iter()
        .all(|f| flags.contains(f));
    let mut latch = initial_latch;
    steps
        .iter()
        .map(|step| {
            // LX/8Za.A09 clears saved and built-in controls before each operation.
            let mut next = Selection::default();
            match step {
                SelectionStep::Clear => {}
                SelectionStep::Restore => next.builtin = Some(main),
                SelectionStep::Extra => next.extra_latched = true,
                SelectionStep::Refresh { .. } | SelectionStep::Load { .. } if latch => {
                    next.extra_latched = true
                }
                SelectionStep::Load {
                    status_distribution,
                    ..
                } => {
                    // LX/8Za.A0F 003a..00f6 bypasses the multiple-check
                    // loop for null. 0162 and 0210 address A08 alone,
                    // whereas 022a..0246 addresses both A08 and A0F.
                    next.builtin = match *status_distribution {
                        1 if !single => Some(A0S),
                        2 if !single => Some(A0V),
                        0..=3 => Some(main),
                        _ if single && check => None,
                        _ => Some(main),
                    };
                }
                SelectionStep::Refresh { modes, selected } if check => {
                    // A0F 003e..00e6 checks A0F for any non-four mode, then
                    // walks all A08 entries even with an empty mode set.
                    if single && modes.iter().any(|m| *m != 4) {
                        next.builtin = Some(A0F);
                    }
                    let mut seen = HashSet::new();
                    next.saved.extend(
                        selected
                            .iter()
                            .copied()
                            .filter(|id| mounted.contains(id) && seen.insert(*id)),
                    );
                }
                SelectionStep::Refresh { modes, selected } => {
                    // LX/8DO.A01 via LX/07Z.A0n takes the first mode or three.
                    // A0F 0172..0214 stops at the first selected entry even if
                    // its view is missing. A04 maps modes one and two separately.
                    match modes.first().copied().unwrap_or(3) {
                        4 if !selected.is_empty() => {
                            if mounted.contains(&selected[0]) {
                                next.saved.push(selected[0]);
                            }
                        }
                        1 if !single => next.builtin = Some(A0S),
                        2 if !single => next.builtin = Some(A0V),
                        _ => next.builtin = Some(main),
                    }
                }
            }
            // A0F 02bc invokes Cci again if A0J was true before clearing.
            if next.extra_latched && extra {
                next.builtin = Some(A09);
            }
            latch = next.extra_latched;
            next
        })
        .collect()
}

#[cfg(test)]
mod selection_tests {
    use super::{
        CheckedControl::*,
        Flag::*,
        SelectionStep::{Clear, Refresh, Restore},
        *,
    };
    fn update(modes: &[i32], selected: &[u32]) -> SelectionStep {
        Refresh {
            modes: modes.to_vec(),
            selected: selected.to_vec(),
        }
    }
    #[test]
    fn refresh_distinguishes_missing_and_unselected() {
        let steps = [
            update(&[4, 1], &[9, 2]),
            update(&[4], &[]),
            update(&[4], &[2, 1]),
            update(&[1, 4], &[2]),
            update(&[2], &[]),
            update(&[], &[]),
            update(&[0], &[]),
            update(&[99], &[]),
        ];
        let r = selection_history(&[], &[1, 2], false, &steps);
        assert_eq!(
            r.iter().map(|s| s.builtin).collect::<Vec<_>>(),
            [
                None,
                Some(A0c),
                None,
                Some(A0S),
                Some(A0V),
                Some(A0c),
                Some(A0c),
                Some(A0c)
            ]
        );
        assert!(r[0].saved.is_empty());
        assert_eq!(r[2].saved, [2]);
        let r = selection_history(&[Single], &[1, 2], false, &steps);
        assert_eq!(r[1].builtin, Some(A08));
        assert_eq!(r[3].builtin, Some(A08));
    }
    #[test]
    fn multiple_checks_and_latch() {
        let steps = [
            update(&[4, 2], &[2, 9, 1, 2]),
            SelectionStep::Extra,
            update(&[4], &[1]),
            Clear,
            update(&[], &[2]),
            Restore,
        ];
        let r = selection_history(
            &[Single, AlternateSingle, Extra, ModeFour, ExtraEnabled],
            &[1, 2],
            false,
            &steps,
        );
        assert_eq!(r[0].builtin, Some(A0F));
        assert_eq!(r[0].saved, [2, 1]);
        assert_eq!(r[1], r[2]);
        assert_eq!(r[2].builtin, Some(A09));
        assert!(r[2].saved.is_empty());
        assert_eq!(r[3], Selection::default());
        assert_eq!(r[4].builtin, None);
        assert_eq!(r[4].saved, [2]);
        assert_eq!(r[5].builtin, Some(A0F));
        let r = selection_history(&[], &[1], true, &steps);
        assert!(r[0].extra_latched);
        assert_eq!(r[0].builtin, None);
        assert_eq!(r[5].builtin, Some(A0c));
    }
}

/// LX/8DO list sizes and secondary mode for a non-null refresh.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RefreshCounts {
    /// A04.size(), consumed by mode one.
    pub included: u32,
    /// A06.size(), consumed by mode two.
    pub excluded: u32,
    /// A00, used when no ordinary mode is available.
    pub fallback_mode: i32,
}

/// Text and image assignments made during a dynamic privacy refresh.
#[derive(Debug, serde::Serialize, PartialEq, Eq)]
#[serde(tag = "target", rename_all = "snake_case")]
pub enum RefreshLabels {
    /// The ordinary three-row layout receives two count labels.
    Pair {
        /// A0a, Only share with.
        included: String,
        /// A0W, My contacts except.
        excluded: String,
    },
    /// A0E updates the single main option.
    Main {
        /// Normalized LX/8Za.A01.
        mode: i32,
        /// A0E title text.
        title: String,
        /// A0D subtitle text.
        detail: String,
        /// A0C compiled drawable resource.
        icon: u32,
    },
    /// A0E's optional views are absent in the three-row layout.
    NoViews,
}

impl RefreshCounts {
    /// Project Android 2.26.43.72 LX/8Za.A0F text and image writes.
    /// The quantity callback formats a plural. Errors identify a resource
    /// that could not be bound, including counts beyond Java List.size().
    pub fn labels(
        &self,
        flags: &[Flag],
        modes: &[i32],
        suffix: bool,
        mut get: impl FnMut(u32) -> Option<String>,
        mut quantity: impl FnMut(u32, i32) -> Option<String>,
    ) -> Result<RefreshLabels, u32> {
        let single = flags.contains(&Flag::Single);
        let alternate = flags.contains(&Flag::AlternateSingle);
        if alternate && !single {
            return Ok(RefreshLabels::NoViews);
        }
        let mut text = |key| get(key).ok_or(key);
        // LX/8Za.A0A and A0E pass A04 then A06 to LX/82M.A01.
        // Unlike A00 this always formats zero as a plural.
        let mut count = |include: bool| {
            let (id, n) = if include {
                (0x7f1002d6_u32, self.included)
            } else {
                (0x7f1002d7, self.excluded)
            };
            let mut value = quantity(id, i32::try_from(n).map_err(|_| id)?).ok_or(id)?;
            if suffix {
                value.push_str(" • ");
                value.push_str(&text(0x7f1257b9)?);
            }
            Ok::<_, u32>(value)
        };
        if !single {
            return Ok(RefreshLabels::Pair {
                included: count(true)?,
                excluded: count(false)?,
            });
        }
        // A0F 0266..02ce skips mode 4 for SelectionCheckView. Radio
        // uses A01() (empty -> 3), substituting A00 for mode 4 only.
        let chosen = if alternate {
            modes
                .iter()
                .copied()
                .find(|m| *m != 4)
                .unwrap_or(self.fallback_mode)
        } else {
            match modes.first().copied().unwrap_or(3) {
                4 => self.fallback_mode,
                m => m,
            }
        };
        // LX/8Za.A0E 0000..00cc normalizes all other values to zero.
        let (mode, title, icon, detail) = match chosen {
            1 => (1, 0x7f124199, 0x7f080f40, count(true)?),
            2 => (2, 0x7f12419b, 0x7f080732, count(false)?),
            _ => (0, 0x7f1241a0, 0x7f080e08, text(0x7f1257b9)?),
        };
        Ok(RefreshLabels::Main {
            mode,
            title: text(title)?,
            detail,
            icon,
        })
    }
}

#[cfg(test)]
mod refresh_tests {
    use super::*;
    #[test]
    fn refresh_uses_the_visible_mode_and_preserves_zero() {
        let mut c = RefreshCounts {
            included: 0,
            excluded: 2,
            fallback_mode: 2,
        };
        let get = |k| {
            Some(
                match k {
                    0x7f1257b9 => "Edit",
                    0x7f124199 => "Only",
                    0x7f12419b => "Except",
                    0x7f1241a0 => "All",
                    _ => panic!(),
                }
                .to_owned(),
            )
        };
        let qty = |k, n| match (k, n) {
            (0x7f1002d6, 0) => Some("zero".into()),
            (0x7f1002d7, 2) => Some("two".into()),
            _ => panic!(),
        };
        let radio = [Flag::Single];
        let check = [Flag::Single, Flag::AlternateSingle];
        assert_eq!(
            c.labels(&[], &[], true, get, qty),
            Ok(RefreshLabels::Pair {
                included: "zero • Edit".into(),
                excluded: "two • Edit".into()
            })
        );
        assert_eq!(
            c.labels(&check[1..], &[1], true, |_| panic!(), |_, _| panic!()),
            Ok(RefreshLabels::NoViews)
        );
        for (flags, modes, expected) in [
            (&radio[..], &[4, 1][..], 2),
            (&check, &[4, 1], 1),
            (&check, &[4], 2),
            (&radio, &[], 0),
            (&check, &[], 2),
            (&radio, &[1, 2], 1),
            (&check, &[99, 2], 0),
        ] {
            let (title, detail, icon) = match expected {
                1 => ("Only", "zero", 0x7f080f40),
                2 => ("Except", "two", 0x7f080732),
                _ => ("All", "Edit", 0x7f080e08),
            };
            assert_eq!(
                c.labels(flags, modes, false, get, qty),
                Ok(RefreshLabels::Main {
                    mode: expected,
                    title: title.into(),
                    detail: detail.into(),
                    icon
                })
            );
        }
        c.included = u32::MAX;
        assert_eq!(c.labels(&radio, &[1], false, get, qty), Err(0x7f1002d6));
        assert_eq!(c.labels(&radio, &[2], true, |_| None, qty), Err(0x7f1257b9));
    }
}

/// Sizes eventually delivered by LX/8bd.run case 42 after a null-model load.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoadedCounts {
    /// LX/8DO.A04.size().
    pub included: u32,
    /// LX/8DO.A06.size().
    pub excluded: u32,
}

/// Label timing during the initial dynamic load, independent of checkmarks.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "timing", rename_all = "snake_case")]
pub enum LoadLabels {
    /// LX/8Za.A0E runs with zero sizes on the single row.
    Immediate {
        /// The main title, detail and icon.
        labels: RefreshLabels,
    },
    /// LX/8Za.A07 schedules a separate A0A completion.
    Deferred {
        /// Absent until both sizes are supplied.
        completion: Option<RefreshLabels>,
    },
}

/// Project a null-model callback. Single-row layouts always use immediate
/// zero counts. Other layouts can preview a later result using supplied sizes.
pub fn load_labels(
    flags: &[Flag],
    status_distribution: i32,
    counts: Option<&LoadedCounts>,
    suffix: bool,
    get: impl FnMut(u32) -> Option<String>,
    quantity: impl FnMut(u32, i32) -> Option<String>,
) -> Result<LoadLabels, u32> {
    if flags.contains(&Flag::Single) {
        // LX/8Za.A0F 0146..015e, 02b6: mode four becomes zero,
        // all other modes reach A0E unchanged. No model sizes are read.
        let zero = RefreshCounts {
            included: 0,
            excluded: 0,
            fallback_mode: 0,
        };
        return Ok(LoadLabels::Immediate {
            labels: zero.labels(
                &[Flag::Single],
                &[status_distribution],
                suffix,
                get,
                quantity,
            )?,
        });
    }
    // A07 -> LX/8bP.run case 24 -> LX/8bd.run case 42 -> A0A.
    // The deferred writer always addresses the pair, regardless of A0B.
    let completion = counts
        .map(|c| {
            RefreshCounts {
                included: c.included,
                excluded: c.excluded,
                fallback_mode: 0,
            }
            .labels(&[], &[], suffix, get, quantity)
        })
        .transpose()?;
    Ok(LoadLabels::Deferred { completion })
}

#[cfg(test)]
mod load_tests {
    use super::*;
    #[test]
    fn null_model_checks_and_label_timing() {
        for mode in [-1, 0, 1, 2, 3, 4, 5] {
            let steps = [SelectionStep::Load {
                status_distribution: mode,
                counts: None,
            }];
            for mask in 0..4 {
                let mut flags = Vec::new();
                if mask & 1 != 0 {
                    flags.push(Flag::Single);
                }
                if mask & 2 != 0 {
                    flags.push(Flag::AlternateSingle);
                }
                let r = selection_history(&flags, &[1], false, &steps);
                use CheckedControl::*;
                let expected = match mask {
                    0 | 2 => Some(match mode {
                        1 => A0S,
                        2 => A0V,
                        _ => A0c,
                    }),
                    1 => Some(A08),
                    _ => (0..=3).contains(&mode).then_some(A0F),
                };
                assert_eq!(r[0].builtin, expected);
                assert!(r[0].saved.is_empty());
                let labels = load_labels(
                    &flags,
                    mode,
                    None,
                    false,
                    |_| Some("text".into()),
                    |_, n| Some(n.to_string()),
                )
                .unwrap();
                if mask & 1 == 0 {
                    assert_eq!(labels, LoadLabels::Deferred { completion: None });
                } else {
                    let LoadLabels::Immediate {
                        labels:
                            RefreshLabels::Main {
                                mode: m, detail, ..
                            },
                    } = labels
                    else {
                        panic!()
                    };
                    assert_eq!(m, if matches!(mode, 1 | 2) { mode } else { 0 });
                    assert_eq!(detail, if m == 0 { "text" } else { "0" });
                }
            }
        }
    }
    #[test]
    fn deferred_pair_and_preserved_extra() {
        let c = LoadedCounts {
            included: 1,
            excluded: 12,
        };
        let r = load_labels(
            &[Flag::AlternateSingle],
            4,
            Some(&c),
            true,
            |_| Some("edit".into()),
            |_, n| Some(n.to_string()),
        )
        .unwrap();
        assert_eq!(
            r,
            LoadLabels::Deferred {
                completion: Some(RefreshLabels::Pair {
                    included: "1 • edit".into(),
                    excluded: "12 • edit".into()
                })
            }
        );
        let r = selection_history(
            &[Flag::Extra, Flag::ExtraEnabled, Flag::ModeFour],
            &[],
            true,
            &[SelectionStep::Load {
                status_distribution: 1,
                counts: None,
            }],
        );
        assert_eq!(r[0].builtin, Some(CheckedControl::A09));
        assert!(r[0].extra_latched);
    }
}
