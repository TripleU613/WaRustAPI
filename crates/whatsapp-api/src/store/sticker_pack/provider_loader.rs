//! Android 2.26.43.72 Ari.invokeSuspend(36) -> A8w.A06 -> A8w.A03.
use super::super::{PickerContent, PickerSticker, PickerVisibility};
use super::{Index, ProviderFlowEntry, ProviderFlowRow, ReadTx, Result, Table, file_key, verify};
use crate::model::sticker_pack::StickerMetadata;
use std::collections::HashMap;

impl ProviderFlowRow {
    /// Load the installed provider branch in one encrypted read snapshot.
    /// Returned positions refer to cached_sticker slots in this transaction.
    /// No resolver call, cache repair or installation occurs. Missing or invalid
    /// media empties the list. Store failures propagate to the caller.
    pub fn load_cached(
        self,
        tx: &ReadTx<'_>,
        progress: &HashMap<String, i32>,
        visibility: PickerVisibility<'_>,
    ) -> Result<(ProviderFlowEntry, PickerContent)> {
        let current = progress.get(&self.id.encoded()).copied();
        let content = self.id.cached_content(tx, current, visibility)?;
        Ok((
            ProviderFlowEntry {
                row: self,
                progress: current,
            },
            content,
        ))
    }
}
impl super::ProviderPackId {
    pub(in crate::store::sticker_pack) fn cached_content(
        &self,
        tx: &ReadTx<'_>,
        progress: Option<i32>,
        visibility: PickerVisibility<'_>,
    ) -> Result<PickerContent> {
        let key = self.encoded();
        let index = Index::read(tx)?;
        // A8w.A03 requires a header and a nonempty ADu.A06 result. A8w.A06
        // folds the failed pack lookup into an empty sticker list.
        let hashes = index
            .files
            .get(&key)
            .filter(|_| index.packs.contains_key(&key))
            .map(Vec::as_slice)
            .unwrap_or_default();
        let mut metadata = Vec::with_capacity(hashes.len());
        for (slot, hash) in hashes.iter().enumerate() {
            let Some(bytes) = tx.get(Table::Checkpoints, &file_key(tx.store, &key, slot), 1)?
            else {
                return Ok(PickerContent::project(&[], visibility, progress));
            };
            if verify(&bytes, hash).is_err() {
                return Ok(PickerContent::project(&[], visibility, progress));
            }
            metadata.push(read_metadata(&bytes));
        }
        // ADu.A02 00a0 and 014a set A0I and A0K. ABC.A02 maps A01/A03
        // to pack ID/publisher and A07 to premium. Missing ABC is allowed.
        let stickers = hashes
            .iter()
            .zip(&metadata)
            .map(|(hash, m)| PickerSticker {
                a0k: Some(&key),
                file_hash: Some(hash),
                labels: [
                    m.as_ref().and_then(|m| m.pack_id.as_deref()),
                    m.as_ref().and_then(|m| m.publisher.as_deref()),
                ],
                metadata_flag: m.as_ref().map(|m| m.premium),
                ..Default::default()
            })
            .collect::<Vec<_>>();
        Ok(PickerContent::project(&stickers, visibility, progress))
    }
}

fn number(bytes: &[u8]) -> Option<usize> {
    usize::try_from(u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?)).ok()
}

// Only decode the bounded, little-endian one-entry TIFF layout produced by
// provider_metadata::embed. Android's native WebP reader may accept others.
pub(in crate::store::sticker_pack) fn read_metadata(bytes: &[u8]) -> Option<StickerMetadata> {
    if !bytes.starts_with(b"RIFF")
        || bytes.get(8..12)? != b"WEBP"
        || number(&bytes[4..])? != bytes.len() - 8
    {
        return None;
    }
    let mut rest = &bytes[12..];
    while !rest.is_empty() {
        let header = rest.get(..8)?;
        let len = number(&header[4..])?;
        let padded = len.checked_add(8 + (len & 1))?;
        let chunk = rest.get(..padded)?;
        if &header[..4] == b"EXIF" {
            let exif = &chunk[8..8 + len];
            let fields = exif.strip_prefix(b"II\x2a\0\x08\0\0\0\x01\0AW\x07\0")?;
            let payload = fields.get(8..)?;
            if number(fields)? != payload.len() || number(&fields[4..])? != 22 {
                return None;
            }
            return StickerMetadata::from_webp_metadata(payload);
        }
        rest = &rest[padded..];
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_metadata_reader_checks_offsets_padding_and_length() {
        let payload = br#"{"sticker-pack-id":"id","sticker-pack-publisher":"p","premium":1}"#;
        let mut bytes = b"RIFF0000WEBPJUNK\x01\0\0\0X\0EXIF".to_vec();
        bytes.extend(((22 + payload.len()) as u32).to_le_bytes());
        bytes.extend(b"II\x2a\0\x08\0\0\0\x01\0AW\x07\0");
        bytes.extend((payload.len() as u32).to_le_bytes());
        bytes.extend(22u32.to_le_bytes());
        bytes.extend(payload);
        if payload.len() % 2 == 1 {
            bytes.push(0);
        }
        let len = (bytes.len() - 8) as u32;
        bytes[4..8].copy_from_slice(&len.to_le_bytes());
        let m = read_metadata(&bytes).unwrap();
        assert_eq!(m.pack_id.as_deref(), Some("id"));
        assert_eq!(m.publisher.as_deref(), Some("p"));
        assert_eq!(m.premium, 1);
        for end in 0..bytes.len() {
            assert!(read_metadata(&bytes[..end]).is_none());
        }
        for pos in [16, 26, 44, 48] {
            let mut invalid = bytes.clone();
            invalid[pos..pos + 4].fill(255);
            assert!(read_metadata(&invalid).is_none());
        }
    }
}
