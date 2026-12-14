//! Encrypted pack-scoped files for Android 2.26.43.72 sticker and tray slots.
use super::{InstalledPack, InstalledSticker, key};
use crate::{
    Error, Result,
    store::{ProtocolStore, ReadTx, Table, WriteTx},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};

type Hash = [u8; 32];

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct MediaIndex {
    stickers: Vec<Hash>,
    tray: Option<Hash>,
}
impl MediaIndex {
    fn hashes(&self) -> impl Iterator<Item = &Hash> {
        self.stickers.iter().chain(&self.tray)
    }
}
fn blob_key(store: &ProtocolStore, id: &str, hash: &Hash) -> Vec<u8> {
    let mut input = b"sticker-file:".to_vec();
    input.extend(hash);
    input.extend(id.as_bytes());
    let mut k = b"sticker-file:".to_vec();
    k.extend(store.blinded_index(Table::Checkpoints, &input));
    k
}
fn invalid() -> Error {
    Error::invalid("sticker_pack", "inconsistent sticker media")
}

/// Complete installation staged outside the store transaction. File labels
/// are never interpreted as paths. Equal bytes share a pack-local record.
pub struct PackInstallation<'a> {
    pub(super) pack: InstalledPack,
    mark_unseen: bool,
    files: HashMap<Hash, &'a [u8]>,
}
impl std::fmt::Debug for PackInstallation<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PackInstallation")
            .field("files", &self.files.len())
            .finish_non_exhaustive()
    }
}

impl<'a> PackInstallation<'a> {
    /// Attach validated media to ordered rows. Supply one nonempty file per row.
    /// A supplied A8a.A02 plain_file_hash must match. Recompute file sizes and
    /// the AEC.A00 header using the actual tray length. Preserve logical labels.
    pub fn prepare(
        id: String,
        mut rows: Vec<InstalledSticker>,
        stickers: impl IntoIterator<Item = &'a [u8]>,
        tray: Option<&'a [u8]>,
        frames: impl FnMut(&InstalledSticker) -> Option<u32>,
    ) -> Result<Self> {
        if id.is_empty() || tray.is_some_and(<[u8]>::is_empty) {
            return Err(invalid());
        }
        let mut files = HashMap::new();
        let mut hashes = Vec::with_capacity(rows.len());
        // Repeated manifest slots may borrow the same large archive entry.
        // Cache by slice identity for this call only. Distinct slices are
        // still deduplicated by content in files.
        let mut digests = HashMap::new();
        let mut stickers = stickers.into_iter();
        for row in &mut rows {
            let data = stickers
                .next()
                .filter(|v| !v.is_empty())
                .ok_or_else(invalid)?;
            let hash: Hash = *digests
                .entry((data.as_ptr(), data.len()))
                .or_insert_with(|| Hash::from(Sha256::digest(data)));
            let encoded = crate::registration::token::standard_base64_padded(&hash);
            if row.plain_file_hash.as_ref().is_some_and(|s| s != &encoded) {
                return Err(invalid());
            }
            row.plain_file_hash = Some(encoded);
            row.file_size = i32::try_from(data.len()).map_err(|_| invalid())?;
            files.insert(hash, data);
            hashes.push(hash);
        }
        if stickers.next().is_some() {
            return Err(invalid());
        }
        let tray_hash = tray.map(|bytes| {
            let hash: Hash = Sha256::digest(bytes).into();
            files.insert(hash, bytes);
            hash
        });
        // AEC.A00 consults the length callback only for the tray here because
        // every attached sticker has a positive exact size.
        let mut pack = InstalledPack::prepare(
            id,
            tray_hash.map(hex::encode),
            rows,
            |_| Ok(tray.map_or(0, |t| t.len() as u64)),
            frames,
        );
        pack.media = Some(MediaIndex {
            stickers: hashes,
            tray: tray_hash,
        });
        Ok(Self {
            pack,
            files,
            mark_unseen: false,
        })
    }

