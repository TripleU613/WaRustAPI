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
pub(super) fn register(tx: &mut WriteTx<'_>, id: &str, mark_unseen: bool) -> Result<()> {
    let mut items = load(tx)?;
    if let Some(entry) = items.get_mut(id) {
        if entry.installed && (!mark_unseen || entry.unseen) {
            return Ok(());
        }
        entry.installed = true;
        entry.unseen |= mark_unseen;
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
                unseen: mark_unseen,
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
        register(tx, &self.id, false)?;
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

/// A drag session over the installed packs. The original ordering inputs
/// protect against concurrent reordering, removal or reclassification.
pub struct PackOrder {
    original: OrderInputs,
    ids: Vec<String>,
    dirty: bool,
}

impl std::fmt::Debug for PackOrder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PackOrder")
            .field("count", &self.ids.len())
            .field("dirty", &self.dirty)
            .finish_non_exhaustive()
    }
}

/// Transaction outcome for an Android My Stickers reorder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackOrderSave {
    /// No valid drag has occurred.
    Unchanged,
    /// The catalog changed since the drag session started.
    Stale,
    /// Replacement is staged in the caller's write transaction.
    Staged,
}

// None represents a reserved position for an uninstalled pack. Unseen
// markers are independent and must survive edits made during a drag.
type OrderInputs = BTreeMap<String, (i32, Option<bool>)>;
fn order_inputs(
    items: &Catalog,
    mut read: impl FnMut(&str) -> Result<Option<InstalledPack>>,
) -> Result<OrderInputs> {
    let mut result = BTreeMap::new();
    for (id, item) in items {
        let avatar = if item.installed {
            let pack = read(id)?.filter(|p| p.id == *id).ok_or_else(|| {
                crate::Error::invalid("sticker_pack", "inconsistent catalog entry")
            })?;
            Some(pack.details.avatar.unwrap_or(false))
        } else {
            None
        };
        result.insert(id.clone(), (item.order, avatar));
    }
    Ok(result)
}

