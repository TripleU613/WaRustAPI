//! Explicit opt-in normal outbox adapter for comparison primary text/uploaded media.
//! One key query at a time; no application retries or replay of uncertain sends.
use crate::{
    Error, Result,
    binary::{Encoder, Node, TokenDictionary},
    model::{
        ids::{LocalMessageId, MessageId},
        jid::Server,
        message::MessageContent,
        send::{AttemptProgress, DeliveryFact, DeliveryFactKind},
        time::Timestamp,
    },
    outbox::{AttemptRecord, Outbox, OutboxEntry},
    profile::Limits,
    session::AccountRecord,
    store::{ProtocolStore, Table},
    transport::ConnectionEpoch,
};
use zeroize::Zeroizing;
pub(super) mod vote;

pub(crate) fn outbox() -> Outbox {
    Outbox::new("comparison-driver", Limits::default())
}
fn query_key(id: LocalMessageId) -> String {
    format!("outbox-key-query:{id}")
}
const QUERY_RESERVATION_PREFIX: &str = "outbox-key-query-reservation:";
fn query_reservation_key(id: LocalMessageId) -> String {
    format!("{QUERY_RESERVATION_PREFIX}{id}")
}
#[derive(serde::Serialize, serde::Deserialize)]
struct QueryReservation {
    local_id: LocalMessageId,
    query_id: String,
    account_authority: [u8; 32],
    request_sha256: [u8; 32],
}
fn query_reserved_in(tx: &crate::store::ReadTx<'_>, id: LocalMessageId) -> Result<bool> {
    Ok(tx
        .get_json::<serde_json::Value>(Table::Checkpoints, query_key(id).as_bytes(), 1)?
        .is_some()
        || tx
            .get(Table::Checkpoints, query_reservation_key(id).as_bytes(), 1)?
            .is_some())
}

#[derive(serde::Serialize, serde::Deserialize)]
struct AckOwner {
    wire_id: MessageId,
    account_authority: [u8; 32],
}
fn ack_owner_key(id: LocalMessageId) -> String {
    format!("outbox-message-ack-owner:{id}")
}
/// Freeze callback ownership in the same transaction as ciphertext and InFlight.
/// This is local provenance.
pub(super) fn reserve_ack_owner_in(
    tx: &mut crate::store::WriteTx<'_>,
    id: LocalMessageId,
    wire_id: &MessageId,
) -> Result<()> {
    let key = ack_owner_key(id);
    if tx.get(Table::Checkpoints, key.as_bytes(), 1)?.is_some() {
        return Err(Error::invalid(
            "outbox",
            "message ACK owner already reserved",
        ));
    }
    let account = AccountRecord::load_in_write(tx)?;
    let owner = AckOwner {
        wire_id: wire_id.clone(),
        account_authority: super::account_authority::fingerprint(
            tx.generation(),
            account.as_ref(),
        )?,
    };
    tx.put_json(Table::Checkpoints, key.as_bytes(), 1, &owner)
}
fn check_ack_owner_in(
    tx: &crate::store::WriteTx<'_>,
    id: LocalMessageId,
    wire_id: &MessageId,
) -> Result<()> {
    let Some(owner): Option<AckOwner> =
        tx.get_json(Table::Checkpoints, ack_owner_key(id).as_bytes(), 1)?
    else {
        // Historical/manual reservations have unknown preparation provenance.
        // Preserve existing behavior; never backfill from the replying account.
        return Ok(());
    };
    let account = AccountRecord::load_in_write(tx)?;
    if owner.wire_id != *wire_id
        || super::account_authority::fingerprint(tx.generation(), account.as_ref())?
            != owner.account_authority
    {
        return Err(Error::invalid(
            "outbox",
            "message ACK reservation account changed",
        ));
    }
    Ok(())
}

/// Apply native message mutation metadata after payload encryption, shared by
/// direct and group sends. Use the original reference's direction, as the
/// keep protobuf's fromMe does, rather than the add-on's own sender. This
/// does not add ownership verification to caller-supplied direct references.
pub(super) fn with_edit_attribute(stanza: Node, content: &MessageContent) -> Node {
    match content {
        MessageContent::Revoke { .. } => {
            stanza.attr("edit", super::chat_settings::EDIT_SENDER_REVOKE)
        }
        MessageContent::Edit { .. } => stanza.attr("edit", super::chat_settings::EDIT_MESSAGE),
        // APK 37.71 11x.A01 0320..0334 writes 7 iff the original key is
        // fromMe and keep=false. 43.72 SendE2EMessageJob.A06 13f6..1410
        // emits a nonzero editVersion as the decimal message `edit` attribute.
        MessageContent::KeepInChat {
            target,
            keep: false,
        } if target.key.direction == crate::model::message::Direction::Outgoing => {
            stanza.attr("edit", super::chat_settings::EDIT_SENDER_REVOKE)
        }
        _ => stanza,
    }
}

/// Redacted queued intent suspended by a fetched directory reply: a peer
/// identity mismatch, or PQ material this client cannot use
/// (`hybrid_admission_unsupported`, `invalid_hybrid_bundle`), or malformed
/// directory input (`invalid_directory_reply`). Only the
/// `identity_changed` reason is resumable.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct IdentitySuspension {
    /// Existing local intent selector; never create another ID to retry.
    pub local_id: LocalMessageId,
    /// SHA-256 of the session address, not a phone number or safety number.
    pub peer_ticket: String,
    /// Static local reason; old records default to identity_changed.
    #[serde(default = "identity_change_reason")]
    pub reason: String,
}

fn identity_change_reason() -> String {
    "identity_changed".into()
}

/// Inspect identity-suspended queued sends offline, without replaying queries.
pub fn identity_suspended(store: &ProtocolStore) -> Result<Vec<IdentitySuspension>> {
    store.read(|tx| {
        let mut result = Vec::new();
        let mut cursor = None;
        loop {
            let rows = tx.scan_after(Table::Checkpoints, 1, cursor.as_deref(), 256)?;
            if rows.is_empty() {
                break;
            }
            cursor = rows.last().map(|(key, _)| key.clone());
            for (key, value) in rows {
                if key.starts_with(QUERY_RESERVATION_PREFIX.as_bytes()) {
                    let original: QueryReservation =
                        serde_json::from_slice(&value).map_err(|_| {
                            Error::invalid("outbox", "invalid original direct query reservation")
                        })?;
                    if query_reservation_key(original.local_id).as_bytes() != key.as_slice() {
                        return Err(Error::invalid(
                            "outbox",
                            "original direct query reservation selector mismatch",
                        ));
                    }
                    if outbox()
                        .get(tx, original.local_id)?
                        .is_some_and(|entry| entry.progress == AttemptProgress::Queued)
                        && tx
                            .get(
                                Table::Checkpoints,
                                query_key(original.local_id).as_bytes(),
                                1,
                            )?
                            .is_none()
                    {
                        return Err(Error::invalid(
                            "outbox",
                            "direct query checkpoint missing; original reservation held; no replay",
                        ));
                    }
                    continue;
                }
                if !key.starts_with(b"outbox-key-query:") {
                    continue;
                }
                let row: serde_json::Value = serde_json::from_slice(&value)
                    .map_err(|_| Error::invalid("outbox", "invalid saved query outcome"))?;
                if row["status"] != "identity_changed" {
                    continue;
                }
                let suspension: IdentitySuspension = serde_json::from_value(row)
                    .map_err(|_| Error::invalid("outbox", "invalid saved identity suspension"))?;
                if outbox()
                    .get(tx, suspension.local_id)?
                    .is_some_and(|entry| entry.progress == AttemptProgress::Queued)
                {
                    result.push(suspension);
                }
            }
        }
        Ok(result)
    })
}

/// Inspect one identity-suspended queued intent without exposing its saved reply.
pub fn identity_suspension(
    store: &ProtocolStore,
    id: LocalMessageId,
) -> Result<Option<IdentitySuspension>> {
    store.read(|tx| {
        let Some(entry) = outbox().get(tx, id)? else {
            return Ok(None);
        };
        if entry.progress != AttemptProgress::Queued {
            return Ok(None);
        }
        let row: Option<serde_json::Value> =
            tx.get_json(Table::Checkpoints, query_key(id).as_bytes(), 1)?;
        if row.is_none()
            && tx
                .get(Table::Checkpoints, query_reservation_key(id).as_bytes(), 1)?
                .is_some()
        {
            return Err(Error::invalid(
                "outbox",
                "direct query checkpoint missing; original reservation held; no replay",
            ));
        }
        let Some(row) = row.filter(|row| row["status"] == "identity_changed") else {
            return Ok(None);
        };
        Ok(Some(serde_json::from_value(row).map_err(|_| {
            Error::invalid("outbox", "invalid saved identity suspension")
        })?))
    })
}

/// Connection-local authority for one newly committed ordinary message.
#[derive(Clone)]
pub(crate) struct MessageWriteGuard {
    vote_binding: Option<[u8; 32]>,
    account_authority: [u8; 32],
    local_id: LocalMessageId,
    payload_sha256: [u8; 32],
    entry: Zeroizing<Vec<u8>>,
    ack_owner: Zeroizing<Vec<u8>>,
    preparation_key: String,
    preparation: Zeroizing<Vec<u8>>,
}
impl MessageWriteGuard {
    pub(crate) fn capture(
        store: &ProtocolStore,
        account: &AccountRecord,
        node: &Node,
    ) -> Result<Self> {
        Self::capture_for(store, account, node, false)
    }
    pub(crate) fn capture_group(
        store: &ProtocolStore,
        account: &AccountRecord,
        node: &Node,
    ) -> Result<Self> {
        Self::capture_for(store, account, node, true)
    }
    fn capture_for(
        store: &ProtocolStore,
        account: &AccountRecord,
        node: &Node,
        group: bool,
    ) -> Result<Self> {
        if node.description != "message" {
            return Err(Error::invalid("outbox", "message write is not a message"));
        }
        let wire_id = MessageId::new(
            node.get_attr("id")
                .and_then(|v| v.as_text())
                .ok_or_else(|| Error::invalid("outbox", "message id missing"))?,
        )?;
        let payload_sha256 = write_payload_sha256(node)?;
        let account_authority =
            super::account_authority::fingerprint(account.generation, Some(account))?;
        store.read(|tx| {
            let saved = AccountRecord::load(tx)?;
            if super::account_authority::fingerprint(tx.generation(), saved.as_ref())?
                != account_authority
            {
                return Err(Error::invalid(
                    "outbox",
                    "message account changed before message handoff",
                ));
            }
            let entry = outbox()
                .by_wire_id(tx, &wire_id)?
                .ok_or_else(|| Error::invalid("outbox", "committed message attempt missing"))?;
            if entry.intent.chat.jid().is_group() != group {
                return Err(Error::invalid(
                    "outbox",
                    "message handoff has wrong chat class",
                ));
            }
            let last = entry
                .attempts
                .last()
                .filter(|attempt| !attempt.re_encryption)
                .ok_or_else(|| Error::invalid("outbox", "ordinary message attempt missing"))?;
            use sha2::{Digest, Sha256};
            if entry.progress != AttemptProgress::InFlight
                || last
                    .payload
                    .as_ref()
                    .is_none_or(|wire| <[u8; 32]>::from(Sha256::digest(wire)) != payload_sha256)
            {
                return Err(Error::invalid(
                    "outbox",
                    "message payload differs from in-flight attempt",
                ));
            }
            let local_id = entry.local_id;
            let owner: AckOwner = tx
                .get_json(Table::Checkpoints, ack_owner_key(local_id).as_bytes(), 1)?
                .ok_or_else(|| Error::invalid("outbox", "message ACK owner missing"))?;
            if owner.wire_id != wire_id || owner.account_authority != account_authority {
                return Err(Error::invalid("outbox", "message ACK owner changed"));
            }
            let mut vote_binding = None;
            let preparation_key = if group {
                super::outgoing_group::check_reserved_message_in(tx, local_id, &account_authority)?;
                super::outgoing_group::key(local_id)
            } else {
                let query: serde_json::Value = tx
                    .get_json(Table::Checkpoints, query_key(local_id).as_bytes(), 1)?
                    .ok_or_else(|| Error::invalid("outbox", "answered direct query missing"))?;
                if query["status"] != "answered" {
                    return Err(Error::invalid("outbox", "direct query is not answered"));
                }
                vote_binding = serde_json::from_value(query["vote_binding"].clone())
                    .map_err(|_| Error::invalid("poll", "invalid vote binding"))?;
                vote::check(tx, &entry.intent.content, vote_binding)?;
                query_key(local_id)
            };
            let snapshot = |table, key: &[u8]| -> Result<_> {
                Ok(Zeroizing::new(tx.get(table, key, 1)?.ok_or_else(|| {
                    Error::invalid("outbox", "message write reservation missing")
                })?))
            };
            Ok(Self {
                account_authority,
                local_id,
                payload_sha256,
                vote_binding,
                entry: snapshot(Table::Outbox, &local_id.0)?,
                ack_owner: snapshot(Table::Checkpoints, ack_owner_key(local_id).as_bytes())?,
                preparation: snapshot(Table::Checkpoints, preparation_key.as_bytes())?,
                preparation_key,
            })
        })
    }
    pub(crate) fn check_write_authority(&self, store: &ProtocolStore, node: &Node) -> Result<()> {
        if write_payload_sha256(node)? != self.payload_sha256 {
            return Err(Error::invalid(
                "outbox",
                "queued message payload differs from committed attempt",
            ));
        }
        store.read(|tx| {
            let saved = AccountRecord::load(tx)?;
            if super::account_authority::fingerprint(tx.generation(), saved.as_ref())?
                != self.account_authority
            {
                return Err(Error::invalid(
                    "outbox",
                    "message account changed before message write",
                ));
            }
            for (table, key, expected) in [
                (Table::Outbox, self.local_id.0.to_vec(), &self.entry),
                (
                    Table::Checkpoints,
                    ack_owner_key(self.local_id).into_bytes(),
                    &self.ack_owner,
                ),
                (
                    Table::Checkpoints,
                    self.preparation_key.clone().into_bytes(),
                    &self.preparation,
                ),
            ] {
                let current = Zeroizing::new(tx.get(table, &key, 1)?.unwrap_or_default());
                if *current != **expected {
                    return Err(Error::invalid(
                        "outbox",
                        "committed message reservation changed before write",
                    ));
                }
            }
            if self.vote_binding.is_some() {
                let entry = outbox()
                    .get(tx, self.local_id)?
                    .ok_or_else(|| Error::invalid("poll", "missing vote intent"))?;
                vote::check(tx, &entry.intent.content, self.vote_binding)?;
            }
            Ok(())
        })
    }
}

/// A pending query is connection-local; its reservation survives cancellation.
#[derive(Clone)]
pub struct Pending {
    // Absent for offline policy-resume callbacks, which cannot authorize a write.
    request_sha256: Option<[u8; 32]>,
    account_authority: [u8; 32],
    local_id: LocalMessageId,
    query_id: String,
    /// Bounded response deadline; expiry never causes a retry.
    pub deadline: tokio::time::Instant,
}
impl std::fmt::Debug for Pending {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pending")
            .field("deadline", &self.deadline)
            .finish_non_exhaustive()
    }
}

