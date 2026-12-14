//! Ordinary and special reminder text after Ici.A0C has identified formatting ranges.
use super::ReminderTextStep;

/// Android 2.26.43.72 JzD offsets in original UTF-16 code units.
#[derive(Clone, Copy)]
pub struct ReminderRange {
    /// A00, after the opening marker.
    pub start: usize,
    /// A01, before the closing marker.
    pub end: usize,
    /// A03, width on each side.
    pub width: usize,
}

/// Icg.A01 runtime choice in Icg.A05.
#[derive(Clone, Copy, Debug)]
pub enum ReminderRemoval {
    /// Remove the union of marker positions.
    Batch,
    /// Remove markers in parser order and adjust every range after each edit.
    Sequential,
}

/// Resolved ordinary formatting input. No message text or style objects are needed.
#[derive(Clone, Copy)]
pub struct ReminderMarkup<'a> {
    /// Ici.A0C output in list order.
    pub ranges: &'a [ReminderRange],
    /// Supplied feature choice.
    pub removal: ReminderRemoval,
}
impl std::fmt::Debug for ReminderRange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReminderRange([redacted])")
    }
}
impl std::fmt::Debug for ReminderMarkup<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReminderMarkup([redacted])")
    }
}

impl<'a> ReminderMarkup<'a> {
    /// Remove complete marker sides independently. Invalid content offsets or
    /// inconsistent intermediate edits return None without exposing partial text.
    pub fn strip(self, text: Vec<u16>) -> Option<Vec<u16>> {
        self.strip_with_spans(text, &mut [])
    }

    /// Remap UTF-16 span endpoints through the batch deletion table.
    /// With no ranges the input and positions remain unchanged. Sequential
    /// edits with supplied positions require Android span behavior and return None.
    pub fn strip_with_spans(
        self,
        mut text: Vec<u16>,
        positions: &mut [std::ops::Range<i32>],
    ) -> Option<Vec<u16>> {
        if self.ranges.is_empty() {
            return Some(text);
        }
        if self
            .ranges
            .iter()
            .any(|r| r.start > r.end || r.end > text.len())
        {
            return None;
        }
        match self.removal {
            ReminderRemoval::Batch => {
                // Icg.A05 0076–0120 indexes the original, even for shared markers.
                let mut removed = vec![false; text.len()];
                for r in self.ranges {
                    if let Some(left) = r.start.checked_sub(r.width) {
                        removed[left..r.start].fill(true);
                    }
                    if r.width <= text.len() - r.end {
                        removed[r.end..r.end + r.width].fill(true);
                    }
                }
                if !positions.is_empty() {
                    // Icg.A05 00e2–0120 maps every input boundary including
                    // length. 01aa–01ce clamps with 0HS.A02 before lookup.
                    let len = i32::try_from(text.len()).ok()?;
                    let mut map = Vec::with_capacity(text.len() + 1);
                    let mut kept = 0;
                    for &drop_unit in &removed {
                        map.push(kept);
                        kept += i32::from(!drop_unit);
                    }
                    map.push(kept);
                    for span in positions {
                        span.start = map[span.start.clamp(0, len) as usize];
                        span.end = map[span.end.clamp(0, len) as usize];
                    }
                }
                let mut flags = removed.into_iter();
                text.retain(|_| flags.next() == Some(false));
            }
            ReminderRemoval::Sequential if !positions.is_empty() => return None,
            ReminderRemoval::Sequential => {
                let mut ranges = self.ranges.to_vec();
                for i in 0..ranges.len() {
                    strip_pair(&mut text, &mut ranges, i)?;
                }
            }
        }
        Some(text)
    }

    /// Handle Ordinary before mentions. Special, Mentions and Context pass through.
    pub fn formatter(
        self,
        mut next: impl FnMut(ReminderTextStep, Vec<u16>) -> Option<Vec<u16>> + 'a,
    ) -> impl FnMut(ReminderTextStep, Vec<u16>) -> Option<Vec<u16>> + 'a {
        move |step, text| {
            if step == ReminderTextStep::Ordinary {
                self.strip(text)
            } else {
                next(step, text)
            }
        }
    }
}

