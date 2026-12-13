//! Encrypted chat preview checkpoints. The caller supplies resolved Android row IDs.
use super::{ReadTx, Table, WriteTx};
use crate::{Error, Result, model::preview::ChatPreview};

/// Android 2.26.43.72 0at.A08 selects the column using 0gO.A03.
#[derive(Clone, Copy)]
pub enum PreviewKey {
    /// jid_row_id.
    Jid(i64),
    /// account_jid_row_id.
    AccountJid(i64),
}

impl std::fmt::Debug for PreviewKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PreviewKey([redacted])")
    }
}

/// Resolved predicates for the missing-row branch of 0at.A0B.
/// Pass no insertion inputs when these facts are unknown.
#[derive(Clone, Copy)]
pub struct ChatInsert {
    /// 0Dn.A0Y(jid).
    pub restricted: bool,
    /// Origin equals 0iC.A04.
    pub exempt_origin: bool,
    /// 0Dn.A0c(jid).
    pub phone: bool,
    /// 0x9.A03(chat).
    pub phone_exception: bool,
    /// 0x9.A05(chat) and 1aa.A02() is false.
    pub orphaned_bot: bool,
    /// Account column already supplied or 0gO.A04 completed successfully.
    pub columns_ready: bool,
}

impl std::fmt::Debug for ChatInsert {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ChatInsert([redacted])")
    }
}

impl ChatInsert {
    fn allowed(self, key: PreviewKey) -> bool {
        // 0at.A0B 000c..0074, 0074..00c6, 00d6..0166 and 018e..01e6.
        let account = matches!(key, PreviewKey::AccountJid(_));
        (!self.restricted || self.exempt_origin || account)
            && (!account || !self.phone || self.phone_exception)
            && !self.orphaned_bot
            && self.columns_ready
    }
}

/// Result inside the caller's transaction. Only a successful commit makes a write durable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewSave {
    /// Existing values replaced.
    Updated,
    /// Missing row created.
    Inserted,
    /// Creation conditions failed or were unavailable.
    Refused,
    /// Prior snapshot no longer matches.
    Stale,
}

impl PreviewKey {
    pub(super) fn key(self, store: &super::ProtocolStore) -> Result<Vec<u8>> {
        let (column, id) = match self {
            Self::Jid(id) => ("jid", id),
            Self::AccountJid(id) => ("account", id),
        };
        if id <= 0 {
            return Err(Error::invalid("preview", "unresolved chat row"));
        }
        // Checkpoint keys are normally clear. Blind the ID and column together.
        let logical = format!("chat-preview:{column}:{id}");
        let mut key = b"chat-preview:".to_vec();
        key.extend(store.blinded_index(Table::Checkpoints, logical.as_bytes()));
        Ok(key)
    }

    /// Read all six columns from the same encrypted snapshot.
    pub fn read(self, tx: &ReadTx<'_>) -> Result<Option<ChatPreview>> {
        tx.get_json(Table::Checkpoints, &self.key(tx.store)?, 1)
    }

    /// Save the result of ChatPreview::hidden_write. Pass the snapshot used to
    /// compute it as expected, and supply creation facts only for a known new row.
    /// Propagate errors to roll back other work in the transaction.
    pub fn save(
        self,
        tx: &mut WriteTx<'_>,
        expected: Option<ChatPreview>,
        next: ChatPreview,
        insert: Option<ChatInsert>,
    ) -> Result<PreviewSave> {
        let key = self.key(tx.store)?;
        let current = tx.get_json::<ChatPreview>(Table::Checkpoints, &key, 1)?;
        // Local concurrency guard before Android 0at.A0a's update/insert decision.
        if current != expected {
            return Ok(PreviewSave::Stale);
        }
        let outcome = if current.is_some() {
            PreviewSave::Updated
        } else if insert.is_some_and(|facts| facts.allowed(self)) {
            PreviewSave::Inserted
        } else {
            return Ok(PreviewSave::Refused);
        };
        tx.put_json(Table::Checkpoints, &key, 1, &next)?;
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        model::{ids::AccountId, preview::PreviewPointer},
        store::{MasterKey, OpenOptions, ProtocolStore, StaticKeySource},
    };
    use std::sync::Arc;
    const ORDINARY: ChatInsert = ChatInsert {
        restricted: false,
        exempt_origin: false,
        phone: false,
        phone_exception: false,
        orphaned_bot: false,
        columns_ready: true,
    };

