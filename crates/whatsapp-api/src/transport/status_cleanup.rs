//! Android 2.26.43.72 FK1.Brp pending status revocation retention.
use super::{account_authority, clock};
use crate::{
    Result,
    model::time::Timestamp,
    session::AccountRecord,
    store::{ProtocolStore, Table, WriteTx},
};
use serde::{Deserialize, Serialize};

pub(super) const PREFIX: &str = "status-orphan-revoke:";
const LAST: &[u8] = b"status-orphan-cleanup-last";
const DAY: i64 = 86_400_000;
// FK1.Brp 0ede..0ee6 and 0f40..0f8c use the same 0xa4cb800 ms interval.
const RETENTION: i64 = 0xa4cb800;

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Pending {
    Legacy(bool),
    Created(i64),
}

pub(super) fn present(tx: &WriteTx<'_>, key: &[u8]) -> Result<bool> {
    Ok(matches!(
        tx.get_json::<Pending>(Table::Checkpoints, key, 1)?,
        Some(Pending::Created(_) | Pending::Legacy(true))
    ))
}

pub(super) fn record(tx: &mut WriteTx<'_>, key: &[u8]) -> Result<()> {
    if present(tx, key)? {
        return Ok(());
    }
    // ADn.A02 -> 2LE.A02 and FK1.Brp -> 2L9.A01 both call 08q.A00.
    // Approximate with confirmed time until NTP preference is available.
    let now = clock::a04_now_in_write(tx, Timestamp::now().0)?;
    tx.put_json(Table::Checkpoints, key, 1, &Pending::Created(now))
}

fn due(last: Option<i64>, local: i64) -> bool {
    last.is_none_or(|t| local < t || local.saturating_sub(t) >= DAY)
}

pub(super) fn run(store: &ProtocolStore, expected: &[u8; 32]) -> Result<()> {
    let local = Timestamp::now().0;
    if !store.read(|tx| {
        Ok(due(tx.get_json(Table::Checkpoints, LAST, 1)?, local)
            && tx.has_checkpoint_prefix(PREFIX.as_bytes())?)
    })? {
        return Ok(());
    }
    store.write(|tx| {
        let account = AccountRecord::load_in_write(tx)?;
        if account.is_none()
            || account_authority::fingerprint(tx.generation(), account.as_ref())? != *expected
            || !due(tx.get_json(Table::Checkpoints, LAST, 1)?, local)
            || tx
                .checkpoint_keys_after(PREFIX.as_bytes(), None, 1)?
                .is_empty()
        {
            return Ok(());
        }
        let now = clock::a04_now_in_write(tx, local)?;
        prune(tx, now)?;
        tx.put_json(Table::Checkpoints, LAST, 1, &local)
    })
}

fn prune(tx: &mut WriteTx<'_>, now: i64) -> Result<usize> {
    let cutoff = now.saturating_sub(RETENTION);
    let mut after = None;
    let mut removed = 0;
    loop {
        let keys = tx.checkpoint_keys_after(PREFIX.as_bytes(), after.as_deref(), 128)?;
        if keys.is_empty() {
            return Ok(removed);
        }
        for key in &keys {
            match tx.get_json::<Pending>(Table::Checkpoints, key, 1)? {
                // Legacy records have no trustworthy creation time. Start their
                // retention window at the first successful migration.
                Some(Pending::Legacy(true)) => {
                    tx.put_json(Table::Checkpoints, key, 1, &Pending::Created(now))?
                }
                Some(Pending::Created(t)) if t < cutoff => {
                    tx.delete(Table::Checkpoints, key)?;
                    removed += 1;
                }
                _ => {}
            }
        }
        after = keys.last().cloned();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        model::ids::AccountId,
        store::{MasterKey, OpenOptions, StaticKeySource},
    };
    #[test]
    fn status_cleanup_strict_cutoff_migration_and_owner() {
        let dir = tempfile::tempdir().unwrap();
        let store = ProtocolStore::open(OpenOptions {
            path: dir.path().join("status.redb"),
            account_id: AccountId::new("fixture").unwrap(),
            create: true,
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([8; 32]))),
        })
        .unwrap();
        let account = AccountRecord::default();
        let expected = account_authority::fingerprint(store.generation(), Some(&account)).unwrap();
        store.write(|tx| account.save(tx)).unwrap();
        run(&store, &expected).unwrap();
        assert!(
            store
                .read(|tx| tx.get(Table::Checkpoints, LAST, 1))
                .unwrap()
                .is_none()
        );
        let key = |n| format!("{PREFIX}{n}");
        let legacy = key(200);
        let now = 3 * DAY;
        store
            .write(|tx| {
                for n in 0..=130 {
                    tx.put_json(
                        Table::Checkpoints,
                        key(n).as_bytes(),
                        1,
                        &(DAY + n - 129_i64),
                    )?;
                }
                tx.put_json(Table::Checkpoints, legacy.as_bytes(), 1, &true)?;
                tx.put_json(Table::Checkpoints, b"status-revoked:fixture", 1, &true)?;
                Ok(())
            })
            .unwrap();
        let rollback: Result<()> = store.write(|tx| {
            assert_eq!(prune(tx, now)?, 129);
            Err(crate::Error::invalid("test", "rollback"))
        });
        assert!(rollback.is_err());
        store
            .write(|tx| {
                assert_eq!(prune(tx, now)?, 129);
                assert!(present(tx, key(129).as_bytes())?);
                assert!(present(tx, key(130).as_bytes())?);
                assert_eq!(prune(tx, now + 1)?, 1);
                assert_eq!(prune(tx, now + 2 * DAY)?, 1);
                assert!(present(tx, legacy.as_bytes())?);
                assert_eq!(prune(tx, now + 2 * DAY + 1)?, 1);
                assert!(!present(tx, legacy.as_bytes())?);
                assert_eq!(
                    tx.get_json::<bool>(Table::Checkpoints, b"status-revoked:fixture", 1)?,
                    Some(true)
                );
                tx.put_json(Table::Checkpoints, legacy.as_bytes(), 1, &1_i64)
            })
            .unwrap();
        run(&store, &[0; 32]).unwrap();
        assert!(store.write(|tx| present(tx, legacy.as_bytes())).unwrap());
        run(&store, &expected).unwrap();
        assert!(!store.write(|tx| present(tx, legacy.as_bytes())).unwrap());
        assert!(!due(Some(now), now + DAY - 1));
        assert!(due(Some(now), now + DAY));
    }
}