fn strip_pair(text: &mut Vec<u16>, ranges: &mut [ReminderRange], i: usize) -> Option<()> {
    // K00.A00 reloads the end after deleting the opening marker.
    let ReminderRange { start, width, .. } = ranges[i];
    if let Some(left) = start.checked_sub(width) {
        erase(text, ranges, left, width)?;
    }
    let end = ranges[i].end;
    if width <= text.len().checked_sub(end)? {
        erase(text, ranges, end, width)?;
    }
    Some(())
}

/// One resolved Ici.A0C item. The kind is the final integer in JzD's constructor.
#[derive(Clone, Copy, Debug)]
pub struct SpecialReminderRange {
    /// Original content coordinates and marker width.
    pub range: ReminderRange,
    /// JzD.A02, including special kinds 8 and 9.
    pub kind: i32,
}

/// Local plain-text inputs for Ici.A09, in parser order.
#[derive(Clone, Copy, Debug)]
pub struct SpecialReminderMarkup<'a> {
    /// Ranges in the original message.
    pub ranges: &'a [SpecialReminderRange],
    /// Android 2.26.43.72 Ici.A09 feature 0x30fb.
    pub feature_30fb: bool,
    /// Android 2.26.43.72 Ici.A09 feature 0x2aea.
    pub feature_2aea: bool,
}

impl<'a> SpecialReminderMarkup<'a> {
    /// Project the underlying UTF-16 units without Android style spans.
    /// Invalid input or inconsistent intermediate coordinates return None.
    pub fn strip(self, mut text: Vec<u16>) -> Option<Vec<u16>> {
        let mut ranges: Vec<_> = self.ranges.iter().map(|item| item.range).collect();
        if ranges.iter().any(|r| r.start > r.end || r.end > text.len()) {
            return None;
        }
        for (i, item) in self.ranges.iter().enumerate() {
            let ReminderRange { start, end, .. } = ranges[i];
            // Ici.A09 branches on JzD.A02 before consulting K00.A00.
            match item.kind {
                8 => erase(&mut text, &mut ranges, start, end - start)?,
                // Ich constructor v16 receives A09 v24. The size span
                // affects two units without deleting or rebasing text.
                9 if self.feature_30fb && self.feature_2aea => {
                    text.get(start..start.checked_add(2)?)?;
                }
                _ => strip_pair(&mut text, &mut ranges, i)?,
            }
        }
        Some(text)
    }

    /// Handle Special and forward all other steps to the supplied formatter.
    pub fn formatter(
        self,
        mut next: impl FnMut(ReminderTextStep, Vec<u16>) -> Option<Vec<u16>> + 'a,
    ) -> impl FnMut(ReminderTextStep, Vec<u16>) -> Option<Vec<u16>> + 'a {
        move |step, text| {
            if step == ReminderTextStep::Special {
                self.strip(text)
            } else {
                next(step, text)
            }
        }
    }
}

