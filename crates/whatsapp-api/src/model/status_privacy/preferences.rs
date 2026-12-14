//! Android 2.26.43.72 LX/0bd. All values are supplied by the caller.
use super::Flag;
use std::collections::HashSet;

/// Synthetic preference values. No Android storage is opened.
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Preferences {
    /// LX/0bd.A04, also the null-model loading mode.
    pub status_distribution: i32,
    /// LX/0bd.A03, fallback title when mode four is selected.
    pub previous_my_contacts_status_distribution: i32,
    /// LX/0bd.A0F comma-separated mode set.
    pub status_distribution_modes: Option<String>,
    /// LX/0bd.A0E least to most recently used modes.
    pub status_distribution_mode_usage_order: Option<String>,
}

// LX/0Fv.A01 combines Java isWhitespace and isSpaceChar. Compared with
// Unicode White_Space this adds the four separators and excludes NEL.
pub(super) fn space(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || matches!(c, '\u{1c}'..='\u{1f}')
}

// LX/0Cf.A0R trims each item. LX/0Cd.A06/A07 parse signed base ten via
// Character.digit(char,10). Narrow after parsing to reject integer overflow.
fn ordered(raw: &str) -> Vec<i32> {
    let mut seen = HashSet::new();
    raw.split(',')
        .filter_map(|part| crate::transport::mex::java_decimal_long(part.trim_matches(space)))
        .filter_map(|n| i32::try_from(n).ok())
        .filter(|n| seen.insert(*n))
        .collect()
}

fn stores_set(flags: &[Flag]) -> bool {
    flags.contains(&Flag::AlternateSingle) || flags.contains(&Flag::StoredModes)
}

impl Preferences {
    /// Preview LX/0bd.A0L's local mode writes, leaving the source snapshot intact.
    /// Input represents A07 in iteration order. Contact lists and notifications
    /// are outside the preference snapshot.
    #[must_use]
    pub fn preview_save(&self, flags: &[Flag], modes: &[i32]) -> Self {
        let mut result = self.clone();
        // Android 2.26.43.72 LX/8DO.A01 defaults to 3. LX/0bd.A0L
        // 005e..00a6 only routes 0/1/2 via A0O to A0K, and 4 directly.
        if let Some(&mode @ (0..=2 | 4)) = modes.first() {
            result.record_mode(mode);
        }
        // A0L 00a6..00da gates the set independently of the scalar.
        if stores_set(flags) {
            // 0118..01f6 collects standard modes, drops the first from
            // the removal set via LX/07Z.A1K(1), then filters in input order.
            // 02b8..02d6 joins even an empty set with comma separators.
            let mut seen = HashSet::new();
            let mut have_standard = false;
            let retained = modes
                .iter()
                .copied()
                .filter(|m| seen.insert(*m))
                .filter(|m| {
                    if !(0..=2).contains(m) {
                        return true;
                    }
                    !std::mem::replace(&mut have_standard, true)
                });
            result.status_distribution_modes = Some(
                retained
                    .map(|m| m.to_string())
                    .collect::<Vec<_>>()
                    .join(","),
            );
        }
        result
    }

    /// LX/0bd.A0F keeps first occurrence order, including unknown signed modes.
    pub fn modes(&self, flags: &[Flag]) -> Vec<i32> {
        // 0014..0058 and 006c..0078: disabled, missing and blank
        // preferences use the scalar. A parsed empty set takes 00f4 instead.
        if stores_set(flags)
            && let Some(raw) = self.status_distribution_modes.as_deref()
            && !raw.trim_matches(space).is_empty()
        {
            let parsed = ordered(raw);
            return if parsed.is_empty() { vec![0] } else { parsed };
        }
        vec![self.status_distribution]
    }

    /// LX/0bd.A0E returns an empty ordered set for a missing usage history.
    pub fn usage_order(&self) -> Vec<i32> {
        ordered(
            self.status_distribution_mode_usage_order
                .as_deref()
                .unwrap_or_default(),
        )
    }

