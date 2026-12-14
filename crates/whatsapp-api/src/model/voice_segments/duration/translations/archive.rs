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
}

fn number(data: &mut &[u8]) -> Option<usize> {
    usize::try_from(u64::from_le_bytes(take(data)?)).ok()
}

struct Stream<'a> {
    method: u8,
    size: usize,
    payload: &'a [u8],
}

/// Inspect an unzipped .spo member for one ordinary Android resource.
/// The decoder must limit XZ output to the supplied byte count. None means
/// unsupported structure, invalid ID, or failure reading selected streams.
/// This neither decodes the text pool nor authenticates the complete archive.
pub fn inspect(
    data: &[u8],
    id: u32,
    mut xz: impl FnMut(&[u8], usize) -> Option<Vec<u8>>,
) -> Option<Vec<Row>> {
    if !(0x7f12_0000..=0x7f12_565f).contains(&id) {
        return None;
    }
    let key = (id - 0x7f12_0000 + 0x374) as u16;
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
        rest = rest.get(13..)?;
        let (payload, next) = rest.split_at_checked(compressed)?;
        streams.push(Stream {
            method,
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
    // Only the row directory, lengths and delta-coded IDs need XZ. Never
    // allocate according to the declared text pool or offset stream sizes.
    let mut decode = |s: &Stream| {
        if s.method != 1 || s.size > 128 * 1024 || !s.payload.starts_with(b"\xfd7zXZ\0") {
            return None;
        }
        let bytes = xz(s.payload, s.size)?;
        (bytes.len() == s.size).then_some(bytes)
    };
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
        ids = ids.get(2 * row.plural..)?;
    }
    Some(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Identity decoder behind the XZ signature isolates the column layout.
    fn fixture() -> Vec<u8> {
        let mut b = vec![0, 1, 0xc0, 0x50, 1, 0xaf, 0xab, 5, 129, 0, 0, 0, 1];
        b.resize(56, 0);
        b.extend(b"strings_en.pack\0pack\0");
        b.extend(100u64.to_le_bytes());
        b.extend([0; 8]);
        b.extend(2u32.to_le_bytes());
        let mut meta = vec![1, 0, 22, 0, 0, 0, 0, 42, 0, 0, 0];
        meta.extend(b"en-GB\0\0");
        meta.extend([0, 0, 0, 0, 0, 2, 0, 0]);
        for (i, column) in [
            vec![0; 58],
            vec![0; 8],
            vec![0, 5, 0, 9],
            vec![3, 0x74, 0x52, 0x73],
            meta,
        ]
        .into_iter()
        .enumerate()
        {
            if i > 0 {
                b.extend([0; 4]);
            }
            b.extend([0; 8]);
            b.extend((column.len() as u64).to_le_bytes());
            b.extend((6 + column.len() as u64).to_le_bytes());
            b.push(1);
            b.extend([0; 13]);
            b.extend(b"\xfd7zXZ\0");
            b.extend(column);
        }
        let size = b.len() as u64;
        b[16..24].copy_from_slice(&size.to_le_bytes());
        b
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
                length: Some(5)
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
}
