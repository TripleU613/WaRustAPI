//! Ordinary reminder text after Ici.A0C has identified formatting ranges.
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
    pub fn strip(self, mut text: Vec<u16>) -> Option<Vec<u16>> {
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
                let mut flags = removed.into_iter();
                text.retain(|_| flags.next() == Some(false));
            }
            ReminderRemoval::Sequential => {
                let mut ranges = self.ranges.to_vec();
                for i in 0..ranges.len() {
                    // K00.A00 reloads the end after deleting the opening marker.
                    let ReminderRange { start, width, .. } = ranges[i];
                    if let Some(left) = start.checked_sub(width) {
                        erase(&mut text, &mut ranges, left, width)?;
                    }
                    let end = ranges[i].end;
                    if width <= text.len().checked_sub(end)? {
                        erase(&mut text, &mut ranges, end, width)?;
                    }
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
}