    #[test]
    fn preview_insert_predicates_follow_chat_store() {
        let jid = PreviewKey::Jid(3);
        let account = PreviewKey::AccountJid(3);
        let restricted = ChatInsert {
            restricted: true,
            ..ORDINARY
        };
        assert!(!restricted.allowed(jid));
        assert!(restricted.allowed(account));
        assert!(
            ChatInsert {
                exempt_origin: true,
                ..restricted
            }
            .allowed(jid)
        );
        let phone = ChatInsert {
            phone: true,
            ..ORDINARY
        };
        assert!(phone.allowed(jid));
        assert!(!phone.allowed(account));
        assert!(
            ChatInsert {
                phone_exception: true,
                ..phone
            }
            .allowed(account)
        );
        for key in [jid, account] {
            assert!(
                !ChatInsert {
                    orphaned_bot: true,
                    ..ORDINARY
                }
                .allowed(key)
            );
            assert!(
                !ChatInsert {
                    columns_ready: false,
                    ..ORDINARY
                }
                .allowed(key)
            );
        }
    }

    #[test]
    fn preview_checkpoint_reopen_conflict_and_rollback() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preview.redb");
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
        let key = PreviewKey::Jid(987654321);
        let pointer = PreviewPointer { id: 42, sort: 80 };
        let prior = ChatPreview {
            display: pointer,
            last: pointer,
            last_sticker_annotation_sort_id: 75,
            sort_timestamp: 1234567890123,
        };
        let next = prior
            .hidden_write([Some(PreviewPointer { id: 32, sort: 60 }); 2], |_| {
                Some((1234567890122, None))
            })
            .unwrap();
        store
            .write(|tx| {
                assert_eq!(key.save(tx, None, prior, None)?, PreviewSave::Refused);
                assert_eq!(
                    key.save(tx, None, prior, Some(ORDINARY))?,
                    PreviewSave::Inserted
                );
                assert_eq!(
                    key.save(tx, None, next, Some(ORDINARY))?,
                    PreviewSave::Stale
                );
                Ok(())
            })
            .unwrap();
        let rollback: Result<()> = store.write(|tx| {
            assert_eq!(key.save(tx, Some(prior), next, None)?, PreviewSave::Updated);
            Err(Error::invalid("preview", "rollback fixture"))
        });
        assert!(rollback.is_err());
        drop(store);
        let store = open(false);
        assert_eq!(store.read(|tx| key.read(tx)).unwrap(), Some(prior));
        assert_eq!(
            store
                .read(|tx| PreviewKey::AccountJid(987654321).read(tx))
                .unwrap(),
            None
        );
        assert!(store.read(|tx| PreviewKey::Jid(-1).read(tx)).is_err());
        store
            .write(|tx| {
                assert_eq!(key.save(tx, Some(prior), next, None)?, PreviewSave::Updated);
                assert_eq!(key.save(tx, Some(prior), prior, None)?, PreviewSave::Stale);
                Ok(())
            })
            .unwrap();
        drop(store);
        let disk = std::fs::read(&path).unwrap();
        for marker in [
            "987654321",
            "1234567890122",
            "last_sticker_annotation_sort_id",
        ] {
            assert!(!disk.windows(marker.len()).any(|w| w == marker.as_bytes()));
        }
        assert_eq!(open(false).read(|tx| key.read(tx)).unwrap(), Some(next));
    }
}
