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
fn space(c: char) -> bool {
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

impl Preferences {
    /// LX/0bd.A0F keeps first occurrence order, including unknown signed modes.
    pub fn modes(&self, flags: &[Flag]) -> Vec<i32> {
        // 0014..0058 and 006c..0078: disabled, missing and blank
        // preferences use the scalar. A parsed empty set takes 00f4 instead.
        if (flags.contains(&Flag::AlternateSingle) || flags.contains(&Flag::StoredModes))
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
