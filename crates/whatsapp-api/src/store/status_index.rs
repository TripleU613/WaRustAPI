//! Local acceleration for the sender + UUID lookup in Android 2.26.43.72
//! 1tj.A0O. Only the self sender uses comparison send checkpoints.
use super::{Table, WriteTx};
use crate::Result;
use std::{collections::HashMap, sync::Mutex};

// An ambiguous ID stays ambiguous even if a third copy appears.
type Posts = HashMap<String, Option<Vec<u8>>>;
#[derive(Default)]
pub(super) struct Index(Mutex<Option<Posts>>);

pub(super) fn is_send(key: &[u8]) -> bool {
    key.starts_with(b"message:") && key.ends_with(b":send")
}

impl WriteTx<'_> {
    // redb serializes writers. Evict before a mutation, including on error,
    // and never publish a snapshot containing uncommitted writes.
    pub(super) fn invalidate_status_index(&mut self) {
        self.send_dirty = true;
        *self
            .store
            .status_index
            .0
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = None;
    }

    pub(crate) fn own_status_key(&self, id: &str) -> Result<Option<Vec<u8>>> {
        let mut cache = self
            .store
            .status_index
            .0
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if let Some(posts) = cache.as_ref() {
            return Ok(posts.get(id).cloned().flatten());
        }
        let posts = self.index_status_posts()?;
        let result = posts.get(id).cloned().flatten();
        if !self.send_dirty {
            *cache = Some(posts);
        }
        Ok(result)
    }

    fn index_status_posts(&self) -> Result<Posts> {
        // Skip deserializing the frame and frozen device list on unrelated sends.
        #[derive(serde::Deserialize)]
        struct Header {
            wire_id: Option<String>,
            chat: Option<String>,
        }
        let mut posts = Posts::new();
        let mut cursor = None;
        loop {
            let page = self.checkpoint_keys_after(b"message:", cursor.as_deref(), 256)?;
            if page.is_empty() {
                break;
            }
            cursor = page.last().cloned();
            for key in page {
                if !is_send(&key) {
                    continue;
                }
                let Some(bytes) = self.get(Table::Checkpoints, &key, 1)? else {
                    continue;
                };
                let Ok(Header {
                    wire_id: Some(id),
                    chat: Some(chat),
                }) = serde_json::from_slice(&bytes)
                else {
                    continue;
                };
                if chat == "status@broadcast" && id.len() == 32 {
                    posts
                        .entry(id)
                        .and_modify(|slot| *slot = None)
                        .or_insert(Some(key));
                }
            }
        }
        Ok(posts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{MasterKey, OpenOptions, ProtocolStore, StaticKeySource};
    #[test]
    fn own_status_index_survives_rollback_and_rebuilds_after_delete_and_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let open = |create| {
            ProtocolStore::open(OpenOptions {
                path: dir.path().join("lookup.redb"),
                account_id: crate::model::ids::AccountId::new("test").unwrap(),
                key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                    [8; 32],
                ))),
                create,
            })
            .unwrap()
        };
        let store = open(true);
        let id = "0123456789ABCDEF0123456789ABCDEF";
        let key = b"message:a:send";
        let other = b"message:b:send";
        let post = serde_json::json!({"chat":"status@broadcast","wire_id":id});
        store.write(|tx|{
            for i in 0..512{
                tx.put_json(Table::Checkpoints,format!("message:fixture-{i}:send").as_bytes(),1,&serde_json::json!({"chat":"123@g.us","wire_id":id,"wire":"x".repeat(4096)}))?;
            }
            tx.put_json(Table::Checkpoints,key,1,&post)
        }).unwrap();
        let lookup = |store: &ProtocolStore| store.write(|tx| tx.own_status_key(id)).unwrap();
        let start = std::time::Instant::now();
        assert_eq!(lookup(&store).as_deref(), Some(key.as_slice()));
        let cold = start.elapsed();
        let start = std::time::Instant::now();
        for _ in 0..10 {
            assert_eq!(lookup(&store).as_deref(), Some(key.as_slice()));
        }
        tracing::info!(
            "status index cold {cold:?}, mean warm {:?}",
            start.elapsed() / 10
        );
        assert!(store.status_index.0.lock().unwrap().is_some());
        let aborted: Result<()> = store.write(|tx| {
            tx.put_json(Table::Checkpoints, other, 1, &post)?;
            assert!(tx.own_status_key(id)?.is_none());
            Err(crate::Error::invalid("test", "rollback"))
        });
        assert!(aborted.is_err());
        assert!(store.status_index.0.lock().unwrap().is_none());
        assert_eq!(lookup(&store).as_deref(), Some(key.as_slice()));
        store
            .write(|tx| tx.put_json(Table::Checkpoints, other, 1, &post))
            .unwrap();
        assert!(lookup(&store).is_none());
        store
            .write(|tx| tx.delete(Table::Checkpoints, other))
            .unwrap();
        assert_eq!(lookup(&store).as_deref(), Some(key.as_slice()));
        drop(store);
        let store = open(false);
        assert!(store.status_index.0.lock().unwrap().is_none());
        assert_eq!(lookup(&store).as_deref(), Some(key.as_slice()));
        store
            .write(|tx| tx.delete(Table::Checkpoints, key))
            .unwrap();
        assert!(lookup(&store).is_none());
    }
}
