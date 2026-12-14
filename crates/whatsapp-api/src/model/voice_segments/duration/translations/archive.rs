//! Offline index of Android 2.26.43.72 single-member translation archives.
//! Layout inferred from all 62 strings assets. Full reconstruction supports XZ and mode 9 pools.
pub mod method42;
use super::super::{integer, take, word};

/// One locale in a compressed application text archive.
#[derive(Debug, PartialEq)]
pub struct Row {
    /// Pack directory tag.
    pub tag: String,
    /// Number of non-quantity strings.
    pub plain: usize,
    /// Number of quantity groups.
    pub plural: usize,
    /// Encoded length for the selected plain ID, absent for a missing override.
    pub length: Option<u16>,
    /// Direct encoded lengths for other, zero, one, two, few, many.
    /// Missing variants stay absent even when the renderer would use other.
    pub forms: [Option<u16>; 6],
}

impl Row {
    /// Look up one ID in this row only, using the unpacked member from the
    /// same archive. Quantity lookup falls back to the group's other form.
    pub fn lookup(
        &self,
        pack: &[u8],
        id: u32,
        category: Option<super::super::Quantity>,
    ) -> Option<String> {
        let selected = super::Translations {
            asset: String::new(),
            parents: vec![self.tag.clone()],
        };
        match category {
            None => selected.get(pack, id),
            Some(q) => selected.quantity(pack, id, q),
        }
    }
}
fn number(data: &mut &[u8]) -> Option<usize> {
    usize::try_from(u64::from_le_bytes(take(data)?)).ok()
}

use xxhash_rust::xxh64::xxh64;

struct Stream<'a> {
    method: u8,
    width: u8,
    checksum: u64,
    size: usize,
    payload: &'a [u8],
}

fn parse(data: &[u8]) -> Option<(usize, u64, Vec<Stream<'_>>)> {
    // Single file, common version, declared archive length, and two C strings.
    if data.get(..8)? != [0, 1, 0xc0, 0x50, 1, 0xaf, 0xab, 5]
        || integer(&mut data.get(12..)?)? != 1
        || number(&mut data.get(16..)?)? != data.len()
    {
        return None;
    }
    let mut rest = data.get(56..)?;
    let end = rest.iter().position(|&b| b == 0)?;
    let name = rest
        .get(..end)?
        .strip_prefix(b"strings_")?
        .strip_suffix(b".pack")?;
    if name.is_empty() || !name.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'-') {
        return None;
    }
    rest = rest.get(end..)?.strip_prefix(b"\0pack\0")?;
    let total = number(&mut rest)?;
    let checksum = u64::from_le_bytes(take(&mut rest)?);
    if !matches!(integer(&mut rest)?, 2 | 3) {
        return None;
    }
    let mut streams = Vec::new();
    while !rest.is_empty() {
        if streams.len() >= 8 {
            return None;
        }
        rest = rest.get(8..)?;
        let size = number(&mut rest)?;
        let compressed = number(&mut rest)?;
        let [method] = take(&mut rest)?;
        let [width] = take(&mut rest)?;
        let checksum = u64::from_le_bytes(take(&mut rest)?);
        rest = rest.get(4..)?;
        let (payload, next) = rest.split_at_checked(compressed)?;
        streams.push(Stream {
            method,
            width,
            checksum,
            size,
            payload,
        });
        rest = if next.is_empty() {
            next
        } else {
            next.get(4..)?
        };
    }
    if !matches!(streams.len(), 5 | 8) {
        return None;
    }
    Some((total, checksum, streams))
}

impl Stream<'_> {
    fn checked_xz(
        &self,
        limit: usize,
        xz: &mut impl FnMut(&[u8], usize) -> Option<Vec<u8>>,
    ) -> Option<Vec<u8>> {
        if self.method != 1 || self.size > limit || !self.payload.starts_with(b"\xfd7zXZ\0") {
            return None;
        }
        let bytes = xz(self.payload, self.size)?;
        // libsuperpack stream header +26, seed zero. Checked against all
        // 386 XZ streams, including the 17 XZ text pools.
        (bytes.len() == self.size && xxh64(&bytes, 0) == self.checksum).then_some(bytes)
    }
}

/// Results for a single Superpack stream. Checksums detect corruption only.
#[derive(Debug, PartialEq)]
pub struct StreamCheck {
    /// Method from the outer descriptor.
    pub method: u8,
    /// Declared output bound. Mode 9 can emit fewer bytes.
    pub size: usize,
    /// Expected seed-zero XXH64 of the uncompressed column.
    pub checksum: u64,
    /// Actual byte count after decoding.
    pub decoded_bytes: usize,
    /// True after successful checksum verification.
    pub verified: bool,
    /// Both compressed blocks for method 42, absent for XZ.
    pub blocks: Option<[method42::Range; 2]>,
}

