//! Account-local projection of completed Android call reminder operations.
use super::{CallHistoryRow, Error, Result, Table, WriteTx};
use crate::model::call_log::{CallReminder, CallReminderRequest};

impl CallReminderRequest {
    /// Select from the ordered message rows belonging to this call.
    /// A missing preferred row falls back to the first result.
    pub fn message_row(&self, rows: &[i64], preferred: Option<i64>) -> Option<i64> {
        // Android 2.26.43.72 setReminderForCall$1.invokeSuspend 0024..0096
        // compares 18U.A0k before calling 07Z.A0u (List.get(0)).
        preferred
            .filter(|id| rows.contains(id))
            .or_else(|| rows.first().copied())
    }

    /// Apply a returned reminder ID to a previously read call snapshot.
    /// Supply the ordered call messages and the repository's local clock.
    /// None for the returned ID never clears an existing reminder.
    pub fn save_result(
        &self,
        tx: &mut WriteTx<'_>,
        snapshot: &CallHistoryRow,
        rows: &[i64],
        preferred: Option<i64>,
        returned_id: Option<&str>,
        repository_ms: i64,
    ) -> Result<bool> {
        let (Some(message_row_id), Some(id)) = (self.message_row(rows, preferred), returned_id)
        else {
            return Ok(false);
        };
        if self.delay_ms < 0 {
            return Err(Error::invalid("reminder_time", "negative reminder delay"));
        }
        // setReminderInternal$1.invokeSuspend 0368..037e and 03da..0454
        // stores the local clock plus relativeTimeMs and initializes notified=false.
        let record = CallReminder {
            id: id.to_owned(),
            message_row_id,
            timestamp: repository_ms.wrapping_add(self.delay_ms),
            notified: false,
        };
        snapshot.update_reminder(tx, self.call_log_row_id, Some(record))
    }
}

impl CallHistoryRow {
    /// Project an acknowledged cancellation for this snapshot only.
    /// Does not send a cancellation or modify any device alarm.
    pub fn cancel_reminder_result(&self, tx: &mut WriteTx<'_>, confirmed: bool) -> Result<bool> {
        // ReminderRepository.A02 00c4..0118 stops on missing record or false.
        let Some(local) = self.local.as_ref() else {
            return Ok(false);
        };
        if !confirmed || local.reminder.is_none() {
            return Ok(false);
        }
        self.update_reminder(tx, local.row_id, None)
    }

    fn update_reminder(
        &self,
        tx: &mut WriteTx<'_>,
        id: i64,
        next: Option<CallReminder>,
    ) -> Result<bool> {
        let Some(expected) = self.local.as_ref().filter(|l| l.row_id == id) else {
            return Ok(false);
        };
        // Rust store invariant: merge into the latest row, never import a
        // snapshot over newer call details or erase a replacement reminder.
        let Some(mut row): Option<CallHistoryRow> =
            tx.get_json(Table::Inbox, &self.key.record_key(tx.generation())?, 1)?
        else {
            return Ok(false);
        };
        if row.key != self.key {
            return Err(Error::invalid("call_history", "stored call key mismatch"));
        }
        let Some(local) = row.local.as_mut() else {
            return Ok(false);
        };
        if local.row_id != id || local.reminder != expected.reminder || local.reminder == next {
            return Ok(false);
        }
        local.reminder = next;
        row.save_local(tx)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::call_log::{CallHistoryColumns, CallHistoryKey};
    use crate::store::{
        AccountId, MasterKey, OpenOptions, ProtocolStore, StaticKeySource, tests::temp_store,
    };
    use std::sync::Arc;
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
    fn request() -> CallReminderRequest {
        CallReminderRequest {
            call_log_row_id: 17,
            delay_ms: 2500,
            custom: true,
        }
    }

    #[test]
    fn reminder_store_reopens_and_cancels_only_the_current_record() {
        let key = MasterKey::from_bytes([83; 32]);
        let (dir, db) = temp_store(key.clone());
        let original = call(17);
        let req = request();
        db.write(|tx| {
            original.save_local(tx)?;
            assert!(!req.save_result(tx, &original, &[], None, Some("unused"), 100)?);
            assert!(!req.save_result(tx, &original, &[4], None, None, 100)?);
            assert!(req.save_result(tx, &original, &[4, 7], Some(7), Some("one"), 100)?);
            Ok(())
        })
        .unwrap();
        drop(db);
        let db = ProtocolStore::open(OpenOptions {
            path: dir.path().join("protocol.redb"),
            account_id: AccountId::new("acct-1").unwrap(),
            key_source: Arc::new(StaticKeySource::new(key)),
            create: false,
        })
        .unwrap();
        let read = || db.read(|tx| original.key.read_local(tx)).unwrap().unwrap();
        let first = read();
        let reminder = first.local.as_ref().unwrap().reminder.as_ref().unwrap();
        assert_eq!(
            (
                reminder.message_row_id,
                reminder.timestamp,
                reminder.notified
            ),
            (7, 2600, false)
        );
        db.write(|tx| {
            assert!(!first.cancel_reminder_result(tx, false)?);
            assert!(!req.save_result(tx, &first, &[4], None, None, 100)?);
            let mut latest = first.clone();
            latest.video = !first.video;
            latest.save_local(tx)?;
            assert!(req.save_result(tx, &first, &[9, 4], Some(7), Some("two"), 200)?);
            assert!(!first.cancel_reminder_result(tx, true)?);
            assert!(!req.save_result(tx, &first, &[8], None, Some("late"), 300)?);
            Ok(())
        })
        .unwrap();
        let second = read();
        assert_ne!(second.video, first.video);
        assert_eq!(
            second
                .local
                .as_ref()
                .unwrap()
                .reminder
                .as_ref()
                .unwrap()
                .message_row_id,
            9
        );
        assert!(
            db.write(|tx| second.cancel_reminder_result(tx, true))
                .unwrap()
        );
        assert!(read().local.unwrap().reminder.is_none());
        assert!(
            !db.write(|tx| second.cancel_reminder_result(tx, true))
                .unwrap()
        );
    }
    #[test]
    fn reminder_store_refuses_wrong_row_and_rolls_back() {
        let (_dir, db) = temp_store(MasterKey::from_bytes([84; 32]));
        let row = call(17);
        let req = request();
        assert_eq!(req.message_row(&[-3, 0, 0], Some(0)), Some(0));
        assert_eq!(req.message_row(&[-3, 0], None), Some(-3));
        db.write(|tx| row.save_local(tx)).unwrap();
        let result: Result<()> = db.write(|tx| {
            let wrong = CallReminderRequest {
                call_log_row_id: 18,
                ..request()
            };
            assert!(!wrong.save_result(tx, &row, &[1], None, Some("x"), 0)?);
            assert!(req.save_result(tx, &row, &[1], None, Some("x"), 0)?);
            Err(Error::invalid("test", "rollback"))
        });
        assert!(result.is_err());
        assert_eq!(db.read(|tx| row.key.read_local(tx)).unwrap(), Some(row));
    }
}
