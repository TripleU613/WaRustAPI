//! Encrypted local custom pack snapshots. Android 2.26.43.72 A8a.A02,
//! ABH.A04 and AEC.A08 supply the fields, order and transaction boundary.
#[cfg(feature = "sticker-archives")]
mod provider_fetch;
#[cfg(feature = "sticker-archives")]
pub use provider_fetch::{ProviderCursor, ProviderPackage, ProviderResolver};
#[cfg(feature = "sticker-archives")]
mod provider_metadata;
#[cfg(feature = "sticker-archives")]
pub use provider_metadata::{ProviderFile, ProviderInstallation, ProviderSource};
#[cfg(feature = "sticker-archives")]
mod provider_tray;
#[cfg(feature = "sticker-archives")]
pub use provider_tray::{ProviderMedia, ProviderTray, TrayReview};
mod provider_input;
pub use provider_input::{ProviderImport, ProviderMetadata, ProviderRow, ProviderWebp};
#[cfg(feature = "sticker-archives")]
mod database_picker;
#[cfg(feature = "sticker-archives")]
mod picker_snapshot;
#[cfg(feature = "sticker-render")]
mod was_clip;
#[cfg(feature = "sticker-render")]
mod was_gradient;
#[cfg(feature = "sticker-render")]
mod was_motion;
#[cfg(feature = "sticker-render")]
mod was_paint;
#[cfg(feature = "sticker-render")]
mod was_remap;
#[cfg(feature = "sticker-render")]
mod was_repeat;
#[cfg(feature = "sticker-render")]
mod was_scheduler;
#[cfg(feature = "sticker-render")]
mod was_skew;
#[cfg(feature = "sticker-render")]
mod was_star;
#[cfg(feature = "sticker-render")]
mod was_tray;
#[cfg(feature = "sticker-archives")]
pub use picker_snapshot::{PickerRequest, PickerSnapshot, PickerSource, PickerTray};
#[cfg(feature = "sticker-render")]
pub use was_scheduler::{TrayMarker, TrayRange, TrayRepeat, TrayScheduler, TrayState, TrayTick};
#[cfg(feature = "sticker-render")]
pub use was_tray::TrayPlayback;
mod provider;
#[cfg(feature = "sticker-archives")]
mod provider_content;
#[cfg(feature = "sticker-archives")]
pub use database_picker::{DatabasePicker, DatabaseSticker};
#[cfg(feature = "sticker-archives")]
pub use provider::{
    ProviderFlow, ProviderFlowEntry, ProviderFlowEvent, ProviderFlowRow, ProviderRefresh,
};
pub use provider::{ProviderMapping, ProviderPack, ProviderSticker};
#[cfg(feature = "sticker-archives")]
pub use provider_content::{PickerContent, PickerSticker, PickerVisibility};
mod uninstall;
pub use uninstall::{PackUninstall, ProviderPackId, UninstallCause};
mod seen;
pub use seen::{SectionSource, SeenChange, TraySection};
mod catalog;
pub use catalog::{PackDetails, PackOrder, PackOrderSave, PackRemoval};
mod media;
use super::{ProtocolStore, ReadTx, Table, WriteTx};
use crate::{
    Error, Result,
    model::sticker_pack::{CustomPackMerge, PackHeader, PackRowFacts, ReactionSticker},
};
pub use media::PackInstallation;
use serde::{Deserialize, Serialize};

/// Private A8a.A02 sticker columns. The parent supplies sticker_pack_id and
/// the vector position supplies order_in_pack. No media bytes are read here.
#[derive(Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledSticker {
    /// AHF.A0I.
    pub plain_file_hash: Option<String>,
    /// AHF.A0D.
    pub encrypted_file_hash: Option<String>,
    /// AHF.A0G.
    pub media_key: Option<String>,
    /// AHF.A0H.
    pub mime_type: Option<String>,
    /// AHF.A02.
    pub height: i32,
    /// AHF.A05.
    pub width: i32,
    /// AHF.A0E.
    pub file_path: Option<String>,
    /// AHF.A00.
    pub file_size: i32,
    /// AHF.A0L.
    pub url: Option<String>,
    /// AHF.A0B.
    pub direct_path: Option<String>,
    /// AHF.A0C.
    pub emojis: Option<String>,
    /// AHF.A0F.
    pub hash_of_image_part: Option<String>,
    /// AHF.A0Q.
    pub is_avatar: bool,
    /// AHF.A0M.
    pub is_fun_sticker: bool,
    /// AHF.A04.
    pub premium: i32,
    /// AHF.A06 result, normalized on installation.
    pub is_lottie: bool,
    /// AHF.A0A.
    pub avatar_template_id: Option<String>,
    /// AHF.A09.
    pub accessibility_text: Option<String>,
}
impl std::fmt::Debug for InstalledSticker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("InstalledSticker([redacted])")
    }
}
impl InstalledSticker {
    fn identity(&self, index: usize) -> ReactionSticker<'_> {
        ReactionSticker {
            index,
            file_hash: self.plain_file_hash.as_deref(),
            content_hash: self.hash_of_image_part.as_deref(),
            file: self.file_path.as_deref(),
            ..Default::default()
        }
    }
}

