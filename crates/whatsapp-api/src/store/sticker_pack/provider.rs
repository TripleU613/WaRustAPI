//! Android 2.26.43.72 A8k catalog and A8w verified sticker cache.
use super::{ProtocolStore, ProviderPackId, ReadTx, Table, WriteTx};
use crate::{
    Error, Result,
    model::sticker_pack::{InstalledReactionPack, ReactionSticker},
    registration::token::standard_base64_padded,
};
use serde::{Deserialize, Serialize};
#[cfg(feature = "sticker-archives")]
#[path = "provider_flow.rs"]
mod flow;
#[cfg(feature = "sticker-archives")]
#[path = "provider_loader.rs"]
pub(in crate::store::sticker_pack) mod loader;
#[cfg(feature = "sticker-archives")]
#[path = "provider_refresh.rs"]
mod refresh;
#[cfg(feature = "sticker-archives")]
pub use flow::{ProviderFlow, ProviderFlowEntry, ProviderFlowEvent};
#[cfg(feature = "sticker-archives")]
pub use refresh::{ProviderFlowRow, ProviderRefresh};

use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

const INDEX: &[u8] = b"provider-sticker-catalog:v1";

/// A8k.A00/A04 metadata. Null names and publishers read as empty strings.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderPack {
    /// ABK.A05.
    pub name: String,
    /// ABK.A0R.
    pub publisher: String,
    /// ABK.A04, distinct from a sticker file digest.
    pub image_data_hash: Option<String>,
    /// ABK.A0b.
    pub avoid_cache: bool,
    /// ABK.A0V.
    pub animated: bool,
}

/// Host-supplied final media, after any metadata insertion by the provider.
#[derive(Clone, Copy)]
pub struct ProviderSticker<'a> {
    /// Canonical file bytes passed to 9ex.A00.
    pub bytes: &'a [u8],
    /// AHF.A0I, standard padded SHA-256 Base64.
    pub plaintext_hash: &'a str,
    /// AHF.A0F.
    pub image_part_hash: Option<&'a str>,
    /// ABC.A0M. A missing array skips the mapping.
    pub emojis: Option<&'a [String]>,
}

/// The current global mapping for one plaintext hash.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderMapping {
    /// A3b.A01 canonical owner key.
    pub owner: String,
    /// ABj.A00 space-separated labels.
    pub emojis: String,
    /// AHF.A0F, if supplied.
    pub image_part_hash: Option<String>,
}

