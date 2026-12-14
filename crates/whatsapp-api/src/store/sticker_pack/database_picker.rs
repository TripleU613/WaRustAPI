//! Android 2.26.43.72 A8a.A03 and Ak7.compare selector 28.
use super::{
    InstalledPack, InstalledSticker, PickerContent, PickerSticker, PickerVisibility, ReadTx,
    Result, provider::loader::read_metadata,
};
use crate::model::sticker_pack::{PackAnimation, StickerMetadata, StickerTrait};

/// Typed row from a single pack query. File paths remain inert labels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatabaseSticker {
    /// Position before sorting. Used to look up encrypted attachment slots.
    pub source_slot: usize,
    /// Nullable order_in_pack, with null mapped to -1 by A8a.A03.
    pub order: i32,
    /// Database columns with display properties refreshed in memory.
    pub sticker: InstalledSticker,
    /// Effective display metadata, when available.
    pub metadata: Option<StickerMetadata>,
}

impl DatabaseSticker {
    /// Normalize nullable integer cursor values. 0MQ.A06 accepts only one.
    pub fn from_cursor(
        source_slot: usize,
        mut sticker: InstalledSticker,
        order: Option<i32>,
        premium: Option<i32>,
        avatar: Option<i32>,
        fun: Option<i32>,
        lottie: Option<i32>,
    ) -> Self {
        sticker.is_avatar = avatar == Some(1);
        sticker.is_fun_sticker = fun == Some(1);
        sticker.is_lottie = lottie == Some(1);
        sticker.premium = premium.unwrap_or(0);
        Self {
            source_slot,
            order: order.unwrap_or(-1),
            sticker,
            metadata: None,
        }
    }

    /// 8uD.A05 fresh-file branch. WAS uses original properties for AHF.A04
    /// even if an override supplied different display metadata.
    pub fn refresh_media(&mut self, bytes: &[u8], was_limit_bytes: u64) {
        let row = &mut self.sticker;
        let was = row.is_lottie || row.mime_type.as_deref() == Some("application/was");
        let (meta, premium) = if was {
            let Some(animation) = PackAnimation::from_installed(bytes, was_limit_bytes) else {
                return;
            };
            (
                animation.effective_metadata(),
                animation
                    .original_metadata()
                    .is_some_and(|m| m.premium == 1),
            )
        } else {
            let meta = read_metadata(bytes);
            let premium = meta.as_ref().is_some_and(|m| m.premium == 1);
            (meta, premium)
        };
        if premium {
            row.premium = 1;
        }
        if let Some(m) = meta {
            row.is_fun_sticker = m.traits.contains(&StickerTrait::Ai);
            row.is_avatar = m.traits.contains(&StickerTrait::Avatar);
            row.avatar_template_id.clone_from(&m.avatar_template);
            if !PackAnimation::blank_label(&m.accessibility_text) {
                row.accessibility_text = Some(m.accessibility_text.clone());
            }
            if !m.emojis.is_empty() {
                row.emojis = Some(m.emojis.join(" "));
            }
            self.metadata = Some(m);
        }
    }
}

/// Sorted database rows and indices into that sorted list.
#[derive(Debug, PartialEq, Eq)]
pub struct DatabasePicker {
    /// All hydrated rows before picker deduplication.
    pub rows: Vec<DatabaseSticker>,
    /// Retained and ready positions in rows.
    pub content: PickerContent,
}

impl DatabasePicker {
    /// Project one pack's typed cursor in query order. Equal ranks retain
    /// cursor order. Only then does StickerPackFlow.A01 remove duplicates.
    pub fn project(
        id: &str,
        mut rows: Vec<DatabaseSticker>,
        visibility: PickerVisibility<'_>,
        progress: Option<i32>,
    ) -> Self {
        rows.sort_by_key(|r| r.order);
        let input = rows
            .iter()
            .map(|r| {
                let m = r.metadata.as_ref();
                PickerSticker {
                    a0k: Some(id),
                    labels: [
                        m.and_then(|m| m.pack_id.as_deref()),
                        m.and_then(|m| m.publisher.as_deref()),
                    ],
                    file_hash: r.sticker.plain_file_hash.as_deref(),
                    record_flag: r.sticker.premium,
                    metadata_flag: m.map(|m| m.premium),
                }
            })
            .collect::<Vec<_>>();
        let content = PickerContent::project(&input, visibility, progress);
        Self { rows, content }
    }

