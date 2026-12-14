//! Offline counterpart of Android 2.26.43.72 AAL.A02 direct ZIP writing.
use super::{PackArchive, PackArchiveError as Error, PackMedia, StickerMetadata, animation};
use std::io::{Cursor, Read, Write};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

/// A new local WAS archive. The original pack is unchanged.
pub struct PackAnimationRewrite {
    /// Private WAS bytes, independent of the outer sticker pack.
    pub bytes: Vec<u8>,
    /// Source entries excluded by the writer, excluding a replaced override.
    pub omitted_entries: usize,
}
impl std::fmt::Debug for PackAnimationRewrite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PackAnimationRewrite([redacted])")
    }
}

// Both 9IN.A02 and AAL.A02 use ZipInputStream.getNextEntry, which
// follows physical local headers even when the central directory differs.
pub(super) fn stream_order(zip: &mut ZipArchive<Cursor<&[u8]>>) -> Result<Vec<usize>, Error> {
    if zip.len() > super::MAX_RECORDS {
        return Err(Error::Limit);
    }
    if zip.has_duplicate_names() {
        return Err(Error::Label);
    }
    if zip.has_overlapping_entries().map_err(|_| Error::Invalid)? {
        return Err(Error::Invalid);
    }
    let mut positions = Vec::with_capacity(zip.len());
    for i in 0..zip.len() {
        positions.push((
            zip.by_index_raw(i)
                .map_err(|_| Error::Invalid)?
                .header_start(),
            i,
        ));
    }
    positions.sort_unstable();
    Ok(positions.into_iter().map(|(_, i)| i).collect())
}

impl PackArchive {
    /// Produce a new WAS file from an already validated sticker, with the
    /// supplied metadata as its sole override. The caller validates the
    /// rebuilt media before any bytes are returned. No file is replaced.
    pub fn rewrite_animation_metadata(
        &self,
        index: usize,
        metadata: &StickerMetadata,
        was_limit_bytes: u64,
        validate: impl FnOnce(&[u8]) -> bool,
    ) -> Result<PackAnimationRewrite, Error> {
        let source = self.sticker(index).ok_or(Error::Missing)?;
        if self.handlers[index] != Some(PackMedia::Was) && !self.lottie[index] {
            return Err(Error::Media);
        }
        let encoded = metadata.metadata_bytes().map_err(|_| Error::Invalid)?;
        // AAL.A00 0014..004e checks a 1 MiB budget. Require a complete
        // write and enough space for the reader's final block.
        if encoded.len() > 1_048_576 || encoded.len() as u64 + super::BLOCK > was_limit_bytes {
            return Err(Error::Limit);
        }
        let result = rewrite(source, &encoded)?;
        // Refuse an unreadable result, including a lost animation entry.
        let loaded = animation::load(&result.bytes, was_limit_bytes).ok_or(Error::Invalid)?;
        if !loaded.overridden || !validate(&result.bytes) {
            return Err(Error::Media);
        }
        Ok(result)
    }
}