macro_rules! private_debug {
    ($t:ty,$name:literal) => {
        impl std::fmt::Debug for $t {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(concat!($name, "([redacted])"))
            }
        }
    };
}
private_debug!(ProviderPack, "ProviderPack");
private_debug!(ProviderSticker<'_>, "ProviderSticker");
private_debug!(ProviderMapping, "ProviderMapping");

// Dvq.onCreate uses (authority, sticker_pack_id) for packs and plaintext_hash
// alone for mappings. File slots are pack scoped and keep duplicate hashes.
#[derive(Default, Serialize, Deserialize)]
struct Index {
    packs: BTreeMap<String, ProviderPack>,
    files: BTreeMap<String, Vec<String>>,
    mappings: BTreeMap<String, ProviderMapping>,
}
impl Index {
    fn load(tx: &WriteTx<'_>) -> Result<Self> {
        Ok(tx
            .get_json(Table::Checkpoints, INDEX, 1)?
            .unwrap_or_default())
    }
    fn read(tx: &ReadTx<'_>) -> Result<Self> {
        Ok(tx
            .get_json(Table::Checkpoints, INDEX, 1)?
            .unwrap_or_default())
    }
    fn save(&self, tx: &mut WriteTx<'_>) -> Result<()> {
        tx.put_json(Table::Checkpoints, INDEX, 1, self)
    }
    fn clear_files(&mut self, tx: &mut WriteTx<'_>, key: &str) -> Result<()> {
        if let Some(files) = self.files.remove(key) {
            for slot in 0..files.len() {
                tx.delete(Table::Checkpoints, &file_key(tx.store, key, slot))?;
            }
        }
        Ok(())
    }
}
pub(super) fn file_key(store: &ProtocolStore, key: &str, slot: usize) -> Vec<u8> {
    let mut input = b"provider-sticker-file:v1".to_vec();
    input.extend((slot as u64).to_be_bytes());
    input.extend(key.as_bytes());
    store.blinded_index(Table::Checkpoints, &input)
}
// Slot indices stop below 100 (ADu.A07). Reserve a separate local key for the tray.
fn tray_key(store: &ProtocolStore, key: &str) -> Vec<u8> {
    file_key(store, key, 100)
}
fn invalid() -> Error {
    Error::invalid("sticker_pack", "invalid provider cache record")
}
fn verify(bytes: &[u8], hash: &str) -> Result<()> {
    // ADu.A04 passes 0x100000 to 9ex.A00. MXA.A05 uses DBb.A0x
    // (SHA-256) and DBg.A0f (Base64 flag 2, no wrapping).
    if bytes.is_empty()
        || bytes.len() > 0x100000
        || standard_base64_padded(&Sha256::digest(bytes)) != hash
    {
        return Err(invalid());
    }
    Ok(())
}

impl ProviderPackId {
    /// A8k.A01 lookup by exact provider and ID.
    pub fn lookup(&self, tx: &ReadTx<'_>) -> Result<Option<ProviderPack>> {
        Ok(Index::read(tx)?.packs.remove(&self.encoded()))
    }
    /// A8k.A02/A03. The local order is canonical key order. Android SQL
    /// specifies no presentation order for this query.
    pub fn catalog(tx: &ReadTx<'_>) -> Result<Vec<(Self, ProviderPack)>> {
        Index::read(tx)?
            .packs
            .into_iter()
            .map(|(key, pack)| Ok((Self::parse(&key).ok_or_else(invalid)?, pack)))
            .collect()
    }
    /// Supply the pair used by reaction ordering, including a failed lookup.
    pub fn reaction_pack<'r, 'a>(
        &'a self,
        stickers: Option<&'r [Option<ReactionSticker<'a>>]>,
    ) -> InstalledReactionPack<'r, 'a> {
        InstalledReactionPack::ThirdParty {
            first: &self.authority,
            second: &self.identifier,
            stickers,
        }
    }

    /// A8w.A01 after provider validation. Pass Android flag 0x3319 for
    /// caching when avoid_cache is set. Propagate errors to roll back.
    pub fn install(
        &self,
        tx: &mut WriteTx<'_>,
        pack: &ProviderPack,
        stickers: &[ProviderSticker<'_>],
        override_avoid_cache: bool,
    ) -> Result<()> {
        let key = self.encoded();
        let mut index = Index::load(tx)?;
        if !pack.avoid_cache || override_avoid_cache {
            // ADu.A07 branches on size >= 0x64 despite its "more than" log.
            if stickers.len() >= 100 {
                return Err(invalid());
            }
            for sticker in stickers {
                verify(sticker.bytes, sticker.plaintext_hash)?;
            }
            index.clear_files(tx, &key)?;
            let mut hashes = Vec::with_capacity(stickers.len());
            for (slot, sticker) in stickers.iter().enumerate() {
                tx.put(
                    Table::Checkpoints,
                    &file_key(tx.store, &key, slot),
                    1,
                    sticker.bytes,
                )?;
                hashes.push(sticker.plaintext_hash.to_owned());
                if let Some(emojis) = sticker.emojis {
                    index.mappings.insert(
                        sticker.plaintext_hash.to_owned(),
                        ProviderMapping {
                            owner: key.clone(),
                            emojis: emojis.join(" "),
                            image_part_hash: sticker.image_part_hash.map(str::to_owned),
                        },
                    );
                }
            }
            index.files.insert(key.clone(), hashes);
        }
        tx.delete(Table::Checkpoints, &tray_key(tx.store, &key))?;
        index.packs.insert(key, pack.clone());
        index.save(tx)
    }

    /// Read one local cache slot, rechecking the stored digest.
    pub fn cached_sticker(&self, tx: &ReadTx<'_>, slot: usize) -> Result<Option<Vec<u8>>> {
        let key = self.encoded();
        let index = Index::read(tx)?;
        let Some(hash) = index.files.get(&key).and_then(|files| files.get(slot)) else {
            return Ok(None);
        };
        let bytes = tx
            .get(Table::Checkpoints, &file_key(tx.store, &key, slot), 1)?
            .ok_or_else(invalid)?;
        verify(&bytes, hash)?;
        Ok(Some(bytes))
    }
    /// A8w.A07 removes matching cache files and mappings. The return value
    /// counts only the whitelist deletion. Propagate errors for rollback.
    pub fn uninstall(&self, tx: &mut WriteTx<'_>) -> Result<bool> {
        let key = self.encoded();
        let mut index = Index::load(tx)?;
        tx.delete(Table::Checkpoints, &tray_key(tx.store, &key))?;
        let found = index.packs.remove(&key).is_some();
        index.clear_files(tx, &key)?;
        index.mappings.retain(|_, mapping| mapping.owner != key);
        index.save(tx)?;
        Ok(found)
    }
}

impl ProviderMapping {
    /// A8w.A04 looks up the plaintext hash across all provider packs.
    pub fn lookup(tx: &ReadTx<'_>, hash: &str) -> Result<Option<Self>> {
        Ok(Index::read(tx)?.mappings.remove(hash))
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
    const ABC: &str = "ungWv48Bz+pBQUDeXa4iI7ADYaOWF3qctBD/YfIAFa0=";
    fn sample() -> ProviderSticker<'static> {
        ProviderSticker {
            bytes: b"abc",
            plaintext_hash: ABC,
            image_part_hash: Some("part"),
            emojis: Some(&[]),
        }
    }
    fn store(dir: &tempfile::TempDir, create: bool) -> ProtocolStore {
        ProtocolStore::open(OpenOptions {
            path: dir.path().join("providers.redb"),
            account_id: AccountId::new("fixture").unwrap(),
            key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([61; 32]))),
            create,
        })
        .unwrap()
    }
    #[test]
    fn shared_hash_follows_latest_mapping_across_reopen_and_removal() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(&dir, true);
        let a = ProviderPackId::parse("one private-label").unwrap();
        let b = ProviderPackId::parse("two private-label").unwrap();
        let pack = ProviderPack {
            name: "private-name".into(),
            animated: true,
            ..Default::default()
        };
        let labels = ["⭐".into(), "☀".into()];
        let sticker = ProviderSticker {
            emojis: Some(&labels),
            ..sample()
        };
        s.write(|tx| {
            a.install(tx, &pack, &[sample(), sample()], false)?;
            b.install(tx, &pack, &[sticker], false)?;
            Ok(())
        })
        .unwrap();
        drop(s);
        let data = std::fs::read(dir.path().join("providers.redb")).unwrap();
        for label in ["private-name", "private-label", ABC] {
            assert!(!data.windows(label.len()).any(|w| w == label.as_bytes()));
        }
        let s = store(&dir, false);
        s.read(|tx| {
            assert_eq!(ProviderPackId::catalog(tx)?.len(), 2);
            assert_eq!(a.lookup(tx)?, Some(pack.clone()));
            assert_eq!(a.cached_sticker(tx, 1)?.unwrap(), b"abc");
            Ok(())
        })
        .unwrap();
        assert!(s.write(|tx| a.uninstall(tx)).unwrap());
        assert!(!s.write(|tx| a.uninstall(tx)).unwrap());
        s.read(|tx| {
            assert!(a.cached_sticker(tx, 0)?.is_none());
            assert!(a.lookup(tx)?.is_none());
            let m = ProviderMapping::lookup(tx, ABC)?.unwrap();
            assert_eq!(m.owner, b.encoded());
            assert_eq!(m.emojis, "⭐ ☀");
            assert_eq!(m.image_part_hash.as_deref(), Some("part"));
            Ok(())
        })
        .unwrap();
        let rolled_back: Result<()> = s.write(|tx| {
            assert!(b.uninstall(tx)?);
            Err(invalid())
        });
        assert!(rolled_back.is_err());
        assert!(s.read(|tx| b.cached_sticker(tx, 0)).unwrap().is_some());
        assert!(s.write(|tx| b.uninstall(tx)).unwrap());
        assert!(
            s.read(|tx| ProviderMapping::lookup(tx, ABC))
                .unwrap()
                .is_none()
        );
    }
    #[test]
    fn cache_gates_limit_and_atomic_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(&dir, true);
        let a = ProviderPackId::parse("test id").unwrap();
        let pack = ProviderPack {
            avoid_cache: true,
            ..Default::default()
        };
        s.write(|tx| a.install(tx, &pack, &[sample(); 100], false))
            .unwrap();
        assert!(s.read(|tx| a.cached_sticker(tx, 0)).unwrap().is_none());
        s.write(|tx| a.install(tx, &pack, &[sample(); 99], true))
            .unwrap();
        assert!(
            s.write(|tx| a.install(tx, &pack, &[sample(); 100], true))
                .is_err()
        );
        let bad = ProviderSticker {
            bytes: b"xyz",
            ..sample()
        };
        assert!(
            s.write(|tx| a.install(tx, &pack, &[sample(), bad], true))
                .is_err()
        );
        assert_eq!(
            s.read(|tx| a.cached_sticker(tx, 98)).unwrap().unwrap(),
            b"abc"
        );
        s.write(|tx| a.install(tx, &pack, &[sample()], true))
            .unwrap();
        assert!(s.read(|tx| a.cached_sticker(tx, 1)).unwrap().is_none());
        s.write(|tx| {
            tx.put(
                Table::Checkpoints,
                &file_key(tx.store, &a.encoded(), 0),
                1,
                b"xyz",
            )
        })
        .unwrap();
        assert!(s.read(|tx| a.cached_sticker(tx, 0)).is_err());
    }
    #[test]
    fn canonical_size_and_digest() {
        for len in [0, 1, 1048576, 1048577] {
            let bytes = vec![0; len];
            let digest = standard_base64_padded(&Sha256::digest(&bytes));
            assert_eq!(
                verify(&bytes, &digest).is_ok(),
                (1..=1048576).contains(&len)
            );
        }
    }
}
