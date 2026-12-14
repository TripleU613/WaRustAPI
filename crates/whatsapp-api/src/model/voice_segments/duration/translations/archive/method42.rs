//! Android 2.26.43.72 Superpack method 42 block framing, fixed and adaptive reads.
mod text;
pub(super) use text::pool;
pub use text::text_pool;
mod offsets;
use super::{Stream, integer, take, word};
pub(super) use offsets::decode;
pub use offsets::offsets;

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

/// Adaptive binary tree for one method 42 context. Reuse it for subsequent
/// decisions belonging to the same context, including across lane changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Context {
    nodes: Box<[u8]>,
}

impl Context {
    /// Initialize a mode-three model. 0x35540 stores the depth in four
    /// bits, 0x354b0 allocates 2^depth nodes and 0x34f80 fills them with fc.
    pub fn new(depth: u8) -> Option<Self> {
        if !(1..=15).contains(&depth) {
            return None;
        }
        Some(Self {
            nodes: vec![0xfc; 1usize << depth].into_boxed_slice(),
        })
    }
}

impl Block<'_> {
    // Native 0x34fa0 and 0x35070 use a common probability step. Return
    // the new node separately so failed symbols never partially train a model.
    fn step(&mut self, lane: usize, node: u8) -> Option<(u8, u8)> {
        let state = self.lanes.get_mut(lane)?;
        let probability = u32::from(PROBABILITY[usize::from(node) / 2]);
        let product = probability * *state;
        let bit = u8::from((product & 255) + probability >= 256);
        let split = product >> 8;
        let mut next = if bit == 1 { split } else { *state - split };
        if next < 65536 {
            next = (next << 8) | u32::from(take::<1>(&mut self.input)?[0]);
        }
        *state = next;
        Some((bit, TRANSITION[usize::from(node) + usize::from(bit)]))
    }

    /// Decode one binary decision at a context node (0x34fa0).
    /// Invalid indices and input exhaustion leave the model and lane intact.
    pub fn decision(&mut self, lane: usize, context: &mut Context, index: usize) -> Option<bool> {
        let node = context.nodes.get_mut(index)?;
        let (bit, next) = self.step(lane, *node)?;
        *node = next;
        Some(bit != 0)
    }

    /// Decode a symbol from a context tree (0x35070). For short fields the
    /// initial node is the leaf boundary shifted right by the requested width.
    /// Reads commit only after reaching a leaf.
    pub fn symbol(&mut self, lane: usize, context: &mut Context, width: u8) -> Option<u16> {
        if lane >= self.lanes.len() || width > 15 {
            return None;
        }
        let limit = context.nodes.len();
        let mut index = limit >> width;
        if index == 0 {
            return None;
        }
        let mut pending = self.clone();
        let mut updates = [(0usize, 0u8); 15];
        let path = &mut updates[..usize::from(width)];
        for slot in path.iter_mut() {
            let (bit, next) = pending.step(lane, context.nodes[index])?;
            *slot = (index, next);
            index = index * 2 + usize::from(bit);
        }
        for &(i, next) in path.iter() {
            context.nodes[i] = next;
        }
        *self = pending;
        Some((index - limit) as u16)
    }
}