/// Whether an already answered identity query can be used under this explicit
/// policy. Unknown/refused queries and invalid signatures are never replayed.
pub fn identity_query_resumable(
    row: &serde_json::Value,
    policy: crate::registration::request::IdentityChangePolicy,
) -> bool {
    policy == crate::registration::request::IdentityChangePolicy::ApkAuthenticated
        && row["status"] == "identity_changed"
        && matches!(row["reason"].as_str(), None | Some("identity_changed"))
        && row["reply"].is_array()
        && row["pinned_fingerprint"]
            .as_str()
            .is_some_and(|v| v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Resolve one explicitly selected suspended intent using its original saved
/// directory reply. No network query, new intent ID or replay of uncertain
/// sends occurs. The returned stanza is already durably reserved before write.
pub async fn resume_identity_selected(
    store: &ProtocolStore,
    account: &AccountRecord,
    id: LocalMessageId,
    epoch: ConnectionEpoch,
    policy: crate::registration::request::IdentityChangePolicy,
) -> Result<Option<Node>> {
    if policy == crate::registration::request::IdentityChangePolicy::Pinned {
        return Ok(None);
    }
    let row: Option<serde_json::Value> =
        store.read(|tx| tx.get_json(Table::Checkpoints, query_key(id).as_bytes(), 1))?;
    let Some(row) = row.filter(|row| identity_query_resumable(row, policy)) else {
        return Ok(None);
    };
    let entry = store
        .read(|tx| outbox().get(tx, id))?
        .ok_or_else(|| Error::invalid("outbox", "missing suspended intent"))?;
    if entry.progress != AttemptProgress::Queued {
        return Ok(None);
    }
    if super::inbox::remote_identity_policy(store, account, entry.intent.chat.jid(), policy)?
        == crate::registration::request::IdentityChangePolicy::Pinned
    {
        return Ok(None);
    }
    let query_id = row["query_id"]
        .as_str()
        .ok_or_else(|| Error::invalid("outbox", "suspended query has no selector"))?
        .to_owned();
    let reply: Vec<u8> = serde_json::from_value(row["reply"].clone())
        .map_err(|_| Error::invalid("outbox", "invalid saved directory reply"))?;
    let limits = Limits::default();
    let raw = crate::binary::unpack_frame_payload(&reply, &limits)?;
    let reply =
        crate::binary::Decoder::new(&raw, TokenDictionary::comparison_2_26_37_71(), &limits)
            .decode_node()?;
    let pending = Pending {
        request_sha256: None,
        account_authority: match row.get("account_authority").filter(|v| !v.is_null()) {
            Some(value) => serde_json::from_value(value.clone())
                .map_err(|_| Error::invalid("outbox", "invalid suspended account authority"))?,
            None => store.read(|tx| {
                let saved = AccountRecord::load(tx)?;
                super::account_authority::fingerprint(tx.generation(), saved.as_ref())
            })?,
        },
        local_id: id,
        query_id,
        deadline: tokio::time::Instant::now(),
    };
    pending
        .prepare_with_policy(store, account, &reply, epoch, policy)
        .await
}

/// Reserve one eligible plain direct text intent before sending its key query.
pub fn begin(store: &ProtocolStore) -> Result<Option<(Pending, Node)>> {
    begin_selected(store, None)
}
fn unreserved_queued(tx: &crate::store::ReadTx<'_>, entry: &OutboxEntry) -> Result<bool> {
    Ok(entry.progress == AttemptProgress::Queued
        && !query_reserved_in(tx, entry.local_id)?
        && !super::outgoing_group::reserved_in(tx, entry.local_id)?)
}
/// Queued intents an outbox-enabled comparison session would attempt next, in
/// accept order across every idempotency namespace: `Queued` progress and no
/// durable key-query reservation. Read-only; `begin_selected` applies the same
/// filter before claiming, then fails unsupported content locally.
pub fn eligible(store: &ProtocolStore, limit: usize) -> Result<Vec<OutboxEntry>> {
    store.read(|tx| outbox().pending_where(tx, limit, |entry| unreserved_queued(tx, entry)))
}
/// Restrict transmission to one explicitly selected durable intent when set.
pub fn begin_selected(
    store: &ProtocolStore,
    ticket: Option<LocalMessageId>,
) -> Result<Option<(Pending, Node)>> {
    let entries = if let Some(id) = ticket {
        store.read(|tx| outbox().get(tx, id))?.into_iter().collect()
    } else {
        eligible(store, 256)?
    };
    for entry in entries {
        if entry.progress != AttemptProgress::Queued {
            continue;
        }
        let peer = entry.intent.chat.jid();
        // Groups require membership, selected device batches and sender keys;
        // the shared connection actor dispatches them to outgoing_group.
        if peer.server == Server::Group {
            continue;
        }
        let supported = matches!(peer.server, Server::User | Server::Lid)
            && peer.device == 0
            && !peer.user.is_empty()
            && quote_buildable(store, peer, &entry)?
            && match &entry.intent.content {
                MessageContent::Text { body, quoted, .. } => {
                    !body.is_empty()
                        && body.len() <= 4096
                        && quoted
                            .as_ref()
                            .is_none_or(|q| q.key.chat.jid().to_non_ad() == peer.to_non_ad())
                }
                MessageContent::Media {
                    reference,
                    caption: None,
                    file_name: None,
                    quoted,
                } => preflight_media(store, &entry.client_request_id, peer, reference)?
                    .is_some_and(|(payload, _)| {
                        quoted.as_ref().is_none_or(|q| {
                            q.key.chat.jid().to_non_ad() == peer.to_non_ad()
                                && super::quotes::media_quote_supported(&payload)
                        })
                    }),
                MessageContent::Reaction { target, emoji } => {
                    super::reactions::validate(peer, target, emoji.as_deref()).is_ok()
                }
                MessageContent::Poll {
                    name,
                    options,
                    selectable_count,
                } => super::polls::validate_poll(name, options, *selectable_count).is_ok(),
                MessageContent::PollVote { target, .. } => {
                    target.key.chat.jid().to_non_ad() == peer.to_non_ad()
                }
                MessageContent::DisappearingTimer { seconds } => {
                    super::chat_settings::validate_timer(*seconds).is_ok()
                }
                MessageContent::ChatPrivacy { .. } => true,
                MessageContent::KeepInChat { target, .. } => {
                    super::chat_settings::validate_keep(peer, target).is_ok()
                }
                MessageContent::Revoke { target } => own_recent_target(store, peer, target)?,
                MessageContent::Edit {
                    target,
                    replacement,
                } => {
                    matches!(&**replacement, MessageContent::Text { body, quoted: None, .. }
                        if !body.is_empty() && body.len() <= 4096)
                        && own_recent_target(store, peer, target)?
                }
                _ => false,
            };
        let reserved = store.read(|tx| query_reserved_in(tx, entry.local_id))?;
        if reserved {
            continue;
        }
        super::send_path::claim(
            store,
            &entry.client_request_id,
            super::send_path::SendPath::Outbox,
        )?;
        let query_id = super::messaging::new_message_id()?;
        let won = store.write(|tx| {
            let Some(mut current) = outbox().get_mut(tx, entry.local_id)? else {
                return Ok(None);
            };
            if current.progress != AttemptProgress::Queued
                || tx
                    .get_json::<serde_json::Value>(
                        Table::Checkpoints,
                        query_key(entry.local_id).as_bytes(),
                        1,
                    )?
                    .is_some()
                || tx.get(Table::Checkpoints,query_reservation_key(entry.local_id).as_bytes(),1)?.is_some()
            {
                return Ok(None);
            }
            if !supported {
                outbox().set_progress(tx, &mut current, AttemptProgress::Failed)?;
                outbox().record_fact(
                    tx,
                    &mut current,
                    DeliveryFact {
                        kind: DeliveryFactKind::Failed,
                        device: None,
                        observed_at: Timestamp::now(),
                        server_timestamp: None,
                        code: None,
                    },
                )?;
                return Ok(None);
            }
            // 43.72 X.0v0.A00: request PQ material when Can.A04(jid) holds.
            let pq = super::abprops::pq_support_for_in_write(tx, peer)?;
            let node = super::messaging::key_request_with_pq(peer, &query_id, pq);
            let request_sha256 = write_payload_sha256(&node)?;
            let saved = AccountRecord::load_in_write(tx)?;
            let authority = super::account_authority::fingerprint(tx.generation(), saved.as_ref())?;
            tx.put_json(Table::Checkpoints,query_reservation_key(entry.local_id).as_bytes(),1,&QueryReservation {
                local_id:entry.local_id,query_id:query_id.clone(),account_authority:authority,request_sha256,
            })?;
            tx.put_json(
                Table::Checkpoints,
                query_key(entry.local_id).as_bytes(),
                1,
                &serde_json::json!({"status":"outcome_unknown","query_id":query_id,"account_authority":authority}),
            )?;
            Ok(Some((authority, node, request_sha256)))
        })?;
        if let Some((account_authority, node, request_sha256)) = won {
            return Ok(Some((
                Pending {
                    request_sha256: Some(request_sha256),
                    account_authority,
                    local_id: entry.local_id,
                    query_id: query_id.clone(),
                    deadline: tokio::time::Instant::now() + std::time::Duration::from_secs(30),
                },
                node,
            )));
        }
    }
    Ok(None)
}

/// Our identities for poll-vote crypto: the saved login identity, else the
/// account's own JID.
fn login_identity(
    tx: &crate::store::WriteTx<'_>,
    account: &AccountRecord,
) -> Result<(
    Option<crate::model::jid::Jid>,
    Option<crate::model::jid::Jid>,
)> {
    let saved: Option<serde_json::Value> = tx.get_json(Table::Checkpoints, b"login-identity", 1)?;
    let parse = |field: &str| {
        saved
            .as_ref()
            .and_then(|s| s[field].as_str())
            .and_then(|v| crate::model::jid::Jid::parse(v).ok())
            .map(|j| j.to_non_ad())
    };
    let pn = parse("pn").or_else(|| account.own_jid.as_ref().map(|j| j.to_non_ad()));
    Ok((pn, parse("lid")))
}

/// Encrypt this account's vote on `target`. The poll secret comes from the
/// received poll's plaintext (their poll) or from `poll-secret:<id>` (ours).
/// Identities follow the chat's addressing: the contact's LID when known,
/// our LID from the login reply when known, else phone-number JIDs.
#[cfg(test)]
pub(super) fn vote_payload_for(
    store: &ProtocolStore,
    account: &AccountRecord,
    peer: &crate::model::jid::Jid,
    target: &crate::model::message::MessageRef,
    selected: &[String],
) -> Result<Vec<u8>> {
    prepare_vote(store, account, peer, target, selected).map(|v| v.0)
}
type PreparedVote = (Vec<u8>, Option<[u8; 32]>);
pub(super) fn prepare_vote(
    store: &ProtocolStore,
    account: &AccountRecord,
    peer: &crate::model::jid::Jid,
    target: &crate::model::message::MessageRef,
    selected: &[String],
) -> Result<PreparedVote> {
    use crate::model::message::Direction;
    if target.key.chat.jid().to_non_ad() != peer.to_non_ad() {
        return Err(Error::invalid("poll", "vote targets another chat"));
    }
    let poll_id = target.key.id.as_str().to_owned();
    // Validate actual saved provenance before identity lookup or vote entropy.
    // Caller-provided target.chat alone cannot authorize another poll's secret.
    let mut binding = None;
    let own_record = if target.key.direction == Direction::Outgoing {
        let (record, digest) = store.read(|tx| vote::own(tx, target, selected))?;
        binding = Some(digest);
        Some(record)
    } else {
        None
    };
    let (own_pn, own_lid) = store.write(|tx| login_identity(tx, account))?;
    let peer_lid = super::inbox::lid_for(store, peer)?;
    let mut revision = None;
    let (secret, options, selectable, creator, deadline, question) =
        if target.key.direction == Direction::Incoming {
            if !matches!(target.key.chat, crate::model::ids::ChatId::Direct(_))
                || target
                    .key
                    .sender
                    .as_ref()
                    .is_some_and(|s| s.contact.jid() != &peer.to_non_ad())
            {
                return Err(Error::invalid(
                    "poll",
                    "incoming poll sender does not match chat",
                ));
            }
            let (poll, digest) = store.read(|tx| vote::load(tx, target, selected))?;
            binding = Some(digest);
            revision = poll.edit;
            (
                poll.secret,
                poll.options,
                poll.selectable_count,
                peer_lid.clone().unwrap_or_else(|| peer.to_non_ad()),
                poll.end,
                Some(poll.name),
            )
        } else {
            let own = own_record.ok_or_else(|| Error::invalid("poll", "unknown own poll"))?;
            let secret: Vec<u8> = serde_json::from_value(own["secret"].clone())
                .map_err(|_| Error::invalid("poll", "invalid saved poll secret"))?;
            let secret = <[u8; 32]>::try_from(secret)
                .map_err(|_| Error::invalid("poll", "invalid saved poll secret"))?;
            let options: Vec<String> =
                serde_json::from_value(own["options"].clone()).unwrap_or_default();
            let creator = own_lid
                .clone()
                .or_else(|| own_pn.clone())
                .ok_or_else(|| Error::invalid("poll", "own identity unknown"))?;
            let selectable = match own.get("selectable_count") {
                None => 0, // Legacy reservations did not retain this bound.
                Some(value) => value
                    .as_u64()
                    .and_then(|n| u32::try_from(n).ok())
                    .ok_or_else(|| Error::invalid("poll", "invalid saved selectable count"))?,
            };
            (
                secret,
                options,
                selectable,
                creator,
                None,
                // Dji.AET 0126..014e skips an unconfirmed own edit.
                // A synchronized copy alone cannot prove edit acceptance.
                own["name"]
                    .as_str()
                    .filter(|_| own.get("poll_edit").is_none())
                    .map(str::to_owned),
            )
        };
    // F1F.A05 -> DwT.A00 -> Dji.AET 0034..0058. Use one confirmed
    // clock sample for the local deadline and the serialized sender time.
    let (now, stamp) = store.read(|tx| {
        // Android 2.26.43.72 Dji.AET 0068..0078, 08Y.A0J 4170..4182.
        // Only original direct PN/LID polls have a supported revision here.
        let stamp = matches!(peer.server, Server::User | Server::Lid)
            && super::abprops::property_value_in(tx, 0x7b69)? == Some(1);
        Ok((
            super::clock::receipt_now(tx, Timestamp::now().as_millis())?,
            stamp,
        ))
    })?;
    // F3D.A04 disallows a new local vote at equality, unlike a received ballot.
    if deadline.is_some_and(|end| end <= now) {
        return Err(Error::invalid("poll", "poll deadline reached"));
    }
    for name in selected {
        if !options.contains(name) {
            return Err(Error::invalid(
                "poll",
                "selected option is not part of the poll",
            ));
        }
    }
    if selectable != 0 && selected.len() > selectable as usize {
        return Err(Error::invalid("poll", "too many options selected"));
    }
    let hashes: Vec<_> = selected
        .iter()
        .map(|s| super::polls::option_hash(s))
        .collect();
    if !super::polls::valid_selection(&hashes, selectable) {
        return Err(Error::invalid("poll", "invalid poll selection"));
    }
    let voter = own_lid
        .or(own_pn)
        .ok_or_else(|| Error::invalid("poll", "own identity unknown"))?;
    let mut iv = [0u8; 12];
    getrandom::fill(&mut iv).map_err(|_| Error::invalid("poll", "vote entropy unavailable"))?;
    let enc = super::polls::encrypt_vote(&secret, &poll_id, &creator, &voter, selected, iv)?;
    let remote = peer_lid.unwrap_or_else(|| peer.to_non_ad());
    Ok((
        super::polls::vote_payload_with_question(
            &remote,
            target,
            enc,
            now,
            question.as_deref().filter(|_| stamp),
            revision.as_ref().filter(|_| stamp),
        ),
        binding,
    ))
}

/// Encode a quoted reply to `target` in the chat with `peer`. `participant` is
/// the quoted message's sender in the chat's addressing (the contact's LID when
/// known, our LID from the login reply for our own messages), matching what the
/// comparison handset sent when it quoted our message (participant = our LID).
/// `quotedMessage` is the referenced message when this store still holds it
/// (an incoming snapshot without message context or ordinary media credentials, or
/// our own text intent), else an empty `conversation`.
fn reply_payload_for(
    store: &ProtocolStore,
    account: &AccountRecord,
    peer: &crate::model::jid::Jid,
    target: &crate::model::message::MessageRef,
    body: &str,
) -> Result<Vec<u8>> {
    guarded_reply_payload_for(store, account, peer, target, body).map(|(payload, _)| payload)
}

fn guarded_reply_payload_for<'a>(
    store: &ProtocolStore,
    account: &AccountRecord,
    peer: &crate::model::jid::Jid,
    target: &'a crate::model::message::MessageRef,
    body: &str,
) -> Result<(Vec<u8>, DirectPreviewGuard<'a>)> {
    let (participant, quoted) = quote_for(store, account, peer, target)?;
    let guard = DirectPreviewGuard::new(target, &quoted);
    let payload = super::quotes::reply_payload(
        body,
        target.key.id.as_str(),
        &participant.to_string(),
        quoted,
    );
    Ok((payload, guard))
}

/// `direct::prepare_payload` and the hybrid encryptor refuse larger plaintexts.
const DIRECT_PAYLOAD_LIMIT: usize = 32768;

// Invalid references are unsupported work; durable storage/account failures must
// remain visible rather than silently stranding an otherwise eligible intent.
type PreflightMedia = (Zeroizing<Vec<u8>>, &'static str);
fn preflight_media(
    store: &ProtocolStore,
    id: &crate::model::ids::ClientRequestId,
    peer: &crate::model::jid::Jid,
    reference: &crate::model::message::MediaReference,
) -> Result<Option<PreflightMedia>> {
    match super::outgoing_media::resolve(store, id, peer, reference) {
        Ok(media) => Ok(Some(media)),
        Err(Error::InvalidInput { .. }) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Build a direct quote's payload at selection, exactly as preparation will,
/// before any key query is reserved. A quote that cannot be built (parent in
/// another chat or ambiguous, no own identity, unsupported media shape) or
/// exceeds the direct payload bound then fails locally instead of after a
/// network reservation, where the error would end the session and strand the
/// intent. Non-quoted content passes; storage errors still propagate.
fn quote_buildable(
    store: &ProtocolStore,
    peer: &crate::model::jid::Jid,
    entry: &OutboxEntry,
) -> Result<bool> {
    let built = match &entry.intent.content {
        MessageContent::Text {
            body,
            quoted: Some(target),
            ..
        } => {
            let Some(account) = store.read(AccountRecord::load)? else {
                return Ok(false);
            };
            reply_payload_for(store, &account, peer, target, body)
        }
        MessageContent::Media {
            reference,
            caption: None,
            file_name: None,
            quoted: Some(target),
        } => {
            let Some(account) = store.read(AccountRecord::load)? else {
                return Ok(false);
            };
            let Some((payload, _)) =
                preflight_media(store, &entry.client_request_id, peer, reference)?
            else {
                return Ok(false);
            };
            quote_for(store, &account, peer, target).and_then(|(participant, quoted)| {
                super::quotes::media_reply_payload(
                    &payload,
                    target.key.id.as_str(),
                    &participant.to_string(),
                    quoted,
                )
            })
        }
        _ => return Ok(true),
    };
    match built {
        Ok(payload) => Ok(payload.len() <= DIRECT_PAYLOAD_LIMIT),
        Err(Error::InvalidInput { .. }) => Ok(false),
        Err(error) => Err(error),
    }
}

/// The `participant` and encoded `quotedMessage` for a quote of `target` in
/// the chat with `peer`, shared by text and media replies.
fn quote_for(
    store: &ProtocolStore,
    account: &AccountRecord,
    peer: &crate::model::jid::Jid,
    target: &crate::model::message::MessageRef,
) -> Result<(crate::model::jid::Jid, Vec<u8>)> {
    use crate::model::message::Direction;
    if target.key.chat.jid().to_non_ad() != peer.to_non_ad() {
        return Err(Error::invalid("reply", "quoted message is in another chat"));
    }
    let quoted = store.read(|tx| {
        direct_preview(
            target,
            tx.generation(),
            |key| tx.get_json(Table::Checkpoints, key, 1),
            || outbox().by_wire_id(tx, &target.key.id),
        )
    })?;
    let (own_pn, own_lid) = store.write(|tx| login_identity(tx, account))?;
    let participant = if target.key.direction == Direction::Incoming {
        super::inbox::lid_for(store, peer)?.unwrap_or_else(|| peer.to_non_ad())
    } else {
        own_lid
            .or(own_pn)
            .ok_or_else(|| Error::invalid("reply", "own identity unknown"))?
    };
    Ok((participant, quoted))
}

// Reuse one projection for both initial reads and the final write transaction.
// FQr.C9P (2.26.43.72) describes the preview. The concurrency check is local.
fn direct_preview(
    target: &crate::model::message::MessageRef,
    generation: crate::model::ids::AccountGeneration,
    mut get: impl FnMut(&[u8]) -> Result<Option<serde_json::Value>>,
    outgoing: impl FnOnce() -> Result<Option<OutboxEntry>>,
) -> Result<Vec<u8>> {
    let peer = target.key.chat.jid().to_non_ad();
    let stale = get(crate::store::stale_quote_key(generation, &target.key)?.as_bytes())?.is_some();
    let preview = if target.key.direction == crate::model::message::Direction::Incoming {
        if stale {
            return Ok(super::quotes::conversation(""));
        }
        let key = format!("received:{peer}:{}", target.key.id.as_str());
        get(key.as_bytes())?
            .filter(|s| s["status"] == "decrypted")
            .and_then(|mut s| serde_json::from_value::<Vec<u8>>(s["protobuf"].take()).ok())
            .map(|plain| super::quotes::saved_quote(&plain))
    } else {
        let entry = outgoing()?;
        if entry
            .as_ref()
            .is_some_and(|entry| entry.intent.chat.jid().to_non_ad() != peer)
        {
            return Err(Error::invalid(
                "reply",
                "saved quoted message belongs to another chat",
            ));
        }
        entry
            .filter(|_| !stale)
            .and_then(|entry| match entry.intent.content {
                MessageContent::Text { body, .. } => Some(super::quotes::conversation(&body)),
                _ => None,
            })
    };
    Ok(preview.unwrap_or_else(|| super::quotes::conversation("")))
}

struct DirectPreviewGuard<'a> {
    target: &'a crate::model::message::MessageRef,
    digest: [u8; 32],
}

impl<'a> DirectPreviewGuard<'a> {
    fn new(target: &'a crate::model::message::MessageRef, preview: &[u8]) -> Self {
        use sha2::{Digest, Sha256};
        Self {
            target,
            digest: Sha256::digest(preview).into(),
        }
    }
    fn validate_in(&self, tx: &crate::store::WriteTx<'_>) -> Result<()> {
        let current = Zeroizing::new(direct_preview(
            self.target,
            tx.generation(),
            |key| tx.get_json(Table::Checkpoints, key, 1),
            || outbox().by_wire_id_in_write(tx, &self.target.key.id),
        )?);
        if Self::new(self.target, &current).digest != self.digest {
            return Err(Error::invalid(
                "reply",
                "saved preview changed before reservation",
            ));
        }
        Ok(())
    }
}

/// Encode a disappearing-timer, advanced-chat-privacy or keep-in-chat E2E
/// payload for `content`; `None` for any other content kind. `KeepInChat`
/// follows the same LID/phone-number rule as reactions for its target key.
/// A revoke or edit names one of our own direct messages in this chat that our
/// outbox sent within the last three days (the receivers' sender-revoke window,
/// sender-revoke-window.md; the APK's own sender-side limit is not traced).
pub(super) fn own_recent_target(
    store: &ProtocolStore,
    peer: &crate::model::jid::Jid,
    target: &crate::model::message::MessageRef,
) -> Result<bool> {
    const WINDOW_MS: i64 = 3 * 24 * 60 * 60 * 1000;
    if target.key.chat.jid().to_non_ad() != peer.to_non_ad()
        || target.key.direction != crate::model::message::Direction::Outgoing
    {
        return Ok(false);
    }
    let Some(original) = store.read(|tx| outbox().by_wire_id(tx, &target.key.id))? else {
        return Ok(false);
    };
    Ok(original.intent.chat.jid().to_non_ad() == peer.to_non_ad()
        && original
            .facts
            .iter()
            .any(|f| f.kind == DeliveryFactKind::ServerAccepted)
        && Timestamp::now().as_millis() - original.accepted_at.as_millis() <= WINDOW_MS)
}

fn chat_setting_payload_for(
    store: &ProtocolStore,
    peer: &crate::model::jid::Jid,
    content: &MessageContent,
) -> Result<Option<Vec<u8>>> {
    Ok(match content {
        MessageContent::DisappearingTimer { seconds } => {
            super::chat_settings::validate_timer(*seconds)?;
            Some(super::chat_settings::disappearing_payload(*seconds))
        }
        MessageContent::ChatPrivacy { limited } => Some(
            super::chat_settings::limit_sharing_payload(*limited, Timestamp::now().as_millis()),
        ),
        MessageContent::Revoke { target } => {
            let remote = super::inbox::lid_for(store, peer)?.unwrap_or_else(|| peer.clone());
            Some(super::chat_settings::revoke_payload(&remote, target))
        }
        MessageContent::Edit {
            target,
            replacement,
        } => {
            let MessageContent::Text { body, .. } = &**replacement else {
                return Err(Error::invalid("outbox", "only text edits are supported"));
            };
            let remote = super::inbox::lid_for(store, peer)?.unwrap_or_else(|| peer.clone());
            Some(super::chat_settings::edit_payload(
                &remote,
                target,
                body,
                Timestamp::now().as_millis(),
            )?)
        }
        MessageContent::KeepInChat { target, keep } => {
            super::chat_settings::validate_keep(peer, target)?;
            let remote = super::inbox::lid_for(store, peer)?.unwrap_or_else(|| peer.clone());
            Some(super::chat_settings::keep_payload(
                &remote,
                target,
                *keep,
                Timestamp::now().as_millis(),
            ))
        }
        _ => None,
    })
}

fn write_payload_sha256(node: &Node) -> Result<[u8; 32]> {
    use sha2::{Digest, Sha256};
    let wire = Zeroizing::new(Encoder::new(TokenDictionary::comparison_2_26_37_71()).encode(node)?);
    Ok(Sha256::digest(&*wire).into())
}

impl Pending {
    fn check_account(
        &self,
        generation: crate::model::ids::AccountGeneration,
        saved: Option<&AccountRecord>,
    ) -> Result<()> {
        if super::account_authority::fingerprint(generation, saved)? != self.account_authority {
            return Err(Error::invalid("outbox", "direct query account changed"));
        }
        Ok(())
    }
    fn check_account_in(&self, tx: &crate::store::WriteTx<'_>) -> Result<()> {
        let saved = AccountRecord::load_in_write(tx)?;
        self.check_account(tx.generation(), saved.as_ref())
    }
    pub(crate) fn check_write_authority(&self, store: &ProtocolStore, node: &Node) -> Result<()> {
        // Policy-resume Pending values process a saved reply only. Never infer
        // new writer authority from a historical query reservation.
        if self.request_sha256 != Some(write_payload_sha256(node)?) {
            return Err(Error::invalid(
                "outbox",
                "queued direct query differs from its reservation",
            ));
        }
        store.read(|tx| {
            let saved = AccountRecord::load(tx)?;
            self.check_account(tx.generation(), saved.as_ref())?;
            let row: serde_json::Value = tx
                .get_json(Table::Checkpoints, query_key(self.local_id).as_bytes(), 1)?
                .ok_or_else(|| Error::invalid("outbox", "direct query reservation missing"))?;
            if row["query_id"].as_str() != Some(self.query_id.as_str())
                || row["status"] != "outcome_unknown"
            {
                return Err(Error::invalid(
                    "outbox",
                    "direct query reservation changed before write",
                ));
            }
            if tokio::time::Instant::now() >= self.deadline {
                return Err(Error::invalid(
                    "outbox",
                    "direct query expired before write",
                ));
            }
            Ok(())
        })
    }

    /// Only the exact query response can produce a prepared send.
    pub fn matches(&self, node: &Node) -> bool {
        node.description == "iq"
            && node.get_attr("id").and_then(|v| v.as_text()) == Some(self.query_id.as_str())
            // APK 43.72 0ln.A01: only result/error reach IQ callbacks.
            && matches!(node.get_attr("type").and_then(|v| v.as_text()), Some("result" | "error"))
    }
    fn suspend_identity(
        &self,
        store: &ProtocolStore,
        peer: &crate::model::jid::Jid,
        previous: (Option<&[u8]>, Option<&[u8]>),
        node: &Node,
        reason: &str,
    ) -> Result<()> {
        use sha2::{Digest, Sha256};
        let (session, identity) = previous;
        let peer_key = format!("comparison-direct:{peer}");
        let reply = Encoder::new(TokenDictionary::comparison_2_26_37_71()).encode(node)?;
        store.write(|tx| {
            self.check_account_in(tx)?;
            let current = outbox().get_mut(tx, self.local_id)?
                .ok_or_else(|| Error::invalid("outbox", "missing intent"))?;
            let held_session: Option<Vec<u8>> = tx.get_json(Table::SignalSessions, peer_key.as_bytes(), 1)?;
            let held_identity: Option<Vec<u8>> = tx.get_json(Table::PeerIdentities, peer_key.as_bytes(), 1)?;
            if current.progress != AttemptProgress::Queued || held_session.as_deref() != session || held_identity.as_deref() != identity {
                return Err(Error::invalid("outbox", "peer state changed during identity check"));
            }
            let reservation: serde_json::Value = tx.get_json(Table::Checkpoints, query_key(self.local_id).as_bytes(), 1)?
                .ok_or_else(|| Error::invalid("outbox", "missing key-query reservation"))?;
            if reservation["query_id"].as_str() != Some(self.query_id.as_str()) || !(reservation["status"] == "outcome_unknown" || identity_query_resumable(&reservation, crate::registration::request::IdentityChangePolicy::ApkAuthenticated)) {
                return Err(Error::invalid("outbox", "key-query reservation changed"));
            }
            // Keep the exact bundle reply encrypted at rest for later policy
            // resolution. Its identity/signature is not trusted by saving it;
            // no replacement, ratchet or send is reserved.
            tx.put_json(Table::Checkpoints, query_key(self.local_id).as_bytes(), 1,
                &serde_json::json!({"status":"identity_changed", "query_id":self.query_id,
                    "local_id":self.local_id, "peer_ticket":hex::encode(Sha256::digest(peer_key.as_bytes())),
                    "reply":reply, "reason":reason, "account_authority":self.account_authority,
                    "observed_at":reservation.get("observed_at").cloned().unwrap_or_else(|| serde_json::json!(Timestamp::now())),
                    "pinned_fingerprint":identity.map(|pin| hex::encode(Sha256::digest(pin)))}))
        })
    }
    /// Prepare E2EE and atomically reserve ratchet + intent before any write.
    pub async fn prepare(
        self,
        store: &ProtocolStore,
        account: &AccountRecord,
        node: &Node,
        epoch: ConnectionEpoch,
    ) -> Result<Option<Node>> {
        self.prepare_with_policy(
            store,
            account,
            node,
            epoch,
            crate::registration::request::IdentityChangePolicy::Pinned,
        )
        .await
    }

    /// Explicit normal-outbox policy; only authenticated directory replies are
    /// passed here by the connection actor. The default wrapper stays pinned.
    pub async fn prepare_with_policy(
        self,
        store: &ProtocolStore,
        account: &AccountRecord,
        node: &Node,
        epoch: ConnectionEpoch,
        policy: crate::registration::request::IdentityChangePolicy,
    ) -> Result<Option<Node>> {
        if !self.matches(node) {
            return Err(Error::invalid("outbox", "mismatched key response"));
        }
        store.read(|tx| {
            let saved = AccountRecord::load(tx)?;
            self.check_account(tx.generation(), saved.as_ref())?;
            // Account-less offline adapters remain bound to absence. A live
            // saved account also requires the caller's cryptographic snapshot.
            if saved.is_some() {
                self.check_account(tx.generation(), Some(account))?;
            }
            Ok(())
        })?;
        let entry = store
            .read(|tx| outbox().get(tx, self.local_id))?
            .ok_or_else(|| Error::invalid("outbox", "missing intent"))?;
        if entry.progress != AttemptProgress::Queued {
            return Ok(None);
        }
        if node.get_attr("type").and_then(|v| v.as_text()) != Some("result") {
            store.write(|tx| {
                self.check_account_in(tx)?;
                let mut current = outbox()
                    .get_mut(tx, self.local_id)?
                    .ok_or_else(|| Error::invalid("outbox", "missing intent"))?;
                if current.progress == AttemptProgress::Queued {
                    outbox().set_progress(tx, &mut current, AttemptProgress::Failed)?;
                }
                tx.put_json(
                    Table::Checkpoints,
                    query_key(self.local_id).as_bytes(),
                    1,
                    &serde_json::json!({"status":"refused","query_id":self.query_id}),
                )
            })?;
            return Ok(None);
        }
        let peer = entry.intent.chat.jid();
        let peer_key = format!("comparison-direct:{peer}");
        let (session, identity, reservation): (
            Option<Vec<u8>>,
            Option<Vec<u8>>,
            serde_json::Value,
        ) = store.read(|tx| {
            Ok((
                tx.get_json(Table::SignalSessions, peer_key.as_bytes(), 1)?,
                tx.get_json(Table::PeerIdentities, peer_key.as_bytes(), 1)?,
                tx.get_json(Table::Checkpoints, query_key(self.local_id).as_bytes(), 1)?
                    .ok_or_else(|| Error::invalid("outbox", "missing key-query reservation"))?,
            ))
        })?;
        // These parsers read only authenticated wire nodes. Catch their failures
        // here, not errors from the store/OCC or later encryption path.
        let user = match crate::signal::direct::prekey_user_for(node, peer) {
            Ok(user) => user,
            Err(_) => {
                self.suspend_identity(
                    store,
                    peer,
                    (session.as_deref(), identity.as_deref()),
                    node,
                    "invalid_directory_reply",
                )?;
                return Ok(None);
            }
        };
        // A PQ reply this client cannot use is a local refusal of this one
        // intent, not a connection failure: it is suspended below with a
        // durable reason and its reply preserved, never sent classically.
        let mut hybrid_refusal = None;
        let hybrid = if user.child("pqkey").is_some() {
            // shortcut: companion/attestation admission is unported; expand when the coordinator can prove that authority.
            // identity_auth is NONE/LOG_ONLY in 37.71 (identity-auth.md); only
            // Bot.A03's required signature/certs shape is enforced, as in refresh.
            if peer.device != 0
                || super::group_send::own_lid(store)?.as_ref() == Some(&peer.to_non_ad())
                || !crate::signal::hybrid::admissible_pq_metadata(user)
                || super::inbox::remote_identity_policy(
                    store,
                    account,
                    peer,
                    crate::registration::request::IdentityChangePolicy::ApkAuthenticated,
                )? == crate::registration::request::IdentityChangePolicy::Pinned
            {
                hybrid_refusal = Some("hybrid_admission_unsupported");
                None
            } else {
                match crate::signal::hybrid::bundle_for(node, peer) {
                    Ok(bundle) => Some(bundle),
                    Err(Error::InvalidInput { field, reason }) => {
                        tracing::warn!(field, reason, "outbox PQ directory reply refused");
                        hybrid_refusal = Some("invalid_hybrid_bundle");
                        None
                    }
                    Err(error) => return Err(error),
                }
            }
        } else {
            None
        };
        let classic = if hybrid.is_none() && hybrid_refusal.is_none() {
            match crate::signal::direct::prekey_bundle(node, peer) {
                Ok(bundle) => Some(bundle),
                Err(_) => {
                    self.suspend_identity(
                        store,
                        peer,
                        (session.as_deref(), identity.as_deref()),
                        node,
                        "invalid_directory_reply",
                    )?;
                    return Ok(None);
                }
            }
        } else {
            None
        };
        // A new classic session must authenticate the signed prekey. Keep a
        // wire signature refusal out of the connection-fatal crypto path.
        if session.is_none()
            && classic.as_ref().is_some_and(|bundle| {
                crate::signal::direct::validate_bundle_signature(bundle).is_err()
            })
        {
            self.suspend_identity(
                store,
                peer,
                (None, identity.as_deref()),
                node,
                "invalid_signed_bundle",
            )?;
            return Ok(None);
        }
        if let Some(reason) = hybrid_refusal {
            // Not resumable: identity_query_resumable accepts only the
            // identity_changed reason. outbox-suspended lists it with this reason.
            self.suspend_identity(
                store,
                peer,
                (session.as_deref(), identity.as_deref()),
                node,
                reason,
            )?;
            return Ok(None);
        }
        let bundle = hybrid
            .as_ref()
            .map(|bundle| bundle.classic())
            .or(classic.as_ref())
            .expect("one verified bundle kind");
        if reservation["status"] == "identity_changed" {
            use sha2::{Digest, Sha256};
            let current = identity
                .as_deref()
                .map(|pin| hex::encode(Sha256::digest(pin)));
            // Check against the same snapshot used for OCC: a newer incoming
            // transition cannot be rolled back by an older directory reply.
            if current.as_deref() != reservation["pinned_fingerprint"].as_str()
                && (identity.is_none()
                    || crate::signal::direct::validate_bundle_identity(
                        Some(bundle),
                        identity.as_deref(),
                        peer,
                    )
                    .is_err())
            {
                return Err(Error::invalid(
                    "outbox",
                    "peer pin changed since saved directory reply; intent preserved, no send",
                ));
            }
        }
        let replacement = match crate::signal::direct::validate_bundle_identity(
            Some(bundle),
            identity.as_deref(),
            peer,
        ) {
            Ok(()) => false,
            Err(Error::IdentityChanged(_)) => {
                let effective = super::inbox::remote_identity_policy(store, account, peer, policy)?;
                if effective == crate::registration::request::IdentityChangePolicy::Pinned {
                    self.suspend_identity(
                        store,
                        peer,
                        (session.as_deref(), identity.as_deref()),
                        node,
                        if policy
                            == crate::registration::request::IdentityChangePolicy::ApkAuthenticated
                        {
                            "own_identity_pinned"
                        } else {
                            "identity_changed"
                        },
                    )?;
                    return Ok(None);
                }
                if crate::signal::direct::validate_bundle_signature(bundle).is_err() {
                    self.suspend_identity(
                        store,
                        peer,
                        (session.as_deref(), identity.as_deref()),
                        node,
                        "invalid_signed_bundle",
                    )?;
                    return Ok(None);
                }
                true
            }
            Err(error) => return Err(error),
        };
        let session = session.map(Zeroizing::new);
        // APK 2.26.37.71 0jc.A0L invalidates the old ratchet for a changed
        // identity, then CQc.A00 verifies the signed bundle and derives a new
        // session. Preserve the originals for OCC/history, stage new keys only.
        let encryption_session = if replacement {
            None
        } else {
            session.as_deref().map(|v| v.as_slice())
        };
        let encryption_identity = if replacement {
            None
        } else {
            identity.as_deref()
        };

        let mut preview_guard = None;
        let media = match &entry.intent.content {
            MessageContent::Media {
                reference,
                caption: None,
                file_name: None,
                quoted,
            } => {
                let (payload, kind) = super::outgoing_media::resolve(
                    store,
                    &entry.client_request_id,
                    peer,
                    reference,
                )?;
                let payload = match quoted {
                    // Same attribution and quotedMessage rules as a text reply.
                    Some(target) => {
                        let (participant, quoted) = quote_for(store, account, peer, target)?;
                        preview_guard = Some(DirectPreviewGuard::new(target, &quoted));
                        Zeroizing::new(super::quotes::media_reply_payload(
                            &payload,
                            target.key.id.as_str(),
                            &participant.to_string(),
                            quoted,
                        )?)
                    }
                    None => payload,
                };
                Some((payload, kind))
            }
            MessageContent::Text { .. }
            | MessageContent::Reaction { .. }
            | MessageContent::Poll { .. }
            | MessageContent::PollVote { .. }
            | MessageContent::DisappearingTimer { .. }
            | MessageContent::ChatPrivacy { .. }
            | MessageContent::KeepInChat { .. }
            | MessageContent::Revoke { .. }
            | MessageContent::Edit { .. } => None,
            _ => return Err(Error::invalid("outbox", "unsupported content")),
        };
        // Poll creation keeps its fresh message secret for decrypting votes.
        let mut poll_secret: Option<(Vec<u8>, Vec<String>, String)> = None;
        let mut vote_binding = None;
        let poll_payload = match &entry.intent.content {
            MessageContent::Poll {
                name,
                options,
                selectable_count,
            } => {
                let mut secret = [0u8; 32];
                getrandom::fill(&mut secret)
                    .map_err(|_| Error::invalid("poll", "message secret entropy unavailable"))?;
                poll_secret = Some((secret.to_vec(), options.clone(), name.clone()));
                Some((
                    super::polls::creation_payload(name, options, *selectable_count, secret)?,
                    "creation",
                ))
            }
            MessageContent::PollVote { target, selected } => {
                let (payload, binding) = prepare_vote(store, account, peer, target, selected)?;
                vote_binding = binding;
                Some((payload, "vote"))
            }
            _ => None,
        };
        let reply = match &entry.intent.content {
            MessageContent::Text {
                body,
                quoted: Some(target),
                // Outgoing styling is only meaningful on a status post, which
                // this path does not send.
                style: _,
            } => {
                let (payload, guard) =
                    guarded_reply_payload_for(store, account, peer, target, body)?;
                preview_guard = Some(guard);
                Some(payload)
            }
            _ => None,
        };
        let reaction = match &entry.intent.content {
            MessageContent::Reaction { target, emoji } => {
                // Contacts who address us by LID keep their chat keyed by LID.
                let remote = super::inbox::lid_for(store, peer)?.unwrap_or_else(|| peer.clone());
                Some(super::reactions::payload(
                    peer,
                    &remote,
                    target,
                    emoji.as_deref(),
                    Timestamp::now().as_millis(),
                )?)
            }
            _ => None,
        };
        let chat_setting = chat_setting_payload_for(store, peer, &entry.intent.content)?;
        let plain_text;
        let payload = if let Some((payload, _)) = &poll_payload {
            payload.as_slice()
        } else if let Some(payload) = reply
            .as_deref()
            .or(reaction.as_deref())
            .or(chat_setting.as_deref())
        {
            payload
        } else if let Some((payload, _)) = &media {
            payload.as_slice()
        } else {
            let MessageContent::Text { body, .. } = &entry.intent.content else {
                unreachable!()
            };
            plain_text = crate::signal::direct::text_payload(body)?;
            plain_text.as_slice()
        };
        let prepared = if let Some(hybrid) = hybrid.as_ref() {
            hybrid
                .prepare_payload(account, encryption_session, encryption_identity, payload)
                .await?
        } else {
            crate::signal::direct::prepare_payload(
                account,
                peer,
                Some(bundle),
                encryption_session,
                encryption_identity,
                payload,
            )
            .await?
        };
        let wire_id = super::messaging::new_message_id()?;
        let stanza = if let Some((_, kind)) = &media {
            super::messaging::direct_media(
                peer,
                &wire_id,
                prepared.kind,
                prepared.ciphertext,
                kind,
            )?
        } else if let Some((_, polltype)) = &poll_payload {
            super::messaging::poll_envelope(
                peer,
                &wire_id,
                prepared.kind,
                prepared.ciphertext,
                polltype,
            )?
        } else if reaction.is_some() {
            super::messaging::direct_typed(
                peer,
                &wire_id,
                prepared.kind,
                prepared.ciphertext,
                "reaction",
            )?
        } else {
            super::messaging::direct_message(peer, &wire_id, prepared.kind, prepared.ciphertext)?
        };
        let stanza = with_edit_attribute(stanza, &entry.intent.content);
        // The recipient's trusted-contact token, when they issued us one
        // (saved under their PN or LID): messaging::with_tctoken.
        let stanza = match super::presence::held_tctoken(store, peer)? {
            Some(token) => super::messaging::with_tctoken(stanza, &token)?,
            None => stanza,
        };
        let wire = Encoder::new(TokenDictionary::comparison_2_26_37_71()).encode(&stanza)?;
        // Retain the authenticated directory reply as private evidence even
        // after successful reservation; it never authorizes replay of a send.
        let directory_reply =
            Encoder::new(TokenDictionary::comparison_2_26_37_71()).encode(node)?;
        store.write(|tx| {
            self.check_account_in(tx)?;
            if let Some(guard) = &preview_guard {
                guard.validate_in(tx)?;
            }
            if vote_binding.is_some(){
let read=store.read_snapshot()?;
if read.generation()!=tx.generation(){return Err(Error::invalid("poll","vote generation changed"));}
vote::check(&read,&entry.intent.content,vote_binding)?;
}
let mut current = outbox()
                .get_mut(tx, self.local_id)?
                .ok_or_else(|| Error::invalid("outbox", "missing intent"))?;
            let old_session: Option<Vec<u8>> =
                tx.get_json(Table::SignalSessions, peer_key.as_bytes(), 1)?;
            let old_identity: Option<Vec<u8>> =
                tx.get_json(Table::PeerIdentities, peer_key.as_bytes(), 1)?;
            if current != entry
                || old_session.as_deref() != session.as_deref().map(|v| v.as_slice())
                || old_identity != identity
            {
                return Err(Error::invalid(
                    "outbox",
                    "intent or peer session changed before reservation",
                ));
            }
            let query: serde_json::Value = tx
                .get_json(Table::Checkpoints, query_key(self.local_id).as_bytes(), 1)?
                .ok_or_else(|| Error::invalid("outbox", "missing key-query reservation"))?;
            if query["query_id"].as_str() != Some(self.query_id.as_str())
                || !(query["status"] == "outcome_unknown"
                    || identity_query_resumable(&query, policy))
            {
                return Err(Error::invalid(
                    "outbox",
                    "key-query reservation changed before send",
                ));
            }
            if replacement {
                super::identity_conflicts::archive_bundle_replacement(
                    tx,
                    peer,
                    identity.as_deref(),
                    session.as_deref().map(|v| v.as_slice()),
                    &prepared.identity,
                )?;
            }
            super::send_versions::capture_in(tx, self.local_id, std::slice::from_ref(peer))?;
            if let Some((secret, options, name)) = &poll_secret {
                let (own_pn, own_lid) = login_identity(tx, account)?;
                let mut saved = serde_json::json!({
                    "secret": secret,
                    "options": options,
                    "name": name,
                    "chat": peer.to_non_ad().to_string(),
                    "creator_pn": own_pn.map(|j| j.to_string()),
                    "creator_lid": own_lid.map(|j| j.to_string()),
                });
                if !name.is_empty() && super::abprops::property_value_in_write(tx, 0x7b68)? == Some(1) {
                    saved["poll_name_history"] = serde_json::json!({"":super::polls::option_hash(name)});
                }
                tx.put_json(Table::Checkpoints, format!("poll-secret:{wire_id}").as_bytes(), 1, &saved)?;
            }
            // A peer that cannot decrypt asks for this exact message again
            // (retry_answer); the stanza alone holds only old ciphertext.
            super::retry_answer::keep_source_in(tx, &wire_id, payload)?;
            let reserved_id = MessageId::new(wire_id)?;
            reserve_ack_owner_in(tx, self.local_id, &reserved_id)?;
            current.wire_id = Some(reserved_id);
            current.attempts.push(AttemptRecord {
                index: 0,
                prepared_at: Timestamp::now(),
                epoch: Some(epoch),
                payload: Some(wire.into()),
                re_encryption: false,
            });
            tx.put_json(
                Table::SignalSessions,
                peer_key.as_bytes(),
                1,
                &*prepared.session,
            )?;
            tx.put_json(
                Table::PeerIdentities,
                peer_key.as_bytes(),
                1,
                &prepared.identity,
            )?;
            outbox().set_progress(tx, &mut current, AttemptProgress::InFlight)?;
            // Reservation precedes socket write: even a crash just before write
            // remains uncertain, never falsely retried or called delivered.
            outbox().record_fact(
                tx,
                &mut current,
                DeliveryFact {
                    kind: DeliveryFactKind::DeliveryUnknown,
                    device: None,
                    observed_at: Timestamp::now(),
                    server_timestamp: None,
                    code: None,
                },
            )?;
            let mut answered=serde_json::json!({"status":"answered","query_id":self.query_id,
                    "reply":directory_reply,
                    "observed_at":query.get("observed_at").cloned().unwrap_or_else(|| serde_json::json!(Timestamp::now()))});
if let Some(digest)=vote_binding {answered["vote_binding"]=serde_json::json!(digest);}
tx.put_json(
                Table::Checkpoints,
                query_key(self.local_id).as_bytes(),
                1,
                &answered,
            )
        })?;
        Ok(Some(stanza))
    }
}

pub(super) use super::messaging::is_auth_challenge_ack;

// Optional ACK JID text follows selected pinned constructors and class cast.
// Hosted aliases unwrap to the canonical base user server.
fn message_ack_address(node: &Node, name: &str) -> Option<crate::model::jid::Jid> {
    if node
        .get_attr(name)
        .and_then(super::messaging::ack_bare_attribute_text)
        .and_then(super::messaging::ack_bare_server_call_allowed)
        .is_some()
    {
        // Bare server singletons are neither0DY message chats norUserJid.
        return None;
    }

    if let Some(text) = node.get_attr(name).and_then(|v| v.as_text())
        && let Some(valid) = super::messaging::ack_non_user_text_valid(text)
    {
        // These constructors keep their full user text: dot/colon is not
        // device syntax. Native group/newsletter/broadcast fail UserJid recipient cast.
        if !valid || name == "recipient" {
            return None;
        }
        let (user, domain) = text.rsplit_once('@')?;
        return crate::model::jid::Jid::new(user, Server::parse(domain).ok()?).ok();
    }
    if node
        .get_attr(name)
        .and_then(|v| v.as_text())
        .and_then(super::messaging::ack_call_text_valid)
        .is_some()
    {
        // Dv5 extends Jid directly: neither UserJid recipient nor0DY chat.
        return None;
    }
    if let Some(parsed) = node
        .get_attr(name)
        .and_then(|value| value.as_text())
        .and_then(super::messaging::ack_user_text)
    {
        use super::messaging::AckUserText;
        let user = match parsed {
            AckUserText::Null => return None,
            AckUserText::Device(_) | AckUserText::NonUser(_) if name == "recipient" => return None,
            AckUserText::User(user)
            | AckUserText::Device(user)
            | AckUserText::ServiceUser(user)
            | AckUserText::NonUser(user) => user,
        };
        let domain = if node.get_attr(name)?.as_text()?.ends_with("@lid")
            || node.get_attr(name)?.as_text()?.ends_with("@hosted.lid")
        {
            "lid"
        } else {
            "s.whatsapp.net"
        };
        return crate::model::jid::Jid::parse(&format!("{user}@{domain}")).ok();
    }
    if name == "from"
        && let Some(value) = node.get_attr(name).and_then(|value| value.as_jid())
        && matches!(
            value.server,
            Server::User | Server::Lid | Server::Hosted | Server::HostedLid
        )
    {
        if value.agent != 0
            || !matches!(
                value.kind,
                crate::model::jid::JidKind::Plain | crate::model::jid::JidKind::AgentDevice
            )
        {
            return None;
        }
        // APK43.72 123.A01/A02 joins binary user/server/device with A04,
        // omitting device0, then0Dd.A00 constructs before0Dn.A00 unwraps.
        // Do not erase an invalid binary device into an accepted chat.
        let text = if value.device == 0 {
            format!("{}@{}", value.user, value.server.as_str())
        } else {
            format!("{}:{}@{}", value.user, value.device, value.server.as_str())
        };
        use super::messaging::AckUserText;
        let user = match super::messaging::ack_user_text(&text)? {
            AckUserText::Null => return None,
            AckUserText::User(user)
            | AckUserText::Device(user)
            | AckUserText::ServiceUser(user)
            | AckUserText::NonUser(user) => user,
        };
        let server = match value.server {
            Server::Lid | Server::HostedLid => Server::Lid,
            _ => Server::User,
        };
        return crate::model::jid::Jid::new(user, server).ok();
    }
    if name == "recipient"
        && let Some(class) = node
            .get_attr(name)
            .and_then(|value| value.as_jid())
            .and_then(super::messaging::binary_ack_user_class)
    {
        // Native UserJid cast excludes a constructed Device/NonUser/server,
        // including a dot-qualified user inside a binary JID_PAIR.
        return if matches!(
            class,
            super::messaging::BinaryAckUserClass::User
                | super::messaging::BinaryAckUserClass::ServiceUser
        ) {
            super::receipts::recipient(node)
        } else {
            None
        };
    }
    super::receipts::jid(node, name)
}

// APK43.72 1rH.A03 0294..02c2 selects a typed UserJid recipient
// before normalizing from; 0Dn.A00 unwraps DeviceJid.userJid. Plain PN/LID
// types0/18 bypass A00's special bot type26/27 conversion.
pub(crate) fn message_ack_chat(node: &Node) -> Option<crate::model::jid::Jid> {
    if ["from", "participant", "recipient"]
        .into_iter()
        .any(|name| {
            node.get_attr(name)
                .and_then(|value| value.as_jid())
                .and_then(super::messaging::binary_ack_user_class)
                == Some(super::messaging::BinaryAckUserClass::Invalid)
        })
    {
        // Binary123 constructs all these supplied JIDs before1rH dispatch.
        // Optional text parsing remains nullable; it is not this binary path.
        return None;
    }
    if node
        .get_attr("recipient")
        .is_some_and(super::messaging::ack_self_user_attribute)
    {
        // Native UserJid recipient takes precedence, but self-chat handling is
        // unsupported here. Do not fall back to an unrelated ordinary from.
        return None;
    }

    if let Some(recipient) = message_ack_address(node, "recipient")
        && !recipient.is_ad()
        && !matches!(
            recipient.server,
            Server::Group | Server::Broadcast | Server::Newsletter
        )
    {
        // Other native UserJid families/forms need their own grammar and
        // normalization audit; do not fall back to from speculatively.
        return (matches!(recipient.server, Server::User | Server::Lid)
            && !recipient.user.is_empty()
            && (recipient.user.len() <= 15
                || (recipient.server == Server::User
                    && matches!(
                        // APK43.72 PhoneUserJid admits5..20 under0Dl.A02.
                        // Validate the projected long PN, not its text/binary
                        // carrier; keep LID's separate1..15 bound unchanged.
                        super::messaging::ack_user_text(&format!(
                            "{}@s.whatsapp.net",
                            recipient.user
                        )),
                        Some(super::messaging::AckUserText::User(_))
                    )))
            && recipient.user.bytes().all(|b| b.is_ascii_digit()))
        .then_some(recipient);
    }
    let from = message_ack_address(node, "from")?;
    if matches!(from.server, Server::User | Server::Lid) {
        Some(from.to_non_ad())
    } else {
        Some(from)
    }
}

/// Correlate message ACKs to an existing in-flight intent by ID and recipient.
pub fn acknowledge(store: &ProtocolStore, node: &Node) -> Result<bool> {
    if !super::messaging::ack_error_is_valid(node) {
        if node.description == "ack"
            && node.get_attr("class").and_then(|v| v.as_text()) == Some("message")
        {
            tracing::warn!(target: "whatsapp_api::outgoing", "malformed message ACK error; ordinary settlement skipped");
        }
        return Ok(false);
    }
    if is_auth_challenge_ack(node)
        || node.description != "ack"
        || node.get_attr("class").and_then(|v| v.as_text()) != Some("message")
    {
        return Ok(false);
    }
    if super::messaging::message_ack_device_conversion_fails(node) {
        // 1rH.A03 converts participant AND original from on success/refusal;
        // self UserJid overrides throw before either dispatch, not null.
        return Ok(false);
    }
    let Some(id) = node.get_attr("id").and_then(|v| v.as_text()) else {
        return Ok(false);
    };
    let Some(chat) = message_ack_chat(node) else {
        return Ok(false);
    };
    if super::messaging::message_ack_is_ignored_group_status(node, &chat)
        || super::messaging::message_ack_status_edit_is_invalid(node, &chat)
    {
        return Ok(false);
    }

    if node.get_attr("error").is_none() && super::messaging::ordinary_ack_has_participant(node) {
        return Ok(false);
    }
    let Ok(wire_id) = MessageId::new(id) else {
        return Ok(false);
    };
    store.write(|tx| {
        // Unrelated saved history must not prevent ACK correlation. Use the same
        // complete, ambiguity-checking lookup as receipts, inside the mutation
        // transaction; a duplicate wire reservation must never select a winner.
        // APK admission/recipient evidence: docs/protocol/message-ack.md.
        if let Some(mut entry) = outbox().by_wire_id_in_write(tx, &wire_id)? {
            if entry.progress != AttemptProgress::InFlight || entry.intent.chat.jid() != &chat {
                return Ok(false);
            }
            let kind = if node.get_attr("error").is_some() {
                DeliveryFactKind::Failed
            } else {
                DeliveryFactKind::ServerAccepted
            };
            if entry.facts.iter().any(|v| {
                matches!(
                    v.kind,
                    DeliveryFactKind::ServerAccepted | DeliveryFactKind::Failed
                )
            }) {
                return Ok(false);
            }
            check_ack_owner_in(tx, entry.local_id, &wire_id)?;
            if kind == DeliveryFactKind::Failed {
                outbox().set_progress(tx, &mut entry, AttemptProgress::Failed)?;
            } else {
                // A group send's distribution recipients now hold its chain
                // (APK sent_sender_key = 1 after ack); no-op for direct sends.
                super::sender_key_distribution::confirm_ack_in(tx, wire_id.as_str())?;
                // 17J.BFC -> DNf -> HxT.A04: issue our trusted-contact token to
                // the person we just messaged (token_issue; no-op for groups).
                let now_seconds =
                    super::clock::a04_now_in_write(tx, Timestamp::now().as_millis())? / 1000;
                super::token_issue::schedule_after_ack_in(
                    tx,
                    entry.intent.chat.jid(),
                    now_seconds,
                )?;
            }
            // APK43.72 1rH.A03 -> 0Tp.A05/A06: preserve the same signed
            // Java integer already admitted before ordinary ACK settlement.
            let code = super::messaging::parsed_ack_error(node)
                .ok()
                .flatten()
                .map(i64::from);
            outbox().record_fact(
                tx,
                &mut entry,
                DeliveryFact {
                    kind,
                    device: None,
                    observed_at: Timestamp::now(),
                    // 37.71 1Qy.A02 049e..04be: 0Gv.A01(default 0)
                    // then DEX wrapping seconds-to-ms multiplication. DMZ
                    // persists the supplied value, including zero/negative.
                    // This observation grants no native status/receipt authority.
                    server_timestamp: (kind == DeliveryFactKind::ServerAccepted).then(|| {
                        Timestamp(
                            node.get_attr("t")
                                .and_then(|v| v.as_text())
                                .and_then(super::mex::java_decimal_long)
                                .unwrap_or(0)
                                .wrapping_mul(1000),
                        )
                    }),
                    code,
                },
            )?;
            return Ok(true);
        }
        Ok(false)
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn media_preflight_reports_corrupt_upload_without_mutating_state() {
        use super::*;
        use crate::{
            model::{
                ids::{AccountId, ClientRequestId},
                jid::Jid,
                message::{MediaKind, MediaReference},
            },
            store::{MasterKey, OpenOptions, StaticKeySource},
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preflight-corruption.redb");
        let reopen = |create| {
            ProtocolStore::open(OpenOptions {
                path: path.clone(),
                create,
                account_id: AccountId::new("test").unwrap(),
                key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                    [8; 32],
                ))),
            })
            .unwrap()
        };
        let store = reopen(true);
        let id = ClientRequestId::new("preflight-corrupt").unwrap();
        let peer = Jid::parse("100@s.whatsapp.net").unwrap();
        let reference = MediaReference {
            album: None,
            spoiler: false,
            sealed: vec![1, 2, 3].into(),
            kind: MediaKind::Image,
            mime_type: "image/png".into(),
            length: None,
        };
        assert!(
            preflight_media(&store, &id, &peer, &reference)
                .unwrap()
                .is_none()
        );
        store
            .write(|tx| {
                tx.put(
                    Table::Checkpoints,
                    b"message:preflight-corrupt:upload",
                    1,
                    b"not-json",
                )
            })
            .unwrap();
        drop(store);
        let store = reopen(false);
        let before = store
            .read(|tx| tx.scan(Table::Checkpoints, 1, 100))
            .unwrap();
        let journal = store.journal_head().unwrap();
        assert!(matches!(
            preflight_media(&store, &id, &peer, &reference),
            Err(Error::Storage(_))
        ));
        assert_eq!(
            store
                .read(|tx| tx.scan(Table::Checkpoints, 1, 100))
                .unwrap(),
            before
        );
        assert_eq!(store.journal_head().unwrap(), journal);
    }
    use super::*;
    use crate::{
        model::{
            ids::{AccountId, ChatId, ClientRequestId},
            jid::Jid,
            send::SendRequest,
        },
        store::{MasterKey, OpenOptions, StaticKeySource},
    };
    fn open(path: &std::path::Path) -> ProtocolStore {
        ProtocolStore::open(OpenOptions {
            path: path.to_owned(),
            account_id: AccountId::new("test").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([6; 32]))),
            create: true,
        })
        .unwrap()
    }
    fn enqueue(store: &ProtocolStore) -> LocalMessageId {
        store
            .write(|tx| {
                Ok(outbox()
                    .enqueue(
                        tx,
                        &SendRequest {
                            client_request_id: ClientRequestId::new("test").unwrap(),
                            chat: ChatId::from_jid(
                                &Jid::parse("15555550100@s.whatsapp.net").unwrap(),
                            )
                            .unwrap(),
                            content: MessageContent::Text {
                                body: "offline fixture".into(),
                                quoted: None,
                                style: Default::default(),
                            },
                        },
                    )?
                    .0
                    .local_id)
            })
            .unwrap()
    }
    #[tokio::test]
    async fn prepared_direct_ack_keeps_original_account_for_success_and_failure() {
        for refused in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("prepared-ack-owner.redb");
            let store = open(&path);
            let mut f = super::super::group_fanout::tests::fixture();
            f.alice.generation = store.generation();
            store.write(|tx| f.alice.save(tx)).unwrap();
            let peer = f.plan.devices[0].clone();
            let local_id = store
                .write(|tx| {
                    Ok(outbox()
                        .enqueue(
                            tx,
                            &SendRequest {
                                client_request_id: ClientRequestId::new("prepared-ack-owner")?,
                                chat: ChatId::from_jid(&peer)?,
                                content: MessageContent::Text {
                                    body: "offline fixture".into(),
                                    quoted: None,
                                    style: Default::default(),
                                },
                            },
                        )?
                        .0
                        .local_id)
                })
                .unwrap();
            let (pending, _) = begin_selected(&store, Some(local_id)).unwrap().unwrap();
            let reply = Node::new("iq")
                .attr("type", "result")
                .attr("id", pending.query_id.as_str())
                .children(vec![Node::new("list").children(vec![
                    f.reply.child("list").unwrap().child_nodes()[0].clone(),
                ])]);
            let sent = pending
                .prepare(&store, &f.alice, &reply, ConnectionEpoch(1))
                .await
                .unwrap()
                .unwrap();
            let mut ack = Node::new("ack")
                .attr("class", "message")
                .attr("id", sent.get_attr("id").unwrap().as_text().unwrap())
                .attr("from", peer);
            if refused {
                ack = ack.attr("error", "500");
            }
            let mut changed = f.alice.clone();
            changed.signal_registration_id = Some(32);
            store.write(|tx| changed.save(tx)).unwrap();
            let before = store
                .read(|tx| {
                    Ok((
                        tx.scan_after(Table::Outbox, 1, None, 4096)?,
                        tx.scan_after(Table::Checkpoints, 1, None, 4096)?,
                    ))
                })
                .unwrap();
            let head = store.journal_head().unwrap();
            assert!(acknowledge(&store, &ack).is_err(), "refused={refused}");
            assert_eq!(
                store
                    .read(|tx| Ok((
                        tx.scan_after(Table::Outbox, 1, None, 4096)?,
                        tx.scan_after(Table::Checkpoints, 1, None, 4096)?
                    )))
                    .unwrap(),
                before
            );
            assert_eq!(store.journal_head().unwrap(), head);
            drop(store);
            let store = open(&path);
            assert!(acknowledge(&store, &ack).is_err());
            assert!(begin_selected(&store, Some(local_id)).unwrap().is_none());
            store.write(|tx| f.alice.save(tx)).unwrap();
            assert!(acknowledge(&store, &ack).unwrap());
            assert!(!acknowledge(&store, &ack).unwrap());
            let entry = store
                .read(|tx| outbox().get(tx, local_id))
                .unwrap()
                .unwrap();
            assert!(entry.facts.iter().any(|fact| fact.kind
                == if refused {
                    DeliveryFactKind::Failed
                } else {
                    DeliveryFactKind::ServerAccepted
                }));
        }
    }

    #[tokio::test]
    async fn direct_reply_cannot_change_intent_after_account_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("direct-owner.redb");
        let store = open(&path);
        let account = AccountRecord {
            generation: store.generation(),
            signal_registration_id: Some(31),
            ..Default::default()
        };
        store.write(|tx| account.save(tx)).unwrap();
        let ticket = enqueue(&store);
        let (pending, _) = begin_selected(&store, Some(ticket)).unwrap().unwrap();
        let reply = Node::new("iq")
            .attr("id", pending.query_id.as_str())
            .attr("type", "error");
        let mut changed = account.clone();
        changed.signal_registration_id = Some(32);
        store.write(|tx| changed.save(tx)).unwrap();
        let before = store
            .read(|tx| tx.scan(Table::Checkpoints, 1, 10000))
            .unwrap();
        let original = store.read(|tx| outbox().get(tx, ticket)).unwrap();
        let head = store.journal_head().unwrap();
        assert!(
            pending
                .prepare(&store, &account, &reply, ConnectionEpoch(1))
                .await
                .is_err()
        );
        assert_eq!(
            store
                .read(|tx| tx.scan(Table::Checkpoints, 1, 10000))
                .unwrap(),
            before
        );
        assert_eq!(store.read(|tx| outbox().get(tx, ticket)).unwrap(), original);
        assert_eq!(store.journal_head().unwrap(), head);
        drop(store);
        let reopened = open(&path);
        assert_eq!(
            reopened.read(|tx| outbox().get(tx, ticket)).unwrap(),
            original
        );
    }

    #[tokio::test]
    async fn signed_outgoing_replacement_is_explicit_atomic_and_never_replayed() {
        use crate::{
            model::ids::EventCursor,
            registration::request::IdentityChangePolicy,
            session::{KeyMaterial, RegistrationStatus, SignalIdentityKey},
            store::ConsumerId,
        };
        use wacore_libsignal::protocol::{
            DeviceId, GenericSignedPreKey, IdentityKeyPair, KeyPair, PreKeyBundle,
            SignedPreKeyRecord,
        };
        for scenario in 0..6 {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("outgoing-policy.redb");
            let store = open(&path);
            let id = enqueue(&store);
            let peer = Jid::parse("15555550100@s.whatsapp.net").unwrap();
            let sender = Jid::parse("15555550199@s.whatsapp.net").unwrap();
            let key = format!("comparison-direct:{peer}");
            let mut rng = rand::rng();
            let local = IdentityKeyPair::generate(&mut rng);
            let old = IdentityKeyPair::generate(&mut rng);
            let new = IdentityKeyPair::generate(&mut rng);
            let signed = KeyPair::generate(&mut rng);
            let account_for = |identity: &IdentityKeyPair, registration| AccountRecord {
                registration: RegistrationStatus::Registered,
                signal_registration_id: Some(registration),
                signal_identity: Some(SignalIdentityKey(KeyMaterial {
                    public: identity.public_key().public_key_bytes().try_into().unwrap(),
                    private: *identity.private_key().serialize(),
                })),
                ..Default::default()
            };
            let mut account = account_for(&local, 31);
            account.own_jid = Some(if scenario == 3 {
                peer.clone()
            } else {
                sender.clone()
            });
            let old_signature = old
                .private_key()
                .calculate_signature(&signed.public_key.serialize(), &mut rng)
                .unwrap();
            let old_bundle = PreKeyBundle::new(
                42,
                DeviceId::new(0),
                None,
                7.into(),
                signed.public_key,
                old_signature.to_vec(),
                *old.identity_key(),
            )
            .unwrap();
            let previous = crate::signal::direct::prepare(
                &account,
                &peer,
                &old_bundle,
                None,
                None,
                "prior fixture",
            )
            .await
            .unwrap();
            store
                .write(|tx| {
                    tx.put_json(Table::PeerIdentities, key.as_bytes(), 1, &previous.identity)?;
                    tx.put_json(Table::SignalSessions, key.as_bytes(), 1, &*previous.session)?;
                    AccountRecord::save(&account, tx)?;
                    if scenario == 4 {
                        tx.put_json(
                            Table::Checkpoints,
                            b"login-identity",
                            1,
                            &serde_json::json!({"pn":peer.to_string()}),
                        )?;
                    }
                    Ok(())
                })
                .unwrap();
            let saved_account = store
                .read(|tx| tx.scan_after(Table::Account, 1, None, 256))
                .unwrap();
            let signature = new
                .private_key()
                .calculate_signature(&signed.public_key.serialize(), &mut rng)
                .unwrap();
            let (pending, _) = begin_selected(&store, Some(id)).unwrap().unwrap();
            let reply = Node::new("iq")
                .attr("type", "result")
                .attr("id", pending.query_id.as_str())
                .children(vec![Node::new("list").children(vec![
                    Node::new("user").attr("jid", peer.clone()).children(vec![
                        Node::new("registration").bytes(vec![0, 0, 0, 42]),
                        Node::new("type").bytes(vec![5]),
                        Node::new("identity").bytes(new.public_key().public_key_bytes().to_vec()),
                        Node::new("skey").children(vec![
                            Node::new("id").bytes(vec![0, 0, 7]),
                            Node::new("value").bytes(signed.public_key.public_key_bytes().to_vec()),
                            Node::new("signature").bytes(if scenario == 2 || scenario == 5 {
                                vec![0; 64]
                            } else {
                                signature.to_vec()
                            }),
                        ]),
                    ]),
                ])]);
            assert!(
                resume_identity_selected(
                    &store,
                    &account,
                    id,
                    ConnectionEpoch(1),
                    IdentityChangePolicy::ApkAuthenticated
                )
                .await
                .unwrap()
                .is_none(),
                "unanswered queries never resume"
            );
            let policy = if scenario == 1 || scenario == 5 {
                IdentityChangePolicy::Pinned
            } else {
                IdentityChangePolicy::ApkAuthenticated
            };
            let stanza = pending
                .prepare_with_policy(&store, &account, &reply, ConnectionEpoch(1), policy)
                .await
                .unwrap();
            let entry = store.read(|tx| outbox().get(tx, id)).unwrap().unwrap();
            assert_eq!(entry.local_id, id);
            assert_eq!(
                store
                    .read(|tx| tx.scan_after(Table::Account, 1, None, 256))
                    .unwrap(),
                saved_account
            );
            let events = store
                .read_events(&ConsumerId::new("fixture").unwrap(), EventCursor::START, 32)
                .unwrap();
            let changes = events
                .events
                .iter()
                .filter(|event| matches!(event.event, crate::sync::SyncEvent::IdentityChanged(_)))
                .count();
            let history = store
                .read(|tx| {
                    Ok(tx
                        .scan_after(Table::Checkpoints, 1, None, 256)?
                        .into_iter()
                        .filter(|(k, _)| k.starts_with(b"identity-history:"))
                        .collect::<Vec<_>>())
                })
                .unwrap();
            if scenario == 0 {
                let stanza = stanza.unwrap();
                let enc = stanza.child("enc").unwrap();
                assert_eq!(
                    enc.get_attr("type").and_then(|v| v.as_text()),
                    Some("pkmsg")
                );
                let crate::binary::NodeContent::Bytes(ciphertext) = &enc.content else {
                    panic!("ciphertext missing")
                };
                let signed_record = SignedPreKeyRecord::new(
                    7.into(),
                    wacore_libsignal::protocol::Timestamp::from_epoch_millis(0),
                    &signed,
                    &signature,
                );
                let decoded = crate::signal::direct::receive_prekey(
                    &account_for(&new, 42),
                    &sender,
                    (None, None),
                    &signed_record.serialize().unwrap(),
                    None,
                    ciphertext,
                )
                .await
                .unwrap();
                assert_eq!(
                    crate::signal::direct::payload_summary(&decoded.received.plaintext).unwrap(),
                    "protobuf fields=[1]"
                );
                assert_eq!(&*decoded.received.plaintext, b"\x0a\x0foffline fixture");
                assert_eq!(entry.progress, AttemptProgress::InFlight);
                assert_eq!(entry.attempts.len(), 1);
                assert!(entry.wire_id.is_some());
                assert!(
                    entry
                        .facts
                        .iter()
                        .any(|fact| fact.kind == DeliveryFactKind::DeliveryUnknown)
                );
                let versions =
                    super::super::send_versions::inspect(&store, entry.local_id).unwrap();
                assert!(versions.captured);
                assert_eq!(versions.users.len(), 1);
                assert_eq!(versions.users[0].at_send, Some(1));
                assert_eq!(versions.users[0].current, Some(1));
                assert_eq!(changes, 1);
                assert_eq!(history.len(), 1);
                let row: serde_json::Value = serde_json::from_slice(&history[0].1).unwrap();
                assert_eq!(row["authentication"], "signed_directory_bundle");
                assert_eq!(row["verification"], "unverified");
                assert_eq!(
                    serde_json::from_value::<Vec<u8>>(row["previous_identity"].clone()).unwrap(),
                    previous.identity
                );
                assert_eq!(
                    serde_json::from_value::<Vec<u8>>(row["previous_session"].clone()).unwrap(),
                    *previous.session
                );
                assert_eq!(
                    store
                        .read(|tx| tx.get_json::<Vec<u8>>(Table::PeerIdentities, key.as_bytes(), 1))
                        .unwrap(),
                    Some(new.identity_key().serialize().to_vec())
                );
                assert!(identity_suspended(&store).unwrap().is_empty());
                assert!(identity_suspension(&store, id).unwrap().is_none());
                // Drop the unsent stanza to model a crash after durable reserve,
                // before socket write. It stays unknown rather than replaying.
            } else {
                assert!(stanza.is_none());
                assert_eq!(entry.progress, AttemptProgress::Queued);
                assert!(entry.attempts.is_empty());
                assert_eq!(changes, 0);
                assert!(history.is_empty());
                assert!(
                    !super::super::send_versions::inspect(&store, entry.local_id)
                        .unwrap()
                        .captured
                );
                let suspension = identity_suspended(&store).unwrap();
                assert_eq!(suspension.len(), 1);
                assert_eq!(
                    identity_suspension(&store, id).unwrap(),
                    Some(suspension[0].clone())
                );
                assert_eq!(
                    suspension[0].reason,
                    if scenario == 2 {
                        "invalid_signed_bundle"
                    } else if scenario == 3 || scenario == 4 {
                        "own_identity_pinned"
                    } else {
                        "identity_changed"
                    }
                );
                assert_eq!(
                    store
                        .read(|tx| tx.get_json::<Vec<u8>>(Table::PeerIdentities, key.as_bytes(), 1))
                        .unwrap(),
                    Some(previous.identity.clone())
                );
                assert_eq!(
                    store
                        .read(|tx| tx.get_json::<Vec<u8>>(Table::SignalSessions, key.as_bytes(), 1))
                        .unwrap(),
                    Some((*previous.session).clone())
                );
            }
            if scenario == 5 {
                // Pinned policy records the mismatch before signature admission.
                // Enabling the policy must classify that original bad reply,
                // preserving first observation and never attempting a send.
                let before: serde_json::Value = store
                    .read(|tx| tx.get_json(Table::Checkpoints, query_key(id).as_bytes(), 1))
                    .unwrap()
                    .unwrap();
                assert!(
                    resume_identity_selected(
                        &store,
                        &account,
                        id,
                        ConnectionEpoch(2),
                        IdentityChangePolicy::ApkAuthenticated
                    )
                    .await
                    .unwrap()
                    .is_none()
                );
                assert_eq!(
                    identity_suspension(&store, id).unwrap().unwrap().reason,
                    "invalid_signed_bundle"
                );
                let after: serde_json::Value = store
                    .read(|tx| tx.get_json(Table::Checkpoints, query_key(id).as_bytes(), 1))
                    .unwrap()
                    .unwrap();
                assert_eq!(before["observed_at"], after["observed_at"]);
                assert_eq!(before["reply"], after["reply"]);
            }
            if scenario == 1 {
                assert!(
                    resume_identity_selected(
                        &store,
                        &account,
                        id,
                        ConnectionEpoch(2),
                        IdentityChangePolicy::Pinned
                    )
                    .await
                    .unwrap()
                    .is_none()
                );
                let newer = IdentityKeyPair::generate(&mut rng);
                store
                    .write(|tx| {
                        tx.put_json(
                            Table::PeerIdentities,
                            key.as_bytes(),
                            1,
                            &newer.identity_key().serialize().to_vec(),
                        )
                    })
                    .unwrap();
                let error = resume_identity_selected(
                    &store,
                    &account,
                    id,
                    ConnectionEpoch(2),
                    IdentityChangePolicy::ApkAuthenticated,
                )
                .await
                .err()
                .unwrap();
                assert!(
                    error
                        .to_string()
                        .contains("peer pin changed since saved directory reply")
                );
                assert_eq!(
                    store
                        .read(|tx| outbox().get(tx, id))
                        .unwrap()
                        .unwrap()
                        .progress,
                    AttemptProgress::Queued
                );
                // Restore fixture setup only; a real newer peer pin is preserved.
                store
                    .write(|tx| {
                        tx.put_json(Table::PeerIdentities, key.as_bytes(), 1, &previous.identity)
                    })
                    .unwrap();
                let resumed = resume_identity_selected(
                    &store,
                    &account,
                    id,
                    ConnectionEpoch(2),
                    IdentityChangePolicy::ApkAuthenticated,
                )
                .await
                .unwrap()
                .unwrap();
                assert_eq!(
                    resumed
                        .child("enc")
                        .unwrap()
                        .get_attr("type")
                        .and_then(|v| v.as_text()),
                    Some("pkmsg")
                );
                assert!(identity_suspended(&store).unwrap().is_empty());
                let row: serde_json::Value = store
                    .read(|tx| tx.get_json(Table::Checkpoints, query_key(id).as_bytes(), 1))
                    .unwrap()
                    .unwrap();
                assert_eq!(
                    row["query_id"].as_str(),
                    reply.get_attr("id").and_then(|v| v.as_text())
                );
                assert_eq!(row["status"], "answered");
                assert_eq!(
                    serde_json::from_value::<Vec<u8>>(row["reply"].clone()).unwrap(),
                    Encoder::new(TokenDictionary::comparison_2_26_37_71())
                        .encode(&reply)
                        .unwrap()
                );
                assert_eq!(
                    store
                        .read(|tx| outbox().get(tx, id))
                        .unwrap()
                        .unwrap()
                        .progress,
                    AttemptProgress::InFlight
                );
            } else {
                assert!(
                    resume_identity_selected(
                        &store,
                        &account,
                        id,
                        ConnectionEpoch(2),
                        IdentityChangePolicy::ApkAuthenticated
                    )
                    .await
                    .unwrap()
                    .is_none(),
                    "invalid, own-device and already in-flight rows cannot resume"
                );
            }
            let entry = store.read(|tx| outbox().get(tx, id)).unwrap().unwrap();
            drop(store);
            let store = open(&path);
            assert!(begin_selected(&store, Some(id)).unwrap().is_none());
            assert!(eligible(&store, 10).unwrap().is_empty());
            assert_eq!(
                store.read(|tx| outbox().get(tx, id)).unwrap().unwrap(),
                entry
            );
        }
    }

    #[tokio::test]
    async fn changed_bundle_suspends_without_advancing_or_replaying_after_restart() {
        use wacore_libsignal::protocol::{IdentityKeyPair, KeyPair};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("changed.redb");
        let store = open(&path);
        let id = enqueue(&store);
        let peer = Jid::parse("15555550100@s.whatsapp.net").unwrap();
        let key = format!("comparison-direct:{peer}");
        let mut rng = rand::rng();
        let old = IdentityKeyPair::generate(&mut rng);
        let new = IdentityKeyPair::generate(&mut rng);
        let signed = KeyPair::generate(&mut rng);
        let signature = new
            .private_key()
            .calculate_signature(&signed.public_key.serialize(), &mut rng)
            .unwrap();
        let pin = old.identity_key().serialize().to_vec();
        // A changed bundle must be stopped before deserializing/using even a
        // stale session. Valid ratchet reuse is covered in signal::direct.
        let session = vec![1, 2, 3];
        store
            .write(|tx| {
                tx.put_json(Table::PeerIdentities, key.as_bytes(), 1, &pin)?;
                tx.put_json(Table::SignalSessions, key.as_bytes(), 1, &session)
            })
            .unwrap();
        let (pending, _) = begin_selected(&store, Some(id)).unwrap().unwrap();
        let response = Node::new("iq")
            .attr("type", "result")
            .attr("id", pending.query_id.as_str())
            .children(vec![Node::new("list").children(vec![
                Node::new("user").attr("jid", peer).children(vec![
                    Node::new("registration").bytes(vec![0, 0, 0, 9]),
                    Node::new("type").bytes(vec![5]),
                    Node::new("identity").bytes(new.public_key().public_key_bytes().to_vec()),
                    Node::new("skey").children(vec![
                        Node::new("id").bytes(vec![0, 0, 7]),
                        Node::new("value").bytes(signed.public_key.public_key_bytes().to_vec()),
                        Node::new("signature").bytes(signature.to_vec()),
                    ]),
                ]),
            ])]);
        assert!(
            pending
                .prepare(
                    &store,
                    &AccountRecord::default(),
                    &response,
                    ConnectionEpoch(1)
                )
                .await
                .unwrap()
                .is_none()
        );
        let entry = store.read(|tx| outbox().get(tx, id)).unwrap().unwrap();
        assert_eq!(entry.progress, AttemptProgress::Queued);
        assert!(entry.attempts.is_empty());
        assert!(entry.wire_id.is_none());
        store
            .read(|tx| {
                assert_eq!(
                    tx.get_json::<Vec<u8>>(Table::PeerIdentities, key.as_bytes(), 1)?,
                    Some(pin)
                );
                assert_eq!(
                    tx.get_json::<Vec<u8>>(Table::SignalSessions, key.as_bytes(), 1)?,
                    Some(session)
                );
                let row: serde_json::Value = tx
                    .get_json(Table::Checkpoints, query_key(id).as_bytes(), 1)?
                    .unwrap();
                assert_eq!(row["status"], "identity_changed");
                let reply: Vec<u8> = serde_json::from_value(row["reply"].clone()).unwrap();
                assert_eq!(
                    reply,
                    Encoder::new(TokenDictionary::comparison_2_26_37_71()).encode(&response)?
                );
                Ok(())
            })
            .unwrap();
        let rows = identity_suspended(&store).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].local_id, id);
        assert_eq!(rows[0].peer_ticket.len(), 64);
        drop(store);
        let store = open(&path);
        assert_eq!(identity_suspended(&store).unwrap(), rows);
        assert!(begin_selected(&store, Some(id)).unwrap().is_none());
        assert!(eligible(&store, 10).unwrap().is_empty());
        store.write(|tx| outbox().cancel(tx, id)).unwrap();
        assert!(identity_suspended(&store).unwrap().is_empty());
    }

    #[tokio::test]
    async fn malformed_pq_key_reply_suspends_without_classic_send_or_key_changes() {
        use wacore_libsignal::protocol::{IdentityKeyPair, KeyPair};
        for populated in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("pq.redb");
            let store = open(&path);
            let id = enqueue(&store);
            let peer = Jid::parse("15555550100@s.whatsapp.net").unwrap();
            let identity = IdentityKeyPair::generate(&mut rand::rng());
            let signed = KeyPair::generate(&mut rand::rng());
            let signature = identity
                .private_key()
                .calculate_signature(&signed.public_key.serialize(), &mut rand::rng())
                .unwrap();
            let key = format!("comparison-direct:{peer}");
            store
                .write(|tx| {
                    tx.put_json(
                        Table::PeerIdentities,
                        key.as_bytes(),
                        1,
                        &identity.identity_key().serialize().to_vec(),
                    )?;
                    tx.put_json(Table::SignalSessions, key.as_bytes(), 1, &vec![1u8, 2, 3])
                })
                .unwrap();
            let (pending, _) = begin_selected(&store, Some(id)).unwrap().unwrap();
            let pq = if populated {
                Node::new("pqkey").children(vec![
                    Node::new("id").bytes(vec![0, 0, 8]),
                    Node::new("value").bytes(vec![8; 1569]),
                    Node::new("signature").bytes(vec![0; 64]),
                ])
            } else {
                Node::new("pqkey")
            };
            let reply = Node::new("iq")
                .attr("type", "result")
                .attr("id", pending.query_id.as_str())
                .children(vec![Node::new("list").children(vec![
                    Node::new("user").attr("jid", peer).children(vec![
                            Node::new("registration").bytes(vec![0, 0, 0, 9]),
                            Node::new("identity")
                                .bytes(identity.public_key().public_key_bytes().to_vec()),
                            Node::new("skey").children(vec![
                                Node::new("id").bytes(vec![0, 0, 7]),
                                Node::new("value")
                                    .bytes(signed.public_key.public_key_bytes().to_vec()),
                                Node::new("signature").bytes(signature.to_vec()),
                            ]),
                            pq,
                        ]),
                ])]);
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
            // Unusable PQ material suspends this intent with a durable reason
            // (no classic fallback, no session/pin/outbox change, not resumable)
            // instead of failing the whole connection.
            assert!(
                pending
                    .prepare(
                        &store,
                        &AccountRecord::default(),
                        &reply,
                        ConnectionEpoch(1),
                    )
                    .await
                    .unwrap()
                    .is_none()
            );
            let after = snapshot();
            for (index, table) in Table::ALL.iter().enumerate() {
                if *table != Table::Checkpoints {
                    assert_eq!(after[index], before[index], "{table:?}");
                }
            }
            assert_eq!(store.journal_head().unwrap(), head);
            drop(store);
            let store = open(&path);
            assert_eq!(
                store
                    .read(|tx| Table::ALL
                        .iter()
                        .map(|t| tx.scan(*t, 1, 100))
                        .collect::<Result<Vec<_>>>())
                    .unwrap(),
                after
            );
            assert_eq!(
                identity_suspension(&store, id).unwrap().unwrap().reason,
                "invalid_hybrid_bundle"
            );
            assert!(begin_selected(&store, Some(id)).unwrap().is_none());
        }
    }
    /// The four cases are the native 37.71 11x.A01 fromMe/keep branch,
    /// not a prediction from whether the encrypted add-on is sent by us.
    #[test]
    fn keep_edit_attribute_follows_original_ownership_and_preserves_envelope() {
        use crate::model::{
            ids::ChatId,
            message::{Direction, MessageKey, MessageRef},
        };
        let peer = Jid::parse("15555550100@s.whatsapp.net").unwrap();
        for (direction, keep, expected_edit) in [
            (Direction::Incoming, true, None),
            (Direction::Incoming, false, None),
            (Direction::Outgoing, true, None),
            (Direction::Outgoing, false, Some("7")),
        ] {
            let original = Node::new("message")
                .attr("to", peer.clone())
                .attr("id", "KEEP-INTENT")
                .attr("type", "text")
                .children(vec![
                    Node::new("enc").attr("type", "msg").bytes(vec![1, 2, 3]),
                ]);
            let content = MessageContent::KeepInChat {
                target: MessageRef {
                    key: MessageKey {
                        chat: ChatId::from_jid(&peer).unwrap(),
                        sender: None,
                        direction,
                        id: MessageId::new("ORIGINAL").unwrap(),
                    },
                },
                keep,
            };
            let MessageContent::KeepInChat { target, .. } = &content else {
                unreachable!()
            };
            let protobuf = super::super::chat_settings::keep_payload(&peer, target, keep, 0);
            let decoded = super::super::chat_settings::decode_keep(&protobuf).unwrap();
            // Direct references have no parent-store ownership lookup: the
            // protobuf and metadata must share the same supplied fromMe bit.
            assert_eq!(decoded.target_from_sender, direction == Direction::Outgoing);
            assert_eq!(decoded.keep, keep);
            let encoded = with_edit_attribute(original.clone(), &content);
            assert_eq!(
                encoded.get_attr("edit").and_then(|v| v.as_text()),
                expected_edit
            );
            assert_eq!(
                encoded.get_attr("edit").is_some(),
                decoded.target_from_sender && !decoded.keep
            );
            assert_eq!(encoded.child("enc"), original.child("enc"));
            for name in ["to", "id", "type"] {
                assert_eq!(encoded.get_attr(name), original.get_attr(name));
            }
        }
    }

    #[test]
    fn eligible_spans_namespaces_and_excludes_reserved_or_cancelled_intents() {
        let dir = tempfile::tempdir().unwrap();
        let store = open(&dir.path().join("eligible.redb"));
        let first = enqueue(&store);
        let request = |id: &str| SendRequest {
            client_request_id: ClientRequestId::new(id).unwrap(),
            chat: ChatId::from_jid(&Jid::parse("15555550100@s.whatsapp.net").unwrap()).unwrap(),
            content: MessageContent::Text {
                body: "offline fixture".into(),
                quoted: None,
                style: Default::default(),
            },
        };
        let other_namespace = Outbox::new("default", Limits::default());
        let second = store
            .write(|tx| {
                Ok(other_namespace
                    .enqueue(tx, &request("public-client"))?
                    .0
                    .local_id)
            })
            .unwrap();
        // Wall-clock enqueues can share a millisecond; production deliberately
        // breaks those ties by local ID. Give this accept-order fixture distinct
        // timestamps instead of depending on scheduler/storage speed.
        store
            .write(|tx| {
                for (id, accepted_at) in [(first, Timestamp(1000)), (second, Timestamp(2000))] {
                    let mut entry = outbox().get_mut(tx, id)?.unwrap();
                    entry.accepted_at = accepted_at;
                    tx.put_json(Table::Outbox, &id.0, 1, &entry)?;
                }
                Ok(())
            })
            .unwrap();
        let cancelled = store
            .write(|tx| {
                let id = other_namespace
                    .enqueue(tx, &request("cancelled"))?
                    .0
                    .local_id;
                other_namespace.cancel(tx, id)?;
                Ok(id)
            })
            .unwrap();
        let ids =
            |entries: Vec<OutboxEntry>| entries.into_iter().map(|e| e.local_id).collect::<Vec<_>>();
        assert_eq!(ids(eligible(&store, 10).unwrap()), vec![first, second]);
        assert_eq!(ids(eligible(&store, 1).unwrap()), vec![first]);
        assert!(eligible(&store, 0).unwrap().is_empty());
        // Reserving the first key query removes it without touching the other.
        assert!(begin_selected(&store, Some(first)).unwrap().is_some());
        assert_eq!(ids(eligible(&store, 10).unwrap()), vec![second]);
        assert!(!ids(eligible(&store, 10).unwrap()).contains(&cancelled));
        assert_eq!(
            store
                .read(|tx| outbox().get(tx, second))
                .unwrap()
                .unwrap()
                .progress,
            AttemptProgress::Queued,
            "listing is read-only"
        );
    }
    #[test]
    fn reactions_are_eligible_for_their_own_chat_only() {
        use crate::model::message::{Direction, MessageKey, MessageRef};
        let dir = tempfile::tempdir().unwrap();
        let store = open(&dir.path().join("reaction-outbox.redb"));
        let peer = Jid::parse("15555550100@s.whatsapp.net").unwrap();
        let other = Jid::parse("15555550101@s.whatsapp.net").unwrap();
        let reaction = |chat: &Jid, target_chat: &Jid, request: &str| SendRequest {
            client_request_id: ClientRequestId::new(request).unwrap(),
            chat: ChatId::from_jid(chat).unwrap(),
            content: MessageContent::Reaction {
                target: MessageRef {
                    key: MessageKey {
                        chat: ChatId::from_jid(target_chat).unwrap(),
                        sender: None,
                        direction: Direction::Outgoing,
                        id: MessageId::new("ABCDEF0123456789ABCDEF0123456789").unwrap(),
                    },
                },
                emoji: Some("👍".into()),
            },
        };
        // The outbox refuses a cross-chat target before anything is queued.
        assert!(
            store
                .write(|tx| outbox().enqueue(tx, &reaction(&peer, &other, "bad")))
                .is_err()
        );
        let id = store
            .write(|tx| {
                Ok(outbox()
                    .enqueue(tx, &reaction(&peer, &peer, "good"))?
                    .0
                    .local_id)
            })
            .unwrap();
        let (pending, query) = begin_selected(&store, Some(id)).unwrap().unwrap();
        assert_eq!(
            query.get_attr("xmlns").and_then(|v| v.as_text()),
            Some("encrypt")
        );
        assert!(
            pending.matches(
                &Node::new("iq")
                    .attr("id", pending.query_id.as_str())
                    .attr("type", "result")
            )
        );
        assert!(
            store
                .read(|tx| tx.get(Table::Checkpoints, query_key(id).as_bytes(), 1))
                .unwrap()
                .is_some(),
            "key query reserved for the reaction"
        );
        let typed = super::super::messaging::direct_typed(&peer, "ID1", "msg", vec![1], "reaction")
            .unwrap();
        assert_eq!(
            typed.get_attr("type").and_then(|v| v.as_text()),
            Some("reaction")
        );
        let meta = typed
            .child_nodes()
            .iter()
            .find(|c| c.description == "meta")
            .unwrap();
        assert_eq!(
            meta.get_attr("content_type").and_then(|v| v.as_text()),
            Some("add_on")
        );
        let plain =
            super::super::messaging::direct_typed(&peer, "ID1", "msg", vec![1], "text").unwrap();
        assert!(plain.child_nodes().iter().all(|c| c.description != "meta"));
        assert!(
            super::super::messaging::direct_typed(&peer, "ID1", "msg", vec![1], "sticker").is_err()
        );
        // Polls and votes are eligible for their own chat; the envelope names the kind.
        let poll = SendRequest {
            client_request_id: ClientRequestId::new("poll").unwrap(),
            chat: ChatId::from_jid(&peer).unwrap(),
            content: MessageContent::Poll {
                name: "Q".into(),
                options: vec!["a".into(), "b".into()],
                selectable_count: 1,
            },
        };
        let poll_id = store
            .write(|tx| Ok(outbox().enqueue(tx, &poll)?.0.local_id))
            .unwrap();
        assert!(begin_selected(&store, Some(poll_id)).unwrap().is_some());
        let envelope =
            super::super::messaging::poll_envelope(&peer, "ID2", "msg", vec![1], "vote").unwrap();
        assert_eq!(
            envelope.get_attr("type").and_then(|v| v.as_text()),
            Some("poll")
        );
        let meta = envelope
            .child_nodes()
            .iter()
            .find(|c| c.description == "meta")
            .unwrap();
        assert_eq!(
            meta.get_attr("polltype").and_then(|v| v.as_text()),
            Some("vote")
        );
        assert!(
            super::super::messaging::poll_envelope(&peer, "ID2", "msg", vec![1], "quiz").is_err()
        );
        let bad_poll = SendRequest {
            client_request_id: ClientRequestId::new("bad-poll").unwrap(),
            chat: ChatId::from_jid(&peer).unwrap(),
            content: MessageContent::Poll {
                name: "Q".into(),
                options: vec!["a".into()],
                selectable_count: 0,
            },
        };
        assert!(store.write(|tx| outbox().enqueue(tx, &bad_poll)).is_err());
    }
    #[tokio::test]
    async fn oversized_text_fails_before_query_and_uploaded_media_uses_one_reservation() {
        let dir = tempfile::tempdir().unwrap();
        let store = open(&dir.path().join("media-outbox.redb"));
        let id = enqueue(&store);
        store
            .write(|tx| {
                let mut entry = outbox().get_mut(tx, id)?.unwrap();
                entry.intent.content = MessageContent::Text {
                    body: "x".repeat(4097),
                    quoted: None,
                    style: Default::default(),
                };
                tx.put_json(Table::Outbox, &id.0, 1, &entry)
            })
            .unwrap();
        assert!(begin_selected(&store, Some(id)).unwrap().is_none());
        assert!(
            store
                .read(|tx| tx.get(Table::Checkpoints, query_key(id).as_bytes(), 1))
                .unwrap()
                .is_none()
        );
        assert_eq!(
            store
                .read(|tx| outbox().get(tx, id))
                .unwrap()
                .unwrap()
                .progress,
            AttemptProgress::Failed
        );
        let peer = Jid::parse("15555550100@s.whatsapp.net").unwrap();
        let request_id = ClientRequestId::new("uploaded-media").unwrap();
        store.write(|tx| tx.put_json(Table::Checkpoints, b"message:uploaded-media:upload", 1,
            &serde_json::json!({"status":"uploaded","to":peer.user,"hash":"synthetic","protobuf":[26,0]}))).unwrap();
        let reference =
            super::super::outgoing_media::reference(&store, &request_id, &peer).unwrap();
        let media_id = store
            .write(|tx| {
                Ok(outbox()
                    .enqueue(
                        tx,
                        &SendRequest {
                            client_request_id: request_id,
                            chat: ChatId::from_jid(&peer)?,
                            content: MessageContent::Media {
                                reference,
                                caption: None,
                                file_name: None,
                                quoted: None,
                            },
                        },
                    )?
                    .0
                    .local_id)
            })
            .unwrap();
        assert!(begin_selected(&store, Some(media_id)).unwrap().is_some());
        assert!(begin_selected(&store, Some(media_id)).unwrap().is_none());
    }

    #[tokio::test]
    async fn quoted_uploaded_media_carries_the_reply_context_to_the_peer() {
        use crate::{
            model::{
                ids::{DeviceAddress, MessageId},
                message::{Direction, MessageKey, MessageRef},
            },
            registration::request::IdentityChangePolicy,
            session::{KeyMaterial, RegistrationStatus, SignalIdentityKey},
        };
        use wacore_libsignal::protocol::{
            GenericSignedPreKey, IdentityKeyPair, KeyPair, SignedPreKeyRecord,
        };
        // quotedMessage decoding for the assertion only: Message.imageMessage=3,
        // ImageMessage.contextInfo=17, ContextInfo.quotedMessage=3.
        #[derive(Clone, PartialEq, prost::Message)]
        struct Outer {
            #[prost(message, optional, tag = "3")]
            image: Option<Inner>,
        }
        #[derive(Clone, PartialEq, prost::Message)]
        struct Inner {
            #[prost(string, optional, tag = "1")]
            url: Option<String>,
            #[prost(message, optional, tag = "17")]
            context: Option<Ctx>,
        }
        #[derive(Clone, PartialEq, prost::Message)]
        struct Ctx {
            #[prost(bytes = "vec", optional, tag = "3")]
            quoted: Option<Vec<u8>>,
        }
        let peer = Jid::parse("15555550100@s.whatsapp.net").unwrap();
        let own = Jid::parse("15555550199@s.whatsapp.net").unwrap();
        for direction in [Direction::Incoming, Direction::Outgoing] {
            let dir = tempfile::tempdir().unwrap();
            let store = open(&dir.path().join("quoted-media.redb"));
            let mut rng = rand::rng();
            let local = IdentityKeyPair::generate(&mut rng);
            let remote = IdentityKeyPair::generate(&mut rng);
            let signed = KeyPair::generate(&mut rng);
            let account_for = |identity: &IdentityKeyPair, registration| AccountRecord {
                registration: RegistrationStatus::Registered,
                signal_registration_id: Some(registration),
                signal_identity: Some(SignalIdentityKey(KeyMaterial {
                    public: identity.public_key().public_key_bytes().try_into().unwrap(),
                    private: *identity.private_key().serialize(),
                })),
                ..Default::default()
            };
            let mut account = account_for(&local, 31);
            account.own_jid = Some(own.clone());
            // The parent: an authenticated incoming text, or our own text intent.
            let parent_text: &[u8] = b"\x0a\x06parent";
            let parent = if direction == Direction::Incoming {
                store
                    .write(|tx| {
                        AccountRecord::save(&account, tx)?;
                        tx.put_json(
                            Table::Checkpoints,
                            format!("received:{peer}:PARENT").as_bytes(),
                            1,
                            &serde_json::json!({"status":"decrypted","protobuf":parent_text}),
                        )
                    })
                    .unwrap();
                MessageId::new("PARENT").unwrap()
            } else {
                let wire = MessageId::new("OWN-PARENT").unwrap();
                store
                    .write(|tx| {
                        AccountRecord::save(&account, tx)?;
                        let ticket = outbox().enqueue(
                            tx,
                            &SendRequest {
                                client_request_id: ClientRequestId::new("own-parent")?,
                                chat: ChatId::from_jid(&peer)?,
                                content: MessageContent::Text {
                                    body: "parent".into(),
                                    quoted: None,
                                    style: Default::default(),
                                },
                            },
                        )?;
                        let mut entry = outbox().get_mut(tx, ticket.0.local_id)?.unwrap();
                        entry.wire_id = Some(wire.clone());
                        entry.progress = AttemptProgress::Failed;
                        tx.put_json(Table::Outbox, &entry.local_id.0, 1, &entry)
                    })
                    .unwrap();
                wire
            };
            let request_id = ClientRequestId::new("quoted-media").unwrap();
            store
                .write(|tx| {
                    tx.put_json(
                        Table::Checkpoints,
                        b"message:quoted-media:upload",
                        1,
                        &serde_json::json!({"status":"uploaded","to":peer.user,"hash":"synthetic",
                            "protobuf":[26, 3, 10, 1, 97]}),
                    )
                })
                .unwrap();
            let reference =
                super::super::outgoing_media::reference(&store, &request_id, &peer).unwrap();
            let target = MessageRef {
                key: MessageKey {
                    chat: ChatId::from_jid(&peer).unwrap(),
                    sender: (direction == Direction::Incoming)
                        .then(|| DeviceAddress::from_jid(&peer).unwrap()),
                    direction,
                    id: parent.clone(),
                },
            };
            let id = store
                .write(|tx| {
                    Ok(outbox()
                        .enqueue(
                            tx,
                            &SendRequest {
                                client_request_id: request_id.clone(),
                                chat: ChatId::from_jid(&peer)?,
                                content: MessageContent::Media {
                                    reference: reference.clone(),
                                    caption: None,
                                    file_name: None,
                                    quoted: Some(target.clone()),
                                },
                            },
                        )?
                        .0
                        .local_id)
                })
                .unwrap();
            let (pending, _) = begin_selected(&store, Some(id)).unwrap().unwrap();
            let signature = remote
                .private_key()
                .calculate_signature(&signed.public_key.serialize(), &mut rng)
                .unwrap();
            let reply = Node::new("iq")
                .attr("type", "result")
                .attr("id", pending.query_id.as_str())
                .children(vec![Node::new("list").children(vec![
                    Node::new("user").attr("jid", peer.clone()).children(vec![
                        Node::new("registration").bytes(vec![0, 0, 0, 42]),
                        Node::new("type").bytes(vec![5]),
                        Node::new("identity")
                            .bytes(remote.public_key().public_key_bytes().to_vec()),
                        Node::new("skey").children(vec![
                            Node::new("id").bytes(vec![0, 0, 7]),
                            Node::new("value").bytes(signed.public_key.public_key_bytes().to_vec()),
                            Node::new("signature").bytes(signature.to_vec()),
                        ]),
                    ]),
                ])]);
            let stanza = pending
                .prepare_with_policy(
                    &store,
                    &account,
                    &reply,
                    ConnectionEpoch(1),
                    IdentityChangePolicy::Pinned,
                )
                .await
                .unwrap()
                .expect("quoted media is sendable");
            let enc = stanza.child("enc").unwrap();
            assert_eq!(
                enc.get_attr("mediatype").and_then(|v| v.as_text()),
                Some("image")
            );
            let crate::binary::NodeContent::Bytes(ciphertext) = &enc.content else {
                panic!("ciphertext missing")
            };
            let signed_record = SignedPreKeyRecord::new(
                7.into(),
                wacore_libsignal::protocol::Timestamp::from_epoch_millis(0),
                &signed,
                &signature,
            );
            let decoded = crate::signal::direct::receive_prekey(
                &account_for(&remote, 42),
                &own,
                (None, None),
                &signed_record.serialize().unwrap(),
                None,
                ciphertext,
            )
            .await
            .unwrap();
            let plaintext = &decoded.received.plaintext;
            // The receive-side parser (from the APK descriptors) finds the quote.
            let participant = if direction == Direction::Incoming {
                &peer
            } else {
                &own
            };
            assert_eq!(
                super::super::media::quote_context(plaintext).unwrap(),
                Some((parent.as_str().to_owned(), Some(participant.to_string())))
            );
            let image = <Outer as prost::Message>::decode(plaintext.as_slice())
                .unwrap()
                .image
                .unwrap();
            assert_eq!(image.url.as_deref(), Some("a"));
            assert_eq!(
                image.context.unwrap().quoted.unwrap(),
                if direction == Direction::Incoming {
                    parent_text.to_vec()
                } else {
                    super::super::quotes::conversation("parent")
                }
            );
        }
    }

    #[tokio::test]
    async fn unbuildable_quotes_fail_locally_before_any_query() {
        use crate::model::{
            ids::{DeviceAddress, MessageId},
            message::{Direction, MessageKey, MessageRef},
        };
        let peer = Jid::parse("15555550100@s.whatsapp.net").unwrap();
        let other = Jid::parse("15555550101@s.whatsapp.net").unwrap();
        let account = AccountRecord {
            own_jid: Some(Jid::parse("15555550199@s.whatsapp.net").unwrap()),
            ..Default::default()
        };
        let incoming = |id: &str| MessageRef {
            key: MessageKey {
                chat: ChatId::from_jid(&peer).unwrap(),
                sender: Some(DeviceAddress::from_jid(&peer).unwrap()),
                direction: Direction::Incoming,
                id: MessageId::new(id).unwrap(),
            },
        };
        // (case, upload protobuf or None for a text reply, target, sendable)
        for (case, upload, target, sendable) in [
            ("control", Some(vec![26u8, 0]), incoming("PARENT"), true),
            // A view-once wrapper (Message field 55) has no traced quote placement.
            (
                "view_once",
                Some(vec![0xba, 0x03, 0x00]),
                incoming("PARENT"),
                false,
            ),
            // The copied parent would push the payload past the 32 KiB bound.
            ("oversized", Some(vec![26, 0]), incoming("LARGE"), false),
            // Our own parent's wire ID belongs to an intent in another chat.
            (
                "foreign_parent",
                None,
                MessageRef {
                    key: MessageKey {
                        chat: ChatId::from_jid(&peer).unwrap(),
                        sender: None,
                        direction: Direction::Outgoing,
                        id: MessageId::new("FOREIGN-WIRE").unwrap(),
                    },
                },
                false,
            ),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let store = open(&dir.path().join("unbuildable-quote.redb"));
            let large = super::super::quotes::conversation(&"x".repeat(33_000));
            store
                .write(|tx| {
                    AccountRecord::save(&account, tx)?;
                    tx.put_json(
                        Table::Checkpoints,
                        format!("received:{peer}:PARENT").as_bytes(),
                        1,
                        &serde_json::json!({"status":"decrypted","protobuf":b"\x0a\x01p"}),
                    )?;
                    tx.put_json(
                        Table::Checkpoints,
                        format!("received:{peer}:LARGE").as_bytes(),
                        1,
                        &serde_json::json!({"status":"decrypted","protobuf":large}),
                    )?;
                    let foreign = outbox().enqueue(
                        tx,
                        &SendRequest {
                            client_request_id: ClientRequestId::new("foreign")?,
                            chat: ChatId::from_jid(&other)?,
                            content: MessageContent::Text {
                                body: "elsewhere".into(),
                                quoted: None,
                                style: Default::default(),
                            },
                        },
                    )?;
                    let mut entry = outbox().get_mut(tx, foreign.0.local_id)?.unwrap();
                    entry.wire_id = Some(MessageId::new("FOREIGN-WIRE")?);
                    entry.progress = AttemptProgress::Failed;
                    tx.put_json(Table::Outbox, &entry.local_id.0, 1, &entry)
                })
                .unwrap();
            let request_id = ClientRequestId::new(format!("quote-{case}")).unwrap();
            let content = match upload {
                Some(protobuf) => {
                    store
                        .write(|tx| {
                            tx.put_json(
                                Table::Checkpoints,
                                format!("message:quote-{case}:upload").as_bytes(),
                                1,
                                &serde_json::json!({"status":"uploaded","to":peer.user,
                                    "hash":"synthetic","protobuf":protobuf}),
                            )
                        })
                        .unwrap();
                    MessageContent::Media {
                        reference: super::super::outgoing_media::reference(
                            &store,
                            &request_id,
                            &peer,
                        )
                        .unwrap(),
                        caption: None,
                        file_name: None,
                        quoted: Some(target),
                    }
                }
                None => MessageContent::Text {
                    body: "reply".into(),
                    quoted: Some(target),
                    style: Default::default(),
                },
            };
            let id = store
                .write(|tx| {
                    Ok(outbox()
                        .enqueue(
                            tx,
                            &SendRequest {
                                client_request_id: request_id.clone(),
                                chat: ChatId::from_jid(&peer)?,
                                content,
                            },
                        )?
                        .0
                        .local_id)
                })
                .unwrap();
            assert_eq!(
                begin_selected(&store, Some(id)).unwrap().is_some(),
                sendable,
                "{case}"
            );
            let reserved = store
                .read(|tx| tx.get(Table::Checkpoints, query_key(id).as_bytes(), 1))
                .unwrap()
                .is_some();
            assert_eq!(reserved, sendable, "{case}");
            let progress = store
                .read(|tx| outbox().get(tx, id))
                .unwrap()
                .unwrap()
                .progress;
            if !sendable {
                assert_eq!(progress, AttemptProgress::Failed, "{case}");
            }
        }
    }

    #[tokio::test]
    async fn non_reply_iqs_cannot_fail_direct_intents_or_release_queries() {
        for kind in [
            None,
            Some("get"),
            Some("set"),
            Some("RESULT"),
            Some("unexpected"),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("direct-nonreply.redb");
            let store = open(&path);
            let id = enqueue(&store);
            let (pending, _) = begin(&store).unwrap().unwrap();
            let snapshot = |store: &ProtocolStore| {
                store
                    .read(|tx| {
                        Ok((
                            tx.scan(Table::Outbox, 1, 10000)?,
                            tx.scan(Table::Checkpoints, 1, 10000)?,
                            tx.scan(Table::SignalSessions, 1, 10000)?,
                        ))
                    })
                    .unwrap()
            };
            let before = snapshot(&store);
            let mut node = Node::new("iq")
                .attr("id", pending.query_id.as_str())
                .children(vec![Node::new("error").attr("code", "503")]);
            if let Some(kind) = kind {
                node = node.attr("type", kind);
            }
            assert!(!pending.matches(&node));
            let fixture = super::super::group_fanout::tests::fixture();
            assert!(
                pending
                    .prepare(&store, &fixture.alice, &node, ConnectionEpoch(1))
                    .await
                    .is_err()
            );
            assert_eq!(snapshot(&store), before);
            assert!(begin_selected(&store, Some(id)).unwrap().is_none());
            drop(store);
            let store = open(&path);
            assert_eq!(snapshot(&store), before);
            assert!(begin_selected(&store, Some(id)).unwrap().is_none());
        }
    }

    #[test]
    fn lost_direct_query_checkpoint_remains_held_after_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lost-direct-query.redb");
        let store = open(&path);
        let id = enqueue(&store);
        let (_pending, _query) = begin(&store).unwrap().unwrap();
        store
            .write(|tx| {
                tx.delete(Table::Checkpoints, query_key(id).as_bytes())?;
                Ok(())
            })
            .unwrap();
        let snapshot = |store: &ProtocolStore| {
            store
                .read(|tx| {
                    Table::ALL
                        .into_iter()
                        .map(|t| tx.scan(t, 1, 10000))
                        .collect::<Result<Vec<_>>>()
                })
                .unwrap()
        };
        let before = snapshot(&store);
        let head = store.journal_head().unwrap();
        assert!(
            eligible(&store, 16).unwrap().is_empty(),
            "lost query must not become eligible"
        );
        assert!(begin_selected(&store, Some(id)).unwrap().is_none());
        assert!(begin(&store).unwrap().is_none());
        assert!(identity_suspension(&store, id).is_err());
        assert!(identity_suspended(&store).is_err());
        assert_eq!(snapshot(&store), before);
        assert_eq!(store.journal_head().unwrap(), head);
        drop(store);
        let store = open(&path);
        assert!(eligible(&store, 16).unwrap().is_empty());
        assert!(begin_selected(&store, Some(id)).unwrap().is_none());
        assert!(identity_suspension(&store, id).is_err());
        assert!(identity_suspended(&store).is_err());
        assert_eq!(snapshot(&store), before);
        assert_eq!(store.journal_head().unwrap(), head);
        let original = store.read(|tx| outbox().get(tx, id)).unwrap().unwrap();
        let mut other = original.intent.clone();
        other.client_request_id = ClientRequestId::new("unrelated-direct-query").unwrap();
        let other_id = store
            .write(|tx| Ok(outbox().enqueue(tx, &other)?.0.local_id))
            .unwrap();
        let available = eligible(&store, 16).unwrap();
        assert_eq!(available.len(), 1);
        assert_eq!(available[0].local_id, other_id);
        let (next, _) = begin(&store).unwrap().unwrap();
        assert_eq!(next.local_id, other_id);
        assert!(begin_selected(&store, Some(id)).unwrap().is_none());
        assert_eq!(
            store.read(|tx| outbox().get(tx, id)).unwrap().unwrap(),
            original
        );
        // Corrupt original proof remains a hold, never authority for a fresh query.
        store
            .write(|tx| {
                tx.put(
                    Table::Checkpoints,
                    query_reservation_key(id).as_bytes(),
                    1,
                    b"corrupt-fixture",
                )
            })
            .unwrap();
        let before = snapshot(&store);
        let head = store.journal_head().unwrap();
        assert!(eligible(&store, 16).unwrap().is_empty());
        assert!(begin_selected(&store, Some(id)).unwrap().is_none());
        assert!(identity_suspended(&store).is_err());
        assert!(identity_suspension(&store, id).is_err());
        assert_eq!(snapshot(&store), before);
        assert_eq!(store.journal_head().unwrap(), head);
    }

    #[tokio::test]
    async fn query_reservation_survives_restart_without_repeating_requests() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("outbox.redb");
        let store = open(&path);
        let local_id = enqueue(&store);
        let (pending, query) = begin(&store).unwrap().unwrap();
        assert_eq!(pending.local_id, local_id);
        assert!(
            pending.matches(
                &Node::new("iq")
                    .attr("id", query.get_attr("id").unwrap().as_text().unwrap())
                    .attr("type", "result")
            )
        );
        assert!(!pending.matches(&Node::new("iq").attr("id", "wrong")));
        assert!(begin(&store).unwrap().is_none());
        drop(store);
        let store = open(&path);
        assert!(begin(&store).unwrap().is_none());
        let entry = store
            .read(|tx| outbox().get(tx, local_id))
            .unwrap()
            .unwrap();
        assert!(entry.attempts.is_empty());
        assert!(entry.wire_id.is_none());
    }
    #[tokio::test]
    async fn selecting_one_ticket_never_reserves_other_queued_work() {
        let dir = tempfile::tempdir().unwrap();
        let store = open(&dir.path().join("selected.redb"));
        let first = enqueue(&store);
        let second = store
            .write(|tx| {
                Ok(outbox()
                    .enqueue(
                        tx,
                        &SendRequest {
                            client_request_id: ClientRequestId::new("second")?,
                            chat: ChatId::from_jid(&Jid::parse("15555550100@s.whatsapp.net")?)?,
                            content: MessageContent::Text {
                                body: "second fixture".into(),
                                quoted: None,
                                style: Default::default(),
                            },
                        },
                    )?
                    .0
                    .local_id)
            })
            .unwrap();
        assert_eq!(
            begin_selected(&store, Some(second))
                .unwrap()
                .unwrap()
                .0
                .local_id,
            second
        );
        assert!(begin_selected(&store, Some(second)).unwrap().is_none());
        let first_reservation: Option<serde_json::Value> = store
            .read(|tx| tx.get_json(Table::Checkpoints, query_key(first).as_bytes(), 1))
            .unwrap();
        assert!(first_reservation.is_none());
        assert_eq!(
            store
                .read(|tx| outbox().get(tx, first))
                .unwrap()
                .unwrap()
                .progress,
            AttemptProgress::Queued
        );
    }

    #[tokio::test]
    async fn reserved_queries_do_not_starve_later_work_after_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("reserved-history.redb");
        let store = open(&path);
        let initial = enqueue(&store);
        let template = store.read(|tx| outbox().get(tx, initial)).unwrap().unwrap();
        let last = LocalMessageId(299_u128.to_be_bytes());
        store
            .write(|tx| {
                tx.delete(Table::Outbox, &initial.0)?;
                for index in 0..300_u128 {
                    let mut entry = template.clone();
                    entry.local_id = LocalMessageId(index.to_be_bytes());
                    tx.put_json(Table::Outbox, &entry.local_id.0, 1, &entry)?;
                    if entry.local_id != last {
                        tx.put_json(
                            Table::Checkpoints,
                            query_key(entry.local_id).as_bytes(),
                            1,
                            &serde_json::json!({"status":"outcome_unknown"}),
                        )?;
                    }
                }
                Ok(())
            })
            .unwrap();
        drop(store);
        let store = open(&path);
        let (pending, _) = begin(&store).unwrap().unwrap();
        assert_eq!(pending.local_id, last);
        assert!(begin(&store).unwrap().is_none());
        let previous: serde_json::Value = store
            .read(|tx| {
                tx.get_json(
                    Table::Checkpoints,
                    query_key(LocalMessageId(0_u128.to_be_bytes())).as_bytes(),
                    1,
                )
            })
            .unwrap()
            .unwrap();
        assert_eq!(previous["status"], "outcome_unknown");
    }
    #[tokio::test]
    async fn acknowledgements_do_not_replay_or_cross_recipient_boundaries() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("outbox.redb");
        let store = open(&path);
        let local_id = enqueue(&store);
        store
            .write(|tx| {
                let mut entry = outbox().get_mut(tx, local_id)?.unwrap();
                entry.wire_id = Some(MessageId::new("fixture")?);
                outbox().set_progress(tx, &mut entry, AttemptProgress::InFlight)?;
                outbox().record_fact(
                    tx,
                    &mut entry,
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
        // A process can die after the durable send reservation and before the
        // socket write or its ACK. Reopening must not make that intent eligible.
        drop(store);
        let store = open(&path);
        assert!(begin_selected(&store, Some(local_id)).unwrap().is_none());
        assert!(begin(&store).unwrap().is_none());
        assert!(
            store
                .read(|tx| outbox().status(tx, local_id))
                .unwrap()
                .unwrap()
                .is_uncertain()
        );
        let ack = Node::new("ack")
            .attr("class", "message")
            .attr("id", "fixture");
        assert!(
            !acknowledge(
                &store,
                &ack.clone().attr("from", "15555550101@s.whatsapp.net")
            )
            .unwrap()
        );
        let ack = ack.attr("from", "15555550100@s.whatsapp.net");
        // APK43.72 dispatches459 to auth-challenge handling, not ordinary
        // terminal ACK settlement. Malformed/out-of-i32 errors also cannot
        // pass native integer admission. Preserve the complete reservation.
        let before_challenge = store.read(|tx| outbox().get(tx, local_id)).unwrap();
        for error in [
            "459",
            "+459",
            "000459",
            "４５９",
            "",
            "bad",
            " 403",
            "2147483648",
            "-2147483649",
        ] {
            assert!(!acknowledge(&store, &ack.clone().attr("error", error)).unwrap());
            assert_eq!(
                store.read(|tx| outbox().get(tx, local_id)).unwrap(),
                before_challenge
            );
            assert!(begin_selected(&store, Some(local_id)).unwrap().is_none());
        }
        // APK success participant conversion applies to primary users and
        // companion devices, for both literal-text and decoded JID attributes.
        for participant in [
            "15555550102@s.whatsapp.net",
            "15555550102:3@s.whatsapp.net",
            "123456789@lid",
            "123456789:3@lid",
        ] {
            for candidate in [
                ack.clone().attr("participant", participant),
                ack.clone()
                    .attr("participant", Jid::parse(participant).unwrap()),
            ] {
                assert!(!acknowledge(&store, &candidate).unwrap());
                let status = store
                    .read(|tx| outbox().status(tx, local_id))
                    .unwrap()
                    .unwrap();
                assert!(status.is_uncertain());
                assert!(!status.server_accepted());
                assert_eq!(status.facts.len(), 1);
                assert!(begin_selected(&store, Some(local_id)).unwrap().is_none());
            }
        }
        drop(store);
        let store = open(&path);
        assert!(begin(&store).unwrap().is_none());
        assert!(
            store
                .read(|tx| outbox().status(tx, local_id))
                .unwrap()
                .unwrap()
                .is_uncertain()
        );
        assert!(acknowledge(&store, &ack).unwrap());
        assert!(!acknowledge(&store, &ack).unwrap());
        drop(store);
        let store = open(&path);
        assert!(
            store
                .read(|tx| outbox().pending(tx, 10))
                .unwrap()
                .is_empty()
        );
        let status = store
            .read(|tx| outbox().status(tx, local_id))
            .unwrap()
            .unwrap();
        assert!(status.server_accepted());
        assert!(!status.is_uncertain());
        assert_eq!(status.facts.len(), 2);
    }
    #[test]
    fn newsletter_status_edit_admission_uses_shared_classifier_without_outbox_chat() {
        use super::super::messaging::{MessageAckOutcome, message_ack_outcome_for};
        let expected = Jid::parse("12345@newsletter").unwrap();
        assert!(
            ChatId::from_jid(&expected).is_err(),
            "newsletter is outside ordinary outbox chat model"
        );
        for (edit, valid) in [
            ("0", true),
            ("+7", true),
            ("７", true),
            ("", false),
            ("bad", false),
            ("2147483648", false),
        ] {
            for error in [None, Some("500"), Some("459")] {
                let mut ack = Node::new("ack")
                    .attr("class", "message")
                    .attr("id", "fixture")
                    .attr("from", "12345@newsletter")
                    .attr("is_group_status", "true")
                    .attr("edit", edit);
                if let Some(error) = error {
                    ack = ack.attr("error", error);
                }
                assert!(super::super::messaging::validate_received_ack(&ack).is_ok());
                let outcome = if error == Some("459") {
                    MessageAckOutcome::AuthChallenge
                } else if !valid {
                    MessageAckOutcome::Unrelated
                } else if error.is_some() {
                    MessageAckOutcome::Refused
                } else {
                    MessageAckOutcome::Accepted
                };
                assert_eq!(
                    message_ack_outcome_for(&ack, &expected),
                    outcome,
                    "{edit}/{error:?}"
                );
            }
        }
    }

    #[test]
    fn async_status_edit_parse_failure_cannot_settle_success_or_refusal() {
        use super::super::messaging::{MessageAckOutcome, message_ack_outcome_for};
        for (chat, group_status) in [("status@broadcast", false), ("123456789@g.us", true)] {
            for (edit, valid) in [
                (None, true),
                (Some("0"), true),
                (Some("+7"), true),
                (Some("-1"), true),
                (Some("７"), true),
                (Some("2147483647"), true),
                (Some("-2147483648"), true),
                (Some(""), false),
                (Some("bad"), false),
                (Some("2147483648"), false),
                (Some("-2147483649"), false),
            ] {
                for error in [None, Some("500"), Some("459")] {
                    let dir = tempfile::tempdir().unwrap();
                    let path = dir.path().join("status-edit-ack.redb");
                    let store = open(&path);
                    let expected = Jid::parse(chat).unwrap();
                    let local_id = enqueue(&store);
                    store
                        .write(|tx| {
                            let mut entry = outbox().get_mut(tx, local_id)?.unwrap();
                            entry.intent.chat = ChatId::from_jid(&expected)?;
                            entry.wire_id = Some(MessageId::new("fixture")?);
                            outbox().set_progress(tx, &mut entry, AttemptProgress::InFlight)
                        })
                        .unwrap();
                    let before = store.read(|tx| outbox().get(tx, local_id)).unwrap();
                    let mut ack = Node::new("ack")
                        .attr("class", "message")
                        .attr("id", "fixture")
                        .attr("from", chat);
                    if group_status {
                        ack = ack.attr("is_group_status", "true");
                    }
                    if let Some(edit) = edit {
                        ack = ack.attr("edit", edit);
                    }
                    if let Some(error) = error {
                        ack = ack.attr("error", error);
                    }
                    // Reader validation remains nonfatal; failure is inside the
                    // scheduled status runnable, not the ACK reader epoch.
                    assert!(super::super::messaging::validate_received_ack(&ack).is_ok());
                    let outcome = if error == Some("459") {
                        MessageAckOutcome::AuthChallenge
                    } else if !valid {
                        MessageAckOutcome::Unrelated
                    } else if error.is_some() {
                        MessageAckOutcome::Refused
                    } else {
                        MessageAckOutcome::Accepted
                    };
                    assert_eq!(
                        message_ack_outcome_for(&ack, &expected),
                        outcome,
                        "{chat}/{edit:?}/{error:?}"
                    );
                    let settles = valid && error != Some("459");
                    assert_eq!(acknowledge(&store, &ack).unwrap(), settles);
                    assert!(!acknowledge(&store, &ack).unwrap());
                    let after = store.read(|tx| outbox().get(tx, local_id)).unwrap();
                    if !settles {
                        assert_eq!(after, before);
                    }
                    drop(store);
                    let store = open(&path);
                    assert_eq!(store.read(|tx| outbox().get(tx, local_id)).unwrap(), after);
                    assert!(begin_selected(&store, Some(local_id)).unwrap().is_none());
                }
            }
        }
    }

    #[test]
    fn direct_group_status_ack_diversion_keeps_original_reservation() {
        use super::super::messaging::{MessageAckOutcome, message_ack_outcome_for};
        for chat in ["15555550100@s.whatsapp.net", "12345@lid"] {
            for flag in [None, Some("true"), Some("false"), Some("TRUE"), Some("")] {
                for error in [None, Some("500"), Some("459")] {
                    let dir = tempfile::tempdir().unwrap();
                    let path = dir.path().join("group-status-ack.redb");
                    let store = open(&path);
                    let expected = Jid::parse(chat).unwrap();
                    let local_id = enqueue(&store);
                    store
                        .write(|tx| {
                            let mut entry = outbox().get_mut(tx, local_id)?.unwrap();
                            entry.intent.chat = ChatId::from_jid(&expected)?;
                            entry.wire_id = Some(MessageId::new("fixture")?);
                            outbox().set_progress(tx, &mut entry, AttemptProgress::InFlight)
                        })
                        .unwrap();
                    let before = store.read(|tx| outbox().get(tx, local_id)).unwrap();
                    let mut ack = Node::new("ack")
                        .attr("class", "message")
                        .attr("id", "fixture")
                        .attr("from", "123456789@g.us")
                        .attr("recipient", chat);
                    if let Some(flag) = flag {
                        ack = ack.attr("is_group_status", flag);
                    }
                    if let Some(error) = error {
                        ack = ack.attr("error", error);
                    }
                    let outcome = if error == Some("459") {
                        MessageAckOutcome::AuthChallenge
                    } else if flag == Some("true") {
                        MessageAckOutcome::Unrelated
                    } else if error.is_some() {
                        MessageAckOutcome::Refused
                    } else {
                        MessageAckOutcome::Accepted
                    };
                    assert_eq!(
                        message_ack_outcome_for(&ack, &expected),
                        outcome,
                        "{chat}/{flag:?}/{error:?}"
                    );
                    let settles = matches!(
                        outcome,
                        MessageAckOutcome::Accepted | MessageAckOutcome::Refused
                    );
                    assert_eq!(acknowledge(&store, &ack).unwrap(), settles);
                    assert!(!acknowledge(&store, &ack).unwrap());
                    let after = store.read(|tx| outbox().get(tx, local_id)).unwrap();
                    if !settles {
                        assert_eq!(after, before);
                    } else {
                        assert_eq!(after.as_ref().unwrap().facts.len(), 1);
                    }
                    drop(store);
                    let store = open(&path);
                    assert_eq!(store.read(|tx| outbox().get(tx, local_id)).unwrap(), after);
                    assert!(begin_selected(&store, Some(local_id)).unwrap().is_none());
                }
            }
        }
    }

    #[test]
    fn self_user_ack_conversion_or_selected_recipient_retains_uncertainty() {
        use super::super::messaging::{MessageAckOutcome, message_ack_outcome_for};
        for (text, value) in ["status_me", "lid_me"].into_iter().flat_map(|text| {
            [
                (text, crate::binary::AttributeValue::from(text)),
                (
                    text,
                    crate::binary::AttributeValue::from(
                        Jid::new("", Server::Other(text.into())).unwrap(),
                    ),
                ),
            ]
        }) {
            for field in ["participant", "from", "recipient"] {
                for error in [None, Some("500"), Some("459")] {
                    let dir = tempfile::tempdir().unwrap();
                    let path = dir.path().join("self-ack.redb");
                    let store = open(&path);
                    let local_id = enqueue(&store);
                    store
                        .write(|tx| {
                            let mut entry = outbox().get_mut(tx, local_id)?.unwrap();
                            entry.wire_id = Some(MessageId::new("fixture")?);
                            outbox().set_progress(tx, &mut entry, AttemptProgress::InFlight)
                        })
                        .unwrap();
                    let before = store.read(|tx| outbox().get(tx, local_id)).unwrap();
                    let expected = Jid::parse("15555550100@s.whatsapp.net").unwrap();
                    let mut ack = Node::new("ack")
                        .attr("class", "message")
                        .attr("id", "fixture")
                        .attr("from", "15555550100@s.whatsapp.net");
                    if field == "from" {
                        ack = ack.attr("recipient", "15555550100@s.whatsapp.net");
                    }
                    ack = ack.attr(field, value.clone());
                    if let Some(error) = error {
                        ack = ack.attr("error", error);
                    }
                    let dict = TokenDictionary::comparison_2_26_37_71();
                    let wire = Encoder::new(dict).encode(&ack).unwrap();
                    let ack = crate::binary::Decoder::new(&wire[1..], dict, &Limits::default())
                        .decode_node()
                        .unwrap();
                    let head = store.journal_head().unwrap();
                    assert!(
                        !acknowledge(&store, &ack).unwrap(),
                        "{field}/{text}/{error:?}"
                    );
                    assert_eq!(
                        message_ack_outcome_for(&ack, &expected),
                        if error == Some("459") && field != "recipient" {
                            MessageAckOutcome::AuthChallenge
                        } else {
                            MessageAckOutcome::Unrelated
                        }
                    );
                    assert_eq!(store.read(|tx| outbox().get(tx, local_id)).unwrap(), before);
                    assert_eq!(store.journal_head().unwrap(), head);
                    drop(store);
                    let store = open(&path);
                    assert_eq!(store.read(|tx| outbox().get(tx, local_id)).unwrap(), before);
                    assert!(begin_selected(&store, Some(local_id)).unwrap().is_none());
                }
            }
        }
    }

    #[test]
    fn native_call_jid_is_not_a_selected_message_chat() {
        for text in [
            "0123456789abcdefAB@call",
            "bad@call",
            "s.whatsapp.net",
            "g.us",
            "call",
        ] {
            assert!(message_ack_chat(&Node::new("ack").attr("from", text)).is_none());
            let ack = Node::new("ack")
                .attr("from", "15555550100@s.whatsapp.net")
                .attr("recipient", text);
            assert_eq!(
                message_ack_chat(&ack),
                Some(Jid::parse("15555550100@s.whatsapp.net").unwrap())
            );
        }
    }

    #[test]
    fn non_user_ack_text_cast_and_original_user_are_preserved() {
        for (text, valid) in [
            ("1@g.us", true),
            ("a-b@temp", true),
            ("a.b-c@temp", true),
            ("abc@temp", false),
            ("1@broadcast", true),
            ("status@broadcast", true),
            ("location@broadcast", true),
            ("0@broadcast", false),
            ("letters@broadcast", false),
            ("1:0@broadcast", false),
            ("12345-1234567890@g.us", true),
            ("12345-123@g.us", false),
            ("0@g.us", false),
            ("abc@g.us", false),
            ("letters@newsletter", true),
            ("1.2@newsletter", true),
            ("-1@newsletter", true),
            ("0@newsletter", false),
            ("01@newsletter", false),
        ] {
            let from = Node::new("ack").attr("from", text);
            assert_eq!(
                message_ack_chat(&from),
                valid.then(|| {
                    let (u, d) = text.rsplit_once('@').unwrap();
                    Jid::new(u, Server::parse(d).unwrap()).unwrap()
                }),
                "{text}"
            );
            let recipient = Node::new("ack")
                .attr("from", "15555550100@s.whatsapp.net")
                .attr("recipient", text);
            assert_eq!(
                message_ack_chat(&recipient),
                Some(Jid::parse("15555550100@s.whatsapp.net").unwrap()),
                "{text}"
            );
        }
    }

    #[test]
    fn special_device_ack_from_unwraps_base_but_recipient_cast_falls_back() {
        for (text, canonical) in [
            ("0:0@s.whatsapp.net", "0@s.whatsapp.net"),
            ("0:-256@s.whatsapp.net", "0@s.whatsapp.net"),
            ("0:99@hosted", "0@s.whatsapp.net"),
            ("Server.foo@s.whatsapp.net", "Server@s.whatsapp.net"),
            ("Server:99@hosted", "Server@s.whatsapp.net"),
        ] {
            let ack = Node::new("ack")
                .attr("class", "message")
                .attr("id", "fixture")
                .attr("from", text);
            assert_eq!(
                message_ack_chat(&ack),
                Some(Jid::parse(canonical).unwrap()),
                "{text}"
            );
            let fallback = Node::new("ack")
                .attr("class", "message")
                .attr("id", "fixture")
                .attr("from", "15555550100@s.whatsapp.net")
                .attr("recipient", text);
            assert_eq!(
                message_ack_chat(&fallback),
                Some(Jid::parse("15555550100@s.whatsapp.net").unwrap()),
                "recipient {text}"
            );
        }
        for text in [
            "0:100@s.whatsapp.net",
            "Server:355@hosted",
            "Server:@s.whatsapp.net",
        ] {
            assert!(
                message_ack_chat(&Node::new("ack").attr("from", text)).is_none(),
                "{text}"
            );
        }
    }

    #[test]
    fn message_ack_recipient_precedes_from_and_device_from_normalizes() {
        for error in [None, Some("500")] {
            for (from, recipient, settles) in [
                (
                    "15555550999@s.whatsapp.net",
                    Some("15555550100@s.whatsapp.net"),
                    true,
                ),
                (
                    "15555550100@s.whatsapp.net",
                    Some("15555550999@s.whatsapp.net"),
                    false,
                ),
                ("15555550100:7@s.whatsapp.net", None, true),
                (
                    "15555550100@s.whatsapp.net",
                    Some("0:0@s.whatsapp.net"),
                    true,
                ),
                ("15555550100@s.whatsapp.net", Some("Server:99@hosted"), true),
                (
                    "15555550100@s.whatsapp.net",
                    Some("Server:355@hosted"),
                    true,
                ),
                (
                    "15555550100@s.whatsapp.net",
                    Some("0.foo@s.whatsapp.net"),
                    true,
                ),
                (
                    "15555550100@s.whatsapp.net",
                    Some("gdpr@s.whatsapp.net"),
                    true,
                ),
                ("15555550100@s.whatsapp.net", Some("Server@hosted"), false),
                ("15555550100@s.whatsapp.net", Some("0@hosted"), false),
                ("12345678901234567890@hosted", None, true),
                (
                    "12345678901234567890@s.whatsapp.net",
                    Some("12345678901234567890@hosted"),
                    true,
                ),
                ("15555550100:256@s.whatsapp.net", None, true),
                ("15555550100:-256@s.whatsapp.net", None, true),
                ("15555550100:100@s.whatsapp.net", None, false),
                ("15555550100:99@hosted", None, true),
                ("15555550100:355@hosted", None, false),
                ("15555550100@hosted", None, true),
                ("15555550100.foo@s.whatsapp.net", None, true),
                (
                    "15555550100@s.whatsapp.net",
                    Some("15555550999:0@s.whatsapp.net"),
                    true,
                ),
                (
                    "15555550100@s.whatsapp.net",
                    Some("1234@s.whatsapp.net"),
                    true,
                ),
                (
                    "15555550100@s.whatsapp.net",
                    Some("10123@s.whatsapp.net"),
                    true,
                ),
                ("1234@s.whatsapp.net", None, false),
                ("99999@lid", Some("12345@lid"), true),
                ("12345:7@lid", None, true),
                ("12345.foo@lid", None, true),
                ("12345.:7@lid", None, true),
                ("12345.9:7@lid", None, true),
                ("12345:0@lid", None, true),
                ("12345:100@lid", None, false),
                ("12345:128@lid", None, false),
                ("12345:255@lid", None, false),
                ("12345:256@lid", None, true),
                ("12345:-256@lid", None, true),
                ("12345:355@lid", None, true),
                ("12345:356@lid", None, false),
                ("12345:2147483648@lid", None, false),
                ("12345:２５６@lid", None, true),
                ("12345:99@hosted.lid", None, true),
                ("12345:355@hosted.lid", None, false),
                ("12345:7@hosted.lid", None, false),
                ("15555550100@s.whatsapp.net", Some("99999:0@lid"), true),
                ("15555550100@s.whatsapp.net", Some("99999.0@lid"), true),
                ("15555550100@s.whatsapp.net", Some("99999.foo@lid"), true),
                ("99999@lid", Some("12345@hosted.lid"), true),
                ("12345@hosted.lid", None, true),
                ("0@lid", None, false),
                ("0123@hosted.lid", None, false),
                ("15555550100@s.whatsapp.net", Some("0@lid"), true),
                ("15555550100@s.whatsapp.net", Some("0123@lid"), true),
                ("15555550100@s.whatsapp.net", Some("１２３@lid"), true),
                ("15555550100@s.whatsapp.net", Some("12345@lid"), false),
                ("15555550100@s.whatsapp.net", Some("12345@hosted"), false),
                ("15555550100@s.whatsapp.net", Some("letters@lid"), true),
                (
                    "15555550100@s.whatsapp.net",
                    Some("1234567890123456@lid"),
                    true,
                ),
                ("15555550100@s.whatsapp.net", Some("12345-6@g.us"), true),
                (
                    "15555550100@s.whatsapp.net",
                    Some("15555550999:7@s.whatsapp.net"),
                    true,
                ),
            ] {
                let dir = tempfile::tempdir().unwrap();
                let path = dir.path().join("recipient-ack.redb");
                let store = open(&path);
                let local_id = enqueue(&store);
                store
                    .write(|tx| {
                        let mut entry = outbox().get_mut(tx, local_id)?.unwrap();
                        if from == "99999@lid"
                            || (from.starts_with("12345")
                                && (from.ends_with("@lid") || from.ends_with("@hosted.lid")))
                        {
                            entry.intent.chat = ChatId::from_jid(&Jid::parse("12345@lid")?)?;
                        }
                        if from.starts_with("12345678901234567890@") {
                            entry.intent.chat = ChatId::from_jid(&Jid::parse(
                                "12345678901234567890@s.whatsapp.net",
                            )?)?;
                        }
                        entry.wire_id = Some(MessageId::new("fixture")?);
                        outbox().set_progress(tx, &mut entry, AttemptProgress::InFlight)
                    })
                    .unwrap();
                let before = store.read(|tx| outbox().get(tx, local_id)).unwrap();
                let mut ack = Node::new("ack")
                    .attr("class", "message")
                    .attr("id", "fixture")
                    .attr("from", from);
                if let Some(recipient) = recipient {
                    ack = ack.attr("recipient", recipient);
                }
                if let Some(error) = error {
                    ack = ack.attr("error", error);
                }
                assert_eq!(acknowledge(&store, &ack).unwrap(), settles);
                assert!(!acknowledge(&store, &ack).unwrap());
                let after = store.read(|tx| outbox().get(tx, local_id)).unwrap();
                if !settles {
                    assert_eq!(after, before);
                } else {
                    let facts = &after.as_ref().unwrap().facts;
                    assert_eq!(facts.len(), 1);
                    assert_eq!(
                        facts[0].kind,
                        if error.is_some() {
                            DeliveryFactKind::Failed
                        } else {
                            DeliveryFactKind::ServerAccepted
                        }
                    );
                }
                drop(store);
                let store = open(&path);
                assert_eq!(store.read(|tx| outbox().get(tx, local_id)).unwrap(), after);
                assert!(begin_selected(&store, Some(local_id)).unwrap().is_none());
            }
        }
    }

    #[test]
    fn binary_user_recipient_keeps_message_ack_precedence_across_reopen() {
        for (server, hosted, user, other, admitted) in [
            (
                Server::User,
                Server::Hosted,
                "15555550100",
                "15555550999",
                true,
            ),
            (Server::Lid, Server::HostedLid, "12345", "99999", true),
            (
                Server::User,
                Server::Hosted,
                "12345678901234567890",
                "15555550999",
                true,
            ),
            (
                Server::User,
                Server::Hosted,
                "10081234567890123456",
                "15555550999",
                true,
            ),
            (
                Server::User,
                Server::Hosted,
                "123456789012345678901",
                "15555550999",
                false,
            ),
            (
                Server::User,
                Server::Hosted,
                "02345678901234567890",
                "15555550999",
                false,
            ),
            (
                Server::User,
                Server::Hosted,
                "10123456789012345678",
                "15555550999",
                false,
            ),
        ] {
            for carrier in ["zero-ad", "hosted-pair", "primary-pair"] {
                for matches in [false, true] {
                    for error in [None, Some("500")] {
                        let dir = tempfile::tempdir().unwrap();
                        let path = dir.path().join("binary-recipient.redb");
                        let store = open(&path);
                        let local_id = enqueue(&store);
                        let target = Jid::new(user, server.clone()).unwrap();
                        store
                            .write(|tx| {
                                let mut entry = outbox().get_mut(tx, local_id)?.unwrap();
                                entry.intent.chat = ChatId::from_jid(&target)?;
                                entry.wire_id = Some(MessageId::new("fixture")?);
                                outbox().set_progress(tx, &mut entry, AttemptProgress::InFlight)
                            })
                            .unwrap();
                        let before = store.read(|tx| outbox().get(tx, local_id)).unwrap();
                        let head = store.journal_head().unwrap();
                        let selected_user = if matches { user } else { other };
                        let recipient = match carrier {
                            "hosted-pair" => Jid::new(selected_user, hosted.clone()).unwrap(),
                            "zero-ad" => Jid::new_ad(selected_user, 0, 0, server.clone()).unwrap(),
                            _ => Jid::new(selected_user, server.clone()).unwrap(),
                        };
                        // A selected UserJid recipient overrides the opposite from.
                        let from =
                            Jid::new(if matches { other } else { user }, server.clone()).unwrap();
                        let mut ack = Node::new("ack")
                            .attr("class", "message")
                            .attr("id", "fixture")
                            .attr("from", from)
                            .attr("recipient", recipient);
                        if let Some(error) = error {
                            ack = ack.attr("error", error);
                        }
                        let dict = TokenDictionary::comparison_2_26_37_71();
                        let wire = Encoder::new(dict).encode(&ack).unwrap();
                        let ack = crate::binary::Decoder::new(&wire[1..], dict, &Limits::default())
                            .decode_node()
                            .unwrap();
                        assert_eq!(
                            acknowledge(&store, &ack).unwrap(),
                            matches && admitted,
                            "{server:?}/{carrier}/{user}/{matches}/{error:?}"
                        );
                        assert!(!acknowledge(&store, &ack).unwrap());
                        let after = store.read(|tx| outbox().get(tx, local_id)).unwrap();
                        if matches && admitted {
                            let facts = &after.as_ref().unwrap().facts;
                            assert_eq!(facts.len(), 1);
                            assert_eq!(
                                facts[0].kind,
                                if error.is_some() {
                                    DeliveryFactKind::Failed
                                } else {
                                    DeliveryFactKind::ServerAccepted
                                }
                            );
                        } else {
                            assert_eq!(after, before);
                            assert_eq!(store.journal_head().unwrap(), head);
                        }
                        drop(store);
                        let store = open(&path);
                        assert_eq!(store.read(|tx| outbox().get(tx, local_id)).unwrap(), after);
                        assert!(begin_selected(&store, Some(local_id)).unwrap().is_none());
                    }
                }
            }
        }
    }

    #[test]
    fn binary_from_users_follow_native_device_construction_before_settlement() {
        // APK43.72 123.A01/A02/A04 ->0Dd.A00 ->0EE/0EM/Dv4/Dv6;
        // 0Dn.A00 unwraps valid devices. Domain bits are not legacy agent.
        for (server, primary, user, other, hosted) in [
            (
                Server::User,
                Server::User,
                "15555550100",
                "15555550999",
                false,
            ),
            (Server::Lid, Server::Lid, "12345", "99999", false),
            (
                Server::Hosted,
                Server::User,
                "15555550100",
                "15555550999",
                true,
            ),
            (Server::HostedLid, Server::Lid, "12345", "99999", true),
        ] {
            for (kind, device, admitted) in [
                (crate::model::jid::JidKind::Plain, 0, true),
                (crate::model::jid::JidKind::AgentDevice, 0, true),
                (crate::model::jid::JidKind::AgentDevice, 7, !hosted),
                (crate::model::jid::JidKind::AgentDevice, 99, true),
                (crate::model::jid::JidKind::AgentDevice, 100, false),
                (crate::model::jid::JidKind::AgentDevice, 128, false),
                (crate::model::jid::JidKind::AgentDevice, 255, false),
            ] {
                for matches in [false, true] {
                    for (error, qualified) in [
                        (None, false),
                        (Some("500"), false),
                        (None, true),
                        (Some("500"), true),
                    ] {
                        let dir = tempfile::tempdir().unwrap();
                        let path = dir.path().join("binary-from.redb");
                        let store = open(&path);
                        let local_id = enqueue(&store);
                        let target = Jid::new(user, primary.clone()).unwrap();
                        store
                            .write(|tx| {
                                let mut entry = outbox().get_mut(tx, local_id)?.unwrap();
                                entry.intent.chat = ChatId::from_jid(&target)?;
                                entry.wire_id = Some(MessageId::new("fixture")?);
                                outbox().set_progress(tx, &mut entry, AttemptProgress::InFlight)
                            })
                            .unwrap();
                        let before = store.read(|tx| outbox().get(tx, local_id)).unwrap();
                        let head = store.journal_head().unwrap();
                        let from = Jid {
                            user: if matches { user } else { other }.into(),
                            server: server.clone(),
                            agent: 0,
                            device,
                            kind,
                        };
                        let mut ack = Node::new("ack")
                            .attr("class", "message")
                            .attr("id", "fixture")
                            .attr("from", from);
                        if qualified {
                            ack = ack.attr("recipient", target.clone());
                        }
                        if let Some(error) = error {
                            ack = ack.attr("error", error);
                        }
                        let dict = TokenDictionary::comparison_2_26_37_71();
                        let wire = Encoder::new(dict).encode(&ack).unwrap();
                        let ack = crate::binary::Decoder::new(&wire[1..], dict, &Limits::default())
                            .decode_node()
                            .unwrap();
                        let settles = (matches || qualified) && admitted;
                        assert_eq!(
                            acknowledge(&store, &ack).unwrap(),
                            settles,
                            "{server:?}/{kind:?}/{device}/{matches}/{qualified}/{error:?}"
                        );
                        assert!(!acknowledge(&store, &ack).unwrap());
                        let after = store.read(|tx| outbox().get(tx, local_id)).unwrap();
                        if settles {
                            let facts = &after.as_ref().unwrap().facts;
                            assert_eq!(facts.len(), 1);
                            assert_eq!(
                                facts[0].kind,
                                if error.is_some() {
                                    DeliveryFactKind::Failed
                                } else {
                                    DeliveryFactKind::ServerAccepted
                                }
                            );
                        } else {
                            assert_eq!(after, before);
                            assert_eq!(store.journal_head().unwrap(), head);
                        }
                        drop(store);
                        let store = open(&path);
                        assert_eq!(store.read(|tx| outbox().get(tx, local_id)).unwrap(), after);
                        assert!(begin_selected(&store, Some(local_id)).unwrap().is_none());
                    }
                }
            }
        }
    }

    #[test]
    fn binary_optional_ack_addresses_construct_before_outcome_and_user_cast() {
        use super::super::messaging::{MessageAckOutcome, message_ack_outcome_for};
        use crate::binary::AttributeValue;
        let plain = |user, server| AttributeValue::from(Jid::new(user, server).unwrap());
        let ad = |user, server, device| {
            AttributeValue::from(Jid::new_ad(user, 0, device, server).unwrap())
        };
        // Current123 reader constructs binary JIDs before1rH dispatch; 0EB/196
        // ordinary-success participation is separate from UserJid recipient cast.
        let cases = [
            (
                "participant",
                ad("15555550100", Server::User, 100),
                false,
                false,
            ),
            (
                "participant",
                plain("15555550100", Server::Hosted),
                false,
                true,
            ),
            (
                "participant",
                plain("12345", Server::HostedLid),
                false,
                true,
            ),
            (
                "participant",
                ad("15555550100", Server::Hosted, 99),
                false,
                true,
            ),
            (
                "participant",
                ad("12345", Server::HostedLid, 99),
                false,
                true,
            ),
            (
                "participant",
                ad("15555550100", Server::Hosted, 0),
                false,
                true,
            ),
            ("participant", ad("12345", Server::Lid, 128), false, false),
            (
                "participant",
                ad("15555550100", Server::Hosted, 7),
                false,
                false,
            ),
            (
                "participant",
                plain("01555550100", Server::User),
                false,
                false,
            ),
            ("participant", plain("Server", Server::User), true, true),
            ("participant", plain("gdpr", Server::User), true, true),
            (
                "recipient",
                ad("15555550999", Server::User, 100),
                false,
                false,
            ),
            (
                "recipient",
                ad("15555550999", Server::Hosted, 7),
                false,
                false,
            ),
            (
                "recipient",
                plain("15555550999.0", Server::User),
                true,
                true,
            ),
            ("recipient", ad("99999", Server::HostedLid, 99), true, true),
            ("recipient", plain("", Server::User), true, true),
            ("recipient", plain("", Server::Lid), false, false),
            // Failed optional text parsing stays nullable, unlike binary construction.
            (
                "participant",
                AttributeValue::from("15555550100:100@s.whatsapp.net"),
                true,
                true,
            ),
            (
                "recipient",
                AttributeValue::from("15555550999:100@s.whatsapp.net"),
                true,
                true,
            ),
        ];
        for (field, value, success, refusal) in cases {
            for error in [None, Some("500")] {
                let dir = tempfile::tempdir().unwrap();
                let path = dir.path().join("optional-binary-ack.redb");
                let store = open(&path);
                let local_id = enqueue(&store);
                store
                    .write(|tx| {
                        let mut entry = outbox().get_mut(tx, local_id)?.unwrap();
                        entry.wire_id = Some(MessageId::new("fixture")?);
                        outbox().set_progress(tx, &mut entry, AttemptProgress::InFlight)
                    })
                    .unwrap();
                let before = store.read(|tx| outbox().get(tx, local_id)).unwrap();
                let head = store.journal_head().unwrap();
                let mut ack = Node::new("ack")
                    .attr("class", "message")
                    .attr("id", "fixture")
                    .attr("from", "15555550100@s.whatsapp.net")
                    .attr(field, value.clone());
                if let Some(error) = error {
                    ack = ack.attr("error", error);
                }
                let dict = TokenDictionary::comparison_2_26_37_71();
                let wire = Encoder::new(dict).encode(&ack).unwrap();
                let ack = crate::binary::Decoder::new(&wire[1..], dict, &Limits::default())
                    .decode_node()
                    .unwrap();
                let settles = if error.is_some() { refusal } else { success };
                let outcome = if !settles {
                    MessageAckOutcome::Unrelated
                } else if error.is_some() {
                    MessageAckOutcome::Refused
                } else {
                    MessageAckOutcome::Accepted
                };
                assert_eq!(
                    message_ack_outcome_for(
                        &ack,
                        &Jid::parse("15555550100@s.whatsapp.net").unwrap()
                    ),
                    outcome,
                    "{field}/{value:?}/{error:?}"
                );
                assert_eq!(acknowledge(&store, &ack).unwrap(), settles);
                assert!(!acknowledge(&store, &ack).unwrap());
                let after = store.read(|tx| outbox().get(tx, local_id)).unwrap();
                if settles {
                    let facts = &after.as_ref().unwrap().facts;
                    assert_eq!(facts.len(), 1);
                    assert_eq!(
                        facts[0].kind,
                        if error.is_some() {
                            DeliveryFactKind::Failed
                        } else {
                            DeliveryFactKind::ServerAccepted
                        }
                    );
                } else {
                    assert_eq!(after, before);
                    assert_eq!(store.journal_head().unwrap(), head);
                }
                drop(store);
                let store = open(&path);
                assert_eq!(store.read(|tx| outbox().get(tx, local_id)).unwrap(), after);
                assert!(begin_selected(&store, Some(local_id)).unwrap().is_none());
            }
        }
    }

    #[test]
    fn group_ack_owner_refusal_preserves_outbox_and_distribution() {
        let dir = tempfile::tempdir().unwrap();
        let store = open(&dir.path().join("group-ack-owner.redb"));
        let account = AccountRecord {
            generation: store.generation(),
            signal_registration_id: Some(31),
            ..Default::default()
        };
        let group = Jid::parse("123456@g.us").unwrap();
        let own = Jid::parse("15555550101@s.whatsapp.net").unwrap();
        let peer = Jid::parse("15555550102:3@s.whatsapp.net").unwrap();
        let local_id = store
            .write(|tx| {
                account.save(tx)?;
                let (ticket, _) = outbox().enqueue(
                    tx,
                    &SendRequest {
                        client_request_id: ClientRequestId::new("group-owner")?,
                        chat: ChatId::from_jid(&group)?,
                        content: MessageContent::Text {
                            body: "offline fixture".into(),
                            quoted: None,
                            style: Default::default(),
                        },
                    },
                )?;
                let mut entry = outbox().get_mut(tx, ticket.local_id)?.unwrap();
                entry.wire_id = Some(MessageId::new("group-owner-wire")?);
                reserve_ack_owner_in(tx, entry.local_id, entry.wire_id.as_ref().unwrap())?;
                outbox().set_progress(tx, &mut entry, AttemptProgress::InFlight)?;
                super::super::sender_key_distribution::reserve_in(
                    tx,
                    &group,
                    &own,
                    None,
                    std::slice::from_ref(&peer),
                )?;
                super::super::sender_key_distribution::pending_ack_in(
                    tx,
                    &group,
                    &own,
                    "group-owner-wire",
                    std::slice::from_ref(&peer),
                )?;
                Ok(entry.local_id)
            })
            .unwrap();
        let mut replacement = account.clone();
        replacement.signal_registration_id = Some(32);
        store.write(|tx| replacement.save(tx)).unwrap();
        let ack = Node::new("ack")
            .attr("class", "message")
            .attr("id", "group-owner-wire")
            .attr("from", group.clone());
        let before = store
            .read(|tx| outbox().status(tx, local_id))
            .unwrap()
            .unwrap();
        let head = store.journal_head().unwrap();
        assert!(acknowledge(&store, &ack).is_err());
        assert!(acknowledge(&store, &ack.clone().attr("error", "500")).is_err());
        assert_eq!(
            store
                .read(|tx| outbox().status(tx, local_id))
                .unwrap()
                .unwrap(),
            before
        );
        assert_eq!(store.journal_head().unwrap(), head);
        assert!(
            !store
                .read(|tx| super::super::sender_key_distribution::load_in(tx, &group, &own))
                .unwrap()
                .unwrap()
                .delivered(&peer)
        );
        store.write(|tx| account.save(tx)).unwrap();
        assert!(acknowledge(&store, &ack).unwrap());
        assert!(!acknowledge(&store, &ack).unwrap());
        assert!(
            store
                .read(|tx| super::super::sender_key_distribution::load_in(tx, &group, &own))
                .unwrap()
                .unwrap()
                .delivered(&peer)
        );
    }

    #[test]
    fn acknowledgement_timestamp_uses_java_oracle_and_survives_reopen() {
        // Independent executed Java oracle, retained for 0Gv.A01 and DEX
        // mul-long semantics; ACK 1Qy.A02 uses the same parser/multiplication.
        let oracle: serde_json::Value = serde_json::from_str(include_str!(
            "../../fixtures/mex/2.26.37.71-numeric-reference.json"
        ))
        .unwrap();
        let cases = oracle["cases"].as_array().unwrap();
        for index in 0..=cases.len() {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("ack-time.redb");
            let store = open(&path);
            let local_id = enqueue(&store);
            store
                .write(|tx| {
                    let mut entry = outbox().get_mut(tx, local_id)?.unwrap();
                    entry.wire_id = Some(MessageId::new("fixture")?);
                    outbox().set_progress(tx, &mut entry, AttemptProgress::InFlight)
                })
                .unwrap();
            let mut ack = Node::new("ack")
                .attr("class", "message")
                .attr("id", "fixture")
                .attr("from", "15555550100@s.whatsapp.net");
            let expected = if let Some(case) = cases.get(index) {
                ack = ack.attr("t", case["input"].as_str().unwrap());
                case["scaled"].as_str().unwrap().parse::<i64>().unwrap()
            } else {
                0
            }; // Missing t follows the APK's default-zero branch.
            assert!(acknowledge(&store, &ack).unwrap());
            let before = store
                .read(|tx| outbox().status(tx, local_id))
                .unwrap()
                .unwrap();
            assert_eq!(before.facts.len(), 1);
            assert_eq!(
                before.facts[0].server_timestamp,
                Some(Timestamp(expected)),
                "case {index}"
            );
            assert!(before.facts[0].observed_at.0 > 0);
            // A later timestamp cannot rewrite a once-accepted observation.
            assert!(!acknowledge(&store, &ack.attr("t", "99")).unwrap());
            drop(store);
            let store = open(&path);
            assert_eq!(
                store
                    .read(|tx| outbox().status(tx, local_id))
                    .unwrap()
                    .unwrap(),
                before
            );
            assert!(begin_selected(&store, Some(local_id)).unwrap().is_none());
        }
    }

    #[test]
    fn error_ack_does_not_claim_a_success_timestamp() {
        let dir = tempfile::tempdir().unwrap();
        let store = open(&dir.path().join("error-ack.redb"));
        let local_id = enqueue(&store);
        store
            .write(|tx| {
                let mut entry = outbox().get_mut(tx, local_id)?.unwrap();
                entry.wire_id = Some(MessageId::new("fixture")?);
                outbox().set_progress(tx, &mut entry, AttemptProgress::InFlight)
            })
            .unwrap();
        let ack = Node::new("ack")
            .attr("class", "message")
            .attr("id", "fixture")
            .attr("from", "15555550100@s.whatsapp.net")
            .attr("error", "500")
            .attr("t", "42");
        assert!(acknowledge(&store, &ack).unwrap());
        let status = store
            .read(|tx| outbox().status(tx, local_id))
            .unwrap()
            .unwrap();
        assert_eq!(status.progress, AttemptProgress::Failed);
        assert_eq!(status.facts[0].server_timestamp, None);
        assert_eq!(status.facts[0].code, Some(500));
    }

    #[test]
    fn acknowledgement_reaches_intent_beyond_ten_thousand_history_rows() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("paged-ack.redb");
        let store = open(&path);
        let template_id = enqueue(&store);
        let template = store
            .read(|tx| outbox().get(tx, template_id))
            .unwrap()
            .unwrap();
        let target = LocalMessageId(10_000_u128.to_be_bytes());
        store
            .write(|tx| {
                tx.delete(Table::Outbox, &template_id.0)?;
                for index in 0..=10_000_u128 {
                    let mut entry = template.clone();
                    entry.local_id = LocalMessageId(index.to_be_bytes());
                    entry.progress = if entry.local_id == target {
                        entry.wire_id = Some(MessageId::new("paged-ack-fixture")?);
                        AttemptProgress::InFlight
                    } else {
                        AttemptProgress::Cancelled
                    };
                    tx.put_json(Table::Outbox, &entry.local_id.0, 1, &entry)?;
                }
                Ok(())
            })
            .unwrap();
        let ack = Node::new("ack")
            .attr("class", "message")
            .attr("id", "paged-ack-fixture")
            .attr("from", "15555550100@s.whatsapp.net");
        assert!(acknowledge(&store, &ack).unwrap());
        assert!(!acknowledge(&store, &ack).unwrap());
        drop(store);
        let store = open(&path);
        assert!(!acknowledge(&store, &ack).unwrap());
        let status = store
            .read(|tx| outbox().status(tx, target))
            .unwrap()
            .unwrap();
        assert!(status.server_accepted());
        assert_eq!(status.progress, AttemptProgress::InFlight);
        assert_eq!(status.facts.len(), 1);
        assert_eq!(store.read(|tx| tx.count(Table::Outbox)).unwrap(), 10_001);
        assert!(store.read(|tx| outbox().pending(tx, 1)).unwrap().is_empty());
    }

    #[test]
    fn acknowledgement_refuses_ambiguous_or_corrupt_history_without_accepting() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ambiguous-ack.redb");
        let store = open(&path);
        let local_id = enqueue(&store);
        let original = store
            .write(|tx| {
                let mut entry = outbox().get_mut(tx, local_id)?.unwrap();
                entry.wire_id = Some(MessageId::new("ambiguous-ack-fixture")?);
                outbox().set_progress(tx, &mut entry, AttemptProgress::InFlight)?;
                Ok(entry)
            })
            .unwrap();
        // A different chat cannot make duplicated wire authority
        // unambiguous. Do not pick the first recipient match in storage order.
        let duplicate_id = LocalMessageId(u128::MAX.to_be_bytes());
        store
            .write(|tx| {
                let mut duplicate = original.clone();
                duplicate.local_id = duplicate_id;
                duplicate.intent.chat =
                    ChatId::from_jid(&Jid::parse("15555550101@s.whatsapp.net")?)?;
                tx.put_json(Table::Outbox, &duplicate_id.0, 1, &duplicate)
            })
            .unwrap();
        let ack = Node::new("ack")
            .attr("class", "message")
            .attr("id", "ambiguous-ack-fixture")
            .attr("from", "15555550100@s.whatsapp.net");
        assert!(
            acknowledge(&store, &ack)
                .unwrap_err()
                .to_string()
                .contains("duplicate outbox wire id")
        );
        assert_eq!(
            store.read(|tx| outbox().get(tx, local_id)).unwrap(),
            Some(original.clone())
        );
        store
            .write(|tx| tx.put(Table::Outbox, &duplicate_id.0, 1, b"corrupt-fixture"))
            .unwrap();
        assert!(
            acknowledge(&store, &ack)
                .unwrap_err()
                .to_string()
                .contains("invalid saved outbox entry")
        );
        drop(store);
        let store = open(&path);
        assert_eq!(
            store.read(|tx| outbox().get(tx, local_id)).unwrap(),
            Some(original)
        );
    }

    #[test]
    fn user_text_participant_guard_uses_native_device_constructor() {
        for error in [None, Some("500")] {
            for (participant, blocks_success) in [
                ("12345:0@lid", true),
                ("Server:0@s.whatsapp.net", true),
                ("Server.foo@s.whatsapp.net", true),
                ("Server:99@hosted", true),
                ("Server:355@hosted", false),
                ("Server:100@s.whatsapp.net", false),
                ("0:-256@s.whatsapp.net", true),
                ("0:２５６@s.whatsapp.net", true),
                ("0:100@s.whatsapp.net", false),
                ("0:@s.whatsapp.net", false),
                ("0@s.whatsapp.net", true),
                ("0@hosted", true),
                ("Server@s.whatsapp.net", false),
                ("Server@hosted", false),
                ("gdpr@s.whatsapp.net", false),
                ("1234@s.whatsapp.net", false),
                ("10123@s.whatsapp.net", false),
                ("01234@s.whatsapp.net", false),
                ("12345:100@s.whatsapp.net", false),
                ("12345:256@s.whatsapp.net", true),
                ("12345:99@hosted", true),
                ("12345:355@hosted", false),
                ("12345678901234567890@hosted", true),
                ("12345.foo@lid", true),
                ("12345:-256@lid", true),
                ("12345:99@hosted.lid", true),
                ("12345@hosted.lid", true),
                ("12345:100@lid", false),
                ("12345:355@hosted.lid", false),
                ("0:7@lid", false),
            ] {
                let dir = tempfile::tempdir().unwrap();
                let path = dir.path().join("participant-lid-device.redb");
                let store = open(&path);
                let local_id = enqueue(&store);
                store
                    .write(|tx| {
                        let mut entry = outbox().get_mut(tx, local_id)?.unwrap();
                        entry.wire_id = Some(MessageId::new("fixture")?);
                        outbox().set_progress(tx, &mut entry, AttemptProgress::InFlight)
                    })
                    .unwrap();
                let before = store.read(|tx| outbox().get(tx, local_id)).unwrap();
                let mut ack = Node::new("ack")
                    .attr("class", "message")
                    .attr("id", "fixture")
                    .attr("from", "15555550100@s.whatsapp.net")
                    .attr("participant", participant);
                if let Some(error) = error {
                    ack = ack.attr("error", error);
                }
                let settles = error.is_some() || !blocks_success;
                assert_eq!(
                    acknowledge(&store, &ack).unwrap(),
                    settles,
                    "{participant}/{error:?}"
                );
                assert!(!acknowledge(&store, &ack).unwrap());
                let after = store.read(|tx| outbox().get(tx, local_id)).unwrap();
                if !settles {
                    assert_eq!(after, before);
                } else {
                    let facts = &after.as_ref().unwrap().facts;
                    assert_eq!(facts.len(), 1);
                    assert_eq!(
                        facts[0].kind,
                        if error.is_some() {
                            DeliveryFactKind::Failed
                        } else {
                            DeliveryFactKind::ServerAccepted
                        }
                    );
                }
                drop(store);
                let store = open(&path);
                assert_eq!(store.read(|tx| outbox().get(tx, local_id)).unwrap(), after);
                assert!(begin_selected(&store, Some(local_id)).unwrap().is_none());
            }
        }
    }

    #[test]
    fn participant_success_guard_does_not_discard_error_acks() {
        for (raw, expected) in [
            ("500", 500),
            ("+500", 500),
            ("-1", -1),
            ("٠", 0),
            ("５００", 500),
            ("-٢١٤٧٤٨٣٦٤٨", i64::from(i32::MIN)),
            ("2147483647", i64::from(i32::MAX)),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("error-ack.redb");
            let store = open(&path);
            let local_id = enqueue(&store);
            store
                .write(|tx| {
                    let mut entry = outbox().get_mut(tx, local_id)?.unwrap();
                    entry.wire_id = Some(MessageId::new("fixture")?);
                    outbox().set_progress(tx, &mut entry, AttemptProgress::InFlight)
                })
                .unwrap();
            let ack = Node::new("ack")
                .attr("class", "message")
                .attr("id", "fixture")
                .attr("from", "15555550100@s.whatsapp.net")
                .attr("participant", Jid::parse("123456789:3@lid").unwrap())
                .attr("error", raw);
            assert!(acknowledge(&store, &ack).unwrap());
            assert!(!acknowledge(&store, &ack).unwrap());
            drop(store);
            let store = open(&path);
            let status = store
                .read(|tx| outbox().status(tx, local_id))
                .unwrap()
                .unwrap();
            assert!(!status.server_accepted());
            assert_eq!(status.facts.len(), 1);
            assert_eq!(status.facts[0].kind, DeliveryFactKind::Failed);
            assert_eq!(status.facts[0].code, Some(expected), "{raw}");
            // Old u32 JSON facts remain readable, including values outside i32.
            let mut historical = serde_json::to_value(&status.facts[0]).unwrap();
            historical["code"] = serde_json::json!(u32::MAX);
            let old: DeliveryFact = serde_json::from_value(historical).unwrap();
            assert_eq!(old.code, Some(i64::from(u32::MAX)));
            assert!(begin_selected(&store, Some(local_id)).unwrap().is_none());
        }
    }
}

