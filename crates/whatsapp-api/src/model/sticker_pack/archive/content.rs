//! Android 2.26.43.72 sticker content hashes. Inputs are already validated.
use crate::registration::token::standard_base64_padded as encode;
use sha2::{Digest, Sha256};

// WebpUtils$Companion.A01 reads a reusable four-byte buffer, checking
// EXIF in it and across the previous block before committing that block.
fn visual(bytes: &[u8]) -> &[u8] {
    let data = bytes.get(8..).unwrap_or_default();
    let mut block = [0; 4];
    for (i, next) in data.chunks(4).enumerate() {
        let prev = block;
        block[..next.len()].copy_from_slice(next);
        for overlap in 0..4 {
            if prev[4 - overlap..] == b"EXIF"[..overlap]
                && block[..4 - overlap] == b"EXIF"[overlap..]
            {
                return &data[..i * 4 - overlap];
            }
        }
    }
    data
}

// 9ey.A00 uses Android Base64.DEFAULT. Accept skipped characters and
// unpadded tails, rejecting misplaced or incomplete padding.
fn decode(value: &[u8]) -> Option<Vec<u8>> {
    let mut result = Vec::new();
    let mut bits = 0;
    let mut buf = 0u16;
    let mut pad = 0;
    for &b in value {
        let n = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => {
                pad += 1;
                continue;
            }
            _ => continue,
        };
        if pad > 0 {
            return None;
        }
        buf = (buf << 6) | u16::from(n);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            result.push((buf >> bits) as u8);
        }
    }
    matches!((bits, pad), (0, 0) | (2, 0 | 1) | (4, 0 | 2)).then_some(result)
}

fn sound(bytes: &[u8]) -> Option<Vec<u8>> {
    // WebpUtils$Companion.A00 scans the last 4096 Latin-1 characters.
    let tail = &bytes[bytes.len().saturating_sub(4096)..];
    let key = br#""sound-sha256""#;
    let start = tail.windows(key.len()).rposition(|w| w == key)?;
    if !tail[..start].windows(4).any(|w| w == b"EXIF") {
        return None;
    }
    let skip = |b: &&u8| matches!(**b, 9..=13 | 28..=32 | 160);
    let value = &tail[start + key.len()..];
    let mut iter = value.iter().skip_while(skip);
    if iter.next() != Some(&b':') {
        return None;
    }
    let mut iter = iter.skip_while(skip);
    if iter.next() != Some(&b'"') {
        return None;
    }
    let mut raw = Vec::new();
    let mut seen = false;
    for &b in iter {
        match b {
            b'"' => return if seen { decode(&raw) } else { None },
            b'\\' => {}
            _ if raw.len() == 64 => return None,
            _ => raw.push(b),
        }
        seen = true;
    }
    None
}

pub(super) fn webp(bytes: &[u8]) -> String {
    let hash = Sha256::digest(visual(bytes));
    match sound(bytes) {
        Some(audio) => encode(
            &Sha256::new()
                .chain_update(hash)
                .chain_update(audio)
                .finalize(),
        ),
        None => encode(&hash),
    }
}

// ABT.A01 counts literal braces, including those inside strings. Only
// the first match is removed. Preserve the original order and spelling.
fn strip(text: &mut String, key: &str) -> Option<()> {
    let Some(pos) = text.find(key) else {
        return Some(());
    };
    let mut from = pos;
    let first = matches!(pos.checked_sub(1).map(|i| text.as_bytes()[i]), Some(b'{'));
    if !first && pos > 0 && text.as_bytes()[pos - 1] == b',' {
        from -= 1;
    }
    let mut depth = 1;
    let start = pos + key.len();
    for (i, &b) in text.as_bytes()[start..].iter().enumerate() {
        match b {
            b'{' => depth += 1,
            b'}' => depth -= 1,
            _ => continue,
        }
        if depth == 0 {
            let mut end = start + i + 1;
            if first && text.as_bytes().get(end) == Some(&b',') {
                end += 1;
            }
            text.replace_range(from..end, "");
            return Some(());
        }
    }
    None
}

pub(super) fn was(bytes: &[u8], limit: u64) -> Option<String> {
    use std::io::{Cursor, Read};
    // 9IN.A02 searches the initial entry and up to 20 successors.
    // The override entry never contributes to 9zN.A00 (9Hy.A03).
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).ok()?;
    if zip.len() > super::MAX_RECORDS
        || zip.has_duplicate_names()
        || zip.has_overlapping_entries().ok()?
    {
        return None;
    }
    let name = "animation/animation.json";
    if zip.index_for_name(name)? > 20 {
        return None;
    }
    let entry = zip.by_name(name).ok()?;
    let size = entry.size();
    // 9IN.A00 budgets one more 8192-byte read. Local expansion cap
    // and complete-entry requirement avoid hashing truncated animations.
    if !entry.is_file()
        || entry.is_symlink()
        || size == 0
        || size > 8 * 1024 * 1024
        || size + super::BLOCK > limit
    {
        return None;
    }
    let mut text = String::new();
    entry.take(size + 1).read_to_string(&mut text).ok()?;
    if text.len() as u64 != size {
        return None;
    }
    // ABT.A0A runs A01 in order. It strips whitespace even in strings.
    text.retain(|c| !c.is_whitespace());
    strip(&mut text, r#""metadata":{"#)?;
    strip(&mut text, r#""userMetadata":{"#)?;
    Some(encode(&Sha256::digest(text.as_bytes())))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn marker_crosses_every_block_alignment() {
        for n in 0..16 {
            let mut data = b"RIFF1234WEBP".to_vec();
            data.extend(vec![b'x'; n]);
            let expected = encode(&Sha256::digest(&data[8..]));
            assert_eq!(webp(&data), expected);
            data.extend_from_slice(b"EXIFignored");
            assert_eq!(webp(&data), expected);
        }
    }
    #[test]
    fn sound_is_scoped_to_the_tail_and_last_key() {
        let mut data = br#"RIFF1234WEBPEXIF"sound-sha256":"YQ==","sound-sha256" : "Yg==""#.to_vec();
        let mut bytes = Sha256::digest(b"WEBP").to_vec();
        bytes.push(b'b');
        assert_eq!(webp(&data), encode(&Sha256::digest(&bytes)));
        data.extend_from_slice(br#""sound-sha256":"a""#);
        assert_eq!(webp(&data), encode(&Sha256::digest(b"WEBP")));
        data.extend_from_slice(br#""sound-sha256":"Yg==""#);
        data.extend([0; 4096]);
        assert_eq!(webp(&data), encode(&Sha256::digest(b"WEBP")));
        assert_eq!(sound(br#""sound-sha256":"Yg==""#), None);
        assert_eq!(sound(br#"EXIF"sound-sha256":"""#), None);
        assert_eq!(sound(br#"EXIF"sound-sha256":"\/w==""#), Some(vec![255]));
    }
}
