//! Android 2.26.43.72 FgC.invoke and 90t.A00 to A8a.A02.
use super::{PackArchive, PackMedia};
use crate::{
    Error, Result,
    store::sticker_pack::{InstalledSticker, PackInstallation},
};
use std::collections::HashMap;

impl PackArchive {
    /// Stage a validated archive for encrypted storage, preserving its manifest
    /// identity and row order. Authenticate before reading the archive. The
    /// supplied decoder receives file bytes only when animation is unresolved.
    /// Missing required files fail before invoking the decoder.
    pub fn installation(
        &self,
        was_limit_bytes: u64,
        mut frames: impl FnMut(&[u8]) -> Option<u32>,
    ) -> Result<PackInstallation<'_>> {
        if self.pack_id.is_empty()
            || (self.tray_required && self.tray.is_none())
            || self.stickers.iter().any(Option::is_none)
        {
            return Err(Error::invalid(
                "sticker_pack",
                "incomplete installation manifest",
            ));
        }
        let mut rows = Vec::with_capacity(self.stickers.len());
        let mut contents = HashMap::new();
        let mut by_hash = HashMap::new();
        for (i, file) in self.stickers.iter().enumerate() {
            let file = file.ok_or_else(|| Error::invalid("sticker_pack", "missing sticker"))?;
            let entry = &self.files[file];
            let info = self
                .sticker_info(i)
                .ok_or_else(|| Error::invalid("sticker_pack", "missing metadata"))?;
            let digest = entry.digest();
            by_hash.insert(digest, entry.bytes.as_slice());
            // 90t.A00 017e..01d6 chooses the content hasher from A1K.A05.
            // Same file, different manifest handlers must not share this value.
            let content = match self.handlers[i] {
                None => None,
                Some(media) => contents
                    .entry((file, matches!(media, PackMedia::Was)))
                    .or_insert_with(|| self.content_sha256_base64(i, was_limit_bytes))
                    .clone(),
            };
            // FgC.invoke 01a0..01d6 -> A1K.A03/A02 -> AHF.A0C/A09.
            // Preserve empty strings as well as repeated manifest labels.
            let (emojis, accessibility) = &self.labels[i];
            rows.push(InstalledSticker {
                plain_file_hash: Some(digest.to_owned()),
                hash_of_image_part: content,
                mime_type: Some(self.mime_types[i].clone()),
                emojis: Some(emojis.clone()),
                accessibility_text: Some(accessibility.clone()),
                is_lottie: self.lottie[i],
                width: i32::from(info.nominal_size[0]),
                height: i32::from(info.nominal_size[1]),
                ..Default::default()
            });
        }
        PackInstallation::from_archive(self.pack_id.clone(), rows, self, |row| {
            let bytes = by_hash.get(row.plain_file_hash.as_deref()?)?;
            frames(bytes)
        })
        .map(|plan| plan.with_details(self.details.clone()))
    }
}