/// Decode every column and verify its checksum after validating
/// method 42 framing. The caller must bound decoder output by the given size.
/// Returns None on unsupported layouts, decode errors or checksum mismatch.
pub fn audit(
    data: &[u8],
    mut xz: impl FnMut(&[u8], usize) -> Option<Vec<u8>>,
) -> Option<Vec<StreamCheck>> {
    let (_, _, streams) = parse(data)?;
    let mut result = Vec::new();
    for (index, stream) in streams.iter().enumerate() {
        let mut decoded_bytes = stream.size;
        let blocks = match stream.method {
            1 => {
                stream.checked_xz(4 * 1024 * 1024, &mut xz)?;
                None
            }
            42 => {
                if index == 1 {
                    method42::decode(stream)?;
                } else {
                    decoded_bytes = method42::pool(stream)?.len();
                }
                Some(method42::parse(stream, index)?.map(|b| b.range()))
            }
            _ => return None,
        };
        result.push(StreamCheck {
            method: stream.method,
            size: stream.size,
            checksum: stream.checksum,
            decoded_bytes,
            verified: true,
            blocks,
        });
    }
    Some(result)
}

/// Inspect an unzipped .spo member for one plain or plural Android resource.
/// The decoder must limit XZ output to the supplied byte count. None means
/// unsupported structure, invalid ID, or failure reading selected streams.
/// This neither decodes the text pool nor authenticates the complete archive.
pub fn inspect(
    data: &[u8],
    id: u32,
    mut xz: impl FnMut(&[u8], usize) -> Option<Vec<u8>>,
) -> Option<Vec<Row>> {
    // 0Fc.A0N and 0GL.A02 occupy adjacent pack key ranges.
    let key = match id {
        0x7f10_0000..=0x7f10_0373 => (id - 0x7f10_0000) as u16,
        0x7f12_0000..=0x7f12_565f => (id - 0x7f12_0000 + 0x374) as u16,
        _ => return None,
    };
    let (total, _, streams) = parse(data)?;
    walk(total, &streams, key, &mut xz, None)
}

/// Reassemble a translation .pack for Translations::get and quantity.
/// Supports XZ and mode 9 text pools with mode 2 offsets. Returns None for unsupported
/// archives or any column or whole-member checksum failure. The callback
/// must bound XZ output to the requested number of bytes.
pub fn unpack(data: &[u8], mut xz: impl FnMut(&[u8], usize) -> Option<Vec<u8>>) -> Option<Vec<u8>> {
    let (total, checksum, streams) = parse(data)?;
    let text = if streams[0].method == 42 {
        method42::pool(&streams[0])?
    } else {
        streams[0].checked_xz(4 * 1024 * 1024, &mut xz)?
    };
    let offsets = method42::decode(&streams[1])?;
    let mut pack = Pack {
        bytes: Vec::new(),
        offsets: &offsets,
        cursor: 0,
        text: &text,
    };
    // A quantity key forces the same traversal to include every form.
    walk(total, &streams, 0, &mut xz, Some(&mut pack))?;
    pack.finish(total, checksum)
}

struct Pack<'a> {
    bytes: Vec<u8>,
    offsets: &'a [u32],
    cursor: usize,
    text: &'a [u8],
}

impl Pack<'_> {
    // 0Pr.<init> and 0Pq.A00: little-endian offset and byte length.
    // Offsets follow record order within each row, including its variants.
    fn pointer(&mut self, length: u16) -> Option<()> {
        let index = &mut self.cursor;
        let offset = *self.offsets.get(*index)?;
        self.text
            .get(offset as usize..)?
            .get(..usize::from(length))?;
        *index += 1;
        self.bytes.extend(offset.to_le_bytes());
        self.bytes.extend(length.to_le_bytes());
        Some(())
    }
    fn finish(mut self, total: usize, checksum: u64) -> Option<Vec<u8>> {
        self.bytes.extend(self.text);
        (self.cursor == self.offsets.len()
            && self.bytes.len() == total
            && xxh64(&self.bytes, 0) == checksum)
            .then_some(self.bytes)
    }
}

