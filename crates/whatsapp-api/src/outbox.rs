//! Durable outbox (docs/design/README.md section 12).
//!
//! `enqueue` commits an immutable intent and returns a [`SendTicket`]. It
//! claims nothing about server acceptance or delivery. Attempt progress and
//! delivery facts are recorded as separate, append-only facts. Enqueue itself
//! never transmits. The default profile stays offline; the explicit comparison
//! runtime can reserve and transmit supported intents from this same outbox.

use std::{collections::BTreeMap, sync::Arc};

use bytes::Bytes;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{Error, Result};
use crate::model::ids::{ClientRequestId, LocalMessageId, MessageId};
use crate::model::message::MessageContent;
use crate::model::send::{AttemptProgress, DeliveryFact, SendRequest, SendStatus, SendTicket};
use crate::model::time::Timestamp;
use crate::profile::Limits;
use crate::store::{ProtocolStore, ReadTx, Table, WriteTx};
use crate::sync::{SendStatusUpdate, SyncEvent};
use crate::transport::ConnectionEpoch;

const RECORD_V1: u16 = 1;

/// One prepared/transmitted attempt under a logical message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttemptRecord {
    /// Attempt index (0-based) under the logical message.
    pub index: u32,
    /// When the attempt was prepared.
    pub prepared_at: Timestamp,
    /// Connection epoch used for transmission, if it was written to a socket.
    pub epoch: Option<ConnectionEpoch>,
    /// Prepared E2EE payload (encrypted at rest by the store). Never Noise
    /// ciphertext: retransmission needs fresh transport encryption.
    pub payload: Option<Bytes>,
    /// Whether this attempt was a protocol-directed re-encryption.
    pub re_encryption: bool,
}

/// Durable outbox entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutboxEntry {
    /// Local identity.
    pub local_id: LocalMessageId,
    /// Caller idempotency key.
    pub client_request_id: ClientRequestId,
    /// Immutable intent.
    pub intent: SendRequest,
    /// SHA-256 over the semantic content of the intent.
    pub semantic_hash: [u8; 32],
    /// Wire ID once generated in the profile's format.
    pub wire_id: Option<MessageId>,
    /// Local attempt progress.
    pub progress: AttemptProgress,
    /// Attempts, in order.
    pub attempts: Vec<AttemptRecord>,
    /// Delivery facts, in observation order.
    pub facts: Vec<DeliveryFact>,
    /// Accept time.
    pub accepted_at: Timestamp,
    /// Last update time.
    pub updated_at: Timestamp,
}

impl OutboxEntry {
    /// The ticket for this entry.
    pub fn ticket(&self) -> SendTicket {
        SendTicket {
            local_id: self.local_id,
            client_request_id: self.client_request_id.clone(),
            wire_id: self.wire_id.clone(),
            accepted_at: self.accepted_at,
        }
    }