    /// Project only LX/0bd.A0K's preference writes. Its notification branch
    /// and the separate LX/0bd.A0L mode-set writer are outside this operation.
    pub fn record_mode(&mut self, mode: i32) -> bool {
        let changed = self.status_distribution != mode;
        self.status_distribution = mode;
        // 0020..0034 only modes 0 and 2 replace the previous contact mode.
        if matches!(mode, 0 | 2) {
            self.previous_my_contacts_status_distribution = mode;
        }
        // 0034..0074 runs even when the comparison at 000a was equal.
        let mut order = self.usage_order();
        order.retain(|m| *m != mode);
        order.push(mode);
        self.status_distribution_mode_usage_order = Some(
            order
                .iter()
                .map(i32::to_string)
                .collect::<Vec<_>>()
                .join(","),
        );
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blank_invalid_and_signed_sets() {
        let mut p = Preferences {
            status_distribution: 4,
            ..Default::default()
        };
        for (raw, expected) in [
            (None, vec![4]),
            (Some("\u{1f}\u{a0}\t"), vec![4]),
            (Some("\u{85}"), vec![0]),
            (Some("bad,,+,2147483648,-2147483649"), vec![0]),
            (
                Some(" ٤, +２,4,-0,0,𝟙, -2147483648,2147483647,2"),
                vec![4, 2, 0, i32::MIN, i32::MAX],
            ),
        ] {
            p.status_distribution_modes = raw.map(str::to_owned);
            for flags in [
                &[Flag::StoredModes][..],
                &[Flag::AlternateSingle],
                &[Flag::AlternateSingle, Flag::StoredModes],
            ] {
                assert_eq!(p.modes(flags), expected);
            }
            assert_eq!(p.modes(&[]), [4]);
        }
    }
    #[test]
    fn repeated_scalar_still_changes_order() {
        let mut p = Preferences {
            status_distribution: 1,
            status_distribution_mode_usage_order: Some(" 1,4,2,1,xx".into()),
            status_distribution_modes: Some("4,2".into()),
            ..Default::default()
        };
        assert!(!p.record_mode(1));
        assert_eq!(
            p.status_distribution_mode_usage_order.as_deref(),
            Some("4,2,1")
        );
        for (mode, previous) in [(2, 2), (4, 2), (3, 2), (0, 0), (-1, 0)] {
            assert!(p.record_mode(mode));
            assert_eq!(p.previous_my_contacts_status_distribution, previous);
            assert_eq!(p.usage_order().last(), Some(&mode));
            assert_eq!(p.modes(&[Flag::StoredModes]), [4, 2]);
        }
    }
}

#[cfg(test)]
mod save_tests {
    use super::*;
    #[test]
    fn first_standard_survives_in_its_original_position() {
        let p = Preferences {
            status_distribution: 2,
            previous_my_contacts_status_distribution: 2,
            status_distribution_mode_usage_order: Some("0,2".into()),
            ..Default::default()
        };
        for flags in [
            &[Flag::AlternateSingle][..],
            &[Flag::StoredModes],
            &[Flag::StoredModes, Flag::AlternateSingle],
        ] {
            for (input, stored, scalar, previous) in [
                (&[4, 1, 4, 0, 2, 3, -7][..], "4,1,3,-7", 4, 2),
                (&[0, 2, 4, 1], "0,4", 0, 0),
                (&[1, 4, 2, 0], "1,4", 1, 2),
                (&[2, 0, 1, 4], "2,4", 2, 2),
                (&[3, 4, 1, 0], "3,4,1", 2, 2),
                (&[-1, 0, 2, 4], "-1,0,4", 2, 2),
                (&[], "", 2, 2),
            ] {
                let saved = p.preview_save(flags, input);
                assert_eq!(saved.status_distribution_modes.as_deref(), Some(stored));
                assert_eq!(saved.status_distribution, scalar);
                assert_eq!(saved.previous_my_contacts_status_distribution, previous);
                let read = saved.modes(flags);
                if input.is_empty() {
                    assert_eq!(read, [2]);
                } else {
                    assert_eq!(saved.preview_save(flags, &read), saved);
                }
            }
        }
        assert_eq!(p.status_distribution_modes, None);
    }
    #[test]
    fn scalar_and_set_have_independent_writers() {
        let p = Preferences {
            status_distribution: 1,
            status_distribution_modes: Some("4,0".into()),
            status_distribution_mode_usage_order: Some("1,0".into()),
            ..Default::default()
        };
        assert_eq!(p.preview_save(&[], &[3, 2]), p);
        let scalar = p.preview_save(&[], &[2, 1]);
        assert_eq!(scalar.modes(&[]), [2]);
        assert_eq!(scalar.modes(&[Flag::StoredModes]), [4, 0]);
        assert_eq!(scalar.usage_order(), [1, 0, 2]);
        let set = p.preview_save(&[Flag::StoredModes], &[4, 2, 0]);
        assert_eq!(set.modes(&[Flag::StoredModes]), [4, 2]);
        assert_eq!(set.usage_order(), [1, 0, 4]);
        assert_eq!(set.previous_my_contacts_status_distribution, 0);
    }
}

/// Android 2.26.43.72 empty-audience predicates for a dynamic layout.
/// A true result is a local guard signal. Neither result establishes delivery.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct AudienceChecks {
    /// LX/0bd.A0P uses the persisted scalar separately from the mode set.
    /// None means the first selected list's filtered size is unknown.
    pub cached: Option<bool>,
    /// LX/8iW.invokeSuspend case 19 uses the sole snapshot mode if present.
    /// This excludes the composer's other checks and exception path.
    pub legacy_snapshot: Option<bool>,
}

