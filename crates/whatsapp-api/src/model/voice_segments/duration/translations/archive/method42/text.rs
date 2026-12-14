//! Android 2.26.43.72 libsuperpack.so x86_64 mode 9, 0x21be0.
use super::super::{Stream, xxh64};
use super::{Block, Context, offsets::expanded, tagged};

/// Decode and checksum a mode 9 text column from an unzipped .spo member.
pub fn text_pool(data: &[u8]) -> Option<Vec<u8>> {
    let (_, _, streams) = super::super::parse(data)?;
    pool(&streams[0])
}

// 0x2253b classifies the penultimate symbol. 0x2287b selects
// the four common literals from the table at 0x4cf0.
const COMMON: [u16; 4] = [0, 32, 10, 95];

struct Codes {
    common: Vec<Context>,
    kind: Vec<Context>,
    raw: Vec<Context>,
    word: Vec<Context>,
    case: Vec<u8>,
    next: usize,
}

fn contexts(depth: u8, n: usize) -> Vec<Context> {
    vec![Context::new(depth).unwrap(); n]
}

impl Codes {
    fn new() -> Self {
        Self {
            common: contexts(8, 8),
            kind: contexts(1, 10),
            raw: contexts(8, 2),
            word: contexts(8, 129),
            case: vec![0xfc; 32768],
            next: 0,
        }
    }
    fn literal(&mut self, a: &mut Block<'_>, words: &[u16]) -> Option<u16> {
        let len = words.len();
        let class = COMMON
            .iter()
            .position(|&c| c == words[len - 2])
            .unwrap_or(7);
        if a.symbol(5, &mut self.kind[class], 1)? == 0 {
            return COMMON
                .get(a.symbol(4, &mut self.common[class], 2)? as usize)
                .copied();
        }
        if a.symbol(5, &mut self.kind[8], 1)? == 0 {
            return a.symbol(4, &mut self.raw[len % 2], 8);
        }
        // 0x2292f introduces the next entry, 0x22778 reads a previous index.
        let (index, model) = if a.symbol(5, &mut self.kind[9], 1)? == 0 {
            let index = self.next;
            self.next += 1;
            (index, 32767)
        } else {
            let hi = a.symbol(4, &mut self.word[0], 7)? as usize;
            let index = (hi << 8) | a.symbol(4, &mut self.word[1 + hi], 8)? as usize;
            if index >= self.next {
                return None;
            }
            (index, index)
        };
        if index >= 0x7f00 {
            return None;
        }
        let upper = if words[len - 1] > 255 {
            1
        } else {
            let (decision, next) = a.step(5, self.case[model])?;
            self.case[model] = next;
            u16::from(decision)
        };
        Some(256 + index as u16 + (upper << 15))
    }
}

fn expand(words: &[u16], start: usize, size: usize) -> Option<Vec<u8>> {
    // 0x22377 splits the low bytes at LF, 0x22ace expands codes.
    let bytes: Vec<_> = words.get(..start)?.iter().map(|&w| w as u8).collect();
    let dict: Vec<_> = bytes.split(|&b| b == 10).take(32768).collect();
    let mut out = Vec::with_capacity(size);
    for &word in words.get(start..)? {
        if out.len() >= size {
            return None;
        }
        if word < 256 {
            out.push(word as u8);
            continue;
        }
        let code = word - 256;
        let entry = dict.get((code & 32767) as usize)?;
        let (&first, rest) = entry.split_first()?;
        if entry.len() > size - out.len() {
            return None;
        }
        out.push(if code >= 32768 {
            first.wrapping_sub(32)
        } else {
            first
        });
        out.extend(rest);
    }
    Some(out)
}

pub(in super::super) fn pool(stream: &Stream<'_>) -> Option<Vec<u8>> {
    if stream.method != 42 || stream.size > 4 * 1024 * 1024 {
        return None;
    }
    let [mut a, mut b] = super::parse(stream, 0)?;
    let mut header = stream.payload.get(8..)?;
    let total = tagged(&mut header)?;
    header = header.get(2..)?;
    let prefix = tagged(&mut header)?;
    if total > 8 * 1024 * 1024 || total % 2 != 0 || prefix % 2 != 0 || prefix < 4 || prefix >= total
    {
        return None;
    }
    let limit = total / 2;
    let start = prefix / 2;
    // 0x22089 checks the dictionary boundary after the entire copy.
    // A match can supply the first text code too (Greek in 2.26.43.72).
    let mut words = Vec::with_capacity(limit);
    let mut flags = contexts(1, 2);
    // Preset at 0x4bf0 and 0x4cc0: two-symbol minimum, no mode 2 predictor.
    let mut dist = Context::new(5)?;
    let mut length = Context::new(4)?;
    let mut bytes = contexts(8, 256);
    let mut codes = Codes::new();
    let mut flag = 0;
    while words.len() < limit {
        // 0x21f18 and 0x22093 train the same models as 0x22501.
        flag = usize::from(a.symbol(1, &mut flags[flag], 1)?);
        if flag == 0 {
            let distance = expanded(&mut a, 2, &mut dist, 5, 9)?;
            let count = expanded(&mut b, 3, &mut length, 4, 7)? + 1;
            let source = words.len().checked_sub(distance)?;
            if count > limit - words.len() {
                return None;
            }
            for i in 0..count {
                words.push(words[source + i]);
            }
        } else if words.len() < start {
            let previous = words.last().copied().unwrap_or(10) as usize;
            words.push(a.symbol(4, &mut bytes[previous], 8)?);
        } else {
            words.push(codes.literal(&mut a, &words)?);
        }
    }
    if [a, b]
        .iter()
        .any(|block| !block.input.is_empty() || block.lanes != [65536; 8])
    {
        return None;
    }
    let raw = expand(&words, start, stream.size)?;
    (xxh64(&raw, 0) == stream.checksum).then_some(raw)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dictionary_case_and_literal_bytes_respect_output_bound() {
        let words = [97, 98, 10, 99, 0x8100, 32, 257, 0, 256];
        assert_eq!(expand(&words, 4, 12).unwrap(), b"Ab c\0ab");
        assert_eq!(expand(&words, 4, 7).unwrap(), b"Ab c\0ab");
        assert_eq!(expand(&words, 4, 6), None);
        assert_eq!(expand(&[97, 10, 257], 2, 1), None);
        assert_eq!(expand(&[97, 10, 258], 2, 1), None);
    }
}
