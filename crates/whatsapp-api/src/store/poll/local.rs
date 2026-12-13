//! Local Android 2.26.43.72 EdN.A00 child, through durable storage only.
use super::{
    JournalPollOption, PollCheckpoint, Row,
    edit::{Creator, creator_rows},
};
use crate::{
    Error, Result,
    model::{
        ids::{AccountGeneration, ChatId, ContactId, EventCursor, MessageId},
        jid::{Jid, Server},
        message::{Direction, Message, MessageContent, MessageKey},
        poll_results::{LocalPollRules, PollAddition, PollOptionSource},
        time::Timestamp,
    },
    store::{ProtocolStore, Table, to_json},
    sync::{EventEnvelope, SyncEvent},
};
use sha2::{Digest, Sha256};

/// Durable local proposal outcome. No network operation is scheduled.
#[derive(Debug, PartialEq, Eq)]
pub enum LocalPollSave {
    /// Newly committed pending proposal.
    Saved(EventCursor),
    /// Local child ID already reserved in this chat. No mutation.
    IdInUse(EventCursor),
    /// Creation and eligibility checks failed.
    Refused(JournalPollOption),
    /// No verified local contributor identity.
    MissingContributor,
}

impl PollCheckpoint {
    /// Save one unsent local child with a fresh message ID supplied by the caller.
    /// Owns the writer transaction. After an uncertain commit retry only the same ID.
    pub fn save_local_option(
        store: &ProtocolStore,
        expected: &EventEnvelope,
        child_id: &MessageId,
        label: &str,
        rules: LocalPollRules,
    ) -> Result<LocalPollSave> {
        use LocalPollSave::*;
        store.write(|tx| {
            // Open after acquiring the sole writer and before the first mutation.
            let read = store.read_snapshot()?;
            if read.generation() != tx.generation()
                || expected.account_generation != tx.generation()
                || expected.account_id != *store.account_id()
            {
                return Ok(Refused(JournalPollOption::Stale));
            }
            let SyncEvent::NewMessage(parent) = &expected.event else {
                return Ok(Refused(JournalPollOption::NotPoll));
            };
            let chat = &parent.key.chat;
            let reservation = reservation_key(tx.generation(), chat, child_id)?;
            if let Some(cursor) = tx.get_json(Table::Inbox, &reservation, 1)? {
                return Ok(IdInUse(cursor));
            }
            if child_id == &parent.key.id {
                return Err(Error::invalid("poll", "child ID equals creation ID"));
            }
            let result = Self::prepare_journal_option(&read, expected, label, rules)?;
            let JournalPollOption::Prepared(option) = result else {
                return Ok(Refused(result));
            };
            let MessageContent::AndroidPoll { poll, .. } = &parent.content else {
                return Ok(Refused(JournalPollOption::NotPoll));
            };
            let Creator::Known(owner, current) = creator_rows(&read, &parent.key)? else {
                return Ok(Refused(JournalPollOption::UnresolvedCreator));
            };
            let Some(identity) =
                read.get_json::<serde_json::Value>(Table::Checkpoints, b"login-identity", 1)?
            else {
                return Ok(MissingContributor);
            };
            let Some(actor) = [("pn", Server::User), ("lid", Server::Lid)]
                .into_iter()
                .find_map(|(field, server)| {
                    let jid = Jid::parse(identity[field].as_str()?).ok()?;
                    (jid.server == server
                        && !jid.user.is_empty()
                        && jid.user.bytes().all(|b| b.is_ascii_digit()))
                    .then_some(jid)
                })
            else {
                return Ok(MissingContributor);
            };
            let contact = ContactId::from_jid(&actor)?;
            let mut checkpoint = current.unwrap_or_else(|| Self::originals(poll));
            let creator = owner.to_string();
            let scope = Self::inbox_key(store, tx.generation(), chat, &creator, &parent.key.id)?;
            let digest = Sha256::digest(option.name.as_bytes()).into();
            let proposal = PollAddition {
                poll_id: parent.key.id.clone(),
                creator,
                name: option.name.clone(),
                digest,
                // DwC.A02 is the derived digest, not a separate Db9 hash.
                hash: None,
            };
            // EdN.A00 00ea..013e, 2LE.A02 and 1wm.A0C. Keep the parent
            // association on the proposal, with no server time before ACK.
            let entry = tx.append_event(SyncEvent::NewMessage(Message {
                key: MessageKey {
                    chat: chat.clone(),
                    direction: Direction::Outgoing,
                    sender: None,
                    id: child_id.clone(),
                },
                server_timestamp: None,
                observed_at: Timestamp(rules.now_ms),
                content: MessageContent::PollOptionAdded(Box::new(proposal)),
                pending_album: None,
                media_display: None,
                sticker_display: None,
                status_context: None,
                status_preview: None,
                selected_text: None,
                feature_eligibilities: None,
                forwarding: None,
                quoted_question: None,
                quoted_status: None,
                ephemerality: Default::default(),
            }))?;
            // Use the inbox numbering scheme so incoming and local rows never overlap.
            let position = i64::try_from(entry.cursor.0)
                .ok()
                .filter(|n| *n <= i64::MAX - 12)
                .ok_or_else(|| Error::invalid("poll", "row space exhausted"))?;
            let identity = to_json(&("poll-contributor-v1", tx.generation(), contact))?;
            let contributor = match tx.get_json(Table::Inbox, &identity, 1)? {
                Some(id) => id,
                None => {
                    tx.put_json(Table::Inbox, &identity, 1, &position)?;
                    position
                }
            };
            let child = position + 1;
            checkpoint.rows.push(Row {
                id: position + 12,
                child: Some(child),
                contributor: Some(contributor),
                digest: Some(digest),
                name: Some(option.name),
                hash: None,
                source: PollOptionSource::Pending,
                stanza_id: Some(child_id.as_str().to_owned()),
            });
            checkpoint.modes.insert(child, None);
            tx.put_json(Table::Checkpoints, &scope, 1, &checkpoint)?;
            tx.put_json(Table::Inbox, &reservation, 1, &entry.cursor)?;
            Ok(Saved(entry.cursor))
        })
    }
}

pub(super) fn reservation_key(
    generation: AccountGeneration,
    chat: &ChatId,
    child_id: &MessageId,
) -> Result<Vec<u8>> {
    to_json(&("local-poll-child-v1", generation, chat, child_id))
}