impl PackOrder {
    /// Load the display order. Android 2.26.43.72 Ak5.compare puts avatars
    /// first, then sorts by decreasing ABK.A00 within each group.
    pub fn read(tx: &ReadTx<'_>) -> Result<Self> {
        let items: Catalog = tx
            .get_json(Table::Checkpoints, CATALOG, 1)?
            .unwrap_or_default();
        let original = order_inputs(&items, |id| InstalledPack::read(tx, id))?;
        let mut visible: Vec<_> = original
            .iter()
            .filter_map(|(id, (position, avatar))| avatar.map(|a| (id, a, *position)))
            .collect();
        visible.sort_by_key(|(_, a, n)| std::cmp::Reverse((*a, *n)));
        let ids = visible.into_iter().map(|(id, _, _)| id.clone()).collect();
        Ok(Self {
            original,
            ids,
            dirty: false,
        })
    }
    /// Current visible IDs, including any pending drag operations.
    pub fn ids(&self) -> &[String] {
        &self.ids
    }
    /// 91L.A09 validates both adapter positions before any adjacent swaps.
    /// A valid same-position drop still sets the fragment's dirty flag.
    pub fn drag(&mut self, from: i32, to: i32) -> bool {
        let (Ok(from), Ok(to)) = (usize::try_from(from), usize::try_from(to)) else {
            return false;
        };
        if from >= self.ids.len() || to >= self.ids.len() {
            return false;
        }
        if from < to {
            self.ids[from..=to].rotate_left(1);
        } else if from > to {
            self.ids[to..=from].rotate_right(1);
        }
        self.dirty = true;
        true
    }
    /// StickerStoreMyTabFragment.A26 assigns size minus index. Ajp.run case
    /// 23 replaces all order rows, dropping hidden reservations. Reread after
    /// commit to apply avatar priority. Propagate errors to abort the write.
    pub fn save(&self, tx: &mut WriteTx<'_>) -> Result<PackOrderSave> {
        if !self.dirty {
            return Ok(PackOrderSave::Unchanged);
        }
        let mut items = load(tx)?;
        let current = order_inputs(&items, |id| {
            tx.get_json(Table::Checkpoints, &key(tx.store, id)?, 1)
        })?;
        if current != self.original {
            return Ok(PackOrderSave::Stale);
        }
        items.retain(|_, e| e.installed);
        for (index, id) in self.ids.iter().enumerate() {
            let entry = items
                .get_mut(id)
                .ok_or_else(|| crate::Error::invalid("sticker_pack", "missing order entry"))?;
            entry.order = i32::try_from(self.ids.len() - index)
                .map_err(|_| crate::Error::invalid("sticker_pack", "too many pack positions"))?;
        }
        save(tx, &items)?;
        Ok(PackOrderSave::Staged)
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
    fn tap_checks_source_ready_list_and_selected_snapshot() {
        use super::super::{SectionSource::*, SeenChange::*, TraySection};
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

        let b = plan("p_%", "updated");
        let target = TraySection::Pack {
            key: "alias",
            pack: a.pack(),
        };
        assert_eq!(
            target.scroll_position(&[None, Some("p_%"), Some("alias")]),
            2
        );
        s.write(|tx| {
            assert!(a.save(tx, None)?);
            assert!(a.pack().set_unseen(tx, true)?);
            assert_eq!(target.select_ready(tx, Deferred, 1)?, Unchanged);
            assert_eq!(target.select_ready(tx, Tap, 0)?, Unchanged);
            assert_eq!(
                TraySection::Named("p_%").select_ready(tx, Tap, 1)?,
                Unchanged
            );
            Ok(())
        })
        .unwrap();
        assert!(s.read(InstalledPack::catalog).unwrap()[0].1);
        s.write(|tx| {
            assert_eq!(target.select_ready(tx, Tap, 1)?, Seen);
            assert_eq!(target.select_ready(tx, Tap, 1)?, Seen);
            Ok(())
        })
        .unwrap();
        drop(s);
        let s = open(false);
        assert!(!s.read(InstalledPack::catalog).unwrap()[0].1);
        s.write(|tx| {
            assert!(a.pack().set_unseen(tx, true)?);
            assert!(b.save(tx, Some(a.pack()))?);
            assert_eq!(target.select_ready(tx, Tap, 1)?, Stale);
            Ok(())
        })
        .unwrap();
        assert!(s.read(InstalledPack::catalog).unwrap()[0].1);
    }
    #[test]
    fn uninstall_isolates_provider_keys_and_preserves_avatar_only_on_teardown() {
        use super::super::{PackUninstall::*, UninstallCause::*};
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

        let avatar = plan("meta-avatar", "avatar");
        let provider = plan("test+authority id 1", "third-party");
        let malformed = plan("%zz id", "malformed");
        let other = plan("meta-avatar-2", "ordinary");
        s.write(|tx| {
            for pack in [&avatar, &provider, &malformed, &other] {
                assert!(pack.save(tx, None)?);
                assert!(pack.pack().set_unseen(tx, true)?);
            }
            assert_eq!(
                avatar.pack().uninstall(tx, AutomaticAvatarTeardown)?,
                PreservedAvatar
            );
            let Provider(id) = provider.pack().uninstall(tx, User)? else {
                panic!("wrong route")
            };
            assert_eq!(id.authority, "test authority");
            assert_eq!(id.identifier, "id 1");
            assert_eq!(malformed.pack().uninstall(tx, User)?, InvalidProviderId);
            assert_eq!(
                other.pack().uninstall(tx, AutomaticAvatarTeardown)?,
                Local(PackRemoval::Removed {
                    stickers: 1,
                    android_success: true
                })
            );
            Ok(())
        })
        .unwrap();
        drop(s);
        let s = open(false);
        let catalog = s.read(InstalledPack::catalog).unwrap();
        assert_eq!(catalog.len(), 3);
        assert!(catalog.iter().all(|(_, unseen)| *unseen));
        s.read(|tx| {
            assert_eq!(avatar.pack().sticker_bytes(tx, 0)?.unwrap(), b"shared");
            assert_eq!(avatar.pack().tray_bytes(tx)?.unwrap(), b"tray");
            Ok(())
        })
        .unwrap();
        s.write(|tx| {
            assert_eq!(
                avatar.pack().uninstall(tx, User)?,
                Local(PackRemoval::Removed {
                    stickers: 1,
                    android_success: true
                })
            );
            assert_eq!(
                avatar.pack().uninstall(tx, User)?,
                Local(PackRemoval::Stale)
            );
            Ok(())
        })
        .unwrap();
        assert_eq!(s.read(InstalledPack::catalog).unwrap().len(), 2);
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
    #[test]
    fn drag_validates_positions_and_preserves_relative_order() {
        let mut order = PackOrder {
            original: Default::default(),
            ids: ["secret", "b", "c", "d"].map(String::from).to_vec(),
            dirty: false,
        };
        for (from, to) in [(-1, 0), (0, -1), (0, 4), (4, 1)] {
            assert!(!order.drag(from, to));
        }
        assert!(!order.dirty);
        assert!(order.drag(2, 2));
        assert!(order.dirty);
        assert!(order.drag(0, 3));
        assert_eq!(order.ids(), ["b", "c", "d", "secret"]);
        assert!(order.drag(3, 1));
        assert_eq!(order.ids(), ["b", "secret", "c", "d"]);
        assert!(!format!("{order:?}").contains("secret"));
    }

    #[test]
    fn reorder_replaces_hidden_positions_and_keeps_new_unseen_values() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("order.redb");
        let open = |create| {
            ProtocolStore::open(OpenOptions {
                path: path.clone(),
                account_id: AccountId::new("fixture").unwrap(),
                key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([44; 32]))),
                create,
            })
            .unwrap()
        };
        let store = open(true);
        let avatar = plan("a", "avatar").with_details(PackDetails {
            avatar: Some(true),
            ..Default::default()
        });
        let hidden = plan("hidden", "hidden");
        let b = plan("b", "B");
        let c = plan("c", "C");
        store
            .write(|tx| {
                for p in [&avatar, &hidden, &b, &c] {
                    assert!(p.save(tx, None)?);
                }
                hidden.pack().remove(tx, true)?;
                Ok(())
            })
            .unwrap();
        let mut order = store.read(PackOrder::read).unwrap();
        let mut stale = store.read(PackOrder::read).unwrap();
        assert_eq!(order.ids(), ["a", "c", "b"]);
        assert_eq!(
            store.write(|tx| order.save(tx)).unwrap(),
            PackOrderSave::Unchanged
        );
        assert!(order.drag(2, 1));
        assert!(stale.drag(0, 2));
        let rollback: Result<()> = store.write(|tx| {
            assert_eq!(order.save(tx)?, PackOrderSave::Staged);
            Err(Error::invalid("pack", "rollback"))
        });
        assert!(rollback.is_err());
        assert_eq!(store.read(PackOrder::read).unwrap().ids(), ["a", "c", "b"]);
        store
            .write(|tx| {
                assert!(b.pack().set_unseen(tx, true)?);
                assert_eq!(order.save(tx)?, PackOrderSave::Staged);
                assert_eq!(stale.save(tx)?, PackOrderSave::Stale);
                Ok(())
            })
            .unwrap();
        drop(store);
        let store = open(false);
        assert_eq!(store.read(PackOrder::read).unwrap().ids(), ["a", "b", "c"]);
        assert_eq!(
            store.read(InstalledPack::catalog).unwrap(),
            [("c".into(), false), ("b".into(), true), ("a".into(), false)]
        );
        assert!(store.write(|tx| hidden.save(tx, None)).unwrap());
        assert_eq!(
            store.read(PackOrder::read).unwrap().ids(),
            ["a", "hidden", "b", "c"]
        );
        assert_eq!(
            store
                .read(|tx| b.pack().sticker_bytes(tx, 0))
                .unwrap()
                .as_deref(),
            Some(b"shared".as_slice())
        );
    }
}