// Android 2.26.43.72 x86_64 libsuperpack.so at 0x63b0. Indexed by state plus bit.
const TRANSITION: [u8; 256] = [
    0, 0, 2, 2, 4, 100, 102, 6, 4, 100, 102, 6, 8, 104, 106, 10, 12, 104, 106, 14, 16, 104, 106,
    18, 20, 108, 110, 22, 24, 108, 110, 26, 28, 108, 110, 30, 32, 112, 114, 34, 36, 112, 114, 38,
    40, 112, 114, 42, 44, 116, 118, 46, 48, 116, 118, 50, 52, 120, 122, 54, 56, 120, 122, 58, 60,
    120, 122, 62, 64, 124, 126, 66, 68, 124, 126, 70, 72, 128, 130, 74, 76, 132, 134, 78, 80, 132,
    134, 82, 84, 132, 134, 86, 88, 136, 138, 90, 92, 136, 138, 94, 96, 140, 142, 98, 100, 144, 146,
    102, 104, 144, 146, 106, 108, 148, 150, 110, 112, 148, 150, 114, 116, 152, 154, 118, 120, 156,
    158, 122, 124, 156, 158, 126, 128, 160, 162, 130, 132, 164, 166, 134, 136, 164, 166, 138, 140,
    168, 170, 142, 144, 168, 170, 146, 148, 176, 178, 150, 152, 176, 178, 154, 156, 180, 182, 158,
    160, 180, 182, 162, 164, 188, 190, 166, 168, 188, 190, 170, 172, 192, 194, 174, 176, 192, 194,
    178, 180, 200, 202, 182, 184, 200, 202, 186, 188, 204, 206, 190, 192, 208, 210, 194, 196, 208,
    210, 198, 200, 216, 218, 202, 204, 216, 218, 206, 208, 220, 222, 210, 212, 224, 226, 214, 216,
    228, 230, 218, 220, 232, 234, 222, 224, 236, 238, 226, 228, 236, 238, 230, 232, 244, 246, 234,
    236, 244, 246, 238, 240, 248, 250, 242, 244, 252, 254, 246, 248, 254, 252, 250,
];
// Android 2.26.43.72 x86_64 libsuperpack.so at 0x64b0. All reachable states are even.
const PROBABILITY: [u8; 128] = [
    0, 1, 5, 251, 5, 251, 5, 251, 5, 251, 6, 250, 6, 250, 6, 250, 7, 249, 7, 249, 8, 248, 8, 248,
    8, 248, 9, 247, 9, 247, 10, 246, 11, 245, 11, 245, 12, 244, 12, 244, 13, 243, 14, 242, 15, 241,
    15, 241, 16, 240, 17, 239, 18, 238, 19, 237, 20, 236, 21, 235, 22, 234, 24, 232, 25, 231, 26,
    230, 28, 228, 29, 227, 31, 225, 33, 223, 34, 222, 36, 220, 38, 218, 40, 216, 42, 214, 45, 211,
    47, 209, 50, 206, 52, 204, 55, 201, 58, 198, 61, 195, 65, 191, 68, 188, 72, 184, 76, 180, 80,
    176, 84, 172, 88, 168, 93, 163, 98, 158, 103, 153, 109, 147, 115, 141, 121, 135, 128, 128,
];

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
    let (_, _, streams) = super::parse(data)?;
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

    #[test]
    fn mixed_adaptive_schedule() {
        // strings_en.spo, offset stream, first block at payload byte 64.
        // Synthetic schedule checked against the independent table reader.
        let mut block = Block {
            range: Range {
                offset: 64,
                bytes: 10,
                profile: 14,
            },
            lanes: [65536, 103043, 1296448, 65536, 354088, 994020, 65536, 65536],
            input: &[0xd7, 0, 0, 0x79, 0x36, 0x4e, 0x92, 0x0f, 0x38, 0x63],
        };
        let mut ctx = Context::new(8).unwrap();
        for (i, (symbol, used)) in [
            (0, 1),
            (2, 2),
            (0, 2),
            (0, 3),
            (2, 4),
            (21, 5),
            (0, 6),
            (20, 7),
            (1, 7),
            (0, 7),
            (5, 8),
            (2, 8),
            (1, 8),
            (57, 9),
            (73, 9),
            (0, 10),
        ]
        .into_iter()
        .enumerate()
        {
            let lane = i % 8;
            let value = if i % 3 == 0 {
                block.decision(lane, &mut ctx, 1).map(u16::from)
            } else {
                block.symbol(lane, &mut ctx, 1 + lane as u8)
            };
            assert_eq!((value, block.consumed()), (Some(symbol), used));
        }
    }

    #[test]
    fn short_input_does_not_train_a_partial_path() {
        let mut b = Block {
            range: Range {
                offset: 0,
                bytes: 1,
                profile: 12,
            },
            lanes: [65536; 8],
            input: &[5],
        };
        assert!(Context::new(0).is_none());
        assert!(Context::new(16).is_none());
        let mut ctx = Context::new(15).unwrap();
        let before = ctx.clone();
        assert_eq!(b.symbol(0, &mut ctx, 15), None);
        assert_eq!(b.symbol(8, &mut ctx, 1), None);
        assert_eq!(b.decision(0, &mut ctx, 32768), None);
        assert_eq!(b.consumed(), 0);
        assert_eq!(b.lanes, [65536; 8]);
        assert_eq!(ctx, before);
        assert_eq!(b.symbol(0, &mut ctx, 1), Some(0));
        assert_ne!(ctx, before);
        assert_eq!(b.consumed(), 1);
    }
}
