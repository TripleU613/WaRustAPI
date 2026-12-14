//! Offline index of Android 2.26.43.72 single-member translation archives.
//! Layout inferred from all 62 strings assets. This reads metadata only.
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

fn parse(data: &[u8]) -> Option<(usize, Vec<Stream<'_>>)> {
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
    rest = rest.get(8..)?;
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
    Some((total, streams))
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

    // Observed method 42 framing in Android 2.26.43.72. The first integer
    // describes the full offset column only in the 32-bit profile.
    fn framed(&self, index: usize) -> bool {
        let mut body = self.payload;
        let Some(magic) = take::<8>(&mut body) else {
            return false;
        };
        if !body.ends_with(&[0, 0]) {
            return false;
        }
        let value = match take::<1>(&mut body) {
            Some([0xfd]) => integer(&mut body),
            Some([0xfe]) => word(&mut body),
            _ => None,
        };
        match (index, self.width) {
            (0, 8) => {
                magic == [0xfd, 0x34, 7, 0x34, 0x77, 2, 9, 4]
                    && value.is_some()
                    && body.starts_with(&[16, 2])
            }
            (1, 32) => {
                magic == [0xfd, 0x34, 7, 0x34, 0x77, 2, 2, 3]
                    && value == Some(self.size)
                    && self.size.is_multiple_of(4)
                    && matches!(body, [15 | 20 | 21, 4, 1, 1, 3, ..])
            }
            _ => false,
        }
    }
}

/// Results for a single Superpack stream. Checksums detect corruption only.
#[derive(Debug, PartialEq)]
pub struct StreamCheck {
    /// Method from the outer descriptor.
    pub method: u8,
    /// Declared uncompressed byte count.
    pub size: usize,
    /// Expected seed-zero XXH64 of the uncompressed column.
    pub checksum: u64,
    /// False for method 42, where only framing is checked.
    pub verified: bool,
}

/// Verify every XZ stream, including the text pool if present, and validate
/// method 42 framing. The caller must bound decoder output by the given size.
/// Returns None on unsupported layouts, decode errors or checksum mismatch.
pub fn audit(
    data: &[u8],
    mut xz: impl FnMut(&[u8], usize) -> Option<Vec<u8>>,
) -> Option<Vec<StreamCheck>> {
    let (_, streams) = parse(data)?;
    let mut result = Vec::new();
    for (index, stream) in streams.iter().enumerate() {
        let verified = match stream.method {
            1 => {
                stream.checked_xz(4 * 1024 * 1024, &mut xz)?;
                true
            }
            42 if stream.framed(index) => false,
            _ => return None,
        };
        result.push(StreamCheck {
            method: stream.method,
            size: stream.size,
            checksum: stream.checksum,
            verified,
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
    let (total, streams) = parse(data)?;
    // Only the row directory, lengths and delta-coded IDs need XZ. Never
    // allocate according to the declared text pool or offset stream sizes.
    let mut decode = |s: &Stream| s.checked_xz(128 * 1024, &mut xz);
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
    for row in &mut rows {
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
            let mut previous = 0;
            for i in 0..count {
                let slot = slots.next()?;
                if slot >= 6 || (i == 0 && slot != 0) || (i > 0 && slot <= previous) {
                    return None;
                }
                previous = slot;
                let length = u16::from_be_bytes(take(&mut sizes)?);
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

    #[test]
    fn method_42_offset_width_and_size() {
        let mut s = Stream {
            method: 42,
            width: 32,
            checksum: 0,
            size: 4740,
            payload: &[
                0xfd, 0x34, 7, 0x34, 0x77, 2, 2, 3, 0xfe, 0x84, 0x12, 15, 4, 1, 1, 3, 0, 0,
            ],
        };
        assert!(s.framed(1));
        assert!(!s.framed(0));
        s.size += 4;
        assert!(!s.framed(1));
    }
}
