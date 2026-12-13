//! Account-local call history and read-only journal projections.
use super::{ConsumerId, ReadTx, Table, WriteTx, to_json};
use crate::{
    Error, Result,
    model::{
        call_log::{CallHistoryKey, CallHistoryRow},
        ids::{AccountGeneration, EventCursor},
        message::MessageContent,
    },
    sync::SyncEvent,
};

/// Which Android call-log projection to return from a journal batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallHistoryView {
    /// Ordinary sender reports before Android's prior-row decision.
    Candidates,
    /// Only ordinary reports with local history, returning the local row.
    Matched,
    /// Quoted display snapshots, including quotes without local history.
    Quotes,
}

impl CallHistoryKey {
    fn record_key(&self, generation: AccountGeneration) -> Result<Vec<u8>> {
        // Android 2.26.43.72 0kd.A07 001a..006e binds exactly these four
        // columns. The group and timestamp are not lookup columns.
        to_json(&(
            "call-history-v1",
            generation,
            &self.call_id,
            &self.user,
            self.from_me,
            self.transaction_id,
        ))
    }

    /// Read the current generation's explicitly saved local row.
    pub fn read_local(&self, tx: &ReadTx<'_>) -> Result<Option<CallHistoryRow>> {
        let row: Option<CallHistoryRow> =
            tx.get_json(Table::Inbox, &self.record_key(tx.generation())?, 1)?;
        if row.as_ref().is_some_and(|r| &r.key != self) {
            return Err(Error::invalid("call_history", "stored call key mismatch"));
        }
        Ok(row)
    }

    /// Remove this local row only. Historical journal events are independent.
    pub fn delete_local(&self, tx: &mut WriteTx<'_>) -> Result<bool> {
        tx.delete(Table::Inbox, &self.record_key(tx.generation())?)
    }
}

impl CallHistoryRow {
    /// Save a trusted local row for this account. The last write for the
    /// exact key wins. Never import sender reports as local history.
    pub fn save_local(&self, tx: &mut WriteTx<'_>) -> Result<()> {
        tx.put_json(
            Table::Inbox,
            &self.key.record_key(tx.generation())?,
            1,
            self,
        )
    }
}

impl CallHistoryView {
    /// Join a bounded journal page with local history in one read snapshot.
    /// The limit counts events before filtering. No cursor is acknowledged.
    pub fn read(
        self,
        tx: &ReadTx<'_>,
        consumer: &ConsumerId,
        after: EventCursor,
        limit: u32,
    ) -> Result<Vec<CallHistoryRow>> {
        if limit == 0 {
            return Err(Error::invalid("limit", "must be positive"));
        }
        let mut rows = Vec::new();
        for event in tx.read_events(consumer, after, limit)?.events {
            if event.account_generation != tx.generation()
                || event.account_id != *tx.store.account_id()
            {
                continue;
            }
            let SyncEvent::NewMessage(message) = event.event else {
                continue;
            };
            let candidate = match self {
                Self::Quotes if matches!(message.content, MessageContent::CallLog(_)) => continue,
                Self::Quotes => CallHistoryRow::reconcile(&message, None),
                Self::Matched | Self::Candidates => CallHistoryRow::from_message(&message, None),
            };
            let Some(mut candidate) = candidate else {
                continue;
            };
            let prior = candidate.key.read_local(tx)?;
            // FPs.CR7 01ee..0248 copies only the local silence reason to
            // a candidate. An ordinary matched report returns the prior row.
            if self == Self::Matched {
                rows.extend(prior);
            } else {
                if let Some(local) = prior {
                    candidate.offer_silence_reason = local.offer_silence_reason;
                }
                rows.push(candidate);
            }
        }
        Ok(rows)
    }
}
