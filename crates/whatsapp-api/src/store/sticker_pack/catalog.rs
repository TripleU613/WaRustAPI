//! Installed sticker details and account order, Android 2.26.43.72.
use super::{InstalledPack, PackInstallation, key};
use crate::{
    Result,
    store::{ReadTx, Table, WriteTx},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// AEC.A0B columns beyond the derived pack header. Missing fields stay unknown.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackDetails {
    /// ABK.A05.
    pub name: Option<String>,
    /// ABK.A0J.
    pub description: Option<String>,
    /// ABK.A0R.
    pub publisher: Option<String>,
    /// ABK.A08.
    pub tray_preview_id: Option<String>,
    /// ABK.A0T.
    pub avatar: Option<bool>,
    /// ABK.A0Y.
    pub lottie: Option<bool>,
    /// ABK.A0U. Distinct from a pack created by another user.
    pub created_by_me: Option<bool>,
    /// Explicit ABK.A0c or the caller's resolved pack type.
    pub pack_type: Option<String>,
    /// ABK.A0M.
    pub empty_favorites_template: Option<String>,
    /// ABK.A0N.
    pub empty_recents_template: Option<String>,
    /// ABK.A0G.
    pub premium: Option<i32>,
}
impl std::fmt::Debug for PackDetails {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PackDetails([redacted])")
    }
}
impl PackDetails {
    /// ABK.A02 preserves even an empty explicit string. Supply ABK.A0a
    /// for the fallback when there is no explicit type.
    pub fn resolved_type(&self, third_party: bool) -> &str {
        self.pack_type
            .as_deref()
            .unwrap_or(if self.created_by_me == Some(true) {
                "user_created"
            } else if third_party {
                "third_party"
            } else {
                "first_party"
            })
    }
}

// Kept inside an encrypted checkpoint. Clear database keys contain no names.
const CATALOG: &[u8] = b"custom-sticker-pack-order:v1";
#[derive(Serialize, Deserialize)]
struct Entry {
    order: i32,
    installed: bool,
    unseen: bool,
}
type Catalog = BTreeMap<String, Entry>;
fn load(tx: &WriteTx<'_>) -> Result<Catalog> {
    Ok(tx
        .get_json(Table::Checkpoints, CATALOG, 1)?
        .unwrap_or_default())
}
fn save(tx: &mut WriteTx<'_>, items: &Catalog) -> Result<()> {
    tx.put_json(Table::Checkpoints, CATALOG, 1, items)
}
pub(super) fn register(tx: &mut WriteTx<'_>, id: &str) -> Result<()> {
    let mut items = load(tx)?;
    if let Some(entry) = items.get_mut(id) {
        if entry.installed {
            return Ok(());
        }
        entry.installed = true;
    } else {
        // 9sb.A00 reuses existing order, otherwise appends after MAX(pack_order).
        let order = items
            .values()
            .map(|e| e.order)
            .max()
            .unwrap_or(0)
            .wrapping_add(1);
        items.insert(
            id.to_owned(),
            Entry {
                order,
                installed: true,
                unseen: false,
            },
        );
    }
    save(tx, &items)
}