    /// Bind host-provided rows to a validated archive in 90t.A00 manifest order.
    /// A missing preview slot cannot silently shift subsequent rows.
    #[cfg(feature = "sticker-archives")]
    pub fn from_archive(
        id: String,
        rows: Vec<InstalledSticker>,
        archive: &'a crate::model::sticker_pack::PackArchive,
        frames: impl FnMut(&InstalledSticker) -> Option<u32>,
    ) -> Result<Self> {
        let slots = archive
            .sticker_slots()
            .collect::<Option<Vec<_>>>()
            .ok_or_else(invalid)?;
        // Android 2.26.43.72 Aje.run calls 9ww.A02 after the archive copy succeeds.
        let mut install = Self::prepare(id, rows, slots, archive.tray(), frames)?;
        install.mark_unseen = true;
        Ok(install)
    }

    /// Prepared metadata, including the media index used for stale-write checks.
    pub fn pack(&self) -> &InstalledPack {
        &self.pack
    }

    /// Stage files, evict superseded files and replace metadata together. False
    /// means stale input. Propagate errors from the enclosing write closure.
    pub fn save(&self, tx: &mut WriteTx<'_>, expected: Option<&InstalledPack>) -> Result<bool> {
        let k = key(tx.store, &self.pack.id)?;
        let old = tx.get_json::<InstalledPack>(Table::Checkpoints, &k, 1)?;
        if old.as_ref() != expected {
            return Ok(false);
        }
        for (hash, data) in &self.files {
            tx.put(
                Table::Checkpoints,
                &blob_key(tx.store, &self.pack.id, hash),
                1,
                data,
            )?;
        }
        if let Some(index) = old.and_then(|p| p.media) {
            for hash in index.hashes().collect::<HashSet<_>>() {
                if !self.files.contains_key(hash) {
                    tx.delete(Table::Checkpoints, &blob_key(tx.store, &self.pack.id, hash))?;
                }
            }
        }
        super::catalog::register(tx, &self.pack.id, self.mark_unseen)?;
        tx.put_json(Table::Checkpoints, &k, 1, &self.pack)?;
        Ok(true)
    }
}
impl InstalledPack {
    pub(super) fn remove_files(&self, tx: &mut WriteTx<'_>) -> Result<()> {
        if let Some(index) = &self.media {
            for hash in index.hashes().collect::<HashSet<_>>() {
                tx.delete(Table::Checkpoints, &blob_key(tx.store, &self.id, hash))?;
            }
        }
        Ok(())
    }

