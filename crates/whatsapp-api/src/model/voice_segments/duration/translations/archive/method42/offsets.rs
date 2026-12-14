//! Android 2.26.43.72 x86_64 libsuperpack.so, mode 2 preset 1.
use super::super::{Stream, xxh64};
use super::{Block, Context, tagged};
use std::collections::HashMap;

/// Reconstruct the second translation column as big-endian words in archive
/// order. Returns None for unsupported profiles, excessive work or bad checksums.
pub fn offsets(data: &[u8]) -> Option<Vec<u32>> {
    let (_, _, streams) = super::super::parse(data)?;
    decode(streams.get(1)?)
}

// 0x22ce0 expands distance and length using the preset thresholds at 0x2c42d.
pub(super) fn expanded(
    block: &mut Block<'_>,
    lane: usize,
    ctx: &mut Context,
    width: u8,
    threshold: u32,
) -> Option<usize> {
    let value = u32::from(block.symbol(lane, ctx, width)?);
    let extra = if let Some(d) = value.checked_sub(threshold) {
        let base = if d == 0 { 0 } else { 1 << d };
        threshold + base + block.bits(lane, d.max(1) as u8)?
    } else {
        value
    };
    Some(extra as usize + 1)
}

#[derive(Default)]
struct History {
    words: Vec<u32>,
    positions: HashMap<u32, Vec<usize>>,
    previous_prefix: Option<u32>,
}

impl History {
    fn push(&mut self, word: u32) {
        if let Some(&last) = self.words.last()
            && last >> 8 != word >> 8
        {
            self.previous_prefix = Some(last);
        }
        self.positions
            .entry(word)
            .or_default()
            .push(self.words.len());
        self.words.push(word);
    }
    // 0x24230 predicts the longest prefix also seen closer to the cursor.
    // Search equal first words directly instead of emulating native hash buckets.
    fn copy(
        &mut self,
        distance: usize,
        extra: usize,
        limit: usize,
        budget: &mut usize,
    ) -> Option<()> {
        let start = self.words.len().checked_sub(distance)?;
        let mut best = 0;
        for &at in self.positions.get(&self.words[start])?.iter().rev() {
            if at <= start {
                break;
            }
            let mut n = 0;
            while at + n < self.words.len() {
                *budget = budget.checked_sub(1)?;
                if self.words[start + n] != self.words[at + n] {
                    break;
                }
                n += 1;
            }
            best = best.max(n);
        }
        let count = best.checked_add(extra)?;
        if count > limit.checked_sub(self.words.len())? {
            return None;
        }
        for i in 0..count {
            self.push(self.words[start + i]);
        }
        Some(())
    }
}

pub(in super::super) fn decode(stream: &Stream<'_>) -> Option<Vec<u32>> {
    if stream.method != 42 || stream.size > 1024 * 1024 {
        return None;
    }
    let [mut a, mut b] = super::parse(stream, 1)?;
    let mut header = stream.payload.get(8..)?;
    tagged(&mut header)?;
    let width = *header.first()?;
    let limit = stream.size / 4;
    let mut budget = limit * 64;
    let mut history = History::default();
    let mut flags = [Context::new(1)?, Context::new(1)?];
    let mut prediction = Context::new(1)?;
    let mut alternate = Context::new(1)?;
    let mut delta = Context::new(8)?;
    let mut literals = HashMap::new();
    let mut distances = Context::new(5)?;
    let mut lengths = Context::new(4)?;
    let mut flag = 0;
    while history.words.len() < limit {
        // 0x237a6 selects the literal model by the previous decision.
        flag = usize::from(a.symbol(1, &mut flags[flag], 1)?);
        if flag == 0 {
            let distance = expanded(&mut a, 2, &mut distances, 5, 9)?;
            let extra = expanded(&mut b, 3, &mut lengths, 4, 7)?;
            history.copy(distance, extra, limit, &mut budget)?;
        } else if a.symbol(5, &mut prediction, 1)? != 0 {
            // 0x23880 skips the current prefix run. 0x23995 copies three
            // bytes and adds the residual to the last byte without carry.
            let base = if a.symbol(5, &mut alternate, 1)? == 0 {
                *history.words.last()?
            } else {
                history.previous_prefix?
            };
            let low = (base as u8).wrapping_add(a.symbol(4, &mut delta, 8)? as u8);
            history.push((base & !255) | u32::from(low));
        } else {
            // 0x235fa keys each byte model by position and preceding byte.
            let mut word = 0u32;
            for shift in [24, 16, 8, 0] {
                let bits = width.saturating_sub(shift).min(8);
                let key = (shift, word as u8);
                word <<= 8;
                if bits != 0 {
                    let ctx = literals
                        .entry(key)
                        .or_insert_with(|| Context::new(8).unwrap());
                    word |= u32::from(a.symbol(4, ctx, bits)?);
                }
            }
            history.push(word);
        }
    }
    if [a, b]
        .iter()
        .any(|block| !block.input.is_empty() || block.lanes != [65536; 8])
    {
        return None;
    }
    let raw: Vec<_> = history.words.iter().flat_map(|w| w.to_be_bytes()).collect();
    (xxh64(&raw, 0) == stream.checksum).then_some(history.words)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nearer_match_extends_overlapping_copy() {
        let mut h = History::default();
        for w in [1, 2, 1, 2] {
            h.push(w);
        }
        assert_eq!(h.copy(4, 2, 7, &mut 20), None);
        assert_eq!(h.copy(4, 2, 8, &mut 0), None);
        h.copy(4, 3, 9, &mut 20).unwrap();
        assert_eq!(h.words, [1, 2, 1, 2, 1, 2, 1, 2, 1]);
    }
    #[test]
    fn alternate_uses_last_word_before_prefix_run() {
        let mut h = History::default();
        for w in [256, 257, 10, 11] {
            h.push(w);
        }
        assert_eq!(h.previous_prefix, Some(257));
        assert_eq!(h.copy(5, 1, 6, &mut 20), None);
    }
}