impl Preferences {
    /// Evaluate the two callers with the same synthetic list snapshot.
    /// selected_rows counts A08-true model entries, including unmounted rows.
    /// first_valid_members counts entries after LX/2LF.A0x conversion.
    pub fn audience_checks(
        &self,
        flags: &[Flag],
        included: u32,
        selected_rows: usize,
        first_valid_members: Option<u32>,
    ) -> AudienceChecks {
        let modes = self.modes(flags);
        // LX/0bd.A0U 0088..00a2 delegates to A0V or A0T. A0T 0012
        // jumps directly to false in the dynamic A0I branch. A0V checks
        // multiplicity only for 703b without 6c7d (0020..0040,0096).
        let conflict = flags.contains(&Flag::StoredModes)
            && !flags.contains(&Flag::AlternateSingle)
            && (modes.len() > 1 || selected_rows > 1);
        let check = |mode| match mode {
            _ if conflict => Some(true),
            // A0U 0012..003a checks A04 for mode one and LX/83B.A01
            // for mode four. The latter returns empty if none is selected.
            1 => Some(included == 0),
            4 if selected_rows == 0 => Some(true),
            4 => first_valid_members.map(|n| n == 0),
            _ => Some(false),
        };
        // LX/8iW.invokeSuspend 0a68..0aa6 takes the false branch if
        // the set size differs from one, before calling A0U.
        AudienceChecks {
            cached: check(self.status_distribution),
            legacy_snapshot: match modes.as_slice() {
                [mode] => check(*mode),
                _ => Some(false),
            },
        }
    }
}

#[cfg(test)]
mod audience_tests {
    use super::*;
    #[test]
    fn guard_distinguishes_scalar_set_and_filtered_members() {
        let p = Preferences {
            status_distribution: 4,
            status_distribution_modes: Some("1".into()),
            ..Default::default()
        };
        let flags = [Flag::StoredModes];
        for (included, selected, valid, cached, legacy) in [
            (0, 0, None, Some(true), true),
            (1, 1, None, None, false),
            (1, 1, Some(0), Some(true), false),
            (0, 1, Some(2), Some(false), true),
            (1, 2, Some(2), Some(true), true),
        ] {
            assert_eq!(
                p.audience_checks(&flags, included, selected, valid),
                AudienceChecks {
                    cached,
                    legacy_snapshot: Some(legacy)
                }
            );
        }
        assert_eq!(
            p.audience_checks(&[], 0, 1, None),
            AudienceChecks {
                cached: None,
                legacy_snapshot: None
            }
        );
    }
    #[test]
    fn multiple_modes_skip_legacy_check() {
        let p = Preferences {
            status_distribution: 2,
            status_distribution_modes: Some("2,4".into()),
            ..Default::default()
        };
        for (flags, expected) in [
            (&[Flag::StoredModes][..], true),
            (&[Flag::AlternateSingle], false),
            (&[Flag::StoredModes, Flag::AlternateSingle], false),
        ] {
            assert_eq!(
                p.audience_checks(flags, 0, 2, None),
                AudienceChecks {
                    cached: Some(expected),
                    legacy_snapshot: Some(false)
                }
            );
        }
    }
}