    fn load_file(&self, tx: &ReadTx<'_>, hash: Option<&Hash>) -> Result<Option<Vec<u8>>> {
        let Some(hash) = hash else { return Ok(None) };
        let data = tx
            .get(Table::Checkpoints, &blob_key(tx.store, &self.id, hash), 1)?
            .ok_or_else(invalid)?;
        if Hash::from(Sha256::digest(&data)) != *hash {
            return Err(invalid());
        }
        Ok(Some(data))
    }
    /// Read one verified file in the same snapshot as the pack. Absent for a
    /// metadata-only pack or out-of-range index. Missing indexed data is an error.
    pub fn sticker_bytes(&self, tx: &ReadTx<'_>, index: usize) -> Result<Option<Vec<u8>>> {
        self.load_file(tx, self.media.as_ref().and_then(|m| m.stickers.get(index)))
    }
    /// Read the verified tray in the same snapshot as the pack.
    pub fn tray_bytes(&self, tx: &ReadTx<'_>) -> Result<Option<Vec<u8>>> {
        self.load_file(tx, self.media.as_ref().and_then(|m| m.tray.as_ref()))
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
    const A: &[u8] = b"private-first-sticker-fixture";
    const B: &[u8] = b"private-next-sticker-fixture";
    const TRAY: &[u8] = b"private-tray-fixture";
    fn install(
        id: &str,
        bytes: &'static [u8],
        tray: Option<&'static [u8]>,
    ) -> PackInstallation<'static> {
        PackInstallation::prepare(
            id.into(),
            vec![InstalledSticker::default(); 2],
            [bytes, bytes],
            tray,
            |_| None,
        )
        .unwrap()
    }
    #[test]
    fn media_is_atomic_scoped_and_verified_after_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("media.redb");
        let open = |create| {
            ProtocolStore::open(OpenOptions {
                path: path.clone(),
                account_id: AccountId::new("fixture").unwrap(),
                key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([49; 32]))),
                create,
            })
            .unwrap()
        };
        let store = open(true);
        let first = install("p", A, Some(TRAY));
        let other = install("q", A, Some(TRAY));
        let next = install("p", B, None);
        assert_eq!(first.files.len(), 2);
        assert_eq!(
            first.pack().header().size,
            (A.len() * 2 + TRAY.len()) as i64
        );
        store
            .write(|tx| {
                assert!(first.save(tx, None)?);
                assert!(other.save(tx, None)?);
                Ok(())
            })
            .unwrap();
        let failed: Result<()> = store.write(|tx| {
            assert!(next.save(tx, Some(first.pack()))?);
            Err(invalid())
        });
        assert!(failed.is_err());
        drop(store);
        let raw = std::fs::read(&path).unwrap();
        for needle in [A, TRAY] {
            assert!(!raw.windows(needle.len()).any(|w| w == needle));
        }
        let store = open(false);
        let snapshot = store.read_snapshot().unwrap();
        #[cfg(feature = "sticker-archives")]
        {
            use super::super::{DatabasePicker, PickerVisibility};
            let policy = PickerVisibility {
                pack_flag: 0,
                pack_type: "first_party",
                bsy: None,
            };
            let view = DatabasePicker::read(&snapshot, "p", policy, None, 1 << 20).unwrap();
            assert_eq!(view.rows.len(), 2);
            assert_eq!(view.content.visible, Some(vec![0]));
            assert!(
                DatabasePicker::read(&snapshot, "missing", policy, None, 1 << 20)
                    .unwrap()
                    .rows
                    .is_empty()
            );
        }
        let pack = InstalledPack::read(&snapshot, "p").unwrap().unwrap();
        assert_eq!(&pack, first.pack());
        assert_eq!(
            pack.sticker_bytes(&snapshot, 1).unwrap().as_deref(),
            Some(A)
        );
        assert_eq!(pack.tray_bytes(&snapshot).unwrap().as_deref(), Some(TRAY));
        assert!(store.write(|tx| pack.save(tx, Some(&pack))).is_err());
        assert!(store.write(|tx| next.save(tx, Some(&pack))).unwrap());
        assert!(!store.write(|tx| first.save(tx, Some(&pack))).unwrap());
        assert_eq!(
            pack.sticker_bytes(&snapshot, 0).unwrap().as_deref(),
            Some(A)
        );
        drop(snapshot);
        drop(store);
        let store = open(false);
        store
            .read(|tx| {
                let latest = InstalledPack::read(tx, "p")?.unwrap();
                assert_eq!(&latest, next.pack());
                assert!(latest.tray_bytes(tx)?.is_none());
                assert_eq!(latest.sticker_bytes(tx, 0)?.as_deref(), Some(B));
                assert!(latest.sticker_bytes(tx, 2)?.is_none());
                assert!(pack.sticker_bytes(tx, 0).is_err());
                assert!(pack.tray_bytes(tx).is_err());
                assert_eq!(other.pack().sticker_bytes(tx, 1)?.as_deref(), Some(A));
                Ok(())
            })
            .unwrap();
        let hash = Sha256::digest(B).into();
        store
            .write(|tx| tx.put(Table::Checkpoints, &blob_key(tx.store, "p", &hash), 1, A))
            .unwrap();
        assert!(store.read(|tx| next.pack().sticker_bytes(tx, 0)).is_err());
    }
    #[test]
    fn inconsistent_attachments_are_rejected() {
        let bad = InstalledSticker {
            plain_file_hash: Some("mismatch".into()),
            ..Default::default()
        };
        assert!(PackInstallation::prepare("p".into(), vec![bad], [A], None, |_| None).is_err());
        for files in [vec![], vec![A, B], vec![&[][..]]] {
            assert!(
                PackInstallation::prepare(
                    "p".into(),
                    vec![InstalledSticker::default()],
                    files,
                    None,
                    |_| None
                )
                .is_err()
            );
        }
    }
}
