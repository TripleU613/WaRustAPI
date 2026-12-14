//! Android 2.26.43.72 A8w.A04 provider cache selection.
use super::super::{ProviderInstallation, ProviderResolver, provider_fetch};
use super::{
    Index, ProtocolStore, ProviderPack, ProviderPackId, ReadTx, Result, Table, WriteTx, file_key,
    tray_key, verify,
};
use std::ops::RangeInclusive;

/// Result of a provider lookup. The transient variant leaves storage unchanged.
#[derive(Debug)]
pub enum ProviderRefresh {
    /// Version matched and all cached files passed verification.
    Cached,
    /// The provider metadata query failed. A verified cache was available.
    Offline,
    /// Restored missing or inconsistent files under the stored header.
    Repaired,
    /// The version changed and the header, tray and files were replaced.
    Updated,
    /// Missing catalog entry or avoid-cache policy. No automatic installation.
    Transient(ProviderInstallation),
    /// The provider changed between reads or another transaction changed the pack.
    Stale,
}

#[derive(PartialEq, Eq)]
struct Snapshot {
    pack: ProviderPack,
    hashes: Vec<String>,
    tray: Option<Vec<u8>>,
}
impl Snapshot {
    fn read(index: &Index, key: &str, tray: Option<Vec<u8>>) -> Option<Self> {
        Some(Self {
            pack: index.packs.get(key)?.clone(),
            hashes: index.files.get(key).cloned().unwrap_or_default(),
            tray,
        })
    }
    fn valid(&self, tx: &ReadTx<'_>, key: &str) -> Result<bool> {
        // ADu.A06 -> A02 returns an empty list after an integrity mismatch.
        // Storage errors remain errors. Only missing or mismatched bytes trigger repair.
        for (slot, hash) in self.hashes.iter().enumerate() {
            let Some(bytes) = tx.get(Table::Checkpoints, &file_key(tx.store, key, slot), 1)? else {
                return Ok(false);
            };
            if verify(&bytes, hash).is_err() {
                return Ok(false);
            }
        }
        Ok(!self.hashes.is_empty())
    }
}

impl ProviderPackId {
    pub(in crate::store::sticker_pack) fn save_tray(
        &self,
        tx: &mut WriteTx<'_>,
        bytes: &[u8],
    ) -> Result<()> {
        tx.put(
            Table::Checkpoints,
            &tray_key(tx.store, &self.encoded()),
            1,
            bytes,
        )
    }
    /// Encrypted local equivalent of the A8w.A00 tray file. Older packs
    /// and installations made without a tray return None.
    pub fn cached_tray(&self, tx: &ReadTx<'_>) -> Result<Option<Vec<u8>>> {
        tx.get(Table::Checkpoints, &tray_key(tx.store, &self.encoded()), 1)
    }

    /// Resolve one provider pack. No transaction is held during host calls.
    /// Missing packs and avoid-cache reads return a transient result. Only
    /// existing installations can be refreshed or repaired automatically.
    pub fn refresh(
        &self,
        store: &ProtocolStore,
        host: &mut dyn ProviderResolver,
        counts: RangeInclusive<usize>,
        override_avoid_cache: bool,
    ) -> Result<ProviderRefresh> {
        use ProviderRefresh::*;
        let key = self.encoded();
        let snapshot = store.read(|tx| {
            Ok(Snapshot::read(
                &Index::read(tx)?,
                &key,
                self.cached_tray(tx)?,
            ))
        })?;
        let Some(old) = snapshot else {
            return ProviderInstallation::fetch(host, self, counts).map(Transient);
        };
        // A8w.A04 catches exceptions only around AB7.A02 (0064..0072).
        let header = provider_fetch::inspect(host, self).ok();
        if header
            .as_ref()
            .is_some_and(|p| p.avoid_cache && !override_avoid_cache)
        {
            return ProviderInstallation::fetch(host, self, counts).map(Transient);
        }
        let changed = header.as_ref().is_some_and(|p| {
            old.pack.image_data_hash.is_none() || old.pack.image_data_hash != p.image_data_hash
        });
        if !changed {
            let status = store.read(|tx| {
                if Snapshot::read(&Index::read(tx)?, &key, self.cached_tray(tx)?).as_ref()
                    != Some(&old)
                {
                    return Ok(Some(Stale));
                }
                Ok(old
                    .valid(tx, &key)?
                    .then_some(if header.is_some() { Cached } else { Offline }))
            })?;
            if let Some(status) = status {
                return Ok(status);
            }
        }
        // AB7.A01 performs a fresh metadata read even after a successful probe.
        let fresh = ProviderInstallation::fetch(host, self, counts)?;
        if header.as_ref().is_some_and(|p| p != fresh.pack())
            || (header.is_none() && old.pack.image_data_hash != fresh.pack().image_data_hash)
        {
            return Ok(Stale);
        }
        if fresh.pack().avoid_cache && !override_avoid_cache {
            return Ok(Transient(fresh));
        }
        let outcome = store.write(|tx| {
            let mut index = Index::load(tx)?;
            let tray = tx.get(Table::Checkpoints, &tray_key(tx.store, &key), 1)?;
            if Snapshot::read(&index, &key, tray).as_ref() != Some(&old) {
                return Ok(Stale);
            }
            // ADu.A07 replaces files. A8w.A04 reads existing emoji mappings
            // by hash and does not call A8w.A01's insertion loop.
            let mut hashes = Vec::new();
            index.clear_files(tx, &key)?;
            while let Some(file) = fresh.file(hashes.len()) {
                if hashes.len() >= 99 {
                    return Err(super::invalid());
                }
                verify(file.bytes(), file.plaintext_hash())?;
                tx.put(
                    Table::Checkpoints,
                    &file_key(tx.store, &key, hashes.len()),
                    1,
                    file.bytes(),
                )?;
                hashes.push(file.plaintext_hash().to_owned());
            }
            index.files.insert(key.clone(), hashes);
            if changed {
                self.save_tray(tx, fresh.tray())?;
                index.packs.insert(key.clone(), fresh.pack().clone());
            }
            index.save(tx)?;
            Ok(if changed { Updated } else { Repaired })
        })?;
        // A8w.A04 -> Ajp.run(28) -> 8tD.A0L -> APN.CbC(6) -> B18.CJ7.
        // An observer may read the newly committed pack or start another write.
        if matches!(outcome, Updated) {
            host.pack_updated(self, &fresh);
        }
        Ok(outcome)
    }
}

/// Provider header in a StickerPackFlow list. The meaning of ABK.A00 is unknown.
#[derive(Clone, PartialEq, Eq)]
pub struct ProviderFlowRow {
    /// Full provider identity, including authority.
    pub id: ProviderPackId,
    /// Currently displayed metadata.
    pub pack: ProviderPack,
    /// Raw signed ABK.A00 value supplied by the host.
    pub a00: i32,
}

impl std::fmt::Debug for ProviderFlowRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProviderFlowRow").finish_non_exhaustive()
    }
}
impl ProviderFlowRow {
    /// Apply APH.CJ7 variant zero in list order. Returns the number of matching
    /// rows. A shared incoming ABK inherits the first nonzero value encountered.
    pub fn apply_update(
        rows: &mut [Self],
        id: &ProviderPackId,
        pack: &ProviderPack,
        mut a00: i32,
    ) -> usize {
        let mut count = 0;
        for row in rows {
            if &row.id == id {
                if a00 == 0 {
                    a00 = row.a00;
                }
                row.a00 = a00;
                row.pack.clone_from(pack);
                count += 1;
            }
        }
        count
    }
}