    /// The status view.
    pub fn status(&self) -> SendStatus {
        SendStatus {
            ticket: self.ticket(),
            progress: self.progress,
            facts: self.facts.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct IdempotencyRecord {
    local_id: LocalMessageId,
    semantic_hash: [u8; 32],
}

type WireLookupPage = Vec<(Vec<u8>, Vec<u8>)>;

fn find_wire_matches<T>(
    wire_ids: &[MessageId],
    mut page: impl FnMut(Option<&[u8]>) -> Result<WireLookupPage>,
    select: impl Fn(OutboxEntry) -> T,
) -> Result<BTreeMap<&MessageId, Option<T>>> {
    let mut matches: BTreeMap<_, _> = wire_ids.iter().map(|id| (id, None)).collect();
    let mut cursor = None;
    loop {
        let rows = page(cursor.as_deref())?;
        let done = rows.len() < 256;
        cursor = rows.last().map(|(key, _)| key.clone());
        for (key, bytes) in rows {
            let entry: OutboxEntry = serde_json::from_slice(&bytes)
                .map_err(|_| Error::invalid("outbox", "invalid saved outbox entry"))?;
            if let Some(slot) = entry.wire_id.as_ref().and_then(|id| matches.get_mut(id)) {
                if slot.is_some() {
                    return Err(Error::invalid("outbox", "duplicate outbox wire id"));
                }
                if key.as_slice() != entry.local_id.0 {
                    return Err(Error::invalid(
                        "outbox",
                        "wire reservation has inconsistent local id",
                    ));
                }
                *slot = Some(select(entry));
            }
        }
        if done {
            return Ok(matches);
        }
    }
}

fn find_wire_entry(
    wire_id: &MessageId,
    page: impl FnMut(Option<&[u8]>) -> Result<WireLookupPage>,
) -> Result<Option<OutboxEntry>> {
    Ok(
        find_wire_matches(std::slice::from_ref(wire_id), page, |entry| entry)?
            .remove(wire_id)
            .flatten(),
    )
}

fn semantic_hash(req: &SendRequest) -> Result<[u8; 32]> {
    #[derive(Serialize)]
    struct Semantic<'a> {
        chat: &'a crate::model::ids::ChatId,
        content: &'a MessageContent,
    }
    let bytes = serde_json::to_vec(&Semantic {
        chat: &req.chat,
        content: &req.content,
    })
    .map_err(|e| Error::invalid("send_request", e.to_string()))?;
    Ok(Sha256::digest(&bytes).into())
}

fn idempotency_key(namespace: &str, id: &ClientRequestId) -> Vec<u8> {
    let mut k = Vec::with_capacity(2 + namespace.len() + id.as_str().len());
    k.extend_from_slice(&(namespace.len() as u16).to_be_bytes());
    k.extend_from_slice(namespace.as_bytes());
    k.extend_from_slice(id.as_str().as_bytes());
    k
}

fn validate(req: &SendRequest, limits: &Limits) -> Result<()> {
    match &req.content {
        MessageContent::Text { body, quoted, .. } => {
            if body.is_empty() {
                return Err(Error::invalid("content.body", "must not be empty"));
            }
            if quoted
                .as_ref()
                .is_some_and(|q| q.key.chat.jid().to_non_ad() != req.chat.jid().to_non_ad())
            {
                return Err(Error::invalid(
                    "content.quoted",
                    "quoted message belongs to another chat",
                ));
            }
            if body.len() > limits.max_text_len as usize {
                return Err(Error::ResourceExhausted {
                    resource: "text length",
                    limit: u64::from(limits.max_text_len),
                });
            }
            Ok(())
        }
        MessageContent::Reaction { target, emoji } => {
            crate::transport::reactions::validate(req.chat.jid(), target, emoji.as_deref())
        }
        MessageContent::Poll {
            name,
            options,
            selectable_count,
        } => crate::transport::polls::validate_poll(name, options, *selectable_count),
        MessageContent::PollVote { target, selected } => {
            if target.key.chat.jid().to_non_ad() != req.chat.jid().to_non_ad() {
                return Err(Error::invalid("content", "vote targets another chat"));
            }
            if selected.len() > crate::transport::polls::MAX_OPTIONS {
                return Err(Error::invalid("content", "too many selected options"));
            }
            Ok(())
        }
        MessageContent::DisappearingTimer { seconds } => {
            crate::transport::chat_settings::validate_timer(*seconds)
        }
        MessageContent::ChatPrivacy { .. } => Ok(()),
        MessageContent::KeepInChat { target, .. } => {
            crate::transport::chat_settings::validate_keep(req.chat.jid(), target)
        }
        MessageContent::MediaQuestion(_)
        | MessageContent::MediaQuestionReply(_)
        | MessageContent::Question(_)
        | MessageContent::QuestionReply(_)
        | MessageContent::QuestionResponse(_)
        | MessageContent::StatusQuestionAnswer(_) => {
            Err(Error::invalid("content", "questions are receive-only"))
        }
        MessageContent::Spoiler(_) => Err(Error::invalid("content", "spoilers are receive-only")),
        MessageContent::StatusStickerInteraction(_) | MessageContent::StatusNotification(_) => {
            Err(Error::invalid(
                "content",
                "status notifications and sticker interactions are receive-only",
            ))
        }
        MessageContent::ChannelInvitation { .. } => Err(Error::invalid(
            "content",
            "channel invitations are receive-only",
        )),
        MessageContent::GroupInvitation { .. } | MessageContent::Album { .. } => Err(
            Error::invalid("content", "group invitations and albums are receive-only"),
        ),
        MessageContent::PollOptionAdded(_) | MessageContent::AndroidPoll { .. } => {
            Err(Error::invalid("content", "extended polls are receive-only"))
        }
        MessageContent::PollSnapshot { .. } | MessageContent::PollOptionImage { .. } => {
            Err(Error::invalid(
                "content",
                "poll snapshots and option images are receive-only",
            ))
        }
        MessageContent::EventResponse(_) => Err(Error::invalid(
            "content",
            "event responses are receive-only",
        )),
        MessageContent::EventCover { .. } => {
            Err(Error::invalid("content", "event covers are receive-only"))
        }
        MessageContent::CalendarEvent { .. } | MessageContent::EventInvitation { .. } => Err(
            Error::invalid("content", "calendar messages are receive-only"),
        ),
        MessageContent::StickerPack { .. } => {
            Err(Error::invalid("content", "sticker packs are receive-only"))
        }
        MessageContent::Order { .. } => Err(Error::invalid("content", "orders are receive-only")),
        MessageContent::Catalog { .. } => {
            Err(Error::invalid("content", "catalogs are receive-only"))
        }
        MessageContent::Product { .. } | MessageContent::Carousel { .. } => Err(Error::invalid(
            "content",
            "products and carousels are receive-only",
        )),
        MessageContent::InteractiveMenu { .. } => Err(Error::invalid(
            "content",
            "interactive menus are receive-only",
        )),
        MessageContent::TemplateMenu { .. } => {
            Err(Error::invalid("content", "template menus are receive-only"))
        }
        MessageContent::ButtonMenu { .. } => {
            Err(Error::invalid("content", "button menus are receive-only"))
        }
        MessageContent::ListMenu { .. } => {
            Err(Error::invalid("content", "list menus are receive-only"))
        }
        MessageContent::Selection { .. } => Err(Error::invalid(
            "content",
            "selection replies are receive-only",
        )),
        MessageContent::CallLog(_) => Err(Error::invalid("content", "call logs are receive-only")),
        MessageContent::PhoneNumberRequest { .. } => Err(Error::invalid(
            "content",
            "phone number requests are receive-only",
        )),
        MessageContent::LocationRequest { .. } | MessageContent::LocationRequestCancelled(_) => {
            Err(Error::invalid(
                "content",
                "location requests are receive-only",
            ))
        }
        MessageContent::LiveLocation { .. } => {
            Err(Error::invalid("content", "live location is receive-only"))
        }
        MessageContent::Location { .. } => {
            Err(Error::invalid("content", "static location is receive-only"))
        }
        MessageContent::Contacts { .. } => {
            Err(Error::invalid("content", "contact sharing is receive-only"))
        }
        MessageContent::Unsupported(_) => Err(Error::invalid(
            "content",
            "cannot send an Unsupported message form",
        )),
        MessageContent::Media { reference, .. } if reference.album.is_some() => {
            Err(Error::invalid("content", "album links are receive-only"))
        }
        MessageContent::Media {
            quoted: Some(quoted),
            ..
        } if quoted.key.chat.jid().to_non_ad() != req.chat.jid().to_non_ad() => Err(
            Error::invalid("content.quoted", "quoted message belongs to another chat"),
        ),
        _ => Ok(()),
    }
}

/// Outbox operations. All methods run inside a caller-provided transaction so
/// they commit atomically with related state.
#[derive(Debug, Clone)]
pub struct Outbox {
    namespace: String,
    limits: Limits,
}

impl Outbox {
    /// Create an outbox for a caller namespace (idempotency scope).
    pub fn new(namespace: impl Into<String>, limits: Limits) -> Self {
        Self {
            namespace: namespace.into(),
            limits,
        }
    }

    /// Durably accept an intent. Returns the ticket and whether it was newly
    /// created (`false` for an identical repeat).
    pub fn enqueue(&self, tx: &mut WriteTx<'_>, req: &SendRequest) -> Result<(SendTicket, bool)> {
        validate(req, &self.limits)?;
        let hash = semantic_hash(req)?;
        let ikey = idempotency_key(&self.namespace, &req.client_request_id);
        if let Some(existing) =
            tx.get_json::<IdempotencyRecord>(Table::Idempotency, &ikey, RECORD_V1)?
        {
            if existing.semantic_hash != hash {
                return Err(Error::IdempotencyConflict(req.client_request_id.clone()));
            }
            let entry: OutboxEntry = tx
                .get_json(Table::Outbox, &existing.local_id.0, RECORD_V1)?
                .ok_or_else(|| {
                    Error::Storage(crate::store::StoreError::Serialization(
                        "idempotency record without outbox entry".into(),
                    ))
                })?;
            return Ok((entry.ticket(), false));
        }
        let count = tx.count(Table::Outbox)?;
        if count >= u64::from(self.limits.max_outbox_entries) {
            return Err(Error::ResourceExhausted {
                resource: "outbox entries",
                limit: u64::from(self.limits.max_outbox_entries),
            });
        }
        let now = Timestamp::now();
        let entry = OutboxEntry {
            local_id: LocalMessageId::generate()?,
            client_request_id: req.client_request_id.clone(),
            intent: req.clone(),
            semantic_hash: hash,
            wire_id: None,
            progress: AttemptProgress::Queued,
            attempts: Vec::new(),
            facts: Vec::new(),
            accepted_at: now,
            updated_at: now,
        };
        tx.put_json(Table::Outbox, &entry.local_id.0, RECORD_V1, &entry)?;
        tx.put_json(
            Table::Idempotency,
            &ikey,
            RECORD_V1,
            &IdempotencyRecord {
                local_id: entry.local_id,
                semantic_hash: hash,
            },
        )?;
        tx.append_event(SyncEvent::SendStatusChanged(SendStatusUpdate {
            local_id: entry.local_id,
            progress: Some(AttemptProgress::Queued),
            fact: None,
        }))?;
        Ok((entry.ticket(), true))
    }

    /// Load an entry.
    pub fn get(&self, tx: &ReadTx<'_>, local_id: LocalMessageId) -> Result<Option<OutboxEntry>> {
        tx.get_json(Table::Outbox, &local_id.0, RECORD_V1)
    }

    /// Find one unambiguous wire reservation across all namespaces. A saved
    /// wire ID is not proof of socket write, acceptance or delivery.
    pub fn by_wire_id(&self, tx: &ReadTx<'_>, wire_id: &MessageId) -> Result<Option<OutboxEntry>> {
        find_wire_entry(wire_id, |cursor| {
            tx.scan_after(Table::Outbox, RECORD_V1, cursor, 256)
        })
    }

    /// The same read-only lookup inside an existing event/ratchet transaction.
    pub fn by_wire_id_in_write(
        &self,
        tx: &WriteTx<'_>,
        wire_id: &MessageId,
    ) -> Result<Option<OutboxEntry>> {
        find_wire_entry(wire_id, |cursor| {
            tx.scan_after(Table::Outbox, RECORD_V1, cursor, 256)
        })
    }

    /// Resolve one receipt's unique wire IDs across all namespaces before
    /// applying any facts. Keep only local IDs between pages. Visit in the
    /// same sorted order as the receipt parser, inside the caller's transaction.
    #[cfg(all(
        feature = "experimental-signal-crypto",
        feature = "experimental-noise",
        feature = "experimental-transport"
    ))]
    pub(crate) fn record_wire_matches(
        &self,
        tx: &mut WriteTx<'_>,
        wire_ids: &[MessageId],
        mut record: impl FnMut(&mut WriteTx<'_>, &MessageId, OutboxEntry) -> Result<usize>,
    ) -> Result<usize> {
        if let [id] = wire_ids {
            return match self.by_wire_id_in_write(tx, id)? {
                Some(entry) => record(tx, id, entry),
                None => Ok(0),
            };
        }
        let matches = find_wire_matches(
            wire_ids,
            |cursor| tx.scan_after(Table::Outbox, RECORD_V1, cursor, 256),
            |entry| entry.local_id,
        )?;
        let mut count = 0;
        for (id, local) in matches {
            if let Some(local) = local {
                let entry = self
                    .get_mut(tx, local)?
                    .filter(|entry| entry.local_id == local && entry.wire_id.as_ref() == Some(id))
                    .ok_or_else(|| Error::invalid("outbox", "inconsistent receipt reservation"))?;
                count += record(tx, id, entry)?;
            }
        }
        Ok(count)
    }

    /// Look up an immutable intent by its namespace-scoped request ID before
    /// performing preparation with external side effects. This is read-only;
    /// callers must still use `enqueue` for the final atomic conflict check.
    pub fn get_by_request_id(
        &self,
        tx: &ReadTx<'_>,
        id: &ClientRequestId,
    ) -> Result<Option<OutboxEntry>> {
        let Some(record) = tx.get_json::<IdempotencyRecord>(
            Table::Idempotency,
            &idempotency_key(&self.namespace, id),
            RECORD_V1,
        )?
        else {
            return Ok(None);
        };
        let entry = self.get(tx, record.local_id)?.ok_or_else(|| {
            Error::Storage(crate::store::StoreError::Serialization(
                "idempotency record without outbox entry".into(),
            ))
        })?;
        if entry.client_request_id != *id || entry.semantic_hash != record.semantic_hash {
            return Err(Error::Storage(crate::store::StoreError::Serialization(
                "inconsistent idempotency record".into(),
            )));
        }
        Ok(Some(entry))
    }

    /// Load an entry inside a write transaction.
    pub fn get_mut(
        &self,
        tx: &WriteTx<'_>,
        local_id: LocalMessageId,
    ) -> Result<Option<OutboxEntry>> {
        tx.get_json(Table::Outbox, &local_id.0, RECORD_V1)
    }

    /// Status view of a ticket.
    pub fn status(&self, tx: &ReadTx<'_>, local_id: LocalMessageId) -> Result<Option<SendStatus>> {
        Ok(self.get(tx, local_id)?.map(|e| e.status()))
    }

    /// All entries that still need work, in accept order (bounded).
    pub fn pending(&self, tx: &ReadTx<'_>, limit: usize) -> Result<Vec<OutboxEntry>> {
        self.pending_where(tx, limit, |_| Ok(true))
    }

    /// Count entries whose progress still needs work across every namespace.
    /// This is the same progress selection as `pending`.
    /// Transport reservations, account policy and retry waits remain separate.
    pub fn pending_count(&self, tx: &ReadTx<'_>) -> Result<usize> {
        let mut count = 0;
        let mut cursor = None;
        loop {
            let page = tx.scan_after(Table::Outbox, RECORD_V1, cursor.as_deref(), 256)?;
            let done = page.len() < 256;
            cursor = page.last().map(|(key, _)| key.clone());
            for (_, bytes) in page {
                let entry: OutboxEntry = serde_json::from_slice(&bytes).map_err(|e| {
                    Error::Storage(crate::store::StoreError::Serialization(e.to_string()))
                })?;
                if Self::needs_work(&entry) {
                    count += 1;
                }
            }
            if done {
                return Ok(count);
            }
        }
    }

    fn needs_work(entry: &OutboxEntry) -> bool {
        matches!(
            entry.progress,
            AttemptProgress::Queued | AttemptProgress::Prepared | AttemptProgress::RetryScheduled
        )
    }

    /// Filter before truncating, so durable reservations cannot hide eligible
    /// work. Scan one consistent snapshot in pages, retaining only `limit`
    /// candidates plus one page rather than the entire message history.
    pub(crate) fn pending_where(
        &self,
        tx: &ReadTx<'_>,
        limit: usize,
        mut eligible: impl FnMut(&OutboxEntry) -> Result<bool>,
    ) -> Result<Vec<OutboxEntry>> {
        let mut out = Vec::new();
        if limit == 0 {
            return Ok(out);
        }
        let mut cursor = None;
        loop {
            let page = tx.scan_after(Table::Outbox, RECORD_V1, cursor.as_deref(), 256)?;
            let done = page.len() < 256;
            cursor = page.last().map(|(key, _)| key.clone());
            for (_, bytes) in page {
                let entry: OutboxEntry = serde_json::from_slice(&bytes).map_err(|e| {
                    Error::Storage(crate::store::StoreError::Serialization(e.to_string()))
                })?;
                if Self::needs_work(&entry) && eligible(&entry)? {
                    out.push(entry);
                }
            }
            out.sort_by_key(|e| (e.accepted_at, e.local_id.0));
            out.truncate(limit);
            if done {
                break;
            }
        }
        Ok(out)
    }

    /// Cancel a queued intent. Returns `false` if the entry is unknown.
    /// Cancellation after transmission is rejected: that requires revocation.
    pub fn cancel(&self, tx: &mut WriteTx<'_>, local_id: LocalMessageId) -> Result<bool> {
        let Some(mut entry) = self.get_mut(tx, local_id)? else {
            return Ok(false);
        };
        match entry.progress {
            AttemptProgress::Queued
            | AttemptProgress::Prepared
            | AttemptProgress::RetryScheduled => {}
            AttemptProgress::Cancelled => return Ok(true),
            AttemptProgress::InFlight | AttemptProgress::Failed => {
                return Err(Error::invalid(
                    "local_id",
                    "cannot cancel after transmission; use revocation",
                ));
            }
        }
        self.set_progress(tx, &mut entry, AttemptProgress::Cancelled)?;
        Ok(true)
    }

    /// Record a progress change and emit the event.
    pub fn set_progress(
        &self,
        tx: &mut WriteTx<'_>,
        entry: &mut OutboxEntry,
        progress: AttemptProgress,
    ) -> Result<()> {
        entry.progress = progress;
        entry.updated_at = Timestamp::now();
        tx.put_json(Table::Outbox, &entry.local_id.0, RECORD_V1, entry)?;
        tx.append_event(SyncEvent::SendStatusChanged(SendStatusUpdate {
            local_id: entry.local_id,
            progress: Some(progress),
            fact: None,
        }))?;
        Ok(())
    }

    /// Record a delivery fact and emit the event.
    pub fn record_fact(
        &self,
        tx: &mut WriteTx<'_>,
        entry: &mut OutboxEntry,
        fact: DeliveryFact,
    ) -> Result<()> {
        entry.facts.push(fact.clone());
        entry.updated_at = Timestamp::now();
        tx.put_json(Table::Outbox, &entry.local_id.0, RECORD_V1, entry)?;
        tx.append_event(SyncEvent::SendStatusChanged(SendStatusUpdate {
            local_id: entry.local_id,
            progress: None,
            fact: Some(fact),
        }))?;
        Ok(())
    }

    /// Convenience: enqueue through the store in one transaction.
    pub async fn enqueue_async(
        &self,
        store: &Arc<ProtocolStore>,
        req: SendRequest,
    ) -> Result<(SendTicket, bool)> {
        let this = self.clone();
        store
            .run_blocking(move |s| s.write(|tx| this.enqueue(tx, &req)))
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ids::{AccountId, ChatId};
    use crate::model::jid::Jid;
    use crate::model::send::DeliveryFactKind;
    use crate::store::{MasterKey, OpenOptions, StaticKeySource};

    fn store() -> (tempfile::TempDir, Arc<ProtocolStore>) {
        let dir = tempfile::tempdir().unwrap();
        let s = ProtocolStore::open(OpenOptions {
            path: dir.path().join("p.redb"),
            account_id: AccountId::new("a").unwrap(),
            key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([2u8; 32]))),
            create: true,
        })
        .unwrap();
        (dir, Arc::new(s))
    }

    fn req(id: &str, body: &str) -> SendRequest {
        SendRequest {
            client_request_id: ClientRequestId::new(id).unwrap(),
            chat: ChatId::from_jid(&Jid::parse("15550000000@s.whatsapp.net").unwrap()).unwrap(),
            content: MessageContent::Text {
                body: body.into(),
                quoted: None,
                style: Default::default(),
            },
        }
    }

    #[test]
    fn contact_cards_cannot_be_queued_as_outgoing_intents() {
        let mut request = req("contacts", "unused");
        request.content = MessageContent::Contacts {
            cards: crate::model::message::SharedContacts::Bundle {
                display_name: None,
                vcards: vec!["test".into()],
            },
            quoted: None,
        };
        assert!(validate(&request, &Limits::default()).is_err());
    }

    #[test]
    fn timer_intent_refuses_unsigned_values_that_native_clients_treat_as_disable() {
        let (_dir, store) = store();
        let outbox = Outbox::new("fixture", Limits::default());
        let mut request = req("timer-boundary", "unused");
        request.content = MessageContent::DisappearingTimer {
            seconds: i32::MAX as u32,
        };
        let (ticket, created) = store.write(|tx| outbox.enqueue(tx, &request)).unwrap();
        assert!(created);
        let before = store
            .read(|tx| {
                Table::ALL
                    .iter()
                    .map(|t| tx.scan(*t, 1, 100))
                    .collect::<Result<Vec<_>>>()
            })
            .unwrap();
        let head = store.journal_head().unwrap();
        for seconds in [0x80000000, u32::MAX] {
            let mut invalid = request.clone();
            invalid.client_request_id = ClientRequestId::new("invalid-timer").unwrap();
            invalid.content = MessageContent::DisappearingTimer { seconds };
            assert!(
                matches!(store.write(|tx|outbox.enqueue(tx,&invalid)).unwrap_err(),Error::InvalidInput {field:"chat_settings",reason} if reason=="timer seconds exceed the native signed range")
            );
        }
        let (repeat, created) = store.write(|tx| outbox.enqueue(tx, &request)).unwrap();
        assert!(!created);
        assert_eq!(repeat.local_id, ticket.local_id);
        assert_eq!(
            store
                .read(|tx| Table::ALL
                    .iter()
                    .map(|t| tx.scan(*t, 1, 100))
                    .collect::<Result<Vec<_>>>())
                .unwrap(),
            before
        );
        assert_eq!(store.journal_head().unwrap(), head);
    }

    #[test]
    fn native_reaction_limit_queues_long_unicode_and_refuses_new_intent_without_mutation() {
        let (_dir, store) = store();
        let outbox = Outbox::new("fixture", Limits::default());
        let mut request = req("unicode-reaction", "unused");
        let target = crate::model::message::MessageRef {
            key: crate::model::message::MessageKey {
                chat: request.chat.clone(),
                sender: None,
                direction: crate::model::message::Direction::Outgoing,
                id: MessageId::new("TARGET").unwrap(),
            },
        };
        request.content = MessageContent::Reaction {
            target: target.clone(),
            emoji: Some("💡".repeat(30)),
        };
        let (ticket, created) = store.write(|tx| outbox.enqueue(tx, &request)).unwrap();
        assert!(created);
        let snapshot = || {
            store
                .read(|tx| {
                    Table::ALL
                        .iter()
                        .map(|t| tx.scan(*t, 1, 100))
                        .collect::<Result<Vec<_>>>()
                })
                .unwrap()
        };
        let before = snapshot();
        let head = store.journal_head().unwrap();
        let refused = SendRequest {
            client_request_id: ClientRequestId::new("refused-reaction").unwrap(),
            chat: request.chat.clone(),
            content: MessageContent::Reaction {
                target,
                emoji: Some("a".repeat(31)),
            },
        };
        let error = store.write(|tx| outbox.enqueue(tx, &refused)).unwrap_err();
        assert!(
            matches!(error,Error::InvalidInput {field:"reaction",reason} if reason=="reaction text must be 1..=30 Unicode code points")
        );
        assert_eq!(snapshot(), before);
        assert_eq!(store.journal_head().unwrap(), head);
        let (repeat, created) = store.write(|tx| outbox.enqueue(tx, &request)).unwrap();
        assert!(!created);
        assert_eq!(repeat.local_id, ticket.local_id);
        assert_eq!(snapshot(), before);
        assert_eq!(store.journal_head().unwrap(), head);
    }

    #[test]
    fn request_lookup_is_scoped_read_only_and_detects_missing_entries() {
        let (_d, s) = store();
        let ob = Outbox::new("test", Limits::default());
        let other = Outbox::new("other", Limits::default());
        let request = req("lookup", "original");
        assert!(
            s.read(|tx| ob.get_by_request_id(tx, &request.client_request_id))
                .unwrap()
                .is_none()
        );
        let (ticket, _) = s.write(|tx| ob.enqueue(tx, &request)).unwrap();
        let head = s.journal_head().unwrap();
        assert_eq!(
            s.read(|tx| ob.get_by_request_id(tx, &request.client_request_id))
                .unwrap()
                .unwrap()
                .intent,
            request
        );
        assert!(
            s.read(|tx| other.get_by_request_id(tx, &request.client_request_id))
                .unwrap()
                .is_none()
        );
        assert_eq!(s.journal_head().unwrap(), head);
        s.write(|tx| tx.delete(Table::Outbox, &ticket.local_id.0))
            .unwrap();
        assert!(
            s.read(|tx| ob.get_by_request_id(tx, &request.client_request_id))
                .is_err()
        );
    }

    #[test]
    fn enqueue_is_idempotent_and_detects_conflicts() {
        let (_d, s) = store();
        let ob = Outbox::new("test", Limits::default());
        let (t1, new1) = s.write(|tx| ob.enqueue(tx, &req("r1", "hi"))).unwrap();
        assert!(new1);
        assert_eq!(
            t1.wire_id, None,
            "wire id format is Unknown for this profile"
        );
        let (t2, new2) = s.write(|tx| ob.enqueue(tx, &req("r1", "hi"))).unwrap();
        assert!(!new2);
        assert_eq!(t1, t2);
        let err = s
            .write(|tx| ob.enqueue(tx, &req("r1", "different")))
            .unwrap_err();
        assert!(matches!(err, Error::IdempotencyConflict(_)));
        assert_eq!(s.read(|tx| tx.count(Table::Outbox)).unwrap(), 1);
        // One event for the single accepted intent.
        assert_eq!(s.journal_head().unwrap().0, 1);
        let st = s.read(|tx| ob.status(tx, t1.local_id)).unwrap().unwrap();
        assert_eq!(st.progress, AttemptProgress::Queued);
        assert!(!st.server_accepted());
    }

    #[test]
    fn validation_and_limits() {
        let (_d, s) = store();
        let ob = Outbox::new(
            "test",
            Limits {
                max_outbox_entries: 2,
                max_text_len: 5,
                ..Limits::default()
            },
        );
        assert!(matches!(
            s.write(|tx| ob.enqueue(tx, &req("e", ""))),
            Err(Error::InvalidInput { .. })
        ));
        assert!(matches!(
            s.write(|tx| ob.enqueue(tx, &req("l", "toolong"))),
            Err(Error::ResourceExhausted {
                resource: "text length",
                ..
            })
        ));
        s.write(|tx| ob.enqueue(tx, &req("a", "1"))).unwrap();
        s.write(|tx| ob.enqueue(tx, &req("b", "2"))).unwrap();
        assert!(matches!(
            s.write(|tx| ob.enqueue(tx, &req("c", "3"))),
            Err(Error::ResourceExhausted {
                resource: "outbox entries",
                ..
            })
        ));
        // A failed enqueue leaves no partial idempotency record.
        assert_eq!(s.read(|tx| tx.count(Table::Idempotency)).unwrap(), 2);
    }

    #[test]
    fn cancel_rules_and_pending_listing() {
        let (_d, s) = store();
        let ob = Outbox::new("test", Limits::default());
        let (t1, _) = s.write(|tx| ob.enqueue(tx, &req("r1", "a"))).unwrap();
        let (t2, _) = s.write(|tx| ob.enqueue(tx, &req("r2", "b"))).unwrap();
        let pending = s.read(|tx| ob.pending(tx, 10)).unwrap();
        assert_eq!(pending.len(), 2);
        assert!(s.write(|tx| ob.cancel(tx, t1.local_id)).unwrap());
        assert_eq!(s.read(|tx| ob.pending(tx, 10)).unwrap().len(), 1);
        // Simulate transmission of t2, then cancellation must be refused.
        s.write(|tx| {
            let mut e = ob.get_mut(tx, t2.local_id)?.unwrap();
            ob.set_progress(tx, &mut e, AttemptProgress::InFlight)?;
            ob.record_fact(
                tx,
                &mut e,
                DeliveryFact {
                    kind: DeliveryFactKind::DeliveryUnknown,
                    device: None,
                    observed_at: Timestamp::now(),
                    server_timestamp: None,
                    code: None,
                },
            )
        })
        .unwrap();
        assert!(s.write(|tx| ob.cancel(tx, t2.local_id)).is_err());
        let st = s.read(|tx| ob.status(tx, t2.local_id)).unwrap().unwrap();
        assert!(st.is_uncertain());
        assert!(
            !s.write(|tx| ob.cancel(tx, LocalMessageId([0; 16])))
                .unwrap()
        );
    }

    #[test]
    fn pending_count_excludes_history_across_pages_and_refuses_corruption() {
        let (_d, s) = store();
        let ob = Outbox::new("test", Limits::default());
        assert_eq!(s.read(|tx| ob.pending_count(tx)).unwrap(), 0);
        let (ticket, _) = s
            .write(|tx| ob.enqueue(tx, &req("count", "fixture")))
            .unwrap();
        let template = s.read(|tx| ob.get(tx, ticket.local_id)).unwrap().unwrap();
        s.write(|tx| {
            tx.delete(Table::Outbox, &ticket.local_id.0)?;
            for index in 0..300_u128 {
                let mut entry = template.clone();
                entry.local_id = LocalMessageId(index.to_be_bytes());
                entry.progress = match index {
                    257 => AttemptProgress::Queued,
                    258 => AttemptProgress::Prepared,
                    299 => AttemptProgress::RetryScheduled,
                    _ => match index % 3 {
                        0 => AttemptProgress::Cancelled,
                        1 => AttemptProgress::InFlight,
                        _ => AttemptProgress::Failed,
                    },
                };
                tx.put_json(Table::Outbox, &entry.local_id.0, RECORD_V1, &entry)?;
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(s.read(|tx| tx.count(Table::Outbox)).unwrap(), 300);
        assert_eq!(s.read(|tx| ob.pending_count(tx)).unwrap(), 3);
        assert_eq!(s.read(|tx| ob.pending(tx, 300)).unwrap().len(), 3);
        s.write(|tx| {
            tx.put(
                Table::Outbox,
                &301_u128.to_be_bytes(),
                RECORD_V1,
                b"invalid-row",
            )
        })
        .unwrap();
        assert!(s.read(|tx| ob.pending_count(tx)).is_err());
        assert_eq!(s.read(|tx| tx.count(Table::Outbox)).unwrap(), 301);
    }

    #[test]
    fn pending_reaches_work_beyond_completed_history_and_filters_before_limit() {
        let (_d, s) = store();
        let ob = Outbox::new("test", Limits::default());
        let (ticket, _) = s
            .write(|tx| ob.enqueue(tx, &req("template", "fixture")))
            .unwrap();
        let template = s.read(|tx| ob.get(tx, ticket.local_id)).unwrap().unwrap();
        let last = LocalMessageId(299_u128.to_be_bytes());
        s.write(|tx| {
            tx.delete(Table::Outbox, &ticket.local_id.0)?;
            for index in 0..300_u128 {
                let mut entry = template.clone();
                entry.local_id = LocalMessageId(index.to_be_bytes());
                entry.progress = if entry.local_id == last {
                    AttemptProgress::Queued
                } else {
                    AttemptProgress::Cancelled
                };
                tx.put_json(Table::Outbox, &entry.local_id.0, RECORD_V1, &entry)?;
            }
            Ok(())
        })
        .unwrap();
        let pending = s.read(|tx| ob.pending(tx, 1)).unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].local_id, last);
        assert!(s.read(|tx| ob.pending(tx, 0)).unwrap().is_empty());
        s.write(|tx| {
            for index in 0..299_u128 {
                let id = LocalMessageId(index.to_be_bytes());
                let mut entry = ob.get_mut(tx, id)?.unwrap();
                ob.set_progress(tx, &mut entry, AttemptProgress::Queued)?;
            }
            Ok(())
        })
        .unwrap();
        let eligible = s
            .read(|tx| ob.pending_where(tx, 1, |entry| Ok(entry.local_id == last)))
            .unwrap();
        assert_eq!(eligible.len(), 1);
        assert_eq!(eligible[0].local_id, last);
        // Same-time entries use stable physical identity order across pages.
        let pending = s.read(|tx| ob.pending(tx, 2)).unwrap();
        assert_eq!(
            pending
                .iter()
                .map(|entry| entry.local_id.0)
                .collect::<Vec<_>>(),
            vec![0_u128.to_be_bytes(), 1_u128.to_be_bytes()]
        );
    }
}