#[cfg(test)]
mod quote_scope_tests {
    use super::*;
    use crate::{
        model::{
            ids::{AccountId, ChatId, ClientRequestId},
            jid::Jid,
            message::{Direction, MessageKey, MessageRef},
            send::SendRequest,
        },
        store::{MasterKey, OpenOptions, StaticKeySource},
    };
    #[test]
    fn journal_deletion_prevents_requoting_the_retained_parent() {
        let dir = tempfile::tempdir().unwrap();
        let store = ProtocolStore::open(OpenOptions {
            path: dir.path().join("media-quote.redb"),
            account_id: AccountId::new("fixture").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([6; 32]))),
            create: true,
        })
        .unwrap();
        let account = AccountRecord {
            own_jid: Some(Jid::parse("15555550199@s.whatsapp.net").unwrap()),
            ..Default::default()
        };
        let peer = Jid::parse("15555550101@s.whatsapp.net").unwrap();

        let target = MessageRef {
            key: MessageKey {
                chat: ChatId::from_jid(&peer).unwrap(),
                direction: Direction::Incoming,
                sender: None,
                id: MessageId::new("PREVIEW").unwrap(),
            },
        };

        let raw = super::super::quotes::conversation("private parent");
        let checkpoint = format!("received:{peer}:PREVIEW");
        store
            .write(|tx| {
                tx.put_json(
                    Table::Checkpoints,
                    checkpoint.as_bytes(),
                    1,
                    &serde_json::json!({"status":"decrypted","protobuf":raw}),
                )
            })
            .unwrap();
        let preview = || {
            let reply = reply_payload_for(&store, &account, &peer, &target, "ok").unwrap();
            super::super::quotes::decode(&reply)
                .unwrap()
                .quoted
                .unwrap()
        };
        let guard = DirectPreviewGuard::new(&target, &preview());
        store.write(|tx| guard.validate_in(tx)).unwrap();
        let before = store.journal_head().unwrap();
        let aborted: Result<()> = store.write(|tx| {
            tx.append_event(crate::sync::SyncEvent::MessageDeleted(target.key.clone()))?;
            Err(Error::invalid("fixture", "rollback"))
        });
        assert!(aborted.is_err());
        assert_eq!(store.journal_head().unwrap(), before);
        assert_eq!(preview(), raw);
        let mut other = target.key.clone();
        other.direction = Direction::Outgoing;
        store
            .append_event(crate::sync::SyncEvent::MessageDeleted(other))
            .unwrap();
        assert_eq!(preview(), raw);
        let deletion = store
            .append_event(crate::sync::SyncEvent::MessageDeleted(target.key.clone()))
            .unwrap();
        assert_eq!(preview(), super::super::quotes::conversation(""));
        assert!(
            store
                .write(|tx| {
                    tx.put(
                        Table::Checkpoints,
                        b"test-preview-reservation",
                        1,
                        b"reserved",
                    )?;
                    guard.validate_in(tx)
                })
                .is_err()
        );
        assert!(
            store
                .read(|tx| tx.get(Table::Checkpoints, b"test-preview-reservation", 1))
                .unwrap()
                .is_none()
        );
        store.write(|tx| tx.trim_events(deletion.cursor)).unwrap();
        assert_eq!(preview(), super::super::quotes::conversation(""));
    }
    #[test]
    fn direct_quote_requires_a_decrypted_parent_even_when_bytes_remain() {
        let dir = tempfile::tempdir().unwrap();
        let store = ProtocolStore::open(OpenOptions {
            path: dir.path().join("media-quote.redb"),
            account_id: AccountId::new("fixture").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([6; 32]))),
            create: true,
        })
        .unwrap();
        let account = AccountRecord {
            own_jid: Some(Jid::parse("15555550199@s.whatsapp.net").unwrap()),
            ..Default::default()
        };
        let peer = Jid::parse("15555550101@s.whatsapp.net").unwrap();

        let target = MessageRef {
            key: MessageKey {
                chat: ChatId::from_jid(&peer).unwrap(),
                direction: Direction::Incoming,
                sender: None,
                id: MessageId::new("PREVIEW").unwrap(),
            },
        };
        let checkpoint = format!("received:{peer}:PREVIEW");
        let raw = super::super::quotes::conversation("private parent");
        let empty = super::super::quotes::conversation("");
        for status in [Some("decrypted"), Some("consumed"), Some("unknown"), None] {
            let mut row = serde_json::json!({"protobuf":raw});
            if let Some(value) = status {
                row["status"] = value.into();
            }
            store
                .write(|tx| tx.put_json(Table::Checkpoints, checkpoint.as_bytes(), 1, &row))
                .unwrap();
            let reply = reply_payload_for(&store, &account, &peer, &target, "ok").unwrap();
            let decoded = super::super::quotes::decode(&reply).unwrap();
            assert_eq!(decoded.stanza_id.as_deref(), Some("PREVIEW"));
            let expected = if status == Some("decrypted") {
                &raw
            } else {
                &empty
            };
            assert_eq!(decoded.quoted.as_ref(), Some(expected), "{status:?}");
            let after: Option<serde_json::Value> = store
                .read(|tx| tx.get_json(Table::Checkpoints, checkpoint.as_bytes(), 1))
                .unwrap();
            assert_eq!(after, Some(row));
        }
    }
    #[test]
    fn saved_media_replies_keep_display_bytes_and_leave_the_checkpoint_intact() {
        use prost::encoding::bytes::encode;
        let dir = tempfile::tempdir().unwrap();
        let store = ProtocolStore::open(OpenOptions {
            path: dir.path().join("media-quote.redb"),
            account_id: AccountId::new("fixture").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([6; 32]))),
            create: true,
        })
        .unwrap();
        let account = AccountRecord {
            own_jid: Some(Jid::parse("15555550199@s.whatsapp.net").unwrap()),
            ..Default::default()
        };
        let peer = Jid::parse("15555550101@s.whatsapp.net").unwrap();
        for (kind, display, key_tag) in [
            (3, &b"\x1a\x03pic\x30\x00\x38\x02"[..], 8),
            (7, b"\x42\x03doc\x30\x00\xa2\x01\x01x", 7),
            (8, b"\x30\x00\x9a\x01\x00", 7),
            (9, b"\x3a\x03vid\x40\x00\x98\x01\x03", 6),
        ] {
            let id = format!("MEDIA{kind}");
            let target = MessageRef {
                key: MessageKey {
                    chat: ChatId::from_jid(&peer).unwrap(),
                    direction: Direction::Incoming,
                    sender: None,
                    id: MessageId::new(id.clone()).unwrap(),
                },
            };
            let mut body = display.to_vec();
            for tag in [1, key_tag, 99] {
                encode(tag, &b"SECRET".to_vec(), &mut body);
            }
            let mut raw = Vec::new();
            encode(kind, &body, &mut raw);
            encode(35, &b"SECRET".to_vec(), &mut raw);
            let checkpoint = format!("received:{peer}:{id}");
            let row = serde_json::json!({"status":"decrypted","protobuf":raw});
            store
                .write(|tx| tx.put_json(Table::Checkpoints, checkpoint.as_bytes(), 1, &row))
                .unwrap();
            let reply = reply_payload_for(&store, &account, &peer, &target, "reply").unwrap();
            assert!(!reply.windows(6).any(|w| w == b"SECRET"));
            let decoded = super::super::quotes::decode(&reply).unwrap();
            assert_eq!(decoded.stanza_id, Some(id));
            let mut expected = Vec::new();
            encode(kind, &display.to_vec(), &mut expected);
            assert_eq!(decoded.quoted, Some(expected));
            let saved: Option<serde_json::Value> = store
                .read(|tx| tx.get_json(Table::Checkpoints, checkpoint.as_bytes(), 1))
                .unwrap();
            let preview = super::super::quotes::decode(&reply)
                .unwrap()
                .quoted
                .unwrap();
            let guard = DirectPreviewGuard::new(&target, &preview);
            store.write(|tx| guard.validate_in(tx)).unwrap();
            let mut consumed = row.clone();
            consumed["status"] = "consumed".into();
            store
                .write(|tx| tx.put_json(Table::Checkpoints, checkpoint.as_bytes(), 1, &consumed))
                .unwrap();
            assert!(store.write(|tx| guard.validate_in(tx)).is_err());
            assert_eq!(saved, Some(row));
        }
    }

    #[test]
    fn outgoing_quote_body_requires_the_saved_intents_original_chat() {
        outgoing_quote_invalidation(false);
    }

    #[test]
    fn direct_clear_hides_outgoing_quotes_without_changing_outbox() {
        outgoing_quote_invalidation(true);
    }

    fn outgoing_quote_invalidation(clear: bool) {
        let dir = tempfile::tempdir().unwrap();
        let store = ProtocolStore::open(OpenOptions {
            path: dir.path().join("quote.redb"),
            account_id: AccountId::new("fixture").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([6; 32]))),
            create: true,
        })
        .unwrap();
        let original = Jid::parse("15555550101@s.whatsapp.net").unwrap();
        let foreign = Jid::parse("15555550102@s.whatsapp.net").unwrap();
        let request = SendRequest {
            client_request_id: ClientRequestId::new("fixture").unwrap(),
            chat: ChatId::from_jid(&original).unwrap(),
            content: MessageContent::Text {
                body: "private original body".into(),
                quoted: None,
                style: Default::default(),
            },
        };
        let wire = MessageId::new("ORIGINAL-WIRE").unwrap();
        let ticket = store.write(|tx| outbox().enqueue(tx, &request)).unwrap().0;
        store
            .write(|tx| {
                let mut entry = outbox().get_mut(tx, ticket.local_id)?.unwrap();
                entry.wire_id = Some(wire.clone());
                tx.put_json(Table::Outbox, &entry.local_id.0, 1, &entry)
            })
            .unwrap();
        let account = AccountRecord {
            own_jid: Some(Jid::parse("15555550199@s.whatsapp.net").unwrap()),
            ..Default::default()
        };
        let target = |chat: &Jid, id: MessageId| MessageRef {
            key: MessageKey {
                chat: ChatId::from_jid(chat).unwrap(),
                sender: None,
                direction: Direction::Outgoing,
                id,
            },
        };
        let before = store.read(|tx| tx.scan(Table::Checkpoints, 1, 20)).unwrap();
        let error = reply_payload_for(
            &store,
            &account,
            &foreign,
            &target(&foreign, wire.clone()),
            "reply",
        )
        .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("saved quoted message belongs to another chat")
        );
        assert!(!error.to_string().contains("private original body"));
        assert_eq!(
            store.read(|tx| tx.scan(Table::Checkpoints, 1, 20)).unwrap(),
            before
        );
        let original_target = target(&original, wire);
        let payload =
            reply_payload_for(&store, &account, &original, &original_target, "reply").unwrap();
        assert!(
            payload
                .windows(b"private original body".len())
                .any(|w| w == b"private original body")
        );
        let preview = super::super::quotes::decode(&payload)
            .unwrap()
            .quoted
            .unwrap();
        let guard = DirectPreviewGuard::new(&original_target, &preview);
        store.write(|tx| guard.validate_in(tx)).unwrap();
        if clear {
            let saved = store.read(|tx| tx.scan(Table::Outbox, 1, 20)).unwrap();
            super::super::chat_clear::clear_chat(&store, &foreign).unwrap();
            store.write(|tx| guard.validate_in(tx)).unwrap();
            let cleared = super::super::chat_clear::clear_chat(&store, &original).unwrap();
            assert_eq!(cleared.cleared_messages, 0);
            assert!(store.write(|tx| guard.validate_in(tx)).is_err());
            let hidden =
                reply_payload_for(&store, &account, &original, &original_target, "reply").unwrap();
            assert_eq!(
                super::super::quotes::decode(&hidden).unwrap().quoted,
                Some(super::super::quotes::conversation(""))
            );
            assert_eq!(
                store.read(|tx| tx.scan(Table::Outbox, 1, 20)).unwrap(),
                saved
            );
            assert!(!store.write(|tx| outbox().enqueue(tx, &request)).unwrap().1);
        } else {
            store
                .append_event(crate::sync::SyncEvent::MessageDeleted(
                    original_target.key.clone(),
                ))
                .unwrap();
        }
        assert!(store.write(|tx| guard.validate_in(tx)).is_err());
        let unknown = reply_payload_for(
            &store,
            &account,
            &original,
            &target(&original, MessageId::new("UNKNOWN").unwrap()),
            "reply",
        )
        .unwrap();
        assert!(
            !unknown
                .windows(b"private original body".len())
                .any(|w| w == b"private original body")
        );
    }
}