fn erase(text: &mut Vec<u16>, ranges: &mut [ReminderRange], at: usize, width: usize) -> Option<()> {
    let limit = at.checked_add(width)?;
    if limit > text.len() {
        return None;
    }
    text.drain(at..limit);
    for r in ranges {
        // K00.A02 compares strictly with the deletion origin, not its end.
        for offset in [&mut r.start, &mut r.end] {
            if *offset > at {
                *offset = offset.checked_sub(width)?;
            }
        }
        if r.start > r.end || r.end > text.len() {
            return None;
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ReminderRemoval::{Batch, Sequential};
    fn range(start: usize, end: usize, width: usize) -> ReminderRange {
        ReminderRange { start, end, width }
    }
    fn units(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }
    #[test]
    fn nested_and_adjacent_in_original_units() {
        let ranges = [range(1, 7, 1), range(2, 4, 1), range(11, 12, 3)];
        for removal in [Batch, Sequential] {
            for indices in [[0, 1, 2], [2, 1, 0]] {
                let input = ReminderMarkup {
                    ranges: &indices.map(|i| ranges[i]),
                    removal,
                };
                assert_eq!(
                    input.strip(units("*_😀_\nx*~~~y~~~")),
                    Some(units("😀\nxy"))
                );
            }
        }
    }
    #[test]
    fn independent_sides_and_invalid_offsets() {
        for removal in [Batch, Sequential] {
            let strip = |r| {
                ReminderMarkup {
                    ranges: &[r],
                    removal,
                }
                .strip(vec![42, 0xd800, 42])
            };
            assert_eq!(strip(range(0, 2, 1)), Some(vec![42, 0xd800]));
            assert_eq!(strip(range(1, 3, 1)), Some(vec![0xd800, 42]));
            assert_eq!(strip(range(1, 2, usize::MAX)), Some(vec![42, 0xd800, 42]));
            assert_eq!(strip(range(2, 1, 1)), None);
            assert_eq!(strip(range(1, 4, 1)), None);
        }
    }
    #[test]
    fn duplicate_ranges_distinguish_paths() {
        let ranges = &[range(2, 3, 1); 2];
        let batch = ReminderMarkup {
            ranges,
            removal: Batch,
        };
        assert_eq!(batch.strip(units("a*b*c")), Some(units("abc")));
        assert_eq!(
            ReminderMarkup {
                removal: Sequential,
                ..batch
            }
            .strip(units("a*b*c")),
            Some(units("b"))
        );
    }
    #[test]
    fn ordinary_only() {
        let ranges = &[range(1, 2, 1)];
        let mut format = ReminderMarkup {
            ranges,
            removal: Batch,
        }
        .formatter(|_, text| Some(text));
        use ReminderTextStep::*;
        assert_eq!(format(Ordinary, units("*x*")), Some(units("x")));
        for step in [Special, Mentions, Context] {
            assert_eq!(format(step, units("*x*")), Some(units("*x*")));
        }
    }

    #[test]
    fn special_rebases_in_both_directions() {
        let deletion = SpecialReminderRange {
            range: range(1, 3, 1),
            kind: 8,
        };
        let markers = SpecialReminderRange {
            range: range(5, 6, 1),
            kind: 0,
        };
        for ranges in [[deletion, markers], [markers, deletion]] {
            let markup = SpecialReminderMarkup {
                ranges: &ranges,
                feature_30fb: false,
                feature_2aea: false,
            };
            let mut format = markup.formatter(|_, text| Some(text));
            assert_eq!(
                format(ReminderTextStep::Special, units("[😀]*x*")),
                Some(units("[]x"))
            );
            assert_eq!(
                format(ReminderTextStep::Ordinary, units("[😀]*x*")),
                Some(units("[😀]*x*"))
            );
        }
    }
    #[test]
    fn special_size_span_requires_both_flags() {
        for feature_30fb in [false, true] {
            for feature_2aea in [false, true] {
                let ranges = &[SpecialReminderRange {
                    range: range(1, 3, 1),
                    kind: 9,
                }];
                let markup = SpecialReminderMarkup {
                    ranges,
                    feature_30fb,
                    feature_2aea,
                };
                let expected = if feature_30fb && feature_2aea {
                    "*ab*"
                } else {
                    "ab"
                };
                assert_eq!(markup.strip(units("*ab*")), Some(units(expected)));
            }
        }
    }
    #[test]
    fn special_rejects_truncated_span() {
        let ranges = &[SpecialReminderRange {
            range: range(0, 1, 0),
            kind: 9,
        }];
        let markup = SpecialReminderMarkup {
            ranges,
            feature_30fb: true,
            feature_2aea: true,
        };
        assert_eq!(markup.strip(vec![0xd800]), None);
        assert_eq!(markup.strip(vec![0xd800, 10]), Some(vec![0xd800, 10]));
        assert!(!format!("{markup:?}").contains("start"));
    }
}