fn rewrite(source: &[u8], encoded: &[u8]) -> Result<PackAnimationRewrite, Error> {
    let mut input = ZipArchive::new(Cursor::new(source)).map_err(|_| Error::Invalid)?;
    let order = stream_order(&mut input)?;
    let mut out = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut total = encoded.len() as u64;
    let mut omitted_entries =
        order.len() - usize::from(input.index_for_name(animation::OVERRIDE).is_some());
    // AAL.A02 00f4..011a starts at one, stopping at 20 or the old override.
    for &i in order.iter().take(19) {
        let mut entry = input.by_index(i).map_err(|_| Error::Invalid)?;
        let name = std::str::from_utf8(entry.name_raw()).map_err(|_| Error::Label)?;
        if name == animation::OVERRIDE {
            break;
        }
        if entry.is_symlink()
            || !super::relative(name.strip_suffix('/').unwrap_or(name))
            || entry
                .unix_mode()
                .is_some_and(|m| !matches!(m & 0o170000, 0 | 0o100000 | 0o040000))
        {
            return Err(Error::Label);
        }
        let size = entry.size();
        // AAL.A02 0128..0164 checks 5,000,000 bytes per entry.
        if size > 5_000_000 || total + size > super::MAX_BYTES {
            return Err(Error::Limit);
        }
        total += size;
        if entry.is_dir() {
            if size != 0 {
                return Err(Error::Invalid);
            }
            out.add_directory(name, options)
                .map_err(|_| Error::Invalid)?;
        } else {
            out.start_file(name, options).map_err(|_| Error::Invalid)?;
            let copied = std::io::copy(&mut entry.by_ref().take(size + 1), &mut out)
                .map_err(|_| Error::Invalid)?;
            if copied != size {
                return Err(Error::Invalid);
            }
        }
        omitted_entries -= 1;
    }
    out.start_file(animation::OVERRIDE, options)
        .map_err(|_| Error::Invalid)?;
    out.write_all(encoded).map_err(|_| Error::Invalid)?;
    let bytes = out.finish().map_err(|_| Error::Invalid)?.into_inner();
    if bytes.len() as u64 > super::MAX_BYTES {
        return Err(Error::Limit);
    }
    Ok(PackAnimationRewrite {
        bytes,
        omitted_entries,
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::{archive, pack};
    use super::*;
    const BODY: &str = "animation/animation.json";
    fn open(data: &[u8]) -> PackArchive {
        let mut p = pack(&["a.was"]);
        p.stickers[0].mime_type = "application/was".into();
        p.read_archive(&archive(&[("a.was", data)]), 64, |_, _| true)
            .unwrap()
    }
    fn metadata() -> StickerMetadata {
        StickerMetadata::from_webp_metadata(br#"{"premium":3}"#).unwrap()
    }
    #[test]
    fn replacement_preserves_animation_and_reports_trailing_loss() {
        let input = archive(&[
            (BODY, b"{}"),
            ("asset", b"123"),
            (animation::OVERRIDE, b"{}"),
            ("tail", b"x"),
        ]);
        let old = open(&input);
        let result = old
            .rewrite_animation_metadata(0, &metadata(), 16384, |b| b != input)
            .unwrap();
        assert_eq!(old.sticker(0), Some(input.as_slice()));
        assert_eq!(result.omitted_entries, 1);
        assert_eq!(format!("{result:?}"), "PackAnimationRewrite([redacted])");
        let new = open(&result.bytes);
        assert_eq!(
            new.sticker_metadata(0, 16384, |_| panic!())
                .unwrap()
                .premium,
            3
        );
        assert_eq!(
            new.content_sha256_base64(0, 16384),
            old.content_sha256_base64(0, 16384)
        );
        let mut zip = ZipArchive::new(Cursor::new(&result.bytes)).unwrap();
        assert_eq!(
            zip.file_names().map(Result::unwrap).collect::<Vec<_>>(),
            [BODY, "asset", animation::OVERRIDE]
        );
        let mut data = Vec::new();
        zip.by_name("asset")
            .unwrap()
            .read_to_end(&mut data)
            .unwrap();
        assert_eq!(data, b"123");
    }
    #[test]
    fn copy_limit_reserves_twentieth_position_for_override() {
        let names: Vec<_> = (0..21).map(|i| format!("entry-{i}")).collect();
        for n in 17..=21 {
            let mut entries: Vec<(&str, &[u8])> = vec![(BODY, b"{}")];
            entries.extend(names[..n].iter().map(|s| (s.as_str(), b"".as_slice())));
            let result = open(&archive(&entries))
                .rewrite_animation_metadata(0, &metadata(), 16384, |_| true)
                .unwrap();
            assert_eq!(result.omitted_entries, n.saturating_sub(18));
            let zip = ZipArchive::new(Cursor::new(result.bytes)).unwrap();
            assert_eq!(zip.len(), (n + 2).min(20));
            assert_eq!(
                zip.file_names_raw().last(),
                Some(animation::OVERRIDE.as_bytes())
            );
        }
    }
    #[test]
    fn physical_order_wins_over_reversed_directory() {
        let mut input = archive(&[(BODY, b"{}"), (animation::OVERRIDE, b"{}")]);
        // Reverse the two central records without moving either local file.
        let indices: Vec<_> = input
            .windows(4)
            .enumerate()
            .filter_map(|(i, v)| (v == b"PK\x01\x02").then_some(i))
            .collect();
        assert_eq!(indices.len(), 2);
        let end = input.windows(4).position(|w| w == b"PK\x05\x06").unwrap();
        input[indices[0]..end].rotate_left(indices[1] - indices[0]);
        let mut zip = ZipArchive::new(Cursor::new(input.as_slice())).unwrap();
        let order = stream_order(&mut zip).unwrap();
        assert_eq!(order[0], zip.index_for_name(BODY).unwrap());
        let result = open(&input)
            .rewrite_animation_metadata(0, &metadata(), 16384, |_| true)
            .unwrap();
        assert_eq!(result.omitted_entries, 0);
        assert!(open(&result.bytes).animation(0, 16384).unwrap().overridden);
    }
    #[test]
    fn invalid_or_refused_outputs_are_not_returned() {
        let valid = open(&archive(&[(BODY, b"{}")]));
        assert_eq!(
            valid
                .rewrite_animation_metadata(0, &metadata(), 16384, |_| false)
                .unwrap_err(),
            Error::Media
        );
        assert_eq!(
            valid
                .rewrite_animation_metadata(0, &metadata(), 8192, |_| panic!())
                .unwrap_err(),
            Error::Limit
        );
        let early = open(&archive(&[(animation::OVERRIDE, b"{}"), (BODY, b"{}")]));
        assert_eq!(
            early
                .rewrite_animation_metadata(0, &metadata(), 16384, |_| panic!())
                .unwrap_err(),
            Error::Invalid
        );
        let unsafe_path = open(&archive(&[(BODY, b"{}"), ("../x", b"x")]));
        assert_eq!(
            unsafe_path
                .rewrite_animation_metadata(0, &metadata(), 16384, |_| panic!())
                .unwrap_err(),
            Error::Label
        );
    }
}