#[cfg(test)]
mod poll_scope_tests {
    use super::*;
    use crate::{
        model::{
            ids::{AccountId, ChatId},
            jid::Jid,
            message::{Direction, MessageKey, MessageRef},
        },
        store::{MasterKey, OpenOptions, StaticKeySource},
    };
    fn settle_stamp(store: &ProtocolStore, id: String, value: &str) {
        use crate::transport::actions;
        actions::reserve_pending(store).unwrap();
        let prop = Node::new("prop")
            .attr("config_code", "31593")
            .attr("config_value", value.to_owned());
        let props = Node::new("props").attr("hash", "h").children(vec![prop]);
        assert!(
            actions::record_reply(
                store,
                &Node::new("iq")
                    .attr("type", "result")
                    .attr("id", id)
                    .children(vec![props])
            )
            .unwrap()
        );
    }

    fn stamp_bytes(payload: &[u8]) -> Vec<u8> {
        <super::super::polls::Envelope as prost::Message>::decode(payload)
            .unwrap()
            .update
            .unwrap()
            .metadata
            .unwrap()
    }

    #[test]
    fn direct_vote_uses_confirmed_time_and_rejects_closed_or_untrusted_parents() {
        let dir = tempfile::tempdir().unwrap();
        let store = ProtocolStore::open(OpenOptions {
            path: dir.path().join("timed.redb"),
            account_id: AccountId::new("fixture").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([2; 32]))),
            create: true,
        })
        .unwrap();
        let peer = Jid::parse("15555550101@s.whatsapp.net").unwrap();
        let own = Jid::parse("15555550102@s.whatsapp.net").unwrap();
        let account = AccountRecord {
            own_jid: Some(own.clone()),
            registration: crate::session::RegistrationStatus::Registered,
            ..Default::default()
        };
        let mut target = MessageRef {
            key: MessageKey {
                chat: ChatId::from_jid(&peer).unwrap(),
                sender: None,
                direction: Direction::Incoming,
                id: MessageId::new("TIMED").unwrap(),
            },
        };
        let nested = |tag, raw: Vec<u8>| {
            let mut out = Vec::new();
            prost::encoding::bytes::encode(tag, &raw, &mut out);
            out
        };
        let save = |tag, end, status: &str, extra: &[u8]| {
            let mut body = b"\x12\x01Q\x1a\x03\x0a\x01A\x1a\x03\x0a\x01B\x20\x01".to_vec();
            prost::encoding::int64::encode(9, &end, &mut body);
            body.extend(extra);
            let mut raw = if tag == 93 {
                nested(93, nested(1, nested(49, body)))
            } else {
                nested(tag, body)
            };
            raw.extend(nested(35, nested(3, vec![7; 32])));
            store
                .write(|tx| {
                    tx.put_json(
                        Table::Checkpoints,
                        format!("received:{peer}:TIMED").as_bytes(),
                        1,
                        &serde_json::json!({"status":status,"protobuf":raw}),
                    )
                })
                .unwrap();
        };
        store
            .write(|tx| {
                super::super::clock::observe_login(
                    tx,
                    &Node::new("success").attr("t", "1700000000"),
                )
            })
            .unwrap();
        let vote = |target: &MessageRef, selected: &[String]| {
            vote_payload_for(&store, &account, &peer, target, selected)
        };
        use crate::transport::abprops;
        save(119, 1700000060000, "decrypted", &[]);
        assert!(stamp_bytes(&vote(&target, &[]).unwrap()).is_empty());
        let id = abprops::queue(&store).unwrap();
        assert!(stamp_bytes(&vote(&target, &[]).unwrap()).is_empty());
        settle_stamp(&store, id, "1");
        let expected =
            hex::decode("0a204ae81572f06e1b88fd5ced7a1a000945432e83e1551e6f721ee9c00b8cc33260")
                .unwrap();
        for tag in [49, 60, 64, 93, 111, 119] {
            save(tag, 1700000060000, "decrypted", &[]);
            for labels in [vec![], vec!["B".to_string()]] {
                let payload = vote(&target, &labels).unwrap();
                assert_eq!(stamp_bytes(&payload), expected);
                let sent = super::super::polls::vote_key_fields(&payload)
                    .unwrap()
                    .sender_timestamp_ms
                    .unwrap();
                assert!((1700000000000..1700000060000).contains(&sent));
                let decoded = super::super::polls::decode_vote(&payload).unwrap();
                let hashes =
                    super::super::polls::decrypt_vote(&[7; 32], "TIMED", &peer, &own, &decoded)
                        .unwrap();
                assert_eq!(
                    hashes,
                    labels
                        .iter()
                        .map(|s| super::super::polls::option_hash(s).to_vec())
                        .collect::<Vec<_>>()
                );
            }
            assert!(vote(&target, &["A".into(), "B".into()]).is_err());
            save(tag, 1700000000000, "decrypted", &[]);
            assert!(
                vote(&target, &[])
                    .unwrap_err()
                    .to_string()
                    .contains("deadline")
            );
        }
        settle_stamp(&store, abprops::queue_forced(&store).unwrap().unwrap(), "0");
        save(119, 1700000060000, "decrypted", &[]);
        assert!(stamp_bytes(&vote(&target, &[]).unwrap()).is_empty());
        for extra in [&[0x50, 1][..], &[0x30, 2], &[0x38, 1, 0x42, 3, 10, 1, 65]] {
            save(119, i64::MAX, "decrypted", extra);
            assert!(vote(&target, &[]).is_err());
        }
        save(119, i64::MAX, "cleared", &[]);
        assert!(vote(&target, &[]).is_err());
        save(119, i64::MAX, "decrypted", &[]);
        save(119, 1700000060000, "decrypted", &[]);
        let selected = vec!["A".to_string()];
        let (_, binding) = prepare_vote(&store, &account, &peer, &target, &selected).unwrap();
        let intent = MessageContent::PollVote {
            target: target.clone(),
            selected,
        };
        let verify = |b| store.read(|tx| vote::check(tx, &intent, b));
        verify(binding).unwrap();
        assert!(verify(None).is_err());
        save(119, i64::MAX, "decrypted", &[]);
        assert!(verify(binding).is_err());
        save(119, 1700000060000, "decrypted", &[]);
        verify(binding).unwrap();
        store
            .write(|tx| {
                super::super::clock::observe_login(
                    tx,
                    &Node::new("success").attr("t", "1700000060"),
                )
            })
            .unwrap();
        assert!(
            verify(binding)
                .unwrap_err()
                .to_string()
                .contains("deadline")
        );
        target.key.sender = Some(crate::model::ids::DeviceAddress::from_jid(&own).unwrap());
        assert!(vote(&target, &[]).is_err());
    }

    #[test]
    fn synchronized_own_vote_uses_authenticated_parent_without_cache_import_or_reservation_overwrite()
     {
        for case in [
            "same",
            "mapped",
            "reverse",
            "primary_source",
            "missing_secret",
            "wrong_id",
            "alias_only",
            "foreign",
            "wrong_source",
            "cleared",
            "bad_wrapper",
            "ambiguous",
            "local_first",
            "local_corrupt",
            "unregistered",
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("sync-vote.redb");
            let open = || {
                ProtocolStore::open(OpenOptions {
                    path: path.clone(),
                    account_id: AccountId::new("fixture").unwrap(),
                    key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                        [21; 32],
                    ))),
                    create: true,
                })
                .unwrap()
            };
            let store = open();
            let pn = Jid::parse("15555550101@s.whatsapp.net").unwrap();
            let lid = Jid::parse("12345@lid").unwrap();
            let own = Jid::parse("15555550199@s.whatsapp.net").unwrap();
            let original = if case == "reverse" { &lid } else { &pn };
            let peer = match case {
                "mapped" | "alias_only" | "ambiguous" => lid.clone(),
                "foreign" => Jid::parse("15555550102@s.whatsapp.net").unwrap(),
                _ => pn.clone(),
            };
            let account = AccountRecord {
                own_jid: Some(own.clone()),
                registration: if case == "unregistered" {
                    crate::session::RegistrationStatus::Unregistered
                } else {
                    crate::session::RegistrationStatus::Registered
                },
                ..Default::default()
            };
            let wrap = |chat: &Jid| {
                let mut plain = super::super::polls::creation_payload(
                    "Q",
                    &["a".into(), "b".into(), "c".into()],
                    1,
                    [7; 32],
                )
                .unwrap();
                if case == "missing_secret" {
                    let mut envelope =
                        <super::super::polls::Envelope as prost::Message>::decode(plain.as_slice())
                            .unwrap();
                    envelope.context = None;
                    plain = prost::Message::encode_to_vec(&envelope);
                }
                let mut sent = Vec::new();
                prost::encoding::string::encode(1, &chat.to_string(), &mut sent);
                prost::encoding::bytes::encode(2, &plain, &mut sent);
                let mut outer = Vec::new();
                prost::encoding::bytes::encode(31, &sent, &mut outer);
                outer
            };
            store.write(|tx| {
                account.save(tx)?;
                for n in 0..300 { tx.put_json(Table::Checkpoints, format!("received-own:000{n}@lid:PADDING").as_bytes(), 1, &n)?; }
                tx.put_json(Table::Checkpoints, format!("received-own:{original}:{}", if case == "wrong_id" { "OTHER" } else { "SYNC" }).as_bytes(), 1, &serde_json::json!({
                    "status":if case == "cleared" {"cleared"} else {"decrypted"},
                    "source":if case == "wrong_source" {pn.with_device(4)} else if case == "primary_source" {own.clone()} else {own.with_device(4)},
                    "protobuf":if case == "bad_wrapper" {vec![]} else {wrap(original)},
                }))?;
                if matches!(case, "mapped" | "reverse" | "ambiguous") { tx.put_json(Table::Checkpoints, b"authenticated-lid:12345@lid", 1, &pn)?; }
                if case == "alias_only" { tx.put_json(Table::Checkpoints, format!("lid-for:{pn}").as_bytes(), 1, &lid)?; }
                if case == "ambiguous" { tx.put_json(Table::Checkpoints, b"received-own:12345@lid:SYNC", 1, &serde_json::json!({"status":"decrypted", "source":own.with_device(4), "protobuf":wrap(&lid)}))?; }
                if matches!(case, "local_first" | "local_corrupt") { tx.put_json(Table::Checkpoints, b"poll-secret:SYNC", 1, &serde_json::json!({"chat":if case == "local_corrupt" {"invalid".to_owned()} else {pn.to_string()},"secret":vec![9;32],"options":["local"]}))?; }
                Ok(())
            }).unwrap();
            let snapshot = |store: &ProtocolStore| {
                store
                    .read(|tx| {
                        Table::ALL
                            .iter()
                            .map(|t| tx.scan(*t, 1, 1000))
                            .collect::<Result<Vec<_>>>()
                    })
                    .unwrap()
            };
            let before = snapshot(&store);
            let head = store.journal_head().unwrap();
            let target = MessageRef {
                key: MessageKey {
                    chat: ChatId::from_jid(&peer).unwrap(),
                    sender: None,
                    direction: Direction::Outgoing,
                    id: MessageId::new("SYNC").unwrap(),
                },
            };
            let selected = if case == "local_first" { "local" } else { "a" };
            let result = vote_payload_for(&store, &account, &peer, &target, &[selected.into()]);
            if matches!(case, "same" | "mapped" | "reverse" | "local_first") {
                let vote = super::super::polls::decode_vote(&result.unwrap()).unwrap();
                let secret = if case == "local_first" {
                    [9; 32]
                } else {
                    [7; 32]
                };
                let hashes =
                    super::super::polls::decrypt_vote(&secret, "SYNC", &own, &own, &vote).unwrap();
                assert_eq!(
                    hashes,
                    vec![super::super::polls::option_hash(selected).to_vec()]
                );
                assert!(vote.poll_from_sender);
                assert!(
                    vote_payload_for(
                        &store,
                        &account,
                        &peer,
                        &target,
                        &[selected.into(), selected.into()]
                    )
                    .is_err()
                );
                if case != "local_first" {
                    assert!(
                        vote_payload_for(
                            &store,
                            &account,
                            &peer,
                            &target,
                            &["a".into(), "b".into()]
                        )
                        .unwrap_err()
                        .to_string()
                        .contains("too many options selected")
                    );
                }
                assert_eq!(
                    super::super::polls::own_chat_binding(&store, &target.key.id, &peer).unwrap(),
                    "matched"
                );
            } else {
                let error = result.unwrap_err().to_string();
                assert!(
                    error.contains(if case == "ambiguous" {
                        "ambiguous synchronized poll"
                    } else if case == "local_corrupt" {
                        "invalid saved poll chat binding"
                    } else {
                        "unknown own poll"
                    }),
                    "{case}: {error}"
                );
                assert!(!error.contains(&pn.user) && !error.contains(&own.user));
            }
            assert_eq!(snapshot(&store), before, "{case}");
            assert_eq!(store.journal_head().unwrap(), head);
            drop(store);
            let store = open();
            assert_eq!(snapshot(&store), before);
            if matches!(case, "same" | "mapped" | "reverse") {
                assert!(vote_payload_for(&store, &account, &peer, &target, &["a".into()]).is_ok());
            }
            assert_eq!(snapshot(&store), before);
            if matches!(case, "same" | "mapped" | "reverse" | "local_first") {
                let choices = vec![selected.to_owned()];
                let (_, binding) =
                    prepare_vote(&store, &account, &peer, &target, &choices).unwrap();
                let intent = MessageContent::PollVote {
                    target: target.clone(),
                    selected: choices,
                };
                let verify = |b| store.read(|tx| vote::check(tx, &intent, b));
                verify(binding).unwrap();
                assert!(verify(None).is_err());
                if matches!(case, "mapped" | "reverse") {
                    let set_mapping = |jid: &Jid| {
                        store.write(|tx| {
                            tx.put_json(Table::Checkpoints, b"authenticated-lid:12345@lid", 1, jid)
                        })
                    };
                    set_mapping(&own).unwrap();
                    assert!(verify(binding).is_err());
                    set_mapping(&pn).unwrap();
                    verify(binding).unwrap();
                }
                store
                    .write(|tx| {
                        let key = if case == "local_first" {
                            "poll-secret:SYNC".to_owned()
                        } else {
                            format!("received-own:{original}:SYNC")
                        };
                        let mut row: serde_json::Value =
                            tx.get_json(Table::Checkpoints, key.as_bytes(), 1)?.unwrap();
                        row["poll_edit"] = if case == "local_first" {
                            serde_json::json!({"id":"R","hash":vec![7;32]})
                        } else {
                            serde_json::json!({"id":"R","retained":[1,2],"hash":vec![7;32]})
                        };
                        tx.put_json(Table::Checkpoints, key.as_bytes(), 1, &row)
                    })
                    .unwrap();
                assert!(verify(binding).is_err());
                if case != "local_first" {
                    assert!(prepare_vote(&store, &account, &peer, &target, &["a".into()]).is_err());
                    assert!(prepare_vote(&store, &account, &peer, &target, &["b".into()]).is_ok());
                }
            }
        }
    }

    #[test]
    fn own_vote_uses_saved_chat_and_refuses_missing_foreign_or_invalid_bindings() {
        for case in [
            "same",
            "mapped",
            "reverse",
            "foreign",
            "unattributed",
            "alias_only",
            "missing",
            "invalid",
            "invalid_map",
        ] {
            let dir = tempfile::tempdir().unwrap();
            let store = ProtocolStore::open(OpenOptions {
                path: dir.path().join("vote.redb"),
                account_id: AccountId::new("fixture").unwrap(),
                key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                    [22; 32],
                ))),
                create: true,
            })
            .unwrap();
            let pn = Jid::parse("15555550101@s.whatsapp.net").unwrap();
            let lid = Jid::parse("12345@lid").unwrap();
            let original = if case == "reverse" {
                lid.clone()
            } else {
                pn.clone()
            };
            let peer = match case {
                "same" | "reverse" => pn.clone(),
                "foreign" => Jid::parse("15555550102@s.whatsapp.net").unwrap(),
                _ => lid.clone(),
            };
            let own_jid = Jid::parse("15555550199@s.whatsapp.net").unwrap();
            let account = AccountRecord {
                own_jid: Some(own_jid.clone()),
                ..Default::default()
            };
            let mut record = serde_json::json!({"chat":original.to_string(),"secret":vec![9u8;32],"options":["private option"]});
            if case == "same" {
                record["name"] = serde_json::json!(" Café? ");
            }
            settle_stamp(&store, super::super::abprops::queue(&store).unwrap(), "1");
            if case == "missing" {
                record.as_object_mut().unwrap().remove("chat");
            }
            if case == "invalid" {
                record["chat"] = serde_json::json!("private invalid chat");
            }
            store
                .write(|tx| {
                    tx.put_json(Table::Checkpoints, b"poll-secret:ORIGINAL", 1, &record)?;
                    if matches!(case, "mapped" | "reverse" | "invalid_map") {
                        let value = if case == "invalid_map" {
                            serde_json::json!({"private":"bad"})
                        } else {
                            serde_json::to_value(&pn).unwrap()
                        };
                        tx.put_json(
                            Table::Checkpoints,
                            b"authenticated-lid:12345@lid",
                            1,
                            &value,
                        )?;
                    }
                    if case == "alias_only" {
                        tx.put_json(
                            Table::Checkpoints,
                            b"lid:15555550101@s.whatsapp.net",
                            1,
                            &lid,
                        )?;
                    }
                    Ok(())
                })
                .unwrap();
            let before = store.read(|tx| tx.scan(Table::Checkpoints, 1, 50)).unwrap();
            let target = MessageRef {
                key: MessageKey {
                    chat: ChatId::from_jid(&peer).unwrap(),
                    sender: None,
                    direction: Direction::Outgoing,
                    id: MessageId::new("ORIGINAL").unwrap(),
                },
            };
            let binding = super::super::polls::own_chat_binding(&store, &target.key.id, &peer);
            if matches!(case, "invalid" | "invalid_map") {
                assert!(binding.is_err());
            } else {
                let expected = if matches!(case, "same" | "mapped" | "reverse") {
                    "matched"
                } else if case == "missing" {
                    "missing_chat_binding"
                } else {
                    "unattributed"
                };
                assert_eq!(binding.unwrap(), expected, "{case}");
            }
            assert_eq!(
                super::super::polls::own_chat_binding(
                    &store,
                    &MessageId::new("UNKNOWN").unwrap(),
                    &peer
                )
                .unwrap(),
                "unknown_poll"
            );
            let result =
                vote_payload_for(&store, &account, &peer, &target, &["private option".into()]);
            if matches!(case, "same" | "mapped" | "reverse") {
                let meta = stamp_bytes(result.as_ref().unwrap());
                if case == "same" {
                    assert_eq!(
                        meta,
                        [
                            vec![10, 32],
                            super::super::polls::option_hash(" Café? ").to_vec()
                        ]
                        .concat()
                    );
                } else {
                    assert!(meta.is_empty());
                }
                let vote = super::super::polls::decode_vote(&result.unwrap()).unwrap();
                assert!(vote.poll_from_sender);
                let hashes = super::super::polls::decrypt_vote(
                    &[9; 32], "ORIGINAL", &own_jid, &own_jid, &vote,
                )
                .unwrap();
                assert_eq!(
                    hashes,
                    vec![super::super::polls::option_hash("private option").to_vec()]
                );
            } else {
                let error = result.unwrap_err().to_string();
                let reason = match case {
                    "missing" => "saved poll has no chat binding",
                    "invalid" => "invalid saved poll chat binding",
                    "invalid_map" => "invalid authenticated LID mapping",
                    _ => "saved poll belongs to another chat",
                };
                assert!(error.contains(reason), "{case}");
                assert!(!error.contains("private"), "{case}");
            }
            assert_eq!(
                store.read(|tx| tx.scan(Table::Checkpoints, 1, 50)).unwrap(),
                before,
                "{case}"
            );
            assert!(
                store
                    .read(|tx| tx.scan(Table::Outbox, 1, 50))
                    .unwrap()
                    .is_empty()
            );
        }
    }
}