    /// Read the encrypted equivalent of A8a.A03. A missing pack produces an
    /// empty view. The local store preserves order as vector position.
    pub fn read(
        tx: &ReadTx<'_>,
        id: &str,
        visibility: PickerVisibility<'_>,
        progress: Option<i32>,
        was_limit_bytes: u64,
    ) -> Result<Self> {
        let mut rows = Vec::new();
        if let Some(pack) = InstalledPack::read(tx, id)? {
            for (slot, sticker) in pack.rows().iter().enumerate() {
                let mut row = DatabaseSticker {
                    source_slot: slot,
                    order: i32::try_from(slot).map_err(|_| {
                        crate::Error::invalid("sticker_pack", "slot exceeds Android order range")
                    })?,
                    sticker: sticker.clone(),
                    metadata: None,
                };
                if let Some(bytes) = pack.sticker_bytes(tx, slot)? {
                    row.refresh_media(&bytes, was_limit_bytes);
                }
                rows.push(row);
            }
        }
        Ok(Self::project(id, rows, visibility, progress))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn policy() -> PickerVisibility<'static> {
        PickerVisibility {
            pack_flag: 0,
            pack_type: "first_party",
            bsy: Some(false),
        }
    }
    #[test]
    fn sort_before_dedup_and_preserve_ties() {
        let row = |slot, hash: &str, rank, premium| {
            DatabaseSticker::from_cursor(
                slot,
                InstalledSticker {
                    plain_file_hash: Some(hash.into()),
                    ..Default::default()
                },
                rank,
                premium,
                Some(2),
                Some(1),
                None,
            )
        };
        let rows = vec![
            row(0, "a", Some(i32::MAX), None),
            row(1, "b", None, Some(2)),
            row(2, "a", Some(-1), Some(1)),
            row(3, "c", Some(i32::MIN), None),
        ];
        let picker = DatabasePicker::project("pack", rows, policy(), None);
        assert_eq!(
            picker
                .rows
                .iter()
                .map(|r| r.source_slot)
                .collect::<Vec<_>>(),
            [3, 1, 2, 0]
        );
        assert_eq!(picker.content.retained, [0, 1, 2]);
        assert_eq!(picker.content.visible, Some(vec![0, 1]));
        let first = &picker.rows[0].sticker;
        assert_eq!(first.premium, 0);
        assert!(!first.is_avatar && first.is_fun_sticker && !first.is_lottie);
    }
    #[test]
    fn was_refresh_uses_original_premium_and_effective_labels() {
        use std::io::{Cursor, Write};
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, json) in [
            (
                "animation/animation.json",
                r#"{"customProps":{"premium":1}}"#,
            ),
            (
                "animation/animation.json.overridden_metadata",
                r#"{"premium":0,"sticker-pack-id":"override","is-ai-sticker":1}"#,
            ),
        ] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(json.as_bytes()).unwrap();
        }
        let bytes = zip.finish().unwrap().into_inner();
        let mut row =
            DatabaseSticker::from_cursor(0, Default::default(), None, None, None, None, Some(1));
        row.refresh_media(&bytes, 1);
        assert!(row.metadata.is_none());
        row.refresh_media(&bytes, 1 << 20);
        assert_eq!(row.sticker.premium, 1);
        assert!(row.sticker.is_fun_sticker);
        assert_eq!(row.metadata.unwrap().pack_id.as_deref(), Some("override"));
    }
}
