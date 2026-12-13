//! Read the two Android call-detail input lists in one local store snapshot.
use super::{CallHistoryKey, CallHistoryRow, CallInfoQuery, CallInfoRow, ReadTx, Result};
use crate::model::call_log::{CallListLoad, CallListSource};
use std::collections::HashMap;

/// Resolved calls from a single account generation, before display filtering.
pub struct CallDetailRows {
    source: CallListSource,
    rows: Vec<CallHistoryRow>,
}

impl std::fmt::Debug for CallDetailRows {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CallDetailRows([redacted])")
    }
}

impl CallDetailRows {
    /// Read the Android 2.26.43.72 FmN history path for a resolved JID.
    /// mapped_chat is the optional 0f5.A08 result after chat ID resolution.
    /// The supplied joins must belong to the same account as tx.
    pub fn history(
        tx: &ReadTx<'_>,
        jid_type: i32,
        original_chat: i64,
        mapped_chat: Option<i64>,
        links: &[CallInfoRow<'_>],
    ) -> Result<Self> {
        // 0Dn.A0l accepts 1 and 2. FmN 023c..0258 and 02e2..0310
        // limit both paths to 100 before resolving joined call keys.
        let (query, chat) = match jid_type {
            1 | 2 => (CallInfoQuery::Group, original_chat),
            _ => (
                CallInfoQuery::User(100),
                mapped_chat.unwrap_or(original_chat),
            ),
        };
        Ok(Self {
            source: CallListSource::History,
            rows: query.read(tx, chat, links)?,
        })
    }

    /// Read explicit F5A keys in order. Preserve repeated hits and skip misses.
    /// The lookup cache lives only for this read, never across transactions.
    pub fn selected(tx: &ReadTx<'_>, keys: &[CallHistoryKey]) -> Result<Self> {
        // FmR 0cce..0d18 invokes 0ka.A08 per key. Cache only successful
        // lookups as in 0ka.A08 0028..0032. Database errors propagate.
        let mut positions: HashMap<&CallHistoryKey, usize> = HashMap::new();
        let mut rows: Vec<CallHistoryRow> = Vec::new();
        for key in keys {
            if let Some(&index) = positions.get(key) {
                rows.push(rows[index].clone());
            } else if let Some(call) = key.read_local(tx)? {
                positions.insert(key, rows.len());
                rows.push(call);
            }
        }
        Ok(Self {
            source: CallListSource::SelectedKeys,
            rows,
        })
    }

    /// Apply the matching display rules to these resolved calls.
    /// A missing replacement keeps the previous list. Missing required local
    /// details return None. The resulting projection borrows only this snapshot.
    pub fn load(
        &self,
        full_history_mode: Option<bool>,
        feature_7976: bool,
        excluded: Option<&CallHistoryKey>,
    ) -> Option<CallListLoad<'_>> {
        self.source
            .load(&self.rows, full_history_mode, feature_7976, excluded)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::call_log::{CallHistoryColumns, CallListItem};
    use crate::store::{MasterKey, tests::temp_store};

    fn call(id: i64) -> CallHistoryRow {
        CallHistoryColumns {
            row_id: id,
            timestamp: id,
            ..Default::default()
        }
        .project(
            CallHistoryKey {
                call_id: format!("private-{id}"),
                user: "12345@lid".into(),
                from_me: false,
                transaction_id: 1,
            },
            None,
            &[],
            |_| None,
        )
    }
    fn link(row: &CallHistoryRow, chat: i64) -> CallInfoRow<'_> {
        CallInfoRow {
            chat_row_id: chat,
            message_type: 90,
            sort_id: 0,
            call_row_id: row.local.as_ref().unwrap().row_id,
            group_row_id: Some(0),
            from_me: Some(0),
            has_participant_row: false,
            has_joinable_row: false,
            key: Some(&row.key),
        }
    }

    #[test]
    fn call_detail_maps_only_user_queries_and_limits_before_resolution() {
        let (_dir, db) = temp_store(MasterKey::from_bytes([47; 32]));
        let original = call(1);
        let mapped = call(2);
        db.write(|tx| {
            original.save_local(tx)?;
            mapped.save_local(tx)
        })
        .unwrap();
        let head = db.journal_head().unwrap();
        let links = [link(&original, 10), link(&mapped, 11)];
        let read = |kind, alias, links: &[CallInfoRow<'_>]| {
            db.read(|tx| CallDetailRows::history(tx, kind, 10, alias, links))
                .unwrap()
        };
        for kind in [0, 1, 2, 3, 28] {
            for alias in [None, Some(11)] {
                let saved = read(kind, alias, &links);
                let expected = if alias.is_some() && !matches!(kind, 1 | 2) {
                    &mapped.key
                } else {
                    &original.key
                };
                assert_eq!(
                    saved.load(None, true, None).unwrap().current_key,
                    Some(expected)
                );
            }
        }
        let mut page = vec![
            CallInfoRow {
                key: None,
                sort_id: 1,
                ..links[0]
            };
            100
        ];
        page.push(links[0]);
        for kind in [1, 28] {
            let saved = read(kind, None, &page);
            let load = saved.load(None, true, None).unwrap();
            assert!(load.current_key.is_none());
            assert!(load.replacement.unwrap().entries.is_empty());
        }
        assert_eq!(db.journal_head().unwrap(), head);
    }

    #[test]
    fn call_detail_key_cache_is_scoped_to_one_read_and_keeps_duplicates() {
        let (_dir, db) = temp_store(MasterKey::from_bytes([48; 32]));
        let mut first = call(1);
        first.group = Some("group".into());
        let other = call(2);
        db.write(|tx| {
            first.save_local(tx)?;
            other.save_local(tx)
        })
        .unwrap();
        let mut missing = first.key.clone();
        missing.transaction_id += 1;
        let keys = [
            missing,
            first.key.clone(),
            other.key.clone(),
            first.key.clone(),
        ];
        let read = || db.read(|tx| CallDetailRows::selected(tx, &keys)).unwrap();
        let saved = read();
        assert!(!format!("{saved:?}").contains("private"));
        db.write(|tx| first.key.delete_local(tx)).unwrap();
        let old = saved.load(None, true, None).unwrap();
        assert_eq!(old.current_key, Some(&first.key));
        let list = old.replacement.unwrap();
        assert_eq!(list.entries, [&first, &other, &first]);
        assert_eq!(
            list.sections(|_| true, |_| "Today".into()).unwrap(),
            [
                CallListItem::Header {
                    label: "Today".into(),
                    show_more: true
                },
                CallListItem::Row(1)
            ]
        );
        let current = read();
        let load = current.load(None, true, None).unwrap();
        assert_eq!(load.current_key, Some(&other.key));
        assert!(load.replacement.is_none());
    }
}