/// A single encrypted installed pack. Prepare edits outside the transaction
/// and keep the original for the compare-and-save check.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledPack {
    id: String,
    #[serde(default)]
    details: PackDetails,
    tray: Option<String>,
    header: PackHeader,
    rows: Vec<InstalledSticker>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    media: Option<media::MediaIndex>,
}
impl std::fmt::Debug for InstalledPack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InstalledPack")
            .field("rows", &self.rows.len())
            .finish_non_exhaustive()
    }
}

fn key(store: &ProtocolStore, id: &str) -> Result<Vec<u8>> {
    if id.is_empty() {
        return Err(Error::invalid("sticker_pack", "missing pack ID"));
    }
    let mut key = b"custom-sticker-pack:".to_vec();
    key.extend(store.blinded_index(
        Table::Checkpoints,
        format!("custom-sticker-pack:{id}").as_bytes(),
    ));
    Ok(key)
}

impl InstalledPack {
    /// Import existing rows in pack order. Preserve any existing duplicates.
    /// Provide file lengths and decoded WebP frame counts from local media.
    pub fn prepare(
        id: String,
        tray: Option<String>,
        mut rows: Vec<InstalledSticker>,
        length: impl FnMut(&str) -> std::io::Result<u64>,
        mut frames: impl FnMut(&InstalledSticker) -> Option<u32>,
    ) -> Self {
        for row in &mut rows {
            row.is_lottie |= row.mime_type.as_deref() == Some("application/was");
        }
        let ids: Vec<_> = rows
            .iter()
            .enumerate()
            .map(|(i, r)| r.identity(i))
            .collect();
        let plan = CustomPackMerge::from_prepared(&ids, &[]);
        let mut animated = false;
        let header = plan.header(
            tray.as_deref(),
            |r| {
                let row = &rows[r.index];
                let count = if !animated && !row.is_lottie {
                    frames(row)
                } else {
                    None
                };
                animated |= row.is_lottie || count.is_some_and(|n| n > 1);
                PackRowFacts {
                    size: row.file_size,
                    animated: row.is_lottie,
                    was: false,
                    frames: count,
                }
            },
            length,
        );
        Self {
            id,
            tray,
            header,
            rows,
            media: None,
            details: PackDetails::default(),
        }
    }
    /// ABH.A04 appends new content in selection order. Recompute the header
    /// before opening a write transaction. Input rows must already be prepared.
    pub fn append(
        &self,
        prepared: &[InstalledSticker],
        length: impl FnMut(&str) -> std::io::Result<u64>,
        frames: impl FnMut(&InstalledSticker) -> Option<u32>,
    ) -> Self {
        let old: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .map(|(i, r)| r.identity(i))
            .collect();
        let new: Vec<_> = prepared
            .iter()
            .enumerate()
            .map(|(i, r)| r.identity(i))
            .collect();
        let plan = CustomPackMerge::from_prepared(&old, &new);
        let mut rows = self.rows.clone();
        rows.extend(plan.additions().map(|(_, r)| prepared[r.index].clone()));
        Self::prepare(self.id.clone(), self.tray.clone(), rows, length, frames)
            .with_details(self.details.clone())
    }
    /// AEC.A08 header columns.
    pub fn header(&self) -> &PackHeader {
        &self.header
    }
    /// Stickers in order_in_pack order.
    pub fn rows(&self) -> &[InstalledSticker] {
        &self.rows
    }
    /// Reopen a pack from an account snapshot.
    pub fn read(tx: &ReadTx<'_>, id: &str) -> Result<Option<Self>> {
        let pack = tx.get_json::<Self>(Table::Checkpoints, &key(tx.store, id)?, 1)?;
        if pack.as_ref().is_some_and(|p| p.id != id) {
            return Err(Error::invalid("sticker_pack", "inconsistent pack ID"));
        }
        Ok(pack)
    }
    /// Pass None for a new installation or the exact prior snapshot for an
    /// update. False means a stale or missing record. Propagate transaction
    /// failures to roll back. Only the enclosing store commit makes this durable.
    /// Use PackInstallation::save for packs with attached media.
    pub fn save(&self, tx: &mut WriteTx<'_>, expected: Option<&Self>) -> Result<bool> {
        if self.media.is_some() || expected.is_some_and(|p| p.media.is_some()) {
            return Err(Error::invalid(
                "sticker_pack",
                "attached media requires a complete installation",
            ));
        }
        let k = key(tx.store, &self.id)?;
        let current = tx.get_json::<Self>(Table::Checkpoints, &k, 1)?;
        if current.as_ref() != expected {
            return Ok(false);
        }
        catalog::register(tx, &self.id, false)?;
        tx.put_json(Table::Checkpoints, &k, 1, self)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        model::ids::AccountId,
        store::{MasterKey, OpenOptions, StaticKeySource},
    };
    use std::sync::Arc;
    fn sticker(hash: &str) -> InstalledSticker {
        InstalledSticker {
            plain_file_hash: Some(hash.into()),
            hash_of_image_part: Some(hash.into()),
            file_size: 11,
            accessibility_text: Some("private-sticker-label".into()),
            ..Default::default()
        }
    }
    #[test]
    fn pack_is_atomic_private_and_stale_edits_cannot_replace_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pack.redb");
        let open = |create| {
            ProtocolStore::open(OpenOptions {
                path: path.clone(),
                account_id: AccountId::new("fixture").unwrap(),
                key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([34; 32]))),
                create,
            })
            .unwrap()
        };
        let store = open(true);
        let id = "private-sticker-pack-id";
        let old = InstalledPack::prepare(
            id.into(),
            Some("tray".into()),
            vec![sticker("old")],
            |_| Ok(2),
            |_| Some(1),
        );
        let new = old.append(
            &[sticker("old"), sticker("new"), sticker("new")],
            |_| Ok(2),
            |_| Some(2),
        );
        assert_eq!(new.rows().len(), 2);
        assert_eq!(new.header().size, 24);
        assert!(new.header().animated);
        assert_ne!(old.header().image_data_hash, new.header().image_data_hash);
        assert!(store.write(|tx| old.save(tx, None)).unwrap());
        assert!(!store.write(|tx| new.save(tx, None)).unwrap());
        let rollback: Result<()> = store.write(|tx| {
            assert!(new.save(tx, Some(&old))?);
            Err(Error::invalid("sticker_pack", "rollback fixture"))
        });
        assert!(rollback.is_err());
        drop(store);
        let store = open(false);
        assert_eq!(
            store
                .read(|tx| InstalledPack::read(tx, id))
                .unwrap()
                .as_ref(),
            Some(&old)
        );
        assert!(store.write(|tx| new.save(tx, Some(&old))).unwrap());
        assert!(!store.write(|tx| old.save(tx, Some(&old))).unwrap());
        drop(store);
        let bytes = std::fs::read(&path).unwrap();
        for needle in [id, "private-sticker-label"] {
            assert!(!bytes.windows(needle.len()).any(|b| b == needle.as_bytes()));
            assert!(!format!("{new:?}{:?}", new.rows()).contains(needle));
        }
        let store = open(false);
        assert_eq!(
            store.read(|tx| InstalledPack::read(tx, id)).unwrap(),
            Some(new)
        );
        assert!(
            store
                .read(|tx| InstalledPack::read(tx, "other"))
                .unwrap()
                .is_none()
        );
    }
    #[test]
    fn was_normalizes_and_skips_later_frame_probes() {
        let mut row = sticker("x");
        row.mime_type = Some("application/was".into());
        let pack = InstalledPack::prepare(
            "p".into(),
            None,
            vec![row.clone(), row, sticker("y")],
            |_| unreachable!(),
            |_| unreachable!(),
        );
        assert!(pack.rows()[0].is_lottie);
        assert!(pack.header().animated);
        assert_eq!(pack.header().size, 33);
    }
}