#[cfg(test)]
mod wire_lookup_tests {
    use super::*;
    use crate::model::{
        ids::{AccountId, ChatId},
        jid::Jid,
    };
    use crate::store::{MasterKey, OpenOptions, StaticKeySource};
    #[test]
    fn wire_lookup_checks_all_pages_and_uncommitted_duplicates_without_changing_facts() {
        let dir = tempfile::tempdir().unwrap();
        let store = ProtocolStore::open(OpenOptions {
            path: dir.path().join("wire.redb"),
            account_id: AccountId::new("fixture").unwrap(),
            key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([3; 32]))),
            create: true,
        })
        .unwrap();
        let ob = Outbox::new("fixture", Limits::default());
        let request = SendRequest {
            client_request_id: ClientRequestId::new("fixture").unwrap(),
            chat: ChatId::from_jid(&Jid::parse("15555550101@s.whatsapp.net").unwrap()).unwrap(),
            content: MessageContent::Text {
                body: "private fixture body".into(),
                quoted: None,
                style: Default::default(),
            },
        };
        let ticket = store.write(|tx| ob.enqueue(tx, &request)).unwrap().0;
        let template = store
            .read(|tx| ob.get(tx, ticket.local_id))
            .unwrap()
            .unwrap();
        store
            .write(|tx| {
                tx.delete(Table::Outbox, &ticket.local_id.0)?;
                for index in 0..300_u128 {
                    let mut entry = template.clone();
                    entry.local_id = LocalMessageId(index.to_be_bytes());
                    tx.put_json(Table::Outbox, &entry.local_id.0, RECORD_V1, &entry)?;
                }
                Ok(())
            })
            .unwrap();
        let rows = store
            .read(|tx| tx.scan(Table::Outbox, RECORD_V1, 301))
            .unwrap();
        let first: OutboxEntry = serde_json::from_slice(&rows[0].1).unwrap();
        let last: OutboxEntry = serde_json::from_slice(&rows[299].1).unwrap();
        let wire = MessageId::new("PRIVATE-WIRE-FIXTURE").unwrap();
        store
            .write(|tx| {
                let mut entry = first.clone();
                entry.wire_id = Some(wire.clone());
                tx.put_json(Table::Outbox, &entry.local_id.0, RECORD_V1, &entry)?;
                assert_eq!(ob.by_wire_id_in_write(tx, &wire)?.unwrap(), entry);
                Ok(())
            })
            .unwrap();
        let other = MessageId::new("SECOND-WIRE-FIXTURE").unwrap();
        let missing = MessageId::new("MISSING-WIRE-FIXTURE").unwrap();
        store
            .write(|tx| {
                let mut entry = last.clone();
                entry.wire_id = Some(other.clone());
                tx.put_json(Table::Outbox, &entry.local_id.0, RECORD_V1, &entry)?;
                let mut pages = 0;
                let ids = [other.clone(), missing.clone(), wire.clone()];
                let found = find_wire_matches(
                    &ids,
                    |cursor| {
                        pages += 1;
                        tx.scan_after(Table::Outbox, RECORD_V1, cursor, 256)
                    },
                    |entry| entry.local_id,
                )?;
                assert_eq!(pages, 2);
                assert_eq!(found[&other], Some(last.local_id));
                assert_eq!(found[&missing], None);
                assert_eq!(found[&wire], Some(first.local_id));
                Ok(())
            })
            .unwrap();
        // A misfiled row could redirect a receipt to a different local intent.
        let error = store
            .write(|tx| {
                let mut misfiled = last.clone();
                misfiled.wire_id = Some(wire.clone());
                tx.put_json(Table::Outbox, &first.local_id.0, RECORD_V1, &misfiled)?;
                ob.by_wire_id_in_write(tx, &wire)
            })
            .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("wire reservation has inconsistent local id")
        );
        let before = store
            .read(|tx| tx.scan(Table::Outbox, RECORD_V1, 301))
            .unwrap();
        assert_eq!(
            store
                .read(|tx| ob.by_wire_id(tx, &wire))
                .unwrap()
                .unwrap()
                .local_id,
            first.local_id
        );
        let error = store
            .write(|tx| {
                let mut entry = last.clone();
                entry.wire_id = Some(wire.clone());
                tx.put_json(Table::Outbox, &entry.local_id.0, RECORD_V1, &entry)?;
                ob.by_wire_id_in_write(tx, &wire)
            })
            .unwrap_err();
        assert!(error.to_string().contains("duplicate outbox wire id"));
        assert!(!error.to_string().contains(wire.as_str()));
        assert_eq!(
            store
                .read(|tx| tx.scan(Table::Outbox, RECORD_V1, 301))
                .unwrap(),
            before
        );
        assert!(
            store
                .read(|tx| ob.by_wire_id(tx, &MessageId::new("ABSENT")?))
                .unwrap()
                .is_none()
        );
        store
            .write(|tx| {
                tx.put_json(
                    Table::Outbox,
                    &last.local_id.0,
                    RECORD_V1,
                    &serde_json::json!({"private":"never echo this"}),
                )
            })
            .unwrap();
        let error = store.read(|tx| ob.by_wire_id(tx, &wire)).unwrap_err();
        assert!(error.to_string().contains("invalid saved outbox entry"));
        assert!(!error.to_string().contains("never echo this"));
    }
}