/// Result of removing an exact snapshot. The enclosing write must commit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackRemoval {
    /// The stored pack was missing or had changed. Nothing was deleted.
    Stale,
    /// Local deletion completed. Android success also requires positive sticker
    /// and header counts and, unless kept, a positive order deletion count.
    Removed {
        /// Number of sticker slots removed including repeated references.
        stickers: usize,
        /// ABM.A01 return predicate using local affected counts.
        android_success: bool,
    },
}
impl InstalledPack {
    /// Exact account-local identifier.
    pub fn id(&self) -> &str {
        &self.id
    }
    /// Optional AEC.A0B metadata. Older snapshots return default fields.
    pub fn details(&self) -> &PackDetails {
        &self.details
    }
    /// Supply pack details when preparing an installation without media.
    pub fn with_details(mut self, details: PackDetails) -> Self {
        self.details = details;
        self
    }
    /// Installed IDs in ascending order and their unseen flags. Snapshots
    /// predating this catalog enter the list on their next successful save.
    pub fn catalog(tx: &ReadTx<'_>) -> Result<Vec<(String, bool)>> {
        let items: Catalog = tx
            .get_json(Table::Checkpoints, CATALOG, 1)?
            .unwrap_or_default();
        let mut visible: Vec<_> = items.into_iter().filter(|(_, e)| e.installed).collect();
        visible.sort_by_key(|(_, e)| e.order);
        Ok(visible.into_iter().map(|(id, e)| (id, e.unseen)).collect())
    }
    /// Update the unseen marker only for this exact installed snapshot.
    pub fn set_unseen(&self, tx: &mut WriteTx<'_>, unseen: bool) -> Result<bool> {
        if tx
            .get_json::<Self>(Table::Checkpoints, &key(tx.store, &self.id)?, 1)?
            .as_ref()
            != Some(self)
        {
            return Ok(false);
        }
        register(tx, &self.id)?;
        let mut items = load(tx)?;
        if let Some(e) = items.get_mut(&self.id) {
            e.unseen = unseen;
        }
        save(tx, &items)?;
        Ok(true)
    }
    /// ABM.A01 removal. Compare before deleting and propagate errors to roll
    /// back all file, order and metadata changes. No filename is opened.
    pub fn remove(&self, tx: &mut WriteTx<'_>, keep_order: bool) -> Result<PackRemoval> {
        let k = key(tx.store, &self.id)?;
        if tx.get_json::<Self>(Table::Checkpoints, &k, 1)?.as_ref() != Some(self) {
            return Ok(PackRemoval::Stale);
        }
        let mut items = load(tx)?;
        let order_ok = if keep_order {
            if let Some(e) = items.get_mut(&self.id) {
                e.installed = false;
                e.unseen = false;
            }
            true
        } else {
            items.remove(&self.id).is_some()
        };
        self.remove_files(tx)?;
        let deleted = tx.delete(Table::Checkpoints, &k)?;
        save(tx, &items)?;
        Ok(PackRemoval::Removed {
            stickers: self.rows.len(),
            android_success: deleted && !self.rows.is_empty() && order_ok,
        })
    }
}
impl PackInstallation<'_> {
    /// Include AEC.A0B columns in the same encrypted write as attached files.
    pub fn with_details(mut self, details: PackDetails) -> Self {
        self.pack.details = details;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Error,
        model::ids::AccountId,
        store::{
            MasterKey, OpenOptions, ProtocolStore, StaticKeySource, sticker_pack::InstalledSticker,
        },
    };
    use std::sync::Arc;
    fn plan(id: &str, name: &str) -> PackInstallation<'static> {
        PackInstallation::prepare(
            id.into(),
            vec![InstalledSticker::default()],
            [b"shared".as_slice()],
            Some(b"tray"),
            |_| None,
        )
        .unwrap()
        .with_details(PackDetails {
            name: Some(name.into()),
            ..Default::default()
        })
    }
    #[test]
    fn deletion_checks_snapshot_and_keeps_or_discards_order() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("packs.redb");
        let open = |create| {
            ProtocolStore::open(OpenOptions {
                path: path.clone(),
                account_id: AccountId::new("fixture").unwrap(),
                key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([43; 32]))),
                create,
            })
            .unwrap()
        };
        let s = open(true);
        let a = plan("p_%", "private-first-pack");
        let b = plan("p_2", "second");
        let updated = plan("p_%", "updated");
        s.write(|tx| {
            assert!(a.save(tx, None)?);
            assert!(b.save(tx, None)?);
            assert!(a.pack().set_unseen(tx, true)?);
            assert!(updated.save(tx, Some(a.pack()))?);
            assert_eq!(a.pack().remove(tx, false)?, PackRemoval::Stale);
            Ok(())
        })
        .unwrap();
        let before = vec![("p_%".to_owned(), true), ("p_2".to_owned(), false)];
        assert_eq!(s.read(InstalledPack::catalog).unwrap(), before);
        let rollback: Result<()> = s.write(|tx| {
            updated.pack().remove(tx, false)?;
            Err(Error::invalid("pack", "rollback"))
        });
        assert!(rollback.is_err());
        drop(s);
        let s = open(false);
        assert_eq!(s.read(InstalledPack::catalog).unwrap(), before);
        assert_eq!(
            s.read(|tx| updated.pack().tray_bytes(tx))
                .unwrap()
                .as_deref(),
            Some(b"tray".as_slice())
        );
        assert_eq!(
            s.write(|tx| updated.pack().remove(tx, true)).unwrap(),
            PackRemoval::Removed {
                stickers: 1,
                android_success: true
            }
        );
        assert!(s.read(|tx| updated.pack().tray_bytes(tx)).is_err());
        assert!(s.read(|tx| updated.pack().sticker_bytes(tx, 0)).is_err());
        assert_eq!(
            s.read(|tx| b.pack().sticker_bytes(tx, 0))
                .unwrap()
                .as_deref(),
            Some(b"shared".as_slice())
        );
        assert!(
            s.read(|tx| InstalledPack::read(tx, "p_%"))
                .unwrap()
                .is_none()
        );
        assert_eq!(
            s.read(InstalledPack::catalog).unwrap(),
            [("p_2".to_owned(), false)]
        );
        assert!(s.write(|tx| a.save(tx, None)).unwrap());
        assert_eq!(
            s.read(InstalledPack::catalog).unwrap()[0],
            ("p_%".to_owned(), false)
        );
        s.write(|tx| {
            assert_eq!(
                a.pack().remove(tx, false)?,
                PackRemoval::Removed {
                    stickers: 1,
                    android_success: true
                }
            );
            assert_eq!(a.pack().remove(tx, false)?, PackRemoval::Stale);
            assert!(a.save(tx, None)?);
            Ok(())
        })
        .unwrap();
        drop(s);
        let s = open(false);
        assert_eq!(
            s.read(InstalledPack::catalog).unwrap()[1],
            ("p_%".to_owned(), false)
        );
        assert!(!format!("{:?}", a.pack().details()).contains("private-first-pack"));
    }
    #[test]
    fn explicit_type_beats_fallback_and_ownership_is_independent() {
        let mut d = PackDetails::default();
        assert_eq!(d.resolved_type(false), "first_party");
        assert_eq!(d.resolved_type(true), "third_party");
        d.created_by_me = Some(true);
        assert_eq!(d.resolved_type(true), "user_created");
        d.pack_type = Some(String::new());
        assert_eq!(d.resolved_type(false), "");
    }
}
