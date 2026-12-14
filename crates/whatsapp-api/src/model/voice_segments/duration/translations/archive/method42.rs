//! Android 2.26.43.72 Superpack method 42 block framing and raw bit reads.
use super::{Stream, integer, take, word};

/// A bounded payload range within the compressed stream, after its block header.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Range {
    /// Byte position relative to the stream payload.
    pub offset: usize,
    /// Compressed bytes, excluding the next header or trailer.
    pub bytes: usize,
    /// Observed profile field before the state count.
    pub profile: u8,
}

/// Decoder state for one of the two entropy blocks. All lanes share input.
#[derive(Debug, Clone)]
pub struct Block<'a> {
    range: Range,
    lanes: [u32; 8],
    input: &'a [u8],
}

impl Block<'_> {
    /// Original compressed range.
    pub fn range(&self) -> Range {
        self.range
    }

    /// Bytes consumed for renormalization.
    pub fn consumed(&self) -> usize {
        self.range.bytes - self.input.len()
    }

    /// Read a fixed-width field using x86_64 libsuperpack.so 0x355d0.
    /// Unsupported widths, invalid lanes or exhaustion leave the state intact.
    /// The caller supplies the lane schedule. This does not decode adaptive symbols.
    pub fn bits(&mut self, lane: usize, width: u8) -> Option<u32> {
        if width > 30 {
            return None;
        }
        let mut state = *self.lanes.get(lane)?;
        let mut input = self.input;
        // 0x3565d takes bytes from the shared cursor until the state is normalized.
        let mut read = |width: u8| {
            let value = state & ((1u32 << width) - 1);
            state >>= width;
            while state < 65536 {
                state = (state << 8) | u32::from(take::<1>(&mut input)?[0]);
            }
            Some(value)
        };
        // 0x355f8 takes the high part before the low fifteen bits.
        let value = if width > 15 {
            (read(width - 15)? << 15) | read(15)?
        } else {
            read(width)?
        };
        self.lanes[lane] = state;
        self.input = input;
        Some(value)
    }
}

// Tagged little-endian widths observed in translation assets only.
fn tagged(input: &mut &[u8]) -> Option<usize> {
    match take::<1>(input)?[0] {
        0xfd => integer(input),
        0xfe => word(input),
        0xff => None,
        n => Some(n.into()),
    }
}

fn block<'a>(input: &mut &'a [u8], total: usize, profile: u8) -> Option<Block<'a>> {
    // Each of the 214 headers starts with 3, a variable integer, profile
    // and lane count. The meaning of the second integer remains unresolved.
    if take::<1>(input)? != [3] {
        return None;
    }
    let _field = tagged(input)?;
    if take::<2>(input)? != [profile, 8] {
        return None;
    }
    let mut lanes = [0; 8];
    for state in &mut lanes {
        *state = u32::try_from(tagged(input)?).ok()?;
        if !(65536..1 << 24).contains(state) {
            return None;
        }
    }
    let bytes = tagged(input)?;
    if bytes == 0 {
        return None;
    }
    let offset = total - input.len();
    let (payload, rest) = input.split_at_checked(bytes)?;
    *input = rest;
    Some(Block {
        range: Range {
            offset,
            bytes,
            profile,
        },
        lanes,
        input: payload,
    })
}

pub(super) fn parse<'a>(stream: &Stream<'a>, index: usize) -> Option<[Block<'a>; 2]> {
    let mut input = stream.payload;
    let total = input.len();
    let magic = take::<8>(&mut input)?;
    let value = tagged(&mut input)?;
    let profile = match (index, stream.width, magic) {
        (0, 8, [0xfd, 0x34, 7, 0x34, 0x77, 2, 9, 4]) => {
            if take::<2>(&mut input)? != [16, 2] {
                return None;
            }
            let _field = tagged(&mut input)?;
            if take::<2>(&mut input)? != [1, 0] {
                return None;
            }
            21
        }
        (1, 32, [0xfd, 0x34, 7, 0x34, 0x77, 2, 2, 3]) => {
            if value != stream.size
                || !value.is_multiple_of(4)
                || !matches!(take::<4>(&mut input)?, [15 | 20 | 21, 4, 1, 1])
            {
                return None;
            }
            14
        }
        _ => return None,
    };
    let blocks = [
        block(&mut input, total, profile)?,
        block(&mut input, total, 12)?,
    ];
    (input == [0, 0]).then_some(blocks)
}

/// Split an unzipped .spo asset's method 42 stream into initialized blocks.
/// Index zero selects a compressed text pool, index one the offset column.
/// XZ pools and unsupported frames return None.
pub fn blocks(data: &[u8], index: usize) -> Option<[Block<'_>; 2]> {
    let (_, streams) = super::parse(data)?;
    let stream = streams.get(index)?;
    if stream.method != 42 {
        return None;
    }
    parse(stream, index)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        let mut bytes = vec![
            0xfd, 0x34, 7, 0x34, 0x77, 2, 2, 3, 0xfe, 0x84, 0x12, 15, 4, 1, 1,
        ];
        for profile in [14, 12] {
            bytes.extend([3, 0xfe, 0, 1, profile, 8]);
            for _ in 0..8 {
                bytes.extend([0xfd, 1, 0, 1, 0]);
            }
            bytes.extend([3, 0xab, 0xcd, 0xef]);
        }
        bytes.extend([0, 0]);
        bytes
    }

    fn column(bytes: &[u8]) -> Stream<'_> {
        Stream {
            method: 42,
            width: 32,
            checksum: 0,
            size: 4740,
            payload: bytes,
        }
    }

    #[test]
    fn exact_frame_boundaries() {
        let mut bytes = fixture();
        let pair = parse(&column(&bytes), 1).unwrap();
        assert_eq!(pair.map(|b| b.range().offset), [62, 112]);
        assert!(parse(&column(&bytes), 0).is_none());
        for end in 0..bytes.len() {
            assert!(parse(&column(&bytes[..end]), 1).is_none());
        }
        for (pos, value) in [
            (9, 0),
            (19, 12),
            (20, 7),
            (24, 0),
            (61, 4),
            (114, 0xab),
            (116, 1),
        ] {
            let mut bad = bytes.clone();
            bad[pos] = value;
            assert_eq!(parse(&column(&bad), 1).is_some(), pos == 114);
        }
        bytes.push(0);
        assert!(parse(&column(&bytes), 1).is_none());
    }

    #[test]
    fn high_part_first_and_failed_refill_is_atomic() {
        let bytes = fixture();
        let [mut a, mut b] = parse(&column(&bytes), 1).unwrap();
        assert_eq!(a.bits(8, 1), None);
        assert_eq!(a.bits(0, 31), None);
        assert_eq!(a.bits(0, 0), Some(0));
        assert_eq!(a.bits(0, 16), Some(0x80ab));
        assert_eq!(a.consumed(), 2);
        assert_eq!(a.bits(1, 30), None);
        assert_eq!(a.consumed(), 2);
        assert_eq!(a.bits(1, 1), Some(1));
        assert_eq!(a.bits(1, 7), Some(0x6f));
        assert_eq!(a.lanes[0], 0x100cd);
        assert_eq!(b.bits(1, 1), Some(1));
        assert_eq!(b.consumed(), 1);
    }
}