fn walk(
    total: usize,
    streams: &[Stream<'_>],
    key: u16,
    xz: &mut impl FnMut(&[u8], usize) -> Option<Vec<u8>>,
    mut pack: Option<&mut Pack<'_>>,
) -> Option<Vec<Row>> {
    // Only the row directory, lengths and delta-coded IDs need XZ. Never
    // allocate according to the declared text pool or offset stream sizes.
    let mut decode = |s: &Stream| s.checked_xz(128 * 1024, xz);
    let meta = decode(
        streams[3..]
            .iter()
            .find(|s| matches!(s.size, 26 | 41 | 56))?,
    )?;
    let mut header = meta.as_slice();
    let count = word(&mut header)?;
    if !(1..=3).contains(&count)
        || integer(&mut header)? != 11 + 11 * count
        || take::<1>(&mut header)?[0] > 1
    {
        return None;
    }
    let pool = integer(&mut header)?;
    let (directory, mut counts) = header.split_at_checked(count * 11)?;
    if counts.len() != 4 * count || pool > total {
        return None;
    }
    let mut rows = Vec::new();
    let mut plain = 0;
    let mut plural = 0;
    for entry in directory.as_chunks::<11>().0 {
        let tag = std::str::from_utf8(&entry[..7])
            .ok()?
            .trim_end_matches('\0');
        if tag.is_empty() || !tag.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return None;
        }
        let n = usize::from(u16::from_be_bytes(take(&mut counts)?));
        let p = usize::from(u16::from_be_bytes(take(&mut counts)?));
        plain += n;
        plural += p;
        rows.push(Row {
            tag: tag.to_owned(),
            plain: n,
            plural: p,
            length: None,
            forms: [None; 6],
        });
    }
    // 0Pr.<init> row widths and one 32-bit offset per ordinary/variant string.
    let offsets = streams[1].size;
    if !offsets.is_multiple_of(4) || offsets / 4 > total {
        return None;
    }
    let variants = (offsets / 4).checked_sub(plain)?;
    if variants > 6 * plural || pool != meta.len() + 8 * plain + 3 * plural + 7 * variants {
        return None;
    }
    let lengths = decode(&streams[2])?;
    let ids = decode(
        streams[3..]
            .iter()
            .find(|s| s.size == 2 * (plain + plural))?,
    )?;
    if lengths.len() != 2 * plain {
        return None;
    }
    // The count and selector columns can have equal widths for locales
    // with only "other". Counts are nonzero, selectors start at zero.
    let mut group_sizes = Vec::new();
    let mut selectors = Vec::new();
    let mut form_lengths = Vec::new();
    if key < 0x374 && plural != 0 {
        if variants < plural {
            return None;
        }
        for stream in &streams[3..] {
            if stream.size == plural || stream.size == variants {
                let bytes = decode(stream)?;
                if bytes.first() == Some(&0) {
                    selectors = bytes;
                } else {
                    group_sizes = bytes;
                }
            } else if stream.size == 2 * variants {
                form_lengths = decode(stream)?;
            }
        }
        if group_sizes.len() != plural
            || selectors.len() != variants
            || form_lengths.len() != 2 * variants
        {
            return None;
        }
    }
    let mut groups = group_sizes.into_iter();
    let mut slots = selectors.into_iter();
    let mut sizes = form_lengths.as_slice();
    let mut ids = ids.as_slice();
    let mut lengths = lengths.as_slice();
    if let Some(p) = pack.as_mut() {
        p.bytes.extend(&meta[..11 + 11 * count]);
    }
    for row in &mut rows {
        if let Some(p) = pack.as_mut() {
            p.bytes.extend((row.plain as u16).to_le_bytes());
            p.bytes.extend((row.plural as u16).to_le_bytes());
        }
        let mut current = 0u16;
        for _ in 0..row.plain {
            let delta = u16::from_be_bytes(take(&mut ids)?);
            if delta == 0 {
                return None;
            }
            current = current.checked_add(delta)?;
            if !(0x374..=0x59d3).contains(&current) {
                return None;
            }
            let length = u16::from_be_bytes(take(&mut lengths)?);
            if let Some(p) = pack.as_mut() {
                p.bytes.extend(current.to_le_bytes());
                p.pointer(length)?;
            }
            if current == key {
                row.length = Some(length);
            }
        }
        if key >= 0x374 {
            ids = ids.get(2 * row.plural..)?;
            continue;
        }
        // First quantity delta wraps from the final ordinary key. The
        // delta accumulator resets only at the next locale boundary.
        for index in 0..row.plural {
            let delta = u16::from_be_bytes(take(&mut ids)?);
            let next = current.wrapping_add(delta);
            if next >= 0x374 || (index > 0 && next <= current) {
                return None;
            }
            current = next;
            let count = groups.next()?;
            if !(1..=6).contains(&count) {
                return None;
            }
            if let Some(p) = pack.as_mut() {
                p.bytes.extend(current.to_le_bytes());
                p.bytes.push(count);
            }
            let mut previous = 0;
            for i in 0..count {
                let slot = slots.next()?;
                if slot >= 6 || (i == 0 && slot != 0) || (i > 0 && slot <= previous) {
                    return None;
                }
                previous = slot;
                let length = u16::from_be_bytes(take(&mut sizes)?);
                if let Some(p) = pack.as_mut() {
                    p.bytes.push(slot);
                    p.pointer(length)?;
                }
                if current == key {
                    row.forms[usize::from(slot)] = Some(length);
                }
            }
        }
    }
    if !sizes.is_empty() {
        return None;
    }
    Some(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn member_checksum_covers_reordered_pointers_and_text() {
        let make = || Pack {
            bytes: vec![],
            offsets: &[2, 0],
            cursor: 0,
            text: b"abc",
        };
        let mut p = make();
        assert_eq!(p.pointer(2), None);
        p.pointer(1).unwrap();
        p.pointer(2).unwrap();
        let expected = b"\x02\0\0\0\x01\0\0\0\0\0\x02\0abc";
        let hash = xxh64(expected, 0);
        assert_eq!(p.finish(expected.len(), hash).unwrap(), expected);
        let mut p = make();
        p.pointer(1).unwrap();
        p.pointer(2).unwrap();
        assert!(p.finish(expected.len(), hash ^ 1).is_none());
    }
    // Identity decoder behind the XZ signature isolates the column layout.
    fn fixture() -> Vec<u8> {
        archive(None)
    }
    fn archive(slots: Option<Vec<u8>>) -> Vec<u8> {
        let mut b = vec![0, 1, 0xc0, 0x50, 1, 0xaf, 0xab, 5, 129, 0, 0, 0, 1];
        b.resize(56, 0);
        b.extend(b"strings_en.pack\0pack\0");
        b.extend(100u64.to_le_bytes());
        b.extend([0; 8]);
        b.extend(2u32.to_le_bytes());
        let mut meta = vec![1, 0, 22, 0, 0, 0, 0, 42, 0, 0, 0];
        meta.extend(b"en-GB\0\0");
        meta.extend([0, 0, 0, 0, 0, 2, 0, 0]);
        let mut columns = vec![
            vec![0; 58],
            vec![0; 8],
            vec![0, 5, 0, 9],
            vec![3, 0x74, 0x52, 0x73],
        ];
        if let Some(forms) = slots {
            let n = forms.len();
            meta[7] += 3 + 7 * n as u8;
            meta[25] = 1;
            columns[1].resize(8 + 4 * n, 0);
            columns[3].extend(0u16.wrapping_sub(0x55e7).to_be_bytes());
            columns.push((1..=n as u16).flat_map(u16::to_be_bytes).collect());
            columns.push(forms);
            columns.push(vec![n as u8]);
        }
        columns.push(meta);
        for (i, column) in columns.into_iter().enumerate() {
            if i > 0 {
                b.extend([0; 4]);
            }
            b.extend([0; 8]);
            b.extend((column.len() as u64).to_le_bytes());
            b.extend((6 + column.len() as u64).to_le_bytes());
            b.push(1);
            b.push(8);
            b.extend(xxh64(&column, 0).to_le_bytes());
            b.extend([0; 4]);
            b.extend(b"\xfd7zXZ\0");
            b.extend(column);
        }
        let size = b.len() as u64;
        b[16..24].copy_from_slice(&size.to_le_bytes());
        b
    }

    #[test]
    fn offsets_follow_rows_across_plural_groups() {
        use super::super::super::Quantity;
        let mut meta = vec![2, 0, 33, 0, 0, 0, 0, 67, 0, 0, 0];
        meta.extend(b"aa\0\0\0\0\0");
        meta.extend(0u32.to_le_bytes());
        meta.extend(b"bb\0\0\0\0\0");
        meta.extend(22u32.to_le_bytes());
        meta.extend([0, 1, 0, 1, 0, 1, 0, 0]);
        let columns = [
            vec![],
            vec![0; 12],
            vec![0, 1, 0, 1],
            vec![3, 116, 252, 140, 3, 116],
            vec![0, 1],
            vec![0],
            vec![1],
            meta,
        ];
        let payloads: Vec<_> = columns
            .iter()
            .map(|v| [b"\xfd7zXZ\0".as_slice(), v].concat())
            .collect();
        let streams: Vec<_> = columns
            .iter()
            .zip(&payloads)
            .map(|(v, payload)| Stream {
                method: 1,
                width: 8,
                checksum: xxh64(v, 0),
                size: v.len(),
                payload,
            })
            .collect();
        let mut p = Pack {
            bytes: vec![],
            offsets: &[0, 1, 2],
            cursor: 0,
            text: b"abc",
        };
        let rows = walk(
            70,
            &streams,
            0,
            &mut |x, _| Some(x[6..].to_vec()),
            Some(&mut p),
        )
        .unwrap();
        p.bytes.extend(p.text);
        assert_eq!(
            rows[0]
                .lookup(&p.bytes, 0x7f100000, Some(Quantity::Other))
                .as_deref(),
            Some("b")
        );
        assert_eq!(
            rows[1].lookup(&p.bytes, 0x7f120000, None).as_deref(),
            Some("c")
        );
    }

    #[test]
    fn reconstructed_row_uses_plain_and_form_offsets() {
        use super::super::super::Quantity;
        let data = archive(Some(vec![0, 2]));
        let (total, _, streams) = parse(&data).unwrap();
        let mut p = Pack {
            bytes: vec![],
            offsets: &[0, 5, 14, 15],
            cursor: 0,
            text: b"hello123456789xyz",
        };
        let rows = walk(
            total,
            &streams,
            0,
            &mut |x, _| Some(x[6..].to_vec()),
            Some(&mut p),
        )
        .unwrap();
        p.bytes.extend(p.text);
        let row = &rows[0];
        assert_eq!(
            row.lookup(&p.bytes, 0x7f120000, None).as_deref(),
            Some("hello")
        );
        assert_eq!(
            row.lookup(&p.bytes, 0x7f100000, Some(Quantity::One))
                .as_deref(),
            Some("yz")
        );
        assert_eq!(
            row.lookup(&p.bytes, 0x7f100000, Some(Quantity::Few))
                .as_deref(),
            Some("x")
        );
    }

    #[test]
    fn wrapped_group_key_and_equal_width_columns() {
        let forms = |slots| {
            inspect(&archive(Some(slots)), 0x7f100000, |x, _| {
                Some(x[6..].to_vec())
            })
            .map(|v| v[0].forms)
        };
        assert_eq!(
            forms(vec![0]),
            Some([Some(1), None, None, None, None, None])
        );
        assert_eq!(
            forms(vec![0, 2, 5]),
            Some([Some(1), None, Some(2), None, None, Some(3)])
        );
        for invalid in [vec![0, 0], vec![1], vec![0, 6], vec![0, 3, 2]] {
            assert_eq!(forms(invalid), None);
        }
    }
    #[test]
    fn delta_ids_and_missing_overrides() {
        let b = fixture();
        let read = |id| {
            inspect(&b, id, |x, _| Some(x[6..].to_vec()))
                .unwrap()
                .remove(0)
        };
        assert_eq!(
            read(0x7f120000),
            Row {
                tag: "en-GB".into(),
                plain: 2,
                plural: 0,
                length: Some(5),
                forms: [None; 6]
            }
        );
        assert_eq!(read(0x7f125273).length, Some(9));
        assert_eq!(read(0x7f125274).length, None);
    }

    #[test]
    fn incomplete_streams_are_rejected() {
        let b = fixture();
        for n in 24..b.len() {
            let mut truncated = b[..n].to_vec();
            truncated[16..24].copy_from_slice(&(n as u64).to_le_bytes());
            assert!(inspect(&truncated, 0x7f125273, |x, _| Some(x[6..].to_vec())).is_none());
        }
        assert!(inspect(&b, 0x7f125273, |_, _| Some(vec![])).is_none());
        assert!(inspect(&b, 0x7f125660, |_, _| panic!()).is_none());
    }

    #[test]
    fn rejects_same_size_corruption() {
        let data = fixture();
        let decode = |x: &[u8], _: usize| Some(x[6..].to_vec());
        assert_eq!(audit(&data, decode).unwrap().len(), 5);
        let mut wrong = data.clone();
        *wrong.last_mut().unwrap() ^= 1;
        assert!(inspect(&wrong, 0x7f125273, decode).is_none());
        assert!(audit(&wrong, decode).is_none());
        let first = data.windows(6).position(|v| v == b"\xfd7zXZ\0").unwrap();
        wrong = data;
        wrong[first + 6] ^= 1;
        assert!(inspect(&wrong, 0x7f125273, decode).is_some());
        assert!(audit(&wrong, decode).is_none());
    }
}
